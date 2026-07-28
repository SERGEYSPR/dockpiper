use serde::{Deserialize, Serialize};
use std::{error::Error, fmt, sync::Arc};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum GatewayErrorKind {
    SocketMissing,
    PermissionDenied,
    DaemonUnavailable,
    UnsupportedEndpoint,
    IncompatibleApi,
    NotFound,
    Conflict,
    InvalidRequest,
    Timeout,
    StreamInterrupted,
    Cancelled,
    Unexpected,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GatewayError {
    pub kind: GatewayErrorKind,
    pub safe_message: Arc<str>,
    internal_detail: Option<Arc<str>>,
}

impl GatewayError {
    pub fn new(kind: GatewayErrorKind, safe_message: impl Into<Arc<str>>) -> Self {
        Self {
            kind,
            safe_message: safe_message.into(),
            internal_detail: None,
        }
    }

    pub fn with_source(
        kind: GatewayErrorKind,
        safe_message: impl Into<Arc<str>>,
        source: &(dyn Error + Send + Sync + 'static),
    ) -> Self {
        Self {
            kind,
            safe_message: safe_message.into(),
            internal_detail: Some(Arc::from(source.to_string())),
        }
    }

    pub fn internal_detail(&self) -> Option<&str> {
        self.internal_detail.as_deref()
    }
}

impl fmt::Display for GatewayError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.safe_message.fmt(formatter)
    }
}

impl Error for GatewayError {}
