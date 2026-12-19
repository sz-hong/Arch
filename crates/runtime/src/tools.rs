//! Trusted, bounded local tools. No path, process, network or model access.
use crate::{MAX_MONEY, quote};
use serde::{Deserialize, Serialize};

pub const VERSION: &str = "1.0.0";
pub const MAX_BYTES: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum Capability {
    #[serde(rename = "cost.quote")]
    Quote,
    #[serde(rename = "workspace.read")]
    Read,
}

impl Capability {
    pub fn name(self) -> &'static str {
        match self {
            Self::Quote => "cost.quote",
            Self::Read => "workspace.read",
        }
    }

    // A changed contract invalidates existing grants even if the version is reused.
    pub fn contract(self) -> &'static str {
        match self {
            Self::Quote => {
                "cost.quote@1.0.0(input_tokens,output_tokens,input_micro_per_million,output_micro_per_million):safe_uint->ceil_usd_micro;local"
            }
            Self::Read => "workspace.read@1.0.0(max_bytes:1..32768)->exact_utf8_snapshot;local",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    pub project_id: String,
    pub session_id: String,
    pub capability: Capability,
    pub version: String,
    pub ttl_seconds: i32,
    pub snapshot: Option<String>,
}

impl Grant {
    pub fn valid(&self) -> bool {
        self.version == VERSION
            && (1..=86400).contains(&self.ttl_seconds)
            && match (self.capability, &self.snapshot) {
                (Capability::Read, Some(text)) => text.len() <= MAX_BYTES && !text.contains('\0'),
                (Capability::Quote, None) => true,
                _ => false,
            }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub project_id: String,
    pub session_id: String,
    pub grant_id: String,
    pub capability: Capability,
    pub version: String,
    pub args: Args,
}

#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Args {
    Read {
        max_bytes: usize,
    },
    Quote {
        input_tokens: i64,
        output_tokens: i64,
        input_micro_per_million: i64,
        output_micro_per_million: i64,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum Output<'a> {
    Text(&'a str),
    Price(i64),
}

impl Args {
    pub fn execute<'a>(
        &self,
        capability: Capability,
        source: Option<&'a str>,
    ) -> Result<Output<'a>, &'static str> {
        match (capability, self, source) {
            (Capability::Read, Self::Read { max_bytes }, Some(text))
                if (1..=MAX_BYTES).contains(max_bytes) =>
            {
                if text.len() > *max_bytes {
                    return Err("output_limit");
                }
                Ok(Output::Text(text))
            }
            (
                Capability::Quote,
                Self::Quote {
                    input_tokens,
                    output_tokens,
                    input_micro_per_million,
                    output_micro_per_million,
                },
                None,
            ) => {
                let values = [
                    *input_tokens,
                    *output_tokens,
                    *input_micro_per_million,
                    *output_micro_per_million,
                ];
                if values.iter().any(|n| !(0..=MAX_MONEY).contains(n)) {
                    return Err("invalid_request");
                }
                quote(
                    *input_tokens,
                    *output_tokens,
                    *input_micro_per_million,
                    *output_micro_per_million,
                )
                .map(Output::Price)
                .ok_or("invalid_request")
            }
            _ => Err("invalid_request"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_bytes_only() {
        let args = Args::Read { max_bytes: 4 };
        assert_eq!(
            args.execute(Capability::Read, Some("🍵")),
            Ok(Output::Text("🍵"))
        );
        assert_eq!(
            args.execute(Capability::Read, Some("🍵!")),
            Err("output_limit")
        );
        assert_eq!(
            args.execute(Capability::Quote, Some("🍵")),
            Err("invalid_request")
        );
        for max_bytes in [0, MAX_BYTES + 1] {
            assert_eq!(
                Args::Read { max_bytes }.execute(Capability::Read, Some("")),
                Err("invalid_request")
            );
        }
    }

    #[test]
    fn only_safe_unsigned_prices() {
        let price = |input_tokens| {
            Args::Quote {
                input_tokens,
                output_tokens: 0,
                input_micro_per_million: 2_000_000,
                output_micro_per_million: 1,
            }
            .execute(Capability::Quote, None)
        };
        assert_eq!(price(12), Ok(Output::Price(24)));
        for n in [-1, MAX_MONEY, MAX_MONEY + 1] {
            assert_eq!(price(n), Err("invalid_request"));
        }
    }
}
