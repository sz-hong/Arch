// HTTP/1.1, one request per connection, no transfer coding or filesystem routes.
use super::api::{Error, Service};
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{Duration, timeout},
};

pub struct Request {
    pub method: String,
    pub resource: String,
    pub token: String,
    pub body: String,
}
async fn receive(
    socket: &mut TcpStream,
    address: &str,
    route: &str,
    proxy: Option<&str>,
) -> Option<Request> {
    let mut data = [0; 16384];
    let mut used = 0;
    let (end, len, method, resource, token) = loop {
        let n = socket.read(&mut data[used..]).await.ok()?;
        if n == 0 {
            return None;
        }
        used += n;
        let mut headers = [httparse::EMPTY_HEADER; 40];
        let mut req = httparse::Request::new(&mut headers);
        let httparse::Status::Complete(end) = req.parse(&data[..used]).ok()? else {
            if used >= 8192 {
                return None;
            }
            continue;
        };
        if end > 8192 || req.version != Some(1) {
            return None;
        }
        let mut fields = std::collections::HashMap::new();
        for h in req.headers.iter() {
            if fields
                .insert(
                    h.name.to_ascii_lowercase(),
                    std::str::from_utf8(h.value).ok()?,
                )
                .is_some()
            {
                return None;
            }
        }
        let method = req.method?;
        let resource = req.path?.strip_prefix(route)?;
        let len = fields
            .get("content-length")
            .copied()
            .unwrap_or("0")
            .parse::<usize>()
            .ok()?;
        let scheme = if let Some(secret) = proxy {
            if (method, resource) != ("GET", "healthz")
                && (!resource.starts_with("api/") || fields.get("x-shop-proxy") != Some(&secret))
            {
                return None;
            }
            "https"
        } else {
            if resource == "healthz" {
                return None;
            }
            "http"
        };
        if fields.get("host") != Some(&address)
            || fields.contains_key("transfer-encoding")
            || fields.contains_key("expect")
            || !matches!((method, len), ("GET", 0) | ("POST", 1..=8192))
            || (method == "POST"
                && (fields.get("content-type") != Some(&"application/json")
                    || fields.get("origin").copied()
                        != Some(format!("{scheme}://{address}").as_str())))
        {
            return None;
        }
        let token = fields
            .get("authorization")
            .and_then(|v| v.strip_prefix("Bearer "))
            .unwrap_or("");
        break (
            end,
            len,
            method.to_owned(),
            resource.to_owned(),
            token.to_owned(),
        );
    };
    if used > end + len {
        return None;
    }
    socket.read_exact(&mut data[used..end + len]).await.ok()?;
    let body = std::str::from_utf8(&data[end..end + len]).ok()?.to_owned();
    Some(Request {
        method,
        resource,
        token,
        body,
    })
}
pub async fn read(socket: &mut TcpStream, address: &str, route: &str) -> Option<Request> {
    read_with_proxy(socket, address, route, None).await
}
pub async fn read_with_proxy(
    socket: &mut TcpStream,
    address: &str,
    route: &str,
    proxy: Option<&str>,
) -> Option<Request> {
    timeout(
        Duration::from_secs(2),
        receive(socket, address, route, proxy),
    )
    .await
    .ok()
    .flatten()
}

pub struct Reply(&'static str, &'static str, String);
impl Reply {
    pub fn json(value: Value) -> Self {
        Self("200 OK", "application/json", value.to_string())
    }
    pub fn error(e: Error) -> Self {
        let (status, data) = e.response();
        Self(status, "application/json", data.to_string())
    }
    pub async fn send(self, socket: &mut TcpStream) {
        let Self(status, mime, body) = self;
        let header = format!(
            "HTTP/1.1 {status}\r\nContent-Type: {mime}; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; form-action 'none'; base-uri 'none'; frame-ancestors http://127.0.0.1:* http://localhost:* tauri://localhost http://tauri.localhost\r\n\r\n",
            body.len()
        );
        if socket.write_all(header.as_bytes()).await.is_ok() {
            let _ = socket.write_all(body.as_bytes()).await;
        }
    }
}
pub async fn respond(service: &Service, r: Request) -> Reply {
    match (r.method.as_str(), r.resource.as_str()) {
        ("GET", "healthz") => match service.health().await {
            Ok(()) => Reply::json(serde_json::json!({"ready": true})),
            Err(e) => Reply::error(e),
        },
        ("GET", "") => Reply(
            "200 OK",
            "text/html",
            include_str!("../public/index.html").into(),
        ),
        ("GET", "shop.css") => Reply(
            "200 OK",
            "text/css",
            include_str!("../public/shop.css").into(),
        ),
        ("GET", "shop.js") => Reply(
            "200 OK",
            "text/javascript",
            include_str!("../public/shop.js").into(),
        ),
        (_, path) if path.starts_with("api/") => {
            match service.dispatch(&r.method, path, &r.token, &r.body).await {
                Ok(data) => Reply::json(data),
                Err(e) => Reply::error(e),
            }
        }
        _ => Reply::error(Error::Missing),
    }
}
