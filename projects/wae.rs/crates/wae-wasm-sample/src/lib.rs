//! WASM 值合同样例：把 `wae-wasm` 的转换用在 N-API 侧同一份验收记录上。
//!
//! 本 crate 只做一件事：导出 `waeWideEcho`，按字段类型读取 `WideSample`，
//! 再按同样类型写回。字段读取使用与 N-API 侧相同的 `#[wasm_object]`
//! 生成代码，因此字段路径与错误文本同形。`wae wasm smoke` 与 CI 用同一份
//! JS 合同用例核对 `bigint`、`Uint8Array`、可选字段、显式 `null`、字典键
//! 与浮点特殊值。

#![deny(missing_docs)]

use std::collections::HashMap;

use wae_wasm::{Bytes, Error, Nullable, wasm_object};

/// 双端共用的嵌套计数对象。
#[wasm_object]
#[derive(Debug, Clone, PartialEq)]
struct WideMeta {
    /// 无符号计数。
    count: u64,
    /// 可选标签；省略即不写该键。
    label: Option<String>,
}

/// 双端共用的值对象验收样例。
#[wasm_object]
#[derive(Debug, Clone, PartialEq)]
struct WideSample {
    /// 无符号 64 位标识。
    id: u64,
    /// 可选的有符号偏移。
    delta: Option<i64>,
    /// 显式为 `null` 或一段文本。
    note: Nullable<String>,
    /// 字节视图。
    payload: Bytes,
    /// 双精度值，用于核对 NaN、无穷与负零。
    ratio: f64,
    /// 单精度值，用于核对 `f32` 舍入。
    precise: f32,
    /// 32 位计数的数组，用于核对有限整数校验与稀疏下标。
    flags: Vec<u32>,
    /// 嵌套计数对象。
    meta: WideMeta,
    /// 字典键：只接受自有可枚举字符串键，`__proto__` 被拒绝。
    tags: Option<HashMap<String, u32>>,
}

/// 带标签联合样例：判别键 `kind`，封闭请求拒绝未知字段。
#[wasm_object(tag = "kind", deny_unknown_fields)]
#[derive(Debug, Clone, PartialEq)]
enum ShapeCommand {
    /// 盒体尺寸命令。
    #[js_name = "add-boxy"]
    AddBoxy {
        /// 盒体名称。
        name: String,
        /// 三轴尺寸。
        size: [f32; 3],
    },
    /// 无字段的单元命令。
    #[js_name = "clear"]
    Clear,
    /// 带可选文本的命令。
    #[js_name = "note"]
    Note {
        /// 可省略的备注。
        text: Option<String>,
    },
}

/// 样例 crate 的版本，用来确认加载的是当前构建。
#[wae_wasm::wasm_function(js_name = "waeContractVersion")]
fn contract_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// 回显一份 `WideSample`：字段类型与 N-API 的 `wideEcho` 相同。
///
/// 转换失败时返回 `wasm/argument-invalid: <字段路径>: <原因>`，调用方只看
/// 错误码就能区分协议错误与领域错误。
#[wae_wasm::wasm_function(js_name = "waeWideEcho")]
fn wide_echo(sample: WideSample) -> Result<WideSample, Error> {
    Ok(sample)
}

/// 回显一个带标签联合值，用来核对判别键、变体成员与未知字段拒绝。
#[wae_wasm::wasm_function(js_name = "waeCommandEcho")]
fn command_echo(command: ShapeCommand) -> Result<ShapeCommand, Error> {
    Ok(command)
}
