//! Fence unwrap, unique truncation, and XML parameter objects.

use serde_json::Value;

use crate::{RepairError, RepairOptions, RepairOutcome, Rewrite, RewriteKind};

pub(crate) fn unwrap_fence(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix("```")?;
    let rest = strip_fence_info(rest);
    let rest = rest.strip_prefix('\n').unwrap_or(rest);
    if let Some(end) = rest.rfind("```") {
        let tail = &rest[end + 3..];
        if tail.trim().is_empty() || tail_is_comment(tail) || suffix_is_only_prose(tail) {
            return Some(rest[..end].trim().to_string());
        }
        return None;
    }
    let body = rest.trim();
    if body.is_empty() {
        None
    } else {
        Some(body.to_string())
    }
}

/// A comment after the closing fence is not another JSON value.
fn tail_is_comment(tail: &str) -> bool {
    let tail = tail.trim();
    if let Some(rest) = tail.strip_prefix("/*") {
        let Some(end) = rest.find("*/") else {
            return false;
        };
        return rest[end + 2..].trim().is_empty();
    }
    let Some(rest) = tail.strip_prefix("//").or_else(|| tail.strip_prefix('#')) else {
        return false;
    };
    match rest.split_once('\n') {
        None => true,
        Some((_, after)) => after.trim().is_empty(),
    }
}

/// Keep one finished object or array and drop a sentence after it.
///
/// A second JSON value, a number, or a string stays in place. Dropping
/// that tail would hide another value.
pub(crate) fn without_trailing_prose(text: &str) -> Option<String> {
    let mut stream = serde_json::Deserializer::from_str(text).into_iter::<Value>();
    let value = stream.next()?.ok()?;
    if !matches!(value, Value::Object(_) | Value::Array(_)) {
        return None;
    }
    // `[TODO] fix it` becomes `["TODO"] fix it` after bare-word quoting.
    // A one-element string drops that tail only when the string contains `.`.
    if let Value::Array(items) = &value
        && items.len() == 1
        && items[0].as_str().is_some_and(|text| !text.contains('.'))
    {
        return None;
    }
    let offset = stream.byte_offset();
    let rest = text.get(offset..)?;
    if !suffix_is_only_prose(rest) {
        return None;
    }
    Some(text[..offset].trim_end().to_string())
}

/// `tail` is a sentence, a colon label, one path, or a one-dot filename.
/// A second JSON value, a hostname, and a single-quoted string stay.
fn suffix_is_only_prose(tail: &str) -> bool {
    let rest = tail.trim();
    if rest.is_empty()
        || rest.contains('{')
        || rest.contains('[')
        || rest.contains('}')
        || rest.contains(']')
        || rest.contains('`')
    {
        return false;
    }
    prose_tokens(rest)
}

fn prose_tokens(rest: &str) -> bool {
    tokens_from(rest, false)
}

fn tokens_from(mut rest: &str, mut after_label: bool) -> bool {
    loop {
        rest = rest.trim_start();
        let Some(first) = rest.chars().next() else {
            return false;
        };
        if first.is_ascii_digit()
            || matches!(first, '\'' | '-' | '+' | ';' | ',' | ':' | '/' | '}' | ']')
        {
            return false;
        }
        if first == '"' {
            if let Some(after) = quoted_label_remainder(rest) {
                rest = after;
                after_label = true;
                continue;
            }
            // `C:\src\a.rs` is quoted as `"C":"\\src\\a.rs"` before this check.
            if after_label && let Some(after) = path_string_remainder(rest) {
                if after.trim().is_empty() {
                    return true;
                }
                rest = after;
                after_label = false;
                continue;
            }
            return false;
        }
        if let Some(after) = bare_label_remainder(rest) {
            rest = after;
            after_label = true;
            continue;
        }
        let (token, after) = split_token(rest);
        if is_path_token(token) || is_one_dot_filename(token) {
            if after.trim().is_empty() {
                return true;
            }
            rest = after;
            after_label = false;
            continue;
        }
        if rest.contains(':') {
            return false;
        }
        return sentence_word(rest);
    }
}

/// A JSON string whose text is a path. The slice after that string is returned.
fn path_string_remainder(rest: &str) -> Option<&str> {
    let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    let value = stream.next()?.ok()?;
    let text = value.as_str()?;
    if !quoted_tail_is_path(text) {
        return None;
    }
    rest.get(stream.byte_offset()..)
}

