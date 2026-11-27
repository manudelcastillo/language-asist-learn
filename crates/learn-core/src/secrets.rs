//! Almacén de secretos (API keys) en el llavero del sistema.

use crate::{Error, Result};
use std::collections::HashMap;
use std::sync::Mutex;

pub trait SecretStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<String>>;
    fn set(&self, account: &str, secret: &str) -> Result<()>;
    /// Borrar un secreto inexistente es `Ok`.
    fn delete(&self, account: &str) -> Result<()>;
}

/// Llavero del sistema (Secret Service en Linux).
pub struct KeyringSecretStore {
    service: String,
}

impl KeyringSecretStore {
    pub fn new(service: &str) -> Self {
        Self {
            service: service.to_owned(),
        }
    }

    fn entry(&self, account: &str) -> Result<keyring::Entry> {
        keyring::Entry::new(&self.service, account).map_err(map_error)
    }
}

fn map_error(e: keyring::Error) -> Error {
    match e {
        keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_) => {
            Error::SecretStoreUnavailable(format!(
                "no se pudo acceder al llavero (Secret Service: gnome-keyring o KWallet): {e}"
            ))
        }
        other => Error::SecretStoreUnavailable(other.to_string()),
    }
}

impl SecretStore for KeyringSecretStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        match self.entry(account)?.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(map_error(e)),
        }
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.entry(account)?.set_password(secret).map_err(map_error)
    }

    fn delete(&self, account: &str) -> Result<()> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(map_error(e)),
        }
    }
}

/// Almacén en memoria, para tests y para ejecutar sin llavero.
#[derive(Default)]
pub struct MemorySecretStore {
    secrets: Mutex<HashMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn get(&self, account: &str) -> Result<Option<String>> {
        Ok(self.secrets.lock().unwrap().get(account).cloned())
    }

    fn set(&self, account: &str, secret: &str) -> Result<()> {
        self.secrets
            .lock()
            .unwrap()
            .insert(account.to_owned(), secret.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<()> {
        self.secrets.lock().unwrap().remove(account);
        Ok(())
    }
}

/// Almacén que siempre falla; simula un llavero no disponible.
#[cfg(any(test, feature = "test-util"))]
pub struct FailingSecretStore;

#[cfg(any(test, feature = "test-util"))]
impl FailingSecretStore {
    fn unavailable<T>() -> Result<T> {
        Err(Error::SecretStoreUnavailable(
            "llavero simulado no disponible".into(),
        ))
    }
}

#[cfg(any(test, feature = "test-util"))]
impl SecretStore for FailingSecretStore {
    fn get(&self, _account: &str) -> Result<Option<String>> {
        Self::unavailable()
    }

    fn set(&self, _account: &str, _secret: &str) -> Result<()> {
        Self::unavailable()
    }

    fn delete(&self, _account: &str) -> Result<()> {
        Self::unavailable()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_delete() {
        let store = MemorySecretStore::default();
        store.set("anthropic", "sk-1").unwrap();
        assert_eq!(store.get("anthropic").unwrap().as_deref(), Some("sk-1"));
        store.delete("anthropic").unwrap();
        assert_eq!(store.get("anthropic").unwrap(), None);
    }

    #[test]
    fn delete_missing_is_ok() {
        MemorySecretStore::default().delete("nada").unwrap();
    }

    #[test]
    fn get_missing_is_none() {
        assert_eq!(MemorySecretStore::default().get("nada").unwrap(), None);
    }
}
