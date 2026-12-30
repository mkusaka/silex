//! Device discovery runs outside the launcher. A snapshot replaces only
//! commands belonging to the same provider, leaving ordinary commands intact.
use crate::{
    Action, Launcher, Row,
    native::devices::Snapshot,
    search::{Field, Item},
};
impl Launcher {
    pub fn replace_devices(&mut self, audio: bool, data: &Snapshot) {
        let (prefix, panel) = if audio {
            ("audio:", "audio")
        } else {
            ("bt:", "bluetooth")
        };
        self.rows.retain(|row| !row.key.starts_with(prefix));
        self.index.0.retain(|item| !item.id.starts_with(prefix));
        let mut unique = std::collections::HashSet::new();
        for command in data.commands() {
            if !command.key.starts_with(prefix) || !unique.insert(command.key.clone()) {
                continue;
            }
            let mut item = Item::new(&command.key, &command.title);
            item.keywords = command
                .keywords
                .split_whitespace()
                .map(Field::new)
                .collect();
            self.index.0.push(item);
            self.rows.push(Row {
                key: command.key,
                title: command.title,
                detail: command.detail,
                kind: "command",
                action: Action::Native(panel),
            });
        }
        debug_assert_eq!(self.rows.len(), self.index.0.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replaces_only_its_own_rows() {
        let mut app = Launcher::new(std::path::PathBuf::new(), true);
        let baseline = app.rows.len();
        for _ in 0..2 {
            app.replace_devices(true, &Snapshot::demo("audio"));
            app.replace_devices(false, &Snapshot::demo("bluetooth"));
            assert_eq!(app.rows.len(), baseline + 19);
            assert!(
                app.search("shure", 12)
                    .iter()
                    .any(|r| r.key.starts_with("audio:in:"))
            );
            assert!(
                app.search("AirPods", 12)
                    .iter()
                    .any(|r| r.key.starts_with("bt:disconnect:"))
            );
        }
        app.replace_devices(true, &Snapshot::default());
        assert_eq!(app.rows.len(), baseline + 12);
        app.replace_devices(false, &Snapshot::default());
        assert_eq!(app.rows.len(), baseline);
    }
}
