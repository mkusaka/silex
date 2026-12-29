//! Per-launch overrides. Never write these options to the user's profile.
use silex::Launcher;
#[derive(Default, Debug)]
pub struct Start {
    pub roots: Vec<String>,
    pub query: String,
    pub render: Option<String>,
    mode: String,
    pub downs: usize,
    pub pin: bool,
    pub actions: bool,
    pub ticks: Option<usize>,
    glass: Option<String>,
    hotkey: Option<String>,
    hidden: bool,
    resident: bool,
    lesson: usize,
    thread: bool,
}
impl Start {
    pub fn parse(&mut self, args: &mut Vec<String>) -> Result<bool, String> {
        let Some(flag) = args.first().cloned() else {
            return Ok(false);
        };
        let mut value = || {
            if args.len() >= 2 {
                Ok(args.remove(1))
            } else {
                Err(format!("missing value for {flag}"))
            }
        };
        match flag.as_str() {
            "--root" => {
                let root = value()?;
                if root.contains(['\r', '\n']) || !std::path::Path::new(&root).is_absolute() {
                    return Err("root must be an absolute directory".into());
                }
                self.roots.push(root);
            }
            "--mode" | "--headless-mode" => self.mode = value()?,
            "--show" | "--toggle" => self.hidden = false,
            "--hidden" | "--background" => self.hidden = true,
            "--resident" | "--pin-dev" => self.resident = true,
            "--knobs" => self.mode = "glass".into(),
            "--hotkey" => self.hotkey = Some(value()?),
            "--glass" => {
                let name = value()?;
                if !matches!(
                    name.as_str(),
                    "mist" | "dusk" | "obsidian" | "carbon" | "solid"
                ) {
                    return Err("unknown glass preset".into());
                }
                self.glass = Some(name);
            }
            "--blood" => self.thread = true,
            "--onboarding" => self.mode = "tour".into(),
            "--onboarding-step" => {
                self.lesson = value()?
                    .parse::<usize>()
                    .ok()
                    .filter(|n| (1..=4).contains(n))
                    .ok_or("expected lesson 1 through 4")?
                    - 1;
                self.mode = "tour".into();
            }
            "--headless-render" => self.render = Some(value()?),
            "--headless-query" => self.query = value()?,
            "--headless-downs" => {
                self.downs = value()?.parse().map_err(|_| "expected selection count")?
            }
            "--headless-ticks" => {
                self.ticks = Some(
                    value()?
                        .parse::<usize>()
                        .ok()
                        .filter(|n| *n <= 720)
                        .ok_or("expected 0 to 720 ticks")?,
                )
            }
            "--headless-pin" => self.pin = true,
            "--headless-actions" => self.actions = true,
            _ => return Ok(false),
        }
        args.remove(0);
        Ok(true)
    }
    pub fn apply(&self, app: &mut Launcher) -> Result<(), String> {
        let mode = match self.mode.as_str() {
            "" => "root",
            "chat" => "ai",
            "studio3d" | "3d" | "app-icon" | "app_icon" | "icon" => "shell",
            "onboarding" => "tour",
            "files" => "file",
            "camera" | "audio" | "bluetooth" | "speedtest" => {
                app.options
                    .insert("_overlay".into(), self.mode.clone().into());
                "root"
            }
            x => x,
        };
        app.set_mode(mode)?;
        if app.demo && self.thread {
            app.options.insert("app_icon_thread".into(), true.into());
        }
        for (key, v) in [("glass.preset", &self.glass), ("_hotkey", &self.hotkey)] {
            if let Some(v) = v {
                app.options.insert(key.into(), v.clone().into());
            }
        }
        for (key, v) in [("_hidden", self.hidden), ("_resident", self.resident)] {
            if v {
                app.options.insert(key.into(), true.into());
            }
        }
        if self.lesson > 0 {
            app.options.insert("_lesson".into(), self.lesson.into());
        }
        Ok(())
    }
}
#[test]
fn launch_flags_preserve_quoted_terms_and_reject_bad_ranges() {
    let mut s = Start::default();
    let mut args = vec![
        "--headless-query".into(),
        "two words".into(),
        "--headless-downs".into(),
        "4".into(),
        "--headless-pin".into(),
        "--onboarding-step".into(),
        "3".into(),
        "ctl".into(),
    ];
    while s.parse(&mut args).unwrap() {}
    assert_eq!(args, ["ctl"]);
    assert_eq!(s.query, "two words");
    assert!(s.pin);
    assert_eq!(s.downs, 4);
    assert_eq!(s.lesson, 2);
    for (flag, value) in [
        ("--root", "relative"),
        ("--headless-ticks", "999999"),
        ("--onboarding-step", "0"),
    ] {
        assert!(s.parse(&mut vec![flag.into(), value.into()]).is_err());
    }
}
