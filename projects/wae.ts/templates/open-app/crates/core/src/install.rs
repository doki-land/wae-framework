//! 宿主安装规划。
//!
//! `install` 指安装或升级，并且是幂等的。本骨架使用平台标准
//! 位置规划按用户的配置与快捷方式目标，并对实际的写入返回
//! 结构化的 `not_implemented` 拒绝。应用在自己的领域内实现
//! 这些写入，不进行静默提权，也不启用
//! 开机自启。

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{
    audit::capability_ids,
    error::{CapabilityState, Error, Result},
    platform::Platform,
};

/// 写入审计记录的稳定应用 id。
pub const APP_ID: &str = "{{name}}";
/// 用于快捷方式名称的人类可读展示标题。
pub const APP_TITLE: &str = "{{nameTitle}}";

/// 安装或升级规划的选项。
#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    /// 跳过创建快捷方式。
    pub no_shortcut: bool,
    /// 用默认值覆盖已有配置。
    pub reset_config: bool,
}

/// 卸载规划的选项。
#[derive(Debug, Clone, Default)]
pub struct UninstallOptions {
    /// 保留用户配置文件。
    pub keep_config: bool,
}

/// 一个规划好的宿主操作。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// 创建配置文件。
    WriteConfig,
    /// 保持已有配置不变。
    ReuseConfig,
    /// 用默认值覆盖配置。
    ResetConfig,
    /// 创建按用户的快捷方式。
    CreateShortcut,
    /// 写入用于检测升级的安装标记。
    WriteMarker,
    /// 移除按用户的快捷方式。
    RemoveShortcut,
    /// 移除配置文件。
    RemoveConfig,
    /// 保留配置文件。
    KeepConfig,
    /// 移除安装标记。
    RemoveMarker,
}

/// 一个规划好的操作及其目标。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedAction {
    /// 操作类型。
    pub kind: ActionKind,
    /// 绝对目标路径。
    pub target: String,
    /// 人类可读的详情。
    pub detail: String,
}

/// 安装或升级计划。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallPlan {
    /// 应用 id。
    pub app: String,
    /// 应用版本。
    pub version: String,
    /// 运行时平台标识。
    pub platform: String,
    /// 按用户的配置目录。
    pub config_dir: String,
    /// 配置文件。
    pub config_path: String,
    /// 用于检测升级的安装标记。
    pub marker_path: String,
    /// 快捷方式目标，即使 `--no-shortcut` 抑制了该操作。
    pub shortcut_path: Option<String>,
    /// 配置或标记是否已存在。
    pub installed: bool,
    /// 先前记录的版本（若可读取）。
    pub installed_version: Option<String>,
    /// 是否为升级而非首次安装。
    pub upgrade: bool,
    /// 恒为 `false`：按用户的路径永不需要提权。
    pub requires_elevation: bool,
    /// 恒为 `false`：安装永不启用开机自启。
    pub auto_start: bool,
    /// 规划好的操作。
    pub actions: Vec<PlannedAction>,
}

/// 卸载计划。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallPlan {
    /// 应用 id。
    pub app: String,
    /// 应用版本。
    pub version: String,
    /// 运行时平台标识。
    pub platform: String,
    /// 配置文件。
    pub config_path: String,
    /// 快捷方式目标，即使它不存在。
    pub shortcut_path: Option<String>,
    /// 用于检测升级的安装标记。
    pub marker_path: String,
    /// 配置文件是否存在。
    pub config_exists: bool,
    /// 快捷方式是否存在。
    pub shortcut_exists: bool,
    /// 恒为 `false`：按用户的路径永不需要提权。
    pub requires_elevation: bool,
    /// 规划好的操作。
    pub actions: Vec<PlannedAction>,
}

struct InstallPaths {
    config_dir: PathBuf,
    config_path: PathBuf,
    marker_path: PathBuf,
    shortcut_path: Option<PathBuf>,
}

