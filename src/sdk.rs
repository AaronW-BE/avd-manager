use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SdkEnv {
    pub sdk_root: PathBuf,
    pub emulator_exe: PathBuf,
    pub adb_exe: PathBuf,
    pub avdmanager_bin: PathBuf,
    pub android_cli: Option<PathBuf>,
    pub avd_home: PathBuf,
}

#[derive(Debug, Clone)]
pub struct RunningEmulator {
    pub pid: u32,
    pub avd_id: String,
    pub serial_port: Option<u16>,
    pub grpc_port: Option<u16>,
    pub grpc_token: Option<String>,
}

impl RunningEmulator {
    pub fn adb_serial(&self) -> Option<String> {
        self.serial_port.map(|p| format!("emulator-{p}"))
    }
}

#[derive(Debug, Clone)]
pub struct AvdInfo {
    pub name: String,
    pub display_name: String,
    pub id: String,
    pub avd_dir: PathBuf,
    pub ini_path: PathBuf,
    pub target: String,
    pub abi: String,
    pub device_name: String,
    pub width: u32,
    pub height: u32,
    pub density: u32,
    pub initial_orientation: String,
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
    pub show_device_frame: bool,
    pub window_scale: f32,
    pub running: Option<RunningEmulator>,
}

impl AvdInfo {
    /// Returns the human-friendly label shown in the UI (`avd.ini.displayname`),
    /// falling back to the internal AVD ID/name when empty.
    pub fn title(&self) -> &str {
        let trimmed = self.display_name.trim();
        if trimmed.is_empty() {
            &self.name
        } else {
            trimmed
        }
    }
}

impl SdkEnv {
    pub fn detect() -> Self {
        let sdk_root = detect_sdk_root();
        let emulator_bin = if cfg!(windows) {
            "emulator.exe"
        } else {
            "emulator"
        };
        let adb_bin = if cfg!(windows) { "adb.exe" } else { "adb" };
        let avdmanager_name = if cfg!(windows) {
            "avdmanager.bat"
        } else {
            "avdmanager"
        };

        let emulator_exe = sdk_root.join("emulator").join(emulator_bin);
        let adb_exe = sdk_root.join("platform-tools").join(adb_bin);
        let avdmanager_bin = sdk_root
            .join("cmdline-tools")
            .join("latest")
            .join("bin")
            .join(avdmanager_name);
        let android_cli = detect_android_cli();
        let avd_home = detect_avd_home();

        Self {
            sdk_root,
            emulator_exe,
            adb_exe,
            avdmanager_bin,
            android_cli,
            avd_home,
        }
    }

    #[cfg(windows)]
    pub fn qemu_exe(&self) -> PathBuf {
        let exe_name = if cfg!(windows) {
            "qemu-system-x86_64.exe"
        } else {
            "qemu-system-x86_64"
        };
        let arch_dir = if cfg!(windows) {
            "windows-x86_64"
        } else if cfg!(target_os = "macos") {
            if cfg!(target_arch = "aarch64") {
                "darwin-aarch64"
            } else {
                "darwin-x86_64"
            }
        } else {
            "linux-x86_64"
        };
        self.sdk_root
            .join("emulator")
            .join("qemu")
            .join(arch_dir)
            .join(exe_name)
    }

