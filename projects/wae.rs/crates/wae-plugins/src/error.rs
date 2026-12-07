//! 插件错误码与退出码的唯一集中定义处。
//!
//! 其它模块只构造具体的 [`PluginErrorKind`]，不再各自维护错误码、reason 或展示
//! 文案。顶层 kind 决定 [`ErrorCode`]，内层原因决定稳定 reason 与 message。

use std::{collections::BTreeMap, fmt};

use serde::{Serialize, ser::SerializeStruct};
use thiserror::Error;

/// 扫描正常结束。
pub const EXIT_OK: i32 = 0;

/// 致命错误：配置、清单、来源或 IO 失败，扫描不可信。
pub const EXIT_FAILURE: i32 = 1;

/// 降级扫描：至少一个插件失败或超预算，但其它来源仍然完成。
///
/// 数值待 `failOnPluginError` 口径确认，先集中在此处，禁止下游写魔法数字。
pub const EXIT_DEGRADED: i32 = 2;

/// 稳定错误码。序列化为本文合同的 `plugin_*` 字符串。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ErrorCode {
    /// 字段缺失、未知字段、类型错误或重复键。
    #[serde(rename = "plugin_manifest_invalid")]
    ManifestInvalid,
    /// `schema` 缺失或不是 `wae.plugin/v0`。
    #[serde(rename = "plugin_version_unsupported")]
    VersionUnsupported,
    /// `kind` 不是 `rules`。
    #[serde(rename = "plugin_kind_unsupported")]
    KindUnsupported,
    /// 作用域字段本身非法。
    #[serde(rename = "plugin_scope_invalid")]
    ScopeInvalid,
    /// 单个候选越界；只丢弃该候选。
    #[serde(rename = "plugin_scope_violation")]
    ScopeViolation,
    /// 规则 id 重复或与内置命名空间冲突。
    #[serde(rename = "plugin_rule_conflict")]
    RuleConflict,
    /// `domain` 不在应用声明列表。
    #[serde(rename = "plugin_domain_unsupported")]
    DomainUnsupported,
    /// `sha256` 与配置 pin 或清单不一致。
    #[serde(rename = "plugin_source_mismatch")]
    SourceMismatch,
    /// 核心复算与插件声称不符；只跳过该候选。
    #[serde(rename = "plugin_evidence_mismatch")]
    EvidenceMismatch,
    /// 超过候选预算；整包失败。
    #[serde(rename = "plugin_candidate_limit")]
    CandidateLimit,
    /// 超过时间预算；整包失败。
    #[serde(rename = "plugin_timeout")]
    Timeout,
    /// 读取或解析清单失败。
    #[serde(rename = "plugin_io_failed")]
    IoFailed,
}

impl ErrorCode {
    /// 稳定字符串，与序列化值一致。
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ManifestInvalid => "plugin_manifest_invalid",
            Self::VersionUnsupported => "plugin_version_unsupported",
            Self::KindUnsupported => "plugin_kind_unsupported",
            Self::ScopeInvalid => "plugin_scope_invalid",
            Self::ScopeViolation => "plugin_scope_violation",
            Self::RuleConflict => "plugin_rule_conflict",
            Self::DomainUnsupported => "plugin_domain_unsupported",
            Self::SourceMismatch => "plugin_source_mismatch",
            Self::EvidenceMismatch => "plugin_evidence_mismatch",
            Self::CandidateLimit => "plugin_candidate_limit",
            Self::Timeout => "plugin_timeout",
            Self::IoFailed => "plugin_io_failed",
        }
    }

    /// 该错误对整次扫描的退出码影响。
    ///
    /// 候选级拒绝（越界、证据不符）不改变退出码；包级失败与预算耗尽进入降级。
    pub const fn exit_code(self) -> i32 {
        match self {
            Self::ScopeViolation | Self::EvidenceMismatch => EXIT_OK,
            Self::CandidateLimit | Self::Timeout => EXIT_DEGRADED,
            Self::ManifestInvalid
            | Self::VersionUnsupported
            | Self::KindUnsupported
            | Self::ScopeInvalid
            | Self::RuleConflict
            | Self::DomainUnsupported
            | Self::SourceMismatch
            | Self::IoFailed => EXIT_FAILURE,
        }
    }

    /// 包级失败：该插件本次不参与扫描。
    pub const fn is_pack_fatal(self) -> bool {
        matches!(
            self,
            Self::ManifestInvalid
                | Self::VersionUnsupported
                | Self::KindUnsupported
                | Self::ScopeInvalid
                | Self::RuleConflict
                | Self::DomainUnsupported
                | Self::SourceMismatch
                | Self::CandidateLimit
                | Self::Timeout
                | Self::IoFailed
        )
    }
}

/// Rust 侧结构化错误参数；不会加入 `PluginFailure` 的 JS 序列化字段。
pub type ErrorParams = BTreeMap<&'static str, String>;

macro_rules! params {
    () => {
        BTreeMap::new()
    };
    ($($key:literal => $value:expr),+ $(,)?) => {{
        let mut params = BTreeMap::new();
        $(params.insert($key, $value.to_string());)+
        params
    }};
}

