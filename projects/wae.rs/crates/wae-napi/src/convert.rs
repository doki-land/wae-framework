//! JS ↔ Rust 值转换。
//!
//! 这里是「签名即契约」的落地层：导出的 Rust 函数直接写领域类型，
//! 参数与返回值的转换、类型错误文本以及 TypeScript 声明都由同一组 trait 决定。
//! 转换失败必须说清「期望什么、实际是什么」，不得回落 `napi status N`。

use std::collections::HashMap;

use crate::{Env, Error, JsValue, Result};

/// 从 JS 值构造 Rust 值。
pub trait FromJs: Sized {
    /// 转换一个 JS 值；失败时错误文本必须包含期望类型。
    fn from_js(value: JsValue) -> Result<Self>;
}

/// 把 Rust 值写入 JS。
pub trait ToJs {
    /// 转换并写入当前环境。
    fn to_js(self, env: Env) -> Result<JsValue>;
}

/// 任意 serde 类型的 JSON 直通包装。
///
/// 用于领域类型尚未提供 `FromJs` / `ToJs` 的场合；边界上按 JSON 结构转换，
/// 不做字段级强类型检查。优先为新导出写 `#[object]`，只在迁移期或自由形状数据上用它。
#[derive(Debug, Clone, PartialEq)]
pub struct Json<T>(pub T);

fn mismatch(expected: &str, value: JsValue) -> Error {
    Error::new(format!("expected {expected}, got {}", value.describe()))
}

impl FromJs for JsValue {
    fn from_js(value: JsValue) -> Result<Self> {
        Ok(value)
    }
}

impl ToJs for JsValue {
    fn to_js(self, _env: Env) -> Result<JsValue> {
        Ok(self)
    }
}

impl FromJs for () {
    fn from_js(_value: JsValue) -> Result<Self> {
        Ok(())
    }
}

impl ToJs for () {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.undefined()
    }
}

impl FromJs for bool {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.type_of()? != crate::sys::napi_boolean {
            return Err(mismatch("boolean", value));
        }
        value.as_bool()
    }
}

impl ToJs for bool {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.boolean(self)
    }
}

impl FromJs for String {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.type_of()? != crate::sys::napi_string {
            return Err(mismatch("string", value));
        }
        value.as_string()
    }
}

impl ToJs for String {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.string(&self)
    }
}

impl ToJs for &str {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.string(self)
    }
}

/// 浮点按 IEEE 754 原样传递：`NaN`、正负无穷与负零都保留，
/// 不做有限性检查；需要有限值的领域函数自行拒绝。
impl FromJs for f64 {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.type_of()? != crate::sys::napi_number {
            return Err(mismatch("number", value));
        }
        value.as_f64()
    }
}

/// `f32` 从 JS number 读取后按 Rust 的 `as f32` 舍入；
/// 超出 `f32` 范围的值会成为无穷，`NaN` 与负零保持。
impl FromJs for f32 {
    fn from_js(value: JsValue) -> Result<Self> {
        Ok(f64::from_js(value)? as f32)
    }
}

impl ToJs for f64 {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.double(self)
    }
}

impl ToJs for f32 {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.double(f64::from(self))
    }
}

macro_rules! int_from_js {
    ($($ty:ty),* $(,)?) => {
        $(
            impl FromJs for $ty {
                fn from_js(value: JsValue) -> Result<Self> {
                    let raw = integral_number(value, stringify!($ty))?;
                    let min = <$ty>::MIN as f64;
                    let max = <$ty>::MAX as f64;
                    if raw < min || raw > max {
                        return Err(Error::new(format!(
                            "expected {} in range, got {}",
                            stringify!($ty),
                            raw
                        )));
                    }
                    Ok(raw as $ty)
                }
            }

            impl ToJs for $ty {
                fn to_js(self, env: Env) -> Result<JsValue> {
                    env.int64(self as i64)
                }
            }
        )*
    };
}

int_from_js!(i8, i16, i32, u8, u16, u32);

/// JavaScript 安全整数上界（`Number.MAX_SAFE_INTEGER`）。
const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

/// 读取一个必须是有限整数的 JS number；拒绝小数、`NaN` 与无穷。
fn integral_number(value: JsValue, expected: &str) -> Result<f64> {
    if value.type_of()? != crate::sys::napi_number {
        return Err(mismatch(expected, value));
    }
    let raw = value.as_f64()?;
    if !raw.is_finite() || raw.fract() != 0.0 {
        return Err(Error::new(format!("expected {expected} to be a finite integer, got {}", value.describe())));
    }
    Ok(raw)
}

