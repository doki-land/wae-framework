//! WASM 值合同样例：把 `wae-wasm` 的转换用在 N-API 侧同一份验收记录上。
//!
//! 本 crate 只做一件事：导出 `waeWideEcho`，按字段类型读取 `WideSample`，
//! 再按同样类型写回。`wae wasm smoke` 与 CI 用同一份 JS 合同用例核对
//! `bigint`、`Uint8Array`、可选字段、显式 `null` 与浮点特殊值，避免
//! WASM 侧只有编译期覆盖。

#![deny(missing_docs)]

use js_sys::{Array, Object, Reflect};
use wae_wasm::{Bytes, Error, FromWasm, Nullable, Result, ToWasm};
use wasm_bindgen::{JsValue, prelude::*};

/// 双端共用的嵌套计数对象。
#[derive(Debug, Clone, PartialEq)]
struct WideMeta {
    /// 无符号计数。
    count: u64,
    /// 可选标签；省略即不写该键。
    label: Option<String>,
}

/// 双端共用的值对象验收样例。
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
    /// 32 位计数的数组，用于核对有限整数校验。
    flags: Vec<u32>,
    /// 嵌套计数对象。
    meta: WideMeta,
}

/// 读取对象属性；缺失属性得到 `undefined`，交给字段类型决定是否合法。
fn field(object: &Object, name: &str) -> Result<JsValue> {
    Reflect::get(object.as_ref(), &JsValue::from_str(name)).map_err(|_| Error::new(format!("cannot read field `{name}`")))
}

/// 按字段类型转换，并在错误前加上字段名。
fn read<T: FromWasm>(object: &Object, name: &str) -> Result<T> {
    T::from_wasm(field(object, name)?).map_err(|error| Error::new(format!("{name}: {}", error.message())))
}

/// 写入对象属性。
fn write(object: &Object, name: &str, value: JsValue) -> Result<()> {
    Reflect::set(object.as_ref(), &JsValue::from_str(name), &value).map_err(|_| Error::new(format!("cannot write field `{name}`")))?;
    Ok(())
}

/// 要求一个普通对象；数组与 `null` 都不算。
fn as_object(value: JsValue, expected: &str) -> Result<Object> {
    if value.is_null() || !value.is_object() || Array::is_array(&value) {
        return Err(Error::new(format!("expected {expected} object")));
    }
    Ok(value.unchecked_into())
}

impl FromWasm for WideMeta {
    fn from_wasm(value: JsValue) -> Result<Self> {
        let object = as_object(value, "WideMeta")?;
        Ok(Self { count: read(&object, "count")?, label: read(&object, "label")? })
    }
}

impl ToWasm for WideMeta {
    fn to_wasm(self) -> Result<JsValue> {
        let object = Object::new();
        write(&object, "count", self.count.to_wasm()?)?;
        if let Some(label) = self.label {
            write(&object, "label", label.to_wasm()?)?;
        }
        Ok(object.into())
    }
}

impl FromWasm for WideSample {
    fn from_wasm(value: JsValue) -> Result<Self> {
        let object = as_object(value, "WideSample")?;
        Ok(Self {
            id: read(&object, "id")?,
            delta: read(&object, "delta")?,
            note: read(&object, "note")?,
            payload: read(&object, "payload")?,
            ratio: read(&object, "ratio")?,
            precise: read(&object, "precise")?,
            flags: read(&object, "flags")?,
            meta: read(&object, "meta")?,
        })
    }
}

impl ToWasm for WideSample {
    fn to_wasm(self) -> Result<JsValue> {
        let object = Object::new();
        write(&object, "id", self.id.to_wasm()?)?;
        // 可选字段为 `None` 时不写键，与 N-API 侧的省略语义一致。
        if let Some(delta) = self.delta {
            write(&object, "delta", delta.to_wasm()?)?;
        }
        write(&object, "note", self.note.to_wasm()?)?;
        write(&object, "payload", self.payload.to_wasm()?)?;
        write(&object, "ratio", self.ratio.to_wasm()?)?;
        write(&object, "precise", self.precise.to_wasm()?)?;
        write(&object, "flags", self.flags.to_wasm()?)?;
        write(&object, "meta", self.meta.to_wasm()?)?;
        Ok(object.into())
    }
}

/// 样例 crate 的版本，用来确认加载的是当前构建。
#[wasm_bindgen(js_name = "waeContractVersion")]
pub fn contract_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// 回显一份 `WideSample`：字段类型与 N-API 的 `wideEcho` 相同。
///
/// 转换失败时返回 `wasm/argument-invalid: <字段路径>: <原因>`，调用方只看
/// 错误码就能区分协议错误与领域错误。
#[wasm_bindgen(js_name = "waeWideEcho")]
pub fn wide_echo(sample: JsValue) -> std::result::Result<JsValue, JsValue> {
    WideSample::from_wasm(sample)
        .and_then(|sample| sample.to_wasm())
        .map_err(|error| JsValue::from_str(&format!("wasm/argument-invalid: {}", error.message())))
}
