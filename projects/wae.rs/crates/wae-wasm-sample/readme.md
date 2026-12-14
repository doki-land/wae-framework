# wae-wasm-sample

WAE 的 WASM 值合同样例。与 N-API 侧 `wae-addon` 的 `wideEcho` 共用同一份记录：
`u64` 映射 `bigint`，`Bytes` 映射 `Uint8Array`，`Option` 只接受缺失或
`undefined`，显式 `null` 由 `Nullable` 建模，浮点保留特殊值。

```bash
wasm-pack build projects/wae.rs/crates/wae-wasm-sample --target web \
    --out-dir projects/wae.rs/crates/wae-wasm-sample/pkg --out-name wae_wasm_sample --release
node projects/wae.rs/crates/wae-wasm-sample/tests/contract.mjs
```

`tests/contract.mjs` 既是本地合同用例，也是 `wae wasm smoke` 的默认入口：
CLI 把已构建包目录写进 `WAE_WASM_PACKAGE`，脚本按同一组断言核对双向转换。

合同用例本身在 `tests/contract-cases.mjs`，两种宿主共用：

- Node（`tests/contract.mjs`）用字节初始化，不依赖网络；
- 浏览器（`tests/browser/contract.html`）由胶水按 HTTP 拉取 `*_bg.wasm`。

```bash
node projects/wae.rs/crates/wae-wasm-sample/tests/serve.mjs 8787
# 打开 http://127.0.0.1:8787/ ，状态行应显示 wasm value contract ok
```
