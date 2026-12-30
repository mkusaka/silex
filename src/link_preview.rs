//! Text-only link cards. Parsing, display and filtering are offline. Fetching
//! requires a separate action on a validated, fixed-provider request.
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::{Ipv4Addr, ToSocketAddrs},
    process::{Command, Stdio},
};
use url::Url;

const UNAVAILABLE: &str = "No public link preview available";
const LIMIT: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    #[default]
    Article,
    Post,
    Pull,
    Issue,
    Repository,
    Commit,
    Video,
}
#[derive(Clone, Debug, Default)]
pub struct Card {
    pub kind: Kind,
    pub site: String,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub author: String,
    pub handle: String,
    pub reference: String,
    pub badge: String,
    pub stats: [String; 3],
    pub date: String,
    pub verified: bool,
    pub fetched: i64,
}

fn clean(input: &str, limit: usize) -> String {
    let mut result = String::new();
    for c in input.chars() {
        if result.len() + c.len_utf8() > limit {
            break;
        }
        result.push(
            if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') {
                ' '
            } else {
                c
            },
        );
    }
    result.trim().to_owned()
}
impl Card {
    /// LP1 fields 16 and 17 may hold untrusted paths. Never resolve them.
    pub fn decode(raw: &str) -> Option<Self> {
        if raw.len() > 8192 {
            return None;
        }
        let f = raw
            .strip_prefix("LP1:")?
            .split('\u{1f}')
            .collect::<Vec<_>>();
        if f.len() != 18 || f[3].trim().is_empty() {
            return None;
        }
        let kind = match f[0] {
            "0" => Kind::Article,
            "1" => Kind::Post,
            "2" => Kind::Pull,
            "3" => Kind::Issue,
            "4" => Kind::Repository,
            "5" => Kind::Commit,
            "6" => Kind::Video,
            _ => return None,
        };
        Some(Self {
            kind,
            fetched: f[1].parse().ok()?,
            site: clean(f[2], 80),
            title: clean(f[3], 240),
            subtitle: clean(f[4], 160),
            body: clean(f[5], 480),
            author: clean(f[6], 80),
            handle: clean(f[7], 80),
            reference: clean(f[8], 40),
            badge: clean(f[9], 24),
            stats: [11, 12, 13].map(|i| clean(f[i], 32)),
            date: clean(f[14], 40),
            verified: f[15] == "1",
        })
    }
    pub fn encode(&self) -> String {
        let fields = [
            (self.kind as u8).to_string(),
            self.fetched.to_string(),
            clean(&self.site, 80),
            clean(&self.title, 240),
            clean(&self.subtitle, 160),
            clean(&self.body, 480),
            clean(&self.author, 80),
            clean(&self.handle, 80),
            clean(&self.reference, 40),
            clean(&self.badge, 24),
            "0".into(),
            clean(&self.stats[0], 32),
            clean(&self.stats[1], 32),
            clean(&self.stats[2], 32),
            clean(&self.date, 40),
            u8::from(self.verified).to_string(),
            String::new(),
            String::new(),
        ];
        format!("LP1:{}", fields.join("\u{1f}"))
    }
    pub fn markdown(&self, raw: &str) -> Option<String> {
        let url = web_url(raw)?
            .to_string()
            .replace('(', "%28")
            .replace(')', "%29");
        let name = clean(&self.title, 240)
            .replace('\\', "\\\\")
            .replace('[', "\\[")
            .replace(']', "\\]");
        Some(format!("[{name}]({url})"))
    }
    pub fn search_terms(&self) -> String {
        let synonyms = match self.kind {
            Kind::Article => "link url web",
            Kind::Post => "tweet post x twitter",
            Kind::Pull => "pr pull request github",
            Kind::Issue => "issue bug github",
            Kind::Repository => "repo repository github",
            Kind::Commit => "commit sha github",
            Kind::Video => "video youtube watch",
        };
        [
            &self.site,
            &self.title,
            &self.subtitle,
            &self.body,
            &self.author,
            &self.handle,
            &self.reference,
            &self.badge,
            synonyms,
        ]
        .join(" ")
        .to_lowercase()
    }
}

