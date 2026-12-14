//! 供 CLI、GUI 与 skills 使用的可移植领域操作。
//!
//! `inspect` 遍历目录树，不带平台分支。它是一个真实的
//! 领域操作，因此生成的应用在产品用领域特定能力
//! 替换它之前就可以运行。

use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;

use crate::{
    error::{Error, Result},
    platform::platform_name,
};

/// 一次检查的选项。
#[derive(Debug, Clone, Default)]
pub struct InspectionOptions {
    /// 根目录。默认为当前目录。
    pub root: Option<String>,
    /// 报告条目的上限。默认为 100。
    pub limit: Option<usize>,
}

/// 一个文件系统条目。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectionEntry {
    /// 绝对路径或相对于根的展示路径。
    pub path: String,
    /// 条目大小（字节）。
    pub bytes: u64,
    /// `file`、`dir` 或 `symlink`。
    pub kind: String,
}

/// 检查结果。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectionReport {
    /// 被检查的根。
    pub root: String,
    /// 用于诊断的运行时平台标识。
    pub platform: String,
    /// 条目大小之和。
    pub total_bytes: u64,
    /// 截断前遇到的条目数。
    pub entry_count: u64,
    /// 是否在达到上限时停止报告。
    pub truncated: bool,
    /// 最大的条目在前。
    pub entries: Vec<InspectionEntry>,
    /// 扫描时间戳。
    pub inspected_at_unix_ms: u64,
}

const DEFAULT_LIMIT: usize = 100;
const DEFAULT_DEPTH: usize = 8;

/// 检查目录树。
pub fn inspect(options: InspectionOptions) -> Result<InspectionReport> {
    let root = match options.root {
        Some(root) if !root.trim().is_empty() => PathBuf::from(root),
        _ => std::env::current_dir().map_err(|error| Error::io(".", error))?,
    };
    let root_text = root.display().to_string();
    let metadata = fs::symlink_metadata(&root).map_err(|error| Error::io(&root_text, error))?;
    if !metadata.is_dir() {
        return Err(Error::message(format!("inspect root is not a directory: {root_text}")));
    }

    let limit = options.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, 2000);
    let mut entries = Vec::new();
    let mut total_bytes = 0u64;
    let mut entry_count = 0u64;
    let mut truncated = false;
    walk(&root, 0, limit, &mut entries, &mut total_bytes, &mut entry_count, &mut truncated)?;

    entries.sort_by_key(|left| std::cmp::Reverse(left.bytes));
    Ok(InspectionReport {
        root: root_text,
        platform: platform_name().to_string(),
        total_bytes,
        entry_count,
        truncated,
        entries,
        inspected_at_unix_ms: now_ms(),
    })
}

#[allow(clippy::too_many_arguments)]
fn walk(
    dir: &Path,
    depth: usize,
    limit: usize,
    entries: &mut Vec<InspectionEntry>,
    total_bytes: &mut u64,
    entry_count: &mut u64,
    truncated: &mut bool,
) -> Result<()> {
    if depth >= DEFAULT_DEPTH {
        return Ok(());
    }
    let read = fs::read_dir(dir).map_err(|error| Error::io(dir.display().to_string(), error))?;
    for item in read {
        let item = item.map_err(|error| Error::io(dir.display().to_string(), error))?;
        let path = item.path();
        let metadata = fs::symlink_metadata(&path).map_err(|error| Error::io(path.display().to_string(), error))?;
        let kind = if metadata.file_type().is_symlink() {
            "symlink"
        }
        else if metadata.is_dir() {
            "dir"
        }
        else {
            "file"
        };
        *entry_count += 1;
        let bytes = if metadata.is_file() { metadata.len() } else { 0 };
        *total_bytes += bytes;
        if entries.len() < limit {
            entries.push(InspectionEntry { path: path.display().to_string(), bytes, kind: kind.to_string() });
        }
        else {
            *truncated = true;
        }
        if metadata.is_dir() {
            walk(&path, depth + 1, limit, entries, total_bytes, entry_count, truncated)?;
        }
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|duration| duration.as_millis() as u64).unwrap_or(0)
}