macro_rules! platform_int_from_js {
    ($($ty:ty),* $(,)?) => {
        $(
            impl FromJs for $ty {
                fn from_js(value: JsValue) -> Result<Self> {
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

            impl ToJs for $ty {
                fn to_js(self, env: Env) -> Result<JsValue> {
                    env.int64(self as i64)
                }
            }
        )*
    };
}

platform_int_from_js!(isize, usize);

impl FromJs for i64 {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.type_of()? != crate::sys::napi_bigint {
            return Err(mismatch("bigint", value));
        }
        value.as_bigint_i64()
    }
}

impl ToJs for i64 {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.bigint_i64(self)
    }
}

impl FromJs for u64 {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.type_of()? != crate::sys::napi_bigint {
            return Err(mismatch("bigint", value));
        }
        value.as_bigint_u64()
    }
}

impl ToJs for u64 {
    fn to_js(self, env: Env) -> Result<JsValue> {
        env.bigint_u64(self)
    }
}

/// 字节视图：与 JS `Uint8Array` 双向映射。
///
/// 首版按视图覆盖的区间复制字节，`byteOffset` 非零的子视图同样可用；
/// `Vec<u8>` 仍映射为数值数组，两者不要混用。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bytes(pub Vec<u8>);

impl FromJs for Bytes {
    fn from_js(value: JsValue) -> Result<Self> {
        if !value.is_typedarray()? {
            return Err(mismatch("Uint8Array", value));
        }
        let mut kind = 0i32;
        let mut length = 0usize;
        let mut data = std::ptr::null_mut();
        let mut buffer = std::ptr::null_mut();
        let mut offset = 0usize;
        let status = unsafe {
            crate::sys::napi_get_typedarray_info(value.env().raw(), value.raw(), &mut kind, &mut length, &mut data, &mut buffer, &mut offset)
        };
        if status != 0 {
            return Err(Error::new(format!("napi_get_typedarray_info returned {status}")));
        }
        if kind != crate::sys::napi_uint8_array {
            return Err(mismatch("Uint8Array", value));
        }
        if length == 0 {
            return Ok(Self(Vec::new()));
        }
        if data.is_null() {
            return Err(Error::new("expected a Uint8Array with readable storage"));
        }
        let slice = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), length) };
        Ok(Self(slice.to_vec()))
    }
}

impl ToJs for Bytes {
    fn to_js(self, env: Env) -> Result<JsValue> {
        let mut data = std::ptr::null_mut();
        let mut buffer = std::ptr::null_mut();
        let status = unsafe { crate::sys::napi_create_arraybuffer(env.raw(), self.0.len(), &mut data, &mut buffer) };
        if status != 0 {
            return Err(Error::new(format!("napi_create_arraybuffer returned {status}")));
        }
        if !self.0.is_empty() {
            if data.is_null() {
                return Err(Error::new("napi_create_arraybuffer returned no storage"));
            }
            unsafe {
                std::ptr::copy_nonoverlapping(self.0.as_ptr(), data.cast::<u8>(), self.0.len());
            }
        }
        let mut out = std::ptr::null_mut();
        let status = unsafe { crate::sys::napi_create_typedarray(env.raw(), crate::sys::napi_uint8_array, self.0.len(), buffer, 0, &mut out) };
        if status != 0 {
            return Err(Error::new(format!("napi_create_typedarray returned {status}")));
        }
        Ok(JsValue::from_raw(env, out))
    }
}

/// `Option<T>` 表示可选字段：缺失属性与 `undefined` 是 `None`。
///
/// 显式 `null` 是独立的 JS 值，必须用 [`Nullable`] 建模；
/// 本层不再把 `null` 悄悄折叠成 `None`。
impl<T: FromJs> FromJs for Option<T> {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.is_undefined()? {
            return Ok(None);
        }
        if value.type_of()? == crate::sys::napi_null {
            return Err(Error::new("expected undefined or an omitted field, got null; use Nullable<T> for explicit null"));
        }
        T::from_js(value).map(Some)
    }
}

impl<T: ToJs> ToJs for Option<T> {
    fn to_js(self, env: Env) -> Result<JsValue> {
        match self {
            Some(value) => value.to_js(env),
            None => env.undefined(),
        }
    }
}

