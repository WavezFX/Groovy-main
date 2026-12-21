// Markdown in the native chat's answers (Rust UI stage 3): the same subset and
// rules as views/markdown.ts (headings, paragraphs, fenced code, bullet and
// numbered lists, quotes, rules; bold, italic, `code` and links inside), and
// its tests (tests/markdown.test.mjs) ported. Nothing is ever interpreted as
// markup: the result is plain runs of text with a style. Links are kept only
// for http(s) addresses, and open through tools::open_url, which checks again.

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading { level: u8, text: String },
    Paragraph(String),
    Code { lang: String, code: String },
    /// `prefix` is "•" or "1."; `indent` the nesting level, from 0.
    Item { prefix: String, text: String, indent: usize },
    Quote(String),
    Rule,
}

fn is_rule(s: &str) -> bool {
    s == "---" || s == "***" || s == "___"
}

fn is_bullet(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 2 && matches!(b[0], b'-' | b'*' | b'+') && b[1] == b' '
}

/// "12. text" → ("12", the length of "12. ").
fn ordered(s: &str) -> Option<(&str, usize)> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || s.as_bytes().get(digits) != Some(&b'.') {
        return None;
    }
    let spaces = s[digits + 1..].bytes().take_while(|c| c.is_ascii_whitespace()).count();
    (spaces > 0).then_some((&s[..digits], digits + 1 + spaces))
}

fn is_quote(s: &str) -> bool {
    s.starts_with("> ") || s == ">"
}

/// The Mac's parser, line by line (views/markdown.ts parseMarkdown).
pub fn parse(input: &str) -> Vec<Block> {
    let text = input.replace("\r\n", "\n").replace('\r', "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if let Some(lang) = line.strip_prefix("```") {
            let mut code = Vec::new();
            i += 1;
            while i < lines.len() && !lines[i].starts_with("```") {
                code.push(lines[i]);
                i += 1;
            }
            blocks.push(Block::Code { lang: lang.trim().to_string(), code: code.join("\n") });
            i += 1;
            continue;
        }
        // A heading needs a space after the #s; "#hashtag" stays a paragraph.
        let hashes = line.bytes().take_while(|&c| c == b'#').count();
        if hashes > 0 && (line.len() == hashes || line.as_bytes()[hashes] == b' ') {
            let t = line[hashes..].trim();
            if !t.is_empty() {
                blocks.push(Block::Heading { level: hashes.min(6) as u8, text: t.to_string() });
            }
            i += 1;
            continue;
        }
        let stripped = line.trim();
        if is_rule(stripped) {
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }
        if is_quote(stripped) {
            blocks.push(Block::Quote(stripped.strip_prefix("> ").unwrap_or("").to_string()));
            i += 1;
            continue;
        }
        let indent = (line.chars().count() - line.trim_start().chars().count()) / 2;
        if is_bullet(stripped) {
            blocks.push(Block::Item { prefix: "\u{2022}".into(), text: stripped[2..].to_string(), indent });
            i += 1;
            continue;
        }
        if let Some((n, len)) = ordered(stripped) {
            blocks.push(Block::Item { prefix: format!("{n}."), text: stripped[len..].to_string(), indent });
            i += 1;
            continue;
        }
        if stripped.is_empty() {
            i += 1;
            continue;
        }
        // A paragraph runs until a blank line or the start of another block.
        let mut para = vec![line];
        i += 1;
        while i < lines.len() {
            let next = lines[i];
            let s = next.trim();
            if s.is_empty() || next.starts_with('#') || next.starts_with("```") || is_quote(s) || is_bullet(s) || is_rule(s) || ordered(s).is_some() {
                break;
            }
            para.push(next);
            i += 1;
        }
        blocks.push(Block::Paragraph(para.join("\n")));
    }
    blocks
}

