pub mod api;
mod http;
use api::{Catalog, Error, Service, User};
use std::{env, sync::Arc, time::Duration};
use tokio::{net::TcpListener, time::timeout};

use tokio_postgres::config::{Config, Host};

struct Render {
    host: String,
    proxy: String,
    bind: &'static str,
}

fn render(config: &Config, access: &[(String, User)]) -> Result<Option<Render>, Error> {
    match env::var("SHOP_MODE").as_deref() {
        Err(env::VarError::NotPresent) | Ok("local") => return Ok(None),
        Ok("render") => {}
        _ => return Err(Error::Invalid),
    }
    let host = env::var("RENDER_EXTERNAL_HOSTNAME").map_err(|_| Error::Invalid)?;
    let label = host.strip_suffix(".onrender.com").ok_or(Error::Invalid)?;
    let proxy = env::var("SHOP_PROXY_KEY").map_err(|_| Error::Invalid)?;
    if !(1..=63).contains(&label.len())
        || label.starts_with('-')
        || label.ends_with('-')
        || !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || !(32..=128).contains(&proxy.len())
        || !proxy.bytes().all(|b| b.is_ascii_hexdigit())
        || access.iter().any(|(key, _)| key == &proxy)
        || !config.get_hostaddrs().is_empty()
    {
        return Err(Error::Invalid);
    }
    // Only a single Render private database, or a local socket for offline tests.
    let bind = match config.get_hosts() {
        [Host::Tcp(name)]
            if name.starts_with("dpg-")
                && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') =>
        {
            "0.0.0.0"
        }
        #[cfg(unix)]
        [Host::Unix(_)] => "127.0.0.1",
        _ => return Err(Error::Invalid),
    };
    Ok(Some(Render { host, proxy, bind }))
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let catalog = Catalog::parse(include_str!("../shop.json")).ok_or(Error::Invalid)?;
    let config = env::var("SHOP_DATABASE_URL").map_err(|_| Error::Invalid)?;
    let customer = env::var("SHOP_CUSTOMER_KEY").map_err(|_| Error::Invalid)?;
    let manager = env::var("SHOP_MANAGER_KEY").map_err(|_| Error::Invalid)?;
    let mut access = vec![(customer, User::Customer), (manager, User::Manager)];
    match env::var("SHOP_GUEST_KEY") {
        Ok(key) => access.push((key, User::Guest)),
        Err(env::VarError::NotPresent) => {}
        Err(_) => return Err(Error::Invalid),
    }
    for (i, (key, _)) in access.iter().enumerate() {
        if !(32..=128).contains(&key.len())
            || !key.bytes().all(|b| b.is_ascii_graphic())
            || access[..i].iter().any(|(other, _)| other == key)
        {
            return Err(Error::Invalid);
        }
    }
    let config = config.parse::<Config>()?;
    let render = render(&config, &access)?.map(Arc::new);
    let (bind, port) = match &render {
        Some(r) => (r.bind, env::var("PORT").map_err(|_| Error::Invalid)?),
        None => (
            "127.0.0.1",
            env::var("SHOP_PORT").unwrap_or_else(|_| "3080".into()),
        ),
    };
    let port = port.parse::<u16>().map_err(|_| Error::Invalid)?;
    let (mut db, driver) = config.connect(tokio_postgres::NoTls).await?;
    tokio::spawn(driver);
    let name: String = db.query_one("SELECT current_database()", &[]).await?.get(0);
    if name == "postgres" || name.starts_with("arch_") || name.starts_with("template") {
        return Err(Error::Invalid);
    }
    api::migrate(&mut db, "standalone").await?;
    let service = Arc::new(Service::new(catalog, db, access));
    let listener = TcpListener::bind((bind, port))
        .await
        .map_err(|_| Error::Busy)?;
    let address = listener.local_addr().map_err(|_| Error::Busy)?.to_string();
    println!("http://{address}/");
    let mut tasks = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            _=tasks.join_next(),if !tasks.is_empty()=>{}
            incoming=listener.accept(),if tasks.len()<16=>{
                let (mut socket,_)=incoming.map_err(|_|Error::Busy)?;
                let service=service.clone();
                let address=address.clone();
                let render=render.clone();
                tasks.spawn(async move{
                    let _=timeout(Duration::from_secs(6),async{
                        let request = match &render {
                            Some(r) => http::read_with_proxy(&mut socket,&r.host,"/",Some(&r.proxy)).await,
                            None => http::read(&mut socket,&address,"/").await,
                        };
                        let reply=match request {
                            Some(req)=>http::respond(&service,req).await,
                            None=>http::Reply::error(Error::Missing)
                        };
                        reply.send(&mut socket).await;
                    }).await;
                });
            }
        }
    }
}
