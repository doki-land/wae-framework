//! N-API 能力边界处的审计轨迹。
//!
//! 每个导出的能力都会通过 [`run`] 记录，因此 CLI 与 GUI
//! 无法绕过归属。schema、脱敏、轮转与查询的
//! 实现来自共享的 `wae-audit` 契约（`wae.audit/v0`）。
//! 本模块只提供应用名、版本与领域摘要。

use std::sync::{Arc, PoisonError, RwLock};

use {{nameSnake}}_core::{Error as CoreError, Result as CoreResult};
use serde_json::Value;
use wae::audit::{Actor, Auditor, Entry, Mode, Outcome, Query};

/// 写入每条记录的应用名。
const APP: &str = "{{name}}";

static AUDITOR: RwLock<Option<Arc<Auditor>>> = RwLock::new(None);

/// 附加到记录上的目标数量与人类可读摘要。
#[derive(Debug, Clone)]
pub struct Summary {
    pub count: u64,
    pub summary: String,
}

impl Summary {
    pub fn new(count: u64, summary: impl Into<String>) -> Self {
        Self { count, summary: summary.into() }
    }
}

/// 进程级 auditor；首次使用时按环境默认值构建。
fn auditor() -> Arc<Auditor> {
    if let Some(existing) = AUDITOR.read().unwrap_or_else(PoisonError::into_inner).as_ref() {
        return Arc::clone(existing);
    }
    let built = Arc::new(Auditor::from_env(APP, env!("CARGO_PKG_VERSION")));
    let mut guard = AUDITOR.write().unwrap_or_else(PoisonError::into_inner);
    Arc::clone(guard.get_or_insert(built))
}

/// 在显式覆盖 actor/session 之后替换进程级 auditor。
pub fn configure(actor: Actor, session: Option<String>, host: Option<String>) {
    let mut builder = Auditor::builder(APP, env!("CARGO_PKG_VERSION")).actor(actor);
    if let Some(session) = session {
        builder = builder.session(session);
    }
    if let Some(host) = host {
        builder = builder.host(host);
    }
    let configured = Arc::new(builder.build());
    audit_configured(&configured);
    *AUDITOR.write().unwrap_or_else(PoisonError::into_inner) = Some(configured);
}

fn audit_configured(auditor: &Auditor) {
    let actor = auditor.actor();
    let params = serde_json::json!({
        "actorKind": actor.kind,
        "actorId": &actor.id,
        "actorSource": &actor.source,
        "session": auditor.session(),
        "host": auditor.host(),
    });
    let _ = run_with(auditor, "audit-configure", Mode::DryRun, params, || Ok(((), Summary::new(0, "audit configuration updated"))));
}

/// 记录一次能力调用，并原样返回其结果。
pub fn run<T>(capability: &str, mode: Mode, params: Value, body: impl FnOnce() -> CoreResult<(T, Summary)>) -> CoreResult<T> {
    let auditor = auditor();
    run_with(&auditor, capability, mode, params, body)
}

/// 针对显式 auditor 的 [`run`]，供测试使用。
pub fn run_with<T>(
    auditor: &Auditor,
    capability: &str,
    mode: Mode,
    params: Value,
    body: impl FnOnce() -> CoreResult<(T, Summary)>,
) -> CoreResult<T> {
    let call = auditor.call(capability, mode).params(params);
    match body() {
        Ok((value, summary)) => {
            let _ = call.targets(summary.count, summary.summary).succeed();
            Ok(value)
        }
        Err(error) => {
            let code = error.code();
            match error_outcome(&error) {
                Outcome::Rejected => {
                    let _ = call.reject(code);
                }
                _ => {
                    let _ = call.fail(code);
                }
            }
            Err(error)
        }
    }
}

/// 查询共享历史。
pub fn query(filter: &Query) -> wae::audit::AuditResult<Vec<Entry>> {
    auditor().query(filter)
}

fn error_outcome(error: &CoreError) -> Outcome {
    match error {
        CoreError::Capability { .. } => Outcome::Rejected,
        _ => Outcome::Failure,
    }
}

#[cfg(test)]
mod tests {
    use {{nameSnake}}_core::CapabilityState;
    use std::{
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    use wae::audit::ActorKind;

    use super::*;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn test_auditor() -> (Auditor, PathBuf) {
        let dir = std::env::temp_dir().join(format!("{{name}}-audit-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        let actor = Actor { kind: ActorKind::Agent, id: "agent-1".into(), source: "test".into() };
        let auditor = Auditor::builder(APP, "0.0.0").actor(actor).session("session-1").host("host-1").dir(dir.clone()).build();
        (auditor, dir)
    }

    #[test]
    fn success_is_recorded_with_targets() {
        let (auditor, dir) = test_auditor();
        run_with(&auditor, "inspect", Mode::DryRun, serde_json::json!({ "root": "C:/tmp" }), || Ok((42, Summary::new(3, "three entries"))))
            .unwrap();
        let entries = auditor.query(&Query::default()).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].capability, "inspect");
        assert_eq!(entries[0].mode, Mode::DryRun);
        assert_eq!(entries[0].outcome, Outcome::Success);
        assert_eq!(entries[0].targets.count, 3);
        assert!(entries[0].error_code.is_none());
        let text = std::fs::read_to_string(dir.join("{{name}}.jsonl")).unwrap();
        assert!(text.contains("\"schema\":\"wae.audit/v0\""));
    }

    #[test]
    fn capability_refusals_are_rejected_with_a_stable_code() {
        let (auditor, _) = test_auditor();
        let rejected = run_with(&auditor, "install-apply", Mode::Execute, Value::Null, || -> CoreResult<((), Summary)> {
            Err(CoreError::Capability { capability: "install-apply", state: CapabilityState::NotImplemented, detail: "skeleton".into() })
        });
        assert!(rejected.is_err());
        let entries = auditor.query(&Query::default()).unwrap();
        assert_eq!(entries[0].outcome, Outcome::Rejected);
        assert_eq!(entries[0].error_code.as_deref(), Some("not_implemented"));
    }

    #[test]
    fn credentials_in_params_are_redacted_before_write() {
        let (auditor, dir) = test_auditor();
        run_with(&auditor, "inspect", Mode::DryRun, serde_json::json!({ "token": "SECRET", "root": "C:/tmp" }), || {
            Ok(((), Summary::new(0, "none")))
        })
        .unwrap();
        let text = std::fs::read_to_string(dir.join("{{name}}.jsonl")).unwrap();
        assert!(!text.contains("SECRET"));
        assert!(text.contains("<redacted>"));
    }
}
