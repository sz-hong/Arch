//! Treat even the output of a successful React test as untrusted data.
use super::{Bundle, Failure, MANIFEST, Manifest, Value, path_ok, text_ok};
use std::collections::BTreeSet;

pub(super) const ENGINE: &str = "react-vite-v1";

pub(super) fn action(s: &str) -> bool {
    (1..=48).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphabetic()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
impl Manifest {
    pub(super) fn check_frontend(&self) -> Result<(), Failure> {
        if self.runtime != ENGINE {
            return if self.npm.is_empty() && self.style.is_none() {
                Ok(())
            } else {
                Err(MANIFEST)
            };
        }
        let mut files = BTreeSet::new();
        if self
            .modules
            .iter()
            .any(|path| !files.insert(path.to_ascii_lowercase()))
            || self.web.is_some()
            || !self.dependencies.is_empty()
            || self.npm.get("react").map(String::as_str) != Some("19.3.1")
            || self.npm.iter().any(|(k, v)| {
                !matches!(
                    (k.as_str(), v.as_str()),
                    ("react", "19.3.1") | ("clsx", "2.1.1")
                )
            })
            || self.style.as_ref().is_some_and(|p| {
                !path_ok(p)
                    || !p.ends_with(".css")
                    || !p.starts_with("src/")
                    || p.matches('/').count() != 1
                    || super::module_name(p).is_err()
            })
            || self
                .modules
                .iter()
                .any(|p| p.rsplit_once('/').map(|(dir, _)| dir) != Some("src"))
            || self.tests.iter().any(|t| {
                !t.input.as_array().is_some_and(|steps| {
                    steps.len() <= 32 && steps.iter().all(|s| s.as_str().is_some_and(action))
                }) || !t
                    .expected
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.len() <= 240 && text_ok(s).is_ok())
            })
        {
            return Err(MANIFEST);
        }
        Ok(())
    }
}
pub(super) fn style_ok(css: &str) -> bool {
    let lower = css.to_ascii_lowercase().replace("@media", "");
    text_ok(css).is_ok()
        && !lower.contains(['<', '>', '\\', '@'])
        && ![
            "url",
            "image(",
            "image-set",
            "/*",
            "expression",
            "-moz-binding",
        ]
        .iter()
        .any(|p| lower.contains(p))
}
fn node(v: &Value, depth: usize, actions: &mut BTreeSet<String>, text: &mut String) -> Option<()> {
    if depth > 24 {
        return None;
    }
    if let Some(s) = v.as_str() {
        text.push_str(s);
        return Some(());
    }
    let fields = v.as_object()?;
    if !fields.keys().all(|k| {
        matches!(
            k.as_str(),
            "tag" | "children" | "className" | "label" | "action" | "disabled"
        )
    }) || !matches!(
        v["tag"].as_str()?,
        "div"
            | "p"
            | "span"
            | "main"
            | "article"
            | "aside"
            | "header"
            | "footer"
            | "section"
            | "nav"
            | "button"
            | "ul"
            | "ol"
            | "li"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "strong"
            | "b"
            | "small"
            | "em"
            | "i"
            | "code"
            | "pre"
            | "output"
            | "br"
            | "hr"
            | "time"
            | "dl"
            | "dt"
            | "dd"
            | "table"
            | "thead"
            | "tbody"
            | "tr"
            | "th"
            | "td"
    ) || !v["disabled"].is_boolean()
        || ["className", "label"].iter().any(|k| {
            fields
                .get(*k)
                .is_some_and(|s| s.as_str().is_none_or(|v| v.len() > 240))
        })
    {
        return None;
    }
    if let Some(a) = fields.get("action") {
        let key = a.as_str()?;
        if v["tag"] != "button" || !action(key) || !actions.insert(key.to_owned()) {
            return None;
        }
    }
    for child in v["children"].as_array()? {
        node(child, depth + 1, actions, text)?;
    }
    Some(())
}
pub(super) fn inspect(tree: &Value) -> Option<String> {
    let mut text = String::new();
    let mut actions = BTreeSet::new();
    for root in tree.as_array()? {
        node(root, 0, &mut actions, &mut text)?;
    }
    (!text.trim().is_empty() && text_ok(&tree.to_string()).is_ok()).then_some(text)
}
impl Bundle {
    pub(super) fn frontend(&self) -> bool {
        self.manifest.runtime == ENGINE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn allow_only_pinned_react_and_project_sources() {
        let text = include_str!("../../../../../examples/frontend/arch.json");
        assert!(Manifest::parse(text).is_ok());
        for (from, to) in [
            ("19.3.1", "^19.3.1"),
            ("src/menu.ts", "../menu.ts"),
            ("src/App.tsx", "vendor/App.tsx"),
            ("clsx", "custom"),
            ("latte", "do()"),
            ("theme.css", "theme.js"),
        ] {
            assert!(Manifest::parse(&text.replace(from, to)).is_err(), "{to}");
        }
        assert!(style_ok("@media(max-width:560px){body{margin:0}}"));
        for css in [
            "@import 'test';",
            "body{background:URL(test)}",
            "a{color:var(--\\78)}",
            "</style>",
            "p{background:image-set('x' 1x)}",
        ] {
            assert!(!style_ok(css));
        }
    }

    #[test]
    fn reject_active_content_or_ambiguous_action_targets() {
        let button = json!({"tag":"button","action":"go","disabled":false,"children":["加入"]});
        assert_eq!(inspect(&json!([button])).as_deref(), Some("加入"));
        assert!(inspect(&json!([button, button])).is_none());
        for (key, value) in [
            ("tag", "script"),
            ("tag", "iframe"),
            ("onclick", "x"),
            ("action", "../run"),
            ("src", "x"),
        ] {
            let mut el = button.clone();
            el[key] = json!(value);
            assert!(inspect(&json!([el])).is_none());
        }
    }
}
