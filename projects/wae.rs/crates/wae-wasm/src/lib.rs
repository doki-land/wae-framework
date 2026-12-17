//! WAE 的浏览器 WebAssembly 值合同。
//!
//! 与 `wae-napi` 保持同一组语义：`i64/u64` 映射 `bigint`，`Bytes`
//! 映射 `Uint8Array`，窄整数先验有限性与整数性，`Option` 只表示缺失或
//! `undefined`，显式 `null` 由 `Nullable` 单独建模。本 crate 只映射值，
//! 数学规则与导出声明仍归应用。
//!
//! `#[wasm_function]` 把同一份类型化签名包成 WASM 导出，产品不直接依赖
//! `wasm-bindgen`；`#[wasm_object]` 与 N-API 的 `#[object]` 读取同一份字段
//! 定义。

#![deny(missing_docs)]

use std::collections::HashMap;

use js_sys::{Array, BigInt, Object, Reflect, Uint8Array};
use wasm_bindgen::JsCast;

pub use wae_macros::{wasm_function, wasm_object};
/// 宿主 JS 值；宏生成的实现直接使用这个类型。
pub use wasm_bindgen::JsValue;

/// `#[wasm_function]` 生成代码使用的路径；产品不应直接依赖它们。
#[doc(hidden)]
pub mod __private {
    pub use wasm_bindgen;
    pub use wasm_bindgen::JsValue;
    pub use wasm_bindgen::prelude::wasm_bindgen as wasm_bindgen_attribute;
}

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

    /// 为一个字段的转换失败补上字段名。
    pub fn field(name: &str, error: Error) -> Self {
        Self(format!("field `{name}`: {}", error.0))
    }

    /// 为一个字典键的转换失败补上键名。
    pub fn key(name: &str, error: Error) -> Self {
        Self(format!("key `{name}`: {}", error.0))
    }

    /// 为一个数组下标的转换失败补上下标。
    pub fn index(index: u32, error: Error) -> Self {
        Self(format!("index {index}: {}", error.0))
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

/// 新建一个空 JS 对象，供 [`wasm_object`] 生成的写入路径使用。
pub fn new_object() -> Result<JsValue> {
    Ok(Object::new().into())
}

/// 读取一个必须是对象的 JS 值的命名属性；缺失属性返回 `undefined`。
pub fn object_field(value: &JsValue, name: &str) -> Result<JsValue> {
    if !value.is_object() || Array::is_array(value) {
        return Err(mismatch("object", value));
    }
    Reflect::get(value, &JsValue::from_str(name)).map_err(js_error)
}

/// 校验一个 JS 值可以当作请求对象读取：非 `null` 的对象，且不是数组或函数；
/// 否则按 `expected object, got <类型>` 报告，与 N-API 端同一措辞。
pub fn expect_object(value: &JsValue) -> Result<()> {
    if value.is_null() || !value.is_object() || Array::is_array(value) || value.is_function() {
        return Err(mismatch("object", value));
    }
    Ok(())
}

/// 拒绝对象上不在允许清单里的自有可枚举字符串键。
///
/// `#[wasm_object(deny_unknown_fields)]` 生成代码用它把封闭请求的未知字段检查
/// 放到绑定边界：拼错的键显式失败，不静默忽略。
pub fn reject_unknown_fields(value: &JsValue, allowed: &[&str]) -> Result<()> {
    if !value.is_object() || Array::is_array(value) {
        return Err(mismatch("object", value));
    }
    let object: Object = value.clone().unchecked_into();
    let keys = Object::keys(&object);
    for index in 0..keys.length() {
        let key = keys.get(index);
        let Some(name) = key.as_string()
        else {
            continue;
        };
        if !allowed.iter().any(|allowed| *allowed == name) {
            return Err(Error::new(format!("unknown field `{name}`")));
        }
    }
    Ok(())
}

/// 在 JS 对象上写一个命名属性。
pub fn set_object_field(object: &JsValue, name: &str, value: JsValue) -> Result<()> {
    Reflect::set(object, &JsValue::from_str(name), &value).map_err(js_error)?;
    Ok(())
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

/// 既可省略、也可显式 `null` 的字段：`undefined`、缺失与 `null` 都读作 `None`。
///
/// 用于 JS 类型里 `field?: T | null` 的字段；输出 `None` 为 `null`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NullableField<T>(pub Option<T>);

impl<T: FromWasm> FromWasm for NullableField<T> {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if value.is_undefined() || value.is_null() {
            return Ok(Self(None));
        }
        T::from_wasm(value).map(|inner| Self(Some(inner)))
    }
}

impl<T: ToWasm> ToWasm for NullableField<T> {
    fn to_wasm(self) -> Result<JsValue> {
        match self.0 {
            Some(value) => value.to_wasm(),
            None => Ok(JsValue::NULL),
        }
    }
}

/// 固定长度元组数组：JS 数组必须恰好有 `N` 个元素。
impl<T: FromWasm, const N: usize> FromWasm for [T; N] {
    fn from_wasm(value: JsValue) -> Result<Self> {
        if !Array::is_array(&value) {
            return Err(Error::new(format!("expected an array of {N}, got {}", describe(&value))));
        }
        let array: Array = value.unchecked_into();
        let length = array.length() as usize;
        if length != N {
            return Err(Error::new(format!("expected an array of {N}, got {length} items")));
        }
        let mut items = Vec::with_capacity(N);
        for index in 0..N {
            let item = array.get(index as u32);
            items.push(T::from_wasm(item).map_err(|error| Error::index(index as u32, error))?);
        }
        Ok(items.try_into().ok().expect("length checked"))
    }
}

impl<T: ToWasm, const N: usize> ToWasm for [T; N] {
    fn to_wasm(self) -> Result<JsValue> {
        let array = Array::new();
        for item in self {
            array.push(&item.to_wasm()?);
        }
        Ok(array.into())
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
            items.push(T::from_wasm(array.get(index)).map_err(|error| Error::index(index, error))?);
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
        let object: Object = value.unchecked_into();
        // `Object.keys` 与 N-API 的 `napi_get_property_names` 同语义：
        // 只列自有、可枚举、字符串键；符号键与非枚举属性都不进入字典。
        let keys = Object::keys(&object);
        let mut map = HashMap::with_capacity(keys.length() as usize);
        for index in 0..keys.length() {
            let key = keys.get(index);
            let name = key.as_string().ok_or_else(|| Error::new("expected string keys"))?;
            // `__proto__` 会被 JS 的 `[[Set]]` 当作原型改写，静默丢键；字典入口直接拒绝。
            if name == "__proto__" {
                return Err(Error::new("dictionary key `__proto__` is reserved"));
            }
            let item = Reflect::get(&object, &key).map_err(js_error)?;
            map.insert(name.clone(), T::from_wasm(item).map_err(|error| Error::key(&name, error))?);
        }
        Ok(map)
    }
}

impl<T: ToWasm> ToWasm for HashMap<String, T> {
    fn to_wasm(self) -> Result<JsValue> {
        let object = Object::new();
        for (key, item) in self {
            if key == "__proto__" {
                return Err(Error::new("dictionary key `__proto__` is reserved"));
            }
            Reflect::set(object.as_ref(), &JsValue::from_str(&key), &item.to_wasm()?).map_err(js_error)?;
        }
        Ok(object.into())
    }
}

/// 自由形状的 JSON 值：对象、数组、字符串、布尔、数字与 `null` 原样映射。
///
/// 数字按 JS number 语义传递；精确的 64 位整数请建模成 `u64` / `i64` 字段，
/// 本类型只承载没有宽度信息的载荷。
impl FromWasm for serde_json::Value {
    fn from_wasm(value: JsValue) -> Result<Self> {
        json_from_js(&value)
    }
}

impl ToWasm for serde_json::Value {
    fn to_wasm(self) -> Result<JsValue> {
        json_to_js(&self)
    }
}

/// 把 JSON 报告写成 JS 值，保持对象与数组结构；
/// 宽整数请建模成 `u64` / `i64` 字段，本函数只承载自由形状载荷。
pub fn json_to_js(value: &serde_json::Value) -> Result<JsValue> {
    json_value_to_js(value)
}

/// 把 JSON 文本解析后写成 JS 值；文本非法时返回 `invalid_json`。
///
/// 供导出层消费领域核心的 JSON 文本，而不需要自己依赖 `serde_json`。
pub fn json_text_to_js(text: &str) -> Result<JsValue> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|error| Error::new(format!("invalid_json: {error}")))?;
    json_to_js(&value)
}

