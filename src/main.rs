use silex::{Launcher, control};
use std::{env, path::PathBuf};
#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "hotkeys")]
mod hotkeys;
#[cfg(feature = "desktop")]
mod inspector;
#[cfg(feature = "desktop")]
mod preferences;
fn run() -> Result<(), String> {
    let mut args: Vec<String> = env::args().skip(1).collect();
    let mut socket = None;
    let mut demo = false;
    while let Some(flag) = args.first().map(String::as_str) {
        match flag {
            "--demo" => demo = true,
            "--socket" if args.len() >= 2 => socket = Some(PathBuf::from(args.remove(1))),
            "ctl" => {
                args.remove(0);
                continue;
            }
            "--version" => {
                println!("silex {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" => {
                println!(
                    "silex [--demo] [ctl search QUERY | ctl status | ctl inspect | ctl pin QUERY | ctl unpin QUERY | mcp | clipboard | ext | plugin | --headless-daemon --socket PATH]"
                );
                return Ok(());
            }
            _ => break,
        }
        args.remove(0);
    }
    let home = env::var_os("SILEX_HOME")
        .or_else(|| env::var_os("SWITCHBLADE_HOME"))
        .map(PathBuf::from)
        .or_else(|| {
            env::var_os("HOME")
                .or_else(|| env::var_os("USERPROFILE"))
                .map(|p| PathBuf::from(p).join(".silex"))
        })
        .ok_or("missing home directory")?;
    if args.first().is_some_and(|s| s == "--headless-daemon") {
        args.remove(0);
        if args.len() == 2 && args[0] == "--socket" {
            socket = Some(PathBuf::from(&args[1]));
        }
        #[cfg(unix)]
        {
            silex::private_dir(&home).map_err(|e| e.to_string())?;
            return control::socket::serve(
                &mut Launcher::new(home.clone(), demo),
                &socket.unwrap_or_else(|| home.join("control.sock")),
            )
            .map_err(|e| e.to_string());
        }
        #[cfg(not(unix))]
        return Err("daemon requires Unix sockets".into());
    }
    if let Some(path) = socket {
        #[cfg(unix)]
        {
            let data = control::socket::request(&path, &args).map_err(|e| e.to_string())?;
            println!("{data}");
            return if data["ok"] == true {
                Ok(())
            } else {
                Err("request failed".into())
            };
        }
        #[cfg(not(unix))]
        {
            drop(path);
            return Err("Unix sockets unavailable".into());
        }
    }
    if let Some((verb, tail)) = args.split_first()
        && verb == "plugin"
    {
        println!("{}", silex::plugin::cli(tail)?);
        return Ok(());
    }
    if let Some((verb, tail)) = args.split_first()
        && matches!(
            verb.as_str(),
            "settings"
                | "monitor"
                | "storage"
                | "import"
                | "clipboard"
                | "ext"
                | "timers"
                | "snippets"
                | "quicklinks"
        )
    {
        if demo {
            return Err("profile writes disabled in demo".into());
        }
        let result = if verb == "settings" {
            silex::settings::cli(tail, &home)
        } else if matches!(verb.as_str(), "monitor" | "storage") {
            silex::system::cli(&args)
        } else if verb == "import" {
            silex::migration::cli(tail, &home.join("config"))
        } else if matches!(verb.as_str(), "quicklinks" | "snippets") {
            silex::productivity::cli(&args, &home.join("config"))
        } else if verb == "timers" {
            silex::timers::cli(tail, &home.join("share"))
        } else if verb == "clipboard" {
            silex::clipboard::cli(tail, &home.join("share"))
        } else {
            silex::extensions::cli(tail, &home.join("config"))
        };
        println!("{}", result?);
        return Ok(());
    }
    let mut app = Launcher::new(home, demo);
    #[cfg(feature = "desktop")]
    if let [link] = args.as_slice()
        && link.contains("://")
    {
        let (mode, q) = silex::links::parse(link)?;
        app.set_mode(&mode)?;
        return desktop::show(app, q);
    }
    match args.first().map(String::as_str) {
        Some("mcp") => control::mcp(&mut app).map_err(|e| e.to_string()),
        None => {
            #[cfg(feature = "desktop")]
            {
                desktop::show(app, String::new())
            }
            #[cfg(not(feature = "desktop"))]
            {
                Err("desktop feature disabled".into())
            }
        }
        _ => {
            let r = control::dispatch(&mut app, &args);
            let failed = r.is_err();
            println!("{}", control::wrap(r));
            if failed {
                Err("command failed".into())
            } else {
                Ok(())
            }
        }
    }
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("silex: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}