/// 清单字段、严格解析与包入口失败的具体事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestReason {
    /// 匹配条件没有声明任何 matcher。
    EmptyMatchCondition {
        /// 所属规则 id。
        rule_id: String,
    },
    /// 一个匹配条件声明了多个 matcher。
    MatchConditionConflict {
        /// 所属规则 id。
        rule_id: String,
    },
    /// `type` 不是 `file` 或 `directory`。
    InvalidMatchType {
        /// 所属规则 id。
        rule_id: String,
    },
    /// 标量 matcher 的值为空。
    EmptyScalarMatchValue {
        /// 所属规则 id。
        rule_id: String,
        /// matcher 的 JS 字段名。
        matcher: String,
    },
    /// 枚举 matcher 含空条目。
    EmptyEnumMatchValue {
        /// 所属规则 id。
        rule_id: String,
        /// matcher 的 JS 字段名。
        matcher: String,
    },
    /// 枚举 matcher 的条目数超限。
    TooManyMatchValues {
        /// 所属规则 id。
        rule_id: String,
        /// matcher 的 JS 字段名。
        matcher: String,
        /// 实际条目数。
        actual: usize,
        /// 允许的最大条目数。
        limit: usize,
    },
    /// 包目录是符号链接或 junction。
    SymlinkPack,
    /// 包路径不是目录。
    PackNotDirectory,
    /// 清单文件是符号链接。
    SymlinkManifest,
    /// 清单路径不是普通文件。
    ManifestNotFile,
    /// 清单不是 UTF-8。
    NonUtf8,
    /// `serde_json` 拒绝了清单。
    Parse {
        /// 由解析错误分类得到的稳定 reason。
        reason: ManifestParseReason,
        /// 解析器给出的具体说明，仅用于 message。
        detail: String,
    },
    /// 扫描原文时发现重复对象键。
    DuplicateKey {
        /// 重复的键名。
        key: String,
    },
    /// 插件名称为空。
    EmptyName,
    /// 插件版本不是受支持的 semver 形状。
    InvalidVersion {
        /// 插件 id。
        plugin_id: String,
    },
    /// 插件没有声明规则。
    RulesEmpty {
        /// 插件 id。
        plugin_id: String,
    },
    /// 插件 id 非法。
    InvalidPluginId {
        /// 被拒绝的插件 id。
        plugin_id: String,
    },
    /// 插件 id 占用内置命名空间。
    ReservedPluginId {
        /// 被拒绝的插件 id。
        plugin_id: String,
        /// 保留的命名空间。
        namespace: String,
    },
    /// `source.uri` 为空。
    SourceUriEmpty,
    /// `source.sha256` 形状非法。
    SourceSha256Invalid,
    /// 本地来源使用绝对路径。
    SourceUriAbsolute,
    /// 本地来源包含父目录逃逸。
    SourceUriEscape,
    /// `appliesTo` 是空数组。
    AppliesToEmpty,
    /// `appliesTo` 含空应用 id。
    EmptyAppId,
    /// `appliesTo` 重复声明应用。
    DuplicateApp {
        /// 重复的应用 id。
        app: String,
    },
    /// `appliesTo` 声明了未知应用。
    UnknownApp {
        /// 未知应用 id。
        app: String,
    },
    /// 规则 id 非法。
    InvalidRuleId {
        /// 被拒绝的规则 id。
        rule_id: String,
    },
    /// 规则版本为空。
    EmptyRuleVersion {
        /// 所属规则 id。
        rule_id: String,
    },
    /// 规则领域为空。
    EmptyDomain {
        /// 所属规则 id。
        rule_id: String,
    },
    /// 规则没有 matcher 条件。
    EmptyMatch {
        /// 所属规则 id。
        rule_id: String,
    },
    /// 规则声明了证据白名单之外的字段。
    UnsupportedEvidence {
        /// 所属规则 id。
        rule_id: String,
        /// 不支持的证据字段。
        field: String,
    },
    /// `disposition.request` 为空。
    EmptyDispositionRequest {
        /// 所属规则 id。
        rule_id: String,
    },
    /// `disposition.requires` 含空条目。
    EmptyDispositionRequires {
        /// 所属规则 id。
        rule_id: String,
    },
    /// `disposition.onFailure` 为空。
    EmptyDispositionOnFailure {
        /// 所属规则 id。
        rule_id: String,
    },
}

/// 清单 JSON 解析错误的稳定分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManifestParseReason {
    /// JSON 语法或结束位置错误。
    Syntax,
    /// 解析器报告 IO 错误。
    Io,
    /// 未知字段。
    UnknownField,
    /// 缺少必填字段。
    MissingField,
    /// 重复字段。
    DuplicateField,
    /// 字段类型错误。
    InvalidType,
    /// 字段值非法。
    InvalidValue,
    /// 其它数据形状错误。
    InvalidShape,
}

impl ManifestParseReason {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Syntax => "syntax",
            Self::Io => "io",
            Self::UnknownField => "unknown_field",
            Self::MissingField => "missing_field",
            Self::DuplicateField => "duplicate_field",
            Self::InvalidType => "invalid_type",
            Self::InvalidValue => "invalid_value",
            Self::InvalidShape => "invalid_shape",
        }
    }
}

