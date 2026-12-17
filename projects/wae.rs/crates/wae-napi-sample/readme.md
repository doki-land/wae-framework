# wae-napi-sample

WAE 的最小 N-API 消费包。生产依赖只有 `wae-napi` 一项：宏由目标包
`wae-napi` 直接提供，展开代码指向 `::wae_napi::...`，不经过聚合门面 `wae`，
也不拉入 WebView、安装器或 WASM 宿主。`cargo tree -p wae-napi-sample` 可核对
依赖树只落在 `wae-napi` 与 `wae-macros`。

导出的 `wideEcho` 与 `wae-wasm-sample` 的 `waeWideEcho` 使用同一份值合同记录：
`u64` 映射 `bigint`，`Bytes` 映射 `Uint8Array`，`Option` 只接受缺失或
`undefined`，显式 `null` 由 `Nullable` 建模，字段失败路径同形。
