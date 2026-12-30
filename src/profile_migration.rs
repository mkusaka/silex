//! Explicit offline migration. Never enumerate a home directory or run a provider.
pub mod calculation;
#[cfg(test)]
mod command_actions;
mod commands;

pub(crate) fn command_target(id: &str) -> Option<&'static str> {
    commands::target(id)
}
pub(crate) use commands::command_keywords;
mod convert;
mod hotkeys;
mod images;
mod legacy_extensions;
mod preferences;
mod rates;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{ErrorKind, Read},
    path::{Path, PathBuf},
};

type Result<T> = std::result::Result<T, String>;
const FILES: &[&str] = &[
    "config/overrides.tsv",
    "config/glass.tsv",
    "config/glass-custom-1.tsv",
    "config/glass-custom-2.tsv",
    "config/glass-custom-3.tsv",
    "config/glass-custom-4.tsv",
    "config/glass-custom-5.tsv",
    "config/glass-custom-6.tsv",
    "config/widgets.tsv",
    GIF_CONFIG,
    "config/emoji-combos.tsv",
    "config/emoji-favorites.tsv",
    "config/window-layouts.tsv",
    "config/snippets.tsv",
    "config/quicklinks.tsv",
    "share/timers.tsv",
    "share/translator.tsv",
    "share/usage.tsv",
    "share/calc-history.tsv",
    "share/clipboard.tsv",
    "config/weather.tsv",
    "share/weather-cache.tsv",
    "share/price-cache.tsv",
    "share/rates-cache.tsv",
];
const TYPED: &str = "config/control-settings.json";
const JOURNAL: &str = "profile-rollback-v1.json";
const LIMIT: u64 = 8 << 20;
const JOURNAL_LIMIT: u64 = 64 << 20;
const INVALID: &str = "Invalid profile data";
const CONFLICT: &str = "Destination changed. Close Silex and review the migration again.";
type Files = BTreeMap<String, String>;
type Undo = BTreeMap<String, (Option<String>, String)>;

fn read(path: &Path, limit: u64) -> Result<Option<String>> {
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.len() <= limit => {}
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        _ => return Err("Expected a bounded regular file".into()),
    }
    let mut raw = String::new();
    File::open(path)
        .and_then(|f| f.take(limit + 1).read_to_string(&mut raw))
        .map_err(|_| "Unreadable profile file")?;
    if raw.len() as u64 > limit || raw.contains('\0') {
        return Err(INVALID.into());
    }
    Ok(Some(raw))
}
fn directory(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_dir() => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        _ => Err("Expected a directory without symlinks".into()),
    }
}
fn base(root: &Path, relative: &str) -> Result<PathBuf> {
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        directory(&path)?;
    }
    Ok(path)
}
fn source_dirs(source: &Path) -> Result<(PathBuf, PathBuf)> {
    if !source.is_absolute() || !directory(source)? {
        return Err("Choose an absolute Switchblade home directory".into());
    }
    let custom = base(source, "config")?;
    let standard = base(source, ".config/switchblade")?;
    match (custom.is_dir(), standard.is_dir()) {
        (true, false) => Ok((custom, base(source, "share")?)),
        (false, true) => Ok((standard, base(source, ".local/share/switchblade")?)),
        (true, true) => Err("Ambiguous profile layout. Supply an isolated copy.".into()),
        _ => Err("Missing Switchblade configuration directory".into()),
    }
}

fn quicklink(line: &str) -> bool {
    let line = line.trim();
    if line.is_empty() || line.starts_with(['#', '-']) {
        return true;
    }
    let mut parts = line.split('\t');
    let (Some(keyword), Some(title), Some(url)) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !keyword.is_empty()
        && !title.is_empty()
        && url::Url::parse(url).is_ok_and(|u| {
            matches!(u.scheme(), "https" | "http")
                && u.has_host()
                && u.username().is_empty()
                && u.password().is_none()
        })
}
fn usage(line: &str) -> bool {
    if line.starts_with('#') || line.is_empty() {
        return true;
    }
    match line.split('\t').take(5).collect::<Vec<_>>().as_slice() {
        ["U", _, t] | ["A", _, _, t] => t.parse::<i64>().is_ok(),
        ["S", _, m, t] => m.parse::<u64>().is_ok() && t.parse::<i64>().is_ok(),
        _ => false,
    }
}
fn languages(line: &str) -> bool {
    let parts = line.split('\t').take(5).collect::<Vec<_>>();
    match parts.as_slice() {
        ["v1", from, to] | ["v1", from, to, "opencode-only"] => [from, to].iter().all(|v| {
            !v.is_empty()
                && v.len() <= 16
                && v.bytes().all(|c| c.is_ascii_alphabetic() || c == b'-')
        }),
        _ => false,
    }
}
const GIF_CONFIG: &str = "config/gif.tsv";
const GIF_LIMIT: u64 = 65536;

// Import only the numeric conversion setting. A source library can point to
// any local directory, and must never select a destination for future writes.
fn gif_limit(raw: &str) -> Option<u32> {
    raw.lines().rev().find_map(|line| {
        let (key, value) = line.split_once('\t')?;
        if !key.trim().eq_ignore_ascii_case("max_kb") {
            return None;
        }
        let value = value.trim();
        if !value.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let n = value.parse().ok()?;
        (64..=1_048_576).contains(&n).then_some(n)
    })
}

fn merge_gif(previous: &str, setting: &str) -> Result<String> {
    if gif_limit(previous) == gif_limit(setting) {
        return Ok(previous.to_owned());
    }
    let separator = if previous.is_empty() || previous.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    let result = format!("{previous}{separator}{setting}");
    if result.len() as u64 > GIF_LIMIT {
        return Err(INVALID.into());
    }
    Ok(result)
}

