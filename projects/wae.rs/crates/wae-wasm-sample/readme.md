# wae-wasm-sample

WAE 的 WASM 值合同样例。与 N-API 侧 `wae-addon` 的 `wideEcho` 共用同一份记录：
`u64` 映射 `bigint`，`Bytes` 映射 `Uint8Array`，`Option` 只接受缺失或
`undefined`，显式 `null` 由 `Nullable` 建模，`HashMap<String, u32>` 只接受
自有可枚举字符串键且拒绝 `__proto__`，浮点保留特殊值。两侧的字段读取都走
`#[object]` / `#[wasm_object]` 生成代码，所以字段路径与错误文本同形。导出函数
用 `#[wasm_function]` 标注，本 crate 只依赖 `wae-wasm`：`wasm-bindgen` 是
WAE 内部实现与构建工具，不是产品的直接依赖。

```bash
wasm-pack build projects/wae.rs/crates/wae-wasm-sample --target web \
    --out-dir projects/wae.rs/crates/wae-wasm-sample/pkg --out-name wae_wasm_sample --release
node projects/wae.rs/crates/wae-wasm-sample/tests/contract.mjs
node projects/wae.rs/crates/wae-wasm-sample/tests/native.mjs
```

`tests/native.mjs` 读取 `wae native build` 暂存到平台包里的 `.node`，用同一份
用例跑真实 N-API 边界；`tests/contract.mjs` 用字节初始化 WASM。`tests/contract.mjs`
同时是 `wae wasm smoke` 的默认入口：CLI 把已构建包目录写进 `WAE_WASM_PACKAGE`，
脚本按同一组断言核对双向转换。

合同用例本身在 `tests/contract-cases.mjs`，三种宿主共用：

- Node N-API（`tests/native.mjs`）加载平台包里的真实 addon；
- Node WASM（`tests/contract.mjs`）用字节初始化，不依赖网络；
- 浏览器 WASM（`tests/browser/contract.html`）由胶水按 HTTP 拉取 `*_bg.wasm`。

用例覆盖缺字段、显式 `undefined`、`null`、原型继承字段、无原型对象、稀疏数组
下标、字典键与值、未知字段忽略、嵌套字段路径，以及孤立 UTF-16 代理项按
U+FFFD 归一。

```bash
node projects/wae.rs/crates/wae-wasm-sample/tests/serve.mjs 8787
# 打开 http://127.0.0.1:8787/ ，状态行应显示 value contract ok
```