impl ManifestReason {
    fn reason(&self) -> &'static str {
        match self {
            Self::EmptyMatchCondition { .. } => "empty_match_condition",
            Self::MatchConditionConflict { .. } => "match_condition_conflict",
            Self::InvalidMatchType { .. } => "invalid_match_value",
            Self::EmptyScalarMatchValue { .. } | Self::EmptyEnumMatchValue { .. } => "empty_match_value",
            Self::TooManyMatchValues { .. } => "too_many_match_values",
            Self::SymlinkPack => "symlink_pack",
            Self::PackNotDirectory => "pack_not_directory",
            Self::SymlinkManifest => "symlink_manifest",
            Self::ManifestNotFile => "manifest_not_file",
            Self::NonUtf8 => "non_utf8",
            Self::Parse { reason, .. } => reason.as_str(),
            Self::DuplicateKey { .. } => "duplicate_key",
            Self::EmptyName => "empty_name",
            Self::InvalidVersion { .. } => "invalid_version",
            Self::RulesEmpty { .. } => "rules_empty",
            Self::InvalidPluginId { .. } => "invalid_plugin_id",
            Self::ReservedPluginId { .. } => "reserved_plugin_id",
            Self::SourceUriEmpty => "source_uri_empty",
            Self::SourceSha256Invalid => "source_sha256_invalid",
            Self::SourceUriAbsolute => "source_uri_absolute",
            Self::SourceUriEscape => "source_uri_escape",
            Self::AppliesToEmpty => "applies_to_empty",
            Self::EmptyAppId => "applies_to_empty",
            Self::DuplicateApp { .. } => "applies_to_duplicate",
            Self::UnknownApp { .. } => "app_unknown",
            Self::InvalidRuleId { .. } => "invalid_rule_id",
            Self::EmptyRuleVersion { .. } => "empty_rule_version",
            Self::EmptyDomain { .. } => "empty_domain",
            Self::EmptyMatch { .. } => "empty_match",
            Self::UnsupportedEvidence { .. } => "unsupported_evidence",
            Self::EmptyDispositionRequest { .. } => "empty_disposition_request",
            Self::EmptyDispositionRequires { .. } => "empty_disposition_requires",
            Self::EmptyDispositionOnFailure { .. } => "empty_disposition_on_failure",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::EmptyMatchCondition { rule_id } => format!("rule `{rule_id}` declares a matcher condition without any matcher"),
            Self::MatchConditionConflict { rule_id } => format!("rule `{rule_id}` declares more than one matcher in one condition"),
            Self::InvalidMatchType { rule_id } => {
                format!("rule `{rule_id}` declares `type` other than `file` or `directory`")
            }
            Self::EmptyScalarMatchValue { rule_id, matcher } => format!("rule `{rule_id}` declares an empty `{matcher}`"),
            Self::EmptyEnumMatchValue { rule_id, matcher } => format!("rule `{rule_id}` declares an empty `{matcher}` entry"),
            Self::TooManyMatchValues { rule_id, matcher, limit, .. } => {
                format!("rule `{rule_id}` declares more than {limit} `{matcher}` entries")
            }
            Self::SymlinkPack => "pack directory must not be a symlink or junction".to_owned(),
            Self::PackNotDirectory => "pack path must be a directory".to_owned(),
            Self::SymlinkManifest => "`plugin.json` must not be a symlink".to_owned(),
            Self::ManifestNotFile => "`plugin.json` must be a regular file".to_owned(),
            Self::NonUtf8 => "`plugin.json` must be UTF-8".to_owned(),
            Self::Parse { detail, .. } => detail.clone(),
            Self::DuplicateKey { key } => format!("`plugin.json` declares duplicate key `{key}`"),
            Self::EmptyName => "`name` must not be empty".to_owned(),
            Self::InvalidVersion { plugin_id } => format!("`version` of `{plugin_id}` is not semver"),
            Self::RulesEmpty { plugin_id } => format!("plugin `{plugin_id}` declares no rules"),
            Self::InvalidPluginId { .. } => "`id` must be a reverse-domain identifier".to_owned(),
            Self::ReservedPluginId { namespace, .. } => format!("`{namespace}` is reserved for builtin sources"),
            Self::SourceUriEmpty => "`source.uri` must not be empty".to_owned(),
            Self::SourceSha256Invalid => "`source.sha256` must be 64 lowercase hex characters".to_owned(),
            Self::SourceUriAbsolute => "`source.uri` must be relative to the project root".to_owned(),
            Self::SourceUriEscape => "`source.uri` must not contain `..`".to_owned(),
            Self::AppliesToEmpty => "`appliesTo` must list at least one application".to_owned(),
            Self::EmptyAppId => "`appliesTo` must not contain empty ids".to_owned(),
            Self::DuplicateApp { app } => format!("`appliesTo` repeats `{app}`"),
            Self::UnknownApp { app } => format!("`appliesTo` declares unknown application `{app}`"),
            Self::InvalidRuleId { .. } => "rule `id` must be a stable identifier".to_owned(),
            Self::EmptyRuleVersion { rule_id } => format!("rule `{rule_id}` must declare a version"),
            Self::EmptyDomain { rule_id } => format!("rule `{rule_id}` must declare a domain"),
            Self::EmptyMatch { rule_id } => format!("rule `{rule_id}` must declare at least one matcher condition"),
            Self::UnsupportedEvidence { rule_id, field } => {
                format!("rule `{rule_id}` declares evidence field `{field}` outside the whitelist")
            }
            Self::EmptyDispositionRequest { rule_id } => format!("rule `{rule_id}` must declare `disposition.request`"),
            Self::EmptyDispositionRequires { rule_id } => {
                format!("rule `{rule_id}` declares an empty `disposition.requires` entry")
            }
            Self::EmptyDispositionOnFailure { rule_id } => {
                format!("rule `{rule_id}` must declare `disposition.onFailure`")
            }
        }
    }

    fn params(&self) -> ErrorParams {
        match self {
            Self::EmptyMatchCondition { rule_id }
            | Self::MatchConditionConflict { rule_id }
            | Self::InvalidMatchType { rule_id }
            | Self::InvalidRuleId { rule_id }
            | Self::EmptyRuleVersion { rule_id }
            | Self::EmptyDomain { rule_id }
            | Self::EmptyMatch { rule_id }
            | Self::EmptyDispositionRequest { rule_id }
            | Self::EmptyDispositionRequires { rule_id }
            | Self::EmptyDispositionOnFailure { rule_id } => params! { "ruleId" => rule_id },
            Self::EmptyScalarMatchValue { rule_id, matcher } | Self::EmptyEnumMatchValue { rule_id, matcher } => {
                params! { "ruleId" => rule_id, "matcher" => matcher }
            }
            Self::TooManyMatchValues { rule_id, matcher, actual, limit } => {
                params! { "ruleId" => rule_id, "matcher" => matcher, "actual" => actual, "limit" => limit }
            }
            Self::DuplicateKey { key } => params! { "key" => key },
            Self::InvalidVersion { plugin_id } | Self::RulesEmpty { plugin_id } => params! { "pluginId" => plugin_id },
            Self::InvalidPluginId { plugin_id } => params! { "pluginId" => plugin_id },
            Self::ReservedPluginId { plugin_id, namespace } => params! { "pluginId" => plugin_id, "namespace" => namespace },
            Self::DuplicateApp { app } | Self::UnknownApp { app } => params! { "app" => app },
            Self::UnsupportedEvidence { rule_id, field } => params! { "ruleId" => rule_id, "field" => field },
            Self::Parse { reason, .. } => params! { "category" => reason.as_str() },
            Self::SymlinkPack
            | Self::PackNotDirectory
            | Self::SymlinkManifest
            | Self::ManifestNotFile
            | Self::NonUtf8
            | Self::EmptyName
            | Self::SourceUriEmpty
            | Self::SourceSha256Invalid
            | Self::SourceUriAbsolute
            | Self::SourceUriEscape
            | Self::AppliesToEmpty
            | Self::EmptyAppId => params!(),
        }
    }
}

