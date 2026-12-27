pub mod api;
mod http;
use api::{Catalog, Error, Service, User};
use std::{env, sync::Arc, time::Duration};
use tokio::{net::TcpListener, time::timeout};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let catalog = Catalog::parse(include_str!("../shop.json")).ok_or(Error::Invalid)?;
    let config = env::var("SHOP_DATABASE_URL").map_err(|_| Error::Invalid)?;
    let (mut db, driver) = tokio_postgres::connect(&config, tokio_postgres::NoTls).await?;
    tokio::spawn(driver);
    let name: String = db.query_one("SELECT current_database()", &[]).await?.get(0);
    if name == "postgres" || name.starts_with("arch_") || name.starts_with("template") {
        return Err(Error::Invalid);
    }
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
    api::migrate(&mut db, "standalone").await?;
    let service = Arc::new(Service::new(catalog, db, access));
    let port = env::var("SHOP_PORT")
        .unwrap_or_else(|_| "3080".into())
        .parse::<u16>()
        .map_err(|_| Error::Invalid)?;
    let listener = TcpListener::bind(("127.0.0.1", port))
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
                tasks.spawn(async move{
                    let _=timeout(Duration::from_secs(6),async{
                        let reply=match http::read(&mut socket,&address,"/").await{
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
