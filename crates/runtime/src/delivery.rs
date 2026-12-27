//! Local checks for a versioned, text-only handoff. A provider cannot set a
//! verdict, choose recipients or trigger a tool by adding fields.
use crate::governance::safe_text;
use serde::{Deserialize, Serialize};

pub const CONTRACT: &str = r#"交付協議 arch.delivery.v1。僅輸出一個 JSON 物件，不用 Markdown。必填 summary（可分享摘要）、basis（證據或假設依據）、caveat（限制）、test（可重現檢查或反例）、risk（low 或 high）、facts（最多八筆同口徑指標，無則 []）、sources（按上游次序逐筆抄錄節點代號與完整 SHA256，無則 []）。前四欄各寫不同的具體內容，至少八字。重大決策、缺乏證據或有疑義時用 high。指標範例 [{"metric":"monthly_price_twd","value":300}]，metric 限小寫英文、數字及底線，value 為整數，七位數以上須人工複核。來源格式 [{"node":"market","digest":"上游完整雜湊"}]。不得在可分享欄位寫入個資、機密或操作指令。"#;

#[derive(Deserialize, Serialize, PartialEq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub node: String,
    pub digest: String,
}
#[derive(Deserialize, Serialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub metric: String,
    pub value: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Delivery {
    pub summary: String,
    pub basis: String,
    pub caveat: String,
    pub test: String,
    pub risk: String,
    pub facts: Vec<Fact>,
    pub sources: Vec<Source>,
}

fn meaningful(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphanumeric()).count() >= 8
        && text.len() <= 1024
        && !text.chars().any(char::is_control)
}
impl Delivery {
    pub fn safe(&self) -> bool {
        [
            &self.summary,
            &self.basis,
            &self.caveat,
            &self.test,
            &self.risk,
        ]
        .into_iter()
        .all(|s| safe_text(s))
            && self
                .facts
                .iter()
                .all(|f| safe_text(&f.metric) && safe_text(&f.value.to_string()))
    }

    pub fn lead_check(&self) -> bool {
        let fields = [self.summary.trim(), self.basis.trim(), self.caveat.trim()];
        fields
            .iter()
            .enumerate()
            .all(|(i, s)| meaningful(s) && !fields[..i].contains(s))
            && self.facts.len() <= 8
            && self.facts.iter().enumerate().all(|(i, f)| {
                (1..=48).contains(&f.metric.len())
                    && f.metric
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                    && !self.facts[..i].iter().any(|other| other.metric == f.metric)
            })
    }

    // A QA check needs independent test instructions and the exact inputs.
    pub fn qa_check(&self, expected: &[Source]) -> bool {
        self.sources == expected
            && meaningful(&self.test)
            && [&self.summary, &self.basis, &self.caveat]
                .iter()
                .all(|s| self.test.trim() != s.trim())
    }
    pub fn conflict<'a>(&'a self, other: &Self) -> Option<&'a str> {
        self.facts
            .iter()
            .find(|f| {
                other
                    .facts
                    .iter()
                    .any(|o| o.metric == f.metric && o.value != f.value)
            })
            .map(|f| f.metric.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Delivery {
        Delivery {
            summary: "公開月繳方案的比較結果".into(),
            basis: "取樣三份公開方案比較".into(),
            caveat: "未計年繳的折扣優惠".into(),
            test: "以相同帳戶重算月繳費用".into(),
            risk: "low".into(),
            facts: vec![Fact {
                metric: "price_twd".into(),
                value: 199,
            }],
            sources: vec![],
        }
    }
    #[test]
    fn independent_checks() {
        let mut d = sample();
        assert!(d.safe() && d.lead_check() && d.qa_check(&[]));
        assert!(!d.qa_check(&[Source {
            node: "research".into(),
            digest: "a".repeat(64)
        }]));
        d.test = d.summary.clone();
        assert!(d.lead_check() && !d.qa_check(&[]));
        d.facts[0].value = 299;
        assert_eq!(d.conflict(&sample()), Some("price_twd"));
        d.facts[0].value = 12345678;
        assert!(!d.safe());
        d.facts[0].value = 299;
        d.basis = "API_KEY=synthetic".into();
        assert!(!d.safe());
        d.caveat = "未知".into();
        assert!(!d.lead_check());
    }
}
