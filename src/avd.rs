use crate::sdk::{update_ini_keys, AvdInfo, RunningEmulator, SdkEnv};
use anyhow::{anyhow, Context, Result};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const AVD_PROFILES: &[(&str, &str)] = &[
    ("medium_phone", "中型手机 (Medium Phone)"),
    ("small_phone", "小型手机 (Small Phone)"),
    ("medium_tablet", "中型平板 (Medium Tablet)"),
    ("medium_desktop", "桌面设备 (Medium Desktop)"),
];

#[derive(Debug, Clone, Default)]
pub struct StartOptions {
    pub embedded_headless: bool,
    pub cold_boot: bool,
    pub snapshot_name: Option<String>,
    pub read_only_snapshot: bool,
    pub custom_scale: Option<f32>,
}

pub fn hidden_command<S: AsRef<std::ffi::OsStr>>(program: S) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn start_avd(sdk: &SdkEnv, avd_name: &str, opts: &StartOptions) -> Result<u32> {
    if !sdk.emulator_exe.exists() {
        return Err(anyhow!(
            "未找到 emulator.exe: {}",
            sdk.emulator_exe.display()
        ));
    }

    let mut cmd = hidden_command(&sdk.emulator_exe);
    cmd.arg("-avd").arg(avd_name);

    if opts.embedded_headless {
        // Use -qt-hide-window so the emulator keeps hardware GPU rendering (Intel Iris Xe)
        // with its own window hidden, avoiding the headless+lavapipe crash on Emulator 37.x.
        cmd.arg("-qt-hide-window").arg("-no-boot-anim");
    } else if let Some(scale) = opts.custom_scale {
        if (0.15..=2.0).contains(&scale) {
            cmd.arg("-scale").arg(format!("{scale:.2}"));
        }
    }

    if opts.cold_boot {
        cmd.arg("-no-snapshot-load");
    }

    if let Some(snap) = &opts.snapshot_name {
        let snap = snap.trim();
        if !snap.is_empty() {
            cmd.arg("-snapshot").arg(snap);
            if opts.read_only_snapshot {
                cmd.arg("-no-snapshot-save");
            }
        }
    }

    // Write emulator stdout/stderr to a log file so pipes never fill up and block the emulator.
    let log_dir = crate::sdk::user_home_dir()
        .map(|h| h.join(".android").join(avd_name))
        .unwrap_or_else(|| std::env::temp_dir().join("avd-manager"));
    let _ = fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("emulator.log");

    if let Ok(log_file) = fs::File::create(&log_path) {
        if let Ok(err_file) = log_file.try_clone() {
            cmd.stdout(Stdio::from(log_file))
                .stderr(Stdio::from(err_file));
        } else {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
    } else {
        cmd.stdout(Stdio::null()).stderr(Stdio::null());
    }
    cmd.stdin(Stdio::null());

    let child = cmd
        .spawn()
        .with_context(|| format!("启动模拟器 {avd_name} 失败"))?;
    Ok(child.id())
}

pub fn stop_avd_via_adb(sdk: &SdkEnv, running: &RunningEmulator) -> Result<String> {
    let pid = running.pid;

    // 1. Send graceful shutdown via adb emu kill (do not race with gRPC ShutdownVm).
    let mut adb_note = String::new();
    if let Some(serial) = running.adb_serial() {
        match hidden_command(&sdk.adb_exe)
            .args(["-s", &serial, "emu", "kill"])
            .output()
        {
            Ok(output) => {
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                )
                .trim()
                .to_string();
                if !output.status.success() && !text.is_empty() {
                    adb_note = format!(" (adb: {text})");
                }
            }
            Err(e) => {
                adb_note = format!(" (adb 调用失败: {e})");
            }
        }
    } else {
        adb_note = " (无 adb 端口)".to_string();
    }

    // 2. Poll actual process exit for up to 15 seconds.
    for _ in 0..50 {
        if !crate::sdk::is_pid_alive(pid) {
            return Ok(format!("已优雅停止 (PID {pid}){adb_note}"));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }

    // 3. Escalate to force-terminating the process tree if still alive after timeout.
    #[cfg(windows)]
    {
        let _ = hidden_command("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .output();
    }
    #[cfg(not(windows))]
    {
        let _ = hidden_command("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }

    for _ in 0..10 {
        if !crate::sdk::is_pid_alive(pid) {
            return Ok(format!("等待超时，已强制结束进程 PID {pid}{adb_note}"));
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }

    Err(anyhow!("未能结束模拟器进程 PID {pid}{adb_note}"))
}

pub fn create_avd(sdk: &SdkEnv, profile: &str) -> Result<String> {
    let android_cli = sdk
        .android_cli
        .as_ref()
        .ok_or_else(|| anyhow!("未找到 android.exe CLI，无法通过模板自动创建 AVD"))?;
    let output = hidden_command(android_cli)
        .args(["emulator", "create", profile])
        .output()
        .with_context(|| format!("执行 android emulator create {profile} 失败"))?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .trim()
    .to_string();
    if output.status.success() {
        Ok(combined)
    } else {
        Err(anyhow!("创建 AVD 失败: {combined}"))
    }
}

pub fn delete_avd(sdk: &SdkEnv, avd_name: &str) -> Result<String> {
    if let Some(android_cli) = &sdk.android_cli {
        let output = hidden_command(android_cli)
            .args(["emulator", "remove", avd_name])
            .output()
            .with_context(|| format!("执行 android emulator remove {avd_name} 失败"))?;
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
        .trim()
        .to_string();
        if output.status.success() {
            return Ok(if combined.is_empty() {
                format!("已删除 AVD: {avd_name}")
            } else {
                combined
            });
        }
    }

    let output = hidden_command(&sdk.avdmanager_bin)
        .args(["delete", "avd", "-n", avd_name])
        .output()
        .with_context(|| format!("执行 avdmanager delete avd -n {avd_name} 失败"))?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
    .trim()
    .to_string();
    if output.status.success() {
        Ok(combined)
    } else {
        Err(anyhow!("删除 AVD 失败: {combined}"))
    }
}

pub fn save_display_settings(
    avd: &AvdInfo,
    width: u32,
    height: u32,
    density: u32,
    ram_mb: u32,
    show_device_frame: bool,
    window_scale: f32,
) -> Result<()> {
    let config_path = avd.avd_dir.join("config.ini");
    let config_src = fs::read_to_string(&config_path)
        .with_context(|| format!("读取 {} 失败", config_path.display()))?;
    let frame_str = if show_device_frame { "yes" } else { "no" };
    let new_config = update_ini_keys(
        &config_src,
        &[
            ("hw.lcd.width", width.to_string()),
            ("hw.lcd.height", height.to_string()),
            ("hw.lcd.density", density.to_string()),
            ("hw.ramSize", ram_mb.to_string()),
            ("showDeviceFrame", frame_str.to_string()),
        ],
    );
    fs::write(&config_path, new_config)
        .with_context(|| format!("写入 {} 失败", config_path.display()))?;

    let user_ini_path = avd.avd_dir.join("emulator-user.ini");
    let user_src = fs::read_to_string(&user_ini_path)
        .unwrap_or_else(|_| "window.x = 120\nwindow.y = 30\nwindow.scale = 0.30\n".to_string());
    let new_user = update_ini_keys(&user_src, &[("window.scale", format!("{window_scale:.2}"))]);
    fs::write(&user_ini_path, new_user)
        .with_context(|| format!("写入 {} 失败", user_ini_path.display()))?;

    Ok(())
}

pub fn read_raw_config_ini(avd_dir: &Path) -> Result<String> {
    let path = avd_dir.join("config.ini");
    fs::read_to_string(&path).with_context(|| format!("读取 {} 失败", path.display()))
}

pub fn write_raw_config_ini(avd_dir: &Path, content: &str) -> Result<()> {
    let path = avd_dir.join("config.ini");
    fs::write(&path, content).with_context(|| format!("写入 {} 失败", path.display()))
}

const LAYERS_REG_PATH: &str = r"Software\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers";

#[cfg(windows)]
pub fn get_high_dpi_fix(sdk: &SdkEnv) -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey(LAYERS_REG_PATH) else {
        return false;
    };
    let name = sdk.qemu_exe().to_string_lossy().to_string();
    let Ok(val) = key.get_value::<String, _>(&name) else {
        return false;
    };
    val.to_ascii_uppercase().contains("HIGHDPIAWARE")
}

#[cfg(not(windows))]
pub fn get_high_dpi_fix(_sdk: &SdkEnv) -> bool {
    false
}

#[cfg(windows)]
pub fn set_high_dpi_fix(sdk: &SdkEnv, enabled: bool) -> Result<()> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(LAYERS_REG_PATH)
        .context("打开注册表 AppCompatFlags\\Layers 失败")?;
    let name = sdk.qemu_exe().to_string_lossy().to_string();
    if enabled {
        key.set_value(&name, &"~ HIGHDPIAWARE")
            .context("写入 HIGHDPIAWARE 注册表项失败")?;
    } else {
        let _ = key.delete_value(&name);
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_high_dpi_fix(_sdk: &SdkEnv, _enabled: bool) -> Result<()> {
    Ok(())
}