/// 显式 `null`：`None` 与 JS `null` 双向映射。
///
/// `undefined` 与缺失属性不是合法输入；需要可选语义时用 `Option<T>`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Nullable<T>(pub Option<T>);

impl<T: FromJs> FromJs for Nullable<T> {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.type_of()? == crate::sys::napi_null {
            return Ok(Self(None));
        }
        if value.is_undefined()? {
            return Err(Error::new("expected null or a value, got undefined"));
        }
        T::from_js(value).map(|inner| Self(Some(inner)))
    }
}

impl<T: ToJs> ToJs for Nullable<T> {
    fn to_js(self, env: Env) -> Result<JsValue> {
        match self.0 {
            Some(value) => value.to_js(env),
            None => env.null(),
        }
    }
}

/// 既可省略、也可显式 `null` 的字段：`undefined`、缺失与 `null` 都读作 `None`。
///
/// 用于 JS 类型里 `field?: T | null` 的字段；输出 `None` 为 `null`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NullableField<T>(pub Option<T>);

impl<T: FromJs> FromJs for NullableField<T> {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.is_undefined()? || value.type_of()? == crate::sys::napi_null {
            return Ok(Self(None));
        }
        T::from_js(value).map(|inner| Self(Some(inner)))
    }
}

impl<T: ToJs> ToJs for NullableField<T> {
    fn to_js(self, env: Env) -> Result<JsValue> {
        match self.0 {
            Some(value) => value.to_js(env),
            None => env.null(),
        }
    }
}

/// 固定长度元组数组：JS 数组必须恰好有 `N` 个元素。
impl<T: FromJs, const N: usize> FromJs for [T; N] {
    fn from_js(value: JsValue) -> Result<Self> {
        if !value.is_array()? {
            return Err(Error::new(format!("expected an array of {N}, got {}", value.describe())));
        }
        let length = value.get_named("length")?.as_f64()? as usize;
        if length != N {
            return Err(Error::new(format!("expected an array of {N}, got {length} items")));
        }
        let mut items = Vec::with_capacity(N);
        for index in 0..N {
            let item = value.element(index as u32)?;
            items.push(T::from_js(item).map_err(|error| error.context(format!("index {index}")))?);
        }
        Ok(items.try_into().ok().expect("length checked"))
    }
}

impl<T: ToJs, const N: usize> ToJs for [T; N] {
    fn to_js(self, env: Env) -> Result<JsValue> {
        let array = env.array_with_length(N)?;
        for (index, item) in self.into_iter().enumerate() {
            array.set_element(index as u32, item.to_js(env)?)?;
        }
        Ok(array)
    }
}

impl<T: FromJs> FromJs for Vec<T> {
    fn from_js(value: JsValue) -> Result<Self> {
        if !value.is_array()? {
            return Err(mismatch("array", value));
        }
        let length = value.get_named("length")?.as_i64()?.max(0);
        let mut items = Vec::with_capacity(length as usize);
        for index in 0..length as u32 {
            let item = T::from_js(value.element(index)?).map_err(|error: Error| error.context(format!("index {index}")))?;
            items.push(item);
        }
        Ok(items)
    }
}

impl<T: ToJs> ToJs for Vec<T> {
    fn to_js(self, env: Env) -> Result<JsValue> {
        let array = env.array_with_length(self.len())?;
        for (index, item) in self.into_iter().enumerate() {
            array.set_element(index as u32, item.to_js(env)?)?;
        }
        Ok(array)
    }
}

impl<T: FromJs> FromJs for HashMap<String, T> {
    fn from_js(value: JsValue) -> Result<Self> {
        if value.type_of()? != crate::sys::napi_object || value.is_array()? {
            return Err(mismatch("object", value));
        }
        let names = value.property_names()?;
        let length = names.get_named("length")?.as_i64()?.max(0);
        let mut map = HashMap::with_capacity(length as usize);
        for index in 0..length as u32 {
            let key = names.element(index)?.as_string()?;
            // `__proto__` 会被 JS 的 `[[Set]]` 当作原型改写，静默丢键；字典入口直接拒绝。
            if key == "__proto__" {
                return Err(Error::new("dictionary key `__proto__` is reserved"));
            }
            let item = T::from_js(value.get_named(&key)?).map_err(|error: Error| error.context(format!("key `{key}`")))?;
            map.insert(key, item);
        }
        Ok(map)
    }
}

