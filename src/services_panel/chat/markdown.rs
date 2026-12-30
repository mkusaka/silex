//! Parse the small, inert Markdown subset used by the transcript.
#[derive(Debug, PartialEq)]
pub(super) enum Block<'a> {
    Prose(&'a str),
    Code { lang: &'a str, source: &'a str },
}

pub(super) fn blocks(text: &str) -> Vec<Block<'_>> {
    let mut blocks = Vec::new();
    let mut fence = None;
    let mut start = 0;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if let Some(tag) = line.trim().strip_prefix("```") {
            let body = &text[start..offset];
            if let Some(lang) = fence.take() {
                // Keep trailing spaces and indentation in the copyable source.
                blocks.push(Block::Code {
                    lang,
                    source: body
                        .strip_suffix("\r\n")
                        .or_else(|| body.strip_suffix('\n'))
                        .unwrap_or(body),
                });
            } else {
                if !body.is_empty() {
                    blocks.push(Block::Prose(body));
                }
                fence = Some(tag.trim());
            }
            start = offset + line.len();
        }
        offset += line.len();
    }
    let tail = &text[start..];
    if let Some(lang) = fence {
        blocks.push(Block::Code { lang, source: tail });
    } else if !tail.is_empty() {
        blocks.push(Block::Prose(tail));
    }
    blocks
}

#[derive(Debug, PartialEq, Copy, Clone)]
pub(super) enum Line<'a> {
    Paragraph,
    Gap,
    Heading,
    List { marker: &'a str, depth: usize },
    Quote,
}

pub(super) fn classify(line: &str) -> (Line<'_>, &str) {
    let t = line.trim();
    let depth = (line.bytes().take_while(|&c| c == b' ').count() / 2).min(3);
    if t.is_empty()
        || (t.len() >= 3
            && matches!(t.as_bytes()[0], b'-' | b'*' | b'_')
            && t.bytes().all(|c| c == t.as_bytes()[0]))
    {
        return (Line::Gap, "");
    }
    if let Some(quote) = t.strip_prefix('>') {
        return (Line::Quote, quote.trim());
    }
    if let Some((prefix, body)) = t.split_once(' ') {
        if (1..=6).contains(&prefix.len()) && prefix.bytes().all(|c| c == b'#') {
            return (Line::Heading, body.trim());
        }
        if matches!(prefix, "-" | "+" | "*") {
            return (
                Line::List {
                    marker: "•", depth
                },
                body.trim(),
            );
        }
        if let Some(num) = prefix.strip_suffix('.')
            && (1..=4).contains(&num.len())
            && num.bytes().all(|c| c.is_ascii_digit())
        {
            return (
                Line::List {
                    marker: prefix,
                    depth,
                },
                body.trim(),
            );
        }
    }
    (Line::Paragraph, t)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Style {
    Plain,
    Code,
    Bold,
    Italic,
}

pub(super) fn inline(line: &str) -> Vec<(Style, &str)> {
    let mut index = 0;
    let mut start = 0;
    let mut spans = Vec::new();
    let bytes = line.as_bytes();
    while index < bytes.len() {
        let (style, marker) = match bytes[index] {
            b'`' => (Style::Code, "`"),
            b'*' if bytes.get(index + 1) == Some(&b'*') => (Style::Bold, "**"),
            b'*' if (index == 0 || bytes[index - 1] != b'*')
                && bytes.get(index + 1) != Some(&b' ') =>
            {
                (Style::Italic, "*")
            }
            _ => {
                index += 1;
                continue;
            }
        };
        let content = index + marker.len();
        let Some(len) = line[content..].find(marker) else {
            index += 1;
            continue;
        };
        let end = content + len;
        if len == 0
            || style == Style::Italic
                && (bytes[end - 1] == b' ' || bytes.get(end + 1) == Some(&b'*'))
        {
            index += 1;
            continue;
        }
        if start < index {
            spans.push((Style::Plain, &line[start..index]));
        }
        spans.push((style, &line[content..end]));
        index = end + marker.len();
        start = index;
    }
    if start < line.len() {
        spans.push((Style::Plain, &line[start..]));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unclosed_streaming_fences_and_indentation_are_preserved() {
        assert_eq!(
            blocks("use ``` inside text\n  ```rust\r\n  let x = 1;  \r\n```\n```py\nfoo("),
            [
                Block::Prose("use ``` inside text\n"),
                Block::Code {
                    lang: "rust",
                    source: "  let x = 1;  "
                },
                Block::Code {
                    lang: "py",
                    source: "foo("
                },
            ]
        );
    }
    #[test]
    fn emphasis_ignores_math_and_leaves_unpaired_marks_visible() {
        use Style::*;
        assert_eq!(
            inline("説 *very* **bold** `*code*` 2 * 3 * 4 `open"),
            [
                (Plain, "説 "),
                (Italic, "very"),
                (Plain, " "),
                (Bold, "bold"),
                (Plain, " "),
                (Code, "*code*"),
                (Plain, " 2 * 3 * 4 `open")
            ]
        );
        for s in ["unpaired *word", "**open", "équipe*", "* *", "🙂 `code"] {
            assert_eq!(inline(s), [(Plain, s)]);
        }
    }
    #[test]
    fn block_markers_are_anchored_and_list_indent_is_bounded() {
        assert_eq!(
            classify("      21. Next"),
            (
                Line::List {
                    marker: "21.",
                    depth: 3
                },
                "Next"
            )
        );
        assert_eq!(
            classify("          + Item"),
            (
                Line::List {
                    marker: "•",
                    depth: 3
                },
                "Item"
            )
        );
        assert_eq!(classify("### Title"), (Line::Heading, "Title"));
        assert_eq!(classify("#topic"), (Line::Paragraph, "#topic"));
        assert_eq!(classify(" > quote"), (Line::Quote, "quote"));
        assert_eq!(classify("***"), (Line::Gap, ""));
    }
}
