//! Session state for both standard I/O and the local desktop transport.
use crate::{Action, Launcher};
use serde_json::{Value, json};
use std::collections::VecDeque;
type Capture = fn(&Launcher, &std::path::Path) -> Result<(), String>;
#[derive(Default)]
pub struct Session {
    /// Set by the daemon owner at startup. Remote requests cannot change it.
    pub socket_policy: Option<bool>,
    pub visible: bool,
    pub quit: bool,
    pub toast: Option<String>,
    pub log: VecDeque<String>,
    pub capture: Option<Capture>,
}
pub fn pin_panel(app: &mut Launcher, mode: &str) -> bool {
    let pinned = match mode.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "1" => true,
        "off" | "false" | "0" => false,
        _ => !app.options.contains_key("_pin_dev"),
    };
    if pinned {
        app.options.insert("_pin_dev".into(), true.into());
    } else {
        app.options.remove("_pin_dev");
    }
    pinned
}
impl Session {
    pub fn execute(&mut self, app: &mut Launcher, args: &[String]) -> Result<Value, String> {
        self.execute_with_navigation(app, args)
            .map(|(value, _)| value)
    }

    /// The desktop consumes the optional query synchronously. Neither the
    /// transport envelope nor the session log retains the requested text.
    pub fn execute_with_navigation(
        &mut self,
        app: &mut Launcher,
        args: &[String],
    ) -> Result<(Value, Option<String>), String> {
        let cmd = args.first().ok_or("missing command")?.as_str();
        let previous = app.mode.clone();
        let mut navigation = None;
        let result = self.apply(app, args, &mut navigation).map(|mut value| {
            if cmd != "dev.set" && (previous != app.mode || navigation.is_some()) {
                app.options.remove("_dev_view");
                app.options.remove("_dev_script");
                app.options.remove("_dev_actions");
                app.options.remove("_dev_inspect");
            }
            if self.socket_policy == Some(false) && !app.demo {
                let rows = if value.is_array() {
                    value.as_array_mut()
                } else {
                    value.get_mut("rows").and_then(Value::as_array_mut)
                };
                if let Some(rows) = rows {
                    rows.retain(|row| {
                        !matches!(
                            row["kind"].as_str(),
                            Some("clipboard" | "snippet" | "contact")
                        )
                    });
                }
            }
            value
        });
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
        result.map(|value| (value, navigation))
    }
    fn apply(
        &mut self,
        app: &mut Launcher,
        args: &[String],
        navigation: &mut Option<String>,
    ) -> Result<Value, String> {
        let cmd = args[0].as_str();
        let a = &args[1..];
        let allow = app.demo || self.socket_policy == Some(true);
        let gate = "privacy_gate: pass --allow-private at daemon startup or use --demo";
        if !allow
            && self.socket_policy.is_some()
            && (cmd == "snippets.list"
                || matches!(cmd, "inspect" | "tree" | "screenshot")
                    && matches!(
                        a.first()
                            .filter(|_| cmd != "screenshot")
                            .map_or(app.mode.as_str(), String::as_str),
                        "clipboard"
                            | "snippets"
                            | "history"
                            | "contacts"
                            | "ai"
                            | "schedule"
                            | "translate"
                            | "storage"
                    ))
        {
            return Err(gate.into());
        }
        match cmd {
            "open" | "open-url" | "open_url" => {
                let (receipt, query) = crate::control::open_url(app, a)?;
                self.visible = true;
                *navigation = Some(query);
                Ok(receipt)
            }
            "reload-shaders" | "reload_shaders" if self.socket_policy.is_some() => {
                let dir = app
                    .options
                    .get("_shader_dir")
                    .and_then(|s| s.as_str())
                    .ok_or("start the desktop with --shader-dir")?
                    .to_owned();
                match a {
                    [] => {}
                    [flag, requested]
                        if flag == "--dir"
                            && std::path::Path::new(requested) == std::path::Path::new(&dir) => {}
                    _ => return Err("shader directory must match the launch option".into()),
                }
                if !app.options.contains_key("_shader_desktop") {
                    return Err("live reload requires the desktop".into());
                }
                app.options.insert("_shader_reload".into(), true.into());
                Ok(json!({"queued":true,"ui":true,"ui_dir":dir}))
            }
            "dev.set" if self.socket_policy.is_some() && a.len() == 1 => {
                let mut scene = crate::dev_session::Scene::current(app).unwrap_or_default();
                let value = scene.update(app, &a[0], allow)?;
                app.options
                    .insert("_dev_view".into(), scene.view.encode().into());
                app.options
                    .insert("_dev_actions".into(), scene.actions.into());
                if let Some(key) = scene.script {
                    app.options.insert("_dev_script".into(), key.into());
                } else {
                    app.options.remove("_dev_script");
                }
                if let Some(index) = scene.inspect {
                    app.options.insert("_dev_inspect".into(), index.into());
                } else {
                    app.options.remove("_dev_inspect");
                }
                Ok(value)
            }
            "mode" if allow && a.first().is_some_and(|x| x == "clipboard") => {
                app.set_mode("clipboard")?;
                self.visible |= a.get(1).is_some_and(|v| v == "true");
                Ok(json!({"mode":app.mode}))
            }
            "inspect" | "tree" if a.first().unwrap_or(&app.mode) == "clipboard" => {
                if !allow {
                    return Err(gate.into());
                }
                let rows = if app.options.get("clipboard.enabled") == Some(&Value::Bool(false)) {
                    Vec::new()
                } else {
                    let history = if app.demo {
                        crate::clipboard::demo::samples(0)
                    } else {
                        crate::clipboard::snapshot(&app.home.join("share"))?
                    };
                    history
                        .items
                        .into_iter()
                        .take(10)
                        .map(|clip| {
                            let title = if clip.kind == crate::clipboard::Kind::Image {
                                format!("Image · {} × {}", clip.width, clip.height)
                            } else {
                                clip.text.chars().take(256).collect()
                            };
                            json!({"kind":"clipboard","title":title,"pinned":clip.pinned})
                        })
                        .collect()
                };
                Ok(json!({"mode":"clipboard","rows":rows}))
            }
            "status" | "state" => {
                let mut state = crate::control::dispatch(app, args)?;
                state["visible"] = json!(self.visible);
                state["pinned"] = json!(app.options.contains_key("_pin_dev"));
                state["shader_reload_gen"] = app
                    .options
                    .get("_shader_gen")
                    .cloned()
                    .unwrap_or_else(|| json!(0));
                state["running"] = json!(!self.quit);
                state["items"] = json!(app.preference_rows().len());
                if self.socket_policy.is_some() {
                    let mut counts = [0usize; 4];
                    for row in app.preference_rows() {
                        match row.kind {
                            "app" => counts[0] += 1,
                            "file" => counts[1] += 1,
                            "quicklink" => counts[2] += 1,
                            "snippet" => counts[3] += 1,
                            _ => {}
                        }
                    }
                    state["channel"] = json!("stable");
                    for (key, count) in ["apps", "files", "quicklinks", "snippets"]
                        .into_iter()
                        .zip(counts)
                    {
                        state[key] = json!(count);
                    }
                    // Status should not load private history in a restricted session.
                    state["clipboard_count"] =
                        if app.options.get("clipboard.enabled") == Some(&Value::Bool(false)) {
                            json!(0)
                        } else if app.demo {
                            json!(crate::clipboard::demo::samples(0).items.len())
                        } else if allow {
                            json!(
                                crate::clipboard::snapshot(&app.home.join("share"))
                                    .ok()
                                    .map(|h| h.items.len())
                            )
                        } else {
                            Value::Null
                        };
                }
                Ok(state)
            }
            "pin" if self.socket_policy.is_some() => {
                let pinned = pin_panel(app, a.first().map_or("", String::as_str));
                Ok(json!({"pinned":pinned}))
            }
            "show" | "hide" | "toggle" => {
                self.visible = cmd == "show" || (cmd == "toggle" && !self.visible);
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
                    // Match desktop reindexing. Demo catalogs are in memory and
                    // a reload must retain their selected fixture and edits.
                    Action::Reload if app.demo => {}
                    Action::Reload => *app = Launcher::new(app.home.clone(), false),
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
    fn reload_preserves_the_selected_demo_catalog_and_local_edits() {
        for synthetic in [false, true] {
            let mut session = Session::default();
            let mut app = Launcher::demo_catalog(Default::default(), synthetic);
            app.profile
                .set_alias("command:clipboard", "localclip")
                .unwrap();
            let pins = app.profile.pins().to_vec();
            for title in ["Reload Applications", "Reload Scripts"] {
                session
                    .execute(&mut app, &["run".into(), title.into()])
                    .unwrap();
                assert_eq!(app.profile.pins(), pins);
                assert_eq!(app.search("localclip", 1)[0].key, "command:clipboard");
                assert_eq!(
                    app.preference_rows()
                        .iter()
                        .any(|row| row.key == "app:Slack.app"),
                    !synthetic
                );
            }
        }
    }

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

#[test]
fn socket_can_only_reload_the_configured_desktop_shader_directory() {
    let mut app = Launcher::new(Default::default(), true);
    let mut session = Session {
        socket_policy: Some(false),
        ..Default::default()
    };
    let command = ["reload-shaders".into()];
    assert!(session.execute(&mut app, &command).is_err());
    app.options.insert("_shader_dir".into(), "example".into());
    assert!(session.execute(&mut app, &command).is_err());
    app.options.insert("_shader_desktop".into(), true.into());
    assert!(
        session
            .execute(
                &mut app,
                &["reload-shaders".into(), "--dir".into(), "other".into()]
            )
            .is_err()
    );
    assert!(!app.options.contains_key("_shader_reload"));
    assert_eq!(session.execute(&mut app, &command).unwrap()["queued"], true);
    assert!(app.options.contains_key("_shader_reload"));
}
