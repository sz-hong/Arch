//! The binding is local to the OS login, immutable profile and exact destination.
use keyring::Entry;
use zeroize::Zeroizing;

pub fn binding(id: &str, endpoint: &str, model: &str) -> String {
    crate::postgres::sha256(format!("{id}\0{endpoint}\0{model}").as_bytes())
}
fn entry(account: &str) -> Result<Entry, &'static str> {
    if !cfg!(any(
        target_os = "linux",
        target_os = "macos",
        target_os = "windows"
    )) {
        return Err("vault_unavailable");
    }
    Entry::new("Arch.ChatCompletions", account).map_err(|_| "vault_unavailable")
}
fn valid(key: &str) -> bool {
    (8..=1024).contains(&key.len()) && key.bytes().all(|b| b.is_ascii_graphic())
}
pub fn store(account: &str, key: &str) -> Result<(), &'static str> {
    if !valid(key) {
        return Err("invalid_credential");
    }
    entry(account)?
        .set_password(key)
        .map_err(|_| "vault_unavailable")
}
pub fn remove(account: &str) -> Result<(), &'static str> {
    entry(account)?
        .delete_credential()
        .map_err(|_| "vault_unavailable")
}
pub(crate) async fn load(account: String) -> Result<Zeroizing<String>, &'static str> {
    let task = tokio::task::spawn_blocking(move || {
        let key = Zeroizing::new(entry(&account)?.get_password().map_err(|e| match e {
            keyring::Error::NoEntry => "credential_missing",
            _ => "vault_unavailable",
        })?);
        if valid(&key) {
            Ok(key)
        } else {
            Err("invalid_credential")
        }
    });
    tokio::time::timeout(std::time::Duration::from_secs(2), task)
        .await
        .map_err(|_| "vault_unavailable")?
        .map_err(|_| "vault_unavailable")?
}

pub fn release_binding(
    project: &str,
    environment: &str,
    provider: &str,
    target: &str,
) -> Result<String, &'static str> {
    if project.len() != 36
        || !project.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        || !matches!(environment, "development" | "staging" | "production")
        || !arch_runtime::release::destination(provider, target)
    {
        return Err("invalid_release");
    }
    Ok(crate::postgres::sha256(
        format!("release-v1\0{project}\0{environment}\0{provider}\0{target}").as_bytes(),
    ))
}

pub fn cloud_binding(
    project: &str,
    environment: &str,
    provider: &str,
    account: &str,
) -> Result<String, &'static str> {
    if project.len() != 36
        || !project.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        || !matches!(environment, "development" | "staging" | "production")
        || !arch_runtime::infra::account(provider, account)
    {
        return Err("invalid_infra");
    }
    Ok(crate::postgres::sha256(
        format!("cloud-v1\0{project}\0{environment}\0{provider}\0{account}").as_bytes(),
    ))
}
