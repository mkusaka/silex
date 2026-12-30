//! A single decode in flight and bounded thumbnails of visible clipboard PNGs.
//! No legacy image paths or external URLs are resolved.
use super::{Clip, egui, media};
use std::{
    collections::VecDeque,
    sync::mpsc::{self, Receiver, TryRecvError},
};

const LIMIT: usize = 16;
const SIDE: usize = 480;

#[derive(Default)]
pub(super) struct Cache {
    entries: VecDeque<(usize, Option<egui::TextureHandle>)>,
    work: Option<(usize, Receiver<Option<egui::ColorImage>>)>,
}
impl Cache {
    pub(super) fn poll(&mut self, ctx: &egui::Context) {
        let Some((id, worker)) = &self.work else {
            return;
        };
        let image = match worker.try_recv() {
            Ok(value) => value,
            Err(TryRecvError::Disconnected) => None,
            Err(TryRecvError::Empty) => return,
        };
        let texture = image.map(|image| {
            ctx.load_texture("history-thumbnail", image, egui::TextureOptions::LINEAR)
        });
        self.entries.push_front((*id, texture));
        self.entries.truncate(LIMIT);
        self.work = None;
    }

    pub(super) fn get(
        &mut self,
        ctx: &egui::Context,
        id: usize,
        clip: &Clip,
    ) -> Option<&egui::TextureHandle> {
        if !clip.has_png() {
            return None;
        }
        if let Some(index) = self.entries.iter().position(|(i, _)| *i == id) {
            self.entries.make_contiguous()[..=index].rotate_right(1);
            return self.entries.front()?.1.as_ref();
        }
        if self.work.is_none() {
            let source = clip.clone();
            let size = [clip.width as usize, clip.height as usize];
            let ctx = ctx.clone();
            let (tx, rx) = mpsc::channel();
            self.work = Some((id, rx));
            std::thread::spawn(move || {
                let image = source
                    .png_data()
                    .ok()
                    .and_then(|encoded| thumbnail(&encoded, size));
                let _ = tx.send(image);
                ctx.request_repaint();
            });
        }
        None
    }
}

fn thumbnail(data: &str, size: [usize; 2]) -> Option<egui::ColorImage> {
    let rgba = media::pixels(data, size).ok()?;
    let [width, height] = size;
    let max = width.max(height);
    if max <= SIDE {
        return Some(egui::ColorImage::from_rgba_unmultiplied(size, &rgba));
    }
    let w = (width * SIDE / max).max(1);
    let h = (height * SIDE / max).max(1);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = y * height / h * width;
        for x in 0..w {
            let at = 4 * (row + x * width / w);
            out.extend_from_slice(&rgba[at..at + 4]);
        }
    }
    Some(egui::ColorImage::from_rgba_unmultiplied([w, h], &out))
}

#[test]
fn thumbnail_dimensions_are_checked_and_bounded() {
    let png = media::encode([960, 12], &vec![255; 960 * 12 * 4]).unwrap();
    let clip = media::image_clip(&png).unwrap();
    let encoded = clip.png().unwrap();
    assert_eq!(thumbnail(encoded, [960, 12]).unwrap().size, [480, 6]);
    assert!(thumbnail(encoded, [960, 13]).is_none());
    let mut cache = Cache::default();
    let ctx = egui::Context::default();
    let legacy = Clip {
        kind: super::Kind::Image,
        text: "inert.png".into(),
        ..Default::default()
    };
    assert!(cache.get(&ctx, 0, &legacy).is_none());
    assert!(cache.work.is_none());
}