/// The address if it is an http(s) one; anything else (javascript:, file:, data:…) is not a link.
pub fn safe_web_url(raw: &str) -> Option<String> {
    let u = reqwest::Url::parse(raw.trim()).ok()?;
    matches!(u.scheme(), "http" | "https").then(|| u.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text(String),
    Code(String),
    Strong(Vec<Inline>),
    Em(Vec<Inline>),
    /// `url` is None when the target is not a web address: the text stays, the link goes.
    Link { url: Option<String>, children: Vec<Inline> },
}

fn is_word(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// One inline match at byte `at`: (its length, the node).
fn match_at(s: &str, at: usize) -> Option<(usize, Inline)> {
    let rest = &s[at..];
    let close = |open: &str, close: &str, inner_ok: &dyn Fn(&str) -> bool| -> Option<(usize, String)> {
        let body = rest.strip_prefix(open)?;
        let end = body.find(close)?;
        let inner = &body[..end];
        inner_ok(inner).then(|| (open.len() + end + close.len(), inner.to_string()))
    };
    let first = rest.chars().next()?;
    match first {
        '`' => close("`", "`", &|t| !t.is_empty() && !t.contains('\n')).map(|(n, t)| (n, Inline::Code(t))),
        '*' => close("**", "**", &|t| !t.is_empty() && !t.contains('*'))
            .map(|(n, t)| (n, Inline::Strong(parse_inline(&t))))
            .or_else(|| close("*", "*", &|t| !t.is_empty() && !t.starts_with(char::is_whitespace) && !t.contains('*')).map(|(n, t)| (n, Inline::Em(parse_inline(&t))))),
        '_' => close("__", "__", &|t| !t.is_empty() && !t.contains('_'))
            .map(|(n, t)| (n, Inline::Strong(parse_inline(&t))))
            .or_else(|| {
                let (n, t) = close("_", "_", &|t| !t.is_empty() && !t.starts_with(char::is_whitespace) && !t.contains('_'))?;
                // The closing _ must not run into a word ("_a_b").
                (!is_word(rest[n..].chars().next())).then(|| (n, Inline::Em(parse_inline(&t))))
            }),
        '[' => {
            let end = rest.find(']')?;
            let label = &rest[1..end];
            if label.is_empty() || label.contains('\n') || label.contains('[') {
                return None;
            }
            let after = rest[end + 1..].strip_prefix('(')?;
            let close = after.find(')')?;
            let target = &after[..close];
            if target.is_empty() || target.contains(char::is_whitespace) {
                return None;
            }
            Some((end + 2 + close + 1, Inline::Link { url: safe_web_url(target), children: parse_inline(label) }))
        }
        _ => None,
    }
}

/// `code`, **bold**, __bold__, *italic*, _italic_ and [text](url), whichever comes first.
pub fn parse_inline(text: &str) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    let push_text = |out: &mut Vec<Inline>, t: &str| {
        if t.is_empty() {
            return;
        }
        if let Some(Inline::Text(last)) = out.last_mut() {
            last.push_str(t);
        } else {
            out.push(Inline::Text(t.to_string()));
        }
    };
    let (mut at, mut from) = (0, 0);
    while at < text.len() {
        let c = text[at..].chars().next().unwrap_or(' ');
        // snake_case_words are not italics: an opening _ must not follow a letter.
        let after_word = c == '_' && !text[at..].starts_with("__") && is_word(text[..at].chars().last());
        if !after_word {
            if let Some((n, node)) = match_at(text, at) {
                push_text(&mut out, &text[from..at]);
                out.push(node);
                at += n;
                from = at;
                continue;
            }
        }
        at += c.len_utf8();
    }
    push_text(&mut out, &text[from..]);
    out
}

/// A run of text with one style, as the native chat draws it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
    pub link: Option<String>,
}