/// A quoted tail is a path only for a path token, `scheme://`, or a `//` prefix.
fn quoted_tail_is_path(text: &str) -> bool {
    is_path_token(text) || text.starts_with("//") || text_has_scheme(text)
}

fn text_has_scheme(text: &str) -> bool {
    let Some((scheme, _)) = text.split_once("://") else {
        return false;
    };
    !scheme.is_empty()
        && scheme
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '+' | '-' | '.'))
}

/// `"word":` with the colon immediately after that one quoted token.
fn quoted_label_remainder(rest: &str) -> Option<&str> {
    let body = rest.strip_prefix('"')?;
    let end = body.find('"')?;
    let word = &body[..end];
    if word.is_empty() || word.contains(':') || word.chars().any(char::is_whitespace) {
        return None;
    }
    let after = body[end + 1..].trim_start();
    let after = after.strip_prefix(':')?.trim_start();
    if after.is_empty() { None } else { Some(after) }
}

/// `word:` with the colon immediately after that one bare token.
fn bare_label_remainder(rest: &str) -> Option<&str> {
    let end = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .unwrap_or(rest.len());
    if end == 0 || json_literal(&rest[..end]) {
        return None;
    }
    let after = rest[end..].trim_start();
    let after = after.strip_prefix(':')?.trim_start();
    if after.is_empty() { None } else { Some(after) }
}

fn split_token(rest: &str) -> (&str, &str) {
    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
    (&rest[..end], &rest[end..])
}

fn is_path_token(token: &str) -> bool {
    token.starts_with("./")
        || token.starts_with(".\\")
        || token.starts_with("../")
        || token.starts_with("..\\")
        || token.starts_with('\\')
        || drive_token(token)
}

fn drive_token(token: &str) -> bool {
    let mut chars = token.chars();
    let Some(letter) = chars.next() else {
        return false;
    };
    letter.is_ascii_alphabetic()
        && chars.next() == Some(':')
        && matches!(chars.next(), Some('\\') | Some('/'))
}

/// `file.txt` has one dot and no slash. `www.example.com` has two dots.
fn is_one_dot_filename(token: &str) -> bool {
    let Some((left, right)) = token.split_once('.') else {
        return false;
    };
    !left.is_empty()
        && !right.is_empty()
        && !right.contains('.')
        && left
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
        && right
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}

fn sentence_word(rest: &str) -> bool {
    let word_end = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .unwrap_or(rest.len());
    // `www.example.com` is not a sentence. `Done.` and `... done` still are.
    if rest.as_bytes().get(word_end) == Some(&b'.')
        && rest[word_end + 1..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_alphanumeric())
    {
        return false;
    }
    !json_literal(&rest[..word_end])
}

fn json_literal(word: &str) -> bool {
    matches!(
        word,
        "true" | "false" | "null" | "True" | "False" | "None" | "undefined" | "NaN" | "Infinity"
    )
}

fn suffix_is_only_prose_at(chars: &[char], index: usize) -> bool {
    let mut start = index;
    while start < chars.len() && chars[start].is_whitespace() {
        start += 1;
    }
    let rest: String = chars[start..].iter().collect();
    suffix_is_only_prose(&rest)
}

/// Drop a fence info string such as `json`, `jsonc`, or `json5` when it is a tag.
///
/// The tag may contain a digit. A space or tab before the tag is ignored,
/// so `json` with a leading space unwraps, and `json5foo` with a leading
/// space stays in the body.
fn strip_fence_info(rest: &str) -> &str {
    let skipped = rest.trim_start_matches([' ', '\t']);
    let end = skipped
        .char_indices()
        .find(|(_, ch)| !ch.is_ascii_alphanumeric())
        .map(|(idx, _)| idx)
        .unwrap_or(skipped.len());
    if end == 0 {
        return rest;
    }
    let tag = &skipped[..end];
    let allowed = matches!(
        tag,
        "json" | "JSON" | "jsonc" | "JSONC" | "json5" | "JSON5" | "javascript" | "js" | "JS"
    );
    if !allowed {
        return rest;
    }
    let after = &skipped[end..];
    if after.starts_with(['{', '[', ' ', '\t', '\n', '\r']) || after.is_empty() {
        after
    } else {
        rest
    }
}