fn web_url(raw: &str) -> Option<Url> {
    if raw.len() > 2048
        || raw
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return None;
    }
    let url = Url::parse(raw).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.host_str().is_some()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}
fn domain(url: &Url) -> &str {
    let name = url.host_str().unwrap_or_default();
    name.strip_prefix("www.").unwrap_or(name)
}
fn words(s: &str) -> String {
    s.split(['-', '_', '+'])
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}
fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}
fn segments(url: &Url) -> Vec<&str> {
    url.path().split('/').filter(|s| !s.is_empty()).collect()
}
fn video(url: &Url) -> Option<&str> {
    match (domain(url), segments(url).as_slice()) {
        ("youtu.be", [id]) | ("youtube.com" | "m.youtube.com", ["shorts", id]) => Some(*id),
        ("youtube.com" | "m.youtube.com", ["watch"]) => {
            url.query()?.split('&').find_map(|s| s.strip_prefix("v="))
        }
        _ => None,
    }
}

pub fn local(raw: &str) -> Option<Card> {
    let url = web_url(raw)?;
    let host = domain(&url);
    let parts = segments(&url);
    let title = parts
        .last()
        .map(|s| words(s))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| host.into());
    let mut card = Card {
        site: host.into(),
        title,
        subtitle: host.into(),
        ..Default::default()
    };
    match (host, parts.as_slice()) {
        ("github.com", [owner, repo, tail @ ..]) => {
            let full = format!("{owner}/{repo}");
            card.site = "GitHub".into();
            card.handle = full.clone();
            match tail {
                [kind @ ("pull" | "issues"), id, ..] if digits(id) => {
                    let pr = *kind == "pull";
                    card.kind = if pr { Kind::Pull } else { Kind::Issue };
                    card.title = format!("{full} #{id}");
                    card.subtitle = format!("{full} · {} #{id}", if pr { "PR" } else { "Issue" });
                    card.reference = format!("#{id}");
                }
                ["commit", sha, ..]
                    if sha
                        .get(..7)
                        .is_some_and(|s| s.bytes().all(|b| b.is_ascii_hexdigit())) =>
                {
                    card.kind = Kind::Commit;
                    card.reference = sha[..7].into();
                    card.title = format!("{full} @ {}", card.reference);
                    card.subtitle = format!("{full} · Commit {}", card.reference);
                }
                _ => {
                    card.kind = Kind::Repository;
                    card.title = if matches!(tail, ["blob" | "tree", _, ..]) {
                        format!("{} · {full}", parts.last()?)
                    } else {
                        full
                    };
                    card.subtitle = "github.com · Repository".into();
                }
            }
        }
        ("x.com" | "twitter.com" | "mobile.twitter.com", [handle, tail @ ..]) => {
            card.site = "X".into();
            card.handle = if *handle == "i" {
                "@x".into()
            } else {
                format!("@{handle}")
            };
            card.title = card.handle.clone();
            if let ["status", id, ..] = tail
                && digits(id)
            {
                card.kind = Kind::Post;
                card.reference = (*id).into();
                card.title.push_str(" · Post");
                card.subtitle = format!("x.com · {}", card.handle);
            }
        }
        ("youtube.com" | "m.youtube.com" | "youtu.be", _) if video(&url).is_some() => {
            card.kind = Kind::Video;
            card.site = "YouTube".into();
            card.reference = video(&url)?.into();
            card.title = format!("YouTube Video ({})", card.reference);
            card.subtitle = "youtube.com".into();
        }
        ("news.ycombinator.com", ["item"]) => {
            if let Some(id) = url
                .query()?
                .strip_prefix("id=")?
                .split('&')
                .next()
                .filter(|id| digits(id))
            {
                card.site = "Hacker News".into();
                card.title = format!("Hacker News #{id}");
                card.reference = id.into();
                card.badge = "HN".into();
            }
        }
        ("npmjs.com", ["package", _, ..]) => {
            card.site = "npm".into();
            card.title = parts[1..].join("/");
            card.badge = "npm".into();
            card.subtitle = "npmjs.com · package".into();
        }
        ("crates.io", ["crates", name, ..]) => {
            card.title = (*name).into();
            card.badge = "crate".into();
            card.subtitle = "crates.io · crate".into();
        }
        ("reddit.com", ["r", sub, _, _, title, ..]) => {
            card.site = "Reddit".into();
            card.title = words(title);
            card.subtitle = format!("reddit.com · r/{sub}");
        }
        ("linear.app", [_, "issue", id, title, ..]) => {
            card.site = "Linear".into();
            card.title = format!("{id} · {}", words(title));
            card.subtitle = "linear.app · Issue".into();
        }
        _ => (),
    }
    card.title = clean(&card.title, 240);
    card.subtitle = clean(&card.subtitle, 160);
    Some(card)
}

