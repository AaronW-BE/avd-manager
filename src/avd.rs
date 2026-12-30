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
    #[cfg(windows)]
    {
        let mut cmd = Command::new(program);
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd
    }
    #[cfg(not(windows))]
    {
        Command::new(program)
    }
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

#[cfg(windows)]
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

#[derive(Debug, Clone)]
pub struct AvdEditConfig {
    pub new_name: String,
    pub display_name: String,
    pub width: u32,
    pub height: u32,
    pub density: u32,
    pub initial_orientation: String,
    pub show_device_frame: bool,
    pub window_scale: f32,
    pub cpu_cores: u32,
    pub ram_mb: u32,
    pub vm_heap_mb: u32,
    pub data_partition: String,
    pub sdcard_size: String,
    pub gpu_mode: String,
    pub fast_boot: bool,
    pub keyboard: bool,
    pub camera_front: String,
    pub camera_back: String,
    pub network_speed: String,
    pub network_latency: String,
}

pub fn validate_avd_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("虚拟机名称不能为空"));
    }
    if trimmed.len() > 64 {
        return Err(anyhow!("虚拟机名称长度不能超过 64 个字符"));
    }
    if trimmed.starts_with('.') || trimmed.contains("..") {
        return Err(anyhow!("虚拟机名称不能以 '.' 开头或包含 '..'"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
    {
        return Err(anyhow!(
            "虚拟机名称仅支持英文字母、数字、下划线 (_)、连字符 (-) 和点 (.)"
        ));
    }
    Ok(trimmed.to_string())
}

fn yes_no(v: bool) -> String {
    if v {
        "yes".to_string()
    } else {
        "no".to_string()
    }
}

pub fn update_avd_config(sdk: &SdkEnv, avd: &AvdInfo, cfg: &AvdEditConfig) -> Result<String> {
    let new_name = validate_avd_name(&cfg.new_name)?;
    let renaming = new_name != avd.name;

    let target_dir = if renaming {
        if avd.running.is_some() {
            return Err(anyhow!("运行中的虚拟机不能重命名，请先停止虚拟机"));
        }
        let next_ini = sdk.avd_home.join(format!("{new_name}.ini"));
        let next_dir = sdk.avd_home.join(format!("{new_name}.avd"));
        if next_ini.exists() || next_dir.exists() {
            return Err(anyhow!("目标虚拟机名称 “{new_name}” 已存在"));
        }

        fs::rename(&avd.avd_dir, &next_dir).with_context(|| {
            format!(
                "重命名目录 {} -> {} 失败",
                avd.avd_dir.display(),
                next_dir.display()
            )
        })?;

        let root_ini_src = fs::read_to_string(&avd.ini_path)
            .with_context(|| format!("读取 {} 失败", avd.ini_path.display()))?;
        let updated_root = update_ini_keys(
            &root_ini_src,
            &[
                ("path", next_dir.to_string_lossy().to_string()),
                ("path.rel", format!("avd/{new_name}.avd")),
            ],
        );
        if let Err(e) = fs::write(&next_ini, updated_root) {
            let _ = fs::rename(&next_dir, &avd.avd_dir);
            return Err(e).with_context(|| format!("写入 {} 失败", next_ini.display()));
        }
        let _ = fs::remove_file(&avd.ini_path);

        for stale in [
            "multiinstance.lock",
            "hardware-qemu.ini.lock",
            "hardware-qemu.ini",
        ] {
            let p = next_dir.join(stale);
            if p.exists() {
                let _ = fs::remove_file(&p);
            }
        }
        next_dir
    } else {
        avd.avd_dir.clone()
    };

    let config_path = target_dir.join("config.ini");
    let config_src = fs::read_to_string(&config_path)
        .with_context(|| format!("读取 {} 失败", config_path.display()))?;
    let trimmed_display = cfg.display_name.trim();
    let display_name = if trimmed_display.is_empty()
        || (renaming && trimmed_display == avd.display_name && avd.display_name == avd.name)
    {
        new_name.clone()
    } else {
        trimmed_display.to_string()
    };
    let updated_config = update_ini_keys(
        &config_src,
        &[
            ("AvdId", new_name.clone()),
            ("avd.ini.displayname", display_name),
            ("hw.lcd.width", cfg.width.to_string()),
            ("hw.lcd.height", cfg.height.to_string()),
            ("hw.lcd.density", cfg.density.to_string()),
            ("hw.initialOrientation", cfg.initial_orientation.clone()),
            ("showDeviceFrame", yes_no(cfg.show_device_frame)),
            ("hw.cpu.ncore", cfg.cpu_cores.to_string()),
            ("hw.ramSize", cfg.ram_mb.to_string()),
            ("vm.heapSize", cfg.vm_heap_mb.to_string()),
            (
                "disk.dataPartition.size",
                cfg.data_partition.trim().to_string(),
            ),
            ("sdcard.size", cfg.sdcard_size.trim().to_string()),
            ("hw.gpu.mode", cfg.gpu_mode.clone()),
            ("fastboot.forceFastBoot", yes_no(cfg.fast_boot)),
            ("hw.keyboard", yes_no(cfg.keyboard)),
            ("hw.camera.front", cfg.camera_front.clone()),
            ("hw.camera.back", cfg.camera_back.clone()),
            ("runtime.network.speed", cfg.network_speed.clone()),
            ("runtime.network.latency", cfg.network_latency.clone()),
        ],
    );
    fs::write(&config_path, updated_config)
        .with_context(|| format!("写入 {} 失败", config_path.display()))?;

    let clamped_scale = cfg.window_scale.clamp(0.15, 2.0);
    let user_ini_path = target_dir.join("emulator-user.ini");
    let user_src = fs::read_to_string(&user_ini_path)
        .unwrap_or_else(|_| "window.x = 120\nwindow.y = 30\nwindow.scale = 0.30\n".to_string());
    let updated_user = update_ini_keys(
        &user_src,
        &[("window.scale", format!("{clamped_scale:.2}"))],
    );
    fs::write(&user_ini_path, updated_user)
        .with_context(|| format!("写入 {} 失败", user_ini_path.display()))?;

    Ok(new_name)
}

pub fn clone_avd(
    sdk: &SdkEnv,
    source: &AvdInfo,
    new_name: &str,
    include_snapshots: bool,
) -> Result<String> {
    if source.running.is_some() {
        return Err(anyhow!("运行中的虚拟机不能复制，请先停止虚拟机"));
    }
    let target_name = validate_avd_name(new_name)?;
    let target_ini = sdk.avd_home.join(format!("{target_name}.ini"));
    let target_dir = sdk.avd_home.join(format!("{target_name}.avd"));
    if target_ini.exists() || target_dir.exists() {
        return Err(anyhow!("目标虚拟机名称 “{target_name}” 已存在"));
    }

    copy_avd_dir(&source.avd_dir, &target_dir, include_snapshots)?;

    let root_ini_src = fs::read_to_string(&source.ini_path)
        .with_context(|| format!("读取 {} 失败", source.ini_path.display()))?;
    let updated_root = update_ini_keys(
        &root_ini_src,
        &[
            ("path", target_dir.to_string_lossy().to_string()),
            ("path.rel", format!("avd/{target_name}.avd")),
        ],
    );
    fs::write(&target_ini, updated_root)
        .with_context(|| format!("写入 {} 失败", target_ini.display()))?;

    let config_path = target_dir.join("config.ini");
    if config_path.exists() {
        let cfg_src = fs::read_to_string(&config_path)
            .with_context(|| format!("读取 {} 失败", config_path.display()))?;
        let updated_cfg = update_ini_keys(
            &cfg_src,
            &[
                ("AvdId", target_name.clone()),
                ("avd.ini.displayname", target_name.clone()),
            ],
        );
        fs::write(&config_path, updated_cfg)
            .with_context(|| format!("写入 {} 失败", config_path.display()))?;
    }

    // Strip uuid from cloned emulator-user.ini so the emulator generates a fresh instance UUID.
    let user_ini_path = target_dir.join("emulator-user.ini");
    if user_ini_path.exists() {
        if let Ok(user_src) = fs::read_to_string(&user_ini_path) {
            let filtered: Vec<&str> = user_src
                .lines()
                .filter(|line| {
                    let key = line.split_once('=').map(|(k, _)| k.trim()).unwrap_or("");
                    !key.eq_ignore_ascii_case("uuid")
                })
                .collect();
            let mut out = filtered.join("\n");
            out.push('\n');
            let _ = fs::write(&user_ini_path, out);
        }
    }

    Ok(target_name)
}

fn copy_avd_dir(src: &Path, dst: &Path, include_snapshots: bool) -> Result<()> {
    fs::create_dir_all(dst).with_context(|| format!("创建目录 {} 失败", dst.display()))?;
    for entry in fs::read_dir(src).with_context(|| format!("读取目录 {} 失败", src.display()))?
    {
        let entry = entry?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();

        if name_str.ends_with(".lock")
            || name_str == "tmpAdbCmds"
            || name_str == "hardware-qemu.ini"
            || (!include_snapshots && name_str == "snapshots")
        {
            continue;
        }

        let from = entry.path();
        let to = dst.join(&name);
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_avd_dir(&from, &to, include_snapshots)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to)
                .with_context(|| format!("复制文件 {} -> {} 失败", from.display(), to.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sdk::parse_ini;
    use std::path::PathBuf;

    fn make_temp_sdk(label: &str) -> (PathBuf, SdkEnv) {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("avd_mgr_test_{label}_{nanos}"));
        let avd_home = root.join("avd");
        fs::create_dir_all(&avd_home).unwrap();
        let sdk = SdkEnv {
            sdk_root: root.join("sdk"),
            emulator_exe: root.join("sdk/emulator"),
            adb_exe: root.join("sdk/adb"),
            avdmanager_bin: root.join("sdk/avdmanager"),
            android_cli: None,
            avd_home,
        };
        (root, sdk)
    }

    fn seed_avd(sdk: &SdkEnv, name: &str) {
        let avd_dir = sdk.avd_home.join(format!("{name}.avd"));
        let snap_dir = avd_dir.join("snapshots/default_boot");
        fs::create_dir_all(&snap_dir).unwrap();
        fs::write(snap_dir.join("snapshot.pb"), b"snap").unwrap();
        fs::write(avd_dir.join("multiinstance.lock"), b"").unwrap();
        fs::write(avd_dir.join("hardware-qemu.ini"), b"old").unwrap();
        fs::write(avd_dir.join("userdata.img"), b"disk").unwrap();
        fs::write(
            avd_dir.join("config.ini"),
            format!(
                "AvdId={name}\navd.ini.displayname={name}\nhw.lcd.width=1080\nhw.lcd.height=2400\nhw.lcd.density=420\nhw.ramSize=2048\nhw.cpu.ncore=4\nvm.heapSize=228\ndisk.dataPartition.size=6G\nsdcard.size=512M\nhw.gpu.mode=auto\nhw.initialOrientation=portrait\nfastboot.forceFastBoot=yes\nhw.keyboard=yes\nhw.camera.front=emulated\nhw.camera.back=virtualscene\nruntime.network.speed=full\nruntime.network.latency=none\nshowDeviceFrame=no\ntarget=android-36\nabi.type=x86_64\n"
            ),
        )
        .unwrap();
        fs::write(
            avd_dir.join("emulator-user.ini"),
            "window.x = 100\nwindow.y = 100\nwindow.scale = 0.30\nuuid = 123456\n",
        )
        .unwrap();
        fs::write(
            sdk.avd_home.join(format!("{name}.ini")),
            format!(
                "avd.ini.encoding=UTF-8\npath={}\npath.rel=avd/{name}.avd\ntarget=android-36\n",
                avd_dir.display()
            ),
        )
        .unwrap();
    }

    #[test]
    fn test_validate_avd_name() {
        assert!(validate_avd_name("pixel_8-api36.v1").is_ok());
        assert!(validate_avd_name("  phone_01  ").unwrap() == "phone_01");
        assert!(validate_avd_name("").is_err());
        assert!(validate_avd_name(".hidden").is_err());
        assert!(validate_avd_name("a..b").is_err());
        assert!(validate_avd_name("bad name").is_err());
        assert!(validate_avd_name("a/b").is_err());
    }

    #[test]
    fn test_update_avd_config_with_rename() {
        let (root, sdk) = make_temp_sdk("rename");
        seed_avd(&sdk, "phone_a");
        let avd = sdk.scan_avds().into_iter().next().unwrap();

        let cfg = AvdEditConfig {
            new_name: "phone_b".to_string(),
            display_name: "Phone B".to_string(),
            width: 1440,
            height: 3120,
            density: 560,
            initial_orientation: "landscape".to_string(),
            show_device_frame: true,
            window_scale: 0.45,
            cpu_cores: 6,
            ram_mb: 4096,
            vm_heap_mb: 512,
            data_partition: "10G".to_string(),
            sdcard_size: "1G".to_string(),
            gpu_mode: "host".to_string(),
            fast_boot: false,
            keyboard: false,
            camera_front: "webcam0".to_string(),
            camera_back: "none".to_string(),
            network_speed: "lte".to_string(),
            network_latency: "edge".to_string(),
        };

        let result_name = update_avd_config(&sdk, &avd, &cfg).unwrap();
        assert_eq!(result_name, "phone_b");
        assert!(!sdk.avd_home.join("phone_a.ini").exists());
        assert!(!sdk.avd_home.join("phone_a.avd").exists());
        assert!(sdk.avd_home.join("phone_b.ini").exists());
        assert!(!sdk.avd_home.join("phone_b.avd/multiinstance.lock").exists());

        let updated = sdk.scan_avds().into_iter().next().unwrap();
        assert_eq!(updated.name, "phone_b");
        assert_eq!(updated.display_name, "Phone B");
        assert_eq!(updated.width, 1440);
        assert_eq!(updated.height, 3120);
        assert_eq!(updated.density, 560);
        assert_eq!(updated.cpu_cores, 6);
        assert_eq!(updated.ram_mb, 4096);
        assert_eq!(updated.vm_heap_mb, 512);
        assert_eq!(updated.data_partition, "10G");
        assert_eq!(updated.sdcard_size, "1G");
        assert_eq!(updated.gpu_mode, "host");
        assert_eq!(updated.initial_orientation, "landscape");
        assert!(!updated.fast_boot);
        assert!(!updated.keyboard);
        assert!(updated.show_device_frame);
        assert!((updated.window_scale - 0.45).abs() < f32::EPSILON);

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_clone_avd_with_and_without_snapshots() {
        let (root, sdk) = make_temp_sdk("clone");
        seed_avd(&sdk, "base_avd");
        let source = sdk.scan_avds().into_iter().next().unwrap();

        clone_avd(&sdk, &source, "clone_no_snap", false).unwrap();
        assert!(sdk.avd_home.join("clone_no_snap.ini").exists());
        assert!(sdk.avd_home.join("clone_no_snap.avd/userdata.img").exists());
        assert!(!sdk.avd_home.join("clone_no_snap.avd/snapshots").exists());
        assert!(!sdk
            .avd_home
            .join("clone_no_snap.avd/multiinstance.lock")
            .exists());
        assert!(!sdk
            .avd_home
            .join("clone_no_snap.avd/hardware-qemu.ini")
            .exists());
        let user_ini = parse_ini(
            &fs::read_to_string(sdk.avd_home.join("clone_no_snap.avd/emulator-user.ini")).unwrap(),
        );
        assert!(!user_ini.contains_key("uuid"));

        clone_avd(&sdk, &source, "clone_with_snap", true).unwrap();
        assert!(sdk
            .avd_home
            .join("clone_with_snap.avd/snapshots/default_boot/snapshot.pb")
            .exists());

        assert!(clone_avd(&sdk, &source, "clone_no_snap", false).is_err());

        let _ = fs::remove_dir_all(root);
    }
}
