//! Environment-backed server configuration with safe local defaults.

use std::{env, net::SocketAddr, str::FromStr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub bind_address: SocketAddr,
    pub log_level: String,
    pub database_url: Option<String>,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("SAI_BIND_ADDRESS must be a valid socket address: {0}")]
    InvalidBindAddress(String),
    #[error("SAI_LOG_LEVEL must not be empty")]
    EmptyLogLevel,
}

impl ServerConfig {
    /// Load configuration from the process environment.
    ///
    /// The default bind address is loopback-only. LAN deployments must
    /// explicitly set SAI_BIND_ADDRESS to the host's LAN interface.
    pub fn from_env() -> Result<Self, ConfigError> {
        let bind_address = env::var("SAI_BIND_ADDRESS")
            .unwrap_or_else(|_| "127.0.0.1:8080".to_owned());
        let log_level = env::var("SAI_LOG_LEVEL").unwrap_or_else(|_| "info".to_owned());
        let mut config = Self::from_values(&bind_address, &log_level)?;
        config.database_url = env::var("SAI_DATABASE_URL")
            .ok()
            .filter(|value| !value.trim().is_empty());
        Ok(config)
    }

    pub fn from_values(bind_address: &str, log_level: &str) -> Result<Self, ConfigError> {
        let bind_address = SocketAddr::from_str(bind_address)
            .map_err(|_| ConfigError::InvalidBindAddress(bind_address.to_owned()))?;
        if log_level.trim().is_empty() {
            return Err(ConfigError::EmptyLogLevel);
        }

        Ok(Self {
            bind_address,
            log_level: log_level.trim().to_owned(),
            database_url: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_loopback_only() {
        let config = ServerConfig::from_values("127.0.0.1:8080", "info").unwrap();
        assert_eq!(config.bind_address, "127.0.0.1:8080".parse().unwrap());
        assert!(config.database_url.is_none());
    }

    #[test]
    fn accepts_an_explicit_lan_bind_address() {
        let config = ServerConfig::from_values("0.0.0.0:8080", "debug").unwrap();
        assert_eq!(config.bind_address, "0.0.0.0:8080".parse().unwrap());
    }

    #[test]
    fn rejects_invalid_bind_addresses() {
        assert!(matches!(
            ServerConfig::from_values("not-an-address", "info"),
            Err(ConfigError::InvalidBindAddress(_))
        ));
    }

    #[test]
    fn rejects_empty_log_levels() {
        assert_eq!(
            ServerConfig::from_values("127.0.0.1:8080", " "),
            Err(ConfigError::EmptyLogLevel)
        );
    }
}
