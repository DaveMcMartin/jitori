use std::env;
use std::path::PathBuf;
use std::str::FromStr;

use url::{Host, Url};

use crate::error::AppError;

#[derive(Clone, Debug)]
pub struct Config {
    pub database_url: String,
    pub listen_addr: String,
    pub app_origin: Option<String>,
    pub audio_base_url: String,
    pub mecab_cache_dir: Option<PathBuf>,
}

pub fn is_local_host(host: &str) -> bool {
    Url::parse(&format!("http://{host}"))
        .ok()
        .is_some_and(|url| is_local_url(&url))
}

pub fn is_local_origin(origin: &str) -> bool {
    Url::parse(origin)
        .ok()
        .is_some_and(|url| is_local_url(&url))
}

fn is_local_url(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

impl Config {
    pub fn from_env() -> Self {
        let database_url = env::var("DATABASE_URL").unwrap_or_else(|_| {
            let path = env::var("DATABASE_PATH").unwrap_or_else(|_| "jitori.sqlite".into());
            format!("sqlite://{path}?mode=rwc")
        });
        Self {
            database_url,
            listen_addr: env::var("LISTEN_ADDR").unwrap_or_else(|_| "127.0.0.1:8080".into()),
            app_origin: env::var("APP_ORIGIN")
                .ok()
                .filter(|value| !value.is_empty()),
            audio_base_url: env::var("AUDIO_BASE_URL")
                .ok()
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "https://jitori-storage.davidmartins.net".into()),
            mecab_cache_dir: env::var_os("MECAB_CACHE_DIR")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
        }
    }

    pub fn is_development(&self) -> bool {
        self.app_origin.as_deref().is_none_or(is_local_origin)
    }

    fn local_listen_addr(&self) -> bool {
        self.listen_addr.starts_with("127.")
            || self.listen_addr.starts_with("localhost:")
            || self.listen_addr.starts_with("[::1]:")
    }

    pub fn origin(&self) -> String {
        self.app_origin
            .clone()
            .unwrap_or_else(|| "http://localhost:8080".into())
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if let Some(origin) = &self.app_origin {
            let url = Url::parse(origin).map_err(|_| {
                AppError::new(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "APP_ORIGIN is invalid",
                )
            })?;
            if !matches!(url.scheme(), "http" | "https") || url.host().is_none() {
                return Err(AppError::new(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "APP_ORIGIN must be an HTTP(S) origin",
                ));
            }
        }
        let audio = Url::parse(&self.audio_base_url).map_err(|_| {
            AppError::new(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "AUDIO_BASE_URL is invalid",
            )
        })?;
        if !matches!(audio.scheme(), "http" | "https") || audio.host().is_none() {
            return Err(AppError::new(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "AUDIO_BASE_URL must be an HTTP(S) URL",
            ));
        }
        if self.app_origin.is_none() && !self.local_listen_addr() {
            return Err(AppError::new(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "APP_ORIGIN is required for non-local listen addresses",
            ));
        }
        if self.is_development() {
            return Ok(());
        }
        let options =
            sqlx::sqlite::SqliteConnectOptions::from_str(&self.database_url).map_err(|_| {
                AppError::new(
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "DATABASE_URL is invalid",
                )
            })?;
        if !options.get_filename().is_absolute() {
            return Err(AppError::new(
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "DATABASE_PATH must be an absolute path in production",
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(origin: Option<&str>, database_url: &str) -> Config {
        Config {
            database_url: database_url.into(),
            listen_addr: "127.0.0.1:8080".into(),
            app_origin: origin.map(str::to_string),
            audio_base_url: "https://audio.example.test".into(),
            mecab_cache_dir: None,
        }
    }

    #[test]
    fn development_allows_relative_database() {
        for origin in [
            None,
            Some("http://localhost:8080"),
            Some("http://[::1]:8080"),
        ] {
            let config = config(origin, "sqlite://jitori.sqlite?mode=rwc");
            assert!(config.is_development());
            config.validate().unwrap();
        }
    }

    #[test]
    fn production_requires_absolute_database_path() {
        let config = config(
            Some("https://jitori.example"),
            "sqlite://jitori.sqlite?mode=rwc",
        );
        assert!(!config.is_development());
        assert!(config.validate().unwrap_err().message.contains("absolute"));
    }

    #[test]
    fn production_accepts_absolute_path() {
        let config = config(
            Some("https://jitori.example"),
            "sqlite:///tmp/jitori.sqlite?mode=rwc",
        );
        config.validate().unwrap();
    }

    #[test]
    fn non_local_listen_addr_requires_app_origin() {
        let mut dev_config = config(None, "sqlite://jitori.sqlite?mode=rwc");
        dev_config.listen_addr = "0.0.0.0:8080".into();
        assert!(
            dev_config
                .validate()
                .unwrap_err()
                .message
                .contains("APP_ORIGIN")
        );

        let mut public_config = config(
            Some("https://jitori.example"),
            "sqlite:///tmp/jitori.sqlite?mode=rwc",
        );
        public_config.listen_addr = "0.0.0.0:8080".into();
        public_config.validate().unwrap();
    }

    #[test]
    fn audio_base_url_must_be_http() {
        let mut config = config(None, "sqlite://jitori.sqlite?mode=rwc");
        config.audio_base_url = "s3://bucket".into();
        assert!(
            config
                .validate()
                .unwrap_err()
                .message
                .contains("AUDIO_BASE_URL")
        );
    }

    #[test]
    fn local_host_detection_handles_ipv6() {
        assert!(is_local_host("localhost:8080"));
        assert!(is_local_host("127.0.0.1:8080"));
        assert!(is_local_host("[::1]:8080"));
        assert!(!is_local_host("evil.example"));
        assert!(!is_local_origin("https://evil.example"));
    }
}
