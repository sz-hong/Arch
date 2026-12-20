//! One HTTPS POST per dispatch. Never propagate headers, HTTP bodies or client errors.
pub(super) mod functions;
use arch_runtime::profile::identifier;
use reqwest::{Client, Response, Url, header, redirect, retry};
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

const INVALID: &str = "invalid_stream";
type Result<T> = std::result::Result<T, &'static str>;

pub fn endpoint(value: &str) -> Option<Url> {
    if !value.starts_with("https://")
        || value.len() > 1024
        || !value.is_ascii()
        || value
            .bytes()
            .any(|c| !c.is_ascii_graphic() || b"@?#\\%".contains(&c))
    {
        return None;
    }
    let url = Url::parse(value).ok()?;
    if !url.has_host()
        || url.password().is_some()
        || !url.username().is_empty()
        || !url.path().ends_with("/chat/completions")
        || !url
            .path()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b))
        || url.as_str() != value
    {
        return None;
    }
    Some(url)
}

fn transport(err: reqwest::Error) -> &'static str {
    if err.is_timeout() {
        "timeout"
    } else if err.is_connect() {
        "connection_failed"
    } else {
        INVALID
    }
}

#[derive(Default)]
pub struct Evidence {
    pub model: Option<String>,
    pub usage: Option<(i64, i64)>,
    pub limited: bool,
}
#[derive(Default)]
struct Decoder {
    line: Vec<u8>,
    data: String,
    bytes: usize,
    output: usize,
    finished: bool,
    tail: String,
    evidence: Evidence,
}
pub struct Stream {
    response: Response,
    key: Zeroizing<String>,
    decoder: Decoder,
    done: bool,
}
pub(super) fn payload(model: &str, messages: Value, limit: usize) -> Value {
    json!({"model":model,"messages":messages,"stream":true,"max_tokens":limit,
        "stream_options":{"include_usage":true}})
}

async fn post(url: Url, key: &str, body: &Value, accept: &'static str) -> Result<Response> {
    let client = Client::builder()
        .https_only(true)
        .no_proxy()
        .redirect(redirect::Policy::none())
        .retry(retry::never())
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|_| "unavailable")?;
    let response = client
        .post(url)
        .bearer_auth(key)
        .header(header::ACCEPT, accept)
        .json(body)
        .send()
        .await
        .map_err(transport)?;
    match response.status().as_u16() {
        200 => {}
        401 | 403 => return Err("auth_failed"),
        429 => return Err("rate_limited"),
        300..=399 => return Err("redirect_denied"),
        500..=599 => return Err("provider_unavailable"),
        _ => return Err("provider_rejected"),
    }
    let mime = response
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or_default()
        .trim();
    if !mime.eq_ignore_ascii_case(accept) {
        return Err(INVALID);
    }
    Ok(response)
}

