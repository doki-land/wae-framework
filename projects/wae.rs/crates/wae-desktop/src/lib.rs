//! WAE 桌面宿主：单窗口、静态资源映射、消息队列与事件泵。
//!
//! 桌面窗口属于宿主而不是产品 N-API 导出层：产品主包按需向这里申请一扇
//! 窗口，注册会话处理，再从 [`pump`] 与 [`take_messages`] 取走页面消息并
//! 用 [`post`] 回投结果。工程状态、撤销栈和求值都留在调用方，本 crate
//! 只管理窗口槽位、静态目录映射与消息排队，供无窗口 SDK 与浏览器目标
//! 之外的可选桌面入口使用。
//!
//! 窗口所有权按进程单例记录：只有一个线程能打开、推进、读取消息和关闭
//! 当前窗口。其它线程（例如第二个 Node Worker）可以观察窗口是否打开，但
//! 它们的打开、投递、取消息和关闭请求不会影响所有者；所有者关闭后清空
//! 队列并递增代次，下一次打开从空状态开始。

#![deny(missing_docs)]

use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};
use std::thread::ThreadId;

use webview::{IpcHandler, IpcOutcome, IpcSink, OpenOptions, WebViewHost};

/// 打开一扇桌面窗口的参数。
#[derive(Debug, Clone)]
pub struct WindowOptions {
    /// 静态资源目录；页面入口为该目录下的 `index.html`。
    pub content_dir: String,
    /// 窗口标题。
    pub title: String,
    /// 窗口逻辑宽度（像素）。
    pub width: i32,
    /// 窗口逻辑高度（像素）。
    pub height: i32,
}

impl WindowOptions {
    /// 以静态资源目录构造参数；尺寸使用桌面审看默认的 1440×900。
    pub fn from_content_dir(content_dir: impl Into<String>, title: impl Into<String>) -> Self {
        Self { content_dir: content_dir.into(), title: title.into(), width: 1440, height: 900 }
    }

    /// 替换窗口尺寸。
    pub fn with_size(mut self, width: i32, height: i32) -> Self {
        self.width = width;
        self.height = height;
        self
    }
}

#[derive(Debug, Default)]
struct Ownership {
    owner: Option<ThreadId>,
    open: bool,
    generation: u64,
}

/// 页面到主包的待处理消息队列；由 [`take_messages`] 取走。
static INBOX: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
static OWNERSHIP: OnceLock<Mutex<Ownership>> = OnceLock::new();

/// 所有者线程持有的窗口宿主；线程退出时自动关闭窗口并释放所有权。
struct HostSlot {
    owner: ThreadId,
    host: Option<WebViewHost>,
}

impl Drop for HostSlot {
    fn drop(&mut self) {
        if let Some(mut host) = self.host.take() {
            let _ = host.close();
        }
        if let Ok(mut state) = ownership().lock() {
            if state.owner == Some(self.owner) {
                state.owner = None;
                state.open = false;
            }
        }
        if let Ok(mut queue) = inbox().lock() {
            queue.clear();
        }
    }
}

thread_local! {
    static HOST: RefCell<Option<HostSlot>> = const { RefCell::new(None) };
}

fn inbox() -> &'static Mutex<VecDeque<String>> {
    INBOX.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn ownership() -> &'static Mutex<Ownership> {
    OWNERSHIP.get_or_init(|| Mutex::new(Ownership::default()))
}

fn current_owner() -> bool {
    ownership().lock().is_ok_and(|state| state.open && state.owner == Some(std::thread::current().id()))
}

fn clear_owner_thread() {
    if let Ok(mut state) = ownership().lock() {
        if state.owner == Some(std::thread::current().id()) {
            state.owner = None;
            state.open = false;
        }
    }
}

/// 页面消息只入队，真正处理交给主包会话，避免跨线程回调 JS。
struct QueueHandler;

impl IpcHandler for QueueHandler {
    fn on_ipc(&mut self, message: &str, _sink: &IpcSink) -> IpcOutcome {
        if let Ok(mut queue) = inbox().lock() {
            queue.push_back(message.to_owned());
        }
        IpcOutcome::Ignored
    }
}