impl<T: ToJs> ToJs for HashMap<String, T> {
    fn to_js(self, env: Env) -> Result<JsValue> {
        let object = env.object()?;
        for (key, item) in self {
            if key == "__proto__" {
                return Err(Error::new("dictionary key `__proto__` is reserved"));
            }
            object.set_named(&key, item.to_js(env)?)?;
        }
        Ok(object)
    }
}

impl FromJs for serde_json::Value {
    fn from_js(value: JsValue) -> Result<Self> {
        js_to_json(value)
    }
}

impl ToJs for serde_json::Value {
    fn to_js(self, env: Env) -> Result<JsValue> {
        json_to_js(env, &self)
    }
}

impl<T> FromJs for Json<T>
where
    T: serde::de::DeserializeOwned,
{
    fn from_js(value: JsValue) -> Result<Self> {
        let json = js_to_json(value)?;
        serde_json::from_value(json).map(Json).map_err(|error| Error::new(format!("expected JSON value: {error}")))
    }
}

impl<T> ToJs for Json<T>
where
    T: serde::Serialize,
{
    fn to_js(self, env: Env) -> Result<JsValue> {
        let json = serde_json::to_value(self.0).map_err(|error| Error::new(format!("JSON serialization failed: {error}")))?;
        json_to_js(env, &json)
    }
}

/// 选择 JSON 报告中数学整数位置的谓词。
pub type MathFields = fn(&str) -> bool;

/// 该值里没有任何字段是数学整数。
pub fn no_math(_path: &str) -> bool {
    false
}

/// 把 `serde_json::Value` 写入 JS，保持对象与数组结构。
pub fn json_to_js(env: Env, value: &serde_json::Value) -> Result<JsValue> {
    match value {
        serde_json::Value::Null => env.null(),
        serde_json::Value::Bool(inner) => env.boolean(*inner),
        serde_json::Value::Number(number) => match number.as_i64() {
            Some(inner) => env.int64(inner),
            None => env.double(number.as_f64().unwrap_or(f64::NAN)),
        },
        serde_json::Value::String(text) => env.string(text),
        serde_json::Value::Array(items) => {
            let array = env.array_with_length(items.len())?;
            for (index, item) in items.iter().enumerate() {
                array.set_element(index as u32, json_to_js(env, item)?)?;
            }
            Ok(array)
        }
        serde_json::Value::Object(map) => {
            let object = env.object()?;
            for (key, item) in map {
                object.set_named(key, json_to_js(env, item)?)?;
            }
            Ok(object)
        }
    }
}

/// 把 JS 值读成 `serde_json::Value`；函数、符号等不可表示的值显式失败。
pub fn js_to_json(value: JsValue) -> Result<serde_json::Value> {
    from_js_with(value, "", no_math)
}

/// 把 JSON 文本解析后写入 JS；文本非法时返回 `invalid_json`。
///
/// 供导出层消费领域核心的 JSON 文本，而不需要自己依赖 `serde_json`。
pub fn json_text_to_js(env: Env, text: &str) -> Result<JsValue> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|error| Error::new(format!("invalid_json: {error}")))?;
    json_to_js(env, &value)
}

/// 把 JS 请求读成 JSON；`math` 命中的路径必须是 `bigint`。
///
/// `u64` 字段只接受 `bigint`：数字与字符串在进入领域之前就被拒绝，
/// 错误里带字段路径。路径按点分隔，数组元素追加 `[]`。
pub fn js_to_json_with(value: JsValue, math: MathFields) -> Result<serde_json::Value> {
    from_js_with(value, "", math)
}

