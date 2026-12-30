//! Ephemeral control state. The socket never selects a persistence path.
use super::{FILTERS, Launcher, Snapshot, Value, centi, json};

#[derive(Default, Debug, Clone)]
pub struct Scene {
    pub view: Snapshot,
    pub actions: bool,
    pub script: Option<String>,
    pub inspect: Option<usize>,
}

impl Scene {
    pub fn current(app: &Launcher) -> Option<Self> {
        let view = Snapshot::decode(app.options.get("_dev_view")?.as_str()?)?;
        (view.mode == app.mode).then(|| Self {
            view,
            script: app
                .options
                .get("_dev_script")
                .and_then(Value::as_str)
                .map(str::to_owned),
            inspect: app
                .options
                .get("_dev_inspect")
                .and_then(Value::as_u64)
                .and_then(|i| usize::try_from(i).ok()),
            actions: app.options.get("_dev_actions").is_some_and(|v| v == true),
        })
    }

    pub fn update(
        &mut self,
        app: &mut Launcher,
        raw: &str,
        private: bool,
    ) -> Result<Value, String> {
        let request: Value = serde_json::from_str(raw).map_err(|_| "invalid scene")?;
        let fields = request.as_object().ok_or("expected scene fields")?;
        let mut next = self.clone();
        let s = &mut next.view;
        if s.mode != app.mode {
            s.mode = app.mode.clone();
            s.files = app.mode == "file";
            s.query.clear();
            s.selected = 0;
            next.actions = false;
            next.script = None;
            next.inspect = None;
        }
        let mut origin = (None, None);
        for (key, v) in fields {
            let word = || v.as_str().ok_or("expected text");
            let number = || v.as_u64().ok_or("expected nonnegative integer");
            let point = || {
                v.as_number()
                    .and_then(|x| centi(&x.to_string()))
                    .ok_or("invalid coordinate")
            };
            match key.as_str() {
                "mode" => {
                    let mode = word()?;
                    if !mode.is_empty() {
                        s.mode = match mode {
                            "chat" => "ai",
                            "calc-history" => "history",
                            "onboarding" => "tour",
                            other => other,
                        }
                        .into();
                        s.files = s.mode == "file";
                    }
                }
                "active_script" => {
                    let selector = word()?.trim();
                    if selector.len() > 512 || selector.chars().any(char::is_control) {
                        return Err("invalid script selector".into());
                    }
                    if selector.is_empty() {
                        next.script = None;
                    } else {
                        let name = selector.to_lowercase();
                        if let Some(row) = app.preference_rows().iter().find(|r| {
                            let crate::Action::Script(script) = &r.action else {
                                return false;
                            };
                            r.title.to_lowercase() == name
                                || std::path::Path::new(&script.file)
                                    .file_stem()
                                    .and_then(|x| x.to_str())
                                    .is_some_and(|slug| slug.to_lowercase() == name)
                        }) {
                            next.script = Some(row.key.clone());
                        }
                    }
                }
                "scope" => s.files = word()? == "files",
                "query" => {
                    let q = word()?;
                    if q.len() > 4096 || q.contains('\0') {
                        return Err("invalid query".into());
                    }
                    q.clone_into(&mut s.query);
                    s.cursor = q.len();
                }
                "query_cursor" | "dev_inspect" | "dev_inspect_selected" => {}
                "selected" => s.selected = usize::try_from(number()?).unwrap_or(usize::MAX),
                "scroll_y" => s.scroll = point()?.max(0),
                "win_x" => origin.0 = Some(point()?),
                "win_y" => origin.1 = Some(point()?),
                "panel_h" => s.height = number()?.clamp(56, 460) as u32,
                "clip_filter" => {
                    s.filter = FILTERS
                        .iter()
                        .position(|f| Some(*f) == v.as_str())
                        .ok_or("invalid clipboard filter")?
                }
                "actions_open" => next.actions = v.as_bool().ok_or("expected action state")?,
                _ => return Err("unsupported scene field".into()),
            }
        }
        if let Some(open) = fields.get("dev_inspect") {
            next.inspect = if open.as_bool().ok_or("expected inspector state")? && s.mode == "root"
            {
                next.actions = false;
                Some(
                    usize::try_from(
                        fields
                            .get("dev_inspect_selected")
                            .and_then(Value::as_u64)
                            .unwrap_or_default(),
                    )
                    .unwrap_or(usize::MAX),
                )
            } else {
                None
            };
        } else if next.actions || s.mode != "root" {
            next.inspect = None;
        }
        if let Some(cursor) = fields.get("query_cursor") {
            let index = cursor.as_u64().ok_or("invalid cursor")?;
            s.cursor = usize::try_from(index).unwrap_or(usize::MAX);
        }
        s.cursor = s.query.floor_char_boundary(s.cursor);
        if let (Some(x), Some(y)) = origin {
            s.origin = Some((x, y));
        }
        if s.mode == "root" && s.files {
            s.mode = "file".into();
        } else if s.mode == "file" && !s.files {
            s.mode = "root".into();
        }
        if s.mode != "root" {
            next.script = None;
        }
        app.set_mode(&s.mode)?;
        let count = app.search(&s.query, 50).len();
        s.selected = s.selected.min(count.saturating_sub(1));
        let query = if private || app.demo {
            &s.query
        } else {
            "<redacted:live-clipboard>"
        };
        let result = json!({"mode":s.mode,"query":query,"selected":s.selected,"panel_h":s.height,"has_origin":s.origin.is_some()});
        *self = next;
        Ok(result)
    }
}

