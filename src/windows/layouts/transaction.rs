use super::*;

pub(super) fn live() -> Result<Snapshot> {
    #[cfg(target_os = "macos")]
    {
        super::mac::request(None)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Live layouts require macOS.".into())
    }
}

impl Snapshot {
    fn locate(&self, source: &Window) -> Result<&Window> {
        self.windows
            .iter()
            .find(|w| w.same(source) && self.eligible(w))
            .ok_or_else(|| STALE.to_owned())
    }
    fn settle(&self, change: &Change, tolerance: i64) -> Result<Window> {
        let found = self.locate(&change.source)?;
        if !close(found.frame, change.target, tolerance)
            || nearest(&self.screens, found.frame)? != nearest(&self.screens, change.target)?
        {
            return Err(STALE.into());
        }
        Ok(found.clone())
    }
    fn simulate(&mut self, change: Option<&Change>) -> Result<Snapshot> {
        if let Some(change) = change {
            let current = self.locate(&change.source)?;
            if !close(current.frame, change.source.frame, 1) {
                return Err(STALE.into());
            }
            self.windows
                .iter_mut()
                .find(|w| w.same(&change.source))
                .ok_or(STALE)?
                .frame = change.target;
        }
        Ok(self.clone())
    }
}

fn transact(
    original: &Snapshot,
    preview: &Preview,
    mut request: impl FnMut(Option<&Change>) -> Result<Snapshot>,
) -> Result<(Snapshot, Vec<Change>)> {
    let mut fresh = request(None)?;
    if fresh.screens != original.screens || preview.changes.is_empty() {
        return Err(STALE.into());
    }
    for change in &preview.changes {
        let current = fresh.locate(&change.source)?;
        if !close(current.frame, change.source.frame, 1)
            || fresh
                .candidates(&current.bundle)
                .iter()
                .map(|w| w.wid)
                .ne(original.candidates(&current.bundle).iter().map(|w| w.wid))
        {
            return Err(STALE.into());
        }
    }
    let mut attempts = Vec::new();
    let result = (|| -> Result<Vec<Change>> {
        for change in &preview.changes {
            attempts.push((change, None));
            fresh = request(Some(change))?;
            if let Ok(found) = fresh.locate(&change.source) {
                attempts.last_mut().expect("attempt recorded").1 = Some(found.frame);
            }
            if fresh.screens != original.screens {
                return Err(STALE.into());
            }
            fresh.settle(change, 32)?;
        }
        preview
            .changes
            .iter()
            .map(|change| {
                let source = fresh.settle(change, 32)?;
                Ok(Change {
                    source,
                    target: change.source.frame,
                })
            })
            .collect()
    })();
    match result {
        Ok(revert) => Ok((fresh, revert)),
        Err(_) => {
            // A failing host call can already have moved or resized its target.
            // Re-observe it too, and never substitute a different window.
            let mut failures = 0;
            for (change, settled) in attempts.into_iter().rev() {
                let mut reverse = || -> Result<()> {
                    let current = request(None)?;
                    if current.screens != original.screens {
                        return Err(STALE.into());
                    }
                    let source = current.locate(&change.source)?.clone();
                    let target = change.source.frame;
                    if close(source.frame, target, 1) {
                        return Ok(());
                    }
                    // Avoid reverting a manual edit. A timed-out resize may
                    // have changed size without reaching the position write.
                    let partial = Rect {
                        w: change.target.w,
                        h: change.target.h,
                        ..target
                    };
                    let plausible = match settled {
                        Some(applied) => close(source.frame, applied, 8),
                        None => {
                            close(source.frame, change.target, 32)
                                || close(source.frame, partial, 32)
                        }
                    };
                    if !plausible {
                        return Err(STALE.into());
                    }
                    let restore = Change { source, target };
                    request(Some(&restore))?.settle(&restore, 8)?;
                    Ok(())
                };
                if reverse().is_err() {
                    failures += 1;
                }
            }
            if failures == 0 {
                Err("Placement failed. Previous frames restored.".into())
            } else {
                Err(format!(
                    "Placement failed. Could not verify restoration of {failures} window(s)."
                ))
            }
        }
    }
}

impl Layouts {
    pub fn refresh(&mut self) -> Result<()> {
        if let Some(config) = &self.config {
            let (source, saved) = store::read(config)?;
            self.snapshot = live()?;
            self.version = Default::default();
            self.source = source;
            self.saved = saved;
        }
        Ok(())
    }
    pub fn can_restore(&self) -> bool {
        !self.groups.is_empty()
    }
    pub fn restore(&self) -> Result<Preview> {
        let mut result = Preview {
            version: self.version.clone(),
            restore: true,
            ..Default::default()
        };
        for change in self.groups.last().ok_or("No previous layout.")? {
            let source = self.snapshot.locate(&change.source)?.clone();
            if !close(source.frame, change.source.frame, 8) {
                return Err(STALE.into());
            }
            let display = self.snapshot.screens[nearest(&self.snapshot.screens, change.target)?];
            result.changes.push(Change {
                source,
                target: change.target.clamp(display),
            });
        }
        Ok(result)
    }
    pub fn execute(&mut self, preview: &Preview) -> Result<()> {
        if !std::sync::Arc::ptr_eq(&self.version, &preview.version) {
            return Err(STALE.into());
        }
        self.version = Default::default();
        let mut demo = self.snapshot.clone();
        let (snapshot, revert) = transact(&self.snapshot, preview, |change| {
            if self.config.is_none() {
                return demo.simulate(change);
            }
            #[cfg(target_os = "macos")]
            {
                super::mac::request(change)
            }
            #[cfg(not(target_os = "macos"))]
            {
                Err(STALE.into())
            }
        })?;
        self.snapshot = snapshot;
        if preview.restore {
            self.groups.pop();
        } else {
            if self.groups.len() >= 16 {
                self.groups.remove(0);
            }
            self.groups.push(revert);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_second_move_reverses_partial_changes_in_reverse_order() {
        for fail_mode in ["rejected", "partial", "clamped", "unrecoverable"] {
            let state = Layouts::demo();
            let initial = &state.snapshot;
            let pair = state.pair(0, 1, 8).unwrap();
            let mut mock = initial.clone();
            let mut sent = vec![];
            let err = transact(initial, &pair, |change| {
                if let Some(c) = change {
                    sent.push(c.source.wid);
                    if sent.len() == 2 {
                        if fail_mode == "rejected" {
                            return Err("refused".into());
                        }
                        mock.simulate(change)?;
                        if fail_mode == "clamped" {
                            mock.windows[0].frame.w -= 90;
                            return Ok(mock.clone());
                        }
                        return Err("interrupted".into());
                    }
                    if fail_mode == "unrecoverable" && sent.len() == 3 {
                        return Err("refused".into());
                    }
                }
                mock.simulate(change)
            })
            .unwrap_err();
            if fail_mode == "unrecoverable" {
                assert!(err.contains("Could not verify"));
                assert_eq!(mock.windows[1], initial.windows[1]);
            } else {
                assert_eq!(&mock, initial);
                assert!(err.contains("restored"));
            }
            if fail_mode == "rejected" {
                assert_eq!(sent, [102, 101, 102]);
            } else {
                assert_eq!(sent, [102, 101, 101, 102]);
            }
        }
    }
}