    pub fn scan_avds(&self) -> Vec<AvdInfo> {
        let running = discover_running_emulators();
        let mut avds = Vec::new();

        let Ok(entries) = fs::read_dir(&self.avd_home) else {
            return avds;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("ini") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(ini_text) = fs::read_to_string(&path) else {
                continue;
            };
            let root_ini = parse_ini(&ini_text);

            let avd_dir = root_ini
                .get("path")
                .map(PathBuf::from)
                .filter(|p| p.exists())
                .unwrap_or_else(|| self.avd_home.join(format!("{stem}.avd")));

            let config_path = avd_dir.join("config.ini");
            let config = fs::read_to_string(&config_path)
                .map(|t| parse_ini(&t))
                .unwrap_or_default();

            let user_ini_path = avd_dir.join("emulator-user.ini");
            let user_ini = fs::read_to_string(&user_ini_path)
                .map(|t| parse_ini(&t))
                .unwrap_or_default();

            let id = config
                .get("AvdId")
                .cloned()
                .unwrap_or_else(|| stem.to_string());

            let target = config
                .get("target")
                .or_else(|| root_ini.get("target"))
                .cloned()
                .unwrap_or_else(|| "unknown".to_string());
            let abi = config
                .get("abi.type")
                .cloned()
                .unwrap_or_else(|| "x86_64".to_string());
            let device_name = config
                .get("hw.device.name")
                .cloned()
                .unwrap_or_else(|| stem.to_string());

            let display_name = config
                .get("avd.ini.displayname")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| stem.to_string());
            let width = parse_u32(&config, "hw.lcd.width", 1080);
            let height = parse_u32(&config, "hw.lcd.height", 2400);
            let density = parse_u32(&config, "hw.lcd.density", 420);
            let initial_orientation = config
                .get("hw.initialOrientation")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "portrait".to_string());
            let cpu_cores = parse_u32(&config, "hw.cpu.ncore", 4);
            let ram_mb = parse_u32(&config, "hw.ramSize", 2048);
            let vm_heap_mb = parse_u32(&config, "vm.heapSize", 228);
            let data_partition = config
                .get("disk.dataPartition.size")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "6G".to_string());
            let sdcard_size = config
                .get("sdcard.size")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "512M".to_string());
            let gpu_mode = config
                .get("hw.gpu.mode")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "auto".to_string());
            let fast_boot = parse_bool(&config, "fastboot.forceFastBoot", true);
            let keyboard = parse_bool(&config, "hw.keyboard", true);
            let camera_front = config
                .get("hw.camera.front")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "emulated".to_string());
            let camera_back = config
                .get("hw.camera.back")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "virtualscene".to_string());
            let network_speed = config
                .get("runtime.network.speed")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "full".to_string());
            let network_latency = config
                .get("runtime.network.latency")
                .filter(|v| !v.is_empty())
                .cloned()
                .unwrap_or_else(|| "none".to_string());
            let show_device_frame = parse_bool(&config, "showDeviceFrame", false);
            let window_scale = parse_window_scale(&user_ini);

            let matched_running = running.iter().find(|r| {
                r.avd_id.eq_ignore_ascii_case(stem) || r.avd_id.eq_ignore_ascii_case(&id)
            });

            avds.push(AvdInfo {
                name: stem.to_string(),
                display_name,
                id,
                avd_dir,
                ini_path: path,
                target,
                abi,
                device_name,
                width,
                height,
                density,
                initial_orientation,
                cpu_cores,
                ram_mb,
                vm_heap_mb,
                data_partition,
                sdcard_size,
                gpu_mode,
                fast_boot,
                keyboard,
                camera_front,
                camera_back,
                network_speed,
                network_latency,
                show_device_frame,
                window_scale,
                running: matched_running.cloned(),
            });
        }

        avds.sort_by_key(|a| a.name.to_lowercase());
        avds
    }
}

pub fn user_home_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        std::env::var_os("USERPROFILE").map(PathBuf::from)
    } else {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

fn detect_sdk_root() -> PathBuf {
    for var in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Ok(val) = std::env::var(var) {
            let p = PathBuf::from(val);
            if p.exists() {
                return p;
            }
        }
    }

    #[cfg(windows)]
    {
        let d_sdk = PathBuf::from(r"D:\SDKs\AndroidSDK");
        if d_sdk.exists() {
            return d_sdk;
        }
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let p = PathBuf::from(local).join("Android").join("Sdk");
            if p.exists() {
                return p;
            }
        }
        d_sdk
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(home) = user_home_dir() {
            let p = home.join("Library").join("Android").join("sdk");
            if p.exists() {
                return p;
            }
            return p;
        }
        PathBuf::from("/Applications/Android/sdk")
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(home) = user_home_dir() {
            let p = home.join("Android").join("Sdk");
            if p.exists() {
                return p;
            }
            let alt = home.join("Android").join("sdk");
            if alt.exists() {
                return alt;
            }
            return p;
        }
        PathBuf::from("/opt/android-sdk")
    }
}

fn detect_avd_home() -> PathBuf {
    if let Ok(val) = std::env::var("ANDROID_AVD_HOME") {
        let p = PathBuf::from(val);
        if p.exists() {
            return p;
        }
    }
    if let Some(home) = user_home_dir() {
        return home.join(".android").join("avd");
    }
    PathBuf::from(".android").join("avd")
}

