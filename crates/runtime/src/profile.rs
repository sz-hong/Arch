use arch_domain::{MAX_MONEY, quote};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    pub context_tokens: i64,
    pub max_output_tokens: i64,
    pub input_micro_per_million: i64,
    pub output_micro_per_million: i64,
    pub price_version: String,
}

impl Limits {
    pub fn price(&self, input: i64, output: i64) -> Option<i64> {
        quote(
            input,
            output,
            self.input_micro_per_million,
            self.output_micro_per_million,
        )
    }
    // Without a verified tokenizer, reserve the entire published context as input.
    pub fn reserve(&self, output: i64) -> Option<i64> {
        if !(1..=100_000_000).contains(&self.context_tokens)
            || !(1..=self.context_tokens.min(65536)).contains(&self.max_output_tokens)
            || !(1..=self.max_output_tokens).contains(&output)
            || !(1..=MAX_MONEY).contains(&self.input_micro_per_million)
            || !(1..=MAX_MONEY).contains(&self.output_micro_per_million)
            || !identifier(&self.price_version, 64)
        {
            return None;
        }
        self.price(self.context_tokens, output)
    }
}

pub fn identifier(value: &str, max: usize) -> bool {
    !value.is_empty()
        && value.len() <= max
        && value
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-:/".contains(&c))
}
