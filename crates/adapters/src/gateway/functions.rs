//! Explicitly approved Chat Completions function calls. Use a bounded complete
//! response so partial JSON or assistant prose cannot trigger a tool.
use super::{INVALID, Result, Url, post, transport};
use arch_runtime::{profile::identifier, tools::Args};
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor, value::MapAccessDeserializer},
};
use serde_json::{Value, json};

pub const NAME: &str = "cost_quote";

pub fn tool() -> Value {
    let descriptor = crate::mcp::descriptor();
    json!({"type":"function","function":{"name":NAME,"description":descriptor["description"],
        "parameters":descriptor["inputSchema"],"strict":true}})
}

pub fn payload(model: &str, messages: &Value, limit: usize) -> Value {
    json!({"model":model,"messages":messages,"stream":false,"max_tokens":limit,
        "tools":[tool()],"tool_choice":"auto","parallel_tool_calls":false})
}

pub enum Decision {
    Answer(String),
    Quote { id: String, args: Args },
}
pub struct Observation {
    pub model: Option<String>,
    pub input: i64,
    pub output: i64,
    pub decision: Result<Decision>,
}

// Serde also accepts positional arrays for named structs. Require actual
// JSON objects at each level without losing duplicate-field detection.
struct Object<T>(T);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Map<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for Map<T> {
            type Value = Object<T>;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: MapAccess<'de>>(
                self,
                map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                T::deserialize(MapAccessDeserializer::new(map)).map(Object)
            }
        }
        d.deserialize_map(Map(std::marker::PhantomData))
    }
}

#[derive(Deserialize)]
struct Reply {
    model: Option<String>,
    choices: Vec<Object<Choice>>,
    usage: Option<Object<Usage>>,
    error: Option<Value>,
}
#[derive(Deserialize)]
struct Usage {
    prompt_tokens: i64,
    completion_tokens: i64,
    total_tokens: Option<i64>,
}
#[derive(Deserialize)]
struct Choice {
    index: u32,
    finish_reason: String,
    message: Object<Message>,
}
#[derive(Deserialize)]
struct Message {
    role: String,
    content: Option<String>,
    tool_calls: Option<Vec<Object<Call>>>,
    refusal: Option<Value>,
    function_call: Option<Value>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Call {
    id: String,
    r#type: String,
    function: Object<Function>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Function {
    name: String,
    arguments: String,
}

fn decide(mut choices: Vec<Object<Choice>>, key: &str) -> Result<Decision> {
    if choices.len() != 1 {
        return Err(INVALID);
    }
    let Object(choice) = choices.pop().unwrap();
    let Object(m) = choice.message;
    if choice.index != 0
        || m.role != "assistant"
        || m.function_call.is_some()
        || m.refusal.is_some()
    {
        return Err(INVALID);
    }
    let text = m.content.unwrap_or_default();
    if text.len() > 262144 {
        return Err("output_limit");
    }
    if text.contains('\0') || text.contains(key) {
        return Err(INVALID);
    }
    match (choice.finish_reason.as_str(), m.tool_calls) {
        ("stop", None) if !text.trim().is_empty() => Ok(Decision::Answer(text)),
        ("tool_calls", Some(mut calls)) if text.is_empty() && calls.len() == 1 => {
            let Object(call) = calls.pop().unwrap();
            let Object(function) = call.function;
            if call.r#type != "function" || function.name != NAME {
                return Err("tool_denied");
            }
            let raw = function.arguments;
            if !identifier(&call.id, 128)
                || call.id.contains(key)
                || raw.len() > 2048
                || !raw.trim_start().starts_with('{')
                || raw.contains(key)
            {
                return Err("invalid_tool_call");
            }
            let args: Args = serde_json::from_str(&raw).map_err(|_| "invalid_tool_call")?;
            if !matches!(args, Args::Quote { .. }) {
                return Err("invalid_tool_call");
            }
            Ok(Decision::Quote { id: call.id, args })
        }
        ("length", _) => Err("output_limit"),
        _ => Err("invalid_tool_call"),
    }
}

fn decode(bytes: &[u8], key: &str) -> Result<Observation> {
    let Object(reply) = serde_json::from_slice::<Object<Reply>>(bytes).map_err(|_| INVALID)?;
    if reply.error.is_some()
        || reply
            .model
            .as_ref()
            .is_some_and(|s| !identifier(s, 160) || s.contains(key))
    {
        return Err(INVALID);
    }
    let Object(u) = reply.usage.ok_or("usage_unknown")?;
    let (input, output) = (u.prompt_tokens, u.completion_tokens);
    if !(1..=1_000_000_000).contains(&input)
        || !(1..=1_000_000_000).contains(&output)
        || u.total_tokens.is_some_and(|n| n != input + output)
    {
        return Err("usage_unknown");
    }
    Ok(Observation {
        model: reply.model,
        input,
        output,
        decision: decide(reply.choices, key),
    })
}

pub async fn request(url: Url, key: &str, body: &Value) -> Result<Observation> {
    let mut reply = post(url, key, body, "application/json").await?;
    let mut data = Vec::new();
    while let Some(chunk) = reply.chunk().await.map_err(transport)? {
        if chunk.len() > 524288 - data.len() {
            return Err("output_limit");
        }
        data.extend_from_slice(&chunk);
    }
    decode(&data, key)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn call(raw: &str) -> Result<Decision> {
        let body = json!({"choices":[{"index":0,"finish_reason":"tool_calls","message":{"role":"assistant",
            "tool_calls":[{"type":"function","id":"test","function":{"name":NAME,"arguments":raw}}]}}],
            "usage":{"prompt_tokens":15,"completion_tokens":9}});
        decode(body.to_string().as_bytes(), "secret-key")?.decision
    }
    #[test]
    fn reject_positional_fields_and_echoed_credentials() {
        let mut body = json!({"choices":[{"index":0,"finish_reason":"stop","message":{"role":"assistant",
            "content":"echoed secret-key"}}],"usage":{"prompt_tokens":15,"completion_tokens":9}});
        let parse = |body: &Value| decode(body.to_string().as_bytes(), "secret-key");
        assert!(parse(&body).unwrap().decision.is_err());
        body["choices"][0]["message"] = json!(["assistant", "text", null, null, null]);
        assert!(parse(&body).is_err());
        body["choices"][0]["message"] = json!({"role":"assistant","content":"ok"});
        body["usage"] = json!([15, 9, 24]);
        assert!(parse(&body).is_err());
        body["usage"] = json!({"prompt_tokens":15,"completion_tokens":9,"total_tokens":25});
        assert!(matches!(parse(&body), Err("usage_unknown")));
    }

    #[test]
    fn deny_ambiguous_or_unscoped_arguments() {
        let valid = r#"{"input_tokens":1,"output_tokens":0,"input_micro_per_million":2,"output_micro_per_million":0}"#;
        assert!(call(valid).is_ok());
        for extra in [
            r#""input_tokens":2"#,
            r#""grant_id":"g""#,
            r#""role":"owner""#,
        ] {
            assert!(call(&format!("{{{extra},{}", &valid[1..])).is_err());
        }
        assert!(call("[1,0,2,0]").is_err());
        assert!(call(r#"{"max_bytes":10}"#).is_err());
    }
}