/// 清单读取与路径解析失败的具体事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IoReason {
    /// 读取包目录元数据失败。
    PackUnreadable {
        /// 底层 IO 说明，仅用于 message。
        detail: String,
    },
    /// 读取清单元数据失败；既有 reason 保持 `manifest_missing`。
    ManifestMissing {
        /// 底层 IO 说明，仅用于 message。
        detail: String,
    },
    /// 读取清单内容失败。
    ManifestUnreadable {
        /// 底层 IO 说明，仅用于 message。
        detail: String,
    },
    /// 规范化包目录失败。
    PackUnresolved {
        /// 底层 IO 说明，仅用于 message。
        detail: String,
    },
}

impl IoReason {
    fn reason(&self) -> &'static str {
        match self {
            Self::PackUnreadable { .. } => "pack_unreadable",
            Self::ManifestMissing { .. } => "manifest_missing",
            Self::ManifestUnreadable { .. } => "manifest_unreadable",
            Self::PackUnresolved { .. } => "pack_unresolved",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::PackUnreadable { detail } => format!("cannot read pack directory: {detail}"),
            Self::ManifestMissing { detail } | Self::ManifestUnreadable { detail } => {
                format!("cannot read `plugin.json`: {detail}")
            }
            Self::PackUnresolved { detail } => format!("cannot resolve pack directory: {detail}"),
        }
    }

    fn params(&self) -> ErrorParams {
        params!()
    }
}

/// schema 不受支持的具体事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionReason {
    /// 缺少 `schema`。
    Missing,
    /// 声明了其它 schema。
    Unsupported {
        /// 实际声明的 schema。
        schema: String,
    },
}

impl VersionReason {
    fn reason(&self) -> &'static str {
        match self {
            Self::Missing => "schema_missing",
            Self::Unsupported { .. } => "schema_unsupported",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::Missing => "`schema` must be `wae.plugin/v0`".to_owned(),
            Self::Unsupported { schema } => format!("unsupported plugin schema `{schema}`, expected `wae.plugin/v0`"),
        }
    }

    fn params(&self) -> ErrorParams {
        match self {
            Self::Missing => params!(),
            Self::Unsupported { schema } => params! { "schema" => schema },
        }
    }
}

/// 规则冲突的具体事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleConflictReason {
    /// 包内规则 id 重复。
    DuplicateRuleId {
        /// 重复的规则 id。
        rule_id: String,
    },
    /// 规则 id 占用内置命名空间。
    BuiltinNamespace {
        /// 冲突的规则 id。
        rule_id: String,
    },
    /// 规则 id 与内置规则完全重复。
    BuiltinRuleDuplicate {
        /// 冲突的规则 id。
        rule_id: String,
    },
}

impl RuleConflictReason {
    fn reason(&self) -> &'static str {
        match self {
            Self::DuplicateRuleId { .. } => "duplicate_rule_id",
            Self::BuiltinNamespace { .. } => "builtin_namespace",
            Self::BuiltinRuleDuplicate { .. } => "builtin_rule_duplicate",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::DuplicateRuleId { rule_id } => format!("rule id `{rule_id}` is declared more than once in this pack"),
            Self::BuiltinNamespace { rule_id } => format!("rule id `{rule_id}` uses the reserved `builtin` namespace"),
            Self::BuiltinRuleDuplicate { rule_id } => format!("rule id `{rule_id}` conflicts with a builtin rule"),
        }
    }

    fn params(&self) -> ErrorParams {
        match self {
            Self::DuplicateRuleId { rule_id } | Self::BuiltinNamespace { rule_id } | Self::BuiltinRuleDuplicate { rule_id } => {
                params! { "ruleId" => rule_id }
            }
        }
    }
}

