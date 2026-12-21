//! Fixed contracts for local product checks. No path or command from the client.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Recipe {
    Login,
    Todo,
}
impl Recipe {
    pub fn entry(self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Todo => "todo",
        }
    }
    pub fn path(self) -> &'static str {
        match self {
            Self::Login => "login.py",
            Self::Todo => "todo.py",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub plan_id: String,
    pub revision: i32,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub project_id: String,
    pub head: String,
    pub recipe: Recipe,
    pub plan: Option<Link>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Preview {
    pub project_id: String,
    pub head: String,
    pub report_id: String,
    pub input: Input,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Input {
    Login {
        account: String,
        code: String,
    },
    Todo {
        items: Vec<(String, bool)>,
        action: String,
        value: String,
    },
}

impl Input {
    pub fn validate(&self) -> Result<Recipe, &'static str> {
        match self {
            Self::Login { account, code }
                if matches!(
                    account.as_str(),
                    "guest@example.test" | "other@example.test"
                ) && code.len() == 6
                    && code.bytes().all(|b| b.is_ascii_digit()) =>
            {
                Ok(Recipe::Login)
            }
            Self::Todo {
                items,
                action,
                value,
            } if valid_items(items)
                && match action.as_str() {
                    "add" => items.len() < 20 && valid_label(value),
                    "toggle" | "remove" => {
                        value.len() <= 2
                            && value.bytes().all(|b| b.is_ascii_digit())
                            && value.parse::<usize>().is_ok_and(|i| i < items.len())
                    }
                    _ => false,
                } =>
            {
                Ok(Recipe::Todo)
            }
            _ => Err("invalid_request"),
        }
    }
}
fn valid_label(text: &str) -> bool {
    (1..=120).contains(&text.len())
        && !text.trim().is_empty()
        && !text.chars().any(char::is_control)
        && !crate::context::sensitive(text)
}
pub fn valid_items(items: &[(String, bool)]) -> bool {
    items.len() <= 20 && items.iter().all(|(s, _)| valid_label(s))
}
