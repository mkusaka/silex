//! At most one first-frame job per gallery. A library reload replaces this
//! cache, so an old result can never be applied to a newly indexed file.
use super::*;
use std::collections::VecDeque;

const KEEP: usize = 48;
struct Pending {
    id: usize,
    cancel: Cancel,
    incoming: Receiver<Option<Vec<u8>>>,
}
impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}
#[derive(Default)]
pub(super) struct Cache {
    frames: VecDeque<(usize, Option<egui::TextureHandle>)>,
    worker: Option<Pending>,
}
impl Cache {
    fn remember(&mut self, id: usize, frame: Option<egui::TextureHandle>) {
        self.frames.push_front((id, frame));
        self.frames.truncate(KEEP);
    }
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let Some(pending) = &self.worker else { return };
        let id = pending.id;
        let result = match pending.incoming.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
            Ok(frame) => frame,
        };
        self.worker = None;
        let texture = result.filter(|v| v.len() == services::FRAME).map(|v| {
            ctx.load_texture(
                "gif-thumbnail",
                egui::ColorImage::from_rgba_unmultiplied(services::SIZE, &v),
                Default::default(),
            )
        });
        self.remember(id, texture);
    }
    pub(super) fn tile(
        &mut self,
        ctx: &egui::Context,
        id: usize,
        gif: &Gif,
    ) -> Option<egui::TextureId> {
        if let Some(index) = self.frames.iter().position(|(key, _)| *key == id) {
            let (_, frame) = self.frames.remove(index)?;
            let texture = frame.as_ref().map(egui::TextureHandle::id);
            self.remember(id, frame);
            return texture;
        }
        if self.worker.is_none() {
            let path = gif.path.clone();
            let cancel = Cancel::default();
            let stop = cancel.clone();
            let ctx = ctx.clone();
            let (tx, incoming) = mpsc::sync_channel(1);
            if std::thread::Builder::new()
                .name("silex-gif-thumbnail".into())
                .spawn(move || {
                    let _ = tx.send(services::thumbnail(&path, &stop).ok());
                    ctx.request_repaint();
                })
                .is_ok()
            {
                self.worker = Some(Pending {
                    id,
                    cancel,
                    incoming,
                });
            } else {
                self.remember(id, None);
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn late_or_bad_frames_never_replace_a_different_tile() {
        let ctx = egui::Context::default();
        let mut cache = Cache::default();
        let (tx, incoming) = mpsc::sync_channel(1);
        let cancel = Cancel::default();
        cache.worker = Some(Pending {
            id: 17,
            cancel: cancel.clone(),
            incoming,
        });
        tx.send(Some(vec![0; services::FRAME])).unwrap();
        cache.poll(&ctx);
        assert!(cache.tile(&ctx, 17, &Gif::default()).is_some());
        assert!(cancel.load(Ordering::Relaxed));
        let (tx, incoming) = mpsc::sync_channel(1);
        cache.worker = Some(Pending {
            id: 18,
            cancel: Default::default(),
            incoming,
        });
        tx.send(Some(vec![0; 4])).unwrap();
        cache.poll(&ctx);
        assert!(cache.tile(&ctx, 18, &Gif::default()).is_none());
        assert!(cache.worker.is_none());
        for index in 20..100 {
            cache.remember(index, None);
        }
        assert_eq!(cache.frames.len(), KEEP);
        let (tx, incoming) = mpsc::sync_channel(1);
        let stop = Cancel::default();
        cache.worker = Some(Pending {
            id: 101,
            cancel: stop.clone(),
            incoming,
        });
        drop(cache);
        assert!(stop.load(Ordering::Relaxed));
        assert!(tx.send(None).is_err());
    }
}