fn validate(name: &str, raw: &str) -> Result<()> {
    let mut lines = raw.lines();
    let first = lines.next().unwrap_or_default();
    let valid = match name {
        "config/snippets.tsv" => {
            first == "SWITCHBLADE_SNIPPETS_V1"
                && lines.all(|l| {
                    l.is_empty() || l.starts_with('#') || {
                        let mut parts = l.splitn(4, '\t');
                        parts.next().is_some()
                            && parts.next().is_some_and(|s| !s.trim().is_empty())
                            && parts.nth(1).is_some()
                    }
                })
        }
        "config/quicklinks.tsv" => raw.lines().all(quicklink),
        "config/emoji-combos.tsv" => crate::emoji::combos::Store::decode(raw).is_ok(),
        "config/emoji-favorites.tsv" => {
            first == "SWITCHBLADE_EMOJI_FAVORITES_V1"
                && crate::emoji::favorites::Store::decode(raw).is_ok()
        }
        name if name.starts_with("config/glass-custom-") => {
            crate::settings::glass::Fill::decode(raw).is_some()
        }
        "config/widgets.tsv" => crate::widgets::Config::decode(raw).is_some(),
        "config/weather.tsv" => crate::online::weather_cache::preferences(raw).is_some(),
        "share/price-cache.tsv" => raw.len() <= 256 && crate::widgets::quote(raw).is_some(),
        "share/weather-cache.tsv" => crate::online::weather_cache::decode(raw, None).is_some(),
        "share/usage.tsv" => raw.lines().all(usage),
        "share/translator.tsv" => lines.next().is_none() && languages(first),
        "config/window-layouts.tsv" => crate::windows::layouts::valid_profile(raw),
        "share/timers.tsv" => crate::timers::valid_profile(raw),
        "share/calc-history.tsv" => calculation::decode(raw).is_some(),
        "share/clipboard.tsv" => {
            first == "SWITCHBLADE_CLIP_V2" && crate::clipboard::History::decode(raw).skipped == 0
        }
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(format!("Unsupported or malformed {name}"))
    }
}
fn collect(
    root: &Path,
    source: &Path,
    history: bool,
    mut shortcuts: Option<&mut hotkeys::Import>,
) -> Result<(Files, convert::Settings)> {
    let (config, share) = source_dirs(source)?;
    let mut files = Files::new();
    let mut settings = convert::Settings::default();
    let mut total = 0;
    for &name in FILES {
        if !history
            && matches!(
                name,
                "share/usage.tsv"
                    | "share/calc-history.tsv"
                    | "share/clipboard.tsv"
                    | "config/weather.tsv"
                    | "share/weather-cache.tsv"
                    | "share/price-cache.tsv"
                    | "share/rates-cache.tsv"
            )
        {
            continue;
        }
        let (dir, file) = name.split_once('/').unwrap();
        let path = if dir == "config" {
            config.join(file)
        } else {
            share.join(file)
        };
        let Some(mut raw) = read(&path, LIMIT)? else {
            continue;
        };
        if let Ok(dst) = root.join(name).canonicalize()
            && path.canonicalize().is_ok_and(|p| p == dst)
        {
            return Err("Source and destination must differ".into());
        }
        total += raw.len();
        if total > 32 << 20 {
            return Err("Profile exceeds the 32 MiB migration limit".into());
        }
        match name {
            "config/overrides.tsv" => raw = settings.overrides(&raw, shortcuts.as_deref_mut())?,
            "config/glass.tsv" => settings.glass(&raw)?,
            GIF_CONFIG => {
                let Some(kb @ 64..=16384) = gif_limit(&raw) else {
                    continue;
                };
                raw = format!("max_kb\t{kb}\n");
            }
            "share/rates-cache.tsv" => rates::translate(&raw, &mut files)?,
            "share/usage.tsv" => {
                validate(name, &raw)?;
                raw = convert::usage(&raw);
            }

            _ => validate(name, &raw)?,
        }
        if raw.len() as u64 > LIMIT {
            return Err(INVALID.into());
        }
        files.insert(name.into(), raw);
    }
    if files.is_empty() {
        return Err("No supported profile files found".into());
    }
    Ok((files, settings))
}
fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}
fn lock(root: &Path) -> Result<Lock> {
    crate::private_dir(root).map_err(|_| "Cannot create destination")?;
    let path = root.join("profile-migration.lock");
    read(&path, 0)?;
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|_| "Cannot lock profile")?;
    file.try_lock().map_err(|_| "Migration in progress")?;
    Ok(Lock(file))
}

fn recover(root: &Path, forget: bool) -> Result<Value> {
    let _lock = lock(root)?;
    let journal = root.join(JOURNAL);
    let text = read(&journal, JOURNAL_LIMIT)?.ok_or("No migration backup")?;
    let undo: Undo = serde_json::from_str(&text).map_err(|_| INVALID)?;
    let mut restore = Vec::new();
    for (name, (old, hash)) in &undo {
        if (!FILES.contains(&name.as_str())
            && !matches!(
                name.as_str(),
                TYPED | hotkeys::ITEMS | rates::FIAT | rates::CRYPTO
            ))
            || old.as_ref().is_some_and(|s| s.len() as u64 > LIMIT)
            || hash.len() != 64
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
        {
            return Err(INVALID.into());
        }
        if matches!(name.as_str(), rates::FIAT | rates::CRYPTO) {
            base(root, "cache")?;
        }
        if forget {
            continue;
        }
        let path = root.join(name);
        let current = read(&path, LIMIT)?;
        if current == *old {
            continue;
        }
        if !current.as_ref().is_some_and(|s| digest(s) == *hash) {
            return Err(CONFLICT.into());
        }
        restore.push((path, old));
    }
    for (path, old) in &restore {
        match old {
            Some(raw) => crate::save(path, raw),
            None => fs::remove_file(path),
        }
        .map_err(|_| "Rollback interrupted. Retry rollback.")?;
    }
    fs::remove_file(journal).map_err(|_| "Cannot remove migration backup")?;
    Ok(json!({"restored":restore.len(),"backup_removed":true}))
}

