//! Owner-reviewed local evidence. Neither model replies nor retrieved text can
//! create an entry, grant access, or choose a different agent.
use crate::{context::sensitive, profile::identifier};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Default, Deserialize, Serialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    #[default]
    Session,
    Department,
    Project,
    Company,
}
impl Visibility {
    pub fn name(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Department => "department",
            Self::Project => "project",
            Self::Company => "company",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    Supports,
    Contradicts,
    Related,
}
impl Relation {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Supports => "supports",
            Self::Contradicts => "contradicts",
            Self::Related => "related",
        }
    }
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub target_id: String,
    pub relation: Relation,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Publication {
    pub project_id: String,
    pub session_id: String,
    pub text: String,
    #[serde(default)]
    pub visibility: Visibility,
    #[serde(default)]
    pub confirm_company_share: bool,
    pub run_id: Option<String>,
    pub supersedes: Option<String>,
    #[serde(default)]
    pub links: Vec<Link>,
}
impl Publication {
    pub fn validate(&self) -> Result<(), &'static str> {
        let mut targets = BTreeSet::new();
        if self.text.trim().is_empty()
            || self.text.len() > 1024
            || self.text.contains('\0')
            || self.links.len() > 8
            || self.links.iter().any(|link| {
                !identifier(&link.target_id, 128)
                    || !targets.insert(&link.target_id)
                    || Some(&link.target_id) == self.supersedes.as_ref()
            })
            || self
                .run_id
                .iter()
                .chain(self.supersedes.iter())
                .any(|id| !identifier(id, 128))
        {
            return Err("invalid_request");
        }
        if self.run_id.is_some() && self.visibility != Visibility::Session
            || (self.visibility == Visibility::Company) != self.confirm_company_share
        {
            return Err("memory_denied");
        }
        if sensitive(&self.text) {
            return Err("sensitive_input");
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Search {
    pub project_id: String,
    pub session_id: String,
    pub query: String,
    pub visibility: Option<Visibility>,
    pub hops: Option<u8>,
    pub limit: Option<u8>,
    pub semantic: Option<bool>,
}

impl Search {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.query.trim().is_empty()
            || self.query.len() > 256
            || self.query.contains('\0')
            || self.hops.unwrap_or(2) > 2
            || !(1..=16).contains(&self.limit.unwrap_or(8))
        {
            return Err("invalid_request");
        }
        if sensitive(&self.query) {
            return Err("sensitive_input");
        }
        Ok(())
    }
}

// Simple, deterministic segmentation for Han text and Latin identifiers.
// Only alphanumeric tokens can enter the PostgreSQL tsquery expression.
pub fn terms(text: &str) -> BTreeSet<String> {
    let mut words = BTreeSet::new();
    let mut word = String::new();
    let mut han = None;
    for c in text.chars().chain([' ']) {
        if matches!(c,'\u{3400}'..='\u{9fff}'|'\u{20000}'..='\u{323af}') {
            if !word.is_empty() {
                words.insert(std::mem::take(&mut word));
            }
            if let Some(prev) = han {
                words.insert(format!("{prev}{c}"));
            }
            han = Some(c);
        } else {
            han = None;
            if c.is_alphanumeric() {
                word.push(c.to_ascii_lowercase())
            } else if !word.is_empty() {
                words.insert(std::mem::take(&mut word));
            }
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn terms_preserve_codes_and_han_pairs_without_query_operators() {
        let words = terms("慢查詢 E102:!('E102') | 計畫");
        assert_eq!(
            words,
            ["慢查", "查詢", "計畫", "e102"].map(String::from).into()
        );
    }
}