fn detect_android_cli() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) {
        "android.exe"
    } else {
        "android"
    };

    #[cfg(windows)]
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let p = PathBuf::from(local).join("AndroidCLI").join(exe_name);
        if p.exists() {
            return Some(p);
        }
    }

    #[cfg(not(windows))]
    if let Some(home) = user_home_dir() {
        for rel in [
            ".local/bin/android",
            ".android/cli/android",
            "AndroidCLI/android",
        ] {
            let p = home.join(rel);
            if p.exists() {
                return Some(p);
            }
        }
    }

    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let candidate = dir.join(exe_name);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

pub fn parse_ini(content: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            map.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    map
}

pub fn update_ini_keys(content: &str, updates: &[(&str, String)]) -> String {
    let mut seen = vec![false; updates.len()];
    let mut out = Vec::new();

    for raw_line in content.lines() {
        let trimmed = raw_line.trim();
        if !trimmed.is_empty() && !trimmed.starts_with('#') && !trimmed.starts_with(';') {
            if let Some((k, _)) = trimmed.split_once('=') {
                let key = k.trim();
                if let Some(idx) = updates.iter().position(|(uk, _)| *uk == key) {
                    let sep = if raw_line.contains(" = ") { " = " } else { "=" };
                    out.push(format!("{key}{sep}{}", updates[idx].1));
                    seen[idx] = true;
                    continue;
                }
            }
        }
        out.push(raw_line.to_string());
    }

    for (idx, (key, val)) in updates.iter().enumerate() {
        if !seen[idx] {
            out.push(format!("{key}={val}"));
        }
    }

    let mut result = out.join("\n");
    result.push('\n');
    result
}

pub fn parse_window_scale(user_ini: &BTreeMap<String, String>) -> f32 {
    user_ini
        .get("window.scale")
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|&v| (0.15..=2.0).contains(&v))
        .unwrap_or(0.30)
}

fn parse_bool(map: &BTreeMap<String, String>, key: &str, default: bool) -> bool {
    map.get(key)
        .map(|v| matches!(v.to_ascii_lowercase().as_str(), "yes" | "true" | "1"))
        .unwrap_or(default)
}

fn parse_u32(map: &BTreeMap<String, String>, key: &str, default: u32) -> u32 {
    map.get(key)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(default)
}

pub fn discover_running_emulators() -> Vec<RunningEmulator> {
    #[cfg_attr(windows, allow(unused_mut))]
    let mut candidates = vec![std::env::temp_dir().join("avd").join("running")];

    #[cfg(target_os = "macos")]
    if let Some(home) = user_home_dir() {
        candidates.push(
            home.join("Library")
                .join("Caches")
                .join("TemporaryItems")
                .join("avd")
                .join("running"),
        );
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Ok(xdg) = std::env::var("XDG_RUNTIME_DIR") {
            candidates.push(PathBuf::from(xdg).join("avd").join("running"));
        }
        if let Ok(user) = std::env::var("USER") {
            candidates.push(
                PathBuf::from(format!("/tmp/android-{user}"))
                    .join("avd")
                    .join("running"),
            );
        }
    }

    let mut found = Vec::new();
    for dir in candidates {
        for info in discover_running_in_dir(&dir) {
            if !found.iter().any(|r: &RunningEmulator| r.pid == info.pid) {
                found.push(info);
            }
        }
    }
    found
}

pub fn discover_running_in_dir(dir: &Path) -> Vec<RunningEmulator> {
    let mut result = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return result;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(fname) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !fname.starts_with("pid_") || !fname.ends_with(".ini") {
            continue;
        }
        let pid_str = fname.trim_start_matches("pid_").trim_end_matches(".ini");
        let Ok(pid) = pid_str.parse::<u32>() else {
            continue;
        };
        if !is_pid_alive(pid) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if let Some(info) = parse_running_ini(pid, &text) {
            result.push(info);
        }
    }
    result
}

pub fn parse_running_ini(pid: u32, text: &str) -> Option<RunningEmulator> {
    let map = parse_ini(text);
    let avd_id = map.get("avd.id").or_else(|| map.get("avd.name")).cloned()?;
    let serial_port = map.get("port.serial").and_then(|s| s.parse::<u16>().ok());
    let grpc_port = map.get("grpc.port").and_then(|s| s.parse::<u16>().ok());
    let grpc_token = map.get("grpc.token").cloned().filter(|s| !s.is_empty());

    Some(RunningEmulator {
        pid,
        avd_id,
        serial_port,
        grpc_port,
        grpc_token,
    })
}