pub fn cli(root: &Path, args: &[String]) -> Result<Value> {
    if !root.is_absolute() {
        return Err("Set an absolute SILEX_HOME".into());
    }
    directory(root)?;
    base(root, "config")?;
    base(root, "share")?;
    match args {
        [op] if op == "--rollback" || op == "--finalize" => {
            return recover(root, op == "--finalize");
        }
        _ => {}
    }
    let (source, flags) = args
        .split_first()
        .ok_or("Expected an absolute Switchblade home")?;
    let flag = |key: &str| flags.iter().any(|s| s == key);
    if flags.iter().any(|s| {
        !matches!(
            s.as_str(),
            "--history" | "--images" | "--hotkeys" | "--apply" | "--replace" | "--dry-run"
        )
    }) || flag("--apply") && flag("--dry-run")
        || flag("--images") && !flag("--history")
    {
        return Err(
            "Expected SOURCE [--history [--images]] [--hotkeys] [--replace] [--dry-run | --apply]"
                .into(),
        );
    }
    let apply = flag("--apply");
    let mut shortcuts = hotkeys::Import::default();
    let opted_in = flag("--hotkeys");
    let (mut files, mut settings) = collect(
        root,
        Path::new(source),
        flag("--history"),
        opted_in.then_some(&mut shortcuts),
    )?;
    let images = if flag("--images") {
        let (_, share) = source_dirs(Path::new(source))?;
        let raw = files
            .get_mut("share/clipboard.tsv")
            .ok_or("No clipboard history to import")?;
        Some(images::import(&share, raw)?)
    } else {
        None
    };
    let count = settings.values.len()
        + usize::from(shortcuts.has_summon())
        + usize::from(files.contains_key(GIF_CONFIG));
    shortcuts.resolve_snippets(&files);
    let inert = settings.inert + shortcuts.unsupported;
    if files.contains_key(rates::FIAT) || files.contains_key(rates::CRYPTO) {
        base(root, "cache")?;
    }
    let _lock = apply.then(|| lock(root)).transpose()?;
    shortcuts.merge(root, &mut files, &mut settings.values)?;
    if apply && !shortcuts.conflicts.is_empty() {
        return Err("Shortcut conflict. Review --hotkeys in a dry run and resolve the conflicting assignments first.".into());
    }
    if !settings.values.is_empty() {
        let body = serde_json::to_string_pretty(&settings.values).map_err(|_| INVALID)?;
        if body.len() as u64 > LIMIT {
            return Err(INVALID.into());
        }
        files.insert(TYPED.into(), body);
    }
    let mut undo = Undo::new();
    let mut conflicts = Vec::new();
    for (name, new) in &mut files {
        let old = read(
            &root.join(name),
            if name == GIF_CONFIG { GIF_LIMIT } else { LIMIT },
        )?;
        if name == GIF_CONFIG {
            *new = merge_gif(old.as_deref().unwrap_or_default(), new)?;
        }
        if old.as_ref() == Some(new) {
            continue;
        }
        if old.is_some() {
            conflicts.push(name.clone());
        }
        undo.insert(name.clone(), (old, digest(new)));
    }
    if apply && !undo.is_empty() {
        if !conflicts.is_empty() && !flag("--replace") {
            return Err("Conflicting files. Review the preview before using --replace.".into());
        }
        let journal = root.join(JOURNAL);
        if read(&journal, JOURNAL_LIMIT)?.is_some() {
            return Err("Finalize or roll back the previous migration first".into());
        }
        let body = serde_json::to_string(&undo).map_err(|_| INVALID)?;
        if body.len() as u64 > JOURNAL_LIMIT {
            return Err("Migration backup too large".into());
        }
        crate::save(&journal, &body).map_err(|_| "Cannot save migration backup")?;
        for (name, (old, _)) in &undo {
            let path = root.join(name);
            if read(&path, LIMIT)? != *old {
                return Err(CONFLICT.into());
            }
            crate::private_dir(path.parent().ok_or(INVALID)?)
                .and_then(|_| crate::save(&path, &files[name]))
                .map_err(|_| "Write interrupted. Run migrate-profile --rollback.")?;
        }
    }
    let mut report = json!({"applied":apply,"changes":undo.keys().collect::<Vec<_>>(),"conflicts":conflicts,"settings":count,"preserved_only":inert,"history":flag("--history"),"hotkeys":opted_in.then(||shortcuts.report())});
    if let Some(n) = images {
        report["images"] = json!(n);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn fixture() -> (PathBuf, PathBuf, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("silex-migration-{}", getrandom::u64().unwrap()));
        let source = dir.join("source");
        fs::create_dir_all(source.join("config")).unwrap();
        fs::create_dir_all(source.join("share")).unwrap();
        let dst = dir.join("dest");
        fs::write(source.join("config/overrides.tsv"),concat!(
            "# switchblade-overrides v2\nP\tcommand:clipboard\t0\nA\tcb\tcommand:clipboard\nX\tcommand:emoji\n",
            "K\tcmd+space\nC\t2\nAP\t1\nZ\tlarge\nDC\tjpy\nV\t0\nN\tvelvet-blood\n",
            "HK\t1,rcmd,1,escape\nI\tEditor\nJ\tdev*\nLP\t0\nR\t3\nM\t2\nMB\t1\nE\t1\n",
            "FB\tql:g\nXE\tcustom\nF\t1\nL\t1\nW\t1\n",
        )).unwrap();
        fs::write(
            source.join("config/glass.tsv"),
            "preset\t10\nbackdrop\tauto\n",
        )
        .unwrap();
        fs::write(
            source.join("config/snippets.tsv"),
            "SWITCHBLADE_SNIPPETS_V1\n;hi\tGreeting\t\tmessage\n",
        )
        .unwrap();
        fs::write(
            source.join("config/quicklinks.tsv"),
            "ref\tDocs\thttps://example.org/{query}\n",
        )
        .unwrap();
        fs::write(
            source.join("share/usage.tsv"),
            "# switchblade-usage v2\nU\tcommand:clipboard\t100\n",
        )
        .unwrap();
        fs::write(
            source.join("share/timers.tsv"),
            "SWITCHBLADE_TIMERS_V1\nS\t0\n",
        )
        .unwrap();
        fs::write(
            source.join("share/translator.tsv"),
            "v1\ten\tja\topencode-only\n",
        )
        .unwrap();
        fs::write(
            source.join("share/calc-history.tsv"),
            "SWITCHBLADE_CALC_HISTORY_V1\n100\tCalculator\t1+1\t2\t2\n",
        )
        .unwrap();
        fs::write(
            source.join("share/clipboard.tsv"),
            "SWITCHBLADE_CLIP_V2\n0\t100\t0\t0\t0\t\tsample\n",
        )
        .unwrap();
        (dir, source, dst)
    }

    #[test]
    fn gif_conversion_limit_never_imports_the_library_path() {
        let (dir, source, dst) = fixture();
        let path = source.to_string_lossy().into_owned();
        let setting = "# comment\nlibrary\tprivate-marker\nMAX_KB\t65\nmax_kb\t512\nmax_kb\t1\n";
        fs::write(source.join(GIF_CONFIG), setting).unwrap();
        let existing = "library\tlocal-marker\nmax_kb\t256";
        fs::create_dir_all(dst.join("config")).unwrap();
        fs::write(dst.join(GIF_CONFIG), existing).unwrap();
        let mut args = vec![path];
        let report = cli(&dst, &args).unwrap();
        assert_eq!(report["conflicts"], json!([GIF_CONFIG]));
        assert!(!report.to_string().contains("marker"));
        args.push("--apply".into());
        assert!(cli(&dst, &args).is_err());
        args.push("--replace".into());
        cli(&dst, &args).unwrap();
        assert_eq!(
            fs::read_to_string(dst.join(GIF_CONFIG)).unwrap(),
            format!("{existing}\nmax_kb\t512\n")
        );
        assert_eq!(cli(&dst, &args).unwrap()["changes"], json!([]));
        cli(&dst, &["--rollback".into()]).unwrap();
        assert_eq!(fs::read_to_string(dst.join(GIF_CONFIG)).unwrap(), existing);
        for raw in [
            "max_kb\t1",
            "max_kb\t+64",
            "max_kb\t2048\nmax_kb\t16385",
            "library\tprivate-marker",
        ] {
            fs::write(source.join(GIF_CONFIG), raw).unwrap();
            let preview = cli(&dst, &args[..1]).unwrap();
            assert_eq!(preview["conflicts"], json!([]));
            assert!(
                !preview["changes"]
                    .as_array()
                    .unwrap()
                    .contains(&json!(GIF_CONFIG))
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn portable_profile_import_and_guarded_rollback() {
        let (dir, source, dst) = fixture();
        let path = source.to_string_lossy().into_owned();
        let preview = cli(&dst, std::slice::from_ref(&path)).unwrap();
        assert!(!dst.exists());
        assert!(!preview.to_string().contains("message"));
        assert_eq!(preview["changes"].as_array().unwrap().len(), 7);
        let cmds = [
            path,
            "--history".into(),
            "--hotkeys".into(),
            "--apply".into(),
        ];
        let summary = cli(&dst, &cmds).unwrap();
        assert_eq!(summary["changes"].as_array().unwrap().len(), 10);
        assert!(
            cli(&dst, &cmds).unwrap()["changes"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        assert_eq!(
            crate::settings::registry::hotkey(&dst.join("config")).as_deref(),
            Some(if cfg!(windows) {
                "Ctrl+Space"
            } else {
                "Super+Space"
            })
        );
        let values = crate::settings::registry::overrides(&dst.join("config")).unwrap();
        for (key, value) in [
            ("accent", json!("copper")),
            ("app_icon", json!("velvet")),
            ("app_icon_thread", json!(true)),
            ("summon_hotkey", json!("cmd+space")),
            ("clipboard.enabled", json!(false)),
            ("clipboard.ignored_apps", json!(["editor"])),
            ("hyperkey.quick_press", json!("escape")),
            ("glass.preset", json!("mist")),
            ("default_currency", json!("JPY")),
        ] {
            assert_eq!(values[key], value, "{key}");
        }
        let keys = fs::read_to_string(dst.join("config/overrides.tsv")).unwrap();
        let profile = crate::search::Profile::from_tsv("", &keys);
        assert_eq!(profile.pins(), ["command:clipboard"]);
        assert_eq!(profile.aliases()["command:clipboard"], "cb");
        assert!(profile.hidden().contains("command:emoji"));
        let changed = dst.join("share/usage.tsv");
        fs::write(&changed, "new data").unwrap();
        assert!(cli(&dst, &["--rollback".into()]).is_err());
        assert!(dst.join(TYPED).exists());
        fs::copy(source.join("share/usage.tsv"), changed).unwrap();
        assert_eq!(cli(&dst, &["--rollback".into()]).unwrap()["restored"], 10);
        assert!(!dst.join(TYPED).exists());
        assert!(source.join("config/overrides.tsv").is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn recorded_conversions_and_rate_caches_are_opt_in_and_reversible() {
        let (dir, source, dst) = fixture();
        let now = crate::now();
        let day = now / 86400;
        let rates = format!(
            "SWITCHBLADE_RATES_V1\nFIAT_META\t{day}\t{now}\t0\nCRYPTO_META\t{now}\t0\nF\tUSD\t1\nF\tEUR\t1.25\nF\tJPY\t0.01\nC\tBTC\t41000\t{now}\nC\tETH\t3000\nC\tSOL\t0\t0\n"
        );
        let history = concat!(
            "SWITCHBLADE_CALC_HISTORY_V1\n",
            "105\tCrypto\t0.5 BTC\t€45,567.13\t45567.13\n",
            "104\tCurrency\t$250\t€231.48\t231.48\n",
            "103\tConvert\t72 °F\t22.2222 °C\t22.2222\n",
            "102\tCalculator\t1+1\t2\t2\n",
        );
        fs::write(source.join("share/rates-cache.tsv"), &rates).unwrap();
        fs::write(source.join("share/calc-history.tsv"), history).unwrap();
        let mut args = vec![source.to_string_lossy().to_string()];
        let normal = cli(&dst, &args).unwrap().to_string();
        for name in ["calc-history", "rates-cache", "fiat.json", "crypto.json"] {
            assert!(!normal.contains(name));
        }
        args.push("--history".into());
        let preview = cli(&dst, &args).unwrap().to_string();
        assert!(preview.contains(rates::FIAT) && preview.contains(rates::CRYPTO));
        assert!(!preview.contains("45567.13") && !preview.contains("41000"));
        assert!(!dst.exists());
        fs::create_dir_all(dst.join("cache")).unwrap();
        fs::write(dst.join(rates::FIAT), "prior").unwrap();
        args.push("--apply".into());
        assert!(cli(&dst, &args).is_err());
        assert!(!dst.join(rates::CRYPTO).exists());
        args.push("--replace".into());
        cli(&dst, &args).unwrap();
        assert_eq!(
            fs::read_to_string(dst.join("share/rates-cache.tsv")).unwrap(),
            rates
        );
        assert_eq!(
            fs::read_to_string(dst.join("share/calc-history.tsv")).unwrap(),
            history
        );
        let read_json = |file| {
            serde_json::from_str::<Value>(&fs::read_to_string(dst.join(file)).unwrap()).unwrap()
        };
        let fiat = read_json(rates::FIAT);
        assert_eq!(fiat["time_last_update_unix"], day * 86400);
        assert_eq!(fiat["fetched"], now);
        assert_eq!(fiat["rates"]["JPY"], 100.);
        let crypto = read_json(rates::CRYPTO);
        assert_eq!(crypto, json!({"BTC":{"price":41000.0,"fetched":now}}));
        for (query, copy) in [("10 USD to EUR", "8"), ("1 BTC to USD", "41000")] {
            assert_eq!(
                crate::online::cached_conversion(&dst, query).unwrap().3,
                copy
            );
        }
        assert!(crate::online::cached_conversion(&dst, "1 ETH to USD").is_none());
        let changes = cli(&dst, &args).unwrap();
        assert_eq!(changes["changes"], json!([]));
        cli(&dst, &["--rollback".into()]).unwrap();
        assert_eq!(fs::read_to_string(dst.join(rates::FIAT)).unwrap(), "prior");
        assert!(!dst.join(rates::CRYPTO).exists());
        assert!(!dst.join("share/calc-history.tsv").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn malformed_data_cannot_publish_partial_history() {
        let (dir, source, dst) = fixture();
        let args = [
            source.to_string_lossy().to_string(),
            "--history".into(),
            "--apply".into(),
        ];
        let rate_file = source.join("share/rates-cache.tsv");
        for bad in [
            "F\tUSD\t1.5",
            "F\tEUR\t0",
            "F\tJPY\tNaN",
            "F\tusd\t1",
            "C\tBTC\tinf\t20",
            "C\tETH\t100\t-1",
            "C\tOTHER\t1\t2",
            "F\tUSD\t1\nF\tUSD\t1",
            "FIAT_META\t99999999\t1\t0",
            "CRYPTO_META\t0\t0\nCRYPTO_META\t0\t0",
        ] {
            fs::write(&rate_file, format!("SWITCHBLADE_RATES_V1\n{bad}\n")).unwrap();
            assert!(cli(&dst, &args).is_err());
            assert!(!dst.exists());
        }
        fs::remove_file(rate_file).unwrap();
        for bad in [
            "Calculator\t1+1\t3\t3",
            "Convert\t1 kg\t2 lb\tNaN",
            "Crypto\t1234567\t$1\t1",
            "Unknown\tx\ty\t1",
            "Currency\t1 USD\t€1\t1\textra",
        ] {
            fs::write(
                source.join("share/calc-history.tsv"),
                format!("{}123\t{bad}\n", calculation::HEADER),
            )
            .unwrap();
            assert!(cli(&dst, &args).is_err());
            assert!(!dst.exists());
        }
        let overflow = format!(
            "{}{}",
            calculation::HEADER,
            "1\tCalculator\t1+1\t2\t2\n".repeat(calculation::LIMIT + 1)
        );
        assert!(calculation::decode(&overflow).is_none());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    #[cfg(unix)]
    fn cache_symlinks_are_rejected_for_publish_and_rollback() {
        use std::os::unix::fs::symlink;
        let (dir, source, dst) = fixture();
        fs::write(
            source.join("share/rates-cache.tsv"),
            "SWITCHBLADE_RATES_V1\nC\tBTC\t50\t10\n",
        )
        .unwrap();
        let args = [
            source.to_string_lossy().to_string(),
            "--history".into(),
            "--apply".into(),
        ];
        fs::create_dir_all(&dst).unwrap();
        let cache = dst.join("cache");
        symlink(&source, &cache).unwrap();
        assert!(cli(&dst, &args).is_err());
        assert!(!source.join("crypto.json").exists());
        fs::remove_file(&cache).unwrap();
        cli(&dst, &args).unwrap();
        assert!(crate::online::cached_conversion(&dst, "1 BTC to USD").is_none());
        let safe = dst.join("previous");
        fs::rename(&cache, &safe).unwrap();
        symlink(&source, &cache).unwrap();
        assert!(cli(&dst, &["--rollback".into()]).is_err());
        assert!(dst.join("config/overrides.tsv").exists());
        fs::remove_file(&cache).unwrap();
        fs::rename(safe, cache).unwrap();
        cli(&dst, &["--rollback".into()]).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn standard_layout_conflicts_and_legacy_override_escaping() {
        let (dir, source, dst) = fixture();
        let standard = source.join(".config/switchblade");
        fs::create_dir_all(source.join(".config")).unwrap();
        fs::rename(source.join("config"), &standard).unwrap();
        fs::write(
            standard.join("overrides.tsv"),
            "# switchblade-overrides v1\nP\tfile:sample\\test\n",
        )
        .unwrap();
        fs::create_dir_all(dst.join("config")).unwrap();
        let previous = dst.join("config/overrides.tsv");
        fs::write(&previous, "previous\n").unwrap();
        let mut args = vec![source.to_string_lossy().into_owned(), "--apply".into()];
        assert!(cli(&dst, &args).is_err());
        assert_eq!(fs::read_to_string(&previous).unwrap(), "previous\n");
        args.push("--replace".into());
        cli(&dst, &args).unwrap();
        assert!(
            fs::read_to_string(&previous)
                .unwrap()
                .contains("sample\\\\test")
        );
        cli(&dst, &["--rollback".into()]).unwrap();
        assert_eq!(fs::read_to_string(&previous).unwrap(), "previous\n");
        cli(&dst, &args).unwrap();
        cli(&dst, &["--finalize".into()]).unwrap();
        assert!(!dst.join(JOURNAL).exists());
        assert!(dst.join(TYPED).exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn weather_requires_history_and_preserves_checked_snapshots() {
        let (dir, source, dst) = fixture();
        let mut args = vec![source.to_string_lossy().into_owned(), "--apply".into()];
        let cfg = "config/weather.tsv";
        let cache = "share/weather-cache.tsv";
        let raw = "CITY\tSample\nNOW\tSample\t80\t70\t1\t1\t63\t40\t285\t0\t1795608000\n";
        fs::write(
            source.join(cfg),
            "Sample\nunits\tC\ncoords\t1.2345\t5.6789\n",
        )
        .unwrap();
        fs::write(source.join(cache), raw).unwrap();
        cli(&dst, &args).unwrap();
        assert!(!dst.join(cfg).exists() && !dst.join(cache).exists());
        cli(&dst, &["--rollback".into()]).unwrap();
        args.push("--history".into());
        let summary = cli(&dst, &args).unwrap();
        assert!(!summary.to_string().contains("Sample"));
        assert_eq!(fs::read_to_string(dst.join(cache)).unwrap(), raw);
        cli(&dst, &["--rollback".into()]).unwrap();
        assert!(!dst.join(cfg).exists() && !dst.join(cache).exists());
        fs::write(source.join(cache), "ERR\tbad\n").unwrap();
        assert!(cli(&dst, &args).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn malformed_active_flags_never_replace_an_existing_hidden_profile() {
        let (dir, source, dst) = fixture();
        fs::create_dir_all(dst.join("config")).unwrap();
        let previous = "# switchblade-overrides v2\nX\tcommand:clipboard\n";
        let old_settings = r#"{"search.files":false}"#;
        let file = "config/overrides.tsv";
        fs::write(dst.join(file), previous).unwrap();
        fs::write(dst.join(TYPED), old_settings).unwrap();
        let args = [
            source.to_string_lossy().into_owned(),
            "--apply".into(),
            "--replace".into(),
        ];
        let (active, inactive) = if cfg!(windows) {
            ("QW", "Q")
        } else {
            ("Q", "QW")
        };
        for tag in [
            "D", "B", "MN", active, "CT", "S", "U", "V", "CS", "FS", "IS", "LP", "F", "L", "T",
            "G", "GM", "Y",
        ] {
            let input =
                format!("# switchblade-overrides v2\nX\tcmd:calc_history\n{tag}\t1\n{tag}\t2\n");
            fs::write(source.join(file), input).unwrap();
            assert!(cli(&dst, &args[..1]).is_err(), "{tag}");
            assert!(cli(&dst, &args).is_err(), "{tag}");
            assert!(!dst.join(JOURNAL).exists());
            assert_eq!(fs::read_to_string(dst.join(file)).unwrap(), previous);
            assert_eq!(fs::read_to_string(dst.join(TYPED)).unwrap(), old_settings);
        }
        let input = format!(
            "# switchblade-overrides v2\nX\tcmd:calc_history\nX\tcmd:calc_history\n{inactive}\t2\n{active}\t0\nFS\t1\n"
        );
        fs::write(source.join(file), &input).unwrap();
        cli(&dst, &args).unwrap();
        let after = fs::read_to_string(dst.join(file)).unwrap();
        assert!(after.contains(&format!("{inactive}\t2\n")));
        let profile = crate::search::Profile::from_tsv("", &after);
        assert_eq!(profile.hidden().len(), 1);
        assert!(profile.hidden().contains("command:history"));
        let values = crate::settings::registry::overrides(&dst.join("config")).unwrap();
        assert_eq!(values["snippets.auto_expand"], false);
        assert_eq!(values["search.files"], true);
        cli(&dst, &["--rollback".into()]).unwrap();
        assert_eq!(fs::read_to_string(dst.join(file)).unwrap(), previous);
        assert_eq!(fs::read_to_string(dst.join(TYPED)).unwrap(), old_settings);
        assert_eq!(fs::read_to_string(source.join(file)).unwrap(), input);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_files_are_rejected_before_any_write() {
        let (dir, source, dst) = fixture();
        let args = vec![source.to_string_lossy().into_owned(), "--apply".into()];
        assert!(cli(&source, &args).is_err());
        fs::write(source.join("config/glass.tsv"), b"preset\t\xff\n").unwrap();
        assert!(cli(&dst, &args).is_err());
        assert!(!dst.exists());
        assert!(validate("share/translator.tsv", "v1\ten\tja\nbad").is_err());
        assert!(validate("config/quicklinks.tsv", "abc\tbad\tfile:///demo").is_err());
        #[cfg(unix)]
        {
            fs::remove_file(source.join("config/glass.tsv")).unwrap();
            std::os::unix::fs::symlink(
                source.join("config/overrides.tsv"),
                source.join("config/glass.tsv"),
            )
            .unwrap();
            assert!(cli(&dst, &args).unwrap_err().contains("regular file"));
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn imported_snippet_hotkeys_need_opt_in_and_a_unique_exported_owner() {
        let (dir, source, dst) = fixture();
        fs::write(
            source.join("config/snippets.tsv"),
            concat!(
                "SWITCHBLADE_SNIPPETS_V1\n",
                ";Sig\tSignoff\tstar\tprivate-body\n",
                ";dup\tFirst\tstar\tone\n;DUP\tSecond\tstar\ttwo\n"
            ),
        )
        .unwrap();
        fs::write(
            source.join("config/overrides.tsv"),
            concat!(
                "# switchblade-overrides v2\n",
                "H\tsnip:;sig\t0\t100\tprivate-label\n",
                "H\tsnip:;dup\t0\t101\tignored\n",
                "H\tsnip:;absent\t0\t109\tignored\n",
                "H\tsnip:#ff\t0\t103\tignored\n",
                "H\tql:g\t0\t111\tignored\n"
            ),
        )
        .unwrap();
        let mut args = vec![source.to_string_lossy().into_owned(), "--apply".into()];
        assert!(cli(&dst, &args).unwrap()["hotkeys"].is_null());
        assert!(!dst.join(hotkeys::ITEMS).exists());
        cli(&dst, &["--rollback".into()]).unwrap();
        args.pop();
        args.push("--hotkeys".into());
        let preview = cli(&dst, &args).unwrap();
        assert_eq!(
            preview["hotkeys"],
            json!({"items":1,"summon":false,"unsupported":4,"conflicts":[]})
        );
        assert!(!preview.to_string().contains("private-"));
        assert!(!dst.join(hotkeys::ITEMS).exists());
        args.push("--apply".into());
        cli(&dst, &args).unwrap();
        let bindings = crate::settings::bindings::load(&dst.join("config")).unwrap();
        assert_eq!(bindings.len(), 1);
        assert_eq!(bindings["snippet:;Sig"], "F8");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn shortcut_import_is_opt_in_and_preserves_other_assignments() {
        let (dir, source, dst) = fixture();
        fs::write(source.join("config/overrides.tsv"),concat!(
            "# switchblade-overrides v2\nP\tcmd:menu_items\nA\tcb\tcmd:clipboard\nX\tcmd:calc_history\nC\t1\n",
            "K\tcustom\t6\t40\nH\tcmd:clipboard\t6\t9\tmisleading-label\nH\tapp:private-fixture\t4\t122\tprivate\n",
            "H\tcmd:quit\t4\t4\tignored\nH\tcmd:tabs\t4\t76\tunsupported\n"
        )).unwrap();
        fs::write(source.join("share/usage.tsv"), "U\tcmd:clipboard\t100\nA\tcmd:chat\tcmd:calc_history\t110\nS\tcmd:unsupported\t10\t180\n").unwrap();
        let mut args = vec![source.to_string_lossy().into_owned(), "--apply".into()];
        let report = cli(&dst, &args).unwrap();
        assert!(report["hotkeys"].is_null());
        assert!(!dst.join(hotkeys::ITEMS).exists());
        let cfg = dst.join("config");
        assert!(
            !crate::settings::registry::overrides(&cfg)
                .unwrap()
                .contains_key("summon_hotkey")
        );
        let text = fs::read_to_string(cfg.join("overrides.tsv")).unwrap();
        for row in [
            "P\tcommand:menus\t0",
            "A\tcb\tcommand:clipboard",
            "X\tcommand:history",
        ] {
            assert!(text.contains(row));
        }
        cli(&dst, &["--rollback".into()]).unwrap();
        let items = r#"{"command:settings":"Alt+F2"}"#;
        let typed = r#"{"ui_scale":"large"}"#;
        fs::write(dst.join(hotkeys::ITEMS), items).unwrap();
        fs::write(dst.join(TYPED), typed).unwrap();
        args.pop();
        args.extend(["--hotkeys".into(), "--history".into()]);
        let report = cli(&dst, &args).unwrap();
        assert_eq!(
            report["hotkeys"],
            json!({"items":2,"summon":true,"unsupported":2,"conflicts":[]})
        );
        assert!(!report.to_string().contains("private"));
        args.push("--apply".into());
        assert!(cli(&dst, &args).is_err());
        args.push("--replace".into());
        cli(&dst, &args).unwrap();
        let bindings = crate::settings::bindings::load(&cfg).unwrap();
        assert_eq!(bindings["command:settings"], "Alt+F2");
        assert_eq!(bindings["command:clipboard"], "Alt+Shift+V");
        assert_eq!(bindings["app:private-fixture"], "Alt+F1");
        let preferences = crate::settings::registry::overrides(&cfg).unwrap();
        assert_eq!(preferences["summon_hotkey"], "opt+shift+k");
        assert_eq!(preferences["ui_scale"], "large");
        assert_eq!(
            fs::read_to_string(dst.join("share/usage.tsv")).unwrap(),
            "U\tcommand:clipboard\t100\nA\tcmd:chat\tcommand:history\t110\nS\tcmd:unsupported\t10\t180\n"
        );
        assert_eq!(cli(&dst, &args).unwrap()["changes"], json!([]));
        cli(&dst, &["--rollback".into()]).unwrap();
        assert_eq!(fs::read_to_string(dst.join(hotkeys::ITEMS)).unwrap(), items);
        assert_eq!(fs::read_to_string(dst.join(TYPED)).unwrap(), typed);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn replace_never_overrides_shortcut_conflicts() {
        let (dir, source, dst) = fixture();
        fs::write(source.join("config/overrides.tsv"),concat!(
            "# switchblade-overrides v2\nK\topt+space\nH\tcmd:emoji\t4\t120\tprivate\n",
            "H\tcmd:settings\t6\t9\tprivate\nH\tcmd:clipboard\t4\t49\tprivate\nH\tcmd:tabs\t1\t12\tprivate\n"
        )).unwrap();
        fs::create_dir_all(dst.join("config")).unwrap();
        let items = r#"{"command:settings":"Alt+F2"}"#;
        fs::write(dst.join(hotkeys::ITEMS), items).unwrap();
        fs::write(dst.join("config/hotkey.txt"), "Alt+Shift+K").unwrap();
        let mut args = vec![
            source.to_string_lossy().into_owned(),
            "--hotkeys".into(),
            "--replace".into(),
        ];
        let report = cli(&dst, &args).unwrap();
        assert_eq!(
            report["hotkeys"]["conflicts"],
            json!([
                "chord_already_bound_or_limit",
                "different_summon",
                "reserved_or_invalid",
                "summon_collision",
                "target_already_bound"
            ])
        );
        args.push("--apply".into());
        assert!(cli(&dst, &args).unwrap_err().contains("Shortcut conflict"));
        assert!(!dst.join(JOURNAL).exists() && !dst.join(TYPED).exists());
        assert_eq!(fs::read_to_string(dst.join(hotkeys::ITEMS)).unwrap(), items);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn glass_files_parse_numeric_ids_before_aliases_and_keep_unrecognized_rows() {
        let (dir, source, dst) = fixture();
        let file = "config/glass.tsv";
        let args = vec![source.to_string_lossy().into_owned(), "--apply".into()];
        for (raw, preset, backdrop) in [
            ("preset\t999\nbackdrop\tinvalid\n", "custom", "auto"),
            ("preset\t010\nbackdrop\t MiCa \n", "mist", "mica"),
            ("preset\t+11\nbackdrop\tOFF\n", "solid", "none"),
            ("preset\t10\r\nbackdrop\tblur\r\n", "custom", "acrylic"),
            ("preset\tsolid\nbackdrop\ttabbed\n", "custom", "tabbed"),
            (
                "preset\t2\npreset\t10\textra\nbackdrop\toff\nbackdrop\t\n",
                "obsidian",
                "auto",
            ),
            (
                "broken\nfill_r\t100\nbackdrop\tmica\textra\n",
                "dusk",
                "auto",
            ),
        ] {
            fs::write(source.join(file), raw).unwrap();
            cli(&dst, &args).unwrap();
            for (key, expected) in [("glass.preset", preset), ("glass.backdrop", backdrop)] {
                let row = crate::settings::registry::command(
                    &dst.join("config"),
                    false,
                    "get",
                    &[key.into()],
                )
                .unwrap();
                assert_eq!(row["value"], expected);
            }
            assert_eq!(fs::read_to_string(dst.join(file)).unwrap(), raw);
            cli(&dst, &["--rollback".into()]).unwrap();
            assert!(!dst.join(file).exists());
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_saved_glass_id_round_trips_without_expanding_the_public_enum() {
        let (dir, source, dst) = fixture();
        for (id, name) in [
            "custom", "dusk", "obsidian", "carbon", "custom1", "custom2", "custom3", "custom4",
            "custom5", "custom6", "mist", "solid", "dusk", "dusk", "dusk", "dusk",
        ]
        .into_iter()
        .enumerate()
        {
            let raw = format!(
                "preset\t{id}\nbackdrop\tblur\nfill_r\t1\nfill_g\t2\nfill_b\t3\nfill_alpha\t0.7\n"
            );
            fs::write(source.join("config/glass.tsv"), &raw).unwrap();
            if (4..=9).contains(&id) {
                fs::write(
                    source.join(format!("config/glass-custom-{}.tsv", id - 3)),
                    &raw,
                )
                .unwrap();
            }
            cli(
                &dst,
                &[source.to_string_lossy().into_owned(), "--apply".into()],
            )
            .unwrap();
            let values = crate::settings::registry::overrides(&dst.join("config")).unwrap();
            assert_eq!(values["glass.preset"], name);
            assert_eq!(values["glass.backdrop"], "acrylic");
            let active = crate::settings::glass::Fill::active(&dst).unwrap();
            assert_eq!(active.tint, [1, 2, 3]);
            if (4..=9).contains(&id) {
                assert_eq!(
                    crate::settings::glass::Fill::load(&dst, id as u8 - 3),
                    Some(active)
                );
            }
            cli(&dst, &["--rollback".into()]).unwrap();
        }
        assert!(crate::settings::registry::validate("glass.preset", json!("custom1")).is_err());
        fs::write(dst.join(TYPED), r#"{"glass.preset":"custom7"}"#).unwrap();
        assert!(crate::settings::registry::overrides(&dst.join("config")).is_err());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn incompatible_ai_settings_and_invalid_filters_fail_before_publication() {
        let (dir, source, dst) = fixture();
        for invalid in [
            "O\thttp://provider.invalid",
            "O\thttps://example.invalid/?parameter=1",
            "AM\tmissing-slash",
            "AM\tmodel/variant#",
            &format!("I\t{}", "a".repeat(129)),
        ] {
            fs::write(
                source.join("config/overrides.tsv"),
                format!("# switchblade-overrides v2\n{invalid}\n"),
            )
            .unwrap();
            assert!(
                cli(
                    &dst,
                    &[source.to_string_lossy().into_owned(), "--apply".into()]
                )
                .is_err()
            );
            assert!(!dst.exists());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