/// 作用域路径字段的名称。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScopeField {
    /// `scope.roots` 中的根。
    Root,
    /// `scope.excludes` 中的排除项。
    Exclude,
}

impl ScopeField {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Root => "root",
            Self::Exclude => "exclude",
        }
    }
}

/// 清单作用域字段非法的具体事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeInvalidReason {
    /// `roots` 为空。
    RootsEmpty,
    /// `roots` 超过数量上限。
    TooManyRoots {
        /// 实际条目数。
        actual: usize,
        /// 允许的最大条目数。
        limit: usize,
    },
    /// root 含 glob 字符。
    GlobRoot {
        /// 被拒绝的 root。
        root: String,
    },
    /// `excludes` 超过数量上限。
    TooManyExcludes {
        /// 实际条目数。
        actual: usize,
        /// 允许的最大条目数。
        limit: usize,
    },
    /// 路径为空。
    EmptyPath {
        /// 出错的字段。
        field: ScopeField,
    },
    /// 路径是绝对路径。
    AbsolutePath {
        /// 出错的字段。
        field: ScopeField,
    },
    /// 路径包含父目录逃逸。
    ParentEscape {
        /// 出错的字段。
        field: ScopeField,
    },
    /// `maxDepth` 超出范围。
    DepthOutOfRange {
        /// 实际值。
        actual: u8,
    },
    /// `maxBytes` 超出范围。
    BytesOutOfRange {
        /// 实际值。
        actual: u64,
    },
    /// 扫描请求没有 root。
    RequestRootsEmpty,
}

impl ScopeInvalidReason {
    fn reason(&self) -> &'static str {
        match self {
            Self::RootsEmpty => "roots_empty",
            Self::TooManyRoots { .. } => "too_many_roots",
            Self::GlobRoot { .. } => "glob_root",
            Self::TooManyExcludes { .. } => "too_many_excludes",
            Self::EmptyPath { .. } => "empty_path",
            Self::AbsolutePath { .. } => "absolute_path",
            Self::ParentEscape { .. } => "parent_escape",
            Self::DepthOutOfRange { .. } => "depth_out_of_range",
            Self::BytesOutOfRange { .. } => "bytes_out_of_range",
            Self::RequestRootsEmpty => "request_roots_empty",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::RootsEmpty => "`scope.roots` must not be empty".to_owned(),
            Self::TooManyRoots { limit, .. } => format!("`scope.roots` allows at most {limit} entries"),
            Self::GlobRoot { .. } => "`scope.roots` must not contain glob characters".to_owned(),
            Self::TooManyExcludes { limit, .. } => format!("`scope.excludes` allows at most {limit} entries"),
            Self::EmptyPath { field } => format!("`scope.{}` must not be empty", field.as_str()),
            Self::AbsolutePath { field } => format!("`scope.{}` must be relative", field.as_str()),
            Self::ParentEscape { field } => format!("`scope.{}` must not contain `..`", field.as_str()),
            Self::DepthOutOfRange { .. } => "`scope.maxDepth` must be between 1 and 32".to_owned(),
            Self::BytesOutOfRange { .. } => "`scope.maxBytes` must be between 1 and 2^53".to_owned(),
            Self::RequestRootsEmpty => "scan request must declare at least one root".to_owned(),
        }
    }

    fn params(&self) -> ErrorParams {
        match self {
            Self::TooManyRoots { actual, limit } | Self::TooManyExcludes { actual, limit } => {
                params! { "actual" => actual, "limit" => limit }
            }
            Self::GlobRoot { root } => params! { "root" => root },
            Self::EmptyPath { field } | Self::AbsolutePath { field } | Self::ParentEscape { field } => {
                params! { "field" => field.as_str() }
            }
            Self::DepthOutOfRange { actual } => params! { "actual" => actual },
            Self::BytesOutOfRange { actual } => params! { "actual" => actual },
            Self::RootsEmpty | Self::RequestRootsEmpty => params!(),
        }
    }
}

/// 单条候选违反已解析作用域的具体事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScopeViolationReason {
    /// 候选不在任何生效 root 内。
    OutOfRoot {
        /// 候选路径。
        path: String,
    },
    /// 候选超过深度预算。
    ExceedsDepth {
        /// 实际深度。
        depth: usize,
        /// 允许的最大深度。
        max_depth: u8,
    },
    /// 候选超过体积上限。
    ExceedsBytes {
        /// 实际体积。
        size_bytes: u64,
        /// 允许的最大体积。
        max_bytes: u64,
    },
    /// 候选是符号链接。
    Symlink {
        /// 候选路径。
        path: String,
    },
    /// 候选命中排除模式。
    Excluded {
        /// 候选路径。
        path: String,
        /// 命中的排除模式。
        pattern: String,
    },
}

