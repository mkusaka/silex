//! Check model arguments before opening a session or consulting any user files.

const USAGE: &str =
    "usage: switchblade [ctl] ai-model [get | set provider/model[#variant] | reset]";
const INVALID: &str =
    "Enter provider/model or provider/model#variant without spaces (up to 200 bytes).";
const HELP: &str = "usage: silex [ctl] ai-model [get | set provider/model[#variant] | reset]

Manage the default model under Settings > OpenCode. A model set on an
individual command takes priority. Reset restores the server default for
built-in and file-backed commands that have no model of their own.

  silex ai-model get
  silex ai-model set 'provider/model#variant'
  silex ai-model reset
";

/// A help request returns printable text. Valid operations continue to the
/// existing control dispatcher, which also handles demo and socket policies.
pub fn parse(args: &[String]) -> Result<Option<&'static str>, String> {
    match args {
        [] => Ok(None),
        [op] if matches!(op.as_str(), "help" | "--help" | "-h") => Ok(Some(HELP)),
        [op] if matches!(op.as_str(), "get" | "reset") => Ok(None),
        [op, raw] if op == "set" => {
            let model = raw.trim();
            if model.is_empty()
                || crate::services::Provider::opencode(String::new(), model.into()).is_err()
            {
                return Err(INVALID.into());
            }
            Ok(None)
        }
        _ => Err(USAGE.into()),
    }
}

pub fn is_usage_error(message: &str) -> bool {
    matches!(message, USAGE | INVALID)
}

#[test]
fn model_limit_is_measured_in_bytes_after_trimming() {
    let exact = format!("p/{}", "雪".repeat(66));
    assert_eq!(parse(&["set".into(), format!(" {exact} ")]), Ok(None));
    assert_eq!(
        parse(&["set".into(), format!("{exact}b")]),
        Err(INVALID.into())
    );
    assert_eq!(
        parse(&["set".into(), "p/vendor/model#fast".into()]),
        Ok(None)
    );
    for model in [" ", "a", "/b", "-p/m", "p/#v", "p//m", "p/m#v/x", "p/m##"] {
        assert_eq!(parse(&["set".into(), model.into()]), Err(INVALID.into()));
    }
}
