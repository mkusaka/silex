//! Explicit, bounded requests and an offline GIF library. No ambient provider credentials.
mod clip;
pub mod dictionary;
mod first_frame;
mod handoff;
mod opencode;
pub use clip::{Clip, gif_cli};
pub use handoff::QuickSession;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use url::Url;
pub type Cancel = Arc<AtomicBool>;
type Res<T> = Result<T, String>;
const MAX_JSON: usize = 1_048_576;
pub(crate) const RESPONSE_TOO_LARGE: &str = "Response too large.";
const STOP: &str = "Request cancelled.";
fn read(path: &Path, limit: usize) -> Res<String> {
    let meta = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(String::new()),
        _ => return Err("Cannot inspect the local file.".into()),
    };
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err("File is not a regular file or is too large.".into());
    }
    let mut out = String::new();
    fs::File::open(path)
        .and_then(|f| f.take(limit as u64 + 1).read_to_string(&mut out))
        .map_err(|_| "Could not read UTF-8 data.")?;
    if out.len() > limit {
        return Err("File too large.".into());
    }
    Ok(out)
}
/// Run a caller-built command with bounded output, cancellation and a deadline.
pub fn checked(
    cmd: &mut Command,
    input: Option<Vec<u8>>,
    cap: usize,
    stop: &Cancel,
    seconds: u64,
) -> Res<Vec<u8>> {
    if stop.load(Ordering::Relaxed) {
        return Err(STOP.into());
    }
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "Required command not available.")?;
    let out = child.stdout.take().ok_or("No output stream.")?;
    let writer = input
        .zip(child.stdin.take())
        .map(|(bytes, mut stream)| std::thread::spawn(move || stream.write_all(&bytes)));
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        out.take(cap as u64 + 1).read_to_end(&mut buf).map(|_| buf)
    });
    let at = Instant::now();
    let result = loop {
        if stop.load(Ordering::Relaxed) {
            break Err(STOP);
        }
        if at.elapsed() > Duration::from_secs(seconds) {
            break Err("Request timed out.");
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break Ok(()),
            Ok(Some(_)) | Err(_) => break Err("Request failed. Check provider or input."),
            _ => std::thread::sleep(Duration::from_millis(30)),
        }
    };
    if result.is_err() {
        let _ = child.kill();
    }
    let _ = child.wait();
    if let Some(w) = writer
        && !matches!(w.join(), Ok(Ok(())))
        && result.is_ok()
    {
        return Err("Could not send data.".into());
    }
    let data = reader
        .join()
        .map_err(|_| "Read worker stopped.")?
        .map_err(|_| "Response unreadable.")?;
    // The capped reader can cause a broken pipe in the producer. Report
    // the measured limit instead of mistaking that exit for a network error.
    if data.len() > cap && result != Err(STOP) {
        return Err(RESPONSE_TOO_LARGE.into());
    }
    result?;
    Ok(data)
}
fn transport(endpoint: &str) -> Res<Command> {
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    let url = Url::parse(endpoint).map_err(|_| "Invalid URL.")?;
    if loopback(&url) {
        cmd.args(["--disable", "--noproxy", "*"]);
    } else {
        cmd.arg("--disable");
    }
    cmd.args([
        "--silent",
        "--fail",
        "--globoff",
        "--connect-timeout",
        "4",
        "--max-time",
        "45",
        "--max-redirs",
        "0",
        "--proto",
        "=http,https",
        "--max-filesize",
        "1048576",
        "--suppress-connect-headers",
        "--user-agent",
        "Silex/0.1 (https://github.com/mkusaka/silex)",
    ]);
    Ok(cmd)
}
fn http(endpoint: &str, body: Option<Value>, stop: &Cancel) -> Res<Value> {
    let method = if body.is_some() { "POST" } else { "GET" };
    request(endpoint, body, stop, method, 45)
}
fn request(
    endpoint: &str,
    body: Option<Value>,
    stop: &Cancel,
    method: &str,
    timeout: u64,
) -> Res<Value> {
    let mut url = Url::parse(endpoint).map_err(|_| "Invalid URL.")?;
    let mut cmd = transport(endpoint)?;
    cmd.args([
        "--request",
        method,
        "--max-time",
        &timeout.to_string(),
        "--write-out",
        "\n%{http_code}",
    ]);
    if body.is_some() {
        cmd.args([
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
        ]);
    }
    url.set_fragment(None);
    cmd.args(["--url", url.as_str()]);
    let mut bytes = checked(
        &mut cmd,
        body.map(|v| v.to_string().into_bytes()),
        MAX_JSON + 4,
        stop,
        timeout + 2,
    )?;
    if ![b"\n200", b"\n201", b"\n202", b"\n204"]
        .iter()
        .any(|status| bytes.ends_with(*status))
    {
        return Err("Expected a successful JSON response.".into());
    }
    bytes.truncate(bytes.len() - 4);
    if bytes.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&bytes).map_err(|_| "Invalid JSON response.".into())
}
fn loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        Some(url::Host::Domain("localhost")) => true,
        _ => false,
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    pub opencode: bool,
    pub endpoint: String,
    pub model: String,
}
impl Default for Provider {
    fn default() -> Self {
        Self {
            opencode: false,
            endpoint: "http://127.0.0.1:11434/v1".into(),
            model: String::new(),
        }
    }
}
pub fn ai_model(app: &mut crate::Launcher, args: &[String]) -> Res<Value> {
    let config = app.home.join("config");
    let key = "opencode.ai_model";
    let next = match args {
        [] => None,
        [get] if get == "get" => None,
        [reset] if reset == "reset" => Some(""),
        [set, value] if set == "set" && !value.trim().is_empty() => {
            opencode::check_model(value.trim())?;
            Some(value.trim())
        }
        _ => return Err("Expected ai-model get, set provider/model[#variant] or reset.".into()),
    };
    if let Some(model) = next {
        if model.is_empty() {
            crate::settings::registry::command(&config, app.demo, "reset", &[key.into()])?;
        } else {
            crate::settings::registry::command(
                &config,
                app.demo,
                "set",
                &[key.into(), model.into()],
            )?;
        }
        app.options = crate::settings::registry::overrides(&config)?;
    }
    let configured = app
        .options
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default();
    let fallback = "server default";
    let active = if configured.is_empty() {
        fallback
    } else {
        configured
    };
    Ok(
        json!({"configured":configured,"is_default":configured.is_empty(),"builtin_model":active,"file_pack_model":active,"builtin_fallback":fallback}),
    )
}
fn model_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 240 && s.chars().all(|c| !c.is_control() && !c.is_whitespace())
}
impl Provider {
    fn normalized(&self) -> Res<String> {
        let raw = self.endpoint.trim();
        let url = Url::parse(raw).map_err(|_| "Enter the base URL including /v1.")?;
        if raw.len() > 2048
            || raw
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !(url.scheme() == "https" || url.scheme() == "http" && loopback(&url))
        {
            return Err("Use HTTPS or local HTTP. Remove credentials, query and fragment.".into());
        }
        Ok(url.as_str().trim_end_matches('/').to_owned())
    }
    /// Check a configured endpoint and model without reading a profile or contacting a provider.
    pub(crate) fn opencode(mut endpoint: String, model: String) -> Res<Self> {
        if endpoint.is_empty() {
            endpoint = "http://127.0.0.1:4096".into();
        }
        let provider = Self {
            opencode: true,
            endpoint,
            model,
        };
        provider.normalized()?;
        opencode::check_model(&provider.model)?;
        Ok(provider)
    }
    pub fn load(home: &Path) -> Res<Self> {
        let options = crate::settings::registry::overrides(&home.join("config"))?;
        Self::configured(home, &options)
    }
    pub fn configured(home: &Path, options: &serde_json::Map<String, Value>) -> Res<Self> {
        let value = |key: &str| {
            options
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_owned()
        };
        let endpoint = value("opencode.url");
        let model = value("opencode.ai_model");
        if !endpoint.is_empty() || !model.is_empty() {
            return Self::opencode(endpoint, model);
        }
        let raw = read(&home.join("config/ai.json"), 8192)?;
        if raw.is_empty() {
            return Ok(Self::default());
        }
        let v: Value = serde_json::from_str(&raw).map_err(|_| "Invalid AI settings.")?;
        let p = Self {
            opencode: false,
            endpoint: v["endpoint"].as_str().ok_or("Missing endpoint.")?.into(),
            model: v["model"].as_str().ok_or("Missing model.")?.into(),
        };
        p.normalized()?;
        if !model_id(&p.model) {
            return Err("Invalid model name.".into());
        }
        Ok(p)
    }
    pub fn save(&self, home: &Path) -> Res<()> {
        let endpoint = self.normalized()?;
        if self.opencode {
            opencode::check_model(&self.model)?;
            let config = home.join("config");
            crate::settings::registry::save_opencode(&config, &endpoint, &self.model)?;
            return Ok(());
        }
        if !model_id(&self.model) {
            return Err("Choose or enter a model first.".into());
        }
        let config = home.join("config");
        crate::private_dir(&config)
            .and_then(|_| {
                crate::save(
                    &config.join("ai.json"),
                    &json!({"endpoint":endpoint,"model":self.model}).to_string(),
                )
            })
            .map_err(|_| "Could not save AI settings.")?;
        let current = crate::settings::registry::overrides(&config)?;
        if current.contains_key("opencode.url") || current.contains_key("opencode.ai_model") {
            crate::settings::registry::save_opencode(&config, "", "")?;
        }
        Ok(())
    }
    pub fn models(&self, stop: &Cancel) -> Res<Vec<String>> {
        if self.opencode {
            return opencode::models(&self.normalized()?, stop);
        }
        catalog(&http(
            &format!("{}/models", self.normalized()?),
            None,
            stop,
        )?)
    }
    pub fn ask(&self, history: &[(String, String)], prompt: &str, stop: &Cancel) -> Res<String> {
        if self.opencode {
            return opencode::ask(self, history, prompt, stop, false).map(|r| r.0);
        }
        let payload = self.payload(history, prompt)?;
        answer(&http(
            &format!("{}/chat/completions", self.normalized()?),
            Some(payload),
            stop,
        )?)
    }
    /// Desktop callers can explicitly transfer the most recent local answer.
    pub fn ask_desktop(
        &self,
        history: &[(String, String)],
        prompt: &str,
        stop: &Cancel,
    ) -> Res<(String, Option<QuickSession>)> {
        if self.opencode {
            opencode::ask(self, history, prompt, stop, true)
        } else {
            self.ask(history, prompt, stop).map(|answer| (answer, None))
        }
    }
    fn payload(&self, history: &[(String, String)], prompt: &str) -> Res<Value> {
        if !model_id(&self.model) {
            return Err("Set a default model first.".into());
        }
        if prompt.trim().is_empty() || prompt.len() > 16384 || prompt.contains('\0') {
            return Err("Enter a message up to 16 KiB.".into());
        }
        let mut messages = Vec::new();
        let mut size = prompt.len();
        for (q, a) in history.iter().rev().take(8) {
            size += q.len() + a.len();
            if size > 65536 {
                break;
            }
            messages.push(json!({"role":"assistant","content":a}));
            messages.push(json!({"role":"user","content":q}));
        }
        messages.reverse();
        messages.push(json!({"role":"user","content":prompt}));
        Ok(json!({"model":self.model,"stream":false,"messages":messages}))
    }
}
fn catalog(v: &Value) -> Res<Vec<String>> {
    let mut models: Vec<_> = v["data"]
        .as_array()
        .ok_or("Missing model catalog.")?
        .iter()
        .filter_map(|row| row["id"].as_str())
        .filter(|s| model_id(s))
        .take(1024)
        .map(str::to_owned)
        .collect();
    models.sort();
    models.dedup();
    if models.is_empty() {
        return Err("No models found.".into());
    }
    Ok(models)
}
fn answer(v: &Value) -> Res<String> {
    v["choices"][0]["message"]["content"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 65536)
        .map(str::to_owned)
        .ok_or("No text reply or response longer than 64 KiB.".into())
}

