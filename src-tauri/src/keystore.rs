//! Chaves de API no cofre do sistema operacional (Windows Credential Manager,
//! macOS Keychain, Secret Service no Linux). Nunca em arquivo, nunca devolvidas
//! ao frontend: a UI só sabe se a chave existe.

use crate::{error::AppResult, providers::ProviderId};

const SERVICE: &str = "PrunkiE";

fn entry(p: ProviderId) -> AppResult<keyring::Entry> {
    Ok(keyring::Entry::new(SERVICE, p.as_str())?)
}

pub fn set(p: ProviderId, key: &str) -> AppResult<()> {
    entry(p)?.set_password(key.trim())?;
    Ok(())
}

pub fn get(p: ProviderId) -> AppResult<Option<String>> {
    match entry(p)?.get_password() {
        Ok(k) => Ok(Some(k)),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

pub fn delete(p: ProviderId) -> AppResult<()> {
    match entry(p)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

pub fn has(p: ProviderId) -> bool {
    matches!(get(p), Ok(Some(_)))
}
