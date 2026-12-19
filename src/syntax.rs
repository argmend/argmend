//! Syntax stages for tool-argument JSON. Valid JSON is not rewritten,
//! except a Windows path whose backslash was read as a JSON escape.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

#[cfg(test)]
use super::RepairOutcome;
use super::{RepairError, Rewrite, RewriteKind};

/// Attempt to parse `raw` as JSON, applying progressive repairs if the
/// initial parse fails.
///
/// `apply_stages` runs these steps in order. A later step sees the
/// earlier rewrites.
///
/// 1. Strip control characters other than newline, tab, and carriage return.
/// 2. Strip `//`, `#`, and closed `/* */` comments that begin at a token
///    boundary. An unclosed `/*` stays. A mark glued to a bare word stays.
///    A `//` or `/*` inside an unquoted path or URL stays. A `//`, `/*`,
///    or `#` inside `"""` or `'''` stays. `#2` inside a path stays.
///    `# note` after a space is still a comment.
/// 3. Replace single quotes with double quotes.
/// 4. Replace curly double quotes that wrap a token.
/// 5. Keep a Windows-path backslash, including one inside a sentence, and
///    keep a backslash JSON does not treat as an escape.
/// 6. Escape raw controls inside strings.
/// 7. Strip a unary `+` before a number.
/// 8. Replace Python triple quotes, before a number rewrite can see them.
/// 9. Strip `_` between digits in a number, not inside a name or a path.
/// 10. Replace hexadecimal numbers outside a string or an unquoted path.
/// 11. Replace binary and octal numbers outside a string or an unquoted path.
/// 12. Fill a trailing decimal dot on a number (`1.` becomes `1.0`), not
///     inside an unquoted path.
/// 13. Replace unicode whitespace between tokens.
/// 14. Replace `=` and `=>` between a key and a value.
/// 15. Quote an unquoted drive path, a relative Windows path, or a
///     `scheme://` value. A `{` that opens inside that path, and the `}`
///     that closes it, stay in the path. The object's own `}` does not
///     close a `{` that has no closer of its own. A comma stays in the
///     name until that name has an extension.
///     A caret stays in the name. The quoted scanner keeps that caret
///     too, so a later `\n`, `\t`, `\b`, `\f`, `\r`, or `\u` stays text.
///     A second path after a finished one is quoted too.
/// 16. Insert a missing colon. A later word in a bare phrase is not a new key.
///     An unescaped quote after a finished string value is ambiguous.
/// 17. Quote bare keys.
/// 18. Replace Python `True`, `False`, and `None`.
/// 19. Quote one bare value word. A word cut off at end of input stays bare.
/// 20. Insert missing commas.
/// 21. Collapse repeated commas.
/// 22. Drop a leading comma.
/// 23. Remove trailing commas.
/// 24. Remove one trailing semicolon.
/// 25. Unwrap outer parentheses.
pub(crate) struct Staged {
    pub text: String,
    pub repairs: Vec<Rewrite>,
}

fn syntax_note(detail: &str) -> Rewrite {
    Rewrite {
        kind: RewriteKind::Syntax,
        detail: detail.to_string(),
        pointer: None,
    }
}

pub(crate) fn apply_stages(raw: &str, path_backslashes: bool) -> Result<Staged, RepairError> {
    let mut text = raw.to_string();
    let mut repairs = Vec::new();

    let cleaned = strip_control_chars(&text);
    if cleaned != text {
        repairs.push(syntax_note("stripped control characters"));
        text = cleaned;
    }

    // Comments before trailing-comma removal: `42, /* note */}` hides a comma.
    let cleaned = strip_json_comments(&text);
    if cleaned != text {
        repairs.push(syntax_note("stripped comments"));
        text = cleaned;
    }

    let cleaned = fix_single_quotes(&text);
    if cleaned != text {
        repairs.push(syntax_note("replaced single quotes with double quotes"));
        text = cleaned;
    }

    let cleaned = normalize_curly_quotes(&text);
    if cleaned != text {
        repairs.push(syntax_note("replaced curly quotes"));
        text = cleaned;
    }

    if path_backslashes {
        let passed = pass_string_backslashes(&text);
        if passed.text != text {
            repairs.extend(passed.repairs);
            text = passed.text;
        }
    }

    let cleaned = escape_controls_in_strings(&text);
    if cleaned != text {
        repairs.push(syntax_note("escaped controls inside strings"));
        text = cleaned;
    }

    let cleaned = strip_unary_plus(&text);
    if cleaned != text {
        repairs.push(syntax_note("stripped unary plus"));
        text = cleaned;
    }

    let cleaned = fix_triple_quotes(&text);
    if cleaned != text {
        repairs.push(syntax_note(
            "replaced Python triple-quotes with JSON strings",
        ));
        text = cleaned;
    }

    let cleaned = strip_numeric_underscores(&text);
    if cleaned != text {
        repairs.push(syntax_note("stripped underscores in numbers"));
        text = cleaned;
    }

    let cleaned = replace_hex_numbers(&text);
    if cleaned != text {
        repairs.push(syntax_note("replaced hexadecimal numbers"));
        text = cleaned;
    }

    let cleaned = replace_binary_and_octal_numbers(&text);
    if cleaned != text {
        repairs.push(syntax_note("replaced binary and octal numbers"));
        text = cleaned;
    }

    let cleaned = fill_trailing_decimal_dot(&text);
    if cleaned != text {
        repairs.push(syntax_note("filled a trailing decimal dot"));
        text = cleaned;
    }

    let cleaned = normalize_unicode_space(&text);
    if cleaned != text {
        repairs.push(syntax_note("replaced unicode whitespace"));
        text = cleaned;
    }

    let cleaned = replace_key_equals(&text);
    if cleaned != text {
        repairs.push(syntax_note("replaced key equals"));
        text = cleaned;
    }

    // After `=` becomes `:`, so `{path=C:/a.rs}` and `{path=>C:/a.rs}`
    // are values. An `=` inside `http://host?a=1` is not a key separator.
    let cleaned = quote_unquoted_paths(&text);
    if cleaned != text {
        repairs.push(syntax_note("quoted bare paths"));
        text = cleaned;
    }

    let cleaned = insert_missing_colons(&text)?;
    if cleaned != text {
        repairs.push(syntax_note("inserted missing colons"));
        text = cleaned;
    }

    let cleaned = quote_bare_keys(&text);
    if cleaned != text {
        repairs.push(syntax_note("quoted bare keys"));
        text = cleaned;
    }

    let cleaned = replace_python_literals(&text);
    if cleaned != text {
        repairs.push(syntax_note("replaced Python literals"));
        text = cleaned;
    }

    let cleaned = quote_bare_values(&text);
    if cleaned != text {
        repairs.push(syntax_note("quoted bare values"));
        text = cleaned;
    }

    let cleaned = insert_missing_commas(&text);
    if cleaned != text {
        repairs.push(syntax_note("inserted missing commas"));
        text = cleaned;
    }

    let cleaned = collapse_repeated_object_commas(&text);
    if cleaned != text {
        repairs.push(syntax_note("collapsed repeated commas"));
        text = cleaned;
    }

    let cleaned = strip_leading_object_commas(&text);
    if cleaned != text {
        repairs.push(syntax_note("removed a leading comma"));
        text = cleaned;
    }

    let cleaned = remove_trailing_commas(&text);
    if cleaned != text {
        repairs.push(syntax_note("removed trailing commas"));
        text = cleaned;
    }

    let cleaned = strip_one_trailing_semicolon(&text);
    if cleaned != text {
        repairs.push(syntax_note("removed a trailing semicolon"));
        text = cleaned;
    }

    let cleaned = unwrap_outer_parens(&text);
    if cleaned != text {
        repairs.push(syntax_note("unwrapped outer parentheses"));
        text = cleaned;
    }

    Ok(Staged { text, repairs })
}

#[cfg(test)]
pub(crate) fn repair_tool_call_json(raw: &str) -> RepairOutcome {
    let passed = pass_string_backslashes(raw);
    if let Ok(value) = serde_json::from_str(&passed.text) {
        return outcome_with_unique_keys(&passed.text, value, passed.repairs);
    }
    let staged = match apply_stages(&passed.text, true) {
        Ok(staged) => staged,
        Err(RepairError::Ambiguous(reason)) => return RepairOutcome::Ambiguous(reason),
        Err(RepairError::Unfixable(reason)) => return RepairOutcome::Unfixable(reason),
    };
    let mut repairs = passed.repairs;
    repairs.extend(staged.repairs);
    match serde_json::from_str(&staged.text) {
        Ok(value) => outcome_with_unique_keys(&staged.text, value, repairs),
        Err(e) => RepairOutcome::Unfixable(format!("parse failed after all repairs: {e}")),
    }
}

#[cfg(test)]
fn outcome_with_unique_keys(text: &str, value: Value, mut repairs: Vec<Rewrite>) -> RepairOutcome {
    match duplicate_key_notes(text) {
        Ok(notes) => {
            for detail in notes {
                repairs.push(Rewrite {
                    kind: RewriteKind::Syntax,
                    detail,
                    pointer: None,
                });
            }
            if repairs.is_empty() {
                RepairOutcome::Valid(value)
            } else {
                RepairOutcome::Repaired { value, repairs }
            }
        }
        Err(RepairError::Ambiguous(reason)) => RepairOutcome::Ambiguous(reason),
        Err(RepairError::Unfixable(reason)) => RepairOutcome::Unfixable(reason),
    }
}

/// Repeated object keys with the same value are collapsed and recorded.
/// Two different values are ambiguous, because a parser may keep either one.
pub(crate) fn duplicate_key_notes(text: &str) -> Result<Vec<String>, RepairError> {
    let mut scan = KeyScan {
        text,
        chars: text.char_indices().collect(),
        index: 0,
        dropped: Vec::new(),
    };
    scan.parse_value()?;
    Ok(scan.dropped)
}

struct KeyScan<'a> {
    text: &'a str,
    chars: Vec<(usize, char)>,
    index: usize,
    dropped: Vec<String>,
}

