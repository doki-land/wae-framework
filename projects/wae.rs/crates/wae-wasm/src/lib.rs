//! WAE 的浏览器 WebAssembly 值合同。
//!
//! 与 `wae-napi` 保持同一组语义：`i64/u64` 映射 `bigint`，`Bytes`
//! 映射 `Uint8Array`，窄整数先验有限性与整数性，`Option` 只表示缺失或
//! `undefined`，显式 `null` 由 `Nullable` 单独建模。本 crate 只映射值，
//! 数学规则与导出声明仍归应用。

#![deny(missing_docs)]

use std::collections::HashMap;

use js_sys::{Array, BigInt, Object, Reflect, Uint8Array};
use wasm_bindgen::{JsCast, JsValue};

/// 转换失败：说明期望什么、实际是什么。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(String);

impl Error {
    /// 由说明文本构造错误。
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }

    /// 借用说明文本。
    pub fn message(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// 转换结果。
pub type Result<T> = std::result::Result<T, Error>;

/// 从 JS 值构造 Rust 值。
pub trait FromWasm: Sized {
    /// 转换一个 JS 值；失败时错误文本必须包含期望类型。
    fn from_wasm(value: JsValue) -> Result<Self>;
}

/// 把 Rust 值写成 JS 值。
pub trait ToWasm {
    /// 转换并返回 JS 值。
    fn to_wasm(self) -> Result<JsValue>;
}

fn describe(value: &JsValue) -> &'static str {
    if value.is_undefined() {
        "undefined"
    }
    else if value.is_null() {
        "null"
    }
    else if value.as_bool().is_some() {
        "boolean"
    }
    else if value.is_bigint() {
        "bigint"
    }
    else if value.is_string() {
        "string"
    }
    else if value.as_f64().is_some() {
        "number"
    }
    else if value.is_function() {
        "function"
    }
    else if Array::is_array(value) {
        "array"
    }
    else if value.is_object() {
        "object"
    }
    else {
        "unknown"
    }
}

fn mismatch(expected: &str, value: &JsValue) -> Error {
    Error::new(format!("expected {expected}, got {}", describe(value)))
}

fn js_error(error: JsValue) -> Error {
    Error::new(format!("JS operation failed with {}", describe(&error)))
}

impl FromWasm for JsValue {
    fn from_wasm(value: JsValue) -> Result<Self> {
        Ok(value)
    }
}

impl ToWasm for JsValue {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(self)
    }
}

impl FromWasm for () {
    fn from_wasm(_value: JsValue) -> Result<Self> {
        Ok(())
    }
}

impl ToWasm for () {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(JsValue::UNDEFINED)
    }
}

impl FromWasm for bool {
    fn from_wasm(value: JsValue) -> Result<Self> {
        value.as_bool().ok_or_else(|| mismatch("boolean", &value))
    }
}

impl ToWasm for bool {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(JsValue::from_bool(self))
    }
}

impl FromWasm for String {
    fn from_wasm(value: JsValue) -> Result<Self> {
        value.as_string().ok_or_else(|| mismatch("string", &value))
    }
}

impl ToWasm for String {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(JsValue::from_str(&self))
    }
}

impl ToWasm for &str {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(JsValue::from_str(self))
    }
}

/// 浮点按 IEEE 754 原样传递：`NaN`、正负无穷与负零都保留。
impl FromWasm for f64 {
    fn from_wasm(value: JsValue) -> Result<Self> {
        value.as_f64().ok_or_else(|| mismatch("number", &value))
    }
}

/// `f32` 从 JS number 读取后按 Rust 的 `as f32` 舍入。
impl FromWasm for f32 {
    fn from_wasm(value: JsValue) -> Result<Self> {
        Ok(f64::from_wasm(value)? as f32)
    }
}

impl ToWasm for f64 {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(JsValue::from_f64(self))
    }
}

impl ToWasm for f32 {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(JsValue::from_f64(f64::from(self)))
    }
}

/// JavaScript 安全整数上界。
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

fn integral_number(value: JsValue, expected: &str) -> Result<f64> {
    let raw = value.as_f64().ok_or_else(|| mismatch(expected, &value))?;
    if !raw.is_finite() || raw.fract() != 0.0 {
        return Err(Error::new(format!("expected {expected} to be a finite integer, got {}", describe(&value))));
    }
    Ok(raw)
}

macro_rules! narrow_int {
    ($($ty:ty),* $(,)?) => {
        $(
            impl FromWasm for $ty {
                fn from_wasm(value: JsValue) -> Result<Self> {
                    let raw = integral_number(value, stringify!($ty))?;
                    if raw < <$ty>::MIN as f64 || raw > <$ty>::MAX as f64 {
                        return Err(Error::new(format!(
                            "expected {} in range, got {}",
                            stringify!($ty),
                            raw
                        )));
                    }
                    Ok(raw as $ty)
                }
            }

            impl ToWasm for $ty {
                fn to_wasm(self) -> Result<JsValue> {
                    Ok(JsValue::from_f64(self as f64))
                }
            }
        )*
    };
}

narrow_int!(i8, i16, i32, u8, u16, u32);