#[test]
fn partial_scene_changes_are_atomic_and_byte_aligned() {
    let mut app = Launcher::new(Default::default(), true);
    let mut scene = Scene::default();
    let request = json!({"mode":"emoji","query":"東京","query_cursor":4,"selected":9999,
        "win_x":-12.25,"win_y":10,"scroll_y":1.25,"panel_h":800,"actions_open":true});
    let value = scene.update(&mut app, &request.to_string(), false).unwrap();
    assert_eq!(scene.view.cursor, 3);
    assert_eq!(scene.view.scroll, 125);
    assert_eq!(scene.view.origin, Some((-1225, 1000)));
    assert_eq!(value["panel_h"], 460);
    assert_eq!(value["selected"], 0);
    assert!(scene.actions);
    assert!(
        scene
            .update(&mut app, r#"{"mode":"root","query":false}"#, false)
            .is_err()
    );
    assert_eq!(app.mode, "emoji");
    assert_eq!(scene.view.query, "東京");
    app.demo = false;
    let value = scene
        .update(&mut app, r#"{"mode":"ai","query":"example"}"#, false)
        .unwrap();
    assert_eq!(value["query"], "<redacted:live-clipboard>");
}

#[test]
fn staged_script_selects_catalog_entries_without_running_them() {
    let mut app = Launcher::new(Default::default(), true);
    let root = std::env::temp_dir().join(format!("silex-stage-{}", getrandom::u64().unwrap()));
    let folder = root.join("config/scripts");
    crate::private_dir(&folder).unwrap();
    std::fs::write(
        folder.join("my-tool.sh"),
        "# @raycast.title Fixture\n# @raycast.argument1 {}\nexit 1",
    )
    .unwrap();
    let item = crate::scripts::catalog(&root).pop().unwrap();
    std::fs::remove_dir_all(&root).unwrap();
    app.add(
        "script",
        "Fixture",
        "my-tool.sh",
        crate::Action::Script(item.into()),
        "",
    );
    let mut session = crate::automation::Session {
        socket_policy: Some(false),
        ..Default::default()
    };
    for (name, active) in [
        ("MY-tool", true),
        ("unknown", true),
        ("", false),
        ("fixture", true),
        ("", false),
        ("../my-tool", false),
    ] {
        let data = json!({"active_script":name,"query":"test"}).to_string();
        let response = session
            .execute(&mut app, &["dev.set".into(), data])
            .unwrap();
        assert!(!response.to_string().contains("my-tool.sh"));
        let scene = Scene::current(&app).unwrap();
        assert_eq!(
            scene.script.as_deref(),
            active.then_some("script:my-tool.sh")
        );
    }
}
