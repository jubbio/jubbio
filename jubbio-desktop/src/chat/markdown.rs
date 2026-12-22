//! Port of `src/utils/markdownTokens.ts`. The web uses a regular expression with lookaround, so the
//! alternatives are matched by hand here, in the same order and with the same lazy behaviour.

#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Text(String),
    Bold(String),
    Italic(String),
    Underline(String),
    Strikethrough(String),
    Spoiler(String),
    Code(String),
    CodeBlock { content: String, lang: Option<String> },
    Header { content: String, level: u8 },
    Subtext(String),
    Quote(String),
    BlockQuote(String),
    MdLink { text: String, url: String },
    Url(String),
}

/// ```` ```lang\ncode``` ```` blocks first, then block and inline markdown around them.
pub fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut last = 0;
    let mut search = 0;
    while let Some(open) = text[search..].find("```").map(|at| at + search) {
        let body = open + 3;
        let Some(close) = text[body..].find("```").map(|at| at + body) else {
            break;
        };
        let inner = &text[body..close];
        let lang_len = inner
            .find(|c: char| !(c.is_alphanumeric() || c == '_'))
            .unwrap_or(inner.len());
        let (lang, code) = inner.split_at(lang_len);
        let code = code.strip_prefix('\n').unwrap_or(code);
        if open > last {
            tokens.extend(tokenize_blocks(&text[last..open]));
        }
        tokens.push(Token::CodeBlock {
            content: code.to_owned(),
            lang: (!lang.is_empty()).then(|| lang.to_owned()),
        });
        last = close + 3;
        search = last;
    }
    if last < text.len() {
        tokens.extend(tokenize_blocks(&text[last..]));
    }
    tokens
}

pub fn tokenize_blocks(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let lines: Vec<&str> = text.split('\n').collect();
    for (index, line) in lines.iter().enumerate() {
        if let Some(rest) = line.strip_prefix(">>> ") {
            let mut content = rest.to_owned();
            for tail in &lines[index + 1..] {
                content.push('\n');
                content.push_str(tail);
            }
            tokens.push(Token::BlockQuote(content.trim().to_owned()));
            break;
        }
        if let Some(rest) = line.strip_prefix("> ") {
            tokens.push(Token::Quote(rest.to_owned()));
            continue;
        }
        let hashes = line.bytes().take_while(|b| *b == b'#').count();
        if (1..=3).contains(&hashes) && line[hashes..].len() > 1 && line[hashes..].starts_with(' ') {
            tokens.push(Token::Header {
                content: line[hashes + 1..].to_owned(),
                level: hashes as u8,
            });
            continue;
        }
        if let Some(rest) = line.strip_prefix("-# ") {
            tokens.push(Token::Subtext(rest.to_owned()));
            continue;
        }
        tokens.extend(tokenize_inline(line));
        if index + 1 < lines.len() {
            tokens.push(Token::Text("\n".into()));
        }
    }
    tokens
}

fn word_char(c: Option<char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// Lazy `open(.+?)close`: the first `close` after at least one character.
fn delimited<'a>(rest: &'a str, delimiter: &str, reject: impl Fn(char) -> bool) -> Option<(&'a str, usize)> {
    let body = rest.strip_prefix(delimiter)?;
    let first = body.chars().next()?.len_utf8();
    let close = body[first..].find(delimiter)? + first;
    let inner = &body[..close];
    (!inner.chars().any(reject)).then_some((inner, delimiter.len() * 2 + close))
}

fn md_link(rest: &str) -> Option<(Token, usize)> {
    let close = rest.find(']')?;
    if close < 2 {
        return None;
    }
    let url_part = rest[close + 1..].strip_prefix('(')?;
    if !(url_part.starts_with("http://") || url_part.starts_with("https://")) {
        return None;
    }
    let end = url_part.find(|c: char| c.is_whitespace() || c == ')')?;
    if !url_part[end..].starts_with(')') {
        return None;
    }
    Some((
        Token::MdLink {
            text: rest[1..close].to_owned(),
            url: url_part[..end].to_owned(),
        },
        close + 2 + end + 1,
    ))
}

fn bold(rest: &str) -> Option<(Token, usize)> {
    let body = rest.strip_prefix("**")?;
    let mut from = body.chars().next()?.len_utf8();
    while let Some(close) = body[from..].find("**").map(|at| at + from) {
        let after = &body[close + 2..];
        // (?!\*(?!\*)): the closing pair may not be followed by exactly one asterisk.
        if !after.starts_with('*') || after.starts_with("**") {
            return Some((Token::Bold(body[..close].to_owned()), close + 4));
        }
        from = close + 1;
    }
    None
}