macro_rules! platform_int {
    ($($ty:ty),* $(,)?) => {
        $(
            impl FromWasm for $ty {
                fn from_wasm(value: JsValue) -> Result<Self> {
                    let raw = integral_number(value, stringify!($ty))?;
                    if raw < -MAX_SAFE_INTEGER || raw > MAX_SAFE_INTEGER {
                        return Err(Error::new(format!(
                            "expected {} within the JavaScript safe integer range, got {}",
                            stringify!($ty),
                            raw
                        )));
                    }
                    <$ty>::try_from(raw as i64).map_err(|_| {
                        Error::new(format!("expected {} in range, got {}", stringify!($ty), raw))
                    })
                }
            }

            impl ToWasm for $ty {
                fn to_wasm(self) -> Result<JsValue> {
                    Ok(JsValue::from_f64(self as f64))
                }
            }
        )*
    };
}

platform_int!(isize, usize);

impl FromWasm for i64 {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if !value.is_bigint() {
            return Err(mismatch("bigint", &value));
        }
        let big: BigInt = value.unchecked_into();
        i64::try_from(big).map_err(|_| Error::new("expected a bigint in the i64 range"))
    }
}

impl ToWasm for i64 {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(BigInt::from(self).into())
    }
}

impl FromWasm for u64 {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if !value.is_bigint() {
            return Err(mismatch("bigint", &value));
        }
        let big: BigInt = value.unchecked_into();
        u64::try_from(big).map_err(|_| Error::new("expected a bigint in the u64 range"))
    }
}

impl ToWasm for u64 {
    fn to_wasm(self) -> Result<JsValue> {
        Ok(BigInt::from(self).into())
    }
}

/// 字节视图：与 JS `Uint8Array` 双向映射。
///
/// 读取时按视图覆盖的区间复制字节，`byteOffset` 非零的子视图同样可用；
/// `Vec<u8>` 仍映射为数值数组，两者不要混用。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl FromWasm for Bytes {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if !value.is_instance_of::<Uint8Array>() {
            return Err(mismatch("Uint8Array", &value));
        }
        let array: Uint8Array = value.unchecked_into();
        Ok(Self(array.to_vec()))
    }
}

impl ToWasm for Bytes {
    fn to_wasm(self) -> Result<JsValue> {
        let length = u32::try_from(self.0.len()).map_err(|_| Error::new("byte view is too long"))?;
        let array = Uint8Array::new_with_length(length);
        array.copy_from(&self.0);
        Ok(array.into())
    }
}

/// `Option<T>` 表示可选字段：缺失属性与 `undefined` 是 `None`。
///
/// 显式 `null` 必须用 [`Nullable`] 建模。
impl<T: FromWasm> FromWasm for Option<T> {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if value.is_undefined() {
            return Ok(None);
        }
        if value.is_null() {
            return Err(Error::new("expected undefined or an omitted field, got null; use Nullable<T> for explicit null"));
        }
        T::from_wasm(value).map(Some)
    }
}

impl<T: ToWasm> ToWasm for Option<T> {
    fn to_wasm(self) -> Result<JsValue> {
        match self {
            Some(value) => value.to_wasm(),
            None => Ok(JsValue::UNDEFINED),
        }
    }
}

/// 显式 `null`：`None` 与 JS `null` 双向映射。
///
/// `undefined` 与缺失属性不是合法输入；需要可选语义时用 `Option<T>`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Nullable<T>(pub Option<T>);

impl<T: FromWasm> FromWasm for Nullable<T> {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if value.is_null() {
            return Ok(Self(None));
        }
        if value.is_undefined() {
            return Err(Error::new("expected null or a value, got undefined"));
        }
        T::from_wasm(value).map(|inner| Self(Some(inner)))
    }
}

impl<T: ToWasm> ToWasm for Nullable<T> {
    fn to_wasm(self) -> Result<JsValue> {
        match self.0 {
            Some(value) => value.to_wasm(),
            None => Ok(JsValue::NULL),
        }
    }
}

impl<T: FromWasm> FromWasm for Vec<T> {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if !Array::is_array(&value) {
            return Err(mismatch("array", &value));
        }
        let array: Array = value.unchecked_into();
        let mut items = Vec::with_capacity(array.length() as usize);
        for index in 0..array.length() {
            items.push(T::from_wasm(array.get(index))?);
        }
        Ok(items)
    }
}

impl<T: ToWasm> ToWasm for Vec<T> {
    fn to_wasm(self) -> Result<JsValue> {
        let array = Array::new();
        for item in self {
            array.push(&item.to_wasm()?);
        }
        Ok(array.into())
    }
}

impl<T: FromWasm> FromWasm for HashMap<String, T> {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if !value.is_object() || Array::is_array(&value) {
            return Err(mismatch("object", &value));
        }
        let keys = Reflect::own_keys(&value).map_err(js_error)?;
        let mut map = HashMap::with_capacity(keys.length() as usize);
        for index in 0..keys.length() {
            let key = keys.get(index);
            let name = key.as_string().ok_or_else(|| Error::new("expected string keys"))?;
            let item = Reflect::get(&value, &key).map_err(js_error)?;
            map.insert(name, T::from_wasm(item)?);
        }
        Ok(map)
    }
}

impl<T: ToWasm> ToWasm for HashMap<String, T> {
    fn to_wasm(self) -> Result<JsValue> {
        let object = Object::new();
        for (key, item) in self {
            Reflect::set(object.as_ref(), &JsValue::from_str(&key), &item.to_wasm()?).map_err(js_error)?;
        }
        Ok(object.into())
    }
}