/// The inline tree flattened into styled runs (a link's url on each of its runs).
pub fn runs(nodes: &[Inline]) -> Vec<Run> {
    fn walk(nodes: &[Inline], style: &Run, out: &mut Vec<Run>) {
        for n in nodes {
            match n {
                Inline::Text(t) => out.push(Run { text: t.clone(), ..style.clone() }),
                Inline::Code(t) => out.push(Run { text: t.clone(), code: true, ..style.clone() }),
                Inline::Strong(c) => walk(c, &Run { bold: true, ..style.clone() }, out),
                Inline::Em(c) => walk(c, &Run { italic: true, ..style.clone() }, out),
                Inline::Link { url, children } => walk(children, &Run { link: url.clone().or_else(|| style.link.clone()), ..style.clone() }, out),
            }
        }
    }
    let mut out = Vec::new();
    walk(nodes, &Run::default(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::Block::{Heading, Item, Paragraph, Quote, Rule};
    use super::Inline::{Em, Link, Strong, Text};
    use super::*;

    fn item(prefix: &str, text: &str, indent: usize) -> Block {
        Item { prefix: prefix.into(), text: text.into(), indent }
    }
    fn tx(s: &str) -> Inline {
        Text(s.into())
    }

    #[test]
    fn headings_need_a_space_after_the_hashes() {
        assert_eq!(parse("# Title\n## Sub\n####### Deep"), vec![Heading { level: 1, text: "Title".into() }, Heading { level: 2, text: "Sub".into() }, Heading { level: 6, text: "Deep".into() }]);
        assert_eq!(parse("#hashtag"), vec![Paragraph("#hashtag".into())]);
    }

    #[test]
    fn a_fenced_code_block_keeps_its_lines_as_they_are_language_apart() {
        let md = "Before\n```python\nprint('hi')\n  indented\n\n# not a heading\n```\nAfter";
        assert_eq!(parse(md), vec![Paragraph("Before".into()), Block::Code { lang: "python".into(), code: "print('hi')\n  indented\n\n# not a heading".into() }, Paragraph("After".into())]);
        // An unclosed fence runs to the end, as while an answer is still streaming.
        assert_eq!(parse("```\nlet x"), vec![Block::Code { lang: String::new(), code: "let x".into() }]);
    }

    #[test]
    fn lists_keep_their_markers_and_nesting() {
        assert_eq!(parse("- one\n* two\n  + nested\n1. first\n12. twelfth"), vec![item("\u{2022}", "one", 0), item("\u{2022}", "two", 0), item("\u{2022}", "nested", 1), item("1.", "first", 0), item("12.", "twelfth", 0)]);
    }

    #[test]
    fn quotes_rules_and_paragraphs_that_stop_at_the_next_block() {
        assert_eq!(
            parse("> quoted\n>\n---\nline one\nline two\n- item\n\npara"),
            vec![Quote("quoted".into()), Quote(String::new()), Rule, Paragraph("line one\nline two".into()), item("\u{2022}", "item", 0), Paragraph("para".into())]
        );
        assert_eq!(parse("a\r\nb"), vec![Paragraph("a\nb".into())]);
        assert_eq!(parse(""), vec![]);
    }

    #[test]
    fn inline_code_bold_italic_and_links_nest_as_a_tree() {
        assert_eq!(
            parse_inline("Use `npm ci` **now**, *really* or __not__ _ever_."),
            vec![tx("Use "), Inline::Code("npm ci".into()), tx(" "), Strong(vec![tx("now")]), tx(", "), Em(vec![tx("really")]), tx(" or "), Strong(vec![tx("not")]), tx(" "), Em(vec![tx("ever")]), tx(".")]
        );
        assert_eq!(parse_inline("[**Docs**](https://example.com/a?b=1)"), vec![Link { url: Some("https://example.com/a?b=1".into()), children: vec![Strong(vec![tx("Docs")])] }]);
    }

    #[test]
    fn snake_case_words_and_code_spans_are_not_italics() {
        assert_eq!(parse_inline("call my_long_name now"), vec![tx("call my_long_name now")]);
        assert_eq!(parse_inline("`a *b* c`"), vec![Inline::Code("a *b* c".into())]);
        assert_eq!(parse_inline("2 * 3 * 4"), vec![tx("2 * 3 * 4")]);
    }

    #[test]
    fn only_http_and_https_addresses_become_links() {
        assert_eq!(safe_web_url("https://example.com").as_deref(), Some("https://example.com/"));
        assert_eq!(safe_web_url("http://localhost:3000/x").as_deref(), Some("http://localhost:3000/x"));
        for bad in ["javascript:alert(1)", "JaVaScRiPt:alert(1)", "file:///etc/passwd", "data:text/html,<b>x</b>", "vbscript:x", "/relative", "mailto:a@b.c", "not a url"] {
            assert_eq!(safe_web_url(bad), None, "{bad}");
        }
        assert_eq!(parse_inline("[click](javascript:alert(1))"), vec![Link { url: None, children: vec![tx("click")] }, tx(")")]);
    }

    #[test]
    fn markup_in_an_answer_stays_text_and_runs_carry_their_style() {
        let r = runs(&parse_inline("<img src=x onerror=\"alert(1)\"> **<script>x</script>** [d](https://e.com)"));
        assert_eq!(r[0].text, "<img src=x onerror=\"alert(1)\"> ");
        assert!(r[1].bold && r[1].text == "<script>x</script>");
        assert_eq!(r.last().unwrap().link.as_deref(), Some("https://e.com/"));
        // Arabic and emoji pass through whole (DirectWrite shapes them).
        assert_eq!(runs(&parse_inline("مرحبا **😀**"))[1].text, "😀");
    }
}
