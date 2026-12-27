//! Parsing is deliberately narrower than natural language. Ambiguous requests
//! can suggest a Skill, but cannot authorize automatic execution.
use super::sha256;
use serde_json::{Value, json};

pub(super) const SOURCE: &str = include_str!("recipes.py");
pub(super) const SUITE: &str = "numeric-v1";

pub(super) struct Input {
    pub entry: &'static str,
    pub args: Value,
    pub expected: String,
}

fn amount(s: &str) -> Option<u64> {
    if s.len() > 9 || !s.bytes().all(|v| v.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}
fn price(unit: &str, n: u64, period: &str) -> Option<String> {
    if !matches!(unit, "USD" | "TWD") {
        return None;
    }
    let value = match period {
        "年繳" => (n * 100 + 6) / 12,
        "月繳" => n * 100,
        _ => return None,
    };
    Some(format!(
        "{unit} {}.{:02} / 月（{period}）",
        value / 100,
        value % 100
    ))
}

pub(super) fn parse(text: &str) -> Option<Input> {
    if text.len() > 256 || text.contains(['\n', '\r']) {
        return None;
    }
    let parts = text.split_whitespace().collect::<Vec<_>>();
    let (entry, args, expected) = match parts.as_slice() {
        ["庫存檢查", a, b] => {
            let (a, b) = (amount(a)?, amount(b)?);
            (
                "stock",
                json!([a, b]),
                if a < b { "補貨" } else { "充足" }.to_owned(),
            )
        }
        ["批次加總", rest @ ..] if (2..=20).contains(&rest.len()) => {
            let values = rest.iter().map(|s| amount(s)).collect::<Option<Vec<_>>>()?;
            (
                "total",
                json!(values),
                values.iter().sum::<u64>().to_string(),
            )
        }
        ["報價月均", unit, n, period] => {
            let n = amount(n)?;
            ("monthly", json!([unit, n, period]), price(unit, n, period)?)
        }
        ["比較報價", unit, a, b] => {
            let (a, b) = (amount(a)?, amount(b)?);
            let annual = price(unit, a, "年繳")?;
            let monthly = price(unit, b, "月繳")?;
            let choice = match a.cmp(&(b * 12)) {
                std::cmp::Ordering::Less => "年繳較低",
                std::cmp::Ordering::Equal => "同價",
                std::cmp::Ordering::Greater => "月繳較低",
            };
            (
                "compare",
                json!([unit, a, b]),
                format!("{choice} · {annual} · {monthly}"),
            )
        }
        _ => return None,
    };
    Some(Input {
        entry,
        args,
        expected,
    })
}

pub(super) fn template(text: &str) -> Option<String> {
    let mut digit = false;
    let mut shape = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            if !digit {
                shape.push('#')
            }
            digit = true;
        } else {
            shape.push(ch);
            digit = false;
        }
    }
    (text.bytes().any(|b| b.is_ascii_digit())
        && shape.chars().filter(|c| c.is_alphabetic()).count() >= 4)
        .then(|| format!("skill-{}", sha256(shape.as_bytes())))
}

pub(super) fn contract(entry: &str) -> Value {
    let (kind, name, example) = match entry {
        "stock" => ("Rule", "庫存門檻判斷", "庫存檢查 8 12"),
        "total" => ("Algorithm", "批次整數加總", "批次加總 95 120 45"),
        "monthly" => ("Script", "固定報價月均換算", "報價月均 TWD 1200 年繳"),
        "compare" => ("Workflow", "年繳與月繳比較", "比較報價 USD 1200 110"),
        _ => ("Skill", "重複文字格式", ""),
    };
    json!({"kind":kind,"name":name,"example":example})
}

pub(super) fn digest(entry: &str) -> String {
    let checks: Vec<_> = cases(entry)
        .into_iter()
        .map(|Case(name, args, expected)| json!([name, args, expected]))
        .collect();
    sha256(
        json!([SUITE, entry, SOURCE, contract(entry), checks])
            .to_string()
            .as_bytes(),
    )
}

pub(super) struct Case(pub &'static str, pub Value, pub Value);
// Expected values remain in Core. None represents a required abstention.
pub(super) fn cases(entry: &str) -> Vec<Case> {
    match entry {
        "stock" => vec![
            Case("低於門檻", json!([0, 1]), json!("補貨")),
            Case("等於門檻", json!([18, 18]), json!("充足")),
            Case("高於門檻", json!([201, 100]), json!("充足")),
        ],
        "total" => vec![
            Case("含零", json!([0, 0]), json!("0")),
            Case("多筆合計", json!([12, 83, 47, 15]), json!("157")),
            Case(
                "大額",
                json!([999999999, 999999999, 999999999]),
                json!("2999999997"),
            ),
        ],
        "monthly" => vec![
            Case(
                "保留年繳條件",
                json!(["TWD", 1200, "年繳"]),
                json!("TWD 100.00 / 月（年繳）"),
            ),
            Case(
                "小數捨入",
                json!(["USD", 101, "年繳"]),
                json!("USD 8.42 / 月（年繳）"),
            ),
            Case(
                "月繳不除十二",
                json!(["TWD", 30, "月繳"]),
                json!("TWD 30.00 / 月（月繳）"),
            ),
            Case("拒絕限時優惠", json!(["USD", 5, "促銷"]), Value::Null),
            Case("拒絕未知幣別", json!(["?", 0, "月繳"]), Value::Null),
        ],
        "compare" => vec![
            Case(
                "年繳較低",
                json!(["USD", 120, 11]),
                json!("年繳較低 · USD 10.00 / 月（年繳） · USD 11.00 / 月（月繳）"),
            ),
            Case(
                "月繳較低",
                json!(["TWD", 121, 10]),
                json!("月繳較低 · TWD 10.08 / 月（年繳） · TWD 10.00 / 月（月繳）"),
            ),
            Case(
                "同價",
                json!(["TWD", 60, 5]),
                json!("同價 · TWD 5.00 / 月（年繳） · TWD 5.00 / 月（月繳）"),
            ),
            Case("幣別缺漏", json!(["", 1, 2]), Value::Null),
        ],
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_contract_matches_its_independent_cases() {
        for key in ["stock", "monthly", "compare", "total"] {
            let spec = contract(key);
            let prefix = spec["example"]
                .as_str()
                .unwrap()
                .split_whitespace()
                .next()
                .unwrap();
            for Case(_, args, expected) in cases(key) {
                let input =
                    args.as_array()
                        .unwrap()
                        .iter()
                        .fold(prefix.to_owned(), |mut out, v| {
                            out.push(' ');
                            out.push_str(
                                &v.as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| v.to_string()),
                            );
                            out
                        });
                assert_eq!(
                    parse(&input)
                        .map(|i| json!(i.expected))
                        .unwrap_or(Value::Null),
                    expected
                );
            }
        }
    }

    #[test]
    fn strict_input_and_grouping() {
        for text in [
            "報價月均 USD 100 月繳 優惠",
            "報價月均 100",
            "比較報價 EUR 100 8",
            "批次加總 1000000000 1",
            "庫存檢查 -1 2",
            "批次加總 1.2 3",
        ] {
            assert!(parse(text).is_none());
        }
        assert_eq!(
            parse("報價月均 USD 101 年繳").unwrap().expected,
            "USD 8.42 / 月（年繳）"
        );
        assert_eq!(template("分析產品 123"), template("分析產品 5"));
        assert!(template("一般對話").is_none());
    }
}