/// 把 JS 值读成 `serde_json::Value`；函数、符号等不可表示的值显式失败。
pub fn js_to_json(value: &JsValue) -> Result<serde_json::Value> {
    json_from_js(value)
}

fn json_value_to_js(value: &serde_json::Value) -> Result<JsValue> {
    Ok(match value {
        serde_json::Value::Null => JsValue::NULL,
        serde_json::Value::Bool(inner) => JsValue::from_bool(*inner),
        serde_json::Value::Number(number) => match number.as_i64() {
            Some(inner) => JsValue::from_f64(inner as f64),
            None => JsValue::from_f64(number.as_f64().unwrap_or(f64::NAN)),
        },
        serde_json::Value::String(text) => JsValue::from_str(text),
        serde_json::Value::Array(items) => {
            let array = Array::new();
            for item in items {
                array.push(&json_to_js(item)?);
            }
            array.into()
        }
        serde_json::Value::Object(map) => {
            let object = Object::new();
            for (key, item) in map {
                Reflect::set(object.as_ref(), &JsValue::from_str(key), &json_to_js(item)?).map_err(js_error)?;
            }
            object.into()
        }
    })
}

fn json_from_js(value: &JsValue) -> Result<serde_json::Value> {
    if value.is_null() || value.is_undefined() {
        return Ok(serde_json::Value::Null);
    }
    if let Some(inner) = value.as_bool() {
        return Ok(serde_json::Value::Bool(inner));
    }
    if value.is_bigint() {
        let big: BigInt = value.clone().unchecked_into();
        if let Ok(exact) = u64::try_from(big.clone()) {
            return Ok(serde_json::Value::Number(exact.into()));
        }
        if let Ok(exact) = i64::try_from(big) {
            return Ok(serde_json::Value::Number(exact.into()));
        }
        return Err(Error::new("expected a bigint in the 64-bit range"));
    }
    if let Some(number) = value.as_f64() {
        if number.is_finite() && number.fract() == 0.0 && number.abs() <= MAX_SAFE_INTEGER {
            return Ok(serde_json::Value::Number((number as i64).into()));
        }
        return serde_json::Number::from_f64(number).map(serde_json::Value::Number).ok_or_else(|| Error::new("expected a finite number"));
    }
    if let Some(text) = value.as_string() {
        return Ok(serde_json::Value::String(text));
    }
    if Array::is_array(value) {
        let array: Array = value.clone().unchecked_into();
        let mut items = Vec::with_capacity(array.length() as usize);
        for index in 0..array.length() {
            items.push(json_from_js(&array.get(index))?);
        }
        return Ok(serde_json::Value::Array(items));
    }
    if value.is_object() {
        let keys = Reflect::own_keys(value).map_err(js_error)?;
        let mut map = serde_json::Map::with_capacity(keys.length() as usize);
        for index in 0..keys.length() {
            let key = keys.get(index);
            let name = key.as_string().ok_or_else(|| Error::new("expected string keys"))?;
            map.insert(name, json_from_js(&Reflect::get(value, &key).map_err(js_error)?)?);
        }
        return Ok(serde_json::Value::Object(map));
    }
    Err(Error::new(format!("expected a JSON value, got {}", describe(value))))
}

