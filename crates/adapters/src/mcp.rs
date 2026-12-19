//! Pinned, stateless MCP quote profile. Never forward peer-supplied tool
//! descriptions, arbitrary content or transport parameters to a model.
use arch_runtime::{
    MAX_MONEY,
    tools::{Args, Capability, Output},
};
use serde_json::{Value, json};

pub const VERSION: &str = "2025-06-18";
pub const LIMIT: usize = 16 * 1024;
pub const NAME: &str = "cost.quote";

pub fn initialize() -> Value {
    json!({"protocolVersion":VERSION,"capabilities":{"tools":{}},
           "serverInfo":{"name":"arch-quote","version":"1.0.0"}})
}

pub fn descriptor() -> Value {
    let number = json!({"type":"integer","minimum":0,"maximum":MAX_MONEY});
    let keys = [
        "input_tokens",
        "output_tokens",
        "input_micro_per_million",
        "output_micro_per_million",
    ];
    let properties: serde_json::Map<_, _> = keys
        .iter()
        .map(|k| (k.to_string(), number.clone()))
        .collect();
    json!({"name":NAME,"description":"Estimate cost in micro-USD without calling a model.",
        "inputSchema":{"type":"object","properties":properties,"required":keys,"additionalProperties":false},
        "outputSchema":{"type":"object","properties":{"quoted_usd_micro":number},
         "required":["quoted_usd_micro"],"additionalProperties":false}})
}

pub fn digest() -> String {
    let mut interface = json!([initialize(), descriptor()]);
    interface.sort_all_objects();
    crate::postgres::sha256(interface.to_string().as_bytes())
}

pub fn result(price: i64) -> Value {
    let data = json!({"quoted_usd_micro":price});
    json!({"content":[{"type":"text","text":data.to_string()}],"structuredContent":data,"isError":false})
}

pub fn price(args: &Args) -> Result<i64, &'static str> {
    match args.execute(Capability::Quote, None)? {
        Output::Price(n) => Ok(n),
        _ => Err("invalid_request"),
    }
}

pub fn exchange(args: &Args) -> Result<[(Value, Option<Value>); 4], &'static str> {
    let rpc = |id: u8, method: &str, params: Value, reply: Value| {
        (
            json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
            Some(json!({"jsonrpc":"2.0","id":id,"result":reply})),
        )
    };
    Ok([
        rpc(
            1,
            "initialize",
            json!({"protocolVersion":VERSION,"capabilities":{},
            "clientInfo":{"name":"arch","version":"1.0.0"}}),
            initialize(),
        ),
        (
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            None,
        ),
        rpc(2, "tools/list", json!({}), json!({"tools":[descriptor()]})),
        rpc(
            3,
            "tools/call",
            json!({"name":NAME,"arguments":args}),
            result(price(args)?),
        ),
    ])
}