/// 当前是否有一扇活着的窗口。
///
/// 非所有者线程看到的是进程级窗口状态，但不会读取或推进所有者线程的宿主。
pub fn is_open() -> bool {
    let (open, owner) = match ownership().lock() {
        Ok(state) => (state.open, state.owner == Some(std::thread::current().id())),
        Err(_) => return false,
    };
    if !open {
        return false;
    }
    if owner {
        let alive = HOST.with(|slot| slot.borrow().as_ref().is_some_and(|slot| slot.host.as_ref().is_some_and(WebViewHost::is_alive)));
        if !alive {
            HOST.with(|slot| {
                slot.borrow_mut().take();
            });
            clear_owner_thread();
            return false;
        }
    }
    true
}

/// 当前窗口代次；每次成功打开递增，供宿主诊断旧会话。
pub fn generation() -> u64 {
    ownership().lock().map_or(0, |state| state.generation)
}

/// 打开唯一桌面窗口；已经有一扇活窗口时返回 `false`，不替换当前会话。
///
/// 失败按 `webview` 的结构化错误返回，调用方据此给出稳定错误码与原因。
pub fn open(options: WindowOptions) -> webview::Result<bool> {
    let current = std::thread::current().id();
    {
        let Ok(mut state) = ownership().lock() else {
            return Ok(false);
        };
        if state.open {
            return Ok(false);
        }
        state.owner = Some(current);
        state.open = true;
        state.generation = state.generation.wrapping_add(1);
    }
    if let Ok(mut queue) = inbox().lock() {
        queue.clear();
    }
    let mut open_options = OpenOptions::from_content_dir(options.content_dir, &options.title);
    open_options.width = options.width;
    open_options.height = options.height;
    match WebViewHost::open(open_options, Box::new(QueueHandler)) {
        Ok(host) => {
            HOST.with(|slot| *slot.borrow_mut() = Some(HostSlot { owner: current, host: Some(host) }));
            Ok(true)
        }
        Err(error) => {
            clear_owner_thread();
            Err(error)
        }
    }
}

/// 推进一次窗口消息循环；返回窗口是否仍然存活。
///
/// 非所有者线程只观察状态，不推进、不关闭所有者的窗口。
pub fn pump() -> bool {
    if !current_owner() {
        return is_open();
    }
    let alive = HOST.with(|slot| match slot.borrow_mut().as_mut() {
        Some(slot) => slot.host.as_mut().is_some_and(WebViewHost::pump),
        None => false,
    });
    if !alive {
        HOST.with(|slot| {
            slot.borrow_mut().take();
        });
        clear_owner_thread();
    }
    alive
}

/// 取走页面发来的全部消息，按到达顺序返回。
///
/// 只有窗口所有者线程能取消息；其它线程总是得到空列表，不能取走所有者的请求。
pub fn take_messages() -> Vec<String> {
    if !current_owner() {
        return Vec::new();
    }
    match inbox().lock() {
        Ok(mut queue) => queue.drain(..).collect(),
        Err(_) => Vec::new(),
    }
}

/// 向页面投递一条消息；窗口已关闭或调用方不是所有者时静默丢弃。
pub fn post(message: &str) -> webview::Result<()> {
    if !current_owner() {
        return Ok(());
    }
    HOST.with(|slot| match slot.borrow().as_ref().and_then(|slot| slot.host.as_ref()) {
        Some(host) => host.post_message(message),
        None => Ok(()),
    })
}

/// 向页面投递一条带 JSON 元数据的二进制消息；元数据与字节同事件原子到达。
///
/// 页面侧监听原生平台的二进制事件（WebView2 为 `sharedbufferreceived`），从
/// 附加数据的 `metadata` 读取宿主关联信息，直接把 `buffer` 当作字节读取，不需要
/// Base64 或 JSON 数组中转。平台不支持二进制通道时返回结构化失败；窗口已关闭
/// 或调用方不是所有者时静默丢弃，与 [`post`] 一致。
pub fn post_binary(metadata: &str, bytes: &[u8]) -> webview::Result<()> {
    if !current_owner() {
        return Ok(());
    }
    HOST.with(|slot| match slot.borrow().as_ref().and_then(|slot| slot.host.as_ref()) {
        Some(host) => host.post_binary_with_metadata(bytes, metadata),
        None => Ok(()),
    })
}

/// 关闭窗口并清空消息队列；只有所有者线程的关闭生效。
pub fn close() {
    if !current_owner() {
        return;
    }
    HOST.with(|slot| {
        slot.borrow_mut().take();
    });
    if let Ok(mut state) = ownership().lock() {
        if state.owner == Some(std::thread::current().id()) {
            state.owner = None;
            state.open = false;
        }
    }
    if let Ok(mut queue) = inbox().lock() {
        queue.clear();
    }
}