pub(crate) struct Truncation {
    pub text: String,
    pub dropped_prose: bool,
}

/// Close an open `{` / `[` stack when every string is already finished.
///
/// An open string is left alone. Closing it would invent the end of a path
/// or a key. A trailing `:` or `,` is also left alone, because the value is
/// missing. A `{` or `[` that has not started a value is left alone too.
/// Closing it would invent an empty container. A closer for an outer
/// container inserts the missing inner closers first. A sentence while an
/// outer container is still open is left outside that container. A digit
/// that is the last character stays open, because the number may have
/// been cut off. Whitespace after that digit means the number ended.
pub(crate) fn close_truncated(raw: &str) -> Option<Truncation> {
    let number_already_ended = raw.trim_end().len() != raw.len();
    let trimmed = raw.trim();
    if !trimmed.starts_with('{') && !trimmed.starts_with('[') {
        return None;
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut stack = Vec::new();
    let mut in_string = false;
    let mut escape = false;
    let mut out = String::with_capacity(trimmed.len() + 4);
    let mut last_sig = None;
    let mut inserted = false;
    let mut dropped_prose = false;
    // A space run after `]` does not change the prose decision. Rebuilding
    // the suffix on every space made a padded tool call quadratic.
    let mut prose_clear_until = 0usize;
    for (idx, &ch) in chars.iter().enumerate() {
        if idx >= prose_clear_until
            && !in_string
            && !stack.is_empty()
            && matches!(last_sig, Some('}') | Some(']'))
        {
            if suffix_is_only_prose_at(&chars, idx) {
                dropped_prose = true;
                break;
            }
            if ch.is_whitespace() {
                let mut next = idx + 1;
                while next < chars.len() && chars[next].is_whitespace() {
                    next += 1;
                }
                prose_clear_until = next;
            }
        }
        if in_string {
            out.push(ch);
            if escape {
                escape = false;
                continue;
            }
            if ch == '\\' {
                escape = true;
                continue;
            }
            if ch == '"' {
                in_string = false;
                last_sig = Some('"');
            }
            continue;
        }
        match ch {
            '"' => {
                in_string = true;
                out.push(ch);
            }
            '{' => {
                stack.push('}');
                out.push(ch);
                last_sig = Some('{');
            }
            '[' => {
                stack.push(']');
                out.push(ch);
                last_sig = Some('[');
            }
            '}' | ']' => {
                if stack.last() == Some(&ch) {
                    stack.pop();
                    out.push(ch);
                    last_sig = Some(ch);
                    continue;
                }
                if stack.contains(&ch) {
                    while stack.last().copied() != Some(ch) {
                        let Some(closer) = stack.pop() else {
                            break;
                        };
                        out.push(closer);
                        inserted = true;
                    }
                    stack.pop();
                    out.push(ch);
                    last_sig = Some(ch);
                    continue;
                }
                out.push(ch);
                last_sig = Some(ch);
            }
            other if other.is_whitespace() => out.push(other),
            other => {
                out.push(other);
                last_sig = Some(other);
            }
        }
    }
    if in_string {
        return None;
    }
    if matches!(
        last_sig,
        None | Some(':') | Some(',') | Some('{') | Some('[')
    ) {
        return None;
    }
    if last_sig.is_some_and(|ch| ch.is_ascii_digit()) && !number_already_ended {
        return None;
    }
    while let Some(closer) = stack.pop() {
        out.push(closer);
        inserted = true;
    }
    if !inserted && !dropped_prose {
        return None;
    }
    Some(Truncation {
        text: out,
        dropped_prose,
    })
}

/// One object, array, or fence after a prefix, or the inside of one
/// `<tool_call>` tag. `None` means the text already starts at that value.
/// Two of those values is ambiguous, so the caller does not pick one.
pub(crate) fn isolate_leading_value(text: &str) -> Result<Option<String>, RepairError> {
    if let Some(inner) = tool_call_body(text)? {
        return Ok(Some(inner));
    }
    let trimmed = text.trim();
    let Some(start) = leading_json_start(trimmed) else {
        return Ok(None);
    };
    if start == 0 {
        return Ok(None);
    }
    Ok(Some(trimmed[start..].to_string()))
}

fn tool_call_body(text: &str) -> Result<Option<String>, RepairError> {
    const OPEN: &str = "<tool_call>";
    const CLOSE: &str = "</tool_call>";
    let Some(first) = text.find(OPEN) else {
        return Ok(None);
    };
    if has_another_json_value(&text[..first]) || text[first + OPEN.len()..].contains(OPEN) {
        return Err(RepairError::Ambiguous("more than one JSON value".into()));
    }
    let rest = &text[first + OPEN.len()..];
    let Some(end) = rest.find(CLOSE) else {
        return Ok(None);
    };
    if has_another_json_value(&rest[end + CLOSE.len()..]) {
        return Err(RepairError::Ambiguous("more than one JSON value".into()));
    }
    Ok(Some(rest[..end].trim().to_string()))
}

fn has_json_start(text: &str) -> bool {
    text.contains('{') || text.contains('[') || text.contains("```")
}

/// A second object, array, fence, string, number, or literal.
/// A sentence such as `Done.` is not one of those values.
fn has_another_json_value(text: &str) -> bool {
    if has_json_start(text) {
        return true;
    }
    let rest = text.trim();
    let Some(first) = rest.chars().next() else {
        return false;
    };
    if first == '"' || first == '\'' || first.is_ascii_digit() {
        return true;
    }
    if matches!(first, '-' | '+') && rest.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit()) {
        return true;
    }
    let word_end = rest
        .find(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
        .unwrap_or(rest.len());
    matches!(
        &rest[..word_end],
        "true" | "false" | "null" | "True" | "False" | "None" | "undefined" | "NaN" | "Infinity"
    )
}

fn leading_json_start(text: &str) -> Option<usize> {
    let brace = text.find(['{', '[']);
    let fence = text.find("```");
    match (brace, fence) {
        (Some(left), Some(right)) => Some(left.min(right)),
        (Some(left), None) => Some(left),
        (None, Some(right)) => Some(right),
        (None, None) => None,
    }
}

pub(crate) fn xml_parameters(
    raw: &str,
    options: RepairOptions,
) -> Result<Option<(Value, Vec<Rewrite>)>, RepairError> {
    let trimmed = raw.trim();
    if !trimmed.starts_with("<parameter") {
        return Ok(None);
    }
    let mut object = serde_json::Map::new();
    let mut rewrites = Vec::new();
    let mut rest = trimmed;
    let mut found = false;
    while let Some(start) = rest.find("<parameter") {
        if !rest[..start].trim().is_empty() {
            return Err(RepairError::Unfixable(
                "trailing text after xml parameters".into(),
            ));
        }
        found = true;
        let after = &rest[start + "<parameter".len()..];
        let (name, after_name, self_closing) = parameter_name(after)?;
        let content_owned;
        if self_closing {
            content_owned = String::new();
            rest = after_name;
        } else {
            let Some(content_end) = after_name.find("</parameter>") else {
                return Err(RepairError::Unfixable(
                    "xml parameter tag is not closed".into(),
                ));
            };
            content_owned = trim_parameter_body(&after_name[..content_end]).to_string();
            rest = &after_name[content_end + "</parameter>".len()..];
        }
        if object.contains_key(&name) {
            return Err(RepairError::Ambiguous(format!(
                "xml parameter '{name}' is repeated"
            )));
        }
        let (value, more) = parameter_value(&content_owned, options)?;
        rewrites.extend(more);
        object.insert(name, value);
    }
    if !rest.trim().is_empty() {
        if suffix_is_only_prose(rest) {
            rewrites.push(Rewrite {
                kind: RewriteKind::Syntax,
                detail: "removed trailing prose".to_string(),
                pointer: None,
            });
        } else {
            return Err(RepairError::Unfixable(
                "trailing text after xml parameters".into(),
            ));
        }
    }
    if !found || object.is_empty() {
        return Err(RepairError::Unfixable(
            "xml parameter tag could not be read".into(),
        ));
    }
    Ok(Some((Value::Object(object), rewrites)))
}

/// Index of the closing quote in `body`, which starts after the opener.
/// A `'` before a letter or digit stays in the name (`O'Reilly`, `L'été`).
/// Any other `'`, including `>`, whitespace, or end, closes it. `"` still
/// closes at the first quote.
fn closing_quote_index(body: &str, quote: char) -> Option<usize> {
    if quote == '\'' {
        body.char_indices().find_map(|(index, ch)| {
            if ch != '\'' {
                return None;
            }
            let inside = body[index + 1..]
                .chars()
                .next()
                .is_some_and(|next| next.is_alphanumeric());
            if inside { None } else { Some(index) }
        })
    } else {
        body.find(quote)
    }
}

/// Byte index of the tag `>` after a `name=` value.
/// A `>` inside a later quoted attribute is not the closer.
fn tag_closer_after_name(after_name: &str) -> Result<usize, RepairError> {
    let mut rest = after_name;
    let mut offset = 0;
    while !rest.is_empty() {
        let Some(index) = rest.find(['"', '\'']) else {
            return rest
                .find('>')
                .map(|gt| offset + gt)
                .ok_or_else(|| RepairError::Unfixable("xml parameter tag is not closed".into()));
        };
        if let Some(gt) = rest[..index].find('>') {
            return Ok(offset + gt);
        }
        let Some(quote) = rest[index..].chars().next() else {
            return Err(RepairError::Unfixable(
                "xml parameter tag is not closed".into(),
            ));
        };
        let body = &rest[index + quote.len_utf8()..];
        let Some(end) = closing_quote_index(body, quote) else {
            return Err(RepairError::Unfixable(
                "xml parameter tag is not closed".into(),
            ));
        };
        let step = index + quote.len_utf8() + end + quote.len_utf8();
        offset += step;
        rest = &rest[step..];
    }
    Err(RepairError::Unfixable(
        "xml parameter tag is not closed".into(),
    ))
}

fn parameter_name(after: &str) -> Result<(String, &str, bool), RepairError> {
    let after = after.trim_start();
    if let Some(rest) = after.strip_prefix('=') {
        let rest = rest.trim_start();
        let end = tag_closer_after_name(rest)?;
        let name = read_tag_interior(&rest[..end])?;
        let self_closing = rest[..end].trim_end().ends_with('/');
        return Ok((name, &rest[end + 1..], self_closing));
    }
    let Some(rest) = after.strip_prefix("name=") else {
        return Err(RepairError::Unfixable("xml parameter has no name".into()));
    };
    if rest.starts_with('"') || rest.starts_with('\'') {
        let quote = rest.chars().next().expect("quote");
        let body = &rest[quote.len_utf8()..];
        let end = closing_quote_index(body, quote).ok_or_else(|| {
            RepairError::Unfixable("xml parameter name quote is not closed".into())
        })?;
        let name = &body[..end];
        if name.is_empty() {
            return Err(RepairError::Unfixable("xml parameter name is empty".into()));
        }
        let after_name = &body[end + quote.len_utf8()..];
        let gt = tag_closer_after_name(after_name)?;
        let self_closing = after_name[..gt].trim_end().ends_with('/');
        skip_quoted_attributes(after_name[..gt].trim_end().trim_end_matches('/').trim())?;
        return Ok((name.to_string(), &after_name[gt + 1..], self_closing));
    }
    let name_end = rest
        .find(|ch: char| ch.is_whitespace() || ch == '/' || ch == '>')
        .unwrap_or(rest.len());
    let name = &rest[..name_end];
    if name.is_empty()
        || !name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
    {
        return Err(RepairError::Unfixable(
            "xml parameter name is not quoted".into(),
        ));
    }
    let after_name = &rest[name_end..];
    let gt = tag_closer_after_name(after_name)?;
    let self_closing = after_name[..gt].trim_end().ends_with('/');
    skip_quoted_attributes(after_name[..gt].trim_end().trim_end_matches('/').trim())?;
    Ok((name.to_string(), &after_name[gt + 1..], self_closing))
}

/// Name plus quoted attributes inside one tag, before the `>`.
/// A trailing `/` is the self-closing mark, not part of the name.
fn read_tag_interior(inside: &str) -> Result<String, RepairError> {
    let inside = inside.trim();
    let body = inside.trim_end().trim_end_matches('/').trim_end();
    let (name, rest) = if body.starts_with('"') || body.starts_with('\'') {
        let quote = body.chars().next().expect("quote");
        let quoted = &body[quote.len_utf8()..];
        let end = closing_quote_index(quoted, quote).ok_or_else(|| {
            RepairError::Unfixable("xml parameter name quote is not closed".into())
        })?;
        let name = &quoted[..end];
        if name.is_empty() {
            return Err(RepairError::Unfixable("xml parameter name is empty".into()));
        }
        (
            name.to_string(),
            quoted[end + quote.len_utf8()..].trim_start(),
        )
    } else {
        let end = body.find(char::is_whitespace).unwrap_or(body.len());
        let name = &body[..end];
        if name.is_empty() {
            return Err(RepairError::Unfixable("xml parameter name is empty".into()));
        }
        (name.to_string(), body[end..].trim_start())
    };
    skip_quoted_attributes(rest)?;
    Ok(name)
}

fn skip_quoted_attributes(mut rest: &str) -> Result<(), RepairError> {
    rest = rest.trim_start();
    while !rest.is_empty() {
        let name_end = rest
            .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '_' || ch == '-'))
            .unwrap_or(rest.len());
        if name_end == 0 {
            return Err(RepairError::Unfixable(
                "xml parameter name has trailing text".into(),
            ));
        }
        let after_name = rest[name_end..].trim_start();
        let Some(after_eq) = after_name.strip_prefix('=') else {
            return Err(RepairError::Unfixable(
                "xml parameter name has trailing text".into(),
            ));
        };
        let after_eq = after_eq.trim_start();
        let Some(quote) = after_eq
            .chars()
            .next()
            .filter(|ch| *ch == '"' || *ch == '\'')
        else {
            return Err(RepairError::Unfixable(
                "xml parameter name has trailing text".into(),
            ));
        };
        let body = &after_eq[quote.len_utf8()..];
        let Some(end) = closing_quote_index(body, quote) else {
            return Err(RepairError::Unfixable(
                "xml parameter tag is not closed".into(),
            ));
        };
        rest = body[end + quote.len_utf8()..].trim_start();
    }
    Ok(())
}

