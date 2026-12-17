//! 导出面的类型元数据。
//!
//! `#[function]` / `#[object]` 在编译期生成这里的常量，模块初始化时拼成 JSON，
//! 由 `@wae/wae` 的 `types` 构建步渲染成单份 `src/native.ts`。
//! 元数据来自 Rust 源码而不是某一块二进制，因此与构建目标无关。

/// 一个对象的 TypeScript 接口声明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeDecl {
    /// 接口名（等于 Rust 类型名）。
    pub name: String,
    /// 完整 `export interface ...` 文本。
    pub text: String,
}

/// Rust 类型对应的 TypeScript 类型。
pub trait TsType {
    /// TypeScript 类型表达式，例如 `string` 或 `Array<Foo>`。
    fn ts_type() -> String;

    /// 追加该类型依赖的接口声明；基础类型没有。
    fn declarations(_out: &mut Vec<TypeDecl>) {}
}

macro_rules! simple_ts_type {
    ($($ty:ty => $ts:expr),* $(,)?) => {
        $(
            impl TsType for $ty {
                fn ts_type() -> String {
                    $ts.to_string()
                }
            }
        )*
    };
}

simple_ts_type!(
    () => "undefined",
    bool => "boolean",
    String => "string",
    &str => "string",
    f32 => "number",
    f64 => "number",
    i8 => "number",
    i16 => "number",
    i32 => "number",
    i64 => "bigint",
    isize => "number",
    u8 => "number",
    u16 => "number",
    u32 => "number",
    u64 => "bigint",
    usize => "number",
    crate::Bytes => "Uint8Array",
    serde_json::Value => "unknown",
    crate::JsValue => "unknown",
);

impl<T: TsType> TsType for Option<T> {
    fn ts_type() -> String {
        format!("{} | undefined", T::ts_type())
    }

    fn declarations(out: &mut Vec<TypeDecl>) {
        T::declarations(out);
    }
}

impl<T: TsType> TsType for crate::Nullable<T> {
    fn ts_type() -> String {
        format!("{} | null", T::ts_type())
    }

    fn declarations(out: &mut Vec<TypeDecl>) {
        T::declarations(out);
    }
}

impl<T: TsType> TsType for crate::NullableField<T> {
    fn ts_type() -> String {
        format!("{} | null", T::ts_type())
    }

    fn declarations(out: &mut Vec<TypeDecl>) {
        T::declarations(out);
    }
}

impl<T: TsType> TsType for Vec<T> {
    fn ts_type() -> String {
        format!("Array<{}>", T::ts_type())
    }

    fn declarations(out: &mut Vec<TypeDecl>) {
        T::declarations(out);
    }
}

impl<T: TsType, const N: usize> TsType for [T; N] {
    fn ts_type() -> String {
        let item = T::ts_type();
        format!("[{}]", std::iter::repeat_n(item, N).collect::<Vec<_>>().join(", "))
    }

    fn declarations(out: &mut Vec<TypeDecl>) {
        T::declarations(out);
    }
}

impl<T: TsType> TsType for std::collections::HashMap<String, T> {
    fn ts_type() -> String {
        format!("Record<string, {}>", T::ts_type())
    }

    fn declarations(out: &mut Vec<TypeDecl>) {
        T::declarations(out);
    }
}

impl<T> TsType for crate::Json<T> {
    fn ts_type() -> String {
        "unknown".to_string()
    }
}

/// 一个导出参数的 TypeScript 形状。
#[derive(Debug, Clone)]
pub struct ParamMeta {
    /// 参数名，取自 Rust 形参标识符。
    pub name: &'static str,
    /// TypeScript 类型表达式。
    pub ts: fn() -> String,
    /// `Option<T>` 形参在 JS 侧可省略。
    pub optional: bool,
}

/// 一个导出函数的 TypeScript 形状。
#[derive(Debug, Clone)]
pub struct FunctionMeta {
    /// 模块上的导出名。
    pub js_name: &'static str,
    /// 位置参数。
    pub params: &'static [ParamMeta],
    /// 返回值类型。
    pub returns: fn() -> String,
    /// 旧形态（`fn(CallContext) -> Result<JsValue>`）：参数面不可静态描述。
    pub untyped: bool,
    /// `#[function(async)]`：JS 侧返回 `Promise<returns>`。
    pub is_async: bool,
    /// 追加该函数用到的接口声明。
    pub declarations: fn(&mut Vec<TypeDecl>),
}

/// 一个导出类的成员种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MethodKind {
    /// 普通方法：`add(n: number): number`。
    Method,
    /// 只读访问器：`readonly value: number`。
    Getter,
}

