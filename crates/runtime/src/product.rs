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

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Development {
    pub project_id: String,
    pub plan_id: String,
    pub revision: i32,
    pub head: String,
}

impl Recipe {
    // A goal can select contracts, never paths, commands or expected answers.
    pub fn for_goal(goal: &str) -> Vec<Self> {
        let text = goal.to_lowercase();
        let mut tasks = Vec::new();
        if ["登入", "登錄", "login", "sign in"]
            .iter()
            .any(|k| text.contains(k))
        {
            tasks.push(Self::Login);
        }
        if ["待辦", "todo", "to-do"].iter().any(|k| text.contains(k)) {
            tasks.push(Self::Todo);
        }
        tasks
    }
    pub fn reference(self) -> &'static str {
        match self {
            Self::Login => include_str!("../../../examples/products/login.py"),
            Self::Todo => include_str!("../../../examples/products/todo.py"),
        }
    }
    pub fn contract(self) -> &'static str {
        match self {
            Self::Login => {
                "login(account, code) 回傳布林值。帳號去除首尾空白並轉為小寫，僅接受 guest@example.test 搭配字串 246810。僅供合成示範。"
            }
            Self::Todo => {
                "todo(items, action, value) 回傳 [文字, 布林值] 的清單。add 移除首尾空白、略過空字串並新增未完成項目。toggle 或 remove 依字串形式的零起始索引切換或刪除指定項目。"
            }
        }
    }
}

#[test]
fn fixed_development_targets() {
    let paths: Vec<_> = Recipe::for_goal("Todo 待辦與登入及 ../x.py")
        .into_iter()
        .map(Recipe::path)
        .collect();
    assert_eq!(paths, ["login.py", "todo.py"]);
    assert!(Recipe::for_goal("發布專案").is_empty());
}
