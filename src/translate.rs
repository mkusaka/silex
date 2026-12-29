//! Translation is explicit. Only the provider command reads stdin and contacts Google.
use serde_json::{Value, json};
use std::{
    io::{self, Read, Write},
    process::{Command, Stdio},
};

const LANGUAGES: [&str; 25] = [
    "auto", "en", "es", "fr", "de", "it", "pt", "nl", "ca", "sv", "pl", "uk", "ru", "el", "tr",
    "ar", "he", "hi", "ja", "ko", "zh-CN", "zh-TW", "vi", "th", "id",
];
const MAX_TEXT: u64 = 4800;
const MAX_REPLY: u64 = 65536;
const USAGE: &str =
    "expected translate languages or translate google SOURCE TARGET with text on stdin";

fn request(mut curl: Command, url: &str, text: &str) -> Result<Vec<u8>, String> {
    // curl reads the value from stdin, so process listings omit the source text.
    let mut child = curl
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--globoff",
            "--proto",
            "=https",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "4",
            "--max-time",
            "8",
            "--max-filesize",
            "65536",
            "--write-out",
            "\n%{http_code}",
            "--get",
            "--data-urlencode",
            "q@-",
            "--url",
            url,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "curl unavailable")?;
    let mut bytes = Vec::new();
    let result = (|| -> io::Result<()> {
        child.stdin.take().unwrap().write_all(text.as_bytes())?;
        child
            .stdout
            .take()
            .unwrap()
            .take(MAX_REPLY + 5)
            .read_to_end(&mut bytes)?;
        Ok(())
    })();
    if result.is_err() || bytes.len() as u64 > MAX_REPLY + 4 {
        let _ = child.kill();
        let _ = child.wait();
        return Err("translation response unreadable or too large".into());
    }
    if !child.wait().is_ok_and(|status| status.success()) || !bytes.ends_with(b"\n200") {
        return Err("translation request failed or timed out".into());
    }
    bytes.truncate(bytes.len() - 4);
    Ok(bytes)
}

fn translate(
    args: &[String],
    input: impl Read,
    send: impl FnOnce(&str, &str) -> Result<Vec<u8>, String>,
) -> Result<String, String> {
    if matches!(args, [op] if op == "languages") {
        return Ok(json!({"source":LANGUAGES,"target":LANGUAGES[1..]}).to_string());
    }
    let [provider, source, target] = args else {
        return Err(USAGE.into());
    };
    if provider != "google" {
        return Err(USAGE.into());
    }
    if !LANGUAGES.contains(&source.as_str()) || !LANGUAGES[1..].contains(&target.as_str()) {
        return Err("unsupported language, see translate languages".into());
    }
    let mut text = String::new();
    input
        .take(MAX_TEXT + 1)
        .read_to_string(&mut text)
        .map_err(|_| "expected at most 4800 bytes of UTF-8 text")?;
    if text.trim().is_empty() || text.len() as u64 > MAX_TEXT || text.contains('\0') {
        return Err("expected 1 to 4800 bytes of nonblank UTF-8 text without NUL".into());
    }
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl={source}&tl={target}&dt=t"
    );
    let raw = send(&url, &text)?;
    let data: Value = serde_json::from_slice(&raw).map_err(|_| "invalid translation response")?;
    let translation = data[0]
        .as_array()
        .ok_or("missing translation")?
        .iter()
        .filter_map(|segment| segment[0].as_str())
        .collect::<String>();
    if translation.trim().is_empty() {
        return Err("empty translation".into());
    }
    let detected = data[2].as_str().filter(|code| {
        (1..=16).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-')
    });
    Ok(json!({"provider":provider,"source":source,"target":target,"detected":detected,"translation":translation}).to_string())
}

pub fn cli(args: &[String]) -> Result<String, String> {
    translate(args, io::stdin(), send)
}
fn send(url: &str, text: &str) -> Result<Vec<u8>, String> {
    let curl = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    request(curl, url, text)
}
pub fn google(source: &str, target: &str, text: &str) -> Result<String, String> {
    translate(
        &["google".into(), source.into(), target.into()],
        text.as_bytes(),
        send,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args() -> [String; 3] {
        ["google".into(), "auto".into(), "es".into()]
    }

    #[test]
    fn no_implicit_provider_or_invalid_input() {
        let offline = |_: &str, _: &str| panic!("unexpected network request");
        let list = translate(&["languages".into()], &[][..], offline).unwrap();
        let list: Value = serde_json::from_str(&list).unwrap();
        assert_eq!(list["source"].as_array().unwrap().len(), 25);
        assert_eq!(list["target"].as_array().unwrap().len(), 24);
        for (idx, invalid) in [(0, "automatic"), (1, "en&tl=es"), (2, "auto")] {
            let mut a = args();
            a[idx] = invalid.into();
            assert!(translate(&a, "Hello".as_bytes(), offline).is_err());
        }
        for input in [b"\0".to_vec(), vec![0xff], vec![b' '; 4], vec![b'a'; 4801]] {
            assert!(translate(&args(), input.as_slice(), offline).is_err());
        }
    }

    #[test]
    fn joins_segments_and_keeps_input_out_of_url() {
        let input = "Hello & café\nこんにちは";
        let out = translate(&args(), input.as_bytes(), |url, text| {
            assert_eq!(
                url,
                "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=es&dt=t"
            );
            assert_eq!(text, input);
            Ok(
                r#"[[["Hola. ","Hello."],["¿Qué tal?","How are you?"]],null,"en"]"#
                    .as_bytes()
                    .to_vec(),
            )
        })
        .unwrap();
        let out: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(out["translation"], "Hola. ¿Qué tal?");
        assert_eq!(out["detected"], "en");
    }

    #[test]
    fn failure_does_not_echo_source_or_response() {
        for response in ["sample", r#"{"error":"sample"}"#, "[[],null,\"en\"]"] {
            let error = translate(&args(), b"sample".as_slice(), |_, _| {
                Ok(response.as_bytes().to_vec())
            })
            .unwrap_err();
            assert!(!error.contains("sample"));
        }
    }

    #[cfg(unix)]
    #[test]
    fn local_transport_fixture() {
        let fake = |script: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script, "fixture"]);
            cmd
        };
        let reply = request(
            fake(
                r#"
            case "$*" in *sample*) exit 1 ;; esac
            case "$*" in *"--data-urlencode q@-"*) ;; *) exit 1 ;; esac
            test "$(cat)" = sample || exit 1
            printf '[]\n200'
        "#,
            ),
            "https://example.invalid",
            "sample",
        )
        .unwrap();
        assert_eq!(reply, b"[]");
        for script in [
            "cat >/dev/null; printf '[]\n302'",
            "cat >/dev/null; exit 1",
            "cat >/dev/null; printf '%65537s\n200' x",
        ] {
            assert!(request(fake(script), "https://example.invalid", "sample").is_err());
        }
    }
}
