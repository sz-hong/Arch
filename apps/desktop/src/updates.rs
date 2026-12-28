//! Explicit, read-only release discovery. No user data, tokens or executable URLs supplied by the UI.
use semver::Version;
use serde_json::{Value, json};

fn latest(items: &[Value], platform: &str, current: &Version) -> Option<Version> {
    items
        .iter()
        .filter_map(|item| {
            if item["draft"] != false {
                return None;
            }
            let version = Version::parse(item["tag_name"].as_str()?.strip_prefix('v')?).ok()?;
            if version.cmp_precedence(current).is_le()
                || (current.pre.is_empty() && !version.pre.is_empty())
            {
                return None;
            }
            let assets = item["assets"].as_array()?;
            let ready = assets.iter().any(|a| {
                let Some(name) = a["name"].as_str() else {
                    return false;
                };
                let matched = match platform {
                    "windows" => {
                        name == "Arch-Windows-x86_64-Setup.exe" || name == "Arch-Windows-x86_64.msi"
                    }
                    "arm64" => name == "Arch-macOS-arm64.dmg",
                    "intel" => name == "Arch-macOS-x86_64.dmg",
                    "linux" => {
                        name == "Arch-Linux-x86_64.AppImage"
                            || (name.starts_with("arch-studio_") && name.ends_with("_amd64.deb"))
                    }
                    _ => false,
                };
                matched && assets.iter().any(|s| s["name"] == format!("{name}.sha256"))
            });
            ready.then_some(version)
        })
        .max()
}

#[tauri::command]
pub async fn check_updates() -> Result<Value, &'static str> {
    let platform = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows",
        ("macos", "aarch64") => "arm64",
        ("macos", "x86_64") => "intel",
        ("linux", "x86_64") => "linux",
        _ => return Err("unsupported_platform"),
    };
    let current = Version::parse(option_env!("ARCH_RELEASE_VERSION").unwrap_or("0.1.0-alpha.3"))
        .map_err(|_| "invalid_version")?;
    let result = async {
        reqwest::Client::builder()
            .user_agent("Arch-Studio")
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(12))
            .build()?
            .get("https://api.github.com/repos/sz-hong/Arch/releases?per_page=30")
            .send()
            .await?
            .error_for_status()?
            .json::<Vec<Value>>()
            .await
    }
    .await
    .map_err(|_| "update_check_failed")?;
    Ok(
        json!({"current":current.to_string(),"next":latest(&result,platform,&current).map(|v|v.to_string())}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_newer_matching_complete_release() {
        let asset = "Arch-macOS-arm64.dmg";
        let mut item =
            json!({"draft":false,"tag_name":"v0.1.0-alpha.10","assets":[{"name":asset}]});
        let pick = |i: &Value, p: &str, v: &str| {
            latest(std::slice::from_ref(i), p, &Version::parse(v).unwrap())
        };
        let current = "0.1.0-alpha.3";
        assert!(pick(&item, "arm64", current).is_none());
        item["assets"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":format!("{asset}.sha256")}));
        assert!(pick(&item, "arm64", current).is_some());
        assert!(pick(&item, "intel", current).is_none());
        assert!(pick(&item, "arm64", "0.1.0").is_none());
        assert!(pick(&item, "arm64", "0.1.0-alpha.11").is_none());
        item["draft"] = json!(true);
        assert!(pick(&item, "arm64", current).is_none());
    }
}