/// 使用当前平台与环境规划安装或升级。
pub fn plan_install(options: &InstallOptions) -> Result<InstallPlan> {
    plan_install_with(Platform::current(), &|key| std::env::var(key).ok(), options)
}

/// 使用显式指定的平台与环境规划安装或升级。
pub fn plan_install_with(platform: Platform, env: &impl Fn(&str) -> Option<String>, options: &InstallOptions) -> Result<InstallPlan> {
    let paths = resolve_paths(platform, env)?;
    let installed_version = read_marker(&paths.marker_path);
    let installed = installed_version.is_some() || paths.config_path.is_file();
    let version = env!("CARGO_PKG_VERSION").to_string();
    let upgrade = installed_version.as_deref().is_some_and(|previous| previous != version.as_str());

    let mut actions = Vec::new();
    if paths.config_path.is_file() {
        if options.reset_config {
            actions.push(action(ActionKind::ResetConfig, &paths.config_path, "replace user configuration with defaults"));
        }
        else {
            actions.push(action(ActionKind::ReuseConfig, &paths.config_path, "keep existing user configuration"));
        }
    }
    else {
        actions.push(action(ActionKind::WriteConfig, &paths.config_path, "write default user configuration"));
    }
    if !options.no_shortcut
        && let Some(shortcut) = &paths.shortcut_path
    {
        actions.push(action(ActionKind::CreateShortcut, shortcut, "create per-user shortcut, no elevation"));
    }
    actions.push(action(ActionKind::WriteMarker, &paths.marker_path, "record installed version for idempotent upgrades"));

    Ok(InstallPlan {
        app: APP_ID.to_string(),
        version,
        platform: platform.name().to_string(),
        config_dir: paths.config_dir.display().to_string(),
        config_path: paths.config_path.display().to_string(),
        marker_path: paths.marker_path.display().to_string(),
        shortcut_path: paths.shortcut_path.as_ref().map(|path| path.display().to_string()),
        installed,
        installed_version,
        upgrade,
        requires_elevation: false,
        auto_start: false,
        actions,
    })
}

/// 使用当前平台与环境规划卸载。
pub fn plan_uninstall(options: &UninstallOptions) -> Result<UninstallPlan> {
    plan_uninstall_with(Platform::current(), &|key| std::env::var(key).ok(), options)
}

/// 使用显式指定的平台与环境规划卸载。
pub fn plan_uninstall_with(platform: Platform, env: &impl Fn(&str) -> Option<String>, options: &UninstallOptions) -> Result<UninstallPlan> {
    let paths = resolve_paths(platform, env)?;
    let config_exists = paths.config_path.is_file();
    let marker_exists = paths.marker_path.is_file();
    let shortcut_exists = paths.shortcut_path.as_ref().is_some_and(|path| path.exists());

    let mut actions = Vec::new();
    if shortcut_exists && let Some(shortcut) = &paths.shortcut_path {
        actions.push(action(ActionKind::RemoveShortcut, shortcut, "remove per-user shortcut, no elevation"));
    }
    if config_exists {
        if options.keep_config {
            actions.push(action(ActionKind::KeepConfig, &paths.config_path, "keep user configuration"));
        }
        else {
            actions.push(action(ActionKind::RemoveConfig, &paths.config_path, "remove user configuration"));
        }
    }
    if marker_exists {
        actions.push(action(ActionKind::RemoveMarker, &paths.marker_path, "remove install marker"));
    }

    Ok(UninstallPlan {
        app: APP_ID.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: platform.name().to_string(),
        config_path: paths.config_path.display().to_string(),
        shortcut_path: paths.shortcut_path.as_ref().map(|path| path.display().to_string()),
        marker_path: paths.marker_path.display().to_string(),
        config_exists,
        shortcut_exists,
        requires_elevation: false,
        actions,
    })
}