fn italic(rest: &str, previous: Option<char>) -> Option<(Token, usize)> {
    if previous == Some('*') {
        return None;
    }
    let body = rest.strip_prefix('*')?;
    let mut index = 0;
    while index < body.len() {
        let tail = &body[index..];
        if tail.starts_with("**") {
            if let Some(close) = tail[2..].find("**") {
                index += close + 4;
                continue;
            }
        }
        let ch = tail.chars().next()?;
        if ch == '\n' {
            return None;
        }
        if ch == '*' {
            if index == 0 || tail[1..].starts_with('*') {
                return None;
            }
            return Some((Token::Italic(body[..index].to_owned()), index + 2));
        }
        index += ch.len_utf8();
    }
    None
}

fn underscore_italic(rest: &str, previous: Option<char>) -> Option<(Token, usize)> {
    if word_char(previous) {
        return None;
    }
    let body = rest.strip_prefix('_')?;
    let close = body.find(['_', '\n'])?;
    if close == 0 || !body[close..].starts_with('_') || word_char(body[close + 1..].chars().next()) {
        return None;
    }
    Some((Token::Italic(body[..close].to_owned()), close + 2))
}

fn link_at(rest: &str) -> Option<(Token, usize)> {
    match rest.as_bytes()[0] {
        b'[' => md_link(rest),
        b'h' if rest.starts_with("http://") || rest.starts_with("https://") => {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '<' || c == '>')
                .unwrap_or(rest.len());
            let end = without_trailing_punctuation(&rest[..end]);
            let scheme = rest.find("://").map_or(0, |at| at + 3);
            (end > scheme).then(|| (Token::Url(rest[..end].to_owned()), end))
        }
        _ => None,
    }
}

/// The length of a plain link without the punctuation of the sentence around it. A closing bracket belongs to the link
/// only when the link opened it (`…/Rust_(language)`).
fn without_trailing_punctuation(link: &str) -> usize {
    let mut link = link;
    while let Some(last) = link.chars().next_back() {
        let extra = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '"' => true,
            ')' => link.matches(')').count() > link.matches('(').count(),
            ']' => link.matches(']').count() > link.matches('[').count(),
            '}' => link.matches('}').count() > link.matches('{').count(),
            _ => false,
        };
        if !extra {
            break;
        }
        link = &link[..link.len() - last.len_utf8()];
    }
    link.len()
}

#[test]
fn a_plain_link_ends_before_the_punctuation_of_the_sentence() {
    let link = |text: &str| tokenize_inline(text).into_iter().find_map(|token| match token { Token::Url(url) => Some(url), _ => None });
    for (text, url) in [
        ("see https://example.com/a, ok", "https://example.com/a"),
        ("(https://example.com/a)", "https://example.com/a"),
        ("https://example.com/a.", "https://example.com/a"),
        ("\"https://example.com/a?\"!", "https://example.com/a"),
        ("(see https://en.wikipedia.org/wiki/Rust_(language)).", "https://en.wikipedia.org/wiki/Rust_(language)"),
        ("https://example.com/a?b=1,2&c=d.e/", "https://example.com/a?b=1,2&c=d.e/"),
    ] {
        assert_eq!(link(text).as_deref(), Some(url), "{text}");
    }
    assert_eq!(link("https://..."), None);
    // nothing of the text is lost
    assert!(matches!(tokenize_inline("https://example.com/a, ok").as_slice(), [Token::Url(_), Token::Text(rest)] if rest == ", ok"));
}

pub(super) fn command_mention(rest: &str) -> Option<(&str, &str, usize)> {
    let body = rest.strip_prefix("</")?;
    let end = body.as_bytes().iter().take(414).position(|&b| b == b'>')?;
    let (name, id) = body[..end].split_once(':')?;
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) || id.starts_with('0')
        || name.split(' ').count() > 3 || name.split(' ').any(|part| part.is_empty() || part.chars().count() > 32
            || !part.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))) { return None; }
    Some((name, id, end + 3))
}

#[test]
fn slash_mentions_support_paths_and_do_not_split_underscores() {
    assert_eq!(command_mention("</müzik sıra ekle:123>").unwrap().0, "müzik sıra ekle");
    assert!(command_mention("</bad name sub more:123>").is_none());
    assert!(command_mention("</bad:NaN>").is_none());
    assert!(matches!(tokenize_inline("</a__b__c:123>").as_slice(), [Token::Text(_)]));
    assert!(matches!(tokenize_inline("`</a:123>`").as_slice(), [Token::Code(_)]));
}