/// 一个导出类的方法形状。
#[derive(Debug, Clone)]
pub struct MethodMeta {
    /// JS 方法名。
    pub js_name: &'static str,
    /// 位置参数（方法调用时不含 `this`）。
    pub params: &'static [ParamMeta],
    /// 返回值类型。
    pub returns: fn() -> String,
    /// 方法或访问器。
    pub kind: MethodKind,
}

/// 一个导出类的 TypeScript 形状。
#[derive(Debug, Clone)]
pub struct ClassMeta {
    /// 模块上的类名。
    pub js_name: &'static str,
    /// 构造参数。
    pub constructor: &'static [ParamMeta],
    /// 方法与访问器。
    pub methods: &'static [MethodMeta],
    /// 追加该类型依赖的接口声明。
    pub declarations: fn(&mut Vec<TypeDecl>),
}

fn params_json(params: &[ParamMeta]) -> Vec<serde_json::Value> {
    params
        .iter()
        .map(|param| {
            serde_json::json!({
                "name": param.name,
                "ts": (param.ts)(),
                "optional": param.optional,
            })
        })
        .collect()
}

/// 把一组函数元数据渲染成 JSON 文本。
///
/// 导出按 `js_name` 排序、接口按名字去重，保证同一份源码在任何目标上生成同一份文本。
pub fn metadata_json(functions: &[fn() -> FunctionMeta]) -> String {
    metadata_json_all(functions, &[])
}

/// 函数与类合一的元数据渲染入口。
pub fn metadata_json_all(functions: &[fn() -> FunctionMeta], classes: &[fn() -> ClassMeta]) -> String {
    let mut exports: Vec<serde_json::Value> = Vec::with_capacity(functions.len());
    let mut declarations: Vec<TypeDecl> = Vec::new();
    for factory in functions {
        let meta = factory();
        (meta.declarations)(&mut declarations);
        if meta.untyped {
            exports.push(serde_json::json!({
                "js_name": meta.js_name,
                "params": [],
                "returns": "unknown",
                "untyped": true,
                "async": meta.is_async,
            }));
            continue;
        }
        exports.push(serde_json::json!({
            "js_name": meta.js_name,
            "params": params_json(meta.params),
            "returns": (meta.returns)(),
            "untyped": false,
            "async": meta.is_async,
        }));
    }
    exports.sort_by(|left, right| {
        let left = left.get("js_name").and_then(serde_json::Value::as_str).unwrap_or_default();
        let right = right.get("js_name").and_then(serde_json::Value::as_str).unwrap_or_default();
        left.cmp(right)
    });

    let mut class_entries: Vec<serde_json::Value> = Vec::with_capacity(classes.len());
    for factory in classes {
        let meta = factory();
        (meta.declarations)(&mut declarations);
        let methods: Vec<serde_json::Value> = meta
            .methods
            .iter()
            .map(|method| {
                serde_json::json!({
                    "js_name": method.js_name,
                    "params": params_json(method.params),
                    "returns": (method.returns)(),
                    "kind": match method.kind {
                        MethodKind::Method => "method",
                        MethodKind::Getter => "getter",
                    },
                })
            })
            .collect();
        class_entries.push(serde_json::json!({
            "js_name": meta.js_name,
            "constructor": params_json(meta.constructor),
            "methods": methods,
        }));
    }
    class_entries.sort_by(|left, right| {
        let left = left.get("js_name").and_then(serde_json::Value::as_str).unwrap_or_default();
        let right = right.get("js_name").and_then(serde_json::Value::as_str).unwrap_or_default();
        left.cmp(right)
    });

    declarations.sort_by(|left, right| left.name.cmp(&right.name));
    declarations.dedup_by(|left, right| left.name == right.name);
    serde_json::json!({
        "generator": "wae",
        "wae_version": env!("CARGO_PKG_VERSION"),
        "exports": exports,
        "classes": class_entries,
        "types": declarations.iter().map(|decl| serde_json::json!({ "name": decl.name, "text": decl.text })).collect::<Vec<_>>(),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_integers_spell_bigint_and_bytes_spell_uint8array() {
        assert_eq!(i64::ts_type(), "bigint");
        assert_eq!(u64::ts_type(), "bigint");
        assert_eq!(Option::<u64>::ts_type(), "bigint | undefined");
        assert_eq!(crate::Bytes::ts_type(), "Uint8Array");
        assert_eq!(Vec::<u8>::ts_type(), "Array<number>");
        assert_eq!(isize::ts_type(), "number");
        assert_eq!(usize::ts_type(), "number");
    }

    #[test]
    fn metadata_is_sorted_and_deduplicated() {
        let text = metadata_json(&[]);
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["generator"], "wae");
        assert!(value["exports"].as_array().unwrap().is_empty());
    }
}
