use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

static DOUBLE_DOUBLE_QUOTES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("\"\"([^\"]+)\"\"").unwrap());
static QUOTE_BETWEEN_LETTERS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"([a-zA-Z])"([a-zA-Z])"#).unwrap());

pub fn extract_text(item: &Value) -> String {
    match item {
        Value::String(value) => value.clone(),
        Value::Array(items) => {
            let is_list = items.len() > 1
                && items.iter().all(|item| {
                    item.as_object()
                        .and_then(|object| object.get("tag"))
                        .and_then(Value::as_str)
                        .is_some_and(|tag| matches!(tag, "li" | "ul" | "ol"))
                });
            let parts: Vec<String> = items
                .iter()
                .map(extract_text)
                .map(|text| text.trim().to_string())
                .filter(|text| !text.is_empty())
                .collect();
            parts.join(if is_list { "; " } else { " " })
        }
        Value::Object(object) => {
            if let Some(value) = object.get("text") {
                return extract_text(value);
            }
            if let Some(value) = object.get("content") {
                return extract_text(value);
            }
            String::new()
        }
        _ => String::new(),
    }
}

fn split_glosses(value: &str) -> Vec<String> {
    let chars: Vec<char> = value.chars().collect();
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut string_char = '\0';
    let mut brackets = 0i32;
    let mut braces = 0i32;
    let mut index = 0;

    while index < chars.len() {
        let ch = chars[index];
        let next = chars.get(index + 1).copied();
        if in_string {
            if ch == '\\' {
                current.push(ch);
                if let Some(next) = next {
                    current.push(next);
                    index += 1;
                }
                index += 1;
                continue;
            }
            if ch == string_char {
                let prev = index
                    .checked_sub(1)
                    .and_then(|previous| chars.get(previous))
                    .copied()
                    .unwrap_or('\0');
                if prev.is_ascii_alphabetic() && next.is_some_and(|next| next.is_ascii_alphabetic())
                {
                    current.push(ch);
                    index += 1;
                    continue;
                }
                in_string = false;
            }
            current.push(ch);
        } else if (ch == '"' || ch == '\'') && (braces > 0 || brackets > 0) {
            in_string = true;
            string_char = ch;
            current.push(ch);
        } else if ch == '{' {
            braces += 1;
            current.push(ch);
        } else if ch == '}' {
            braces -= 1;
            current.push(ch);
        } else if ch == '[' {
            brackets += 1;
            current.push(ch);
        } else if ch == ']' {
            brackets -= 1;
            current.push(ch);
        } else if ch == ';' && braces == 0 && brackets == 0 {
            result.push(std::mem::take(&mut current));
            if next == Some(' ') {
                index += 1;
            }
        } else {
            current.push(ch);
        }
        index += 1;
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
        .into_iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

fn python_repr_to_json(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut result = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut index = 0;
    while index < chars.len() {
        let ch = chars[index];
        let prev = index
            .checked_sub(1)
            .and_then(|previous| chars.get(previous))
            .copied()
            .unwrap_or('\0');
        if in_single {
            if ch == '\'' && prev != '\\' {
                in_single = false;
                result.push('"');
            } else if ch == '\\' && chars.get(index + 1) == Some(&'\'') {
                result.push('\'');
                index += 1;
            } else if ch == '"' {
                if result.ends_with('\\') {
                    result.push('"');
                } else {
                    result.push_str("\\\"");
                }
            } else {
                result.push(ch);
            }
        } else if in_double {
            if ch == '"' && prev != '\\' {
                in_double = false;
            }
            result.push(ch);
        } else if ch == '\'' {
            in_single = true;
            result.push('"');
        } else if ch == '"' {
            in_double = true;
            result.push(ch);
        } else if chars.get(index..index + 4) == Some(&['T', 'r', 'u', 'e']) {
            result.push_str("true");
            index += 3;
        } else if chars.get(index..index + 5) == Some(&['F', 'a', 'l', 's', 'e']) {
            result.push_str("false");
            index += 4;
        } else if chars.get(index..index + 4) == Some(&['N', 'o', 'n', 'e']) {
            result.push_str("null");
            index += 3;
        } else {
            result.push(ch);
        }
        index += 1;
    }
    result
}

fn fix_json_quotes(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    let mut result = String::new();
    for (index, ch) in chars.iter().copied().enumerate() {
        if ch == '"' {
            if index > 0 && chars[index - 1] == '\\' {
                result.push('"');
                continue;
            }
            let prev = chars[..index]
                .iter()
                .rev()
                .copied()
                .find(|ch| !matches!(ch, ' ' | '\n' | '\r' | '\t'))
                .unwrap_or('\0');
            let next = chars[index + 1..]
                .iter()
                .copied()
                .find(|ch| !matches!(ch, ' ' | '\n' | '\r' | '\t'))
                .unwrap_or('\0');
            let is_structural_start = prev == '\0' || matches!(prev, '{' | '[' | ':' | ',');
            let is_structural_end = next == '\0' || matches!(next, '}' | ']' | ':' | ',');
            if !is_structural_start && !is_structural_end {
                result.push_str("\\\"");
            } else {
                result.push('"');
            }
        } else {
            result.push(ch);
        }
    }
    result
}

fn parse_json_gloss(json: &str) -> Option<String> {
    let parsed: Value = serde_json::from_str(json).ok()?;
    if let Value::Array(items) = &parsed {
        return Some(
            items
                .iter()
                .map(extract_text)
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("; "),
        );
    }
    Some(extract_text(&parsed))
}

pub fn parse_gloss(gloss: &str) -> String {
    if gloss.is_empty() || (!gloss.contains('{') && !gloss.contains('[')) {
        return gloss.to_string();
    }
    let parsed_segments: Vec<String> = split_glosses(gloss)
        .into_iter()
        .map(|segment| {
            let trimmed = segment.trim();
            if !trimmed.starts_with('[') && !trimmed.starts_with('{') {
                return trimmed.to_string();
            }
            let mut json = DOUBLE_DOUBLE_QUOTES
                .replace_all(trimmed, |captures: &regex::Captures| {
                    format!("\"{}\"", &captures[1])
                })
                .into_owned();
            for _ in 0..2 {
                json = QUOTE_BETWEEN_LETTERS
                    .replace_all(&json, |captures: &regex::Captures| {
                        format!("{}\\\"{}", &captures[1], &captures[2])
                    })
                    .into_owned();
            }
            json = fix_json_quotes(&json);
            parse_json_gloss(&json)
                .or_else(|| parse_json_gloss(&python_repr_to_json(&json)))
                .unwrap_or_else(|| trimmed.to_string())
        })
        .filter(|segment| !segment.is_empty())
        .collect();
    parsed_segments.join("; ")
}
