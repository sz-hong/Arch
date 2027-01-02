//! Stores provider keys in the OS vault, from Studio through a private pipe or from a terminal.
use crate::cluster;
use arch_adapters::vault;
use serde_json::json;
use std::io::{self, Read};
use zeroize::Zeroizing;

/// Leaves room for the line break that a pasted key may carry.
const MAX_INPUT: usize = 1100;

/// Handles `--bind-KIND`, `--bind-KIND-stdin` and `--forget-KIND`.
pub async fn run(mode: &str, args: &[String]) -> io::Result<()> {
    let (mode, piped) = match mode.strip_suffix("-stdin") {
        Some(mode) => (mode, true),
        None => (mode, false),
    };
    let binding = mode.starts_with("--bind-");
    let (account, target) = if mode.ends_with("-release-key") || mode.ends_with("-cloud-key") {
        let [project, environment, provider, target] = args else {
            return Err(io::Error::other("expected PROJECT ENV PROVIDER TARGET"));
        };
        cluster::configure_vault()?;
        let (account, purpose) = if mode.ends_with("-cloud-key") {
            (
                vault::cloud_binding(project, environment, provider, target),
                "雲端維運",
            )
        } else {
            (
                vault::release_binding(project, environment, provider, target),
                "送審與發布",
            )
        };
        (
            account.map_err(io::Error::other)?,
            format!("{purpose}　{provider}\n{target}\n{environment}　{project}"),
        )
    } else {
        let [id] = args else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let req = json!({"v":1,"id":"vault","method":"profile.get","params":{"profile_id":id}});
        let data = arch_ipc::request(&arch_ipc::directory()?, &req).await?;
        let info = &data["result"];
        let Some(model) = info["model"].as_str() else {
            return Err(io::Error::other("profile not found"));
        };
        let endpoint = info["endpoint"]
            .as_str()
            .ok_or(io::ErrorKind::InvalidInput)?;
        cluster::configure_vault()?;
        if info["vault_scope"].as_str() != vault::scope().as_deref() {
            return Err(io::Error::other(
                "Core and CLI use different credential scopes",
            ));
        }
        if binding && info["disabled"] == true {
            return Err(io::Error::other("profile disabled"));
        }
        (
            vault::binding(id, endpoint, model),
            format!("模型　{model}\n{endpoint}"),
        )
    };
    if !binding {
        vault::remove(&account).map_err(io::Error::other)?;
        println!("Credential removed");
        return Ok(());
    }
    let key = if piped {
        let mut key = Zeroizing::new(String::with_capacity(MAX_INPUT + 1));
        let mut input = io::stdin().take(MAX_INPUT as u64 + 1);
        if input.read_to_string(&mut key).is_err() || key.len() > MAX_INPUT {
            return Err(io::Error::other("invalid_credential"));
        }
        key
    } else {
        eprintln!("{target}");
        Zeroizing::new(rpassword::prompt_password(if mode == "--bind-key" {
            "API key (hidden): "
        } else {
            "Token (hidden): "
        })?)
    };
    // Pasted keys often carry a space or a line break.
    vault::store(&account, key.trim()).map_err(io::Error::other)?;
    println!("Credential saved");
    Ok(())
}