#[derive(Default, Clone, Debug)]
pub struct Entry {
    pub source: String,
    pub syllables: String,
    pub derivatives: Vec<String>,
    pub notes: Vec<String>,
    pub word: String,
    pub pronunciation: String,
    pub definitions: Vec<String>,
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
    pub etymology: Vec<String>,
}
pub fn dictionary_query(raw: &str) -> (usize, &str) {
    let text = raw.trim();
    if let Some((prefix, word)) = text.split_once(' ')
        && !prefix.eq_ignore_ascii_case("dictionary")
        && let Some(tab) = dictionary::tab_keyword(prefix)
    {
        (tab, word.trim())
    } else {
        (0, text)
    }
}
fn word(raw: &str) -> Res<String> {
    let word = dictionary_query(raw).1.trim().to_lowercase();
    if !(2..=64).contains(&word.len())
        || !word.chars().any(char::is_alphabetic)
        || !word
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '\'' | '-'))
    {
        return Err("Enter a word or phrase, up to 64 bytes.".into());
    }
    Ok(word)
}
fn clean(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(1200)
        .collect()
}
fn add(out: &mut Vec<String>, s: &str) {
    let t = clean(s);
    if !t.is_empty() && out.len() < 100 && !out.contains(&t) {
        out.push(t)
    }
}
fn parse_tsv(raw: &str) -> Res<Entry> {
    let mut item = Entry::default();
    let mut pos = "";
    let mut ready = false;
    for line in raw.lines().take(2048) {
        let f: Vec<_> = line.splitn(10, '\t').collect();
        match f.as_slice() {
            ["DICT_V1", status, tail @ ..] => {
                ready = *status == "OK";
                item.source = clean(tail.first().copied().unwrap_or_default());
            }
            ["HEAD", head, syllables, ipa, ..] => {
                item.syllables = clean(syllables);
                item.word = clean(head);
                item.pronunciation = clean(ipa)
            }
            ["POS", p, ..] => pos = p,
            ["DEF", _, _, _, meaning, more @ ..] => {
                let example = more
                    .first()
                    .copied()
                    .filter(|x| !x.is_empty())
                    .map(|s| format!(" — {s}"))
                    .unwrap_or_default();
                add(&mut item.definitions, &format!("{pos}  {meaning}{example}"))
            }
            ["DERIV", details @ ..] => add(&mut item.derivatives, &details.join(" ")),
            ["NOTE", _, details @ ..] => add(&mut item.notes, &details.join(" — ")),
            ["SYN", _, _, _, syn, ..] => add(&mut item.synonyms, syn),
            ["ANT", ant, ..] => add(&mut item.antonyms, ant),
            ["ETYM" | "ROOT", rest @ ..] => add(&mut item.etymology, &rest.join(" ")),
            _ => (),
        }
    }
    if !ready || item.word.is_empty() {
        return Err("No dictionary entry.".into());
    }
    Ok(item)
}
fn slug(word: &str) -> String {
    let mut out = String::new();
    for b in word.as_bytes() {
        match b {
            b'a'..=b'z' | b'-' => out.push(*b as char),
            b' ' | b'\'' => out.push('_'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out.trim_end_matches('_').to_owned()
}
pub fn local_dictionary(home: &Path, raw: &str) -> Res<Entry> {
    let w = word(raw)?;
    let data = read(
        &home.join("share/dict").join(format!("{}.tsv", slug(&w))),
        MAX_JSON,
    )?;
    if data.is_empty() {
        return Err("No local entry. Choose a lookup source.".into());
    }
    parse_tsv(&data)
}
fn lexicon(v: &Value, w: &str) -> Entry {
    let mut item = Entry {
        word: w.into(),
        ..Default::default()
    };
    for obj in v.as_array().into_iter().flatten().take(8) {
        if let Some(ipa) = obj["phonetic"].as_str() {
            item.pronunciation = clean(ipa)
        }
        if let Some(origin) = obj["origin"].as_str() {
            add(&mut item.etymology, origin);
        }
        for m in obj["meanings"].as_array().into_iter().flatten().take(32) {
            let pos = m["partOfSpeech"].as_str().unwrap_or_default();
            for d in m["definitions"].as_array().into_iter().flatten().take(32) {
                if let Some(def) = d["definition"].as_str() {
                    let example = d["example"]
                        .as_str()
                        .map(|s| format!(" — {s}"))
                        .unwrap_or_default();
                    add(&mut item.definitions, &format!("{pos}  {def}{example}"));
                }
            }
            for term in std::iter::once(m).chain(m["definitions"].as_array().into_iter().flatten())
            {
                for x in term["synonyms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .take(32)
                {
                    add(&mut item.synonyms, x)
                }
                for x in term["antonyms"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .take(32)
                {
                    add(&mut item.antonyms, x)
                }
            }
        }
    }
    item
}
fn origin(v: &Value) -> Option<String> {
    let text = v["query"]["pages"].as_object()?.values().next()?["extract"].as_str()?;
    let mut found = false;
    let mut english = false;
    let mut lines = Vec::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("==") {
            if found {
                break;
            }
            let heading = line.trim_matches('=').trim();
            if !line.starts_with("===") {
                english = heading == "English";
            }
            found = english && heading.starts_with("Etymology");
        } else if found && !line.is_empty() {
            lines.push(line);
        }
    }
    (!lines.is_empty()).then(|| clean(&lines.join(" ")))
}
pub fn lookup(raw: &str, stop: &Cancel) -> Res<Entry> {
    lookup_with(raw, [true; 3], stop)
}
pub fn lookup_with(raw: &str, providers: [bool; 3], stop: &Cancel) -> Res<Entry> {
    lookup_from(raw, providers, stop, |url| http(url, None, stop))
}
fn lookup_from(
    raw: &str,
    providers: [bool; 3],
    stop: &Cancel,
    mut fetch: impl FnMut(&str) -> Res<Value>,
) -> Res<Entry> {
    let word = word(raw)?;
    let q = url::form_urlencoded::byte_serialize(word.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    let mut item = Entry {
        word: word.clone(),
        ..Default::default()
    };
    let mut sources = vec![];
    let urls = [
        format!("https://api.dictionaryapi.dev/api/v2/entries/en/{q}"),
        format!("https://api.datamuse.com/words?ml={q}&max=20"),
        format!(
            "https://en.wiktionary.org/w/api.php?action=query&titles={q}&prop=extracts&explaintext=1&format=json"
        ),
    ];
    for (i, url) in urls.iter().enumerate() {
        if stop.load(Ordering::Relaxed) {
            return Err(STOP.into());
        }
        if !providers[i] {
            continue;
        }
        let Ok(data) = fetch(url) else { continue };
        match i {
            0 => {
                item = lexicon(&data, &word);
                if !item.definitions.is_empty()
                    || !item.synonyms.is_empty()
                    || !item.etymology.is_empty()
                {
                    sources.push("Dictionary API");
                }
            }
            1 => {
                let before = item.synonyms.len();
                for term in data
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v["word"].as_str())
                {
                    add(&mut item.synonyms, term);
                }
                if before != item.synonyms.len() {
                    sources.push("Datamuse");
                }
            }
            _ => {
                if let Some(text) = origin(&data) {
                    add(&mut item.etymology, &text);
                    sources.push("Wiktionary");
                }
            }
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Err(STOP.into());
    }
    if sources.is_empty() {
        return Err("No entry found or selected services unavailable.".into());
    }
    item.source = sources.join(" · ");
    Ok(item)
}

#[derive(Clone, Debug, Default)]
pub struct Gif {
    pub name: String,
    pub tags: String,
    pub source: String,
    pub path: PathBuf,
}
pub fn gifs(home: &Path) -> Res<Vec<Gif>> {
    library(&gif_settings(home)?.0)
}
fn gif_settings(home: &Path) -> Res<(PathBuf, usize)> {
    let mut limit = 2048;
    let config = home.join("config");
    let settings = read(&config.join("gif.tsv"), 65536)?;
    let mut root = config.join("gifs");
    for line in settings.lines() {
        if let Some((k, v)) = line.split_once('\t')
            && k.trim().eq_ignore_ascii_case("max_kb")
            && let Ok(n @ 64..=16384) = v.trim().parse::<usize>()
        {
            limit = n
        }
        if let Some((k, v)) = line.split_once('\t')
            && k.trim().eq_ignore_ascii_case("library")
            && !v.trim().is_empty()
        {
            let value = v.trim();
            root = if let Some(tail) = value.strip_prefix("~/") {
                let user = std::env::var_os("HOME")
                    .or_else(|| std::env::var_os("USERPROFILE"))
                    .ok_or("No home directory.")?;
                PathBuf::from(user).join(tail)
            } else {
                PathBuf::from(value)
            };
            if !root.is_absolute() {
                return Err("GIF library must use an absolute path.".into());
            }
        }
    }
    Ok((root, limit * 1024))
}
fn library(root: &Path) -> Res<Vec<Gif>> {
    if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Err("Create a GIF folder or configure gif.tsv.".into());
    }
    let raw = read(&root.join("gifs.tsv"), MAX_JSON)?;
    let mut rows = BTreeMap::new();
    for line in raw.lines().take(10000) {
        if line.starts_with('#') || line.len() > 4096 {
            continue;
        }
        let mut fields = line.split('\t').map(str::trim);
        let key = fields
            .next()
            .unwrap_or_default()
            .trim_matches('/')
            .trim_start_matches("./")
            .to_lowercase();
        let tags = fields.next().unwrap_or_default();
        let source = fields.next().unwrap_or_default();
        rows.insert(key, (tags, source));
    }
    let mut items = Vec::new();
    for prefix in ["", "gifs/"] {
        let path = root.join(prefix);
        if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let mut files = Vec::new();
        for e in fs::read_dir(path)
            .map_err(|_| "Cannot list GIF library.")?
            .take(10000)
            .flatten()
        {
            if !e.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let Ok(name) = e.file_name().into_string() else {
                continue;
            };
            let lower = name.to_lowercase();
            if name.starts_with('.')
                || !lower.ends_with(".gif")
                || name.chars().any(char::is_control)
            {
                continue;
            }
            let (tags, source) = rows
                .get(&format!("{prefix}{lower}"))
                .or_else(|| rows.get(&lower))
                .copied()
                .unwrap_or_default();
            files.push(Gif {
                name: name[..name.len() - 4].replace(['-', '_'], " "),
                tags: tags.into(),
                source: source.into(),
                path: e.path(),
            });
        }
        files.sort_by_cached_key(|g| {
            g.path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase()
        });
        items.extend(files);
    }
    Ok(items)
}
pub fn filter(items: &[Gif], query: &str) -> Vec<usize> {
    let q = query.to_lowercase();
    let words: Vec<_> = q.split_whitespace().collect();
    let Some(first) = words.first() else {
        return (0..items.len()).collect();
    };
    let mut hits = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let name = item.name.to_lowercase();
        let file = item.path.file_name().unwrap_or_default().to_string_lossy();
        let hay = format!("{} {} {}", name, item.tags, file).to_lowercase();
        if words.iter().all(|w| hay.contains(w)) {
            let tier = if name.starts_with(first) {
                0
            } else if name.contains(first) {
                1
            } else {
                2
            };
            hits.push((tier, i))
        }
    }
    hits.sort_unstable();
    hits.into_iter().map(|(_, i)| i).collect()
}
pub const SIZE: [usize; 2] = [256, 144];
pub const FRAME: usize = SIZE[0] * SIZE[1] * 4;
pub fn preview(path: &Path, stop: &Cancel) -> Res<Vec<u8>> {
    decode_gif(path, stop, false)
}
pub fn thumbnail(path: &Path, stop: &Cancel) -> Res<Vec<u8>> {
    decode_gif(path, stop, true)
}
fn decode_gif(path: &Path, stop: &Cancel, still: bool) -> Res<Vec<u8>> {
    if stop.load(Ordering::Relaxed) {
        return Err(STOP.into());
    }
    if !path
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() <= 16 * 1024 * 1024)
    {
        return Err("Select a regular GIF up to 16 MiB.".into());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|f| f.take(16 * 1024 * 1024 + 1).read_to_end(&mut bytes))
        .map_err(|_| "Cannot load GIF.")?;
    if bytes.len() < 10
        || bytes.len() > 16 * 1024 * 1024
        || !matches!(&bytes[..6], b"GIF87a" | b"GIF89a")
        || u16::from_le_bytes([bytes[6], bytes[7]]) > 4096
        || u16::from_le_bytes([bytes[8], bytes[9]]) > 4096
    {
        return Err("Unsupported GIF dimensions or format.".into());
    }
    if still {
        first_frame::isolate(&mut bytes).ok_or("Invalid first frame.")?;
    }
    let mut cmd = Command::new(if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    });
    let filter = if still {
        "scale=256:144:force_original_aspect_ratio=decrease,pad=256:144:(ow-iw)/2:(oh-ih)/2"
    } else {
        "fps=8,scale=256:144:force_original_aspect_ratio=decrease,pad=256:144:(ow-iw)/2:(oh-ih)/2"
    };
    cmd.args([
        "-v",
        "error",
        "-threads",
        "1",
        "-filter_threads",
        "1",
        "-max_pixels",
        "16777216",
        "-protocol_whitelist",
        "pipe",
        "-f",
        "gif",
        "-i",
        "pipe:0",
        "-frames:v",
        if still { "1" } else { "64" },
        "-vf",
        filter,
        "-pix_fmt",
        "rgba",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    let data = checked(
        &mut cmd,
        Some(bytes),
        if still { FRAME } else { FRAME * 64 },
        stop,
        if still { 4 } else { 10 },
    )?;
    if data.is_empty() || !data.len().is_multiple_of(FRAME) {
        return Err("GIF could not be decoded.".into());
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    pub(super) struct Temp(pub(super) PathBuf);
    impl Temp {
        pub(super) fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("silex-services-{}", getrandom::u64().unwrap()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn model_storage_and_explicit_transport() {
        let temp = Temp::new();
        let mut p = Provider {
            model: "local/chat".into(),
            ..Default::default()
        };
        assert!(p.payload(&[], "  ").is_err());
        p.save(&temp.0).unwrap();
        assert_eq!(Provider::load(&temp.0).unwrap(), p);
        for bad in [
            "http://example.com/v1",
            "https://u:p@example.test/v1",
            "file:///tmp",
            "https://example.test?q=v",
            "https://example.test/#ref",
        ] {
            p.endpoint = bad.into();
            assert!(p.save(&temp.0).is_err());
        }
        p.endpoint = "http://[::1]:9988/v1/".into();
        assert_eq!(p.normalized().unwrap(), "http://[::1]:9988/v1");
        assert_eq!(
            catalog(&json!({"data":[{"id":"b"},{"id":"a"},{"id":"b"},{"id":"x y"}]})).unwrap(),
            ["a", "b"]
        );
        assert!(answer(&json!({"error":{"message":"details"}})).is_err());
        assert_eq!(
            answer(&json!({"choices":[{"message":{"content":"いいね"}}]})).unwrap(),
            "いいね"
        );
        let body = p
            .payload(&[("first".into(), "reply".into())], "next")
            .unwrap();
        assert_eq!(body["messages"][0]["content"], "first");
        assert_eq!(body["messages"][1]["role"], "assistant");
        assert_eq!(body["messages"][2]["content"], "next");
        let stop = Arc::new(AtomicBool::new(true));
        assert_eq!(p.ask(&[], "blocked", &stop).unwrap_err(), STOP);
    }
    #[test]
    fn opencode_profile_and_switching() {
        let temp = Temp::new();
        let mut provider = Provider {
            endpoint: "http://127.0.0.1:4096".into(),
            model: "demo/local#fast".into(),
            opencode: true,
        };
        provider.save(&temp.0).unwrap();
        let config = temp.0.join("config");
        let map = crate::settings::registry::overrides(&config).unwrap();
        assert_eq!(map["opencode.url"], provider.endpoint);
        assert_eq!(map["opencode.ai_model"], provider.model);
        assert_eq!(Provider::configured(&temp.0, &map).unwrap(), provider);
        for invalid in ["no-provider", "abc/", "abc/chat#", "/bad", "test/chat#a#b"] {
            provider.model = invalid.to_owned();
            assert!(provider.save(&temp.0).is_err());
        }
        provider.model.clear();
        provider.save(&temp.0).unwrap();
        assert_eq!(Provider::load(&temp.0).unwrap(), provider);
        let alternate = Provider {
            model: "local".into(),
            ..Default::default()
        };
        alternate.save(&temp.0).unwrap();
        assert_eq!(Provider::load(&temp.0).unwrap(), alternate);
    }
    #[test]
    fn dictionary_wire_and_providers() {
        let t = Temp::new();
        fs::create_dir_all(t.0.join("share/dict")).unwrap();
        fs::write(t.0.join("share/dict/sea_ice.tsv"),"DICT_V1\tOK\tExample\r\nHEAD\tsea ice\t\tphonetics\nPOS\tnoun\nDEF\t1\t0\t\tfrozen seawater\nSYN\t1\t1\t\tice\nANT\twater\nETYM\tmodern\tcompound").unwrap();
        let e = local_dictionary(&t.0, "syn Sea Ice").unwrap();
        assert_eq!(e.source, "Example");
        let terms = lookup_from("ice", [false, true, false], &Cancel::default(), |url| {
            assert!(url.starts_with("https://api.datamuse.com/"));
            Ok(json!([{"word":"snow"}]))
        })
        .unwrap();
        assert_eq!(terms.source, "Datamuse");
        assert_eq!(terms.synonyms, ["snow"]);
        assert!(
            lookup_from("ice", [false; 3], &Cancel::default(), |_| panic!(
                "all disabled"
            ))
            .is_err()
        );
        assert_eq!(e.synonyms, ["ice"]);
        assert_eq!(e.antonyms, ["water"]);
        assert_eq!(e.etymology, ["modern compound"]);
        assert!(word("../outside").is_err());
        assert_eq!(dictionary_query("origin  moon"), (2, "moon"));
        let parsed = lexicon(
            &json!([{"meanings":[{"partOfSpeech":"verb","definitions":[{"definition":"move","example":"move on","synonyms":["walk"]}],"synonyms":["walk","step"]}]}]),
            "advance",
        );
        assert_eq!(parsed.synonyms, ["walk", "step"]);
        assert!(parsed.definitions[0].contains("move on"));
        assert_eq!(origin(&json!({"query":{"pages":{"12":{"extract":"== English ==\n=== Etymology ===\nRoot\n=== Verb ===\nignore"}}}})).unwrap(),"Root");
    }
    #[test]
    fn local_tags_order_and_limits() {
        let t = Temp::new();
        let root = t.0.join("config/gifs");
        fs::create_dir_all(root.join("gifs")).unwrap();
        for file in [
            "Ship-It.GIF",
            "gifs/ready_set.gif",
            "ignore.jpg",
            ".hidden.gif",
            "a-ship.gif",
        ] {
            fs::write(root.join(file), "invalid image").unwrap();
        }
        fs::write(root.join("gifs.tsv"),"file\ttags\tsource\n./SHIP-it.gif\tdeploy\nready_set.gif\tship deploy\tlink\nabsent.gif\tignore").unwrap();
        let files = gifs(&t.0).unwrap();
        assert_eq!(files.len(), 3);
        assert_eq!(files[2].source, "link");
        assert_eq!(filter(&files, "ship"), [1, 0, 2]);
        assert_eq!(filter(&files, "ship deploy"), [1, 2]);
        assert!(preview(&files[0].path, &Default::default()).is_err());
    }
}
