use std::fs;
use std::path::PathBuf;

use openloom_core::AppError;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

/// Resolves the rolling log directory (`%LOCALAPPDATA%\OpenLoom\logs` on Windows).
pub fn resolve_logs_dir() -> PathBuf {
    #[cfg(windows)]
    {
        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            return PathBuf::from(local_app_data).join("OpenLoom").join("logs");
        }
    }

    #[cfg(not(windows))]
    {
        if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
            return PathBuf::from(xdg).join("openloom").join("logs");
        }
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("openloom")
                .join("logs");
        }
    }

    std::env::temp_dir().join("openloom").join("logs")
}

/// Initializes daily rolling file logging without any sensitive payload fields.
/// Keep the returned `WorkerGuard` alive for the lifetime of the application.
pub fn init_logging() -> Result<(PathBuf, WorkerGuard), AppError> {
    let log_dir = resolve_logs_dir();
    fs::create_dir_all(&log_dir)?;

    let file_appender = tracing_appender::rolling::daily(&log_dir, "openloom.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let _ = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_ansi(false)
        .with_writer(non_blocking)
        .try_init();

    Ok((log_dir, guard))
}
