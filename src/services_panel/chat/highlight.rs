//! Lex chat fences and clipboard previews as inert text. Work on the original source before soft
//! wrapping so a new visual row cannot terminate a comment or quoted string.
use eframe::egui::{self, Color32, FontId, TextFormat};

const FG: Color32 = Color32::from_rgb(223, 225, 228);
const DIM: Color32 = Color32::from_rgb(174, 181, 190);
const BLUE: Color32 = Color32::from_rgb(142, 181, 237);
const KEYWORD: Color32 = Color32::from_rgb(238, 141, 115);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Token {
    Keyword,
    Type,
    Comment,
    Quoted,
    Numeric,
    Punctuation,
    Plain,
}
impl Token {
    fn color(self, preview: bool) -> Color32 {
        match self {
            Self::Keyword if preview => KEYWORD,
            Self::Keyword | Self::Type => BLUE,
            Self::Comment if preview => Color32::from_gray(143),
            Self::Punctuation if preview => DIM,
            Self::Punctuation | Self::Plain => FG,
            Self::Comment => DIM,
            Self::Numeric => NUMBER,
            Self::Quoted => STRING,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Generic,
    Json,
    Hash,
    Dash,
    Sql,
    Shell,
}

impl Dialect {
    fn from_language(language: &str) -> Self {
        match language.to_ascii_lowercase().as_str() {
            "json" | "jsonl" | "jsonc" => Self::Json,
            "sql" | "sqlite" | "mysql" | "postgres" | "postgresql" => Self::Sql,
            "lua" | "hs" | "haskell" => Self::Dash,
            "sh" | "bash" | "zsh" | "shell" | "console" => Self::Shell,
            "py" | "python" | "rb" | "ruby" | "perl" | "r" | "yaml" | "yml" | "ini" | "toml"
            | "make" | "makefile" | "dockerfile" | "conf" => Self::Hash,
            _ => Self::Generic,
        }
    }
}

const STRING: Color32 = Color32::from_rgb(115, 201, 145);
const NUMBER: Color32 = Color32::from_rgb(232, 181, 97);

fn word_token(word: &str, dialect: Dialect) -> Token {
    const SQL: &str = "SELECT FROM WHERE ORDER BY ASC DESC LIMIT OFFSET INSERT INTO VALUES UPDATE SET DELETE CREATE ALTER DROP TABLE INDEX VIEW JOIN LEFT RIGHT INNER OUTER ON GROUP HAVING DISTINCT UNION ALL AS AND OR NOT IS NULL CASE WHEN THEN ELSE END LIKE IN BETWEEN EXISTS COUNT SUM AVG MIN MAX EXPLAIN";
    const KEYWORDS: &str = "and as assert async auto await break case catch class const continue crate def default defer del do done dyn elif else enum esac except export extends extern fail fails false fi final finally fn for from func function goto guard if impl implements import in inline instanceof interface is lambda layer let long loop match mod move mut namespace needs new nil not null nullptr or override pass priv private protected protocol provide pub public raise readonly ref return self service short signed sizeof static struct super switch test then this throw trait true try type typedef typeof undefined union unsafe unsigned use val var void where while with yield None True False";
    const TYPES: &str = "any bigint bool boolean bytes char dict double float int list never number object size_t str string tuple unknown usize isize BOOL";
    if word.len() > 32 {
        return Token::Plain;
    }
    use std::{collections::HashSet, sync::LazyLock};
    static SQL_WORDS: LazyLock<HashSet<&str>> =
        LazyLock::new(|| SQL.split_ascii_whitespace().collect());
    static RESERVED: LazyLock<HashSet<&str>> =
        LazyLock::new(|| KEYWORDS.split_ascii_whitespace().collect());
    static PRIMITIVES: LazyLock<HashSet<&str>> =
        LazyLock::new(|| TYPES.split_ascii_whitespace().collect());
    let sql = if dialect == Dialect::Sql {
        SQL_WORDS.contains(word.to_ascii_uppercase().as_str())
    } else {
        SQL_WORDS.contains(word)
    };
    let is_type = matches!(dialect, Dialect::Generic | Dialect::Dash | Dialect::Hash)
        && (PRIMITIVES.contains(word)
            || word.as_bytes()[0].is_ascii_uppercase()
                && word.bytes().any(|c| c.is_ascii_lowercase())
            || matches!(word.as_bytes()[0], b'i' | b'u' | b'f')
                && matches!(&word[1..], "8" | "16" | "32" | "64" | "128"));
    if sql || RESERVED.contains(word) {
        Token::Keyword
    } else if is_type {
        Token::Type
    } else {
        Token::Plain
    }
}

fn quoted(line: &str) -> usize {
    let quote = line.as_bytes()[0];
    let mut escaped = false;
    for (i, b) in line.bytes().enumerate().skip(1) {
        if b == b'\n' {
            return i;
        }
        if !escaped && b == quote {
            return i + 1;
        }
        escaped = !escaped && b == b'\\';
    }
    line.len()
}

fn ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn token(line: &str, previous: Option<u8>, dialect: Dialect, command: bool) -> (usize, Token) {
    use Dialect::*;
    let boundary = previous.is_none_or(|b| b.is_ascii_whitespace());
    if matches!(dialect, Generic | Sql | Dash) && line.starts_with("/*") {
        return (
            line[2..].find("*/").map_or(line.len(), |n| n + 4),
            Token::Comment,
        );
    }
    let b = line.as_bytes()[0];
    if b == b'#' && dialect == Generic {
        let end = 1 + line[1..].find(|c| !ident(c)).unwrap_or(line.len() - 1);
        if matches!(
            &line[1..end],
            "include"
                | "define"
                | "if"
                | "ifdef"
                | "ifndef"
                | "else"
                | "elif"
                | "endif"
                | "pragma"
                | "undef"
        ) {
            return (end, Token::Keyword);
        }
    }
    if dialect == Generic && previous != Some(b':') && line.starts_with("//")
        || matches!(dialect, Sql | Dash) && line.starts_with("--")
        || b == b'#'
            && (dialect == Hash
                || (boundary
                    && dialect != Json
                    && !(dialect == Generic && (line.starts_with("#[") || line.starts_with("#!")))))
    {
        return (line.find('\n').unwrap_or(line.len()), Token::Comment);
    }
    if line.starts_with("@\"") {
        return (1 + quoted(&line[1..]), Token::Quoted);
    }
    if b == b'@' && line[1..].starts_with(ident) {
        return (
            1 + line[1..].find(|c| !ident(c)).unwrap_or(line.len() - 1),
            Token::Keyword,
        );
    }
    if matches!(b, b'\'' | b'"' | b'`') {
        if b == b'\''
            && dialect == Generic
            && line[1..].starts_with(ident)
            && !line[1..].trim_start_matches(ident).starts_with('\'')
        {
            return (1, Token::Plain);
        }
        let end = quoted(line);
        let key = dialect == Json && line[end..].trim_start_matches([' ', '\t']).starts_with(':');
        return (end, if key { Token::Type } else { Token::Quoted });
    }
    if b.is_ascii_digit() {
        let mut end = line.find(|c| !ident(c)).unwrap_or(line.len());
        if line[end..].starts_with('.')
            && line.as_bytes().get(end + 1).is_some_and(u8::is_ascii_digit)
        {
            end += 1;
            end += line[end..].find(|c| !ident(c)).unwrap_or(line.len() - end);
        }
        return (end, Token::Numeric);
    }
    if dialect == Shell && b == b'-' && boundary && line.len() > 1 {
        return (
            line.find(|c| !ident(c) && c != '-').unwrap_or(line.len()),
            Token::Type,
        );
    }
    if b.is_ascii_alphabetic() || b == b'_' {
        let end = line.find(|c| !ident(c)).unwrap_or(line.len());
        return (
            end,
            if command && dialect == Shell {
                Token::Keyword
            } else {
                word_token(&line[..end], dialect)
            },
        );
    }
    let c = line.chars().next().unwrap();
    (
        c.len_utf8(),
        if c.is_ascii_punctuation() {
            Token::Punctuation
        } else {
            Token::Plain
        },
    )
}

pub(super) fn layout(language: &str, source: &str) -> egui::text::LayoutJob {
    paint(Dialect::from_language(language), source, false)
}

fn detect(source: &str) -> Dialect {
    let trimmed = source.trim_start();
    let first = trimmed.split_ascii_whitespace().next().unwrap_or("");
    if trimmed.starts_with(['{','[']) && trimmed.contains('"') && trimmed.contains(':')
        && !["fn ", "let ", "return "].iter().any(|word| source.contains(word)) {
        Dialect::Json
    } else if ["select","update","insert","delete","create","drop","alter","explain"]
        .iter().any(|verb| first.eq_ignore_ascii_case(verb)) {
        Dialect::Sql
    } else if trimmed.starts_with("#!/") || "git curl wget ssh scp rsync cargo rustc npm npx bun bunx yarn pnpm docker kubectl brew sudo echo cat rg grep find fd sed awk ls cd cp mv rm mkdir chmod tar gh jq sqlite3 psql python python3 ruby node make clang gcc swift blood env".split_ascii_whitespace().any(|command| command==first) {
        Dialect::Shell
    } else {
        Dialect::Generic
    }
}

pub(super) fn clipboard(source: &str) -> egui::text::LayoutJob {
    paint(detect(source), source, true)
}

fn paint(dialect: Dialect, source: &str, preview: bool) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut command = true;
    let mut start = 0;
    let mut pos = 0;
    let mut current = FG;
    let append = |job: &mut egui::text::LayoutJob, text, color| {
        job.append(
            text,
            0.,
            TextFormat {
                font_id: FontId::monospace(if preview { 11.5 } else { 12. }),
                color,
                line_height: Some(if preview { 18. } else { 20. }),
                ..Default::default()
            },
        );
    };
    while pos < source.len() {
        let prev = source.as_bytes()[..pos].last().copied();
        let (size, kind) = token(&source[pos..], prev, dialect, command);
        let color = kind.color(preview);
        if color != current {
            if start < pos {
                append(&mut job, &source[start..pos], current);
            }
            current = color;
            start = pos;
        }
        match source.as_bytes()[pos] {
            b'\n' | b'|' | b';' | b'&' => command = true,
            c if !c.is_ascii_whitespace() => command = false,
            _ => {}
        }
        pos += size;
    }
    if start < pos {
        append(&mut job, &source[start..], current);
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(language: &str, source: &str, expected: &[(&str, Color32)]) {
        let job = layout(language, source);
        assert_eq!(job.text, source);
        for (part, color) in expected {
            assert!(
                job.sections.iter().any(|span| span.format.color == *color
                    && source[span.byte_range.clone()].contains(part)),
                "{part:?} in {source:?}"
            );
        }
    }

    #[test]
    fn selections_preserve_objc_punctuation_and_multiline_comments() {
        check(
            "objc",
            "- (void)close:(NSNotification *)note { self.name = @\"あ\\\"う\"; /* x\ny */ }",
            &[
                ("void", BLUE),
                (")close:(", FG),
                ("NSNotification", BLUE),
                ("self", BLUE),
                (".name", FG),
                ("@\"あ\\\"う\"", STRING),
                ("/* x\ny */", DIM),
            ],
        );
        check(
            "blood",
            "@derive(Eq)\nfn main() { defer cleanup(); unsafe { continue(3.14f32) } }",
            &[
                ("@derive", BLUE),
                ("Eq", BLUE),
                ("defer", BLUE),
                ("unsafe", BLUE),
                ("continue", BLUE),
                ("3.14f32", NUMBER),
            ],
        );
        check(
            "rust",
            "fn get<'a>(input: &'a str) -> u64",
            &[("str", BLUE), ("u64", BLUE)],
        );
    }

    #[test]
    fn dialect_controls_comments_commands_and_json_keys() {
        check(
            "Python",
            "x // 2 # floor",
            &[("//", FG), ("2", NUMBER), ("# floor", DIM)],
        );
        check(
            "sql",
            "select 'a--b' -- rest",
            &[("select", BLUE), ("'a--b'", STRING), ("-- rest", DIM)],
        );
        check(
            "bash",
            "echo --help | cat # usage",
            &[
                ("echo", BLUE),
                ("--help", BLUE),
                ("cat", BLUE),
                ("# usage", DIM),
            ],
        );
        check(
            "json",
            "{\"name\":\"//\"}",
            &[("\"name\"", BLUE), ("\"//\"", STRING)],
        );
        check(
            "lua",
            "print(0x10) -- 🎶",
            &[("0x10", NUMBER), ("-- 🎶", DIM)],
        );
    }

    #[test]
    fn incomplete_fences_cannot_consume_next_line_or_split_unicode() {
        check(
            "c",
            "#include <x>\n\"#🌙\nreturn /* 🙈",
            &[
                ("#include", BLUE),
                ("\"#🌙", STRING),
                ("return", BLUE),
                ("/* 🙈", DIM),
            ],
        );
        for lang in ["sql", "sh", "json", "rust", "python"] {
            for source in [
                "",
                "#",
                "/*",
                "'💻'",
                "日本語",
                "@",
                "//",
                "😀🎶\n#---",
                "0.",
                "-",
                "\n",
            ] {
                check(lang, source, &[]);
            }
        }
    }
}

#[test]
fn clipboard_detects_common_dialects_and_keeps_the_selected_source() {
    for (source, expected, token, color) in [
        (" git log --oneline", Dialect::Shell, "--oneline", BLUE),
        ("select * from foo -- x", Dialect::Sql, "select", KEYWORD),
        (
            r#"{"name": "escaped // text"}"#,
            Dialect::Json,
            r#""name""#,
            BLUE,
        ),
        ("fn f(x: u64) -> u64 { x }", Dialect::Generic, "u64", BLUE),
    ] {
        assert!(detect(source) == expected);
        let job = clipboard(source);
        assert_eq!(job.text, source);
        assert!(
            job.sections
                .iter()
                .any(|s| s.format.color == color && source[s.byte_range.clone()].contains(token))
        );
    }
}