/// Network destinations are derived exclusively from trusted constants and
/// validated identifiers. There is no arbitrary URL or redirect fallback.
#[derive(Clone, Debug)]
pub struct Request {
    host: &'static str,
    path: String,
    card: Card,
}
fn ident(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    !s.is_empty()
        && s.len() <= 100
        && !s.starts_with('.')
        && ![
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "sk-",
            "glpat-",
            "xox",
            "akia",
            "npm_",
            "pypi-",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && ![
            "auth",
            "invite",
            "activate",
            "settings",
            "notifications",
            "unsubscribe",
            "login",
            "reset",
            "private",
            "token",
            "password",
            "secret",
            "session",
            "magic",
            "verify",
            "confirm",
            "oauth",
        ]
        .iter()
        .any(|v| lower.contains(v))
        && !(s.len() >= 32
            && s.bytes().any(|b| b.is_ascii_uppercase())
            && s.bytes().any(|b| b.is_ascii_lowercase())
            && s.bytes().any(|b| b.is_ascii_digit()))
}

pub fn request(raw: &str) -> Option<Request> {
    let url = web_url(raw)?;
    if !raw.starts_with("https://")
        || !raw.is_ascii()
        || url.port().is_some()
        || url.fragment().is_some()
        || raw.contains(['%', '\'', '"'])
        || raw.contains("/.")
        || raw[8..].contains("//")
        || raw[8..].split('/').next()?.contains('@')
    {
        return None;
    }
    let card = local(raw)?;
    let parts = segments(&url);
    let plain = url.query().is_none();
    let (host, path) = match (domain(&url), parts.as_slice()) {
        ("github.com", [owner, repo, tail @ ..]) if plain && ident(owner) && ident(repo) => {
            let suffix = match tail {
                [] => String::new(),
                ["pull", n] if digits(n) && n.len() <= 20 => format!("/pulls/{n}"),
                ["issues", n] if digits(n) && n.len() <= 20 => format!("/issues/{n}"),
                ["commit", sha]
                    if (7..=40).contains(&sha.len())
                        && sha.bytes().all(|b| b.is_ascii_hexdigit()) =>
                {
                    format!("/commits/{sha}")
                }
                _ => return None,
            };
            ("api.github.com", format!("/repos/{owner}/{repo}{suffix}"))
        }
        ("x.com" | "twitter.com" | "mobile.twitter.com", [user, "status", id])
            if plain && ident(user) && digits(id) && id.len() <= 20 =>
        {
            ("api.fxtwitter.com", format!("/i/status/{id}"))
        }
        ("youtu.be" | "youtube.com" | "m.youtube.com", _) => {
            let id = video(&url)?;
            if id.len() != 11
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || (!plain && (parts != ["watch"] || url.query()? != format!("v={id}")))
            {
                return None;
            }
            (
                "www.youtube.com",
                format!("/oembed?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{id}&format=json"),
            )
        }
        ("news.ycombinator.com", ["item"])
            if !card.reference.is_empty()
                && card.reference.len() <= 20
                && url.query()? == format!("id={}", card.reference) =>
        {
            (
                "hacker-news.firebaseio.com",
                format!("/v0/item/{}.json", card.reference),
            )
        }
        ("crates.io", ["crates", name]) if plain && ident(name) => {
            ("crates.io", format!("/api/v1/crates/{name}"))
        }
        ("npmjs.com", ["package", name]) if plain && ident(name) => {
            ("registry.npmjs.org", format!("/{name}/latest"))
        }
        ("npmjs.com", ["package", scope, name])
            if plain && scope.strip_prefix('@').is_some_and(ident) && ident(name) =>
        {
            ("registry.npmjs.org", format!("/{scope}%2F{name}/latest"))
        }
        _ => return None,
    };
    Some(Request { host, path, card })
}

pub(crate) fn public(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_documentation()
        && !ip.is_link_local()
        && a > 0
        && a < 224
        && !(a == 100 && (64..=127).contains(&b))
        && !(a == 198 && matches!(b, 18 | 19))
        && !matches!((a, b, c), (192, 0, 0) | (192, 88, 99))
}
fn text(v: &Value, n: usize) -> String {
    clean(v.as_str().unwrap_or_default(), n)
}

impl Request {
    pub fn provider(&self) -> &'static str {
        self.host
    }
    pub fn endpoint(&self) -> String {
        format!("https://{}{}", self.host, self.path)
    }
    fn parse(&self, body: &[u8], now: i64) -> Option<Card> {
        if body.len() > LIMIT {
            return None;
        }
        let v: Value = serde_json::from_slice(body).ok()?;
        if !v.is_object() || v["private"] == true {
            return None;
        }
        let mut card = self.card.clone();
        card.fetched = now;
        let (title, desc, author) = match self.host {
            "api.github.com" => match card.kind {
                Kind::Repository => {
                    if v["private"] != false {
                        return None;
                    }
                    card.badge = "Public".into();
                    card.stats = [
                        v["stargazers_count"]
                            .as_u64()
                            .map_or(String::new(), |n| format!("{n} stars")),
                        text(&v["language"], 32),
                        text(&v["license"]["spdx_id"], 32),
                    ];
                    (&v["full_name"], &v["description"], &v["owner"]["login"])
                }
                Kind::Commit => {
                    card.verified = v["commit"]["verification"]["verified"] == true;
                    if card.verified {
                        card.badge = "Verified".into()
                    }
                    (
                        &v["commit"]["message"],
                        &v["commit"]["message"],
                        &v["author"]["login"],
                    )
                }
                _ => {
                    if v["base"]["repo"]["private"] == true {
                        return None;
                    }
                    card.badge = if v["merged"] == true {
                        "Merged".into()
                    } else if v["draft"] == true {
                        "Draft".into()
                    } else {
                        text(&v["state"], 24)
                    };
                    card.stats = [
                        v["additions"]
                            .as_u64()
                            .map_or(String::new(), |n| format!("+{n}")),
                        v["deletions"]
                            .as_u64()
                            .map_or(String::new(), |n| format!("−{n}")),
                        v["changed_files"]
                            .as_u64()
                            .map_or(String::new(), |n| format!("{n} files")),
                    ];
                    (&v["title"], &v["body"], &v["user"]["login"])
                }
            },
            "api.fxtwitter.com" => {
                let post = &v["tweet"];
                (&post["text"], &post["text"], &post["author"]["name"])
            }
            "www.youtube.com" => (&v["title"], &Value::Null, &v["author_name"]),
            "hacker-news.firebaseio.com" => (&v["title"], &Value::Null, &v["by"]),
            "registry.npmjs.org" => {
                card.badge = text(&v["version"], 24);
                (&v["name"], &v["description"], &v["author"]["name"])
            }
            "crates.io" => {
                let pkg = &v["crate"];
                card.badge = text(&pkg["max_version"], 24);
                (&pkg["name"], &pkg["description"], &Value::Null)
            }
            _ => return None,
        };
        card.title = text(title, 240);
        if card.title.is_empty() {
            return None;
        }
        card.body = text(desc, 480);
        card.author = text(author, 80);
        Some(card)
    }

    /// Explicit public metadata lookup. No cookies, authentication, proxy,
    /// redirects, remote media, shell expansion or access to a browser profile.
    pub fn fetch(self) -> Result<Card, String> {
        let ip = (self.host, 443)
            .to_socket_addrs()
            .map_err(|_| UNAVAILABLE)?
            .find_map(|addr| match addr.ip() {
                std::net::IpAddr::V4(ip) if public(ip) => Some(ip),
                _ => None,
            })
            .ok_or(UNAVAILABLE)?;
        let resolve = format!("{}:443:{ip}", self.host);
        let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .args([
                "--disable",
                "--silent",
                "--fail",
                "--globoff",
                "--proto",
                "=https",
                "--noproxy",
                "*",
                "--resolve",
                &resolve,
                "--max-redirs",
                "0",
                "--max-time",
                "6",
                "--connect-timeout",
                "3",
                "--max-filesize",
                "1048576",
                "--user-agent",
                "Silex/0.1",
                "--write-out",
                "\n%{http_code}",
                "--config",
                "-",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| UNAVAILABLE)?;
        let mut data = Vec::new();
        let read = child
            .stdin
            .take()
            .is_some_and(|mut pipe| writeln!(pipe, "url = \"{}\"", self.endpoint()).is_ok())
            && child
                .stdout
                .take()
                .is_some_and(|out| out.take(LIMIT as u64 + 5).read_to_end(&mut data).is_ok());
        if !read || data.len() > LIMIT + 4 {
            let _ = child.kill();
        }
        if !child.wait().is_ok_and(|s| s.success()) {
            return Err(UNAVAILABLE.into());
        }
        let body = data.strip_suffix(b"\n200").ok_or(UNAVAILABLE)?;
        self.parse(body, chrono::Utc::now().timestamp())
            .ok_or_else(|| UNAVAILABLE.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_cards_are_structured_and_utf8_safe() {
        let pr = local("https://github.com/org/repo/pull/42").unwrap();
        assert_eq!(pr.kind, Kind::Pull);
        assert_eq!(pr.subtitle, "org/repo · PR #42");
        assert!(pr.search_terms().contains("pull request"));
        assert_eq!(
            local("https://github.com/org/repo/commit/0123456abcdef")
                .unwrap()
                .reference,
            "0123456"
        );
        assert_ne!(
            local("https://github.com/org/repo/commit/012345☃")
                .unwrap()
                .kind,
            Kind::Commit
        );
        assert_eq!(
            local("https://x.com/acme/status/12").unwrap().handle,
            "@acme"
        );
        assert_eq!(
            local("https://linear.app/org/issue/DEMO-1/check-this")
                .unwrap()
                .title,
            "DEMO-1 · check this"
        );
        assert_eq!(
            local("https://example.org/article-title").unwrap().title,
            "article title"
        );
        assert!(local("file:///example").is_none());
    }
    #[test]
    fn fixed_provider_allowlist_and_no_secrets() {
        for input in [
            "https://github.com/a/b",
            "https://github.com/a/b/commit/abcdef1",
            "https://github.com/a/b/pull/10",
            "https://github.com/a/b/issues/20",
            "https://x.com/demo/status/123",
            "https://youtu.be/AAAAAAAAAAA",
            "https://www.youtube.com/watch?v=AAAAAAAAAAA",
            "https://news.ycombinator.com/item?id=123",
            "https://npmjs.com/package/@scope/pkg",
            "https://crates.io/crates/serde",
        ] {
            assert!(request(input).is_some(), "{input}")
        }
        for input in [
            "https://127.0.0.1/a/b",
            "https://example.org/path",
            "http://github.com/org/repo",
            "https://github.com/org/repo?access_token=demo",
            "https://github.com/org/repo#token",
            "https://github.com/org/repo/blob/main/title",
            "https://github.com/org/repo/commit/not-a-sha",
            "https://x.com/user/status/12?extra=1",
            "https://github.com:1234/a/b",
            "https://github.com/a/secret",
            "https://user@github.com/a/b",
            "https://github.com/a/b/../c",
            "https://github.com/a/b%22",
            "https://github.com.example.org/a/b",
            "https://linear.app/o/issue/ENG-1/private",
            "https://www.youtube.com/watch?v=AAAAAAAAAAA&token=hidden",
            "https://news.ycombinator.com/item?id=12&token=demo",
        ] {
            assert!(request(input).is_none(), "{input}")
        }
        for ip in [
            "10.0.0.1",
            "127.0.0.1",
            "192.168.0.1",
            "100.64.0.1",
            "169.254.169.254",
            "198.18.0.1",
            "224.0.0.1",
            "192.0.2.3",
        ] {
            assert!(!public(ip.parse().unwrap()));
        }
    }
    #[test]
    fn metadata_is_bounded_and_local_paths_are_not_copied() {
        let request = request("https://github.com/example/project/pull/42").unwrap();
        assert_eq!(
            request.endpoint(),
            "https://api.github.com/repos/example/project/pulls/42"
        );
        let mut card=request.parse(br#"{"title":"Improve [layout]","merged":true,"user":{"login":"demo"},"changed_files":2,"body":"Two\nlines"}"#,55).unwrap();
        assert_eq!(card.badge, "Merged");
        assert_eq!(card.body, "Two lines");
        assert_eq!(card.stats[2], "2 files");
        assert_eq!(
            card.markdown("https://example.org/a(b)").unwrap(),
            r"[Improve \[layout\]](https://example.org/a%28b%29)"
        );
        card.body = "雪\u{1f}".repeat(300);
        let raw = card.encode();
        let round = Card::decode(&raw).unwrap();
        assert!(round.body.len() <= 480);
        assert_eq!(round.fetched, 55);
        assert_eq!(round.kind, Kind::Pull);
        assert!(
            !Card::decode(&(raw + "untrusted-path"))
                .unwrap()
                .encode()
                .contains("untrusted-path")
        );
        assert!(
            request
                .parse(br#"{"title":"Ignore","private":true}"#, 20)
                .is_none()
        );
        assert!(request.parse(&vec![b'x'; LIMIT + 1], 20).is_none());
    }
    #[test]
    fn synthetic_provider_payloads() {
        for (url, body) in [
            (
                "https://crates.io/crates/example",
                r#"{"crate":{"name":"Demo","max_version":"1.0"}}"#,
            ),
            (
                "https://npmjs.com/package/sample",
                r#"{"name":"Demo","version":"1.0"}"#,
            ),
            (
                "https://news.ycombinator.com/item?id=123",
                r#"{"title":"Demo","by":"Example"}"#,
            ),
            (
                "https://youtu.be/AAAAAAAAAAA",
                r#"{"title":"Demo","author_name":"Example"}"#,
            ),
            (
                "https://x.com/demo/status/123",
                r#"{"tweet":{"text":"Demo","author":{"name":"Example"}}}"#,
            ),
            (
                "https://github.com/demo/example",
                r#"{"full_name":"Demo","private":false}"#,
            ),
            (
                "https://github.com/demo/example/commit/abcdef1",
                r#"{"commit":{"message":"Demo"}}"#,
            ),
        ] {
            assert_eq!(
                request(url)
                    .unwrap()
                    .parse(body.as_bytes(), 1)
                    .unwrap()
                    .title,
                "Demo"
            );
        }
    }
}