impl Stream {
    pub async fn open(
        url: Url,
        model: &str,
        messages: Value,
        limit: usize,
        key: Zeroizing<String>,
    ) -> Result<Self> {
        let response = post(
            url,
            &key,
            &payload(model, messages, limit),
            "text/event-stream",
        )
        .await?;
        Ok(Self {
            response,
            key,
            decoder: Decoder::default(),
            done: false,
        })
    }
    pub async fn next(&mut self) -> Result<Option<String>> {
        while !self.done {
            let bytes = self
                .response
                .chunk()
                .await
                .map_err(transport)?
                .ok_or(INVALID)?;
            let (text, done) = self.decoder.feed(&bytes, &self.key)?;
            self.done = done;
            if !text.is_empty() {
                return Ok(Some(text));
            }
        }
        Ok(None)
    }
    pub fn evidence(self) -> Evidence {
        self.decoder.evidence
    }
}
impl Decoder {
    fn feed(&mut self, bytes: &[u8], key: &str) -> Result<(String, bool)> {
        self.bytes += bytes.len();
        if self.bytes > 8 * 1024 * 1024 {
            return Err("output_limit");
        }
        let mut done = false;
        for &b in bytes {
            if b != b'\n' {
                if self.line.len() >= 524288 {
                    return Err("output_limit");
                }
                self.line.push(b);
                continue;
            }
            if self.line.last() == Some(&b'\r') {
                self.line.pop();
            }
            let line = std::str::from_utf8(&self.line).map_err(|_| INVALID)?;
            if line.is_empty() && !self.data.is_empty() {
                let data = std::mem::take(&mut self.data);
                if data.trim() == "[DONE]" {
                    if !self.finished {
                        return Err(INVALID);
                    }
                    done = true;
                    self.line.clear();
                    break;
                }
                self.frame(serde_json::from_str(&data).map_err(|_| INVALID)?, key)?;
            } else if let Some(data) = line.strip_prefix("data:") {
                self.data.push_str(data.trim_start());
                self.data.push('\n');
                if self.data.len() > 524288 {
                    return Err("output_limit");
                }
            }
            self.line.clear();
        }
        // Do not persist a credential echoed by a server, even across SSE/HTTP boundaries.
        if self.tail.contains(key) {
            return Err(INVALID);
        }
        let keep = if done {
            0
        } else {
            (1..=self.tail.len().min(key.len() - 1))
                .rev()
                .find(|&n| self.tail.ends_with(&key[..n]))
                .unwrap_or(0)
        };
        let rest = self.tail.split_off(self.tail.len() - keep);
        Ok((std::mem::replace(&mut self.tail, rest), done))
    }
    fn frame(&mut self, v: Value, key: &str) -> Result<()> {
        if !v["error"].is_null() {
            return Err(INVALID);
        }
        if let Some(model) = v["model"].as_str() {
            if !identifier(model, 160)
                || model.contains(key)
                || self.evidence.model.as_deref().is_some_and(|m| m != model)
            {
                return Err(INVALID);
            }
            self.evidence.model = Some(model.into());
        }
        let choices = v["choices"].as_array().ok_or(INVALID)?;
        if let [choice] = choices.as_slice() {
            let delta = &choice["delta"];
            if self.finished
                || !delta.is_object()
                || !delta["tool_calls"].is_null()
                || !delta["function_call"].is_null()
                || !delta["refusal"].is_null()
                || choice["index"].as_i64().is_some_and(|i| i != 0)
            {
                return Err(INVALID);
            }
            if !delta["content"].is_null() {
                let text = delta["content"].as_str().ok_or(INVALID)?;
                self.output += text.len();
                if self.output > 262144 {
                    return Err("output_limit");
                }
                if text.contains('\0') {
                    return Err(INVALID);
                }
                self.tail.push_str(text);
            }
            if !choice["finish_reason"].is_null() {
                self.evidence.limited = match choice["finish_reason"].as_str() {
                    Some("stop") => false,
                    Some("length") => true,
                    _ => return Err(INVALID),
                };
                self.finished = true;
            }
        } else if !choices.is_empty() || v["usage"].is_null() {
            return Err(INVALID);
        }
        if !v["usage"].is_null() {
            if !self.finished || self.evidence.usage.is_some() {
                return Err(INVALID);
            }
            let usage = &v["usage"];
            let input = usage["prompt_tokens"].as_i64().ok_or(INVALID)?;
            let output = usage["completion_tokens"].as_i64().ok_or(INVALID)?;
            if !(1..=1_000_000_000).contains(&input)
                || !(0..=1_000_000_000).contains(&output)
                || (output == 0 && self.output > 0)
                || (!usage["total_tokens"].is_null()
                    && usage["total_tokens"].as_i64() != Some(input + output))
            {
                return Err(INVALID);
            }
            self.evidence.usage = Some((input, output));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf8_crlf_and_finish_may_split_anywhere() {
        let mut s = Decoder::default();
        let mut text = String::new();
        let mut done = false;
        let data = ": hello\r\ndata: {\"choices\":[{\"delta\":{\"content\":\"茶🍵\"},\"finish_reason\":\"stop\"}]}\r\n\r\ndata: [DONE]\n\n";
        for b in data.as_bytes() {
            let (part, end) = s.feed(&[*b], "credential").unwrap();
            text += &part;
            done = end;
        }
        assert!(done);
        assert_eq!(text, "茶🍵");
        assert!(s.evidence.usage.is_none());
    }
    #[test]
    fn reject_early_done_tools_and_split_echo() {
        let mut s = Decoder::default();
        assert!(s.feed(b"data: [DONE]\n\n", "secret").is_err());
        assert!(
            s.frame(json!({"choices":[{"delta":{"tool_calls":[]}}]}), "secret")
                .is_err()
        );
        let frame = |content: &str| {
            format!(
                "data: {}\n\n",
                json!({"choices":[{"delta":{"content":content}}]})
            )
        };
        assert_eq!(
            s.feed(frame("ok sec").as_bytes(), "secret").unwrap().0,
            "ok "
        );
        assert!(s.feed(frame("ret").as_bytes(), "secret").is_err());
    }
    #[test]
    fn only_exact_https_destinations() {
        for bad in [
            "http://a/chat/completions",
            "https://u:p@a/chat/completions",
            "https://a/chat/completions?key=1",
            "https://a/chat/completions#foo",
            "https://a/../chat/completions",
        ] {
            assert!(endpoint(bad).is_none());
        }
        assert!(endpoint("https://example.org/v1/chat/completions").is_some());
    }
}
