//! Arch's bounded, declarative SKILL.md subset. No includes or executable hooks.
use crate::tools::Capability;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MAX_MARKDOWN: usize = 64 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub project_id: String,
    pub session_id: String,
    pub skill_id: String,
    pub grant_ids: Vec<String>,
    pub ttl_seconds: i32,
}

#[derive(Debug)]
pub struct Document<'a> {
    pub name: &'a str,
    pub version: &'a str,
    pub description: &'a str,
    pub tools: Vec<Capability>,
    pub body: &'a str,
}

// One unquoted line or a literal wrapped in matching quotes. Do not interpret
// YAML tags, aliases, collections or escape sequences as authority.
fn scalar(value: &str) -> Option<&str> {
    let s = value.trim();
    if s.is_empty() || s.chars().any(char::is_control) {
        return None;
    }
    let text = match s.chars().next()? {
        q @ ('"' | '\'') => {
            let inner = s.strip_prefix(q)?.strip_suffix(q)?;
            if inner.contains(q) || (q == '"' && inner.contains('\\')) {
                return None;
            }
            inner
        }
        '!' | '&' | '*' | '[' | '{' | '>' | '|' | '#' => return None,
        _ => s,
    };
    (!text.trim().is_empty()).then_some(text)
}

pub fn parse(markdown: &str) -> Option<Document<'_>> {
    if markdown.len() > MAX_MARKDOWN || markdown.contains('\0') {
        return None;
    }
    let mut lines = markdown.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end_matches(['\r', '\n']) != "---" {
        return None;
    }
    let mut fields = BTreeMap::new();
    let mut offset = first.len();
    loop {
        let raw = lines.next()?;
        offset += raw.len();
        if offset > 4096 {
            return None;
        }
        let s = raw.trim_end_matches(['\r', '\n']);
        if s == "---" {
            break;
        }
        let (key, value) = s.split_once(':')?;
        if !matches!(key, "name" | "version" | "description" | "allowed-tools")
            || fields.insert(key, scalar(value)?).is_some()
        {
            return None;
        }
    }
    let body = &markdown[offset..];
    if body.trim().is_empty() {
        return None;
    }
    let name = *fields.get("name")?;
    if name.len() > 64
        || name.starts_with('-')
        || name.ends_with('-')
        || name.contains("--")
        || !name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    {
        return None;
    }
    let version = fields.get("version").copied().unwrap_or("1.0.0");
    let mut parts = version.split('.');
    for _ in 0..3 {
        let n = parts.next()?;
        if n.parse::<u32>().ok()?.to_string() != n {
            return None;
        }
    }
    let description = *fields.get("description")?;
    if parts.next().is_some() || description.len() > 1024 {
        return None;
    }
    let mut tools = Vec::new();
    if let Some(names) = fields.get("allowed-tools") {
        for name in names.split_ascii_whitespace() {
            let capability = Capability::from_name(name)?;
            if tools.contains(&capability) {
                return None;
            }
            tools.push(capability);
        }
        if tools.is_empty() {
            return None;
        }
    }
    Some(Document {
        name,
        version,
        description,
        tools,
        body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_is_literal_and_tools_default_to_none() {
        let raw = "---\r\nname: brief\r\ndescription: '市場: 調查'\r\n---\r\n# 方法\r\n---\r\n";
        let doc = parse(raw).unwrap();
        assert_eq!(doc.body, "# 方法\r\n---\r\n");
        assert_eq!(doc.version, "1.0.0");
        assert!(doc.tools.is_empty());
    }

    #[test]
    fn reject_unrecognized_or_ambiguous_authority() {
        for header in [
            "name: other",
            "allowed-tools: shell.exec",
            "allowed-tools: cost.quote cost.quote",
            "version: latest",
            "version: 01.0.0",
            "allowed-tools: [cost.quote]",
            "role: owner",
            "description: again",
        ] {
            assert!(
                parse(&format!(
                    "---\nname: brief\ndescription: test\n{header}\n---\nbody"
                ))
                .is_none()
            );
        }
        for raw in [
            "---\nname: x\ndescription: test\nbody",
            "---\nname: x\ndescription: test\n---\n ",
            "---\nname: a--b\ndescription: test\n---\nbody",
        ] {
            assert!(parse(raw).is_none());
        }
    }
}
