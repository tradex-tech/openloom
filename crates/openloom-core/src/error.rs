use serde::{Deserialize, Serialize, Serializer};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export, export_to = "../../../src/core/types/generated/"))]
#[serde(rename_all = "camelCase")]
pub struct AppErrorPayload {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Invalid GGUF file: {0}")]
    GgufInvalid(String),

    #[error("Unsupported GGUF version: {0}")]
    GgufUnsupportedVersion(u32),

    #[error("I/O error: {0}")]
    Io(String),

    #[error("Hardware probe failed: {0}")]
    HardwareProbe(String),

    #[error("Engine not found: {0}")]
    EngineNotFound(String),

    #[error("Engine unsupported: {0}")]
    EngineUnsupported(String),

    #[error("Engine start failed: {0}")]
    EngineStartFailed(String),

    #[error("Engine out of memory: {0}")]
    EngineOom(String),

    #[error("Network error: {0}")]
    Network(String),

    #[error("Checksum mismatch: {0}")]
    ChecksumMismatch(String),

    #[error("Invalid archive: {0}")]
    ArchiveInvalid(String),

    #[error("Download task not found: {0}")]
    DownloadNotFound(String),

    #[error("Database error: {0}")]
    Database(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("No model is currently loaded: {0}")]
    ModelNotLoaded(String),

    #[error("Unauthorized: {0}")]
    Unauthorized(String),

    #[error("Port already in use: {0}")]
    PortInUse(u16),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Runtime busy: {0}")]
    RuntimeBusy(String),

    #[error("Internal error: {0}")]
    Internal(String),
}

impl AppError {
    pub fn code(&self) -> &'static str {
        match self {
            AppError::GgufInvalid(_) => "ERR_GGUF_INVALID",
            AppError::GgufUnsupportedVersion(_) => "ERR_GGUF_UNSUPPORTED_VERSION",
            AppError::Io(_) => "ERR_IO",
            AppError::HardwareProbe(_) => "ERR_HARDWARE_PROBE",
            AppError::EngineNotFound(_) => "ERR_ENGINE_NOT_FOUND",
            AppError::EngineUnsupported(_) => "ERR_ENGINE_UNSUPPORTED",
            AppError::EngineStartFailed(_) => "ERR_ENGINE_START_FAILED",
            AppError::EngineOom(_) => "ERR_ENGINE_OOM",
            AppError::Network(_) => "ERR_NETWORK",
            AppError::ChecksumMismatch(_) => "ERR_CHECKSUM_MISMATCH",
            AppError::ArchiveInvalid(_) => "ERR_ARCHIVE_INVALID",
            AppError::DownloadNotFound(_) => "ERR_DOWNLOAD_NOT_FOUND",
            AppError::Database(_) => "ERR_DATABASE",
            AppError::NotFound(_) => "ERR_NOT_FOUND",
            AppError::ModelNotLoaded(_) => "ERR_MODEL_NOT_LOADED",
            AppError::Unauthorized(_) => "ERR_UNAUTHORIZED",
            AppError::PortInUse(_) => "ERR_PORT_IN_USE",
            AppError::InvalidArgument(_) => "ERR_INVALID_ARGUMENT",
            AppError::RuntimeBusy(_) => "ERR_RUNTIME_BUSY",
            AppError::Internal(_) => "ERR_INTERNAL",
        }
    }

    pub fn detail(&self) -> Option<String> {
        match self {
            AppError::GgufInvalid(d)
            | AppError::Io(d)
            | AppError::HardwareProbe(d)
            | AppError::EngineNotFound(d)
            | AppError::EngineUnsupported(d)
            | AppError::EngineStartFailed(d)
            | AppError::EngineOom(d)
            | AppError::Network(d)
            | AppError::ChecksumMismatch(d)
            | AppError::ArchiveInvalid(d)
            | AppError::DownloadNotFound(d)
            | AppError::Database(d)
            | AppError::NotFound(d)
            | AppError::ModelNotLoaded(d)
            | AppError::Unauthorized(d)
            | AppError::InvalidArgument(d)
            | AppError::RuntimeBusy(d)
            | AppError::Internal(d) => Some(d.clone()),
            AppError::GgufUnsupportedVersion(v) => Some(format!("version={v}")),
            AppError::PortInUse(p) => Some(format!("port={p}")),
        }
    }

    pub fn to_payload(&self) -> AppErrorPayload {
        AppErrorPayload {
            code: self.code().to_string(),
            message: self.to_string(),
            detail: self.detail(),
        }
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.to_payload().serialize(serializer)
    }
}

impl From<std::io::Error> for AppError {
    fn from(err: std::io::Error) -> Self {
        AppError::Io(err.to_string())
    }
}
