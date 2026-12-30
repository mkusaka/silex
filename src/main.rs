use silex::control;
use std::{env, path::PathBuf};
mod bench_root;
#[cfg(feature = "desktop")]
mod browser_panel;
#[cfg(feature = "desktop")]
mod calc_history;
mod cli_alias;
mod cli_help;
#[cfg(feature = "desktop")]
mod clipboard_os;
mod config_cli;
#[cfg(feature = "desktop")]
mod countdown;
#[cfg(feature = "desktop")]
mod deck;
#[cfg(feature = "desktop")]
mod desktop;
#[cfg(feature = "desktop")]
mod editor;
#[cfg(feature = "desktop")]
mod forecast;
#[cfg(feature = "desktop")]
#[path = "services_panel/chat/highlight.rs"]
mod highlight;
#[cfg(feature = "desktop")]
mod hotkeys;
#[cfg(feature = "desktop")]
mod import_panel;
#[cfg(feature = "desktop")]
mod inspector;
#[cfg(feature = "desktop")]
mod people;
#[cfg(feature = "desktop")]
mod plugin_panel;
#[cfg(feature = "desktop")]
mod preferences;
#[cfg(feature = "desktop")]
mod processes;
#[cfg(feature = "desktop")]
mod quote_panel;
mod run_link;
#[cfg(feature = "desktop")]
mod services_panel;
#[cfg(feature = "desktop")]
mod shell_prefs;
mod startup;
#[cfg(feature = "desktop")]
mod translate_panel;
#[cfg(feature = "desktop")]
mod vision;
fn run() -> Result<(), String> {
    let mut start = startup::Start::default();
    let mut args: Vec<String> = env::args().skip(1).collect();
    #[cfg(feature = "desktop")]
    let bare_launch = args.is_empty() && !cfg!(test) && env::var_os("SILEX_NO_HOTKEY").is_none();
    let mut socket = None;
    let mut allow_private = false;
    let plain_ctl = matches!(args.as_slice(),[cmd,verb,..] if cmd=="ctl" && !verb.starts_with('-'));
    let mut ctl = false;
    let mut demo = false;
    while !args.is_empty() {
        if start.parse(&mut args)? {
            continue;
        }
        let flag = args[0].as_str();
        match flag {
            "--dev" | "--demo" => demo = true,
            "--synthetic-catalog" => {
                demo = true;
                start.synthetic_catalog = true;
            }
            "--allow-private" if !ctl => allow_private = true,
            "--socket" if args.len() >= 2 => socket = Some(PathBuf::from(args.remove(1))),
            "ctl" => {
                ctl = true;
                args.remove(0);
                continue;
            }
            #[cfg(feature = "desktop")]
            "--motion-trace" => {
                return desktop::motion::run(
                    args.get(1)
                        .filter(|s| !s.starts_with('-'))
                        .map_or("all", String::as_str),
                );
            }
            #[cfg(feature = "desktop")]
            "--bench-screens" | "--bench-screens-json" => {
                return desktop::bench::run(flag == "--bench-screens-json");
            }
            "--bench" | "--bench-json" | "--bench-summon" => {
                #[cfg(feature = "desktop")]
                if args
                    .iter()
                    .any(|a| matches!(a.as_str(), "--bench-screens" | "--bench-screens-json"))
                {
                    return desktop::bench::run(args.iter().any(|a| a == "--bench-screens-json"));
                }
                return bench_root::run(&args);
            }
            "--version" | "-V" => {
                println!("silex {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--help" | "-h" if ctl => break,
            "--help" | "-h" => {
                println!(
                    "silex [--demo] [--synthetic-catalog] [COMMAND]\n\nSearch: ctl search QUERY [--limit N], ctl commands, ctl status, ctl inspect\nProfile: migrate-profile SOURCE [--history [--images]] [--hotkeys] [--replace] [--apply], settings, clipboard, quicklinks, snippets, import, timers\nSystem: windows, monitor, storage, schedule, contacts\nOnline: weather, rates, translate\nExtensions: ext, plugin\nOffline update rehearsal: update init | init-signed PUBLIC_KEY | stage | stage-signed PROFILE FILE SHA256 SIGNATURE | stage-release PROFILE CHANNEL TARGET MANIFEST MANIFEST_SIG FILE FILE_SIG | status | status-json | prepare | recover PROFILE | rollback\nAutomation: mcp, --headless-daemon --socket PATH [--allow-private], ctl --socket PATH COMMAND\nDev: --demo --dev-session NAME [inspect | clear | set MODE QUERY [BYTE_CURSOR [SELECTED]] ]\nDesktop: --mode MODE, --onboarding-step N, --root DIR, --glass PRESET, --shader-dir DIR, --lab-gif, --perf, --hotkey CHORD, --background, --resident, --pin-dev, --show, --toggle\nBenchmark: --motion-trace [NAME|all], --bench, --bench-json, --bench-summon, --bench-screens, --bench-screens-json\nCapture: --demo screenshot OUTPUT.png [QUERY | --mode MODE], --demo --headless-render PNG [--headless-query TEXT] [--headless-downs N] [--headless-pin] [--headless-actions] [--headless-ticks N]\n\nRun without a command to open the launcher. Set SILEX_HOME for an isolated profile."
                );
                return Ok(());
            }
            _ => break,
        }
        args.remove(0);
    }
    if let Some(text) = cli_help::topic(ctl, &args)? {
        println!("{text}");
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "config") {
        config_cli::parse(&mut args[1..])?;
    }
    if socket.is_none()
        && let Some(report) = silex::extensions::validate::cli(&args)
    {
        let report = report?;
        print!("{}", report.text);
        return if report.success {
            Ok(())
        } else {
            Err(silex::extensions::validate::REJECTED.into())
        };
    }
    cli_alias::normalize(&mut args)?;
    if let [command, flag, rest @ ..] = args.as_slice()
        && command == "mcp"
        && flag == "--socket"
    {
        let [path] = rest else {
            return Err("mcp --socket requires a single path".into());
        };
        if socket.is_some() || path.is_empty() {
            return Err("mcp requires one nonempty socket path".into());
        }
        socket = Some(PathBuf::from(path));
        args.truncate(1);
    }
    if let [verb, tail @ ..] = args.as_slice()
        && verb == "ai-model"
        && let Some(help) = control::ai_cli::parse(tail)?
    {
        print!("{help}");
        return Ok(());
    }
    if socket.is_none() {
        if let Some(text) = control::ext_cli::text(&args) {
            print!("{text}");
            return Ok(());
        }
        if let Some(data) = control::ext_cli::icons(&args) {
            return reply(Ok(data));
        }
    }
    // Bare list aliases and explicit JSON queries use the control envelope.
    // Standalone editing verbs keep their own argument grammar.
    let collection_alias = match args.as_slice() {
        [name] if matches!(name.as_str(), "snippets" | "quicklinks") => {
            args.push("list".into());
            true
        }
        [name, op, flag] => {
            matches!(name.as_str(), "snippets" | "quicklinks") && op == "list" && flag == "--json"
        }
        _ => false,
    };
    let bare_control = !ctl
        && (collection_alias
            || args.first().is_some_and(|op| {
                matches!(
                    op.as_str(),
                    "search" | "state" | "status" | "commands" | "opencode-url"
                )
            }));
    if (ctl || collection_alias)
        && let [collection, verb, ..] = args.as_slice()
        && matches!(collection.as_str(), "quicklinks" | "snippets")
        && matches!(verb.as_str(), "list" | "add" | "remove")
    {
        let operation = format!("{collection}.{verb}");
        args.splice(..2, [operation]);
        if matches!(args[0].as_str(), "snippets.list" | "quicklinks.list") {
            args.truncate(1);
        }
    }
    if let Some(path) = start.render.take() {
        args.splice(..0, ["screenshot".into(), path]);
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
    if socket.is_none()
        && let Some(output) = silex::extensions::lifecycle::cli(&home, &args, demo)
    {
        println!("{}", output?);
        return Ok(());
    }
    if socket.is_none()
        && let Some(output) = silex::plugin::logs::cli(&home, &args, demo)
    {
        print!("{}", output?);
        return Ok(());
    }
    if socket.is_none()
        && let Some(output) = silex::extensions::list_cli(&args, &home.join("config"), demo)
    {
        print!("{}", output?);
        return Ok(());
    }
    if args.first().is_some_and(|s| s == "--headless-daemon") {
        args.remove(0);
        #[cfg(any(unix, windows))]
        while !args.is_empty() {
            match args[0].as_str() {
                "--socket" if args.len() > 1 => socket = Some(PathBuf::from(args.remove(1))),
                "--allow-private" => allow_private = true,
                "--demo" => demo = true,
                "--synthetic-catalog" => {
                    demo = true;
                    start.synthetic_catalog = true;
                }
                _ => return Err("unexpected daemon argument".into()),
            }
            args.remove(0);
        }
        #[cfg(any(unix, windows))]
        {
            silex::private_dir(&home).map_err(|e| e.to_string())?;
            let mut app = start.launcher(home.clone(), demo);
            start.apply(&mut app)?;
            return control::socket::serve_session(
                &mut app,
                &socket.unwrap_or_else(|| home.join("control.sock")),
                silex::automation::Session {
                    socket_policy: Some(allow_private),
                    ..control_session()
                },
            )
            .map_err(|e| e.to_string());
        }
        #[cfg(not(any(unix, windows)))]
        return Err("daemon requires Unix sockets".into());
    }
    if allow_private {
        return Err("--allow-private requires --headless-daemon".into());
    }
    #[cfg(all(feature = "desktop", any(unix, windows)))]
    if !ctl
        && args.is_empty()
        && start.visibility.is_none()
        && let Some(path) = socket.as_deref()
    {
        silex::private_dir(&home).map_err(|e| e.to_string())?;
        let mut app = start.launcher(home, demo);
        start.apply(&mut app)?;
        return desktop::serve(app, start.query, path);
    }
    if let Some(path) = socket {
        if args.is_empty()
            && let Some(cmd) = start.visibility
        {
            args.push(cmd.into());
        }
        #[cfg(any(unix, windows))]
        {
            if args == ["mcp"] {
                return control::stdio(|args| {
                    let r = control::socket::request(&path, args).map_err(|e| e.to_string())?;
                    if r["ok"] == true {
                        Ok(r["data"].clone())
                    } else {
                        Err(r["error"].as_str().unwrap_or("daemon error").into())
                    }
                })
                .map_err(|e| e.to_string());
            }
            let data = control::socket::request(&path, &args).map_err(|e| e.to_string())?;
            println!("{data}");
            return if data["ok"] == true {
                Ok(())
            } else {
                Err("request failed".into())
            };
        }
        #[cfg(not(any(unix, windows)))]
        {
            drop(path);
            return Err("Unix sockets unavailable".into());
        }
    }
    if (plain_ctl || bare_control || args.first().is_some_and(|s| s == "config"))
        && !demo
        && let Some(result) = control::offline(&home, &args)
    {
        return reply(result);
    }
    if let [op, tail @ ..] = args.as_slice()
        && op == "migrate-profile"
    {
        if demo || env::var_os("SILEX_HOME").is_none() {
            return Err("Set a separate SILEX_HOME and leave demo mode for migration".into());
        }
        println!("{}", silex::profile_migration::cli(&home, tail)?);
        return Ok(());
    }
    if let [flag, rest @ ..] = args.as_slice()
        && matches!(flag.as_str(), "--dev-session" | "dev-session")
    {
        let (name, commands) = rest
            .split_first()
            .ok_or("expected a development session name")?;
        if !demo {
            return Err("session requires --demo".into());
        }
        let mut app = start.launcher(home, true);
        let session = silex::dev_session::Session::open(&app, name)?;
        #[cfg(feature = "desktop")]
        if commands.is_empty() {
            return desktop::dev(app, session);
        }
        println!("{}", session.command(&mut app, commands)?);
        return Ok(());
    }
    if let Some((verb, tail)) = args.split_first()
        && verb == "plugin"
    {
        if let [op, flag, rest @ ..] = tail
            && op == "run"
            && flag == "--selection-stdin"
        {
            if ctl {
                return Err("selection input requires the local plugin command".into());
            }
            println!(
                "{}",
                silex::plugin::cli_with_selection(rest, std::io::stdin().lock())?
            );
        } else if let [op, source] = tail
            && op == "install"
        {
            if demo {
                return Err("installation disabled in demo".into());
            }
            println!(
                "{}",
                silex::plugin::install(&home, std::path::Path::new(source))?
            );
        } else {
            println!("{}", silex::plugin::cli(tail)?);
        }
        return Ok(());
    }
    if let Some((verb, tail)) = args.split_first()
        && matches!(
            verb.as_str(),
            "update"
                | "translate"
                | "weather"
                | "rates"
                | "schedule"
                | "contacts"
                | "windows"
                | "settings"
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
        if demo && matches!(verb.as_str(), "contacts" | "schedule") {
            println!("{}", silex::agenda::demo(&args)?);
            return Ok(());
        }
        if demo {
            return Err("profile writes disabled in demo".into());
        }
        let result = if verb == "update" {
            silex::update::cli(tail)
        } else if verb == "translate" {
            silex::translate::cli(tail)
        } else if matches!(verb.as_str(), "weather" | "rates") {
            silex::online::cli(&args)
        } else if matches!(verb.as_str(), "schedule" | "contacts") {
            silex::agenda::cli(&args, &home.join("config"))
        } else if verb == "windows" {
            silex::windows::cli(tail)
        } else if verb == "settings" {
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
    #[cfg(feature = "capture")]
    if let [op, path, rest @ ..] = args.as_slice()
        && matches!(op.as_str(), "screenshot" | "--headless-render")
    {
        if !demo {
            return Err("capture requires --demo".into());
        }
        let mut panel = start.launcher(home, true);
        let query = match rest {
            [] => start.query.clone(),
            [flag, _] if flag == "--mode" => {
                start.parse(&mut rest.to_vec())?;
                String::new()
            }
            _ => rest.join(" "),
        };
        start.apply(&mut panel)?;
        return desktop::capture::render_with(panel, query, std::path::Path::new(path), &start)
            .map_err(|e| e.to_string());
    }
    #[cfg(feature = "desktop")]
    if bare_launch {
        return desktop::show(silex::Launcher::interactive(home), String::new());
    }
    let mut app = start.launcher(home, demo);
    start.apply(&mut app)?;
    if !ctl
        && let [verb, link] = args.as_slice()
        && verb == "run-link"
    {
        return run_link::run(app, link);
    }
    #[cfg(feature = "desktop")]
    if !ctl
        && let [link] = args.as_slice()
        && link.contains("://")
    {
        if !app.demo {
            silex::links::check_platform(link)?;
        }
        if silex::links::desktop_stage(link).is_some() {
            app.set_mode("root")?;
            if app.staged_command(link).is_none() {
                return Err("command unavailable".into());
            }
            app.options
                .insert("_incoming_navigation".into(), true.into());
            app.options
                .insert("_stage_link".into(), link.as_str().into());
            return desktop::show(app, String::new());
        }
        let target = silex::links::navigation(link)?;
        silex::control::enter_navigation(&mut app, &target)?;
        if let Some(tab) = target.settings_tab {
            app.options.insert("_settings_tab".into(), tab.into());
        }
        app.options
            .insert("_incoming_navigation".into(), true.into());
        return desktop::show(app, target.query);
    }
    match args.first().map(String::as_str) {
        Some("--explain") => {
            let [_, query] = args.as_slice() else {
                return Err("expected --explain QUERY".into());
            };
            print!("{}", app.explain(query));
            Ok(())
        }
        Some("gif") => {
            if app.demo {
                return Err("GIF conversion disabled in demo".into());
            }
            println!("{}", silex::services::gif_cli(&app.home, &args[1..])?);
            Ok(())
        }
        #[cfg(feature = "desktop")]
        Some("mcp") if args.get(1).is_some_and(|s| s == "--desktop") => {
            desktop::launch(app, String::new(), true)
        }
        Some("mcp") => control::mcp(&mut app, &mut control_session()).map_err(|e| e.to_string()),
        None => {
            #[cfg(feature = "desktop")]
            {
                desktop::show(app, start.query)
            }
            #[cfg(not(feature = "desktop"))]
            {
                Err("desktop feature disabled".into())
            }
        }
        _ => reply(control_session().execute(&mut app, &args)),
    }
}

fn reply(result: Result<serde_json::Value, String>) -> Result<(), String> {
    let failed = result.is_err();
    println!("{}", control::wrap(result));
    if failed {
        Err("command failed".into())
    } else {
        Ok(())
    }
}
fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) if e == silex::extensions::validate::REJECTED || e == "command failed" => {
            std::process::ExitCode::FAILURE
        }
        Err(e)
            if e == config_cli::USAGE
                || silex::extensions::lifecycle::is_usage_error(&e)
                || e == silex::extensions::validate::USAGE
                || e == silex::plugin::logs::USAGE
                || cli_help::is_usage_error(&e)
                || cli_alias::is_usage_error(&e)
                || control::ai_cli::is_usage_error(&e) =>
        {
            eprintln!("{e}");
            std::process::ExitCode::from(2)
        }
        Err(e) => {
            eprintln!("silex: {e}");
            std::process::ExitCode::FAILURE
        }
    }
}

fn control_session() -> silex::automation::Session {
    silex::automation::Session {
        #[cfg(feature = "capture")]
        capture: Some(|app, path| {
            let scene = desktop::capture::control_scene(app)?;
            desktop::capture::render(scene, String::new(), path).map_err(|e| e.to_string())
        }),
        ..Default::default()
    }
}