/// 选择请求或报告里宽整数位置的谓词。
///
/// 路径按点分隔，数组元素追加 `[]`，例如 `reasoning[].params.index`。
pub type MathFields = fn(&str) -> bool;

/// 该值里没有任何字段是宽整数。
pub fn no_math(_path: &str) -> bool {
    false
}

/// 把 JSON 报告写进 JS；`math` 命中的路径写成 `bigint`。
///
/// 报告层的宽整数可能以 JSON 数字或十进制字符串保存，两种写法都按
/// `u64` 精确读取；其他值保持 JSON 形状。宿主不需要把整份报告先转成
/// 字符串，也不需要自己再走一遍路径表。
pub fn json_to_js_with(value: &serde_json::Value, math: MathFields) -> Result<JsValue> {
    to_js(value, "", math)
}

fn to_js(value: &serde_json::Value, path: &str, math: MathFields) -> Result<JsValue> {
    match value {
        serde_json::Value::Null => Ok(JsValue::NULL),
        serde_json::Value::Bool(inner) => Ok(JsValue::from_bool(*inner)),
        serde_json::Value::Number(number) if math(path) => {
            let exact = number.as_u64().ok_or_else(|| Error::new(format!("expected `{path}` to be a non-negative integer")))?;
            Ok(BigInt::from(exact).into())
        }
        serde_json::Value::Number(number) => Ok(JsValue::from_f64(number.as_f64().unwrap_or(f64::NAN))),
        serde_json::Value::String(text) if math(path) => {
            let exact = text.parse::<u64>().map_err(|_| Error::new(format!("expected `{path}` to be a decimal integer")))?;
            Ok(BigInt::from(exact).into())
        }
        serde_json::Value::String(text) => Ok(JsValue::from_str(text)),
        serde_json::Value::Array(items) => {
            let array = Array::new();
            let child = format!("{path}[]");
            for item in items {
                array.push(&to_js(item, &child, math)?);
            }
            Ok(array.into())
        }
        serde_json::Value::Object(map) => {
            let object = Object::new();
            for (key, item) in map {
                let child = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                Reflect::set(object.as_ref(), &JsValue::from_str(key), &to_js(item, &child, math)?).map_err(js_error)?;
            }
            Ok(object.into())
        }
    }
}