impl ScopeViolationReason {
    fn reason(&self) -> &'static str {
        match self {
            Self::OutOfRoot { .. } => "out_of_root",
            Self::ExceedsDepth { .. } => "exceeds_depth",
            Self::ExceedsBytes { .. } => "exceeds_bytes",
            Self::Symlink { .. } => "symlink",
            Self::Excluded { .. } => "excluded",
        }
    }

    fn message(&self) -> String {
        match self {
            Self::OutOfRoot { .. } => "candidate is outside the declared roots".to_owned(),
            Self::ExceedsDepth { .. } => "candidate exceeds `maxDepth`".to_owned(),
            Self::ExceedsBytes { .. } => "candidate exceeds `maxBytes`".to_owned(),
            Self::Symlink { .. } => "candidate is a symlink and is not followed".to_owned(),
            Self::Excluded { .. } => "candidate matches an exclude pattern".to_owned(),
        }
    }

    fn params(&self) -> ErrorParams {
        match self {
            Self::OutOfRoot { path } | Self::Symlink { path } => params! { "path" => path },
            Self::ExceedsDepth { depth, max_depth } => params! { "depth" => depth, "maxDepth" => max_depth },
            Self::ExceedsBytes { size_bytes, max_bytes } => params! { "sizeBytes" => size_bytes, "maxBytes" => max_bytes },
            Self::Excluded { path, pattern } => params! { "path" => path, "pattern" => pattern },
        }
    }
}

/// 证据复算失败的具体事实。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvidenceReason {
    /// 证据字段不在白名单。
    UnsupportedField {
        /// 出错的证据字段。
        field: String,
    },
    /// 核心没有复算声称中的字段。
    MissingFact {
        /// 缺少事实的证据字段。
        field: String,
    },
    /// 插件声称值与核心复算值不同；reason 由字段名稳定映射。
    ClaimMismatch {
        /// 不一致的证据字段。
        field: String,
    },
}

impl EvidenceReason {
    fn reason(&self) -> &'static str {
        match self {
            Self::UnsupportedField { .. } => "unsupported_evidence",
            Self::MissingFact { .. } => "missing_fact",
            Self::ClaimMismatch { field } => mismatch_reason(field),
        }
    }

    fn message(&self) -> String {
        match self {
            Self::UnsupportedField { field } => format!("evidence field `{field}` is outside the whitelist"),
            Self::MissingFact { field } => format!("core did not recompute evidence field `{field}`"),
            Self::ClaimMismatch { field } => format!("evidence field `{field}` differs from the recomputed fact"),
        }
    }

    fn params(&self) -> ErrorParams {
        match self {
            Self::UnsupportedField { field } | Self::MissingFact { field } | Self::ClaimMismatch { field } => {
                params! { "field" => field }
            }
        }
    }
}

fn mismatch_reason(field: &str) -> &'static str {
    match field {
        "path" => "path_mismatch",
        "anchor" => "anchor_mismatch",
        "sizeBytes" => "size_mismatch",
        "mtimeDays" => "mtime_mismatch",
        "fileType" => "file_type_mismatch",
        "symlink" => "symlink_mismatch",
        "domain" => "domain_mismatch",
        "ruleId" => "rule_id_mismatch",
        "pluginId" => "plugin_id_mismatch",
        _ => "unsupported_evidence",
    }
}

/// 插件失败的结构化种类；每个顶层变体只映射一个 [`ErrorCode`]。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginErrorKind {
    /// 清单字段或严格解析失败。
    ManifestInvalid(ManifestReason),
    /// schema 版本不受支持。
    VersionUnsupported(VersionReason),
    /// 插件 kind 不受支持。
    KindUnsupported {
        /// 实际声明的 kind。
        kind: String,
    },
    /// 作用域声明非法。
    ScopeInvalid(ScopeInvalidReason),
    /// 候选违反作用域。
    ScopeViolation(ScopeViolationReason),
    /// 规则 id 冲突。
    RuleConflict(RuleConflictReason),
    /// 规则领域不受支持。
    DomainUnsupported {
        /// 规则 id。
        rule_id: String,
        /// 未知领域 id。
        domain: String,
    },
    /// 来源摘要不匹配。
    SourceMismatch {
        /// 期望的 sha256。
        expected: String,
        /// 实际的 sha256。
        actual: String,
    },
    /// 证据复算不一致。
    EvidenceMismatch(EvidenceReason),
    /// 候选数量超过预算。
    CandidateLimit {
        /// 候选上限。
        limit: usize,
    },
    /// 执行超过时间预算。
    Timeout {
        /// 已耗时（毫秒）。
        elapsed_ms: u64,
        /// 时间上限（毫秒）。
        limit_ms: u64,
    },
    /// 清单或包目录 IO 失败。
    IoFailed(IoReason),
}

