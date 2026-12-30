//! Explicit local invocation only. The protocol handlers pass one URL,
//! never this subcommand. Resolve actions from the built-in catalog.
use silex::{Action, Launcher};

pub fn run(mut app: Launcher, url: &str) -> Result<(), String> {
    if !app.demo {
        silex::links::check_platform(url)?;
    }
    let row = app
        .background_command(url)
        .ok_or("not an available background command")?;
    if app.demo {
        println!("{}", row.key);
        return Ok(());
    }
    match row.action {
        Action::Layout(cmd) => {
            let gap = app
                .options
                .get("window_gaps")
                .and_then(|v| v.as_u64())
                .unwrap_or_default();
            silex::windows::cli(&[cmd.to_owned(), "--gap".into(), gap.to_string()])?;
        }
        Action::Media(key) => silex::media::run(key)?,
        Action::Native(key) if !silex::native::requires_confirmation(key) => {
            silex::native::run(key)?;
        }
        Action::Reload => {
            if let Some(scan) = app.scan_job(false) {
                let update = scan();
                if !app.install_scan(update) {
                    return Err("catalog changed while scanning".into());
                }
            }
        }
        #[cfg(feature = "desktop")]
        Action::Celebrate => {
            app.set_mode("root")?;
            app.options.insert("_celebrate_link".into(), true.into());
            return crate::desktop::show(app, String::new());
        }
        _ => return Err("action unavailable for background links".into()),
    }
    Ok(())
}

#[test]
fn every_background_target_is_a_reversible_builtin() {
    let app = Launcher::new(Default::default(), true);
    let mut count = 0;
    for line in include_str!("control/offline/discovery.tsv")
        .lines()
        .filter(|line| line.ends_with("\trun"))
    {
        let name = line
            .split('\t')
            .nth(2)
            .unwrap()
            .strip_prefix("cmd:")
            .unwrap();
        let row = app
            .background_command(&format!("switchblade://command/{name}"))
            .unwrap_or_else(|| panic!("{name}"));
        match row.action {
            Action::Layout(_) | Action::Media(_) | Action::Celebrate | Action::Reload => {}
            Action::Native(key) => assert!(!silex::native::requires_confirmation(key)),
            _ => panic!("{name}"),
        }
        count += 1;
    }
    assert_eq!(count, 46);
}
