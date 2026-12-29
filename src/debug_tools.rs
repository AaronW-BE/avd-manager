use crate::avd::hidden_command;
use crate::grpc_client::RawFrame;
use crate::sdk::SdkEnv;
use anyhow::{anyhow, Context, Result};
use std::fs;
use std::path::Path;

pub fn install_apk(sdk: &SdkEnv, serial: &str, apk_path: &Path) -> Result<String> {
    if !apk_path.exists() {
        return Err(anyhow!("APK 文件不存在: {}", apk_path.display()));
    }
    let output = hidden_command(&sdk.adb_exe)
        .args(["-s", serial, "install", "-r"])
        .arg(apk_path)
        .output()
        .with_context(|| format!("安装 APK 失败: {}", apk_path.display()))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .trim()
    .to_string();
    if output.status.success() && !text.contains("Failure") {
        Ok(if text.is_empty() {
            format!("安装成功: {}", apk_path.display())
        } else {
            text
        })
    } else {
        Err(anyhow!("安装 APK 失败: {text}"))
    }
}

pub fn save_screenshot_png(
    sdk: &SdkEnv,
    serial: Option<&str>,
    frame: Option<&RawFrame>,
    save_path: &Path,
) -> Result<String> {
    if let Some(f) = frame {
        let img_buf = image::RgbaImage::from_raw(f.width as u32, f.height as u32, f.rgba.clone())
            .ok_or_else(|| anyhow!("无法从帧缓冲区构建图像"))?;
        img_buf
            .save_with_format(save_path, image::ImageFormat::Png)
            .with_context(|| format!("保存截图失败: {}", save_path.display()))?;
        return Ok(format!("已从实时画面保存截图: {}", save_path.display()));
    }

    let serial = serial.ok_or_else(|| anyhow!("模拟器未运行，无法截屏"))?;
    let output = hidden_command(&sdk.adb_exe)
        .args(["-s", serial, "exec-out", "screencap", "-p"])
        .output()
        .context("执行 adb screencap 失败")?;
    if !output.status.success() || output.stdout.is_empty() {
        return Err(anyhow!(
            "截屏失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    fs::write(save_path, &output.stdout)
        .with_context(|| format!("写入截图文件失败: {}", save_path.display()))?;
    Ok(format!("已通过 adb 保存截图: {}", save_path.display()))
}

pub fn read_emulator_log(avd_name: &str, tail_lines: usize) -> String {
    let Some(home) = crate::sdk::user_home_dir() else {
        return "无法定位用户主目录".to_string();
    };
    let log_path = home.join(".android").join(avd_name).join("emulator.log");
    let Ok(text) = fs::read_to_string(&log_path) else {
        return format!("暂无模拟器日志文件: {}", log_path.display());
    };
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(tail_lines);
    lines[start..].join("\n")
}

pub fn read_logcat_tail(sdk: &SdkEnv, serial: &str, tail_lines: usize) -> Result<String> {
    let count = tail_lines.to_string();
    let output = hidden_command(&sdk.adb_exe)
        .args(["-s", serial, "logcat", "-d", "-t", &count])
        .output()
        .context("读取 logcat 失败")?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        Err(anyhow!(
            "读取 logcat 失败: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ))
    }
}

pub fn open_avd_folder(avd_dir: &Path) -> Result<()> {
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(opener)
        .arg(avd_dir)
        .spawn()
        .with_context(|| format!("打开目录失败: {}", avd_dir.display()))?;
    Ok(())
}
