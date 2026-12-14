# wae-wasm

WAE 的浏览器 WebAssembly 值合同，与 `wae-napi` 保持同一组语义。

- `i64/u64` 双向映射 JS `bigint`，拒绝 number、string、负数与越界；
- 8/16/32 位整数先验有限性与整数性，再检查范围；
- `Bytes` 映射 `Uint8Array`，复制视图覆盖的字节，支持非零 `byteOffset`；
- `Option<T>` 只表示缺失或 `undefined`；显式 `null` 用 `Nullable<T>` 单独建模；
- 浮点保留 `NaN`、无穷与负零，`f32` 按 Rust 舍入；
- `#[wasm_object]` 与 `#[object]` 读同一份字段定义，生成 WASM 侧的对象转换，
  字段类型决定 JS 表示，不需要字段路径表。

本 crate 只负责值映射。数学规则、导出声明与构建分发仍归应用或 `@wae/wae`。
