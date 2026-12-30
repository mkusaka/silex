//! The previous foreground invocation can pass one failure to its successor.
//! Never expose filesystem paths, host diagnostics or plugin input on the wire.
use super::{Encoder, SystemTime, UNIX_EPOCH};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct TrapHistory(Arc<Mutex<Option<Failure>>>);

impl TrapHistory {
    /// Reports whether a foreground call trapped without taking the next init record.
    pub fn has_trap(&self) -> bool {
        self.0.lock().is_ok_and(|record| record.is_some())
    }
}

struct Failure {
    identity: Identity,
    info: Info,
}

#[derive(Clone, PartialEq)]
struct Identity {
    directory: std::path::PathBuf,
    generation: Option<u64>,
    fingerprint: String,
}

#[derive(Clone, Copy)]
pub(super) struct Info {
    stage: &'static str,
    used: u64,
    time: u64,
}

impl Info {
    pub(super) fn encode(self, e: &mut Encoder<Vec<u8>>) {
        e.str("trap")
            .unwrap()
            .map(3)
            .unwrap()
            .str("r")
            .unwrap()
            .str(self.stage)
            .unwrap()
            .str("f")
            .unwrap()
            .u64(self.used)
            .unwrap()
            .str("a")
            .unwrap()
            .u64(self.time)
            .unwrap();
    }
}

pub(super) struct Invocation {
    identity: Identity,
    next: TrapHistory,
}

impl Invocation {
    pub(super) fn new(origin: &super::Origin, fingerprint: String, next: TrapHistory) -> Self {
        Self {
            identity: Identity {
                directory: origin.dir.clone(),
                generation: origin.generation,
                fingerprint,
            },
            next,
        }
    }

    pub(super) fn previous(&self, history: TrapHistory) -> Option<Info> {
        history
            .0
            .lock()
            .ok()?
            .take()
            .filter(|f| f.identity == self.identity)
            .map(|f| f.info)
    }

    pub(super) fn record(&self, stage: &'static str, budget: u64, remaining: Option<u64>) {
        if let Ok(mut slot) = self.next.0.lock() {
            *slot = Some(Failure {
                identity: self.identity.clone(),
                info: Info {
                    stage,
                    used: budget.saturating_sub(remaining.unwrap_or(budget)),
                    time: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_millis() as u64,
                },
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_invocation_is_consumed_once_and_only_by_the_same_install() {
        let mut run = Invocation {
            identity: Identity {
                directory: "plugin".into(),
                generation: Some(1),
                fingerprint: "v1".into(),
            },
            next: TrapHistory::default(),
        };
        assert!(!run.next.has_trap());
        run.record("update", 512, Some(12));
        assert!(run.next.has_trap());
        let info = run.previous(run.next.clone()).unwrap();
        assert!(!run.next.has_trap());
        assert_eq!(info.used, 500);
        let mut e = Encoder::new(Vec::new());
        info.encode(&mut e);
        let bytes = e.into_writer();
        let mut d = minicbor::Decoder::new(&bytes);
        assert_eq!(d.str().unwrap(), "trap");
        assert_eq!(d.map().unwrap(), Some(3));
        assert_eq!(d.str().unwrap(), "r");
        assert_eq!(d.str().unwrap(), "update");
        assert_eq!(d.str().unwrap(), "f");
        assert_eq!(d.u64().unwrap(), 500);
        assert_eq!(d.str().unwrap(), "a");
        assert_eq!(d.u64().unwrap(), info.time);
        assert!(run.previous(run.next.clone()).is_none());
        run.record("view", 2, None);
        run.identity.generation = Some(2);
        assert!(run.previous(run.next.clone()).is_none());
        run.record("init", 4, Some(1));
        run.identity.fingerprint = "v2".into();
        assert!(run.previous(run.next.clone()).is_none());
    }
}
