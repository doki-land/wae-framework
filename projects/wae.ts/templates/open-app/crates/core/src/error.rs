//! 稳定的领域错误与能力状态契约。
//!
//! N-API 边界序列化 [`Error::payload`]，因此 CLI、skills 与 UI
//! 共享同一种机器可读的错误形态。不要新增第二套错误 schema。

use std::fmt;

use serde::Serialize;

use crate::platform::platform_name;

/// 能力不可用的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityState {
    /// 目标平台没有此能力的后端。
    UnsupportedPlatform,
    /// 平台后端存在，但应用尚未实现。
    NotImplemented,
    /// 所需的依赖或权限不可用。
    DependencyBlocked,
}

impl CapabilityState {
    /// 写入错误与审计记录的稳定代码。
    pub const fn code(self) -> &'static str {
        match self {
            Self::UnsupportedPlatform => "unsupported_platform",
            Self::NotImplemented => "not_implemented",
            Self::DependencyBlocked => "dependency_blocked",
        }
    }
}

impl fmt::Display for CapabilityState {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

/// 领域错误。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 能力因结构化原因不可用。
    #[error("{capability} is unavailable ({state}): {detail}")]
    Capability {
        /// 稳定的能力 id。
        capability: &'static str,
        /// 结构化的不可用原因。
        state: CapabilityState,
        /// 人类可读的详情。
        detail: String,
    },
    /// 已知路径上的文件系统失败。
    #[error("i/o error at {path}: {source}")]
    Io {
        /// 失败发生的路径。
        path: String,
        /// 底层错误。
        #[source]
        source: std::io::Error,
    },
    /// 其他领域失败。
    #[error("{0}")]
    Message(String),
}

impl Error {
    /// 构造结构化的能力错误。
    pub fn capability(capability: &'static str, state: CapabilityState, detail: impl Into<String>) -> Self {
        Self::Capability { capability, state, detail: detail.into() }
    }

    /// 构造文件系统错误。
    pub fn io(path: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io { path: path.into(), source }
    }

    /// 构造普通领域错误。
    pub fn message(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }

    /// 由 N-API 边界与 CLI 共享的机器可读载荷。
    pub fn payload(&self) -> ErrorPayload {
        ErrorPayload {
            code: self.code().to_string(),
            capability: capability_code(self).map(str::to_string),
            platform: platform_name().to_string(),
            message: self.to_string(),
            path: match self {
                Self::Io { path, .. } => Some(path.clone()),
                _ => None,
            },
        }
    }

    /// 稳定的错误代码，同时用作审计的 `errorCode`。
    pub fn code(&self) -> &'static str {
        match self {
            Self::Capability { state, .. } => state.code(),
            Self::Io { .. } => "io_error",
            Self::Message(_) => "message",
        }
    }
}

/// 单条领域错误的 JSON 载荷。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ErrorPayload {
    /// 稳定代码：能力状态、`io_error` 或 `message`。
    pub code: String,
    /// 当错误是能力拒绝时的能力 id。
    pub capability: Option<String>,
    /// 用于诊断的运行时平台标识。
    pub platform: String,
    /// 人类可读的消息。
    pub message: String,
    /// 当错误来自文件系统访问时的路径。
    pub path: Option<String>,
}

/// 能力错误对应的能力 id。
pub fn capability_code(error: &Error) -> Option<&'static str> {
    match error {
        Error::Capability { capability, .. } => Some(capability),
        _ => None,
    }
}

/// 领域结果别名。
pub type Result<T> = std::result::Result<T, Error>;