impl PluginErrorKind {
    /// 从失败种类派生稳定错误码。
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::ManifestInvalid(_) => ErrorCode::ManifestInvalid,
            Self::VersionUnsupported(_) => ErrorCode::VersionUnsupported,
            Self::KindUnsupported { .. } => ErrorCode::KindUnsupported,
            Self::ScopeInvalid(_) => ErrorCode::ScopeInvalid,
            Self::ScopeViolation(_) => ErrorCode::ScopeViolation,
            Self::RuleConflict(_) => ErrorCode::RuleConflict,
            Self::DomainUnsupported { .. } => ErrorCode::DomainUnsupported,
            Self::SourceMismatch { .. } => ErrorCode::SourceMismatch,
            Self::EvidenceMismatch(_) => ErrorCode::EvidenceMismatch,
            Self::CandidateLimit { .. } => ErrorCode::CandidateLimit,
            Self::Timeout { .. } => ErrorCode::Timeout,
            Self::IoFailed(_) => ErrorCode::IoFailed,
        }
    }

    /// 从具体失败事实派生稳定 reason，而不是接受任意展示文案。
    pub fn reason(&self) -> &'static str {
        match self {
            Self::ManifestInvalid(reason) => reason.reason(),
            Self::VersionUnsupported(reason) => reason.reason(),
            Self::KindUnsupported { .. } => "kind_unsupported",
            Self::ScopeInvalid(reason) => reason.reason(),
            Self::ScopeViolation(reason) => reason.reason(),
            Self::RuleConflict(reason) => reason.reason(),
            Self::DomainUnsupported { .. } => "domain_unknown",
            Self::SourceMismatch { .. } => "source_mismatch",
            Self::EvidenceMismatch(reason) => reason.reason(),
            Self::CandidateLimit { .. } => "candidate_limit",
            Self::Timeout { .. } => "timeout",
            Self::IoFailed(reason) => reason.reason(),
        }
    }

    /// 从同一失败事实生成人类可读 message。
    pub fn message(&self) -> String {
        match self {
            Self::ManifestInvalid(reason) => reason.message(),
            Self::VersionUnsupported(reason) => reason.message(),
            Self::KindUnsupported { kind } => {
                format!("plugin kind `{kind}` is not supported, only `rules`")
            }
            Self::ScopeInvalid(reason) => reason.message(),
            Self::ScopeViolation(reason) => reason.message(),
            Self::RuleConflict(reason) => reason.message(),
            Self::DomainUnsupported { rule_id, domain } => {
                format!("rule `{rule_id}` declares unknown domain `{domain}`")
            }
            Self::SourceMismatch { expected, actual } => {
                format!("plugin source sha256 mismatch: expected `{expected}`, got `{actual}`")
            }
            Self::EvidenceMismatch(reason) => reason.message(),
            Self::CandidateLimit { limit } => format!("pack exceeded the candidate budget of {limit}"),
            Self::Timeout { elapsed_ms, limit_ms } => {
                format!("plugin timed out after {elapsed_ms}ms (limit {limit_ms}ms)")
            }
            Self::IoFailed(reason) => reason.message(),
        }
    }

    /// 返回该失败携带的 Rust 侧业务参数。
    pub fn params(&self) -> ErrorParams {
        match self {
            Self::ManifestInvalid(reason) => reason.params(),
            Self::VersionUnsupported(reason) => reason.params(),
            Self::KindUnsupported { kind } => params! { "kind" => kind },
            Self::ScopeInvalid(reason) => reason.params(),
            Self::ScopeViolation(reason) => reason.params(),
            Self::RuleConflict(reason) => reason.params(),
            Self::DomainUnsupported { rule_id, domain } => params! { "ruleId" => rule_id, "domain" => domain },
            Self::SourceMismatch { expected, actual } => params! { "expected" => expected, "actual" => actual },
            Self::EvidenceMismatch(reason) => reason.params(),
            Self::CandidateLimit { limit } => params! { "limit" => limit },
            Self::Timeout { elapsed_ms, limit_ms } => params! { "elapsedMs" => elapsed_ms, "limitMs" => limit_ms },
            Self::IoFailed(reason) => reason.params(),
        }
    }
}

/// 插件错误：code、reason、message 均由同一个 [`PluginErrorKind`] 派生。
#[derive(Debug, Clone, Error)]
#[error("{kind}")]
pub struct PluginError {
    kind: PluginErrorKind,
    message: String,
    plugin_id: Option<String>,
}

impl PluginError {
    /// 从具体失败种类构造错误。
    ///
    /// 旧的 `PluginError::new(ErrorCode, reason, message)` 已删除，避免三个字段
    /// 被独立组合。下面的写法无法通过编译：
    ///
    /// ```compile_fail
    /// use wae_plugins::{ErrorCode, PluginError};
    ///
    /// let _ = PluginError::new(ErrorCode::Timeout, "timeout", "too late");
    /// ```
    pub fn new(kind: PluginErrorKind) -> Self {
        let message = kind.message();
        Self { kind, message, plugin_id: None }
    }

    /// 失败种类，包含全部结构化业务字段。
    pub const fn kind(&self) -> &PluginErrorKind {
        &self.kind
    }

    /// 补上插件 id，便于结果归因。
    pub fn with_plugin(mut self, plugin_id: impl Into<String>) -> Self {
        self.plugin_id = Some(plugin_id.into());
        self
    }

    /// 出错插件 id；加载阶段尚不可知时为空。
    pub fn plugin_id(&self) -> Option<&str> {
        self.plugin_id.as_deref()
    }

    /// 稳定错误码。
    pub const fn code(&self) -> ErrorCode {
        self.kind.code()
    }

    /// 稳定 reason；不是展示文案。
    pub fn reason(&self) -> &'static str {
        self.kind.reason()
    }

    /// 人类可读说明。
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Rust 侧结构化参数，不加入 JS 失败条目。
    pub fn params(&self) -> ErrorParams {
        self.kind.params()
    }

    /// 该错误是否应拒绝整包。
    pub const fn is_pack_fatal(&self) -> bool {
        self.code().is_pack_fatal()
    }
}

impl fmt::Display for PluginErrorKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {} ({})", self.code().as_str(), self.message(), self.reason())
    }
}