/// 要求 `math` 命中的请求路径都是 `bigint`。
///
/// 反序列化前调用：`u64` 字段只接受 `bigint`，数字或字符串在进入领域
/// 之前就失败，错误里带字段路径。
pub fn require_bigint_paths(value: &JsValue, math: MathFields) -> Result<()> {
    require_bigints(value, "", math)
}

fn require_bigints(value: &JsValue, path: &str, math: MathFields) -> Result<()> {
    if math(path) {
        // 可选字段的缺失与显式 `null` 由调用方的 `Option` 决定。
        if value.is_null() || value.is_undefined() {
            return Ok(());
        }
        if !value.is_bigint() {
            return Err(Error::new(format!("expected bigint at `{path}`, got {}", describe(value))));
        }
        return Ok(());
    }
    if Array::is_array(value) {
        let array: Array = value.clone().unchecked_into();
        let child = format!("{path}[]");
        for index in 0..array.length() {
            require_bigints(&array.get(index), &child, math)?;
        }
        return Ok(());
    }
    if value.is_object() && !value.is_null() {
        let keys = Reflect::own_keys(value).map_err(js_error)?;
        for index in 0..keys.length() {
            let key = keys.get(index);
            let name = key.as_string().ok_or_else(|| Error::new("expected string keys"))?;
            let child = if path.is_empty() { name.clone() } else { format!("{path}.{name}") };
            require_bigints(&Reflect::get(value, &key).map_err(js_error)?, &child, math)?;
        }
    }
    Ok(())
}
