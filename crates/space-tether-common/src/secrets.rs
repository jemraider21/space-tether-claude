//! API keys and OAuth tokens live only in the Linux Secret Service
//! (GNOME Keyring / KWallet) via `oo7`, never in the RON config.

use std::collections::HashMap;

use anyhow::{Context, Result};

use crate::APP_ID;

fn attrs(provider: &str) -> HashMap<&str, &str> {
    HashMap::from([("application", APP_ID), ("provider", provider)])
}

async fn keyring() -> Result<oo7::Keyring> {
    oo7::Keyring::new()
        .await
        .context("opening the Secret Service")
}

/// Store (or replace) the secret for `provider`.
pub async fn set(provider: &str, secret: &str) -> Result<()> {
    let kr = keyring().await?;
    kr.unlock().await.ok();
    kr.create_item(
        &format!("Space Tether: {provider}"),
        &attrs(provider),
        secret,
        true,
    )
    .await
    .context("storing secret")
}

/// Fetch the secret for `provider`, if one is stored.
pub async fn get(provider: &str) -> Result<Option<String>> {
    let kr = keyring().await?;
    let items = kr.search_items(&attrs(provider)).await?;
    let Some(item) = items.first() else {
        return Ok(None);
    };
    item.unlock().await.ok();
    let secret = item.secret().await?;
    Ok(Some(
        String::from_utf8(secret.to_vec()).context("secret is not UTF-8")?,
    ))
}

pub async fn delete(provider: &str) -> Result<()> {
    keyring()
        .await?
        .delete(&attrs(provider))
        .await
        .context("deleting secret")
}