#[cfg(windows)]
pub fn is_pid_alive(pid: u32) -> bool {
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const STILL_ACTIVE: u32 = 259;

    extern "system" {
        fn OpenProcess(dw_desired_access: u32, b_inherit_handle: i32, dw_process_id: u32) -> isize;
        fn GetExitCodeProcess(h_process: isize, lp_exit_code: *mut u32) -> i32;
        fn CloseHandle(h_object: isize) -> i32;
    }

    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle == 0 {
            return false;
        }
        let mut exit_code: u32 = 0;
        let ok = GetExitCodeProcess(handle, &mut exit_code);
        CloseHandle(handle);
        ok != 0 && exit_code == STILL_ACTIVE
    }
}

#[cfg(not(windows))]
pub fn is_pid_alive(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        Path::new(&format!("/proc/{pid}")).exists()
    }
    #[cfg(not(target_os = "linux"))]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_ini_and_update() {
        let src = "\
# comment
hw.lcd.width=1080
hw.lcd.height=2400
showDeviceFrame=yes
window.scale = 0.50
";
        let map = parse_ini(src);
        assert_eq!(map.get("hw.lcd.width").map(String::as_str), Some("1080"));
        assert_eq!(map.get("window.scale").map(String::as_str), Some("0.50"));

        let updated = update_ini_keys(
            src,
            &[
                ("showDeviceFrame", "no".into()),
                ("hw.ramSize", "4096".into()),
                ("window.scale", "0.30".into()),
            ],
        );
        let map2 = parse_ini(&updated);
        assert_eq!(map2.get("showDeviceFrame").map(String::as_str), Some("no"));
        assert_eq!(map2.get("hw.ramSize").map(String::as_str), Some("4096"));
        assert_eq!(map2.get("window.scale").map(String::as_str), Some("0.30"));
        assert!(updated.contains("window.scale = 0.30"));
    }

    #[test]
    fn test_parse_running_ini() {
        let src = "\
port.serial=5554
port.adb=5555
avd.name=Medium Phone
avd.id=medium_phone
grpc.port=8554
grpc.token=abc123token
";
        let info = parse_running_ini(12345, src).expect("should parse");
        assert_eq!(info.pid, 12345);
        assert_eq!(info.avd_id, "medium_phone");
        assert_eq!(info.serial_port, Some(5554));
        assert_eq!(info.grpc_port, Some(8554));
        assert_eq!(info.grpc_token.as_deref(), Some("abc123token"));
        assert_eq!(info.adb_serial().as_deref(), Some("emulator-5554"));
    }

    #[test]
    fn test_parse_window_scale_sanitizes_negative() {
        let auto_ini = parse_ini("window.scale = -1.000000\n");
        assert!((parse_window_scale(&auto_ini) - 0.30).abs() < f32::EPSILON);

        let too_small = parse_ini("window.scale = 0.05\n");
        assert!((parse_window_scale(&too_small) - 0.30).abs() < f32::EPSILON);

        let too_large = parse_ini("window.scale = 5.0\n");
        assert!((parse_window_scale(&too_large) - 0.30).abs() < f32::EPSILON);

        let valid = parse_ini("window.scale = 0.45\n");
        assert!((parse_window_scale(&valid) - 0.45).abs() < f32::EPSILON);
    }

    #[test]
    fn test_avd_display_title_uses_display_name() {
        let avd = AvdInfo {
            name: "medium_phone".to_string(),
            display_name: "Api_36 x64 中等屏幕".to_string(),
            id: "medium_phone".to_string(),
            avd_dir: PathBuf::from("medium_phone.avd"),
            ini_path: PathBuf::from("medium_phone.ini"),
            target: "android-36".to_string(),
            abi: "x86_64".to_string(),
            device_name: "medium_phone".to_string(),
            width: 1080,
            height: 2400,
            density: 420,
            initial_orientation: "portrait".to_string(),
            cpu_cores: 4,
            ram_mb: 2048,
            vm_heap_mb: 228,
            data_partition: "6G".to_string(),
            sdcard_size: "512M".to_string(),
            gpu_mode: "auto".to_string(),
            fast_boot: true,
            keyboard: true,
            camera_front: "emulated".to_string(),
            camera_back: "virtualscene".to_string(),
            network_speed: "full".to_string(),
            network_latency: "none".to_string(),
            show_device_frame: false,
            window_scale: 0.30,
            running: None,
        };
        assert_eq!(avd.title(), "Api_36 x64 中等屏幕");
    }
}