/// Drop the newline a tag usually puts around its body. A single line
/// still trims. A code block keeps the indent on the first line.
fn trim_parameter_body(content: &str) -> &str {
    let mut text = content;
    if let Some(rest) = text.strip_prefix("\r\n") {
        text = rest;
    } else if let Some(rest) = text.strip_prefix('\n') {
        text = rest;
    }
    if let Some(rest) = text.strip_suffix("\r\n") {
        text = rest;
    } else if let Some(rest) = text.strip_suffix('\n') {
        text = rest;
    }
    if text.contains('\n') {
        text
    } else {
        text.trim()
    }
}

fn parameter_value(
    content: &str,
    options: RepairOptions,
) -> Result<(Value, Vec<Rewrite>), RepairError> {
    let trimmed = content.trim();
    // `{` and `[` with no body are cut-off containers. A repaired string is
    // file text: `"use strict";` must keep the quotes and the semicolon.
    // A string that was already JSON is the parsed text.
    if trimmed == "{" || trimmed == "[" {
        return Err(RepairError::Unfixable(
            "xml parameter container is truncated".into(),
        ));
    }
    match crate::repair_json_with(trimmed, options) {
        RepairOutcome::Valid(value)
            if value.is_object() || value.is_array() || value.is_string() =>
        {
            Ok((value, Vec::new()))
        }
        RepairOutcome::Ambiguous(reason) => Err(RepairError::Ambiguous(reason)),
        RepairOutcome::Repaired { value, repairs }
            if value.is_object() || (value.is_array() && !bare_bracket_word(trimmed)) =>
        {
            Ok((value, repairs))
        }
        _ => Ok((Value::String(content.to_string()), Vec::new())),
    }
}

/// `[package]` and `[package,]` are file text. Quote repair would turn the
/// word into a one-element array. A real array already has a JSON value.
fn bare_bracket_word(trimmed: &str) -> bool {
    let Some(inner) = trimmed
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    else {
        return false;
    };
    let inner = inner.trim().trim_end_matches(',').trim();
    if inner.is_empty() || matches!(inner, "true" | "false" | "null" | "True" | "False" | "None") {
        return false;
    }
    inner
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '-'))
        && inner.chars().any(|ch| ch.is_ascii_alphabetic())
}
