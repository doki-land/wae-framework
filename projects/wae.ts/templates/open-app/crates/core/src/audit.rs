//! 领域侧为共享 `wae.audit/v0` 记录预留的字段。
//!
//! schema、actor、host、session、时间戳、时长与脱敏由 `wae::audit` 拥有。
//! 本模块只预留领域必须在能力边界处提供的字段。
//! 不要在这里再长出第二套审计 schema。

use serde::Serialize;

use crate::{
    inspect::InspectionReport,
    install::{InstallPlan, UninstallPlan},
};

/// 由领域、N-API 边界与 skills 共享的能力 id。
pub mod capability_ids {
    /// 可移植的目录检查。
    pub const INSPECT: &str = "inspect";
    /// 安装或升级规划。
    pub const INSTALL_PLAN: &str = "install-plan";
    /// 安装或升级执行。
    pub const INSTALL_APPLY: &str = "install-apply";
    /// 卸载规划。
    pub const UNINSTALL_PLAN: &str = "uninstall-plan";
    /// 卸载执行。
    pub const UNINSTALL_APPLY: &str = "uninstall-apply";
    /// 报告给消费方的公开安装或升级能力。
    pub const HOST_INSTALL: &str = "host-install";
    /// 报告给消费方的公开卸载能力。
    pub const HOST_UNINSTALL: &str = "host-uninstall";
    /// GUI 宿主能力。
    pub const GUI: &str = "gui";
    /// 打开 GUI 窗口。
    pub const GUI_OPEN: &str = "gui-open";
    /// GUI 事件泵。
    pub const GUI_PUMP: &str = "gui-pump";
    /// 关闭 GUI 窗口。
    pub const GUI_CLOSE: &str = "gui-close";
    /// GUI 状态探测。
    pub const GUI_STATUS: &str = "gui-status";
    /// 能力报告。
    pub const CAPABILITIES: &str = "capabilities";
    /// 版本报告。
    pub const VERSION: &str = "version";
    /// 审计查询。
    pub const AUDIT_QUERY: &str = "audit-query";
    /// 审计配置。
    pub const AUDIT_CONFIGURE: &str = "audit-configure";
}

/// 领域为一条审计记录贡献的字段。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditFields {
    /// 能力 id。
    pub capability: String,
    /// 受影响目标的数量。
    pub target_count: u64,
    /// 人类可读的目标摘要。
    pub target_summary: String,
}

impl AuditFields {
    /// 已完成检查对应的字段。
    pub fn for_report(report: &InspectionReport) -> Self {
        Self {
            capability: capability_ids::INSPECT.to_string(),
            target_count: report.entries.len() as u64,
            target_summary: format!("{} entries under {} ({} bytes)", report.entry_count, report.root, report.total_bytes),
        }
    }

    /// 安装计划对应的字段。
    pub fn for_install_plan(plan: &InstallPlan) -> Self {
        Self {
            capability: capability_ids::INSTALL_PLAN.to_string(),
            target_count: plan.actions.len() as u64,
            target_summary: format!("{} action(s) for {} {} (upgrade={})", plan.actions.len(), plan.app, plan.version, plan.upgrade),
        }
    }

    /// 卸载计划对应的字段。
    pub fn for_uninstall_plan(plan: &UninstallPlan) -> Self {
        Self {
            capability: capability_ids::UNINSTALL_PLAN.to_string(),
            target_count: plan.actions.len() as u64,
            target_summary: format!("{} action(s) for {}", plan.actions.len(), plan.app),
        }
    }
}
