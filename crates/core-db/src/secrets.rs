use std::collections::HashMap;
use std::process::{Command, Stdio};
use std::sync::Mutex;

use crate::error::ApiError;

/// Secret values never enter SQLite or application logs. On macOS the real
/// implementation delegates to the login Keychain through `/usr/bin/security`.
pub trait SecretStore: Send + Sync {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, ApiError>;
    fn set(&self, service: &str, account: &str, value: &str) -> Result<(), ApiError>;
    fn delete(&self, service: &str, account: &str) -> Result<(), ApiError>;
}

#[derive(Debug, Default)]
pub struct MacKeychain;

impl MacKeychain {
    fn run(args: &[&str], value: Option<&str>) -> Result<std::process::Output, ApiError> {
        let mut command = Command::new("/usr/bin/security");
        command.args(args).stdin(Stdio::null());
        if value.is_some() {
            command.stdout(Stdio::piped()).stderr(Stdio::piped());
        }
        command.output().map_err(|error| {
            // Avoid including argument values: one of them can be a secret.
            ApiError::internal(format!("macOS Keychain is unavailable: {error}"))
        })
    }
}

impl SecretStore for MacKeychain {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, ApiError> {
        let output = Self::run(
            &["find-generic-password", "-a", account, "-s", service, "-w"],
            None,
        )?;
        if output.status.success() {
            let value = String::from_utf8(output.stdout)
                .map_err(|_| ApiError::internal("Keychain returned non-UTF-8 data"))?;
            return Ok(Some(value.trim_end_matches(['\r', '\n']).to_string()));
        }
        if output.status.code() == Some(44) {
            return Ok(None);
        }
        Err(ApiError::internal("Unable to read the macOS Keychain item"))
    }

    fn set(&self, service: &str, account: &str, value: &str) -> Result<(), ApiError> {
        let output = Self::run(
            &[
                "add-generic-password",
                "-U",
                "-a",
                account,
                "-s",
                service,
                "-w",
                value,
            ],
            Some(value),
        )?;
        if output.status.success() {
            Ok(())
        } else {
            Err(ApiError::internal("Unable to save the macOS Keychain item"))
        }
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), ApiError> {
        let output = Self::run(
            &["delete-generic-password", "-a", account, "-s", service],
            None,
        )?;
        if output.status.success() || output.status.code() == Some(44) {
            Ok(())
        } else {
            Err(ApiError::internal(
                "Unable to delete the macOS Keychain item",
            ))
        }
    }
}

#[derive(Debug, Default)]
pub struct MemorySecretStore {
    values: Mutex<HashMap<(String, String), String>>,
}

impl SecretStore for MemorySecretStore {
    fn get(&self, service: &str, account: &str) -> Result<Option<String>, ApiError> {
        Ok(self
            .values
            .lock()
            .map_err(|_| ApiError::internal("secret store lock poisoned"))?
            .get(&(service.to_string(), account.to_string()))
            .cloned())
    }

    fn set(&self, service: &str, account: &str, value: &str) -> Result<(), ApiError> {
        self.values
            .lock()
            .map_err(|_| ApiError::internal("secret store lock poisoned"))?
            .insert(
                (service.to_string(), account.to_string()),
                value.to_string(),
            );
        Ok(())
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), ApiError> {
        self.values
            .lock()
            .map_err(|_| ApiError::internal("secret store lock poisoned"))?
            .remove(&(service.to_string(), account.to_string()));
        Ok(())
    }
}
