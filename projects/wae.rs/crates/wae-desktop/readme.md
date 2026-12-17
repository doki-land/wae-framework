# wae-desktop

WAE 桌面宿主：单窗口槽位、静态资源目录映射、页面消息队列与事件泵。

产品主包按需打开 Viewer 或 Editor 窗口，从 `pump` / `take_messages` 取走页面
请求并用自己的会话处理，再用 `post` 回投结果。状态、撤销栈与求值都留在调用方，
桌面功能不进入产品的无窗口 N-API 导出层，也不转挂到 `wae-napi`。

- `WindowOptions`：静态资源目录、标题与窗口尺寸。
- `open` / `is_open` / `close`：单窗口生命周期，重复打开返回 `Ok(false)`。
- `pump` / `take_messages` / `post`：事件泵与双向消息排队。
- `post_binary`：带 JSON 元数据的二进制消息投递，元数据与字节原子到达页面。
