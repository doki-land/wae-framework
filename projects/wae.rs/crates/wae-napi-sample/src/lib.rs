//! 最小 N-API 消费包：只依赖 `wae-napi`。
//!
//! 导出函数与对象宏都由 `wae-napi` 自己提供，展开代码指向本目标包，
//! 生产依赖树不经过聚合门面 `wae`，也不拉入 WebView、安装器或另一宿主。
//! 值合同与 `wae-wasm-sample` 共用同一份记录：`u64` 映射 `bigint`，`Bytes`
//! 映射 `Uint8Array`，`Nullable` 建模显式 `null`，字段路径错误文本同形。

#![deny(missing_docs)]

use std::collections::HashMap;

use wae_napi::{Bytes, CallContext, Error, JsValue, Nullable, Result, function, object, register_module};

/// 双端共用的嵌套计数对象。
#[object]
#[derive(Debug, Clone, PartialEq)]
struct WideMeta {
    /// 无符号计数。
    count: u64,
    /// 可选标签；省略即不写该键。
    label: Option<String>,
}

/// 与 WASM 样例共用同一份值合同的验收记录。
#[object]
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
#[object(tag = "kind", deny_unknown_fields)]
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
#[function(js_name = "version")]
fn version() -> Result<String> {
    Ok(env!("CARGO_PKG_VERSION").to_owned())
}

/// 回显一份 `WideSample`：字段类型与 WASM 侧 `waeWideEcho` 相同。
///
/// 读取失败按 `argument 0 (sample): field \`...\`: ...` 报告，与 WASM 侧字段路径同形。
#[function(js_name = "wideEcho")]
fn wide_echo(sample: WideSample) -> Result<WideSample> {
    Ok(sample)
}

/// 旧形态导出：参数面由函数自己读取，元数据标记为 `untyped`。
#[function(js_name = "echoText")]
fn echo_text(ctx: CallContext) -> Result<JsValue> {
    let text = ctx.arg(0)?.as_string()?;
    ctx.env().string(&text)
}

/// 永不返回的失败样例，用来核对结构化错误码与嵌套字段路径。
#[function(js_name = "rejectSample")]
fn reject_sample(_sample: WideSample) -> Result<String> {
    Err(Error::invalid_input("sample rejected"))
}

/// 回显一个带标签联合值，用来核对判别键、变体成员与未知字段拒绝。
#[function(js_name = "commandEcho")]
fn command_echo(command: ShapeCommand) -> Result<ShapeCommand> {
    Ok(command)
}

register_module![version, wide_echo, echo_text, reject_sample, command_echo];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_are_registered_under_their_javascript_names() {
        assert_eq!(WAE_NAPI_EXPORT_VERSION.0, "version");
        assert_eq!(WAE_NAPI_EXPORT_WIDE_ECHO.0, "wideEcho");
        assert_eq!(WAE_NAPI_EXPORT_ECHO_TEXT.0, "echoText");
    }

    #[test]
    fn metadata_describes_the_shared_contract() {
        let json = wae_napi::metadata_json(&[wae_meta_version, wae_meta_wide_echo, wae_meta_echo_text]);
        assert!(json.contains("\"js_name\":\"wideEcho\""), "{json}");
        assert!(json.contains("export interface WideSample"), "{json}");
        assert!(json.contains("payload: Uint8Array"), "{json}");
        assert!(json.contains("\"untyped\":true"), "{json}");
    }

    #[test]
    fn tagged_enum_metadata_lists_each_variant() {
        let json = wae_napi::metadata_json(&[wae_meta_command_echo]);
        assert!(json.contains("export type ShapeCommand"), "{json}");
        assert!(json.contains("kind: \\\"add-boxy\\\""), "{json}");
        assert!(json.contains("name: string; size: [number, number, number]"), "{json}");
        assert!(json.contains("kind: \\\"clear\\\""), "{json}");
        assert!(json.contains("text?: string"), "{json}");
    }
}