fn from_js_with(value: JsValue, path: &str, math: MathFields) -> Result<serde_json::Value> {
    use crate::sys::{napi_bigint, napi_boolean, napi_null, napi_number, napi_object, napi_string};

    let kind = value.type_of()?;
    if math(path) {
        // 可选字段的缺失与显式 `null` 由调用方的 `Option` 决定，这里只约束
        // 真正给出的值必须是 `bigint`。
        if kind == napi_null || value.is_undefined()? {
            return Ok(serde_json::Value::Null);
        }
        if kind != napi_bigint {
            return Err(Error::new(format!("expected bigint at `{path}`, got {}", value.describe())));
        }
        if let Ok(exact) = value.as_bigint_u64() {
            return Ok(serde_json::Value::Number(exact.into()));
        }
        if let Ok(exact) = value.as_bigint_i64() {
            return Ok(serde_json::Value::Number(exact.into()));
        }
        return Err(Error::new(format!("expected `{path}` to be a bigint in the 64-bit range")));
    }
    if kind == napi_bigint {
        if let Ok(exact) = value.as_bigint_u64() {
            return Ok(serde_json::Value::Number(exact.into()));
        }
        if let Ok(exact) = value.as_bigint_i64() {
            return Ok(serde_json::Value::Number(exact.into()));
        }
        return Err(Error::new("expected a bigint in the 64-bit range"));
    }
    if kind == napi_null || value.is_undefined()? {
        return Ok(serde_json::Value::Null);
    }
    if kind == napi_boolean {
        return Ok(serde_json::Value::Bool(value.as_bool()?));
    }
    if kind == napi_number {
        let number = value.as_f64()?;
        if let Ok(integer) = value.as_i64()
            && number == integer as f64
        {
            return Ok(serde_json::Value::Number(integer.into()));
        }
        return serde_json::Number::from_f64(number).map(serde_json::Value::Number).ok_or_else(|| Error::new("expected a finite number"));
    }
    if kind == napi_string {
        return Ok(serde_json::Value::String(value.as_string()?));
    }
    if kind == napi_object {
        if value.is_array()? {
            let length = value.get_named("length")?.as_i64()?.max(0);
            let child = format!("{path}[]");
            let mut items = Vec::with_capacity(length as usize);
            for index in 0..length as u32 {
                items.push(from_js_with(value.element(index)?, &child, math)?);
            }
            return Ok(serde_json::Value::Array(items));
        }
        let names = value.property_names()?;
        let length = names.get_named("length")?.as_i64()?.max(0);
        let mut map = serde_json::Map::with_capacity(length as usize);
        for index in 0..length as u32 {
            let key = names.element(index)?.as_string()?;
            let child = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
            map.insert(key.clone(), from_js_with(value.get_named(&key)?, &child, math)?);
        }
        return Ok(serde_json::Value::Object(map));
    }
    Err(Error::new(format!("expected a JSON value, got {}", value.describe())))
}

/// 把 JSON 报告写成 JS 值；`math` 命中的路径写成 `bigint`。
///
/// 报告层的宽整数可能以 JSON 数字或十进制字符串保存，两种写法都按
/// `u64` 精确读取；其他值保持 JSON 形状。路径按点分隔，数组元素追加
/// `[]`，例如 `reasoning[].params.index`。
pub fn json_to_js_with(env: Env, value: &serde_json::Value, math: MathFields) -> Result<JsValue> {
    to_js_with(env, value, "", math)
}

fn to_js_with(env: Env, value: &serde_json::Value, path: &str, math: MathFields) -> Result<JsValue> {
    match value {
        serde_json::Value::Null => env.null(),
        serde_json::Value::Bool(inner) => env.boolean(*inner),
        serde_json::Value::Number(number) if math(path) => {
            let exact = number.as_u64().ok_or_else(|| Error::new(format!("expected `{path}` to be a non-negative integer")))?;
            env.bigint_u64(exact)
        }
        serde_json::Value::Number(number) => match number.as_i64() {
            Some(inner) => env.int64(inner),
            None => env.double(number.as_f64().unwrap_or(f64::NAN)),
        },
        serde_json::Value::String(text) if math(path) => {
            let exact = text.parse::<u64>().map_err(|_| Error::new(format!("expected `{path}` to be a decimal integer")))?;
            env.bigint_u64(exact)
        }
        serde_json::Value::String(text) => env.string(text),
        serde_json::Value::Array(items) => {
            let array = env.array_with_length(items.len())?;
            let child = format!("{path}[]");
            for (index, item) in items.iter().enumerate() {
                array.set_element(index as u32, to_js_with(env, item, &child, math)?)?;
            }
            Ok(array)
        }
        serde_json::Value::Object(map) => {
            let object = env.object()?;
            for (key, item) in map {
                let child = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                object.set_named(key, to_js_with(env, item, &child, math)?)?;
            }
            Ok(object)
        }
    }
}

impl<T: ToJs> ToJs for &T
where
    T: Clone + ToJs,
{
    fn to_js(self, env: Env) -> Result<JsValue> {
        self.clone().to_js(env)
    }
}