fn match_at(rest: &str, previous: Option<char>) -> Option<(Token, usize)> {
    if let Some((_, _, len)) = command_mention(rest) {
        return Some((Token::Text(rest[..len].to_owned()), len));
    }
    if let Some((_, _, len)) = rest.strip_prefix('\\').and_then(command_mention) {
        return Some((Token::Text(rest[..len + 1].to_owned()), len + 1));
    }
    match rest.as_bytes()[0] {
        b'[' | b'h' => link_at(rest),
        b'*' => delimited(rest, "***", |_| false)
            .map(|(inner, len)| (Token::Bold(format!("*{inner}*")), len))
            .or_else(|| bold(rest))
            .or_else(|| italic(rest, previous)),
        b'_' => delimited(rest, "__", |_| false)
            .map(|(inner, len)| (Token::Underline(inner.to_owned()), len))
            .or_else(|| underscore_italic(rest, previous)),
        b'~' => delimited(rest, "~~", |c| c == '\n' || c == '~')
            .map(|(inner, len)| (Token::Strikethrough(inner.to_owned()), len)),
        b'|' => delimited(rest, "||", |c| c == '|').map(|(inner, len)| (Token::Spoiler(inner.to_owned()), len)),
        b'`' => delimited(rest, "`", |c| c == '\n').map(|(inner, len)| (Token::Code(inner.to_owned()), len)),
        _ => None,
    }
}

pub fn tokenize_inline(text: &str) -> Vec<Token> {
    tokenize_inline_with(text, match_at)
}

/// Topic previews interpret links while leaving the surrounding text literal.
pub fn tokenize_links(text: &str) -> Vec<Token> {
    tokenize_inline_with(text, |rest, _| link_at(rest))
}

fn tokenize_inline_with(text: &str, matcher: impl Fn(&str, Option<char>) -> Option<(Token, usize)>) -> Vec<Token> {
    let mut tokens = Vec::new();
    let (mut last, mut index) = (0, 0);
    let mut previous = None;
    while index < text.len() {
        let rest = &text[index..];
        if let Some((token, len)) = matcher(rest, previous) {
            if index > last {
                tokens.push(Token::Text(text[last..index].to_owned()));
            }
            tokens.push(token);
            index += len;
            last = index;
            previous = text[..index].chars().next_back();
        } else {
            let ch = rest.chars().next().unwrap_or(' ');
            previous = Some(ch);
            index += ch.len_utf8();
        }
    }
    if last < text.len() {
        tokens.push(Token::Text(text[last..].to_owned()));
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;
    use Token::*;

    #[test]
    fn topic_previews_read_masked_and_plain_links_without_parsing_other_markup() {
        assert_eq!(
            tokenize_links("**Sohbet** → [Sitemize gidin](https://example.com) https://example.org"),
            [
                Text("**Sohbet** → ".into()),
                MdLink { text: "Sitemize gidin".into(), url: "https://example.com".into() },
                Text(" ".into()),
                Url("https://example.org".into()),
            ],
        );
    }

    fn text(value: &str) -> Token {
        Text(value.to_owned())
    }

    #[test]
    fn inline_styles_match_the_web_regex() {
        assert_eq!(
            tokenize_inline("a **b** *c* __d__ ~~e~~ ||f|| `g` _h_"),
            vec![
                text("a "),
                Bold("b".into()),
                text(" "),
                Italic("c".into()),
                text(" "),
                Underline("d".into()),
                text(" "),
                Strikethrough("e".into()),
                text(" "),
                Spoiler("f".into()),
                text(" "),
                Code("g".into()),
                text(" "),
                Italic("h".into()),
            ]
        );
        assert_eq!(tokenize_inline("***x***"), vec![Bold("*x*".into())]);
        assert_eq!(tokenize_inline("snake_case_name"), vec![text("snake_case_name")]);
        assert_eq!(
            tokenize_inline("2 * 3 * 4"),
            vec![Italic(" 3 ".into())]
                .into_iter()
                .fold(vec![text("2 ")], |mut v, t| {
                    v.push(t);
                    v.push(text(" 4"));
                    v
                })
        );
    }

    #[test]
    fn links_and_urls() {
        assert_eq!(
            tokenize_inline("[site](https://a.b/c) https://d.e"),
            vec![
                MdLink {
                    text: "site".into(),
                    url: "https://a.b/c".into()
                },
                text(" "),
                Url("https://d.e".into()),
            ]
        );
        assert_eq!(tokenize_inline("[x](ftp://a)"), vec![text("[x](ftp://a)")]);
    }

    #[test]
    fn blocks_and_code() {
        assert_eq!(
            tokenize("# Başlık\n> alıntı\n-# küçük\nmetin"),
            vec![
                Header {
                    content: "Başlık".into(),
                    level: 1
                },
                Quote("alıntı".into()),
                Subtext("küçük".into()),
                text("metin"),
            ]
        );
        assert_eq!(
            tokenize("önce ```rs\nfn a() {}\n``` sonra"),
            vec![
                text("önce "),
                CodeBlock {
                    content: "fn a() {}\n".into(),
                    lang: Some("rs".into())
                },
                text(" sonra"),
            ]
        );
        assert_eq!(tokenize(">>> bir\niki"), vec![BlockQuote("bir\niki".into())]);
    }
}