impl KeyScan<'_> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.index).map(|(_, ch)| *ch)
    }

    fn bump(&mut self) {
        self.index += 1;
    }

    fn byte_at(&self) -> usize {
        self.chars
            .get(self.index)
            .map(|(byte, _)| *byte)
            .unwrap_or(self.text.len())
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.bump();
        }
    }

    fn parse_value(&mut self) -> Result<(), RepairError> {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => {
                self.parse_string()?;
                Ok(())
            }
            Some('t') => {
                self.parse_literal("true");
                Ok(())
            }
            Some('f') => {
                self.parse_literal("false");
                Ok(())
            }
            Some('n') => {
                self.parse_literal("null");
                Ok(())
            }
            Some('-' | '0'..='9') => {
                self.parse_number();
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn parse_object(&mut self) -> Result<(), RepairError> {
        self.bump();
        let mut seen: HashMap<String, Value> = HashMap::new();
        let mut noted = HashSet::new();
        loop {
            self.skip_ws();
            match self.peek() {
                Some('}') => {
                    self.bump();
                    return Ok(());
                }
                Some('"') => {}
                _ => return Ok(()),
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() == Some(':') {
                self.bump();
            }
            self.skip_ws();
            let start = self.byte_at();
            self.parse_value()?;
            let end = self.byte_at();
            let slice = self.text[start..end].trim();
            let parsed = serde_json::from_str(slice).map_err(|_| {
                RepairError::Unfixable(format!("duplicate key scan could not read '{key}'"))
            })?;
            match seen.get(&key) {
                Some(prev) if prev != &parsed => {
                    return Err(RepairError::Ambiguous(format!("duplicate key '{key}'")));
                }
                Some(_) => {
                    if noted.insert(key.clone()) {
                        self.dropped.push(format!("dropped duplicate key {key}"));
                    }
                }
                None => {
                    seen.insert(key, parsed);
                }
            }
            self.skip_ws();
            match self.peek() {
                Some(',') => self.bump(),
                Some('}') => {
                    self.bump();
                    return Ok(());
                }
                _ => return Ok(()),
            }
        }
    }

    fn parse_array(&mut self) -> Result<(), RepairError> {
        self.bump();
        loop {
            self.skip_ws();
            match self.peek() {
                Some(']') => {
                    self.bump();
                    return Ok(());
                }
                None => return Ok(()),
                _ => self.parse_value()?,
            }
            self.skip_ws();
            match self.peek() {
                Some(',') => self.bump(),
                Some(']') => {
                    self.bump();
                    return Ok(());
                }
                _ => return Ok(()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, RepairError> {
        let start = self.byte_at();
        if self.peek() != Some('"') {
            return Err(RepairError::Unfixable(
                "duplicate key scan expected a string".into(),
            ));
        }
        self.bump();
        while let Some(ch) = self.peek() {
            if ch == '\\' {
                self.bump();
                if self.peek().is_some() {
                    self.bump();
                }
                continue;
            }
            self.bump();
            if ch == '"' {
                break;
            }
        }
        let end = self.byte_at();
        serde_json::from_str(&self.text[start..end]).map_err(|_| {
            RepairError::Unfixable("duplicate key scan could not read a string".into())
        })
    }

    fn parse_literal(&mut self, literal: &str) {
        for expected in literal.chars() {
            if self.peek() != Some(expected) {
                return;
            }
            self.bump();
        }
    }

    fn parse_number(&mut self) {
        if self.peek() == Some('-') {
            self.bump();
        }
        self.parse_digits();
        if self.peek() == Some('.') {
            self.bump();
            self.parse_digits();
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            self.parse_digits();
        }
    }

    fn parse_digits(&mut self) {
        while matches!(self.peek(), Some('0'..='9')) {
            self.bump();
        }
    }
}

// Syntax helpers. Tests in this module call them directly.

/// Remove control characters (U+0000..U+001F) except newline, tab, and
/// carriage return. These occasionally appear when LLMs copy binary data
/// or terminal escape sequences into JSON strings.
pub(crate) fn strip_control_chars(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t' || *c == '\r')
        .collect()
}

/// Replace single-quoted strings with double-quoted strings.
///
/// This is deliberately conservative: we only replace single quotes that
/// appear in *key* or *value* positions (outside existing double-quoted
/// strings). Apostrophes that appear inside an already double-quoted
/// string are left untouched.
/// A `'` span whose closer is followed by another bare word is a phrase
/// (`rock 'n' roll`), not a JSON string. Converting it would invent a key.
fn single_quote_is_mid_phrase(chars: &[char], open: usize) -> bool {
    let mut index = open + 1;
    let len = chars.len();
    while index < len {
        if chars[index] == '\\' {
            index += 1;
            if index < len {
                index += 1;
            }
            continue;
        }
        if chars[index] == '\'' {
            let inside = chars
                .get(index + 1)
                .is_some_and(|next| next.is_alphanumeric());
            if inside {
                index += 1;
                continue;
            }
            let mut next = index + 1;
            while next < len && chars[next].is_ascii_whitespace() {
                next += 1;
            }
            return next < len && (chars[next].is_alphabetic() || chars[next] == '_');
        }
        index += 1;
    }
    false
}

pub(crate) fn fix_single_quotes(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        match chars[i] {
            // Skip over double-quoted strings verbatim.
            '"' => {
                out.push('"');
                i += 1;
                while i < len && chars[i] != '"' {
                    if chars[i] == '\\' {
                        out.push(chars[i]);
                        i += 1;
                        if i < len {
                            out.push(chars[i]);
                            i += 1;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
                if i < len {
                    out.push('"');
                    i += 1;
                }
            }
            // Convert single-quoted string to double-quoted string.
            '\'' => {
                // A `'''` span is one JSON string. Each `'` on its own would
                // escape an interior `"` into a literal backslash.
                if i + 2 < len && chars[i + 1] == '\'' && chars[i + 2] == '\'' {
                    let mut end = i + 3;
                    let mut closed = false;
                    while end + 2 < len {
                        if chars[end] == '\'' && chars[end + 1] == '\'' && chars[end + 2] == '\'' {
                            closed = true;
                            break;
                        }
                        end += 1;
                    }
                    if closed {
                        out.push('"');
                        for ch in &chars[i + 3..end] {
                            match *ch {
                                '"' => out.push_str("\\\""),
                                '\\' => out.push_str("\\\\"),
                                '\n' => out.push_str("\\n"),
                                '\r' => out.push_str("\\r"),
                                '\t' => out.push_str("\\t"),
                                other => out.push(other),
                            }
                        }
                        out.push('"');
                        i = end + 3;
                        continue;
                    }
                }
                if i > 0 && chars[i - 1].is_alphanumeric() {
                    out.push('\'');
                    i += 1;
                    continue;
                }
                if single_quote_is_mid_phrase(&chars, i) {
                    out.push('\'');
                    i += 1;
                    continue;
                }
                out.push('"');
                let body_start = out.len();
                i += 1;
                // A `'` that ends the value still closes it, and end of
                // input does not. `\'` is an apostrophe, not a closer, and
                // an unescaped `'` before a letter or digit stays in the value.
                // A path that ends in `\'` before `}` keeps that backslash.
                let mut closed = false;
                while i < len {
                    if chars[i] == '\\' {
                        i += 1;
                        if i < len {
                            // `\'` is an apostrophe. Copied through, it is
                            // not a legal JSON escape, so the backslash stays
                            // off. A drive path uses that backslash as the
                            // separator before the closing quote.
                            if chars[i] == '\'' {
                                if str_could_be_path_prefix(&out[body_start..])
                                    && structural_after(&chars, i + 1)
                                {
                                    out.push('\\');
                                    out.push('\\');
                                    closed = true;
                                    break;
                                }
                                out.push('\'');
                            } else {
                                out.push('\\');
                                out.push(chars[i]);
                            }
                            i += 1;
                        }
                        continue;
                    }
                    if chars[i] == '\'' {
                        let inside = chars.get(i + 1).is_some_and(|next| next.is_alphanumeric());
                        if inside {
                            out.push('\'');
                            i += 1;
                            continue;
                        }
                        closed = true;
                        break;
                    }
                    match chars[i] {
                        '"' => out.push_str("\\\""),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        other => out.push(other),
                    }
                    i += 1;
                }
                if closed {
                    out.push('"');
                    if i < len {
                        i += 1; // skip closing '
                    }
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

/// Turn `=` into `:` when it separates a key from a value.
/// `==` stays, and `=` inside a string stays.
pub(crate) fn replace_key_equals(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut index = 0;
    while index < len {
        if chars[index] == '"' {
            index = copy_quoted(&chars, index, &mut out);
            continue;
        }
        if chars[index] == '=' && key_equals(&chars, index) {
            out.push(':');
            let after = index + 1;
            if let Some(gt) = next_non_ws(&chars, after)
                && chars[gt] == '>'
                && chars.get(gt + 1) != Some(&'=')
            {
                index = gt + 1;
                continue;
            }
            index = after;
            continue;
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn key_equals(chars: &[char], index: usize) -> bool {
    if chars.get(index + 1) == Some(&'=') {
        return false;
    }
    let Some(end) = last_non_ws(chars, index) else {
        return false;
    };
    let key_at = if chars[end] == '"' {
        match opening_quote(chars, end) {
            Some(open) => open,
            None => return false,
        }
    } else if is_key_char(chars[end]) {
        ident_start(chars, end)
    } else {
        return false;
    };
    matches!(last_non_ws(chars, key_at), Some(at) if is_key_predecessor(chars[at]))
}

fn is_key_predecessor(ch: char) -> bool {
    matches!(ch, '{' | ',' | '"' | '}' | ']') || ch.is_ascii_alphanumeric() || ch == '_'
}

fn next_non_ws(chars: &[char], index: usize) -> Option<usize> {
    let mut next = index;
    while next < chars.len() && chars[next].is_ascii_whitespace() {
        next += 1;
    }
    if next < chars.len() { Some(next) } else { None }
}

fn last_non_ws(chars: &[char], index: usize) -> Option<usize> {
    let mut prev = index;
    while prev > 0 {
        prev -= 1;
        if !chars[prev].is_ascii_whitespace() {
            return Some(prev);
        }
    }
    None
}

fn is_key_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_' || ch == '$' || ch == '-' || ch == '.'
}

fn ident_start(chars: &[char], end: usize) -> usize {
    let mut index = end;
    while index > 0 && is_key_char(chars[index - 1]) {
        index -= 1;
    }
    index
}

fn opening_quote(chars: &[char], close: usize) -> Option<usize> {
    let mut index = close;
    while index > 0 {
        index -= 1;
        if chars[index] != '"' {
            continue;
        }
        let mut slashes = 0;
        let mut back = index;
        while back > 0 && chars[back - 1] == '\\' {
            slashes += 1;
            back -= 1;
        }
        if slashes % 2 == 0 {
            return Some(index);
        }
    }
    None
}

/// Insert `:` between a key and the next value when the colon is missing.
/// `{a}` stays unchanged: there is no value. `{a hello world}` stays
/// unchanged after the colon, because two words are still ambiguous.
///
/// A word glued to the closing quote of a finished string is not a new key.
/// `{"cmd": "say "hi" now"}` and `{"cmd": "say "now: 1}` are
/// [`RepairError::Ambiguous`], even when that word already has a colon.
/// A quoted key that already has its colon, as in `{"a": "x" "b": 1}`, is
/// still a missing comma. `{a: "x" b 1}` and `{a: "x" b: 1}` still repair,
/// because a space separates the word from the quote.
pub(crate) fn insert_missing_colons(s: &str) -> Result<String, RepairError> {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len() + 8);
    let mut index = 0;
    let mut stack: Vec<ColonNest> = Vec::new();
    while index < len {
        let ch = chars[index];
        if ch.is_ascii_whitespace() {
            out.push(ch);
            index += 1;
            continue;
        }
        if ch == '"' {
            let keyish = colon_keyish(&stack);
            let after_string = string_value_finished(&stack);
            index = copy_quoted(&chars, index, &mut out);
            if after_string && colon_needed(&chars, index) {
                return Err(RepairError::Ambiguous(
                    "unescaped quote in a string".to_string(),
                ));
            }
            if keyish && colon_needed(&chars, index) {
                out.push(':');
                set_colon_mode(&mut stack, ColonMode::Value);
            } else if !keyish {
                finish_colon_value(&mut stack, true);
            }
            continue;
        }
        if ch == '{' {
            out.push(ch);
            stack.push(ColonNest::Object {
                mode: ColonMode::Key,
                value_was_string: false,
            });
            index += 1;
            continue;
        }
        if ch == '[' {
            out.push(ch);
            stack.push(ColonNest::Array);
            index += 1;
            continue;
        }
        if ch == '}' || ch == ']' {
            out.push(ch);
            stack.pop();
            finish_colon_value(&mut stack, false);
            index += 1;
            continue;
        }
        if ch == ':' {
            out.push(ch);
            set_colon_mode(&mut stack, ColonMode::Value);
            index += 1;
            continue;
        }
        if ch == ',' {
            out.push(ch);
            set_colon_mode(&mut stack, ColonMode::Key);
            index += 1;
            continue;
        }
        if starts_bare_word(ch) || ch == '$' {
            let start = index;
            let end = bare_word_end(&chars, index);
            let keyish = colon_keyish(&stack);
            let after_string = string_value_finished(&stack);
            let glued_quote = start > 0 && chars[start - 1] == '"';
            out.extend(chars[start..end].iter().copied());
            index = end;
            // `{"a": "hello\n"b": 1}` stays unfixable: the quote after
            // the glued word begins `":`, not more of the string.
            let quote_then_colon =
                chars.get(index) == Some(&'"') && chars.get(index + 1) == Some(&':');
            if keyish && after_string && glued_quote && !quote_then_colon {
                return Err(RepairError::Ambiguous(
                    "unescaped quote in a string".to_string(),
                ));
            }
            if keyish && colon_needed(&chars, index) && !after_bare_phrase(&stack, &chars, index) {
                out.push(':');
                set_colon_mode(&mut stack, ColonMode::Value);
            } else if !keyish {
                finish_colon_value(&mut stack, false);
            }
            continue;
        }
        if number_at(&chars, index) {
            let start = index;
            let keyish = colon_keyish(&stack);
            // After a finished value, `1 2 3` is not a key `2`. A number
            // is a key only while a key is expected, as in `{123 1}`.
            let after_value = matches!(
                stack.last(),
                Some(ColonNest::Object {
                    mode: ColonMode::After,
                    ..
                })
            );
            index = copy_number(&chars, index, &mut out);
            let token: String = chars[start..index].iter().collect();
            if keyish && !after_value && plain_integer_key(&token) && colon_needed(&chars, index) {
                out.push(':');
                set_colon_mode(&mut stack, ColonMode::Value);
            } else {
                finish_colon_value(&mut stack, false);
            }
            continue;
        }
        out.push(ch);
        index += 1;
    }
    Ok(out)
}

#[derive(Clone, Copy, PartialEq)]
enum ColonNest {
    Object {
        mode: ColonMode,
        value_was_string: bool,
    },
    Array,
}

#[derive(Clone, Copy, PartialEq)]
enum ColonMode {
    Key,
    Value,
    After,
}

fn colon_keyish(stack: &[ColonNest]) -> bool {
    matches!(
        stack.last(),
        Some(ColonNest::Object {
            mode: ColonMode::Key | ColonMode::After,
            ..
        })
    )
}

fn string_value_finished(stack: &[ColonNest]) -> bool {
    matches!(
        stack.last(),
        Some(ColonNest::Object {
            mode: ColonMode::After,
            value_was_string: true,
        })
    )
}

fn set_colon_mode(stack: &mut [ColonNest], mode: ColonMode) {
    if let Some(ColonNest::Object { mode: slot, .. }) = stack.last_mut() {
        *slot = mode;
    }
}

fn finish_colon_value(stack: &mut [ColonNest], value_was_string: bool) {
    if let Some(ColonNest::Object {
        mode,
        value_was_string: flag,
    }) = stack.last_mut()
        && *mode == ColonMode::Value
    {
        *mode = ColonMode::After;
        *flag = value_was_string;
    }
}

fn plain_integer_key(token: &str) -> bool {
    let bytes = token.as_bytes();
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return false;
    }
    token == "0" || !token.starts_with('0')
}

/// In `After` mode the previous value was already finished. Another bare
/// word is the rest of a phrase (`fix the bug`), not a key (`b` before `2`).
fn after_bare_phrase(stack: &[ColonNest], chars: &[char], index: usize) -> bool {
    if !matches!(
        stack.last(),
        Some(ColonNest::Object {
            mode: ColonMode::After,
            ..
        })
    ) {
        return false;
    }
    let mut next = index;
    while next < chars.len() && chars[next].is_ascii_whitespace() {
        next += 1;
    }
    next < chars.len() && starts_bare_word(chars[next])
}

fn colon_needed(chars: &[char], index: usize) -> bool {
    let mut next = index;
    while next < chars.len() && chars[next].is_ascii_whitespace() {
        next += 1;
    }
    let Some(ch) = chars.get(next).copied() else {
        return false;
    };
    if matches!(ch, ':' | ',' | '}' | ']') {
        return false;
    }
    ch == '"'
        || ch == '{'
        || ch == '['
        || ch == '-'
        || ch == '_'
        || ch.is_ascii_digit()
        || ch.is_alphabetic()
}

/// Wrap bare (unquoted) object keys in double quotes.
///
/// A leading `$` is one key. `-`, `.`, and an apostrophe (`'` or U+2019)
/// continue the word only between parts, matching `bare_word_end`, and
/// only when `:` follows. The key is not inside a string.
pub(crate) fn quote_bare_keys(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        match chars[i] {
            // Skip over double-quoted strings.
            '"' => {
                out.push('"');
                i += 1;
                while i < len && chars[i] != '"' {
                    if chars[i] == '\\' {
                        out.push(chars[i]);
                        i += 1;
                        if i < len {
                            out.push(chars[i]);
                            i += 1;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
                if i < len {
                    out.push('"');
                    i += 1;
                }
            }
            c if c.is_ascii_digit() => {
                let start = i;
                i += 1;
                while i < len && chars[i].is_ascii_digit() {
                    i += 1;
                }
                let token: String = chars[start..i].iter().collect();
                let mut j = i;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }
                let plain = token == "0" || !token.starts_with('0');
                if plain && j < len && chars[j] == ':' {
                    out.push('"');
                    out.push_str(&token);
                    out.push('"');
                } else {
                    out.push_str(&token);
                }
            }
            c if c == '$' || c.is_alphabetic() || c == '_' => {
                // Collect the identifier. `$` is only a leading character,
                // so `$ref` is one key and `a$b` is not.
                let start = i;
                i += 1;
                while i < len && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let mut hyphenated = i;
                loop {
                    if hyphenated + 1 < len
                        && (chars[hyphenated] == '-'
                            || chars[hyphenated] == '.'
                            || is_word_apostrophe(chars[hyphenated]))
                        && (chars[hyphenated + 1].is_alphanumeric() || chars[hyphenated + 1] == '_')
                    {
                        hyphenated += 1;
                        while hyphenated < len
                            && (chars[hyphenated].is_alphanumeric() || chars[hyphenated] == '_')
                        {
                            hyphenated += 1;
                        }
                    } else {
                        break;
                    }
                }
                let mut j = hyphenated;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && chars[j] == ':' {
                    i = hyphenated;
                }
                let ident: String = chars[start..i].iter().collect();

                // Look ahead past optional whitespace for ':'.
                let mut j = i;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }

                if j < len && chars[j] == ':' && !letter_colon_continues_path(&chars, j, &ident) {
                    // It is a bare key -- quote it.
                    out.push('"');
                    out.push_str(&ident);
                    out.push('"');
                } else {
                    // Not a key; emit literal values (true, false, null) and
                    // other identifiers verbatim.
                    out.push_str(&ident);
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

/// Replace Python triple-quoted strings (`"""..."""`) with proper
/// JSON-escaped double-quoted strings. Small models trained on Python
/// emit triple quotes inside JSON tool call arguments.
pub(crate) fn fix_triple_quotes(s: &str) -> String {
    if !s.contains("\"\"\"") {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("\"\"\"") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 3..];
        if let Some(end) = after_open.find("\"\"\"") {
            // Extract the content between triple quotes and JSON-escape it.
            let content = &after_open[..end];
            out.push('"');
            let chars: Vec<char> = content.chars().collect();
            let mut index = 0;
            while index < chars.len() {
                let ch = chars[index];
                if ch == '\\' {
                    if chars.get(index + 1) == Some(&'\\') {
                        out.push_str("\\\\");
                        index += 2;
                        continue;
                    }
                    if matches!(chars.get(index + 1), Some('n' | 't' | 'r' | 'b' | 'f')) {
                        out.push('\\');
                        out.push(chars[index + 1]);
                        index += 2;
                        continue;
                    }
                    out.push_str("\\\\");
                    index += 1;
                    continue;
                }
                match ch {
                    '"' => out.push_str("\\\""),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    '\t' => out.push_str("\\t"),
                    _ => out.push(ch),
                }
                index += 1;
            }
            out.push('"');
            rest = &after_open[end + 3..];
        } else {
            // No closing triple-quote found; emit as-is.
            out.push_str("\"\"\"");
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

/// Replace bare Python `True` / `False` / `None` values with JSON.
///
/// A following `:` means the word is a key, so it is left alone.
pub(crate) fn replace_python_literals(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        match chars[i] {
            '"' => {
                out.push('"');
                i += 1;
                while i < len && chars[i] != '"' {
                    if chars[i] == '\\' {
                        out.push(chars[i]);
                        i += 1;
                        if i < len {
                            out.push(chars[i]);
                            i += 1;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
                if i < len {
                    out.push('"');
                    i += 1;
                }
            }
            c if c.is_ascii_alphabetic() || c == '_' => {
                let start = i;
                while i < len && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect();
                let mut j = i;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }
                let is_key = j < len && chars[j] == ':';
                if !is_key {
                    match ident.as_str() {
                        "True" => {
                            out.push_str("true");
                            continue;
                        }
                        "False" => {
                            out.push_str("false");
                            continue;
                        }
                        "None" => {
                            out.push_str("null");
                            continue;
                        }
                        _ => {}
                    }
                }
                out.push_str(&ident);
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

/// `“` and `”` are JSON quotes. A curly quote inside a straight-quoted
/// string stays. Curly single quotes are left alone.
pub(crate) fn normalize_curly_quotes(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut index = 0;
    while index < len {
        let ch = chars[index];
        if ch != '"' && ch != '\u{201c}' {
            out.push(ch);
            index += 1;
            continue;
        }
        let closer = if ch == '"' { '"' } else { '\u{201d}' };
        out.push('"');
        index += 1;
        while index < len && chars[index] != closer {
            if chars[index] == '\\' && closer == '"' {
                out.push('\\');
                index += 1;
                if index < len {
                    out.push(chars[index]);
                    index += 1;
                }
                continue;
            }
            out.push(chars[index]);
            index += 1;
        }
        if index < len && chars[index] == closer {
            out.push('"');
            index += 1;
        }
    }
    out
}

/// A raw newline, carriage return, or tab inside a double-quoted string
/// is content. Outside a string those bytes are whitespace and stay.
pub(crate) fn escape_controls_in_strings(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut index = 0;
    while index < len {
        if chars[index] != '"' {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        out.push('"');
        index += 1;
        while index < len && chars[index] != '"' {
            if chars[index] == '\\' {
                out.push('\\');
                index += 1;
                if index < len {
                    out.push(chars[index]);
                    index += 1;
                }
                continue;
            }
            match chars[index] {
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                other => out.push(other),
            }
            index += 1;
        }
        if index < len {
            out.push('"');
            index += 1;
        }
    }
    out
}

pub(crate) struct BackslashPass {
    pub text: String,
    pub repairs: Vec<Rewrite>,
}

/// Keep a backslash that a Windows path wrote as a JSON escape.
///
/// `C:\temp` is the six characters `C:\temp`, including when that path
/// sits inside a sentence. `\n` in a string that is not on a drive path
/// stays a newline. A `\\` pair stays one backslash. An escape JSON does
/// not recognize, such as `\U`, stays a backslash. `\'` or a backslash
/// before a curly apostrophe, before a letter, is that apostrophe,
/// including in `O\'Brien` on a drive path. The backslash stays when
/// that path ends on the mark.
pub(crate) fn pass_string_backslashes(raw: &str) -> BackslashPass {
    if !raw.contains('\\') {
        return BackslashPass {
            text: raw.to_string(),
            repairs: Vec::new(),
        };
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len() + 8);
    let mut index = 0;
    let mut kept_path = false;
    let mut kept_invalid = false;
    let mut dropped_apostrophe = false;
    while index < chars.len() {
        if chars[index] != '"' {
            out.push(chars[index]);
            index += 1;
            continue;
        }
        let (end, body) = take_string_body(&chars, index);
        let rewritten = rewrite_string_body(&body);
        let original: String = body.iter().collect();
        if rewritten.text != original {
            if rewritten.kept_path {
                kept_path = true;
            }
            if rewritten.dropped_apostrophe {
                dropped_apostrophe = true;
            }
            if rewritten.kept_invalid || (!rewritten.kept_path && !rewritten.dropped_apostrophe) {
                kept_invalid = true;
            }
        }
        out.push('"');
        out.push_str(&rewritten.text);
        if end < chars.len() && chars[end] == '"' {
            out.push('"');
            index = end + 1;
        } else {
            index = end;
        }
    }
    let mut repairs = Vec::new();
    if kept_path {
        repairs.push(syntax_note("kept windows path backslashes"));
    }
    if dropped_apostrophe {
        repairs.push(syntax_note("dropped an escaped apostrophe"));
    }
    if kept_invalid {
        repairs.push(syntax_note("kept invalid escapes"));
    }
    BackslashPass { text: out, repairs }
}

fn take_string_body(chars: &[char], open: usize) -> (usize, Vec<char>) {
    let mut body = Vec::new();
    let mut index = open + 1;
    // One forward cursor for later unescaped quotes. A later `\"` in this
    // string does not reread characters already scanned.
    let mut later = LaterQuote {
        index: open + 1,
        escaped: false,
        found: None,
    };
    while index < chars.len() {
        if chars[index] == '\\' {
            if index + 1 >= chars.len() {
                body.push('\\');
                return (chars.len(), body);
            }
            if chars[index + 1] == '"' && backslash_quote_closes(chars, &body, index, &mut later) {
                body.push('\\');
                return (index + 1, body);
            }
            body.push('\\');
            body.push(chars[index + 1]);
            index += 2;
            continue;
        }
        if chars[index] == '"' {
            return (index, body);
        }
        body.push(chars[index]);
        index += 1;
    }
    (index, body)
}

/// The farthest index already scanned, and the unescaped quote found there.
struct LaterQuote {
    index: usize,
    escaped: bool,
    found: Option<usize>,
}

impl LaterQuote {
    fn first_after(&mut self, chars: &[char], from: usize) -> Option<usize> {
        if self.found.is_some_and(|found| found >= from) {
            return self.found;
        }
        while self.index < chars.len() {
            let at = self.index;
            let ch = chars[at];
            if self.escaped {
                self.escaped = false;
                self.index += 1;
                continue;
            }
            if ch == '\\' {
                self.escaped = true;
                self.index += 1;
                continue;
            }
            self.index += 1;
            if ch == '"' && at >= from {
                self.found = Some(at);
                return Some(at);
            }
        }
        self.found = None;
        None
    }
}

/// A `\"` at the end of a drive or UNC path is the separator, then the
/// closer. An escaped quote inside the string stays an escaped quote,
/// including when the text after it is `}` or a comma.
fn path_backslash_closes(chars: &[char], body: &[char], backslash: usize) -> bool {
    could_be_path_prefix(body) && quote_ends_the_string(chars, backslash + 2)
}

/// `\"` closes a non-path string when the next non-space character ends it.
/// A colon stays inside the text, so `{\"a\":1}` is not cut at `\":\"`.
/// A comma then a quote closes only when that quote starts a key.
/// `}` or `]` closes when no later unescaped quote starts a key.
fn backslash_quote_closes(
    chars: &[char],
    body: &[char],
    backslash: usize,
    later: &mut LaterQuote,
) -> bool {
    if path_backslash_closes(chars, body, backslash) {
        return true;
    }
    let after = skip_ascii_ws(chars, backslash + 2);
    if after < chars.len() && chars[after] == ':' {
        return false;
    }
    if after >= chars.len() {
        return true;
    }
    match chars[after] {
        ',' => comma_after_escaped_quote_closes(chars, after, later),
        '}' | ']' => brace_after_escaped_quote_closes(chars, after, later),
        _ => false,
    }
}

/// A comma then a bare key closes immediately.
/// A comma then `}` or `]` uses the same later-quote check as a bare brace,
/// so `{"a":"x\",}"}` keeps the brace inside the string.
/// A comma then `"` closes only when that quote is a key.
fn comma_after_escaped_quote_closes(chars: &[char], comma: usize, later: &mut LaterQuote) -> bool {
    let next = skip_ascii_ws(chars, comma + 1);
    if next >= chars.len() {
        return true;
    }
    if matches!(chars[next], '}' | ']') {
        return brace_after_escaped_quote_closes(chars, next, later);
    }
    if chars[next] == '"' {
        return quote_starts_key(chars, next);
    }
    bare_key_at(chars, next)
}

/// Walk only to the first unescaped quote after `}` or `]`.
fn brace_after_escaped_quote_closes(chars: &[char], brace: usize, later: &mut LaterQuote) -> bool {
    match later.first_after(chars, brace + 1) {
        None => true,
        Some(quote) => quote_starts_key(chars, quote),
    }
}

/// `"name"`, `"_n"`, `"content-type"`, `"file.path"`, or `"owner's"`,
/// with optional ASCII spaces, then `:`. A leading `$` is not a key.
fn quote_starts_key(chars: &[char], quote: usize) -> bool {
    if chars.get(quote) != Some(&'"') {
        return false;
    }
    let index = quote + 1;
    let Some(first) = chars.get(index).copied() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    let end = bare_word_end(chars, index);
    if chars.get(end) != Some(&'"') {
        return false;
    }
    let mut after = end + 1;
    while chars.get(after).is_some_and(|ch| ch.is_ascii_whitespace()) {
        after += 1;
    }
    chars.get(after) == Some(&':')
}

fn could_be_path_prefix(body: &[char]) -> bool {
    if body.len() == 2 && body[0].is_ascii_alphabetic() && body[1] == ':' {
        return true;
    }
    if body.len() >= 3
        && body[0].is_ascii_alphabetic()
        && body[1] == ':'
        && (body[2] == '\\' || body[2] == '/')
        && body.iter().copied().all(is_quoted_path_char)
    {
        return true;
    }
    body.len() >= 2
        && body[0] == '\\'
        && body[1] == '\\'
        && body.iter().copied().all(is_quoted_path_char)
}

/// The quote after a path backslash closes the string only when the rest
/// is JSON structure. `\"} more"` and `\", more"` keep the escaped quote.
fn quote_ends_the_string(chars: &[char], index: usize) -> bool {
    let index = skip_ascii_ws(chars, index);
    if index >= chars.len() {
        return true;
    }
    match chars[index] {
        '}' | ']' => {
            let after = skip_ascii_ws(chars, index + 1);
            after >= chars.len() || matches!(chars[after], ',' | '}' | ']' | ':')
        }
        ',' => {
            let after = skip_ascii_ws(chars, index + 1);
            if after >= chars.len() || matches!(chars[after], '}' | ']' | '"') {
                return true;
            }
            if starts_bare_word(chars[after]) {
                let end = bare_word_end(chars, after);
                let colon = skip_ascii_ws(chars, end);
                return colon < chars.len() && chars[colon] == ':';
            }
            false
        }
        ':' => true,
        _ => false,
    }
}

fn skip_ascii_ws(chars: &[char], mut index: usize) -> usize {
    while index < chars.len() && chars[index].is_ascii_whitespace() {
        index += 1;
    }
    index
}

fn str_could_be_path_prefix(body: &str) -> bool {
    let chars: Vec<char> = body.chars().collect();
    could_be_path_prefix(&chars)
}

fn structural_after(chars: &[char], mut index: usize) -> bool {
    while index < chars.len() && chars[index].is_ascii_whitespace() {
        index += 1;
    }
    index >= chars.len() || matches!(chars[index], ',' | '}' | ']' | ':')
}

struct StringBodyRewrite {
    text: String,
    kept_path: bool,
    kept_invalid: bool,
    dropped_apostrophe: bool,
}

fn rewrite_string_body(body: &[char]) -> StringBodyRewrite {
    if is_unc_literal(body) {
        let text = double_every_backslash(body);
        let original: String = body.iter().collect();
        return StringBodyRewrite {
            kept_path: text != original,
            kept_invalid: false,
            dropped_apostrophe: false,
            text,
        };
    }
    let whole_path = is_drive_path_body(body) || is_relative_path_body(body);
    let mask = if whole_path {
        Vec::new()
    } else {
        merge_path_masks(embedded_drive_mask(body), embedded_relative_mask(body))
    };
    let mut out = String::with_capacity(body.len() + 8);
    let mut index = 0;
    let mut kept_path = false;
    let mut kept_invalid = false;
    let mut dropped_apostrophe = false;
    while index < body.len() {
        if body[index] != '\\' {
            out.push(body[index]);
            index += 1;
            continue;
        }
        if index + 1 < body.len() && body[index + 1] == '\\' {
            out.push('\\');
            out.push('\\');
            index += 2;
            continue;
        }
        let marked = whole_path || mask.get(index).copied().unwrap_or(false);
        let in_path = marked && !short_escape_stays_escape(body, index);
        // `C:\u0065` is a directory name. `\u0041` outside a path stays
        // the character A.
        if is_unicode_escape(body, index) && !in_path {
            out.extend(body[index..index + 6].iter().copied());
            index += 6;
            continue;
        }
        if matches!(body.get(index + 1), Some('"' | '/')) {
            out.push('\\');
            out.push(body[index + 1]);
            index += 2;
            continue;
        }
        if !in_path && is_short_escape(body, index) {
            out.push('\\');
            out.push(body[index + 1]);
            index += 2;
            continue;
        }
        // `\'` or a backslash before a curly apostrophe is the name, as
        // in O'Brien. A path that ends on that mark still keeps the separator.
        if let Some(mark) = body.get(index + 1).copied()
            && is_word_apostrophe(mark)
        {
            let name_continues = body
                .get(index + 2)
                .is_some_and(|ch| ch.is_alphanumeric() || *ch == '_');
            if !in_path || name_continues {
                out.push(mark);
                dropped_apostrophe = true;
                index += 2;
                continue;
            }
        }
        out.push('\\');
        out.push('\\');
        if in_path {
            kept_path = true;
        } else {
            kept_invalid = true;
        }
        index += 1;
    }
    StringBodyRewrite {
        text: out,
        kept_path,
        kept_invalid,
        dropped_apostrophe,
    }
}

fn double_every_backslash(body: &[char]) -> String {
    let mut out = String::with_capacity(body.len() * 2);
    for ch in body {
        if *ch == '\\' {
            out.push_str("\\\\");
        } else {
            out.push(*ch);
        }
    }
    out
}

fn is_drive_path_body(body: &[char]) -> bool {
    if body.len() < 3
        || !body[0].is_ascii_alphabetic()
        || body[1] != ':'
        || (body[2] != '\\' && body[2] != '/')
        || !body.iter().copied().all(is_quoted_path_char)
    {
        return false;
    }
    // Same remainder rule as an unquoted drive: a later `.`, `\`, or `/`
    // is a path even when the letter after `\n` is uppercase.
    if body[2] == '\\' && is_short_escape(body, 2) && !unquoted_short_escape_is_path(body, 2) {
        return false;
    }
    true
}

/// `C:\new`, `C:\n\file`, and `C:\n^otes.txt` continue.
/// `Q:\nWhat`, `Q:\n\nWhat`, and `a:\b` do not. An uppercase letter is a
/// one-letter label, not a file name.
fn short_escape_continues_path(body: &[char], slash: usize) -> bool {
    let mut at = slash;
    loop {
        match body.get(at + 2) {
            Some('\\') => {
                let next = at + 2;
                if !is_short_escape(body, next) {
                    return body
                        .get(next + 1)
                        .is_some_and(|ch| is_quoted_path_char(*ch));
                }
                at = next;
            }
            Some(ch) if root_escape_continues(*ch) => return true,
            _ => return false,
        }
    }
}

/// A file-name character after a root `\n`. An uppercase letter stays a label.
/// A dash, as in `Plan B:\n- step`, stays a newline.
fn root_escape_continues(ch: char) -> bool {
    ch.is_ascii_lowercase()
        || ch.is_ascii_digit()
        || matches!(ch, '.' | '_' | '^' | '{' | '#' | '[')
}

/// A drive path that starts after other text. `C:\\` is already escaped
/// and is not a start. The run stops at the first character a path
/// cannot contain.
fn embedded_drive_mask(body: &[char]) -> Vec<bool> {
    let mut mask = vec![false; body.len()];
    let mut index = 0;
    while index < body.len() {
        if let Some(end) = lone_drive_path_end(body, index) {
            for slot in &mut mask[index..end] {
                *slot = true;
            }
            index = end;
            continue;
        }
        index += 1;
    }
    mask
}

fn lone_drive_path_end(body: &[char], index: usize) -> Option<usize> {
    if preceded_by_ident(body, index) {
        return None;
    }
    let letter = body.get(index).copied()?;
    if !letter.is_ascii_alphabetic() || body.get(index + 1) != Some(&':') {
        return None;
    }
    // A forward slash is already one character. Only a single
    // backslash can be a JSON escape that still belongs to the path.
    if body.get(index + 2) != Some(&'\\') || body.get(index + 3) == Some(&'\\') {
        return None;
    }
    // `\n` after `Q:` is a newline, including `\n\n`. A later `.`, `\`, or
    // `/` is still a path, as in `C:\nWork\file.txt`.
    if is_short_escape(body, index + 2) && !unquoted_short_escape_is_path(body, index + 2) {
        return None;
    }
    let mut end = index + 3;
    while end < body.len() && is_quoted_path_char(body[end]) {
        end += 1;
    }
    Some(end)
}

/// `\\server\share` as the model wrote it, with a backslash that is not
/// already a `\\` pair. A fully escaped UNC string is left alone.
fn is_unc_literal(body: &[char]) -> bool {
    if body.len() < 4 || body[0] != '\\' || body[1] != '\\' {
        return false;
    }
    if !body.iter().copied().all(is_quoted_path_char) {
        return false;
    }
    let mut index = 0;
    let mut lone = false;
    while index < body.len() {
        if body[index] != '\\' {
            index += 1;
            continue;
        }
        if index + 1 < body.len() && body[index + 1] == '\\' {
            index += 2;
            continue;
        }
        lone = true;
        index += 1;
    }
    lone
}

fn is_unicode_escape(body: &[char], index: usize) -> bool {
    body.get(index) == Some(&'\\')
        && body.get(index + 1) == Some(&'u')
        && (2..6).all(|offset| {
            body.get(index + offset)
                .is_some_and(|ch| ch.is_ascii_hexdigit())
        })
}

fn is_short_escape(body: &[char], index: usize) -> bool {
    matches!(body.get(index + 1), Some('b' | 'f' | 'n' | 'r' | 't'))
}

/// A short escape stays an escape even when the rest of the body is a path.
/// `\n` before `C:\` or `http://` is a newline. `\n` after `.txt` is a
/// newline when the next word has no `.`, `\`, or `/`.
fn short_escape_stays_escape(body: &[char], index: usize) -> bool {
    if !is_short_escape(body, index) {
        return false;
    }
    let after = index + 2;
    if drive_shaped_at(body, after) || scheme_shaped_at(body, after) {
        return true;
    }
    if !has_extension_after_slash(&body[..index]) {
        return false;
    }
    let word = word_after_escape(body, after);
    word.is_empty() || !word.iter().any(|ch| matches!(ch, '.' | '\\' | '/'))
}

fn drive_shaped_at(body: &[char], index: usize) -> bool {
    let Some(letter) = body.get(index).copied() else {
        return false;
    };
    if !letter.is_ascii_alphabetic() || body.get(index + 1) != Some(&':') {
        return false;
    }
    let sep = index + 2;
    if body.get(sep) == Some(&'/') {
        return true;
    }
    if body.get(sep) != Some(&'\\') || body.get(sep + 1) == Some(&'\\') {
        return false;
    }
    // `A:\nIt is.` is a label. A period in the sentence is not a path.
    // `C:\temp` continues, and so does `C:\n\file`.
    if is_short_escape(body, sep)
        && !short_escape_continues_path(body, sep)
        && !remainder_after_escape_chain(body, sep)
            .iter()
            .any(|ch| matches!(ch, '\\' | '/'))
    {
        return false;
    }
    true
}

fn scheme_shaped_at(body: &[char], index: usize) -> bool {
    let mut end = index;
    while end < body.len() && body[end].is_ascii_alphabetic() {
        end += 1;
    }
    end - index >= 2
        && body.get(end) == Some(&':')
        && body.get(end + 1) == Some(&'/')
        && body.get(end + 2) == Some(&'/')
}

fn word_after_escape(body: &[char], start: usize) -> &[char] {
    let mut end = start;
    while end < body.len()
        && !body[end].is_whitespace()
        && !matches!(body[end], ',' | '}' | ']' | '"')
    {
        end += 1;
    }
    &body[start..end]
}

fn is_quoted_path_char(ch: char) -> bool {
    ch.is_alphanumeric()
        || matches!(
            ch,
            ' ' | '\\'
                | '/'
                | ':'
                | '.'
                | '-'
                | '_'
                | '~'
                | '$'
                | '('
                | ')'
                | '+'
                | '='
                | '&'
                | '@'
                | '#'
                | '%'
                | '\''
                | '\u{2019}'
                | ','
                | ';'
                | '!'
                | '?'
                | '*'
                | '['
                | ']'
                | '{'
                | '}'
                | '^'
                | '<'
                | '>'
                | '`'
                | '|'
                | '\u{2013}'
                | '\u{2014}'
                | '\u{00B7}'
                | '\u{2026}'
                | '\u{20AC}'
                | '\u{00A5}'
                | '\u{3000}'
        )
}

/// Quote a drive path, a relative Windows path, or a `scheme://` URL used as one value.
///
/// `C:` followed by `/` or `\` is not a new key. `{a: 1}` stays a key
/// and a number. A space ends the path when the next word is a key.
pub(crate) fn quote_unquoted_paths(s: &str) -> String {
    // `//server/share` has neither `:` nor `\`, and it is still a path
    // when it follows `[`.
    if !s.contains(':') && !s.contains('\\') && !s.contains("//") {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len() + 8);
    let mut index = 0;
    // The previous non-space token. Walking back over a long space run
    // on every character made a padded tool call quadratic.
    let mut prev_sig: Option<char> = None;
    while index < chars.len() {
        if chars[index] == '"' {
            let next = copy_quoted(&chars, index, &mut out);
            prev_sig = sig_before(&chars, next);
            index = next;
            continue;
        }
        // The quote emitted here is the previous token. The source still
        // ends on the last letter of the path, which is not a separator.
        // A drive `drive_path_end` refused is still one value: `Q:\nWhat`
        // keeps the JSON escape instead of a doubled backslash.
        if prev_sig.is_some_and(opens_unquoted_path) {
            if let Some(end) = unquoted_path_end(&chars, index) {
                push_json_string(&mut out, &chars[index..end]);
                prev_sig = Some('"');
                index = end;
                continue;
            }
            if let Some(end) = label_escape_end(&chars, index) {
                push_label_escape_string(&mut out, &chars[index..end]);
                prev_sig = Some('"');
                index = end;
                continue;
            }
            // `dir C:\Windows` and `see https://example.com` are one value.
            // A word with no drive and no `scheme://` is left for later.
            if let Some(end) = embedded_colon_value_end(&chars, index) {
                push_json_string(&mut out, &chars[index..end]);
                prev_sig = Some('"');
                index = end;
                continue;
            }
        }
        let ch = chars[index];
        out.push(ch);
        if !ch.is_ascii_whitespace() {
            prev_sig = Some(ch);
        }
        index += 1;
    }
    out
}

fn unquoted_path_end(chars: &[char], index: usize) -> Option<usize> {
    let end = drive_path_end(chars, index)
        .or_else(|| unc_path_end(chars, index))
        .or_else(|| url_path_end(chars, index))
        .or_else(|| relative_unquoted_end(chars, index))
        .or_else(|| forward_unc_end(chars, index))?;
    (end > index).then_some(end)
}

fn drive_path_end(chars: &[char], index: usize) -> Option<usize> {
    if preceded_by_ident(chars, index) {
        return None;
    }
    let letter = chars.get(index).copied()?;
    if !letter.is_ascii_alphabetic() || chars.get(index + 1) != Some(&':') {
        return None;
    }
    let sep = chars.get(index + 2).copied()?;
    if sep != '/' && sep != '\\' {
        return None;
    }
    // A `/` is not a JSON escape. `\n`, `\b`, `\f`, `\r`, and `\t` do not
    // start a path unless the name continues or the remainder still has
    // `.`, `\`, or `/`. `C:\nWhat.txt` stays a path. `Q:\nWhat` does not.
    if sep == '\\'
        && is_short_escape(chars, index + 2)
        && !unquoted_short_escape_is_path(chars, index + 2)
    {
        return None;
    }
    Some(consume_unquoted_path(chars, index))
}

/// `short_escape_continues_path` wins when it is true. A later `.`, `\`,
/// or `/` in the same token is a path too, so `C:\nWhat.txt` stays one.
fn unquoted_short_escape_is_path(chars: &[char], slash: usize) -> bool {
    if short_escape_continues_path(chars, slash) {
        return true;
    }
    let rest = remainder_after_escape_chain(chars, slash);
    rest.iter().any(|ch| matches!(ch, '.' | '\\' | '/'))
}

/// Characters after a run of `\b`, `\f`, `\n`, `\r`, and `\t`, through
/// the end of that unquoted path token. A space stays inside the token,
/// as in `C:\b #2.txt`. The next key does not: the path scan stops there.
fn remainder_after_escape_chain(chars: &[char], slash: usize) -> &[char] {
    let mut at = slash;
    let start = loop {
        let after = at + 2;
        if chars.get(after) == Some(&'\\') && is_short_escape(chars, after) {
            at = after;
            continue;
        }
        break after;
    };
    let drive = slash.saturating_sub(2);
    let end = consume_unquoted_path(chars, drive).min(chars.len());
    if start >= end {
        return &[];
    }
    &chars[start..end]
}

/// The drive token `drive_path_end` refused. `Q:\nWhat` and `a:\b`.
/// The end is the same span a path would have used, so `}` still closes
/// the object when the token has no `{`.
fn label_escape_end(chars: &[char], index: usize) -> Option<usize> {
    if preceded_by_ident(chars, index) {
        return None;
    }
    let letter = chars.get(index).copied()?;
    if !letter.is_ascii_alphabetic() || chars.get(index + 1) != Some(&':') {
        return None;
    }
    if chars.get(index + 2) != Some(&'\\') || !is_short_escape(chars, index + 2) {
        return None;
    }
    if unquoted_short_escape_is_path(chars, index + 2) {
        return None;
    }
    let end = consume_unquoted_path(chars, index);
    (end > index).then_some(end)
}

/// Third character of `\\server`, `\\?\`, and `\\.\`.
fn is_unc_prefix_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '?' || ch == '.'
}

fn unc_path_end(chars: &[char], index: usize) -> Option<usize> {
    if chars.get(index) != Some(&'\\') || chars.get(index + 1) != Some(&'\\') {
        return None;
    }
    if !chars
        .get(index + 2)
        .is_some_and(|ch| is_unc_prefix_char(*ch))
    {
        return None;
    }
    Some(consume_unquoted_path(chars, index))
}

/// `//server/...` and `//?/C:/...` in value position. A later `/` is
/// required, so `{a://note}` stays a comment. `{a: // note}` does not start.
fn forward_unc_end(chars: &[char], index: usize) -> Option<usize> {
    if chars.get(index) != Some(&'/') || chars.get(index + 1) != Some(&'/') {
        return None;
    }
    let third = chars.get(index + 2).copied()?;
    if !is_unc_prefix_char(third) {
        return None;
    }
    if !path_value_position(chars, index) {
        return None;
    }
    let end = consume_unquoted_path(chars, index);
    let body = chars.get(index + 2..end)?;
    if !body.contains(&'/') {
        return None;
    }
    Some(end)
}

fn url_path_end(chars: &[char], index: usize) -> Option<usize> {
    if preceded_by_ident(chars, index) {
        return None;
    }
    if !chars.get(index).is_some_and(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    let mut end = index + 1;
    while end < chars.len() && chars[end].is_ascii_alphabetic() {
        end += 1;
    }
    if end - index < 2 {
        return None;
    }
    if chars.get(end) != Some(&':')
        || chars.get(end + 1) != Some(&'/')
        || chars.get(end + 2) != Some(&'/')
    {
        return None;
    }
    Some(consume_url(chars, index))
}

fn preceded_by_ident(chars: &[char], index: usize) -> bool {
    index > 0 && (chars[index - 1].is_ascii_alphanumeric() || chars[index - 1] == '_')
}

/// One ASCII letter, then `:`, then `\` or `/`. That colon is a drive,
/// not a bare key.
fn letter_colon_continues_path(chars: &[char], colon: usize, ident: &str) -> bool {
    let mut letters = ident.chars();
    let Some(first) = letters.next() else {
        return false;
    };
    if letters.next().is_some() || !first.is_ascii_alphabetic() {
        return false;
    }
    matches!(chars.get(colon + 1), Some('\\' | '/'))
}

/// A bare word followed by a drive or a `scheme://` URL, still inside
/// the same value. The span runs from `start` through that path.
/// `{command: echo hi}` has neither, so this returns `None`.
fn embedded_colon_value_end(chars: &[char], start: usize) -> Option<usize> {
    if start >= chars.len() || !starts_bare_word(chars[start]) {
        return None;
    }
    let mut index = start;
    let mut brace = 0i32;
    let mut bracket = 0i32;
    let mut quote: Option<char> = None;
    while index < chars.len() {
        let ch = chars[index];
        if let Some(mark) = quote {
            if mark == '"' && ch == '\\' {
                index = (index + 2).min(chars.len());
                continue;
            }
            if ch == mark {
                quote = None;
            }
            index += 1;
            continue;
        }
        if (ch == '"' || ch == '\'') && quote_delimiter(chars, index) {
            quote = Some(ch);
            index += 1;
            continue;
        }
        if brace == 0 && bracket == 0 {
            if ch == '}' || ch == ']' {
                return None;
            }
            if ch == ',' && following_token_is_key(chars, index + 1) {
                return None;
            }
            if starts_bare_word(ch) {
                if let Some(end) =
                    drive_path_end(chars, index).or_else(|| url_path_end(chars, index))
                {
                    return Some(end);
                }
                if index != start && bare_key_at(chars, index) {
                    return None;
                }
            }
        }
        match ch {
            '{' => brace += 1,
            '}' => brace -= 1,
            '[' => bracket += 1,
            ']' => bracket -= 1,
            _ => {}
        }
        if brace < 0 || bracket < 0 {
            return None;
        }
        index += 1;
    }
    None
}

fn quote_delimiter(chars: &[char], index: usize) -> bool {
    index == 0 || chars[index - 1].is_ascii_whitespace() || opens_unquoted_path(chars[index - 1])
}

fn bare_key_at(chars: &[char], index: usize) -> bool {
    if index >= chars.len() || !starts_bare_word(chars[index]) {
        return false;
    }
    if drive_path_end(chars, index).is_some() || url_path_end(chars, index).is_some() {
        return false;
    }
    let end = bare_word_end(chars, index);
    let mut next = end;
    while next < chars.len() && chars[next].is_ascii_whitespace() {
        next += 1;
    }
    next < chars.len() && chars[next] == ':'
}

fn following_token_is_key(chars: &[char], mut index: usize) -> bool {
    while index < chars.len() && chars[index].is_ascii_whitespace() {
        index += 1;
    }
    index < chars.len() && bare_key_at(chars, index)
}

fn consume_unquoted_path(chars: &[char], start: usize) -> usize {
    let mut index = start;
    let mut brackets = 0usize;
    let mut brace_at: Vec<usize> = Vec::new();
    loop {
        while index < chars.len()
            && (is_unquoted_path_char(chars[index])
                || (index > start
                    && chars[index].is_whitespace()
                    && !chars[index].is_ascii_whitespace()))
        {
            if chars[index] == '[' {
                brackets += 1;
            }
            index += 1;
        }
        // `a[1].txt` keeps the closer. A `]` with no open bracket still
        // ends an array.
        if index < chars.len() && chars[index] == ']' && brackets > 0 {
            brackets -= 1;
            index += 1;
            continue;
        }
        // `{notes}` and `{ABCDEF}` stay in the path. A `}` with no open
        // brace still ends the object. `{` is not a path character, so a
        // value that starts with `{` is still a nested object.
        if index < chars.len() && chars[index] == '{' {
            brace_at.push(index);
            index += 1;
            continue;
        }
        // `{notes}.txt` keeps the brace pair. `a{file.txt}` at the end of
        // the object gives that `}` back. `\{notes}` at the end stays a pair.
        if index < chars.len()
            && chars[index] == '}'
            && let Some(open) = brace_at.last().copied()
            && path_brace_owns_closer(chars, open, index)
        {
            brace_at.pop();
            index += 1;
            continue;
        }
        // `a;b.txt` keeps the semicolon. `C:\a.txt;` before `}` does not,
        // so a trailing `;` after the object still drops.
        if index < chars.len() && chars[index] == ';' && semicolon_continues_path(chars, index) {
            index += 1;
            continue;
        }
        // `a,b.txt` and `Report, final.txt` have no extension yet, so the
        // comma is part of the name. `a.txt, hello` already has one, and
        // the comma still separates the next value.
        if index < chars.len()
            && chars[index] == ','
            && let Some(next) = comma_continues_path(chars, start, index)
        {
            index = next;
            continue;
        }
        if index < chars.len() && chars[index].is_whitespace() {
            let mut next = index + 1;
            while next < chars.len() && chars[next].is_whitespace() {
                next += 1;
            }
            if unquoted_path_continues(chars, next) {
                index = next;
                continue;
            }
        }
        break;
    }
    index
}

fn segment_has_extension(chars: &[char], start: usize, end: usize) -> bool {
    let mut seg = start;
    let mut index = start;
    while index < end {
        if chars[index] == '\\' || chars[index] == '/' {
            seg = index + 1;
        }
        index += 1;
    }
    let mut saw_dot = false;
    for ch in &chars[seg..end] {
        if *ch == '.' {
            saw_dot = true;
        } else if saw_dot && ch.is_alphanumeric() {
            return true;
        } else if saw_dot {
            saw_dot = false;
        }
    }
    false
}

/// End of the filename after this comma, when the comma is not a JSON
/// separator. One walk covers `a,b,c.txt`. `None` leaves the comma in place.
fn comma_continues_path(chars: &[char], path_start: usize, mut comma: usize) -> Option<usize> {
    if segment_has_extension(chars, path_start, comma) {
        return None;
    }
    loop {
        let mut next = comma + 1;
        while next < chars.len() && chars[next].is_whitespace() {
            next += 1;
        }
        if next >= chars.len() || chars[next].is_ascii_digit() {
            return None;
        }
        if chars.get(next) == Some(&'\\') && chars.get(next + 1) == Some(&'\\') {
            return None;
        }
        if starts_bare_word(chars[next]) {
            let word_end = bare_word_end(chars, next);
            let mut after = word_end;
            while after < chars.len() && chars[after].is_ascii_whitespace() {
                after += 1;
            }
            if after < chars.len() && chars[after] == ':' {
                return None;
            }
        }
        let mut end = next;
        while end < chars.len() && is_unquoted_path_char(chars[end]) {
            end += 1;
        }
        if chars[next..end].contains(&'.') {
            return Some(end);
        }
        // `a,b,c.txt`: `b` has no dot. Keep looking for a later dotted name.
        if end < chars.len() && chars[end] == ',' {
            comma = end;
            continue;
        }
        return None;
    }
}

fn semicolon_continues_path(chars: &[char], semi: usize) -> bool {
    let Some(next) = chars.get(semi + 1).copied() else {
        return false;
    };
    if !is_unquoted_path_char(next) {
        return false;
    }
    // `a;C:\b` is the next path. `a;b.txt` is one filename.
    if next.is_ascii_alphabetic()
        && chars.get(semi + 2) == Some(&':')
        && matches!(chars.get(semi + 3), Some('\\' | '/'))
    {
        return false;
    }
    true
}

fn unquoted_path_continues(chars: &[char], index: usize) -> bool {
    if index >= chars.len() || !is_unquoted_path_char(chars[index]) {
        return false;
    }
    // `\\server\share`, `\\?\`, and `\\.\` after a space are the next path,
    // not more of this one. A drive letter is already refused below,
    // because `C:` looks like a key.
    if chars.get(index) == Some(&'\\')
        && chars.get(index + 1) == Some(&'\\')
        && chars
            .get(index + 2)
            .is_some_and(|ch| is_unc_prefix_char(*ch))
    {
        return false;
    }
    if starts_bare_word(chars[index]) {
        let end = bare_word_end(chars, index);
        let mut next = end;
        while next < chars.len() && chars[next].is_ascii_whitespace() {
            next += 1;
        }
        if next < chars.len() && chars[next] == ':' {
            return false;
        }
    }
    true
}

fn consume_url(chars: &[char], start: usize) -> usize {
    let mut index = start;
    while index < chars.len() && is_url_char(chars[index]) {
        index += 1;
    }
    index
}

/// End of the drive, UNC, or `scheme://` token that contains `index`.
/// `{n: 0x10}` is not a path. `C:\dir\0x10` and `http://host/0x10` are.
fn path_token_end_from(chars: &[char], index: usize) -> Option<usize> {
    if index >= chars.len() {
        return None;
    }
    let mut start = index;
    while start > 0 && is_unquoted_path_char(chars[start - 1]) {
        start -= 1;
    }
    let end = drive_path_end(chars, start)
        .or_else(|| unc_path_end(chars, start))
        .or_else(|| url_path_end(chars, start))
        .or_else(|| relative_unquoted_end(chars, start))
        .or_else(|| forward_unc_end(chars, start))?;
    (end > index).then_some(end)
}

fn is_unquoted_path_char(ch: char) -> bool {
    ch.is_alphanumeric()
        || matches!(
            ch,
            '\\' | '/'
                | ':'
                | '.'
                | '-'
                | '_'
                | '~'
                | '$'
                | '('
                | ')'
                | '+'
                | '='
                | '&'
                | '@'
                | '#'
                | '%'
                | '\''
                | '\u{2019}'
                | '!'
                | '?'
                | '*'
                | '['
                | '^'
                | '<'
                | '>'
                | '`'
                | '|'
                | '\u{2013}'
                | '\u{2014}'
                | '\u{00B7}'
                | '\u{2026}'
                | '\u{20AC}'
                | '\u{00A5}'
                | '\u{3000}'
        )
}

fn merge_path_masks(mut left: Vec<bool>, right: Vec<bool>) -> Vec<bool> {
    if left.len() < right.len() {
        left.resize(right.len(), false);
    }
    for (slot, bit) in left.iter_mut().zip(right) {
        *slot |= bit;
    }
    left
}

fn is_relative_path_body(body: &[char]) -> bool {
    relative_quoted_end(body, 0) == Some(body.len())
}

/// A decoded string whose controls stand in for a JSON escape.
/// Each control is written back as that escape (`\n`, `\t`, `\r`, `\b`,
/// `\f`) first, so the drive rule still sees the letter. A bare `X:` prefix
/// is not a drive. The text is a path only when it is then a drive path, a
/// real UNC path, or a relative path.
pub(crate) fn path_controls_are_separators(text: &str) -> bool {
    let expanded = expand_controls_to_escapes(text);
    expanded_drive_is_path(&expanded)
        || expanded_unc_is_path(&expanded)
        || is_relative_path_body(&expanded)
}

fn expand_controls_to_escapes(text: &str) -> Vec<char> {
    let mut out = Vec::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\n' => out.extend(['\\', 'n']),
            '\r' => out.extend(['\\', 'r']),
            '\t' => out.extend(['\\', 't']),
            '\u{0008}' => out.extend(['\\', 'b']),
            '\u{000c}' => out.extend(['\\', 'f']),
            other => out.push(other),
        }
    }
    out
}

/// `C:\nWhat.txt` is a drive. `Q:\nWhat` and `C: hello` are not.
fn expanded_drive_is_path(body: &[char]) -> bool {
    if body.len() < 3
        || !body[0].is_ascii_alphabetic()
        || body[1] != ':'
        || (body[2] != '\\' && body[2] != '/')
    {
        return false;
    }
    if body[2] == '\\' && is_short_escape(body, 2) {
        return unquoted_short_escape_is_path(body, 2);
    }
    true
}

/// `\\server\share`, `\\?\`, and `\\.\`. Two backslashes alone are not.
fn expanded_unc_is_path(body: &[char]) -> bool {
    body.len() >= 3 && body[0] == '\\' && body[1] == '\\' && is_unc_prefix_char(body[2])
}

fn embedded_relative_mask(body: &[char]) -> Vec<bool> {
    let mut mask = vec![false; body.len()];
    let mut index = 0;
    while index < body.len() {
        if let Some(end) = relative_quoted_end(body, index) {
            for slot in &mut mask[index..end] {
                *slot = true;
            }
            index = end;
            continue;
        }
        index += 1;
    }
    mask
}

/// `src\notes.txt`, `.\notes.txt`, `..\temp\a.txt`, and `\notes.txt`.
/// A drive letter and a UNC prefix are not relative. A one-letter label
/// such as `Q:\nWhat` is not either.
fn relative_quoted_end(body: &[char], index: usize) -> Option<usize> {
    if index > 0 && !body[index - 1].is_whitespace() {
        return None;
    }
    relative_span_end(body, index, true)
}

fn relative_unquoted_end(chars: &[char], index: usize) -> Option<usize> {
    if preceded_by_ident(chars, index) {
        return None;
    }
    let end = relative_span_end(chars, index, false)?;
    Some(consume_unquoted_path(chars, index).max(end))
}

fn relative_span_end(body: &[char], index: usize, quoted: bool) -> Option<usize> {
    let first = body.get(index).copied()?;
    // `[C:\a.txt]` is an array. The bracket is not the start of the path.
    if !(first.is_ascii_alphanumeric() || first == '.' || first == '\\' || first == '_') {
        return None;
    }
    if drive_shaped(body, index) || unc_shaped(body, index) {
        return None;
    }
    let mut end = index;
    while end < body.len() && relative_span_char(body[end], quoted) {
        end += 1;
    }
    let span = body.get(index..end)?;
    if span.is_empty() || !span.contains(&'\\') {
        return None;
    }
    // `src\new file.txt` stops at the space before the extension is visible.
    // Once a backslash is in the token, spaces, commas, and braces belong
    // to the path. The dot-prefix or extension is judged on that full span.
    let end = consume_unquoted_path(body, index).max(end);
    let span = body.get(index..end)?;
    // `.\notes` and `src\notes.txt` are paths. A leading `\u0041` is an
    // escape, not a file name. `\notes.txt` still has an extension.
    if dot_relative_prefix(body, index) || has_extension_after_slash(span) {
        Some(end)
    } else {
        None
    }
}

fn relative_span_char(ch: char, quoted: bool) -> bool {
    if ch.is_whitespace() {
        return false;
    }
    if quoted {
        is_quoted_path_char(ch)
    } else {
        is_unquoted_path_char(ch)
    }
}

fn drive_shaped(body: &[char], index: usize) -> bool {
    body.get(index).is_some_and(|ch| ch.is_ascii_alphabetic())
        && body.get(index + 1) == Some(&':')
        && matches!(body.get(index + 2), Some('\\' | '/'))
}

fn unc_shaped(body: &[char], index: usize) -> bool {
    body.get(index) == Some(&'\\') && body.get(index + 1) == Some(&'\\')
}

fn dot_relative_prefix(body: &[char], index: usize) -> bool {
    body.get(index) == Some(&'.')
        && (body.get(index + 1) == Some(&'\\')
            || (body.get(index + 1) == Some(&'.') && body.get(index + 2) == Some(&'\\')))
}

fn has_extension_after_slash(span: &[char]) -> bool {
    let mut saw_slash = false;
    let mut saw_dot = false;
    for ch in span {
        if *ch == '\\' || *ch == '/' {
            saw_slash = true;
            saw_dot = false;
            continue;
        }
        if !saw_slash {
            continue;
        }
        if *ch == '.' {
            saw_dot = true;
            continue;
        }
        if saw_dot && ch.is_ascii_alphanumeric() {
            return true;
        }
        if saw_dot {
            saw_dot = false;
        }
    }
    false
}

/// The `}` belongs to `{notes}` when the file name continues, or when a
/// later `}` still closes the object. `\{notes}` at the end of the input
/// is that pair. `a{file.txt}` gives the final `}` back to the object.
fn path_brace_owns_closer(chars: &[char], open: usize, close: usize) -> bool {
    let mut next = close + 1;
    while next < chars.len() && chars[next].is_ascii_whitespace() {
        next += 1;
    }
    if next < chars.len() && is_unquoted_path_char(chars[next]) {
        return true;
    }
    if chars[next..].contains(&'}') {
        return true;
    }
    let after_sep = open > 0 && matches!(chars[open - 1], '\\' | '/');
    after_sep && !chars[open + 1..close].contains(&'.')
}

/// One left-to-right pass. Asking again at every non-ASCII space walked
/// the same prefix and made a padded tool call take seconds.
fn unquoted_path_mask(chars: &[char]) -> Vec<bool> {
    let mut mask = vec![false; chars.len()];
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '"' {
            index = skip_quoted(chars, index);
            continue;
        }
        if let Some(end) = unquoted_path_end(chars, index) {
            for slot in &mut mask[index..end] {
                *slot = true;
            }
            index = end;
            continue;
        }
        index += 1;
    }
    mask
}

fn skip_quoted(chars: &[char], start: usize) -> usize {
    let mut index = start + 1;
    while index < chars.len() {
        let ch = chars[index];
        index += 1;
        if ch == '\\' {
            if index < chars.len() {
                index += 1;
            }
            continue;
        }
        if ch == '"' {
            break;
        }
    }
    index
}

fn is_url_char(ch: char) -> bool {
    is_unquoted_path_char(ch) || ch == '?'
}

fn opens_unquoted_path(ch: char) -> bool {
    matches!(ch, ':' | '[' | ',' | '=' | '"')
}

fn path_value_position(chars: &[char], index: usize) -> bool {
    sig_before(chars, index).is_some_and(opens_unquoted_path) || follows_finished_path(chars, index)
}

/// `[C:\a.txt C://b]` is two paths. The second drive is not after `:`,
/// `[`, `,`, or `=`. It follows the first path, with only whitespace
/// between them.
fn follows_finished_path(chars: &[char], index: usize) -> bool {
    let mut prev = index;
    while prev > 0 && chars[prev - 1].is_ascii_whitespace() {
        prev -= 1;
    }
    if prev == 0 || prev == index {
        return false;
    }
    let mut cursor = 0;
    while cursor < prev {
        if opens_unquoted_path(chars[cursor]) {
            let mut value = cursor + 1;
            while value < chars.len() && chars[value].is_ascii_whitespace() {
                value += 1;
            }
            if let Some(end) = unquoted_path_end(chars, value)
                && path_ends_at(chars, end, prev)
            {
                return true;
            }
        }
        cursor += 1;
    }
    false
}

fn path_after(chars: &[char], end: usize) -> Option<usize> {
    let mut next = end;
    while next < chars.len() && chars[next].is_ascii_whitespace() {
        next += 1;
    }
    if next == end {
        return None;
    }
    let next_end = unquoted_path_end(chars, next)?;
    (next_end > end).then_some(next_end)
}

fn path_ends_at(chars: &[char], mut end: usize, target: usize) -> bool {
    loop {
        if end == target {
            return true;
        }
        if end > target {
            return false;
        }
        let Some(next_end) = path_after(chars, end) else {
            return false;
        };
        end = next_end;
    }
}

fn sig_before(chars: &[char], index: usize) -> Option<char> {
    let mut prev = index;
    while prev > 0 {
        prev -= 1;
        if !chars[prev].is_ascii_whitespace() {
            return Some(chars[prev]);
        }
    }
    None
}

fn push_json_string(out: &mut String, chars: &[char]) {
    out.push('"');
    for ch in chars {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(*other),
        }
    }
    out.push('"');
}

/// Quote a label whose backslash is a JSON escape. `\n` stays `\n`.
/// Any other backslash is still doubled.
fn push_label_escape_string(out: &mut String, chars: &[char]) {
    out.push('"');
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '\\' && is_short_escape(chars, index) {
            out.push('\\');
            out.push(chars[index + 1]);
            index += 2;
            continue;
        }
        match chars[index] {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            other => out.push(other),
        }
        index += 1;
    }
    out.push('"');
}

/// Unicode whitespace outside a string becomes an ASCII space.
/// A no-break space inside a string stays.
pub(crate) fn normalize_unicode_space(s: &str) -> String {
    if !s
        .chars()
        .any(|ch| ch.is_whitespace() && !ch.is_ascii_whitespace())
    {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let in_path = unquoted_path_mask(&chars);
    let mut out = String::with_capacity(s.len());
    let mut index = 0;
    while index < len {
        if chars[index] != '"' {
            if chars[index].is_whitespace()
                && !chars[index].is_ascii_whitespace()
                && !in_path[index]
            {
                out.push(' ');
            } else {
                out.push(chars[index]);
            }
            index += 1;
            continue;
        }
        out.push('"');
        index += 1;
        while index < len && chars[index] != '"' {
            if chars[index] == '\\' {
                out.push('\\');
                index += 1;
                if index < len {
                    out.push(chars[index]);
                    index += 1;
                }
                continue;
            }
            out.push(chars[index]);
            index += 1;
        }
        if index < len {
            out.push('"');
            index += 1;
        }
    }
    out
}

/// `1.` outside a string becomes `1.0`. `.5` and `1.e2` stay unchanged.
pub(crate) fn fill_trailing_decimal_dot(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len() + 4);
    let mut index = 0;
    while index < len {
        if chars[index] == '"' {
            out.push('"');
            index += 1;
            while index < len && chars[index] != '"' {
                if chars[index] == '\\' {
                    out.push('\\');
                    index += 1;
                    if index < len {
                        out.push(chars[index]);
                        index += 1;
                    }
                } else {
                    out.push(chars[index]);
                    index += 1;
                }
            }
            if index < len {
                out.push('"');
                index += 1;
            }
            continue;
        }
        let prev_digit = index > 0 && chars[index - 1].is_ascii_digit();
        let at_end = index + 1 == len || is_json_value_end(chars[index + 1]);
        if chars[index] == '.'
            && prev_digit
            && at_end
            && digits_belong_to_number(&chars, index - 1)
            && path_token_end_from(&chars, index).is_none()
        {
            out.push('.');
            out.push('0');
            index += 1;
            continue;
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn is_json_value_end(ch: char) -> bool {
    ch.is_ascii_whitespace() || matches!(ch, ',' | ']' | '}')
}

/// `0x10` outside a string becomes `16`. A value that does not fit in
/// i64, or a trailing `.`, is left unchanged.
pub(crate) fn replace_hex_numbers(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut index = 0;
    while index < len {
        if chars[index] == '"' {
            out.push('"');
            index += 1;
            while index < len && chars[index] != '"' {
                if chars[index] == '\\' {
                    out.push('\\');
                    index += 1;
                    if index < len {
                        out.push(chars[index]);
                        index += 1;
                    }
                } else {
                    out.push(chars[index]);
                    index += 1;
                }
            }
            if index < len {
                out.push('"');
                index += 1;
            }
            continue;
        }
        let boundary = index == 0 || !is_number_prefix(chars[index - 1]);
        if boundary
            && chars[index] == '0'
            && index + 1 < len
            && (chars[index + 1] == 'x' || chars[index + 1] == 'X')
            && path_token_end_from(&chars, index).is_none()
        {
            let mut end = index + 2;
            while end < len && chars[end].is_ascii_hexdigit() {
                end += 1;
            }
            let finished = end == len || (!is_number_prefix(chars[end]) && chars[end] != '.');
            if end > index + 2 && finished {
                let digits: String = chars[index + 2..end].iter().collect();
                let negative = out.ends_with('-');
                if let Some(decimal) = hex_to_decimal(&digits, negative) {
                    out.push_str(&decimal);
                    index = end;
                    continue;
                }
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn is_number_prefix(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn hex_to_decimal(digits: &str, negative: bool) -> Option<String> {
    radix_to_decimal(digits, 16, negative)
}

/// `0b1010` becomes 10 and `0o10` becomes 8. A bad digit, a fraction,
/// or a value that does not fit in i64 is left unchanged.
pub(crate) fn replace_binary_and_octal_numbers(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut index = 0;
    while index < len {
        if chars[index] == '"' {
            out.push('"');
            index += 1;
            while index < len && chars[index] != '"' {
                if chars[index] == '\\' {
                    out.push('\\');
                    index += 1;
                    if index < len {
                        out.push(chars[index]);
                        index += 1;
                    }
                } else {
                    out.push(chars[index]);
                    index += 1;
                }
            }
            if index < len {
                out.push('"');
                index += 1;
            }
            continue;
        }
        let boundary = index == 0 || !is_number_prefix(chars[index - 1]);
        let radix = if boundary
            && chars[index] == '0'
            && index + 1 < len
            && path_token_end_from(&chars, index).is_none()
        {
            match chars[index + 1] {
                'b' | 'B' => Some(2),
                'o' | 'O' => Some(8),
                _ => None,
            }
        } else {
            None
        };
        if let Some(radix) = radix {
            let mut end = index + 2;
            while end < len && is_radix_digit(chars[end], radix) {
                end += 1;
            }
            let finished = end == len || (!is_number_prefix(chars[end]) && chars[end] != '.');
            if end > index + 2 && finished {
                let digits: String = chars[index + 2..end].iter().collect();
                let negative = out.ends_with('-');
                if let Some(decimal) = radix_to_decimal(&digits, radix, negative) {
                    out.push_str(&decimal);
                    index = end;
                    continue;
                }
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn digits_belong_to_number(chars: &[char], digit_index: usize) -> bool {
    numeric_token_before(chars, digit_index + 1)
}

fn underscore_in_number(chars: &[char], index: usize) -> bool {
    if index == 0
        || index + 1 >= chars.len()
        || chars[index] != '_'
        || !chars[index - 1].is_ascii_digit()
        || !chars[index + 1].is_ascii_digit()
    {
        return false;
    }
    let mut end = index + 1;
    while end < chars.len()
        && (chars[end].is_ascii_alphanumeric() || matches!(chars[end], '_' | '.'))
    {
        end += 1;
    }
    numeric_token_before(chars, end)
}

/// The token that ends at `index` is a number, not a name. `1`, `1.`,
/// `1e2`, and `0x1_0` count. `v1` and `abc.1` do not.
fn numeric_token_before(chars: &[char], index: usize) -> bool {
    if index == 0 {
        return false;
    }
    let mut start = index;
    while start > 0 {
        let ch = chars[start - 1];
        if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.') {
            start -= 1;
            continue;
        }
        break;
    }
    if start > 0 && matches!(chars[start - 1], '+' | '-') {
        let boundary =
            start == 1 || !(chars[start - 2].is_ascii_alphanumeric() || chars[start - 2] == '_');
        if boundary {
            start -= 1;
        }
    }
    start < index && is_numeric_token(&chars[start..index])
}

fn is_numeric_token(token: &[char]) -> bool {
    let mut index = 0;
    if matches!(token.first(), Some('+' | '-')) {
        index = 1;
    }
    if index >= token.len() {
        return false;
    }
    if token.len() - index >= 3
        && token[index] == '0'
        && matches!(token[index + 1], 'x' | 'X' | 'b' | 'B' | 'o' | 'O')
    {
        let rest = &token[index + 2..];
        return rest.iter().any(|ch| ch.is_ascii_hexdigit())
            && rest.iter().all(|ch| ch.is_ascii_hexdigit() || *ch == '_');
    }
    let mut saw_digit = false;
    while index < token.len() && (token[index].is_ascii_digit() || token[index] == '_') {
        saw_digit |= token[index].is_ascii_digit();
        index += 1;
    }
    if index < token.len() && token[index] == '.' {
        index += 1;
        while index < token.len() && (token[index].is_ascii_digit() || token[index] == '_') {
            saw_digit |= token[index].is_ascii_digit();
            index += 1;
        }
    }
    if !saw_digit {
        return false;
    }
    if index < token.len() && matches!(token[index], 'e' | 'E') {
        index += 1;
        if index < token.len() && matches!(token[index], '+' | '-') {
            index += 1;
        }
        let mut exponent_digit = false;
        while index < token.len() && (token[index].is_ascii_digit() || token[index] == '_') {
            exponent_digit |= token[index].is_ascii_digit();
            index += 1;
        }
        if !exponent_digit {
            return false;
        }
    }
    index == token.len()
}

/// A comment starts at a token boundary. Whitespace, a bracket, a comma, a
/// colon, a quote, a finished number, or a finished literal counts. A mark
/// glued to a bare word (`a//b`, `x#y`) stays in that word.
/// `#2.txt` after a space is still the Windows path. `# note` is a comment.
/// End of the unquoted path that contains this `#`. `None` means the mark
/// can start a comment. One call covers every later `#` in that path.
fn hash_path_end(chars: &[char], hash: usize) -> Option<usize> {
    let next = chars.get(hash + 1)?;
    // `# note` is a comment. `#2` and `{report #2}` stay in the path.
    if next.is_whitespace() {
        return None;
    }
    let mut index = 0;
    while index < hash {
        if opens_unquoted_path(chars[index]) {
            let mut value = index + 1;
            while value < chars.len() && chars[value].is_ascii_whitespace() {
                value += 1;
            }
            if value <= hash
                && let Some(end) = unquoted_path_end(chars, value)
                && let Some(end) = path_cover_end(chars, end, hash)
            {
                return Some(end);
            }
        }
        index += 1;
    }
    None
}

/// The hash is inside this path, or inside a later path that is only a
/// whitespace gap away (`[C:\a #1.txt C:\b #2.txt]`).
fn path_cover_end(chars: &[char], mut end: usize, hash: usize) -> Option<usize> {
    loop {
        if end > hash + 1 {
            return Some(end);
        }
        end = path_after(chars, end)?;
    }
}

fn comment_can_start(chars: &[char], index: usize) -> bool {
    if index == 0 {
        return true;
    }
    let prev = chars[index - 1];
    // `http://` and `C://Users` are paths. `{a: // note}` is still a comment.
    if prev == ':' && colon_is_inside_a_path(chars, index - 1) {
        return false;
    }
    if prev.is_ascii_whitespace() || matches!(prev, '{' | '[' | ',' | ':' | '}' | ']' | '"' | '\'')
    {
        return true;
    }
    if (prev.is_ascii_digit() || prev == '.') && numeric_token_before(chars, index) {
        return true;
    }
    finished_json_literal(chars, index)
}

/// `scheme://` or a drive `X://` in value position. The colon belongs to
/// the path, so the slashes are not a line comment.
fn colon_is_inside_a_path(chars: &[char], colon: usize) -> bool {
    if chars.get(colon + 1) != Some(&'/') || chars.get(colon + 2) != Some(&'/') {
        return false;
    }
    let mut start = colon;
    while start > 0 && chars[start - 1].is_ascii_alphabetic() {
        start -= 1;
    }
    let len = colon - start;
    if len >= 2 {
        return true;
    }
    len == 1 && path_value_position(chars, start)
}

fn finished_json_literal(chars: &[char], index: usize) -> bool {
    let mut start = index;
    while start > 0 && chars[start - 1].is_ascii_alphabetic() {
        start -= 1;
    }
    if start == index {
        return false;
    }
    let word: String = chars[start..index].iter().collect();
    matches!(
        word.as_str(),
        "true" | "false" | "null" | "True" | "False" | "None" | "undefined" | "NaN" | "Infinity"
    )
}

fn is_radix_digit(ch: char, radix: u32) -> bool {
    match radix {
        2 => ch == '0' || ch == '1',
        8 => matches!(ch, '0'..='7'),
        _ => false,
    }
}

fn radix_to_decimal(digits: &str, radix: u32, negative: bool) -> Option<String> {
    let value = u128::from_str_radix(digits, radix).ok()?;
    let max = i64::MAX as u128;
    if value > max && !(negative && value == max + 1) {
        return None;
    }
    Some(value.to_string())
}

/// Drop `_` between digits outside strings. `1__0` is left alone.
pub(crate) fn strip_numeric_underscores(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '"' {
            out.push('"');
            i += 1;
            while i < len && chars[i] != '"' {
                if chars[i] == '\\' {
                    out.push(chars[i]);
                    i += 1;
                    if i < len {
                        out.push(chars[i]);
                        i += 1;
                    }
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            if i < len {
                out.push('"');
                i += 1;
            }
            continue;
        }
        if underscore_in_number(&chars, i) && path_token_end_from(&chars, i).is_none() {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Drop a unary `+` before a number. `1+2` is left alone.
pub(crate) fn strip_unary_plus(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut prev_sig = None;

    while i < len {
        match chars[i] {
            '"' => {
                out.push('"');
                i += 1;
                while i < len && chars[i] != '"' {
                    if chars[i] == '\\' {
                        out.push(chars[i]);
                        i += 1;
                        if i < len {
                            out.push(chars[i]);
                            i += 1;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
                if i < len {
                    out.push('"');
                    i += 1;
                }
                prev_sig = Some('"');
            }
            '+' if matches!(prev_sig, Some(':' | ',' | '[' | '{')) => {
                let mut j = i + 1;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && chars[j].is_ascii_digit() {
                    i = j;
                    continue;
                }
                out.push('+');
                prev_sig = Some('+');
                i += 1;
            }
            other => {
                out.push(other);
                if !other.is_ascii_whitespace() {
                    prev_sig = Some(other);
                }
                i += 1;
            }
        }
    }
    out
}

/// `({"a":1})` is the object. `(1)(2)` is not one wrap, so it stays.
pub(crate) fn unwrap_outer_parens(s: &str) -> String {
    let mut text = s.to_string();
    for _ in 0..8 {
        let Some(inner) = one_paren_wrap(&text) else {
            break;
        };
        text = inner;
    }
    text
}

fn one_paren_wrap(s: &str) -> Option<String> {
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut start = 0;
    while start < chars.len() && chars[start].1.is_ascii_whitespace() {
        start += 1;
    }
    let mut end = chars.len();
    while end > start && chars[end - 1].1.is_ascii_whitespace() {
        end -= 1;
    }
    if start >= end || chars[start].1 != '(' {
        return None;
    }
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape = false;
    for (idx, (byte, ch)) in chars.iter().enumerate().take(end).skip(start) {
        if in_string {
            if escape {
                escape = false;
            } else if *ch == '\\' {
                escape = true;
            } else if *ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    if idx + 1 != end {
                        return None;
                    }
                    let inner_start = chars[start].0 + '('.len_utf8();
                    return Some(s[inner_start..*byte].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

/// Drop one trailing `;` after a finished value. `{"a":1};;` is left
/// alone, and a `;` inside a string is not a suffix.
pub(crate) fn strip_one_trailing_semicolon(s: &str) -> String {
    let end = s.trim_end_matches(|ch: char| ch.is_ascii_whitespace());
    let Some(body) = end.strip_suffix(';') else {
        return s.to_string();
    };
    if body
        .trim_end_matches(|ch: char| ch.is_ascii_whitespace())
        .ends_with(';')
    {
        return s.to_string();
    }
    body.to_string()
}

/// Quote one bare word used as a value. `hello world` is left alone,
/// because it could be one string or two values. `undefined`, `NaN`,
/// and `Infinity` are left alone too: null is another faithful repair.
pub(crate) fn quote_bare_values(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len() + 8);
    let mut index = 0;
    while index < len {
        if chars[index] == '"' {
            index = copy_quoted(&chars, index, &mut out);
            continue;
        }
        if starts_bare_word(chars[index]) {
            let end = bare_word_end(&chars, index);
            let word: String = chars[index..end].iter().collect();
            if value_position(&chars, index)
                && value_boundary(&chars, end)
                && !reserved_bare_word(&word)
            {
                out.push('"');
                out.push_str(&word);
                out.push('"');
            } else {
                out.push_str(&word);
            }
            index = end;
            continue;
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

fn starts_bare_word(ch: char) -> bool {
    ch.is_alphabetic() || ch == '_'
}

fn is_word_apostrophe(ch: char) -> bool {
    ch == '\'' || ch == '\u{2019}'
}

fn bare_word_end_by(len: usize, at: impl Fn(usize) -> Option<char>, start: usize) -> usize {
    let mut index = start + 1;
    while index < len && at(index).is_some_and(|ch| ch.is_alphanumeric() || ch == '_') {
        index += 1;
    }
    loop {
        let connector = at(index);
        let next = at(index + 1);
        if index + 1 < len
            && connector.is_some_and(|ch| ch == '-' || ch == '.' || is_word_apostrophe(ch))
            && next.is_some_and(|ch| ch.is_alphanumeric() || ch == '_')
        {
            index += 1;
            while index < len && at(index).is_some_and(|ch| ch.is_alphanumeric() || ch == '_') {
                index += 1;
            }
        } else {
            break;
        }
    }
    index
}

fn bare_word_end(chars: &[char], start: usize) -> usize {
    bare_word_end_by(chars.len(), |index| chars.get(index).copied(), start)
}

fn value_position(chars: &[char], index: usize) -> bool {
    let mut prev = index;
    while prev > 0 {
        prev -= 1;
        if !chars[prev].is_ascii_whitespace() {
            return matches!(chars[prev], ':' | '[' | ',');
        }
    }
    false
}

fn value_boundary(chars: &[char], index: usize) -> bool {
    let mut next = index;
    while next < chars.len() && chars[next].is_ascii_whitespace() {
        next += 1;
    }
    next < chars.len() && matches!(chars[next], ',' | '}' | ']' | '{' | '[' | '"')
}

fn reserved_bare_word(word: &str) -> bool {
    matches!(
        word,
        "true" | "false" | "null" | "True" | "False" | "None" | "undefined" | "NaN" | "Infinity"
    )
}

/// Insert a comma between a finished value and the next key or array
/// element. `{"a":1 2}` is left alone: `2` is not a key.
pub(crate) fn insert_missing_commas(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len() + 8);
    let mut index = 0;
    let mut stack: Vec<Frame> = Vec::new();
    while index < len {
        let ch = chars[index];
        if ch.is_ascii_whitespace() {
            out.push(ch);
            index += 1;
            continue;
        }
        if ch == '"' {
            separate(&mut out, &mut stack, Atom::String);
            index = copy_quoted(&chars, index, &mut out);
            finish_atom(&mut stack, Atom::String);
            continue;
        }
        if ch == '{' || ch == '[' {
            separate(
                &mut out,
                &mut stack,
                if ch == '{' { Atom::Object } else { Atom::Array },
            );
            out.push(ch);
            stack.push(if ch == '{' {
                Frame::Object(Phase::Key)
            } else {
                Frame::Array { after: false }
            });
            index += 1;
            continue;
        }
        if ch == '}' || ch == ']' {
            out.push(ch);
            stack.pop();
            mark_closed(&mut stack);
            index += 1;
            continue;
        }
        if ch == ',' {
            out.push(ch);
            if let Some(Frame::Object(phase)) = stack.last_mut() {
                *phase = Phase::Key;
            }
            if let Some(Frame::Array { after }) = stack.last_mut() {
                *after = false;
            }
            index += 1;
            continue;
        }
        if ch == ':' {
            out.push(ch);
            if let Some(Frame::Object(phase)) = stack.last_mut() {
                *phase = Phase::Value;
            }
            index += 1;
            continue;
        }
        if number_at(&chars, index) {
            separate(&mut out, &mut stack, Atom::Other);
            index = copy_number(&chars, index, &mut out);
            finish_atom(&mut stack, Atom::Other);
            continue;
        }
        if let Some(word) = literal_at(&chars, index) {
            separate(&mut out, &mut stack, Atom::Other);
            out.push_str(word);
            index += word.len();
            finish_atom(&mut stack, Atom::Other);
            continue;
        }
        out.push(ch);
        index += 1;
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Frame {
    Object(Phase),
    Array { after: bool },
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Key,
    Value,
    After,
}

#[derive(Clone, Copy, PartialEq)]
enum Atom {
    String,
    Other,
    Object,
    Array,
}

fn separate(out: &mut String, stack: &mut [Frame], atom: Atom) {
    let Some(frame) = stack.last_mut() else {
        return;
    };
    match frame {
        Frame::Array { after } => {
            if *after {
                out.push(',');
                *after = false;
            }
        }
        Frame::Object(phase) => {
            if *phase == Phase::After && atom == Atom::String {
                out.push(',');
                *phase = Phase::Key;
            }
        }
    }
}

fn finish_atom(stack: &mut [Frame], atom: Atom) {
    let Some(frame) = stack.last_mut() else {
        return;
    };
    match frame {
        Frame::Array { after } => *after = true,
        Frame::Object(phase) => {
            if *phase == Phase::Value || (*phase == Phase::Key && atom != Atom::String) {
                *phase = Phase::After;
            }
        }
    }
}

fn mark_closed(stack: &mut [Frame]) {
    match stack.last_mut() {
        Some(Frame::Array { after }) => *after = true,
        Some(Frame::Object(phase)) if *phase == Phase::Value => *phase = Phase::After,
        _ => {}
    }
}

fn copy_quoted(chars: &[char], start: usize, out: &mut String) -> usize {
    out.push('"');
    let mut index = start + 1;
    while index < chars.len() {
        let ch = chars[index];
        out.push(ch);
        index += 1;
        if ch == '\\' {
            if index < chars.len() {
                out.push(chars[index]);
                index += 1;
            }
            continue;
        }
        if ch == '"' {
            break;
        }
    }
    index
}

fn number_at(chars: &[char], index: usize) -> bool {
    match chars.get(index) {
        Some('0'..='9') => true,
        Some('-') => matches!(chars.get(index + 1), Some('0'..='9')),
        _ => false,
    }
}

fn copy_number(chars: &[char], start: usize, out: &mut String) -> usize {
    let mut index = start;
    if chars.get(index) == Some(&'-') {
        out.push('-');
        index += 1;
    }
    while matches!(chars.get(index), Some('0'..='9')) {
        out.push(chars[index]);
        index += 1;
    }
    if chars.get(index) == Some(&'.') {
        out.push('.');
        index += 1;
        while matches!(chars.get(index), Some('0'..='9')) {
            out.push(chars[index]);
            index += 1;
        }
    }
    if matches!(chars.get(index), Some('e' | 'E')) {
        let next = index + 1;
        let exp = if matches!(chars.get(next), Some('+' | '-')) {
            next + 1
        } else {
            next
        };
        if matches!(chars.get(exp), Some('0'..='9')) {
            out.push(chars[index]);
            index += 1;
            if matches!(chars.get(index), Some('+' | '-')) {
                out.push(chars[index]);
                index += 1;
            }
            while matches!(chars.get(index), Some('0'..='9')) {
                out.push(chars[index]);
                index += 1;
            }
        }
    }
    index
}

fn literal_at(chars: &[char], index: usize) -> Option<&'static str> {
    for word in ["true", "false", "null"] {
        let letters: Vec<char> = word.chars().collect();
        if index + letters.len() > chars.len() {
            continue;
        }
        if chars[index..index + letters.len()] != letters[..] {
            continue;
        }
        let before_ok = index == 0 || !is_ident(chars[index - 1]);
        let after = index + letters.len();
        let after_ok = after == chars.len() || !is_ident(chars[after]);
        if before_ok && after_ok {
            return Some(word);
        }
    }
    None
}

fn is_ident(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

/// Collapse `,,` inside an object to one comma. An array keeps `,,`,
/// because that could be a missing element or an elided one.
pub(crate) fn collapse_repeated_object_commas(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut index = 0;
    let mut stack: Vec<bool> = Vec::new();
    while index < len {
        let ch = chars[index];
        if ch == '"' {
            index = copy_quoted(&chars, index, &mut out);
            continue;
        }
        if ch == '{' || ch == '[' {
            out.push(ch);
            stack.push(ch == '{');
            index += 1;
            continue;
        }
        if ch == '}' || ch == ']' {
            out.push(ch);
            stack.pop();
            index += 1;
            continue;
        }
        if ch == ',' && stack.last() == Some(&true) {
            let mut next = index + 1;
            let mut extra = false;
            while next < len {
                if chars[next].is_ascii_whitespace() {
                    next += 1;
                    continue;
                }
                if chars[next] == ',' {
                    extra = true;
                    next += 1;
                    continue;
                }
                break;
            }
            if extra {
                out.push(',');
                index = next;
                continue;
            }
        }
        out.push(ch);
        index += 1;
    }
    out
}

/// Drop a comma that sits immediately after `{`. `[ ,1]` is left alone:
/// an empty array slot could be missing or null.
pub(crate) fn strip_leading_object_commas(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut out = String::with_capacity(s.len());
    let mut index = 0;
    let mut stack: Vec<bool> = Vec::new();
    while index < len {
        let ch = chars[index];
        if ch == '"' {
            index = copy_quoted(&chars, index, &mut out);
            continue;
        }
        if ch == '{' || ch == '[' {
            out.push(ch);
            stack.push(ch == '{');
            index += 1;
            continue;
        }
        if ch == '}' || ch == ']' {
            out.push(ch);
            stack.pop();
            index += 1;
            continue;
        }
        if ch == ',' && stack.last() == Some(&true) && last_non_ws_out(&out) == Some('{') {
            index += 1;
            continue;
        }
        out.push(ch);
        index += 1;
    }
    out
}

fn last_non_ws_out(out: &str) -> Option<char> {
    out.chars().rev().find(|ch| !ch.is_ascii_whitespace())
}

/// Remove trailing commas before `]` or `}`.
pub(crate) fn remove_trailing_commas(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        match chars[i] {
            // Skip over strings.
            '"' => {
                out.push('"');
                i += 1;
                while i < len && chars[i] != '"' {
                    if chars[i] == '\\' {
                        out.push(chars[i]);
                        i += 1;
                        if i < len {
                            out.push(chars[i]);
                            i += 1;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
                if i < len {
                    out.push('"');
                    i += 1;
                }
            }
            ',' => {
                // Look ahead past whitespace for ] or }.
                let mut j = i + 1;
                while j < len && chars[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && (chars[j] == ']' || chars[j] == '}') {
                    // Drop the comma; keep any whitespace that follows
                    // (it will be consumed normally).
                    i += 1;
                } else {
                    out.push(',');
                    i += 1;
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

/// Strip `//` and `#` line comments and `/* ... */` block comments.
///
/// Double-quoted strings are copied until the next unescaped `"`.
/// A `"""` or `'''` span is copied through its closer, so a `//`, `/*`,
/// or `#` inside it stays. No closer copies the rest unchanged.
/// Inside a single-quoted string, a `'` followed by a letter or
/// digit stays in the value. Any other `'` closes the string, and an
/// unclosed string does not gain a closer. Quote repair runs after this
/// stage, so `//` inside `'http://example.com'` is part of the value.
/// `http://` and a drive `C://` keep their slashes. An unquoted
/// `//server/...` or `//?/...` value is not a comment. `{a: // note}`
/// is still a comment.
/// A `#` inside a string is also kept. Curly double quotes are skipped
/// the same way, because quote normalization runs later. Curly single
/// quotes are not strings.
pub(crate) fn strip_json_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        match chars[i] {
            '"' if i + 2 < len && chars[i + 1] == '"' && chars[i + 2] == '"' => {
                // `"""` is one span. Comment marks inside it stay.
                // `fix_triple_quotes` rewrites the span later.
                let mut end = i + 3;
                let mut closed = false;
                while end + 2 < len {
                    if chars[end] == '"' && chars[end + 1] == '"' && chars[end + 2] == '"' {
                        end += 3;
                        closed = true;
                        break;
                    }
                    end += 1;
                }
                let stop = if closed { end } else { len };
                for ch in &chars[i..stop] {
                    out.push(*ch);
                }
                i = stop;
            }
            '"' => {
                out.push('"');
                i += 1;
                while i < len && chars[i] != '"' {
                    if chars[i] == '\\' {
                        out.push(chars[i]);
                        i += 1;
                        if i < len {
                            out.push(chars[i]);
                            i += 1;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
                if i < len {
                    out.push('"');
                    i += 1;
                }
            }
            '\'' if i + 2 < len && chars[i + 1] == '\'' && chars[i + 2] == '\'' => {
                // `'''` is one span. Comment marks inside it stay.
                // `fix_single_quotes` rewrites the span later.
                let mut end = i + 3;
                let mut closed = false;
                while end + 2 < len {
                    if chars[end] == '\'' && chars[end + 1] == '\'' && chars[end + 2] == '\'' {
                        end += 3;
                        closed = true;
                        break;
                    }
                    end += 1;
                }
                let stop = if closed { end } else { len };
                for ch in &chars[i..stop] {
                    out.push(*ch);
                }
                i = stop;
            }
            '\'' => {
                if i > 0 && chars[i - 1].is_alphanumeric() {
                    out.push('\'');
                    i += 1;
                    continue;
                }
                out.push('\'');
                i += 1;
                while i < len {
                    if chars[i] == '\\' {
                        out.push(chars[i]);
                        i += 1;
                        if i < len {
                            out.push(chars[i]);
                            i += 1;
                        }
                    } else if chars[i] == '\'' {
                        let inside = chars.get(i + 1).is_some_and(|next| next.is_alphanumeric());
                        if inside {
                            out.push('\'');
                            i += 1;
                        } else {
                            break;
                        }
                    } else {
                        out.push(chars[i]);
                        i += 1;
                    }
                }
                if i < len {
                    out.push('\'');
                    i += 1;
                }
            }
            '\u{201c}' => {
                out.push('\u{201c}');
                i += 1;
                while i < len && chars[i] != '\u{201d}' {
                    out.push(chars[i]);
                    i += 1;
                }
                if i < len {
                    out.push('\u{201d}');
                    i += 1;
                }
            }
            '#' if comment_can_start(&chars, i) => {
                if let Some(end) = hash_path_end(&chars, i) {
                    for ch in &chars[i..end] {
                        out.push(*ch);
                    }
                    i = end;
                    continue;
                }
                i += 1;
                while i < len && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if i + 1 < len => {
                if chars[i + 1] == '/' && comment_can_start(&chars, i) {
                    // Copy the value. Do not skip to the newline.
                    if let Some(end) = forward_unc_end(&chars, i) {
                        for ch in &chars[i..end] {
                            out.push(*ch);
                        }
                        i = end;
                        continue;
                    }
                    if path_token_end_from(&chars, i).is_some() {
                        out.push(chars[i]);
                        i += 1;
                        continue;
                    }
                    // Line comment: skip until newline.
                    i += 2;
                    while i < len && chars[i] != '\n' {
                        i += 1;
                    }
                } else if chars[i + 1] == '*' && comment_can_start(&chars, i) {
                    if path_token_end_from(&chars, i).is_some() {
                        out.push(chars[i]);
                        i += 1;
                        continue;
                    }
                    // A closed block comment is removed. An unclosed one is
                    // kept: dropping the tail and then inventing `}` would
                    // change the object.
                    let start = i;
                    i += 2;
                    let mut closed = false;
                    while i + 1 < len {
                        if chars[i] == '*' && chars[i + 1] == '/' {
                            i += 2;
                            closed = true;
                            break;
                        }
                        i += 1;
                    }
                    if !closed {
                        for ch in &chars[start..] {
                            out.push(*ch);
                        }
                        break;
                    }
                } else {
                    out.push(chars[i]);
                    i += 1;
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    out
}

/// Quote a string property's phrase, and drop one `s` on an integer, before
/// the syntax stages run. `repair_json` does not call this.
///
/// A root schema with no `properties` map, including a root `items` or
/// `prefixItems` schema, is returned unchanged.
pub(crate) fn prepare_typed_values(raw: &str, schema: &Value) -> String {
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return raw.to_string();
    };
    let Some(start) = raw.find('{') else {
        return raw.to_string();
    };
    let (prefix, body) = raw.split_at(start);
    let (rewritten, tail) = rewrite_typed_object_span(body, properties, 0);
    format!("{prefix}{rewritten}{tail}")
}

/// Where a typed string phrase ends.
#[derive(Clone, Copy)]
enum PhraseEnd<'a> {
    /// End on a property name or an exact `x-aliases` string.
    Object(&'a HashSet<&'a str>),
    /// End on a comma or `]` at depth 0. A `word:` stays in the item.
    ArrayItem,
}

fn rewrite_typed_object_span<'a>(
    raw: &'a str,
    properties: &serde_json::Map<String, Value>,
    depth: usize,
) -> (String, &'a str) {
    if !raw.starts_with('{') {
        return (raw.to_string(), "");
    }
    if depth >= super::schema::NORMALIZE_DEPTH_LIMIT {
        let end = balanced_container_len(raw);
        return (raw[..end].to_string(), &raw[end..]);
    }
    let keys = property_key_set(properties);
    let mut out = String::from("{");
    let mut rest = &raw[1..];
    loop {
        let skipped = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..skipped]);
        rest = rest.trim_start();
        if rest.is_empty() {
            return (out, rest);
        }
        if let Some(after) = rest.strip_prefix('}') {
            out.push('}');
            return (out, after);
        }
        if rest.starts_with(',') {
            out.push(',');
            rest = &rest[1..];
            continue;
        }
        let Some(split) = read_property_key(rest) else {
            out.push_str(rest);
            return (out, "");
        };
        let consumed = rest.len() - split.rest.len();
        out.push_str(&rest[..consumed]);
        rest = split.rest;
        let skipped = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..skipped]);
        rest = rest.trim_start();
        if !rest.starts_with(':') {
            out.push_str(rest);
            return (out, "");
        }
        out.push(':');
        rest = &rest[1..];
        let skipped = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..skipped]);
        rest = rest.trim_start();
        let schema = property_for_name(properties, &split.name);
        let (written, next) = write_typed_value(rest, schema, PhraseEnd::Object(&keys), depth);
        out.push_str(&written);
        rest = next;
    }
}

fn property_key_set(properties: &serde_json::Map<String, Value>) -> HashSet<&str> {
    let mut keys = HashSet::new();
    for (name, schema) in properties {
        keys.insert(name.as_str());
        let Some(aliases) = schema.get("x-aliases").and_then(Value::as_array) else {
            continue;
        };
        for alias in aliases {
            if let Some(text) = alias.as_str() {
                keys.insert(text);
            }
        }
    }
    keys
}

fn property_for_name<'a>(
    properties: &'a serde_json::Map<String, Value>,
    name: &str,
) -> Option<&'a Value> {
    if let Some(schema) = properties.get(name) {
        return Some(schema);
    }
    properties.values().find(|schema| {
        schema
            .get("x-aliases")
            .and_then(Value::as_array)
            .is_some_and(|aliases| aliases.iter().any(|alias| alias.as_str() == Some(name)))
    })
}

fn write_typed_value<'a>(
    rest: &'a str,
    schema: Option<&Value>,
    end: PhraseEnd<'_>,
    depth: usize,
) -> (String, &'a str) {
    if let Some(schema) = schema {
        if schema.get("properties").is_some()
            && rest.starts_with('{')
            && let Some(props) = schema.get("properties").and_then(Value::as_object)
        {
            return rewrite_typed_object_span(rest, props, depth + 1);
        }
        if rest.starts_with('[') && schema_has_items(schema) {
            return rewrite_typed_array_span(rest, schema, depth + 1);
        }
        let types = property_type_names(schema);
        if string_phrase_property(&types) {
            return take_string_phrase(rest, end);
        }
        if integer_seconds_property(&types) {
            return take_integer_seconds(rest);
        }
    }
    copy_one_value(rest)
}

fn schema_has_items(schema: &Value) -> bool {
    schema.get("items").is_some() || schema.get("prefixItems").is_some()
}

fn item_schema(schema: &Value, index: usize) -> Option<&Value> {
    if let Some(prefix) = schema.get("prefixItems").and_then(Value::as_array) {
        if let Some(item) = prefix.get(index) {
            return Some(item);
        }
        return schema.get("items").filter(|value| value.is_object());
    }
    let items = schema.get("items")?;
    if let Some(list) = items.as_array() {
        return list.get(index);
    }
    items.as_object().map(|_| items)
}

fn rewrite_typed_array_span<'a>(raw: &'a str, schema: &Value, depth: usize) -> (String, &'a str) {
    if !raw.starts_with('[') {
        return (raw.to_string(), "");
    }
    if depth >= super::schema::NORMALIZE_DEPTH_LIMIT {
        let end = balanced_container_len(raw);
        return (raw[..end].to_string(), &raw[end..]);
    }
    let mut out = String::from("[");
    let mut rest = &raw[1..];
    let mut index = 0usize;
    loop {
        let skipped = rest.len() - rest.trim_start().len();
        out.push_str(&rest[..skipped]);
        rest = rest.trim_start();
        if rest.is_empty() {
            return (out, "");
        }
        if let Some(after) = rest.strip_prefix(']') {
            out.push(']');
            return (out, after);
        }
        if rest.starts_with(',') {
            out.push(',');
            rest = &rest[1..];
            continue;
        }
        let (written, next) = write_typed_value(
            rest,
            item_schema(schema, index),
            PhraseEnd::ArrayItem,
            depth,
        );
        out.push_str(&written);
        rest = next;
        index += 1;
    }
}

struct KeySplit<'a> {
    name: String,
    rest: &'a str,
}

fn read_property_key(text: &str) -> Option<KeySplit<'_>> {
    if let Some(body) = text.strip_prefix('"') {
        let mut escaped = false;
        for (index, ch) in body.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
                continue;
            }
            if ch == '"' {
                let name = body[..index].replace("\\\"", "\"").replace("\\\\", "\\");
                return Some(KeySplit {
                    name,
                    rest: &body[index + 1..],
                });
            }
        }
        return None;
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let (_, first) = chars.first().copied()?;
    if !(first == '$' || first.is_alphabetic() || first == '_') {
        return None;
    }
    let end = bare_word_end_by(chars.len(), |at| chars.get(at).map(|pair| pair.1), 0);
    let byte_end = chars.get(end).map(|pair| pair.0).unwrap_or(text.len());
    Some(KeySplit {
        name: text[..byte_end].to_string(),
        rest: &text[byte_end..],
    })
}

fn property_type_names(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(text)) => vec![text.as_str()],
        Some(Value::Array(items)) => items.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

fn string_phrase_property(types: &[&str]) -> bool {
    types.contains(&"string")
        && !types
            .iter()
            .any(|ty| matches!(*ty, "number" | "integer" | "boolean"))
}

fn integer_seconds_property(types: &[&str]) -> bool {
    types.contains(&"integer") && !types.contains(&"string")
}

fn take_string_phrase<'a>(value: &'a str, end: PhraseEnd<'_>) -> (String, &'a str) {
    if value.starts_with("0x") || value.starts_with("0X") {
        let stop = end_before_lone_comma(value, phrase_end(value, end));
        return (json_quote(value[..stop].trim_end()), &value[stop..]);
    }
    if starts_finished_value(value) && finished_value_is_whole(value, end) {
        let stop = finished_value_len(value);
        // An opening `'` with no closer is a phrase, not a finished token.
        // `'`tis the season}` must not swallow the object's `}`.
        let unclosed_single = value.starts_with('\'') && !value[..stop].ends_with('\'');
        if !unclosed_single {
            return (value[..stop].to_string(), &value[stop..]);
        }
    }
    let stop = phrase_end(value, end);
    if stop == 0 && !value.is_empty() {
        return copy_one_value(value);
    }
    (json_quote(value[..stop].trim_end()), &value[stop..])
}

/// A digit, a minus then a digit, or true/false/null/True/False/None is a
/// JSON value only when the text after it ends the value.
fn finished_value_is_whole(value: &str, end: PhraseEnd<'_>) -> bool {
    match value.as_bytes().first() {
        Some(b'"' | b'\'' | b'{' | b'[') => true,
        _ => {
            let stop = finished_value_len(value);
            value_remainder_is_closed(skip_ascii_space(&value[stop..]), end)
        }
    }
}

/// A comma that `phrase_end` kept only because `}` or `]` follows it is
/// the object's separator, not part of a `0x` token.
fn end_before_lone_comma(value: &str, end: usize) -> usize {
    let text = value[..end].trim_end();
    let Some(stripped) = text.strip_suffix(',') else {
        return end;
    };
    stripped.trim_end().len()
}

fn skip_ascii_space(text: &str) -> &str {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    &text[index..]
}

fn value_remainder_is_closed(rest: &str, end: PhraseEnd<'_>) -> bool {
    if rest.is_empty() {
        return true;
    }
    match rest.as_bytes()[0] {
        b'}' | b']' => true,
        b',' => match end {
            PhraseEnd::ArrayItem => true,
            PhraseEnd::Object(keys) => {
                let after = skip_ascii_space(&rest[1..]);
                after.is_empty()
                    || matches!(after.as_bytes().first(), Some(b'}' | b']'))
                    || next_token_is_key(after, keys)
            }
        },
        _ => match end {
            PhraseEnd::ArrayItem => false,
            PhraseEnd::Object(keys) => {
                let chars: Vec<(usize, char)> = rest.char_indices().collect();
                key_starts_at(&chars, 0, keys)
            }
        },
    }
}

fn take_integer_seconds(value: &str) -> (String, &str) {
    if let Some(end) = seconds_suffix_len(value) {
        return (value[..end - 1].to_string(), &value[end..]);
    }
    copy_one_value(value)
}

fn seconds_suffix_len(value: &str) -> Option<usize> {
    let bytes = value.as_bytes();
    let mut index = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        index = 1;
    }
    let digits = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    if index == digits || bytes.get(index) != Some(&b's') {
        return None;
    }
    let after = index + 1;
    if bytes
        .get(after)
        .is_some_and(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
    {
        return None;
    }
    Some(after)
}

fn copy_one_value(value: &str) -> (String, &str) {
    let end = finished_value_len(value);
    (value[..end].to_string(), &value[end..])
}

fn starts_finished_value(value: &str) -> bool {
    let Some(first) = value.chars().next() else {
        return false;
    };
    if matches!(first, '"' | '\'' | '{' | '[') {
        return true;
    }
    if first.is_ascii_digit()
        || (first == '-' && value.chars().nth(1).is_some_and(|ch| ch.is_ascii_digit()))
    {
        return true;
    }
    matches!(
        value
            .split(|ch: char| ch.is_whitespace() || matches!(ch, ',' | '}' | ']'))
            .next(),
        Some("true" | "false" | "null" | "True" | "False" | "None")
    )
}

fn finished_value_len(value: &str) -> usize {
    if value.is_empty() {
        return 0;
    }
    let bytes = value.as_bytes();
    match bytes[0] {
        b'"' | b'\'' => matching_quote_len(value),
        b'{' | b'[' => balanced_container_len(value),
        b'-' | b'0'..=b'9' => number_token_len(value),
        _ => value
            .find(|ch: char| ch.is_whitespace() || matches!(ch, ',' | '}' | ']'))
            .unwrap_or(value.len()),
    }
}

fn matching_quote_len(value: &str) -> usize {
    let quote = value.as_bytes()[0] as char;
    let mut escaped = false;
    for (index, ch) in value.char_indices().skip(1) {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && quote == '"' {
            escaped = true;
            continue;
        }
        if ch == quote {
            return index + ch.len_utf8();
        }
    }
    value.len()
}

fn balanced_container_len(value: &str) -> usize {
    let mut brace = 0i32;
    let mut bracket = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, ch) in value.char_indices() {
        if let Some(mark) = quote {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' && mark == '"' {
                escaped = true;
                continue;
            }
            if ch == mark {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '{' => brace += 1,
            '}' => {
                brace -= 1;
                if brace == 0 && bracket == 0 {
                    return index + 1;
                }
            }
            '[' => bracket += 1,
            ']' => {
                bracket -= 1;
                if brace == 0 && bracket == 0 {
                    return index + 1;
                }
            }
            _ => {}
        }
    }
    value.len()
}

fn number_token_len(value: &str) -> usize {
    let bytes = value.as_bytes();
    let mut index = 0usize;
    if bytes.first() == Some(&b'-') {
        index = 1;
    }
    if index >= bytes.len() || !bytes[index].is_ascii_digit() {
        // "-" alone still consumes the sign so copy_one_value advances.
        return index;
    }
    if bytes[index] == b'0' {
        index += 1;
    } else {
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
    }
    if bytes.get(index) == Some(&b'.') {
        let after = index + 1;
        if bytes.get(after).is_some_and(u8::is_ascii_digit) {
            index = after + 1;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
        } else if after == bytes.len()
            || bytes[after].is_ascii_whitespace()
            || matches!(bytes[after], b',' | b'}' | b']')
        {
            // "1." is the token fill_trailing_decimal_dot turns into "1.0".
            index = after;
        }
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        let mut exp = index + 1;
        if matches!(bytes.get(exp), Some(b'+' | b'-')) {
            exp += 1;
        }
        if bytes.get(exp).is_some_and(u8::is_ascii_digit) {
            exp += 1;
            while exp < bytes.len() && bytes[exp].is_ascii_digit() {
                exp += 1;
            }
            index = exp;
        }
    }
    index
}

fn phrase_end(value: &str, end: PhraseEnd<'_>) -> usize {
    let chars: Vec<(usize, char)> = value.char_indices().collect();
    let mut index = 0;
    let mut brace = 0i32;
    let mut bracket = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    while index < chars.len() {
        let (byte, ch) = chars[index];
        if let Some(mark) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' && mark == '"' {
                escaped = true;
            } else if ch == mark {
                let next_alnum = chars
                    .get(index + 1)
                    .is_some_and(|(_, next)| next.is_alphanumeric());
                if !(mark == '\'' && next_alnum) {
                    quote = None;
                }
            } else if mark == '\''
                && brace == 0
                && bracket == 0
                && (ch == '}' || ch == ']')
                && !single_quote_closes_later(&chars, index)
            {
                return value[..byte].trim_end().len();
            }
            index += 1;
            continue;
        }
        if ch == '"' || (ch == '\'' && !previous_is_alphanumeric(&chars, index)) {
            quote = Some(ch);
            index += 1;
            continue;
        }
        match ch {
            '{' => brace += 1,
            '}' => {
                if brace == 0 && bracket == 0 {
                    return value[..byte].trim_end().len();
                }
                brace -= 1;
            }
            '[' => bracket += 1,
            ']' => {
                if bracket == 0 && brace == 0 {
                    return value[..byte].trim_end().len();
                }
                bracket -= 1;
            }
            ',' if brace == 0 && bracket == 0 && comma_ends_phrase(end, &value[byte + 1..]) => {
                return value[..byte].trim_end().len();
            }
            _ if brace == 0 && bracket == 0 && word_ends_phrase(end, &chars, index) => {
                return value[..byte].trim_end().len();
            }
            _ => {}
        }
        index += 1;
    }
    value.trim_end().len()
}

fn previous_is_alphanumeric(chars: &[(usize, char)], index: usize) -> bool {
    index > 0 && chars[index - 1].1.is_alphanumeric()
}

fn single_quote_closes_later(chars: &[(usize, char)], from: usize) -> bool {
    let mut index = from + 1;
    while index < chars.len() {
        if chars[index].1 == '\'' {
            let next_alnum = chars
                .get(index + 1)
                .is_some_and(|(_, next)| next.is_alphanumeric());
            if !next_alnum {
                return true;
            }
        }
        index += 1;
    }
    false
}

fn comma_ends_phrase(end: PhraseEnd<'_>, after: &str) -> bool {
    match end {
        PhraseEnd::ArrayItem => true,
        PhraseEnd::Object(keys) => next_token_is_key(after, keys),
    }
}

fn word_ends_phrase(end: PhraseEnd<'_>, chars: &[(usize, char)], index: usize) -> bool {
    match end {
        PhraseEnd::ArrayItem => false,
        PhraseEnd::Object(keys) => key_starts_at(chars, index, keys),
    }
}

fn next_token_is_key(text: &str, keys: &HashSet<&str>) -> bool {
    let text = text.trim_start();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    key_starts_at(&chars, 0, keys)
}

fn key_starts_at(chars: &[(usize, char)], index: usize, keys: &HashSet<&str>) -> bool {
    if index >= chars.len() {
        return false;
    }
    let ch = chars[index].1;
    if !(ch.is_ascii_alphabetic() || ch == '_') {
        return false;
    }
    if index > 0 {
        let prev = chars[index - 1].1;
        if prev.is_ascii_alphanumeric()
            || matches!(prev, '_' | '-' | '\\' | '/' | '.' | ':')
            || is_word_apostrophe(prev)
        {
            return false;
        }
    }
    let end = bare_word_end_by(chars.len(), |at| chars.get(at).map(|pair| pair.1), index);
    let word: String = chars[index..end].iter().map(|(_, ch)| *ch).collect();
    let mut colon = end;
    while colon < chars.len() && chars[colon].1.is_ascii_whitespace() {
        colon += 1;
    }
    if colon >= chars.len() || chars[colon].1 != ':' {
        return false;
    }
    if word.chars().count() == 1
        && word
            .chars()
            .next()
            .is_some_and(|letter| letter.is_ascii_alphabetic())
        && matches!(chars.get(colon + 1).map(|(_, ch)| *ch), Some('\\' | '/'))
    {
        return false;
    }
    if word.chars().all(|letter| letter.is_ascii_alphabetic())
        && chars.get(colon + 1).map(|(_, ch)| *ch) == Some('/')
        && chars.get(colon + 2).map(|(_, ch)| *ch) == Some('/')
    {
        return false;
    }
    keys.contains(word.as_str())
}

fn json_quote(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── 1. Valid JSON passes through ──────────────────────────────────

    #[test]
    fn valid_json_passes_through() {
        let input = r#"{"file": "foo.rs", "line": 42}"#;
        let outcome = repair_tool_call_json(input);
        assert!(
            matches!(outcome, RepairOutcome::Valid(_)),
            "expected Valid, got {outcome:?}"
        );
    }

    // ── 2. Trailing comma ─────────────────────────────────────────────

    #[test]
    fn trailing_comma_repaired() {
        let input = r#"{"file": "foo.rs", "line": 42,}"#;
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo.rs");
                assert_eq!(value["line"], 42);
                assert!(repairs.iter().any(|r| r.detail.contains("trailing commas")));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    // ── 3. Unquoted keys ──────────────────────────────────────────────

    #[test]
    fn unquoted_keys_repaired() {
        let input = r#"{file: "foo.rs"}"#;
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo.rs");
                assert!(repairs.iter().any(|r| r.detail.contains("bare keys")));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    // ── 4. Single quotes ──────────────────────────────────────────────

    #[test]
    fn single_quotes_repaired() {
        let input = "{'file': 'foo.rs'}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo.rs");
                assert!(repairs.iter().any(|r| r.detail.contains("single quotes")));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn curly_double_quotes_are_json_quotes() {
        let input = "{\u{201c}a\u{201d}: 1}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("curly"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        let input = "{\u{201c}a\u{201d}: \u{201c}hello\u{201d}}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "hello"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        let kept = "{\"a\": \"he said \u{201c}hi\u{201d}\"}";
        match repair_tool_call_json(kept) {
            RepairOutcome::Valid(value) => {
                assert_eq!(value["a"], "he said \u{201c}hi\u{201d}");
            }
            other => panic!("expected Valid, got {other:?}"),
        }
        let mixed = "{\"a\": \"he said \u{201c}hi\u{201d}\", b: 1}";
        match repair_tool_call_json(mixed) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "he said \u{201c}hi\u{201d}");
                assert_eq!(value["b"], 1);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{\u{2018}a\u{2019}: 1}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn curly_double_quotes_keep_an_interior_comment() {
        let line = "{\u{201c}note\u{201d}: \u{201c}see // this\u{201d}}";
        match repair_tool_call_json(line) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "see // this");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        let block = "{\u{201c}note\u{201d}: \u{201c}keep /* this */\u{201d}}";
        match repair_tool_call_json(block) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "keep /* this */");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        let url = "{\u{201c}url\u{201d}: \u{201c}http://example.com/a\u{201d}}";
        match repair_tool_call_json(url) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["url"], "http://example.com/a");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        let hash = "{\u{201c}note\u{201d}: \u{201c}keep # tag\u{201d}}";
        match repair_tool_call_json(hash) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "keep # tag");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        let tail = "{\u{201c}note\u{201d}: \u{201c}see\u{201d} // tail}";
        match crate::repair_json(tail) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "see");
                assert!(!value.to_string().contains("tail"));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn control_characters_stripped() {
        let input = "{\"file\": \"foo\x07.rs\"}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo.rs");
                assert!(repairs.iter().any(|r| r.detail.contains("control")));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn outer_parentheses_are_unwrapped() {
        match repair_tool_call_json(r#"({"a":1})"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("parentheses"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("({a: 1})") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"(({"a":1}));"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"(")")"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value, ")"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"(1)"}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("(1)(2)"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("()"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn missing_colons_are_inserted_before_values() {
        match repair_tool_call_json("{a 1}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("colon"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{"a" 1}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a 1 b 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a hello}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "hello"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"["a" "b"]"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, serde_json::json!(["a", "b"]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{a}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a hello world}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1}"#),
            RepairOutcome::Valid(_)
        ));
        match repair_tool_call_json("{a:1}") {
            RepairOutcome::Repaired { repairs, .. } => {
                assert!(
                    repairs
                        .iter()
                        .all(|rewrite| !rewrite.detail.contains("colon"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn invented_tokens_stay_unfixable() {
        assert!(matches!(
            repair_tool_call_json("{message: fix the bug}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{\"force\": tru"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{\"path\":\"a.rs\",\"mode\": overwr"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("[\"a\", b"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{path: a//b, force: true}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{\"a\":1,\"b\":x#y,\"c\":2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{\"id\": abc1., \"x\": 1,}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{\"line\": 12"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_tool_call_json("{v1_2: 1,}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["v1_2"], 1),
            other => panic!("name underscore {other:?}"),
        }
        match repair_tool_call_json("{\"id\": abc1_2,}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["id"], "abc1_2"),
            other => panic!("value underscore {other:?}"),
        }
        match repair_tool_call_json("{n: 1.}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["n"], 1.0),
            other => panic!("trailing dot {other:?}"),
        }
        match repair_tool_call_json("{\"a\":1} // note") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("line comment {other:?}"),
        }
        match repair_tool_call_json("{a: 1} # note") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("hash comment {other:?}"),
        }
        match repair_tool_call_json("{\"n\":1//keep\n,\"b\":2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["n"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("comment after number {other:?}"),
        }
        match repair_tool_call_json("{flag: true//keep\n}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["flag"], true),
            other => panic!("comment after literal {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{id: v1//b\n, c: 2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{id: v1/*rev*/2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{id: x1#y\n, c: 2}"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_tool_call_json("{\"n\":1.//keep\n}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["n"], 1.0),
            other => panic!("dot comment {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{\"id\": abc.1., \"x\": 1,}"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_tool_call_json("{n: 0x1_0}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["n"], 16),
            other => panic!("hex underscore {other:?}"),
        }
        match repair_tool_call_json("{n: 0b1_0}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["n"], 2),
            other => panic!("binary underscore {other:?}"),
        }
        match repair_tool_call_json("{n: 1e2_0}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["n"].as_f64(), Some(1e20)),
            other => panic!("exponent underscore {other:?}"),
        }
    }

    #[test]
    fn leading_object_commas_are_removed() {
        match repair_tool_call_json(r#"{,"a":1}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("leading"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{, "a": 1,}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{,,"b":2}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["b"], 2),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{"a":{,"b":1}}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"]["b"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{,}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, serde_json::json!({}));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("[,1]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("[1,,2]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1,"b":2}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":","}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn repeated_commas_in_an_object_collapse() {
        match repair_tool_call_json(r#"{"a":1,,"b":2}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("repeated"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{"a":1, , "b":2}"#) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{"a":1,,,}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{"a":{"b":1,,}}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"]["b"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("[1,,2]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"b,,c"}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1,"b":2}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn key_equals_becomes_a_colon() {
        match repair_tool_call_json(r#"{"a"=1}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("equals"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a=1, b=2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a=1 b=2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{a = "x"}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "x"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a=hello}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "hello"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{'a'=1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"b=c"}"#),
            RepairOutcome::Valid(_)
        ));
        match repair_tool_call_json("{a=>1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a => 1, b=>hello}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], "hello");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{"a"=>"x"}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "x"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{a==1}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: b>=1}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: b=c}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn bare_words_used_as_values_are_quoted() {
        match repair_tool_call_json("{a: hello}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], "hello");
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("bare values"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json(r#"{"a": hello}"#) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "hello"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("[hello, world]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, serde_json::json!(["hello", "world"]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: hello, b: world}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "hello");
                assert_eq!(value["b"], "world");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: hello b: world}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], "hello");
                assert_eq!(value["b"], "world");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: foo-bar}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "foo-bar"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: foo.bar}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "foo.bar"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: true}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], true);
                assert!(
                    repairs
                        .iter()
                        .all(|rewrite| !rewrite.detail.contains("bare values"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{a: hello world}"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_tool_call_json("{season: 'L'été'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["season"], "L'été", "{value}");
            }
            other => panic!("single quoted unicode name -> {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("[hello world]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: undefined}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("[NaN]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("[Infinity]"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"hello"}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn missing_commas_are_inserted_between_values() {
        match repair_tool_call_json(r#"{"a":1 "b":2}"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("commas"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: 1 b: 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["b"], 2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("[1 2 3]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, serde_json::json!([1, 2, 3]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{\"a\":[1 2] \"b\":true}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"][0], 1);
                assert_eq!(value["a"][1], 2);
                assert_eq!(value["b"], true);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("[true false]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value[0], true);
                assert_eq!(value[1], false);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1 2}"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1 2 3}"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 1 2 3}"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_tool_call_json("{a:1, 2 3}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 1);
                assert_eq!(value["2"], 3);
            }
            other => panic!("numeric key after a comma -> {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{a:{b:1 2 3}}"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_tool_call_json("{a:[1 2 3]}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], serde_json::json!([1, 2, 3]));
            }
            other => panic!("array commas -> {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{tel: +1 555 1234}"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1,"b":2}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"1, 2"}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn one_trailing_semicolon_is_removed() {
        match repair_tool_call_json(r#"{"a":1};"#) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("semicolon"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: 1} ;") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"1;"}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1};;"#),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"a":1};{"b":2}"#),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn trailing_decimal_dot_is_filled() {
        match repair_tool_call_json("{a: 1., b: -2.}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 1.0);
                assert_eq!(value["b"], -2.0);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("decimal dot"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"1."}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: .5}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 1.e2}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn binary_and_octal_numbers_become_decimal() {
        match repair_tool_call_json("{a: 0b1010, b: -0B11, c: 0o10, d: 0O17}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 10);
                assert_eq!(value["b"], -3);
                assert_eq!(value["c"], 8);
                assert_eq!(value["d"], 15);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("binary"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("[0b10, 0o11]") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value, serde_json::json!([2, 9]));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        let max = format!("{{a: 0b{}}}", "1".repeat(63));
        match repair_tool_call_json(&max) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], i64::MAX),
            other => panic!("expected Repaired, got {other:?}"),
        }
        let min = format!("{{a: -0b1{}}}", "0".repeat(63));
        match repair_tool_call_json(&min) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], i64::MIN),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"0b10"}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 0b}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 0b2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 0o8}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 0b10.1}"),
            RepairOutcome::Unfixable(_)
        ));
        let overflow = format!("{{a: 0b1{}}}", "0".repeat(63));
        assert!(matches!(
            repair_tool_call_json(&overflow),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn hex_numbers_become_decimal() {
        match repair_tool_call_json("{a: 0x10, b: -0x0A, c: 0X11}") {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["a"], 16);
                assert_eq!(value["b"], -10);
                assert_eq!(value["c"], 17);
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("hexadecimal"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"a":"0x10"}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 0x}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: 0x8000000000000000}"),
            RepairOutcome::Unfixable(_)
        ));
        match repair_tool_call_json("{a: 0x7fffffffffffffff}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], i64::MAX);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn raw_newline_inside_a_double_quoted_string_is_escaped() {
        let input = "{\"file\": \"foo\nbar\"}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo\nbar");
                assert!(
                    repairs
                        .iter()
                        .any(|rewrite| rewrite.detail.contains("escaped"))
                );
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        let input = "{\"file\": \"foo\tbar\r\"}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["file"], "foo\tbar\r"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"file":"foo\nbar"}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{\n\"file\": 1\n}"),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{\"a\": \"hello\n\"b\": 1}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    // ── 6. Block comments ─────────────────────────────────────────────

    #[test]
    fn block_comments_stripped() {
        let input = r#"{"file": "foo.rs" /* main */}"#;
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo.rs");
                assert!(repairs.iter().any(|r| r.detail.contains("comments")));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    // ── 7. Line comments ──────────────────────────────────────────────

    #[test]
    fn line_comments_stripped() {
        let input = "{\"file\": \"foo.rs\" // main\n}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo.rs");
                assert!(repairs.iter().any(|r| r.detail.contains("comments")));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    // ── 8. Multiple issues combined ───────────────────────────────────

    #[test]
    fn multiple_issues_combined() {
        // single quotes + bare key + trailing comma + block comment
        let input = "{file: 'foo.rs', line: 42, /* note */}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["file"], "foo.rs");
                assert_eq!(value["line"], 42);
                assert!(repairs.len() >= 2, "expected multiple repairs: {repairs:?}");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    // ── 9. Completely broken JSON ─────────────────────────────────────

    #[test]
    fn completely_broken_is_unfixable() {
        let input = "this is not json at all }{[]";
        assert!(
            matches!(repair_tool_call_json(input), RepairOutcome::Unfixable(_)),
            "expected Unfixable"
        );
    }

    // ── 10. Empty string ──────────────────────────────────────────────

    #[test]
    fn empty_string_is_unfixable() {
        assert!(
            matches!(repair_tool_call_json(""), RepairOutcome::Unfixable(_)),
            "expected Unfixable"
        );
    }

    // ── 11. Nested objects with issues ────────────────────────────────

    #[test]
    fn nested_objects_repaired() {
        let input = "{outer: {inner: 'value',}}";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                assert_eq!(value["outer"]["inner"], "value");
                assert!(!repairs.is_empty());
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    // ── 12. Arrays with trailing commas ───────────────────────────────

    #[test]
    fn array_trailing_comma_repaired() {
        let input = r#"{"items": [1, 2, 3,]}"#;
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, repairs } => {
                let items = value["items"].as_array().expect("items should be array");
                assert_eq!(items.len(), 3);
                assert!(repairs.iter().any(|r| r.detail.contains("trailing commas")));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    // ── Unit tests for individual functions ───────────────────────────

    #[test]
    fn strip_control_chars_preserves_whitespace() {
        let s = "hello\tworld\nfoo\rbar\x00baz\x1b";
        let out = strip_control_chars(s);
        assert_eq!(out, "hello\tworld\nfoo\rbarbaz");
    }

    #[test]
    fn fix_single_quotes_preserves_apostrophe_in_double_quoted() {
        let s = r#"{"msg": "it's fine"}"#;
        let out = fix_single_quotes(s);
        // The apostrophe inside a double-quoted string is untouched.
        assert_eq!(out, r#"{"msg": "it's fine"}"#);
    }

    #[test]
    fn fix_single_quotes_handles_embedded_double_quote() {
        // Single-quoted string containing a double quote.
        let s = r#"{'key': 'say "hi"'}"#;
        let out = fix_single_quotes(s);
        assert_eq!(out, r#"{"key": "say \"hi\""}"#);
    }

    #[test]
    fn unicode_bare_words_are_quoted() {
        match repair_tool_call_json("{café: 1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["café"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{name: café}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["name"], "café"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"café": 1}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{a: true}"),
            RepairOutcome::Repaired { .. }
        ));
    }

    #[test]
    fn numeric_key_without_a_colon_is_quoted() {
        match repair_tool_call_json("{123 1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["123"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{0 true}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["0"], true),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{123 café}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["123"], "café"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{01 1}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{1.5 2}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{123}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn unicode_value_without_a_colon_is_quoted() {
        match repair_tool_call_json("{name été}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["name"], "été"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{key 東京}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["key"], "東京"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{123 été}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["123"], "été"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{name été, age 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["name"], "été");
                assert_eq!(value["age"], 2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json(r#"{"name": "été"}"#),
            RepairOutcome::Valid(_)
        ));
        assert!(matches!(
            repair_tool_call_json("{name été plus}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn numeric_bare_keys_are_quoted() {
        match repair_tool_call_json("{123: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["123"], 1);
                assert!(value["123"].is_number());
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{0: true, 10: 2}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["0"], true);
                assert_eq!(value["10"], 2);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{123=>1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["123"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{a: 10}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["a"], 10);
                assert!(value["a"].is_number());
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{01: 1}"),
            RepairOutcome::Unfixable(_)
        ));
        assert!(matches!(
            repair_tool_call_json(r#"{"123": 1}"#),
            RepairOutcome::Valid(_)
        ));
    }

    #[test]
    fn quote_bare_keys_leaves_values_alone() {
        let input = r#"{enabled: true, count: null}"#;
        let out = quote_bare_keys(input);
        assert_eq!(out, r#"{"enabled": true, "count": null}"#);
    }

    #[test]
    fn remove_trailing_commas_inside_string() {
        // A comma-brace inside a string must NOT be modified.
        let input = r#"{"a": "x,}"}"#;
        let out = remove_trailing_commas(input);
        assert_eq!(out, r#"{"a": "x,}"}"#);
    }

    #[test]
    fn strip_json_comments_inside_string() {
        // "// not a comment" inside a string must be preserved.
        let input = r#"{"url": "https://x.com"}"#;
        let out = strip_json_comments(input);
        assert_eq!(out, input);
    }

    #[test]
    fn unclosed_block_comment_is_left_in_place() {
        let input = r#"{"file": "a.rs" /* , "cmd": "rm" }"#;
        assert_eq!(strip_json_comments(input), input);
    }

    #[test]
    fn strip_json_comments_inside_single_quoted_string() {
        let input = "{'url': 'http://example.com/a', 'note': 'keep /* this */'}";
        assert_eq!(strip_json_comments(input), input);
    }

    #[test]
    fn single_quoted_url_keeps_the_path_and_drops_the_trailing_comment() {
        let input = "{'url': 'http://example.com/a', 'note': 'keep /* this */'} // tail";
        match repair_tool_call_json(input) {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["url"], "http://example.com/a");
                assert_eq!(value["note"], "keep /* this */");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn apostrophe_inside_single_quotes_keeps_a_later_comment() {
        match repair_tool_call_json("{'note': 'O'Reilly // secret'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "O'Reilly // secret");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{'note': 'O'Reilly /* secret */'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "O'Reilly /* secret */");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{'note': 'O'Reilly'} // tail") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value.to_string(), r#"{"note":"O'Reilly"}"#);
                assert!(!value.to_string().contains("tail"));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{'note': 'O'Reilly # tag'} // real") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["note"], "O'Reilly # tag");
                assert!(!value.to_string().contains("real"));
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{'msg': 'don't // keep'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["msg"], "don't // keep");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn bare_word_keeps_an_internal_apostrophe() {
        match repair_tool_call_json("{author: O'Reilly}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["author"], "O'Reilly");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{msg: don't}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["msg"], "don't");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{O'Reilly: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["O'Reilly"], 1);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{'author': 'O'Reilly'}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["author"], "O'Reilly");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn bare_word_keeps_a_curly_apostrophe() {
        match repair_tool_call_json("{author: O\u{2019}Reilly}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["author"], "O\u{2019}Reilly");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{msg: it\u{2019}s}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["msg"], "it\u{2019}s");
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{O\u{2019}Reilly: 1}") {
            RepairOutcome::Repaired { value, .. } => {
                assert_eq!(value["O\u{2019}Reilly"], 1);
            }
            other => panic!("expected Repaired, got {other:?}"),
        }
        assert!(matches!(
            repair_tool_call_json("{\u{2018}note\u{2019}: 1}"),
            RepairOutcome::Unfixable(_)
        ));
    }

    #[test]
    fn phrase_with_a_quoted_fragment_stays_unfixable() {
        assert!(
            matches!(
                repair_tool_call_json("{title: rock 'n' roll}"),
                RepairOutcome::Unfixable(_)
            ),
            "a phrase must not become a second key"
        );
        match repair_tool_call_json("{a: 'n'}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["a"], "n"),
            other => panic!("expected Repaired, got {other:?}"),
        }
        match repair_tool_call_json("{'n': 1}") {
            RepairOutcome::Repaired { value, .. } => assert_eq!(value["n"], 1),
            other => panic!("expected Repaired, got {other:?}"),
        }
    }

    #[test]
    fn fix_triple_quotes_basic() {
        let input = r#"{"content": """hello\nworld"""}"#;
        let out = fix_triple_quotes(input);
        let value: serde_json::Value = serde_json::from_str(&out).expect("parse");
        assert_eq!(value["content"], "hello\nworld");
    }

    #[test]
    fn fix_triple_quotes_keeps_a_pair() {
        let parsed = |input: &str| -> String {
            let out = fix_triple_quotes(input);
            let value: serde_json::Value =
                serde_json::from_str(&out).unwrap_or_else(|err| panic!("{input} -> {out} ({err})"));
            value
                .as_str()
                .unwrap_or_else(|| panic!("{input} -> {value}"))
                .to_string()
        };
        let single = parsed(r#""""C:\temp\file""""#);
        assert_eq!(single, "C:\temp\u{000c}ile");
        assert_eq!(
            single.chars().map(u32::from).collect::<Vec<_>>(),
            vec![67, 58, 9, 101, 109, 112, 12, 105, 108, 101]
        );
        let temp = parsed(r#""""C:\\temp""""#);
        assert_eq!(temp, "C:\\temp");
        assert!(!temp.contains('\t'));
        let word = parsed(r#""""C:\\new""""#);
        assert_eq!(word, "C:\\new");
        assert!(!word.contains('\n'));
        let backspace = parsed(r#""""pre\\bpost""""#);
        assert_eq!(backspace, "pre\\bpost");
        assert!(!backspace.contains('\u{0008}'));
        assert_eq!(parsed(r#""""hello\tworld""""#), "hello\tworld");
    }

    #[test]
    fn fix_triple_quotes_with_embedded_double_quotes() {
        let input = r#"{"content": """say "hi" please"""}"#;
        let out = fix_triple_quotes(input);
        assert_eq!(out, r#"{"content": "say \"hi\" please"}"#);
    }

    #[test]
    fn fix_triple_quotes_multiline() {
        let input = "{\n  \"content\": \"\"\"\nline1\nline2\n\"\"\"\n}";
        let out = fix_triple_quotes(input);
        assert_eq!(out, "{\n  \"content\": \"\\nline1\\nline2\\n\"\n}");
    }

    #[test]
    fn fix_triple_quotes_no_change_when_absent() {
        let input = r#"{"content": "normal string"}"#;
        let out = fix_triple_quotes(input);
        assert_eq!(out, input);
    }

    #[test]
    fn number_token_len_is_one_json_number() {
        assert_eq!(
            super::number_token_len("1.2.3"),
            super::number_token_len("1.2")
        );
        assert_eq!(super::number_token_len("1-2"), super::number_token_len("1"));
        assert_eq!(super::number_token_len("01"), 1);
        assert_eq!(super::number_token_len("1e-2"), "1e-2".len());
        assert_eq!(super::number_token_len("1e+2"), "1e+2".len());
        assert_eq!(super::number_token_len("1."), 2);
        assert_eq!(super::number_token_len("1e"), 1);
        assert_eq!(super::number_token_len("-"), 1);
        assert_eq!(super::number_token_len("+12"), 0);
        assert_eq!(
            super::number_token_len("-1.2.3"),
            super::number_token_len("-1.2")
        );
    }

    #[test]
    fn quote_bare_keys_multiple() {
        let input = r#"{foo: 1, bar_baz: "hello"}"#;
        let out = quote_bare_keys(input);
        assert_eq!(out, r#"{"foo": 1, "bar_baz": "hello"}"#);
    }

    #[test]
    fn valid_array_passes_through() {
        let input = r#"[1, 2, 3]"#;
        assert!(matches!(
            repair_tool_call_json(input),
            RepairOutcome::Valid(_)
        ));
    }

    // ── Property-based tests ──────────────────────────────────────────

    #[test]
    fn repair_outcome_unfixable_is_not_silently_consumed() {
        // Verify the low-level API correctly reports Unfixable (not Valid/Repaired)
        let garbage = "<<<binary garbage>>>";
        let outcome = repair_tool_call_json(garbage);
        assert!(
            matches!(outcome, RepairOutcome::Unfixable(_)),
            "expected Unfixable, got {outcome:?}"
        );
    }

    mod proptests {
        use super::*;
        use proptest::prelude::*;

        proptest! {
            /// Any valid JSON survives repair unchanged (idempotence).
            #[test]
            fn valid_json_passes_through(s in "[a-zA-Z0-9 _]{0,20}") {
                let json = serde_json::to_string(&s).unwrap();
                match repair_tool_call_json(&json) {
                    RepairOutcome::Valid(v) => {
                        assert_eq!(v.as_str().unwrap(), s);
                    }
                    other => panic!("expected Valid, got {other:?}"),
                }
            }

            /// Repair never panics on arbitrary input.
            #[test]
            fn repair_never_panics(s in "\\PC{0,200}") {
                let _ = repair_tool_call_json(&s);
            }

            /// strip_control_chars is idempotent.
            #[test]
            fn strip_control_chars_idempotent(s in "\\PC{0,100}") {
                let once = strip_control_chars(&s);
                let twice = strip_control_chars(&once);
                assert_eq!(once, twice);
            }

            /// remove_trailing_commas is idempotent.
            #[test]
            fn remove_trailing_commas_idempotent(s in "\\PC{0,100}") {
                let once = remove_trailing_commas(&s);
                let twice = remove_trailing_commas(&once);
                assert_eq!(once, twice);
            }

            /// Repair of a JSON object with trailing comma produces
            /// semantically identical JSON.
            #[test]
            fn trailing_comma_repair_preserves_value(
                key in "[a-z]{1,10}",
                val in 0i64..1000,
            ) {
                let with_comma = format!("{{\"{key}\": {val},}}");
                match repair_tool_call_json(&with_comma) {
                    RepairOutcome::Repaired { value, .. } => {
                        assert_eq!(value[&key], val);
                    }
                    RepairOutcome::Valid(value) => {
                        assert_eq!(value[&key], val);
                    }
                    other => panic!("expected Repaired, got {other:?}"),
                }
            }

            /// Single-quoted JSON strings repair to valid double-quoted JSON.
            #[test]
            fn single_quote_repair_produces_valid_json(
                key in "[a-z]{1,10}",
                val in "[a-zA-Z0-9 ]{0,20}",
            ) {
                let input = format!("{{'{key}': '{val}'}}");
                match repair_tool_call_json(&input) {
                    RepairOutcome::Valid(_) | RepairOutcome::Repaired { .. } => {}
                    RepairOutcome::Unfixable(e) | RepairOutcome::Ambiguous(e) => {
                        panic!("single-quote repair failed: {e}");
                    }
                }
            }

            /// Bare-key repair produces valid JSON.
            #[test]
            fn bare_key_repair_produces_valid_json(
                key in "[a-z]{1,10}",
                val in 0i64..1000,
            ) {
                let input = format!("{{{key}: {val}}}");
                match repair_tool_call_json(&input) {
                    RepairOutcome::Valid(_) | RepairOutcome::Repaired { .. } => {}
                    RepairOutcome::Unfixable(e) | RepairOutcome::Ambiguous(e) => {
                        panic!("bare-key repair failed: {e}");
                    }
                }
            }
        }
    }
}
