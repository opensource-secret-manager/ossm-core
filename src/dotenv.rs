//! Minimal `.env` reader for `ossm import`: `KEY=VALUE` lines, optional `export `,
//! single/double quotes, `#` comments. Values are never printed by callers.

pub struct Var {
    pub key: String,
    pub value: String,
}

pub fn parse(text: &str) -> Vec<Var> {
    let mut vars = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").map(str::trim_start).unwrap_or(line);
        let Some((key, raw)) = line.split_once('=') else { continue };
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')) {
            continue;
        }
        let raw = raw.trim();
        let value = match raw.chars().next() {
            Some(q @ ('"' | '\'')) => match raw[1..].find(q) {
                Some(end) => raw[1..1 + end].to_string(),
                None => raw.to_string(),
            },
            _ => match raw.find(" #") {
                Some(i) => raw[..i].trim_end().to_string(),
                None => raw.to_string(),
            },
        };
        if value.is_empty() {
            continue;
        }
        vars.push(Var { key: key.to_string(), value });
    }
    vars
}

/// Why a value is not suggested for registration (None = looks like a secret).
/// Registering values like `3000` or `true` would replace them everywhere in the project.
pub fn not_suggested(value: &str) -> Option<&'static str> {
    if value.contains(['\t', '\n', '\r']) {
        return Some("invalid");
    }
    let v = value.trim();
    if !v.is_empty() && v.parse::<f64>().is_ok() {
        return Some("number");
    }
    if ["true", "false", "yes", "no", "on", "off"].iter().any(|b| v.eq_ignore_ascii_case(b)) {
        return Some("boolean");
    }
    if value.chars().count() < 6 {
        return Some("short");
    }
    None
}
