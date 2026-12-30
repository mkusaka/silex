//! Translate public CLI spellings into the existing session command grammar.
//! Never scan arbitrary arguments for flags. Snippet bodies and queries may
//! themselves contain words such as --reveal, --mode and --clear.
const MODE: &str = "usage: silex mode <name> [--reveal]";
const INSPECT: &str = "silex: --mode needs a value";
const LOGS: &str = "usage: silex logs [--limit N] [--clear]";
const TAB: &str = "usage: silex active-tab";
const SAVE: &str = "usage: silex quicklinks save-tab [--keyword K] [--name N]";
const OPEN: &str = "usage: silex open <silex://...>";

pub fn is_usage_error(message: &str) -> bool {
    matches!(message, MODE | INSPECT | LOGS | TAB | SAVE | OPEN)
}

fn logs(mut args: &[String]) -> Result<Vec<String>, String> {
    let mut limit = None;
    let mut clear = false;
    while let Some((flag, rest)) = args.split_first() {
        args = rest;
        match flag.as_str() {
            "--limit" if limit.is_none() => {
                let (raw, tail) = rest.split_first().ok_or(LOGS)?;
                limit = Some(raw.parse::<u32>().map_err(|_| LOGS)?);
                args = tail;
            }
            "--clear" if !clear => clear = true,
            _ => return Err(LOGS.into()),
        }
    }
    Ok(vec![
        "logs.tail".into(),
        limit.unwrap_or(50).to_string(),
        clear.to_string(),
    ])
}

fn save_tab(args: &[String]) -> Result<Vec<String>, String> {
    let (mut keyword, mut name) = (String::new(), String::new());
    for pair in args.chunks(2) {
        let [flag, value] = pair else {
            return Err(SAVE.into());
        };
        if value.trim().is_empty() || value.starts_with("--") {
            return Err(SAVE.into());
        }
        match flag.as_str() {
            "--keyword" if keyword.is_empty() => keyword.clone_from(value),
            "--name" if name.is_empty() => name.clone_from(value),
            _ => return Err(SAVE.into()),
        }
    }
    Ok(vec!["quicklinks.save_tab".into(), keyword, name])
}

pub fn normalize(args: &mut Vec<String>) -> Result<(), String> {
    let Some((cmd, rest)) = args.split_first() else {
        return Ok(());
    };
    *args = match cmd.as_str() {
        // The reference ignores trailing arguments for these three read-only
        // commands. Never let a stray flag switch to an in-process live session.
        "commands" | "status" | "state" if !rest.is_empty() => vec![cmd.clone()],
        "active-tab" if rest.is_empty() => vec!["active_tab".into()],
        "active-tab" => return Err(TAB.into()),
        "quicklinks" if rest.first().is_some_and(|op| op == "save-tab") => save_tab(&rest[1..])?,
        "logs" => logs(rest)?,
        "inspect" => {
            let Some(index) = rest.iter().position(|flag| flag == "--mode") else {
                return Ok(());
            };
            let mode = rest.get(index + 1).ok_or(INSPECT)?;
            if mode.trim().is_empty() {
                return Err(INSPECT.into());
            }
            vec![cmd.clone(), mode.clone()]
        }
        "open" if rest.len() == 1 => vec!["open_url".into(), rest[0].clone()],
        "open" => return Err(OPEN.into()),
        "mode" => {
            let Some(mode) = rest
                .first()
                .filter(|v| !v.trim().is_empty() && *v != "--reveal")
            else {
                return Err(MODE.into());
            };
            match &rest[1..] {
                [] => return Ok(()),
                [flag] if flag == "true" || flag == "false" => return Ok(()),
                [flag] if flag == "--reveal" => vec![cmd.clone(), mode.clone(), "true".into()],
                _ => return Err(MODE.into()),
            }
        }
        "run" | "toast" if rest.len() > 1 || rest.first().is_some_and(|x| x == "--reveal") => {
            if matches!(rest,[_, flag] if matches!(flag.as_str(),"true"|"false")) {
                return Ok(());
            }
            let reveal = rest.iter().any(|flag| flag == "--reveal");
            let message = rest
                .iter()
                .filter(|word| *word != "--reveal")
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" ");
            vec![cmd.clone(), message, reveal.to_string()]
        }
        _ => return Ok(()),
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn normalized(input: &[&str]) -> Vec<String> {
        let mut args = input.iter().map(|s| s.to_string()).collect();
        normalize(&mut args).unwrap();
        args
    }

    #[test]
    fn reveal_is_scoped_to_the_action() {
        assert_eq!(
            normalized(&["toast", "hello", "--reveal", "world"]),
            ["toast", "hello world", "true"]
        );
        assert_eq!(
            normalized(&["run", "--reveal", "Show", "Calculator"]),
            ["run", "Show Calculator", "true"]
        );
        assert_eq!(normalized(&["search", "--reveal"]), ["search", "--reveal"]);
        assert_eq!(
            normalized(&["snippets", "add", ";s", "Show", "mode", "--reveal"]),
            ["snippets", "add", ";s", "Show", "mode", "--reveal"]
        );
        assert_eq!(
            normalized(&["mode", "emoji", "--reveal"]),
            ["mode", "emoji", "true"]
        );
        assert_eq!(
            normalized(&["mode", "emoji", "false"]),
            ["mode", "emoji", "false"]
        );
    }

    #[test]
    fn session_aliases_preserve_parameter_order() {
        assert_eq!(
            normalized(&["logs", "--clear", "--limit", "7"]),
            ["logs.tail", "7", "true"]
        );
        assert_eq!(
            normalized(&["quicklinks", "save-tab", "--name", "Test", "--keyword", "k"]),
            ["quicklinks.save_tab", "k", "Test"]
        );
        assert_eq!(
            normalized(&["inspect", "--mode", "emoji"]),
            ["inspect", "emoji"]
        );
        assert_eq!(
            normalized(&["open", "silex://mode/emoji"]),
            ["open_url", "silex://mode/emoji"]
        );
    }
}