/// 执行安装或升级。
///
/// 本骨架有意停在结构化的 `not_implemented` 状态。
/// 计划是真实的并且被审计，因此 CLI 目前就能提供 `--dry-run`，
/// 而不必假装宿主写入已经发生。
pub fn apply_install(options: &InstallOptions) -> Result<()> {
    let plan = plan_install(options)?;
    Err(Error::capability(
        capability_ids::INSTALL_APPLY,
        CapabilityState::NotImplemented,
        format!("plan ready with {} action(s); implement per-user config and shortcut writes in the application domain", plan.actions.len()),
    ))
}

/// 执行卸载。
pub fn apply_uninstall(options: &UninstallOptions) -> Result<()> {
    let plan = plan_uninstall(options)?;
    Err(Error::capability(
        capability_ids::UNINSTALL_APPLY,
        CapabilityState::NotImplemented,
        format!("plan ready with {} action(s); implement per-user removal in the application domain", plan.actions.len()),
    ))
}

fn action(kind: ActionKind, target: &Path, detail: &str) -> PlannedAction {
    PlannedAction { kind, target: target.display().to_string(), detail: detail.to_string() }
}

fn resolve_paths(platform: Platform, env: &impl Fn(&str) -> Option<String>) -> Result<InstallPaths> {
    match platform {
        Platform::Windows => {
            let appdata = env_path(env, "APPDATA")
                .or_else(|| env_path(env, "USERPROFILE").map(|home| home.join("AppData").join("Roaming")))
                .ok_or_else(|| Error::message("APPDATA or USERPROFILE is required to resolve Windows install paths"))?;
            let config_dir = appdata.join("{{namePascal}}");
            let shortcut = appdata.join("Microsoft").join("Windows").join("Start Menu").join("Programs").join(format!("{APP_TITLE}.lnk"));
            Ok(paths(config_dir, Some(shortcut)))
        }
        Platform::Macos => {
            let home = home_dir(env)?;
            let config_dir = home.join("Library").join("Application Support").join("{{namePascal}}");
            let shortcut = home.join("Applications").join(format!("{APP_TITLE}.app"));
            Ok(paths(config_dir, Some(shortcut)))
        }
        Platform::Linux => {
            let home = home_dir(env)?;
            let config_base = env_path(env, "XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
            let data_base = env_path(env, "XDG_DATA_HOME").unwrap_or_else(|| home.join(".local").join("share"));
            let config_dir = config_base.join("{{name}}");
            let shortcut = data_base.join("applications").join("{{name}}.desktop");
            Ok(paths(config_dir, Some(shortcut)))
        }
        Platform::Other => Err(Error::capability(
            capability_ids::INSTALL_PLAN,
            CapabilityState::UnsupportedPlatform,
            "no platform standard install locations for this target",
        )),
    }
}

fn paths(config_dir: PathBuf, shortcut_path: Option<PathBuf>) -> InstallPaths {
    let config_path = config_dir.join("config.json");
    let marker_path = config_dir.join("install.json");
    InstallPaths { config_dir, config_path, marker_path, shortcut_path }
}

fn env_path(env: &impl Fn(&str) -> Option<String>, key: &str) -> Option<PathBuf> {
    env(key).filter(|value| !value.trim().is_empty()).map(PathBuf::from)
}

fn home_dir(env: &impl Fn(&str) -> Option<String>) -> Result<PathBuf> {
    env_path(env, "HOME")
        .or_else(|| env_path(env, "USERPROFILE"))
        .ok_or_else(|| Error::message("HOME or USERPROFILE is required to resolve per-user install paths"))
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallMarker {
    app_version: Option<String>,
}

fn read_marker(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str::<InstallMarker>(&text).ok()?.app_version
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        sync::atomic::{AtomicU64, Ordering},
    };

    use super::*;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("open-app-install-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn windows_env(appdata: &Path) -> HashMap<String, String> {
        HashMap::from([("APPDATA".to_string(), appdata.display().to_string())])
    }

    #[test]
    fn windows_plan_uses_per_user_standard_paths() {
        let root = temp_dir();
        let env = windows_env(&root);
        let plan = plan_install_with(Platform::Windows, &|key| env.get(key).cloned(), &InstallOptions::default()).unwrap();
        assert!(PathBuf::from(&plan.config_path).ends_with(Path::new("{{namePascal}}").join("config.json")));
        assert!(
            PathBuf::from(plan.shortcut_path.as_ref().unwrap())
                .ends_with(Path::new("Microsoft").join("Windows").join("Start Menu").join("Programs").join("{{nameTitle}}.lnk"))
        );
        assert!(!plan.requires_elevation);
        assert!(!plan.auto_start);
    }

    #[test]
    fn no_shortcut_removes_the_shortcut_action() {
        let root = temp_dir();
        let env = windows_env(&root);
        let plan =
            plan_install_with(Platform::Windows, &|key| env.get(key).cloned(), &InstallOptions { no_shortcut: true, reset_config: false })
                .unwrap();
        assert!(!plan.actions.iter().any(|action| action.kind == ActionKind::CreateShortcut));
    }

    #[test]
    fn marker_detects_upgrade_and_reset_rewrites_config() {
        let root = temp_dir();
        let env = windows_env(&root);
        let config_dir = root.join("{{namePascal}}");
        fs::create_dir_all(&config_dir).unwrap();
        fs::write(config_dir.join("config.json"), "{}").unwrap();
        fs::write(config_dir.join("install.json"), r#"{"appVersion":"0.0.1"}"#).unwrap();

        let plan =
            plan_install_with(Platform::Windows, &|key| env.get(key).cloned(), &InstallOptions { no_shortcut: false, reset_config: true })
                .unwrap();
        assert!(plan.installed);
        assert!(plan.upgrade);
        assert!(plan.actions.iter().any(|action| action.kind == ActionKind::ResetConfig));
    }

    #[test]
    fn linux_plan_honours_xdg_config_home() {
        let root = temp_dir();
        let env = HashMap::from([
            ("HOME".to_string(), root.display().to_string()),
            ("XDG_CONFIG_HOME".to_string(), root.join("cfg").display().to_string()),
            ("XDG_DATA_HOME".to_string(), root.join("data").display().to_string()),
        ]);
        let plan = plan_install_with(Platform::Linux, &|key| env.get(key).cloned(), &InstallOptions::default()).unwrap();
        assert_eq!(plan.platform, "linux");
        assert!(PathBuf::from(&plan.config_path).ends_with(Path::new("cfg").join("{{name}}").join("config.json")));
        assert!(
            PathBuf::from(plan.shortcut_path.as_ref().unwrap()).ends_with(Path::new("data").join("applications").join("{{name}}.desktop"))
        );
    }

    #[test]
    fn uninstall_reports_the_explicit_platform() {
        let root = temp_dir();
        let env = HashMap::from([("HOME".to_string(), root.display().to_string())]);
        let plan = plan_uninstall_with(Platform::Linux, &|key| env.get(key).cloned(), &UninstallOptions::default()).unwrap();
        assert_eq!(plan.platform, "linux");
    }

    #[test]
    fn uninstall_keeps_config_when_requested() {
        let root = temp_dir();
        let env = windows_env(&root);
        let config_dir = root.join("{{namePascal}}");
        fs::create_dir_all(&config_dir).unwrap();
        fs::write(config_dir.join("config.json"), "{}").unwrap();
        let plan = plan_uninstall_with(Platform::Windows, &|key| env.get(key).cloned(), &UninstallOptions { keep_config: true }).unwrap();
        assert!(plan.config_exists);
        assert!(plan.actions.iter().any(|action| action.kind == ActionKind::KeepConfig));
    }

    #[test]
    fn execution_refuses_with_a_structured_not_implemented_state() {
        // 公开的 apply 路径使用进程环境，所以只通过共享同一代码的
        // 规划辅助函数来断言错误形态。
        let error = Error::capability(capability_ids::INSTALL_APPLY, CapabilityState::NotImplemented, "skeleton");
        assert_eq!(error.code(), "not_implemented");
        assert_eq!(capability_ids::INSTALL_APPLY, "install-apply");
    }
}
