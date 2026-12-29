use crate::avd::hidden_command;
use crate::sdk::SdkEnv;
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Local};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct SnapshotInfo {
    pub name: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

impl SnapshotInfo {
    pub fn size_human(&self) -> String {
        let mb = self.size_bytes as f64 / (1024.0 * 1024.0);
        if mb >= 1024.0 {
            format!("{:.2} GB", mb / 1024.0)
        } else {
            format!("{:.1} MB", mb)
        }
    }
}

pub fn list_snapshots(avd_dir: &Path) -> Vec<SnapshotInfo> {
    let snap_root = avd_dir.join("snapshots");
    let mut list = Vec::new();

    let Ok(entries) = fs::read_dir(&snap_root) else {
        return list;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        let size_bytes = dir_size_bytes(&path);
        let modified_at = fs::metadata(&path)
            .and_then(|m| m.modified())
            .map(|t| {
                let dt: DateTime<Local> = t.into();
                dt.format("%Y-%m-%d %H:%M").to_string()
            })
            .unwrap_or_else(|_| "-".to_string());

        list.push(SnapshotInfo {
            name: name.to_string(),
            size_bytes,
            modified_at,
        });
    }

    list.sort_by_key(|a| a.name.to_lowercase());
    list
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            total += dir_size_bytes(&path);
        } else if let Ok(meta) = entry.metadata() {
            total += meta.len();
        }
    }
    total
}

pub fn save_snapshot(sdk: &SdkEnv, serial: &str, name: &str) -> Result<String> {
    run_snapshot_cmd(sdk, serial, "save", name)
}

pub fn load_snapshot(sdk: &SdkEnv, serial: &str, name: &str) -> Result<String> {
    run_snapshot_cmd(sdk, serial, "load", name)
}

pub fn delete_snapshot(sdk: &SdkEnv, serial: &str, name: &str) -> Result<String> {
    run_snapshot_cmd(sdk, serial, "delete", name)
}

pub fn delete_snapshot_offline(avd_dir: &Path, name: &str) -> Result<String> {
    let snap_dir = avd_dir.join("snapshots").join(name);
    if !snap_dir.exists() {
        return Err(anyhow!("快照目录不存在: {}", snap_dir.display()));
    }
    fs::remove_dir_all(&snap_dir)
        .with_context(|| format!("删除快照目录失败: {}", snap_dir.display()))?;
    Ok(format!("已离线删除快照: {name}"))
}

fn run_snapshot_cmd(sdk: &SdkEnv, serial: &str, action: &str, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(anyhow!("快照名称不能为空"));
    }
    let output = hidden_command(&sdk.adb_exe)
        .args(["-s", serial, "emu", "avd", "snapshot", action, name])
        .output()
        .with_context(|| format!("执行 adb snapshot {action} {name} 失败"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .trim()
    .to_string();

    if output.status.success() && !text.starts_with("KO:") {
        Ok(if text.is_empty() {
            format!("快照 {action} 成功: {name}")
        } else {
            text
        })
    } else {
        Err(anyhow!("快照 {action} 失败: {text}"))
    }
}
