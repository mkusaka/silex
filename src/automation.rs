//! Session state for both standard I/O and the local desktop transport.
use crate::{Action, Launcher};
use serde_json::{Value, json};
use std::collections::VecDeque;
type Capture = fn(&Launcher, &std::path::Path) -> Result<(), String>;
#[derive(Default)]
pub struct Session {
    pub visible: bool,
    pub quit: bool,
    pub toast: Option<String>,
    pub log: VecDeque<String>,
    pub capture: Option<Capture>,
}
impl Session {
    pub fn execute(&mut self, app: &mut Launcher, args: &[String]) -> Result<Value, String> {
        let cmd = args.first().ok_or("missing command")?.as_str();
        let result = self.apply(app, args);
        if cmd != "logs.tail" {
            if self.log.len() >= 256 {
                self.log.pop_front();
            }
            let label = if cmd.len() <= 32
                && cmd
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c == b'.' || c == b'-')
            {
                cmd
            } else {
                "request"
            };
            self.log.push_back(format!(
                "{} {}",
                if result.is_ok() { "ok" } else { "error" },
                if result.is_ok() { label } else { "request" }
            ));
        }
        result
    }
    fn apply(&mut self, app: &mut Launcher, args: &[String]) -> Result<Value, String> {
        let cmd = args[0].as_str();
        let a = &args[1..];
        match cmd {
            "status" | "state" => {
                let mut state = crate::control::dispatch(app, args)?;
                state["visible"] = json!(self.visible);
                state["running"] = json!(!self.quit);
                state["items"] = json!(app.preference_rows().len());
                Ok(state)
            }
            "show" | "hide" => {
                self.visible = cmd == "show";
                Ok(json!({"visible":self.visible}))
            }
            "quit" => {
                self.quit = true;
                Ok(json!({"running":false}))
            }
            "logs.tail" => {
                let n = a
                    .first()
                    .map(|v| v.parse::<usize>())
                    .transpose()
                    .map_err(|_| "invalid limit")?
                    .unwrap_or(50)
                    .min(256);
                let lines = self
                    .log
                    .iter()
                    .skip(self.log.len().saturating_sub(n))
                    .cloned()
                    .collect::<Vec<_>>();
                if a.get(1).is_some_and(|s| s == "true") {
                    self.log.clear();
                }
                Ok(json!({"lines":lines}))
            }
            "toast" => {
                let message = a.first().ok_or("missing message")?;
                if message.is_empty()
                    || message.len() > 1024
                    || message.chars().any(char::is_control)
                {
                    return Err("invalid toast".into());
                }
                self.toast = Some(message.clone());
                if a.get(1).is_some_and(|v| v == "true") {
                    self.visible = true
                }
                Ok(json!({"shown":true}))
            }
            "active_tab" => crate::browser::active_tab(app),
            "quicklinks.save_tab" => crate::browser::save_tab(
                app,
                a.first().map_or("", String::as_str),
                a.get(1).map_or("", String::as_str),
            ),
            "screenshot" => {
                let path = std::path::Path::new(a.first().ok_or("missing path")?);
                if !path.is_absolute() || path.extension().is_none_or(|e| e != "png") {
                    return Err("expected absolute PNG path".into());
                }
                self.capture.ok_or("capture feature unavailable")?(app, path)?;
                Ok(json!({"width":1500,"height":920,"path":path}))
            }
            "run" => {
                let q = a
                    .first()
                    .filter(|q| !q.trim().is_empty())
                    .ok_or("empty command")?;
                let row = app
                    .preference_rows()
                    .iter()
                    .filter(|r| r.key == *q || r.title.eq_ignore_ascii_case(q))
                    .min_by_key(|r| (r.key != *q, r.kind != "command"))
                    .cloned()
                    .or_else(|| app.search(q, 1).pop())
                    .ok_or("no match")?;
                match &row.action {
                    Action::Mode(m) if !matches!(m.as_str(), "clipboard" | "history") => {
                        app.set_mode(m)?
                    }
                    Action::Open(target)
                        if !app.demo && matches!(row.kind, "app" | "quicklink") =>
                    {
                        crate::platform::open(target)?
                    }
                    Action::Reload => *app = Launcher::new(app.home.clone(), app.demo),
                    _ => return Err("operation requires explicit desktop activation".into()),
                }
                if a.get(1).is_some_and(|v| v == "true") {
                    self.visible = true
                }
                Ok(json!({"key":row.key,"mode":app.mode}))
            }
            "mode" => {
                let value = crate::control::dispatch(app, args)?;
                if a.get(1).is_some_and(|v| v == "true") {
                    self.visible = true
                }
                Ok(value)
            }
            "inspect" if !a.is_empty() => {
                let old = app.mode.clone();
                if matches!(a[0].as_str(), "clipboard" | "history") {
                    return Err("private view requires desktop".into());
                }
                app.set_mode(&a[0])?;
                let answer = crate::control::dispatch(app, &["inspect".into()]);
                app.mode = old;
                answer
            }
            _ => crate::control::dispatch(app, args),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_precedes_same_named_application() {
        let mut session = Session::default();
        let mut app = Launcher::new(Default::default(), true);
        session
            .execute(&mut app, &["run".into(), "Calculator".into()])
            .unwrap();
        assert_eq!(app.mode, "calculator");
        for title in [
            "Clipboard",
            "Calculator History",
            "Shut Down",
            "Empty Trash",
            "Restart",
        ] {
            assert!(
                session
                    .execute(&mut app, &["run".into(), title.into()])
                    .is_err()
            );
        }
        assert!(session.log.iter().all(|s| !s.contains("Calculator")));
    }
    #[test]
    fn bounded_diagnostics_exclude_search_and_message_content() {
        let mut session = Session::default();
        let mut app = Launcher::new(Default::default(), true);
        for _ in 0..300 {
            session
                .execute(&mut app, &["toast".into(), "personal message".into()])
                .unwrap();
        }
        assert_eq!(session.log.len(), 256);
        let lines = session
            .execute(&mut app, &["logs.tail".into(), "2".into(), "true".into()])
            .unwrap();
        assert_eq!(lines["lines"], json!(["ok toast", "ok toast"]));
        assert!(session.log.is_empty());
    }
}