impl Serialize for PluginError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let mut state = serializer.serialize_struct("PluginError", 4)?;
        state.serialize_field("code", self.code().as_str())?;
        state.serialize_field("reason", self.reason())?;
        state.serialize_field("message", self.message())?;
        state.serialize_field("plugin_id", &self.plugin_id)?;
        state.end()
    }
}

/// 结构化失败条目；降级扫描必须带至少一个，不得折叠为空候选。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginFailure {
    /// 插件 id；清单尚未解析成功时使用目录名。
    pub plugin_id: String,
    /// 稳定错误码。
    pub code: &'static str,
    /// 稳定 reason。
    pub reason: String,
    /// 人类可读说明。
    pub message: String,
    /// 该包本次耗时。
    pub elapsed_ms: u64,
}

impl PluginFailure {
    /// 从错误构造失败条目。
    pub fn from_error(plugin_id: impl Into<String>, error: &PluginError, elapsed_ms: u64) -> Self {
        Self {
            plugin_id: plugin_id.into(),
            code: error.code().as_str(),
            reason: error.reason().to_owned(),
            message: error.message().to_owned(),
            elapsed_ms,
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn top_level_kinds_derive_their_code_and_reason() {
        let cases = [
            (PluginErrorKind::ManifestInvalid(ManifestReason::EmptyName), ErrorCode::ManifestInvalid, "empty_name"),
            (PluginErrorKind::VersionUnsupported(VersionReason::Missing), ErrorCode::VersionUnsupported, "schema_missing"),
            (PluginErrorKind::KindUnsupported { kind: "code".to_owned() }, ErrorCode::KindUnsupported, "kind_unsupported"),
            (PluginErrorKind::ScopeInvalid(ScopeInvalidReason::RootsEmpty), ErrorCode::ScopeInvalid, "roots_empty"),
            (
                PluginErrorKind::ScopeViolation(ScopeViolationReason::OutOfRoot { path: "a".to_owned() }),
                ErrorCode::ScopeViolation,
                "out_of_root",
            ),
            (
                PluginErrorKind::RuleConflict(RuleConflictReason::DuplicateRuleId { rule_id: "r".to_owned() }),
                ErrorCode::RuleConflict,
                "duplicate_rule_id",
            ),
            (
                PluginErrorKind::DomainUnsupported { rule_id: "r".to_owned(), domain: "d".to_owned() },
                ErrorCode::DomainUnsupported,
                "domain_unknown",
            ),
            (
                PluginErrorKind::SourceMismatch { expected: "a".to_owned(), actual: "b".to_owned() },
                ErrorCode::SourceMismatch,
                "source_mismatch",
            ),
            (
                PluginErrorKind::EvidenceMismatch(EvidenceReason::ClaimMismatch { field: "sizeBytes".to_owned() }),
                ErrorCode::EvidenceMismatch,
                "size_mismatch",
            ),
            (PluginErrorKind::CandidateLimit { limit: 1 }, ErrorCode::CandidateLimit, "candidate_limit"),
            (PluginErrorKind::Timeout { elapsed_ms: 2, limit_ms: 1 }, ErrorCode::Timeout, "timeout"),
            (PluginErrorKind::IoFailed(IoReason::ManifestMissing { detail: "missing".to_owned() }), ErrorCode::IoFailed, "manifest_missing"),
        ];

        for (kind, code, reason) in cases {
            let error = PluginError::new(kind);
            assert_eq!(error.code(), code);
            assert_eq!(error.reason(), reason);
            assert!(!error.message().is_empty());
        }
    }

    #[test]
    fn same_reason_keeps_the_message_binding_of_each_fact() {
        let scalar = PluginError::new(PluginErrorKind::ManifestInvalid(ManifestReason::EmptyScalarMatchValue {
            rule_id: "rule".to_owned(),
            matcher: "nameEquals".to_owned(),
        }));
        let entries = PluginError::new(PluginErrorKind::ManifestInvalid(ManifestReason::EmptyEnumMatchValue {
            rule_id: "rule".to_owned(),
            matcher: "nameIn".to_owned(),
        }));

        assert_eq!(scalar.reason(), "empty_match_value");
        assert_eq!(entries.reason(), "empty_match_value");
        assert_eq!(scalar.message(), "rule `rule` declares an empty `nameEquals`");
        assert_eq!(entries.message(), "rule `rule` declares an empty `nameIn` entry");
        assert_eq!(scalar.params()["matcher"], "nameEquals");
    }

    #[test]
    fn plugin_failure_serialization_keeps_exactly_the_js_contract() {
        let error = PluginError::new(PluginErrorKind::CandidateLimit { limit: 10 }).with_plugin("com.example.pack");
        assert_eq!(error.to_string(), "plugin_candidate_limit: pack exceeded the candidate budget of 10 (candidate_limit)");
        assert_eq!(
            serde_json::to_value(&error).unwrap(),
            json!({
                "code": "plugin_candidate_limit",
                "reason": "candidate_limit",
                "message": "pack exceeded the candidate budget of 10",
                "plugin_id": "com.example.pack"
            })
        );

        let failure = PluginFailure::from_error("directory-fallback", &error, 42);
        let value = serde_json::to_value(failure).unwrap();

        assert_eq!(
            value,
            json!({
                "pluginId": "directory-fallback",
                "code": "plugin_candidate_limit",
                "reason": "candidate_limit",
                "message": "pack exceeded the candidate budget of 10",
                "elapsedMs": 42
            })
        );
        assert!(value.get("params").is_none());
    }
}
