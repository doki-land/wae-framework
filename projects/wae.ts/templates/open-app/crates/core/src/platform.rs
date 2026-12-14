//! 平台标识与领域能力报告。
//!
//! 平台标识仅用于诊断。能力可用性必须
//! 来自领域后端或上游 `wae` facade，绝不能来自应用代码中的
//! 操作系统比较。

use serde::Serialize;

use crate::{audit::capability_ids, error::CapabilityState};

/// 运行时平台标识。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    /// Windows 平台。
    Windows,
    /// macOS 平台。
    Macos,
    /// Linux 平台。
    Linux,
    /// 任何其他目标。
    Other,
}

impl Platform {
    /// 检测当前目标。仅用于诊断。
    pub const fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        }
        else if cfg!(target_os = "macos") {
            Self::Macos
        }
        else if cfg!(target_os = "linux") {
            Self::Linux
        }
        else {
            Self::Other
        }
    }

    /// 稳定的展示名称。
    pub const fn name(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Other => "other",
        }
    }
}

/// 当前平台的展示名称。
pub fn platform_name() -> &'static str {
    Platform::current().name()
}

/// 当前 CPU 架构。
pub fn platform_arch() -> &'static str {
    std::env::consts::ARCH
}

/// 一项能力及其可用性。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capability {
    /// 稳定的能力 id。
    pub id: String,
    /// `null` 表示可用。
    pub state: Option<CapabilityState>,
    /// 可选的说明。
    pub detail: Option<String>,
}

impl Capability {
    /// 一项可用的能力。
    pub fn available(id: &str) -> Self {
        Self { id: id.to_string(), state: None, detail: None }
    }

    /// 一项不可用的能力。
    pub fn unavailable(id: &str, state: CapabilityState, detail: impl Into<String>) -> Self {
        Self { id: id.to_string(), state: Some(state), detail: Some(detail.into()) }
    }

    /// 该能力是否可以被调用。
    pub const fn is_available(&self) -> bool {
        self.state.is_none()
    }
}

/// 领域能力报告。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    /// 运行时平台标识。
    pub platform: String,
    /// 运行时 CPU 架构。
    pub arch: String,
    /// 领域能力。N-API 边界会叠加由
    /// 上游 `wae` facade 拥有的能力，例如 `gui`。
    pub items: Vec<Capability>,
    /// 不属于能力的边界备注。
    pub notes: Vec<String>,
}

impl Capabilities {
    /// 按 id 查找一项能力。
    pub fn get(&self, id: &str) -> Option<&Capability> {
        self.items.iter().find(|item| item.id == id)
    }

    /// 某项能力是否可用。
    pub fn is_available(&self, id: &str) -> bool {
        self.get(id).is_some_and(Capability::is_available)
    }
}

/// 报告本骨架的领域能力。
pub fn capabilities() -> Capabilities {
    Capabilities {
        platform: platform_name().to_string(),
        arch: platform_arch().to_string(),
        items: vec![
            Capability::available(capability_ids::INSPECT),
            Capability::unavailable(
                capability_ids::HOST_INSTALL,
                CapabilityState::NotImplemented,
                "install planning is implemented, platform shortcut and config writes belong to the application domain",
            ),
            Capability::unavailable(
                capability_ids::HOST_UNINSTALL,
                CapabilityState::NotImplemented,
                "uninstall planning is implemented, platform removal belongs to the application domain",
            ),
        ],
        notes: Vec::new(),
    }
}
