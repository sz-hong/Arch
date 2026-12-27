//! The workspace can declare data, never SQL, credentials or network endpoints.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Schema {
    pub models: Vec<Model>,
    pub grants: Vec<Grant>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Model {
    pub name: String,
    pub fields: Vec<Field>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}
#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub role: String,
    pub model: String,
    pub access: String,
}
pub fn identifier(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
        && !matches!(
            s,
            "id" | "revision"
                | "xmin"
                | "xmax"
                | "ctid"
                | "tableoid"
                | "cmin"
                | "cmax"
                | "schema"
                | "constructor"
                | "prototype"
        )
}
impl Schema {
    pub fn access(&self, role: &str, model: &str) -> Option<&str> {
        self.grants
            .iter()
            .find(|g| g.role == role && g.model == model)
            .map(|g| g.access.as_str())
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=8).contains(&self.models.len()) || !(1..=64).contains(&self.grants.len()) {
            return Err("invalid_backend");
        }
        let mut names = BTreeSet::new();
        for m in &self.models {
            if !identifier(&m.name) || !(1..=12).contains(&m.fields.len()) {
                return Err("invalid_model");
            }
            let mut seen = BTreeSet::new();
            for f in &m.fields {
                if !identifier(&f.name) || !seen.insert(&f.name) {
                    return Err("invalid_field");
                }
                match (f.kind.as_str(), &f.target) {
                    ("text" | "integer" | "boolean", None) => (),
                    ("ref", Some(t)) if names.contains(t) => (),
                    ("ref", _) => return Err("invalid_relation"),
                    _ => return Err("invalid_field"),
                }
            }
            if !names.insert(&m.name) {
                return Err("invalid_model");
            }
        }
        let mut pairs = BTreeSet::new();
        for g in &self.grants {
            if !identifier(&g.role)
                || !names.contains(&g.model)
                || !pairs.insert((&g.role, &g.model))
                || !matches!(g.access.as_str(), "read" | "write" | "manage")
            {
                return Err("invalid_grant");
            }
            let m = self.models.iter().find(|m| m.name == g.model).unwrap();
            if m.fields
                .iter()
                .filter_map(|f| f.target.as_ref())
                .any(|t| self.access(&g.role, t).is_none())
            {
                return Err("invalid_grant");
            }
        }
        Ok(())
    }
}

// Short design notation. Only explicit, unambiguous aliases are repaired.
pub fn design(input: &str) -> Result<serde_json::Value, &'static str> {
    if input.len() > 2048 {
        return Err("invalid_model");
    }
    let mut schema = Schema {
        models: vec![],
        grants: vec![],
    };
    let mut repairs = vec![];
    for line in input.lines() {
        let mut words = line.split_whitespace();
        let Some(name) = words.next() else { continue };
        let mut fields = vec![];
        for word in words {
            let optional = word.ends_with('?');
            let item = word.strip_suffix('?').unwrap_or(word);
            let (key, raw) = item.split_once(':').unwrap_or((item, ""));
            let target = if let Some(t) = raw.strip_prefix('@') {
                Some(t.to_owned())
            } else if raw.is_empty() {
                key.strip_suffix("_id").map(str::to_owned)
            } else {
                None
            };
            let kind = match raw {
                _ if target.is_some() => "ref",
                "" | "string" => "text",
                "int" => "integer",
                "bool" => "boolean",
                v => v,
            };
            if !raw.is_empty() && kind != raw && target.is_none() {
                repairs.push(format!("{name}.{key} · {raw} → {kind}"))
            }
            fields.push(Field {
                name: key.into(),
                kind: kind.into(),
                required: !optional,
                target,
            });
        }
        schema.models.push(Model {
            name: name.into(),
            fields,
        });
        for (role, access) in [("viewer", "read"), ("editor", "manage")] {
            schema.grants.push(Grant {
                role: role.into(),
                model: name.into(),
                access: access.into(),
            });
        }
    }
    schema.validate()?;
    Ok(serde_json::json!({"schema":schema,"repairs":repairs}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn design_links_and_validates() {
        let v = design("client name\nticket title client_id paid:bool?").unwrap();
        assert_eq!(v["schema"]["models"][1]["fields"][1]["target"], "client");
        assert_eq!(v["repairs"].as_array().unwrap().len(), 1);
        for bad in [
            "client id",
            "client name name",
            "customer missing_id",
            "x value:float",
            "a; key",
            "a key\na data",
        ] {
            assert!(design(bad).is_err());
        }
    }
    #[test]
    fn reference_permissions() {
        let mut s: Schema = serde_json::from_value(
            design("client name\nticket client_id").unwrap()["schema"].take(),
        )
        .unwrap();
        s.grants.remove(0);
        assert_eq!(s.validate(), Err("invalid_grant"));
    }
}
