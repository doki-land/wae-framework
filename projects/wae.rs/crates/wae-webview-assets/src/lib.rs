//! WebView 内嵌资源缓存。宿主指定专用缓存根目录，框架负责验证和发布。

#![deny(missing_docs)]

use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

/// 编译进应用的一份资源。
#[derive(Debug, Clone, Copy)]
pub struct Asset {
    /// 以斜杠分隔的相对路径。
    pub path: &'static str,
    /// 资源原始字节。
    pub bytes: &'static [u8],
}

/// 供宿主转换为 WebView 错误的诊断。
#[derive(Debug)]
pub struct AssetError {
    /// 稳定的错误代码。
    pub code: &'static str,
    /// 出错位置和原因。
    pub message: String,
}

fn key(assets: &[Asset]) -> String {
    // FNV-1a 仅用来选择目录；命中后仍逐文件比较内容。
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for asset in assets {
        for bytes in [asset.path.as_bytes(), asset.bytes] {
            for &byte in (bytes.len() as u64).to_le_bytes().iter().chain(bytes) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    format!("{hash:016x}")
}

fn complete(dir: &Path, assets: &[Asset]) -> bool {
    dir.join(".complete").is_file() && assets.iter().all(|asset| fs::read(dir.join(asset.path)).is_ok_and(|bytes| bytes == asset.bytes))
}

/// 返回可以直接作为内容根的完整目录。调用方须提供专用缓存根目录。
///
/// 同一资源包的写入者共用文件锁，进程结束后由系统释放。先在新目录完成
/// 所有写入，再隔离不完整的旧目录，避免覆盖非空目录或误移走并发发布的结果。
pub fn materialize(root: &Path, assets: &[Asset]) -> Result<PathBuf, AssetError> {
    if assets.is_empty() {
        return Err(AssetError { code: "embedded_assets_empty", message: "no embedded assets to materialize".into() });
    }
    for asset in assets {
        let path = asset.path;
        if path.contains(['\\', ':', '\0'])
            || path.split('/').any(|p| matches!(p, "" | "." | "..") || p.eq_ignore_ascii_case(".complete") || p.ends_with(['.', ' ']))
        {
            return Err(AssetError { code: "embedded_assets_path", message: format!("unsafe embedded asset path: {path}") });
        }
    }
    let id = key(assets);
    let target = root.join(&id);
    let io_error = |error: io::Error| AssetError { code: "embedded_assets_io", message: format!("{}: {error}", target.display()) };
    fs::create_dir_all(root).map_err(io_error)?;
    let lock = File::options().create(true).truncate(false).read(true).write(true).open(root.join(format!("{id}.lock"))).map_err(io_error)?;
    lock.lock().map_err(io_error)?;
    if !complete(&target, assets) {
        publish(root, &id, &target, assets).map_err(io_error)?;
    }
    Ok(target)
}

fn publish(root: &Path, id: &str, target: &Path, assets: &[Asset]) -> io::Result<()> {
    // 独占新目录，跳过上次异常退出遗留的暂存区。
    let mut seq = 0u64;
    let work = loop {
        let path = root.join(format!(".staging-{id}-{}-{seq}", std::process::id()));
        match fs::create_dir(&path) {
            Ok(()) => break path,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => seq += 1,
            Err(e) => return Err(e),
        }
    };
    let staging = work.join("new");
    fs::create_dir(&staging)?;
    for asset in assets {
        let path = staging.join(asset.path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        File::create_new(&path)?.write_all(asset.bytes)?;
    }
    File::create_new(staging.join(".complete"))?;
    if target.try_exists()? {
        fs::rename(target, work.join("incomplete"))?;
    }
    fs::rename(staging, target)?;
    // 只移除空的工作目录；隔离的旧内容留给临时目录回收。
    let _ = fs::remove_dir(work);
    Ok(())
}

#[cfg(test)]
mod tests;
