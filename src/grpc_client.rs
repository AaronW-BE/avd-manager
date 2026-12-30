use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tonic::metadata::MetadataValue;
use tonic::service::Interceptor;
use tonic::transport::{Channel, Endpoint};
use tonic::{Request, Status};

#[allow(clippy::result_large_err)]
pub mod proto {
    tonic::include_proto!("android.emulation.control");
}

use proto::emulator_controller_client::EmulatorControllerClient;
use proto::image_format::ImgFormat;
use proto::keyboard_event::{KeyCodeType, KeyEventType};
use proto::vm_run_state::RunState;
use proto::{ImageFormat, KeyboardEvent, Touch, TouchEvent, VmRunState};

#[derive(Clone)]
struct BearerAuthInterceptor {
    token: Option<MetadataValue<tonic::metadata::Ascii>>,
}

impl Interceptor for BearerAuthInterceptor {
    fn call(&mut self, mut req: Request<()>) -> Result<Request<()>, Status> {
        if let Some(tok) = &self.token {
            req.metadata_mut().insert("authorization", tok.clone());
        }
        Ok(req)
    }
}

#[derive(Debug, Clone)]
pub struct RawFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub seq: u32,
    pub fps: f32,
}

#[derive(Debug, Clone)]
pub enum StreamStatus {
    Disconnected,
    Connecting,
    Connected,
    Error(String),
}

#[derive(Debug, Clone)]
pub enum InputCommand {
    TouchDown {
        x: i32,
        y: i32,
    },
    TouchMove {
        x: i32,
        y: i32,
    },
    TouchUp {
        x: i32,
        y: i32,
    },
    KeyPress {
        key: String,
    },
    Text {
        text: String,
    },
    #[allow(dead_code)]
    ShutdownVm,
    StopStream,
}

#[derive(Clone)]
pub struct GrpcSharedState {
    pub latest_frame: Arc<Mutex<Option<RawFrame>>>,
    pub status: Arc<Mutex<StreamStatus>>,
}

impl Default for GrpcSharedState {
    fn default() -> Self {
        Self {
            latest_frame: Arc::new(Mutex::new(None)),
            status: Arc::new(Mutex::new(StreamStatus::Disconnected)),
        }
    }
}

pub struct GrpcStreamHandle {
    pub port: u16,
    #[allow(dead_code)]
    pub avd_name: String,
    #[allow(dead_code)]
    pub device_width: u32,
    #[allow(dead_code)]
    pub device_height: u32,
    pub shared: GrpcSharedState,
    cmd_tx: mpsc::UnboundedSender<InputCommand>,
}

impl GrpcStreamHandle {
    pub fn start(
        rt: &tokio::runtime::Handle,
        egui_ctx: egui::Context,
        avd_name: String,
        port: u16,
        token: Option<String>,
        device_width: u32,
        device_height: u32,
    ) -> Self {
        let shared = GrpcSharedState::default();
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();

        let stream_width = 540u32;
        let stream_height = if device_width > 0 {
            ((device_height as f64 / device_width as f64) * stream_width as f64)
                .round()
                .clamp(240.0, 1440.0) as u32
        } else {
            1200
        };

        let shared_clone = shared.clone();
        rt.spawn(async move {
            run_grpc_worker(
                port,
                token,
                stream_width,
                stream_height,
                shared_clone,
                cmd_rx,
                egui_ctx,
            )
            .await;
        });

        Self {
            port,
            avd_name,
            device_width,
            device_height,
            shared,
            cmd_tx,
        }
    }

    pub fn send(&self, cmd: InputCommand) {
        let _ = self.cmd_tx.send(cmd);
    }

    pub fn stop(&self) {
        let _ = self.cmd_tx.send(InputCommand::StopStream);
    }

    pub fn status(&self) -> StreamStatus {
        self.shared
            .status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(StreamStatus::Disconnected)
    }

    pub fn take_latest_frame(&self) -> Option<RawFrame> {
        self.shared.latest_frame.lock().ok().and_then(|g| g.clone())
    }
}

impl Drop for GrpcStreamHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn run_grpc_worker(
    port: u16,
    token: Option<String>,
    stream_width: u32,
    stream_height: u32,
    shared: GrpcSharedState,
    mut cmd_rx: mpsc::UnboundedReceiver<InputCommand>,
    egui_ctx: egui::Context,
) {
    let auth_header = token.and_then(|t| {
        let val = format!("Bearer {t}");
        MetadataValue::try_from(val).ok()
    });
    let uri = format!("http://127.0.0.1:{port}");
    let mut stop_requested = false;

    while !stop_requested {
        set_status(&shared, StreamStatus::Connecting, &egui_ctx);

        let channel = match Endpoint::from_shared(uri.clone()) {
            Ok(ep) => {
                ep.connect_timeout(Duration::from_secs(3))
                    .tcp_nodelay(true)
                    .connect()
                    .await
            }
            Err(e) => {
                set_status(
                    &shared,
                    StreamStatus::Error(format!("无效 gRPC 地址: {e}")),
                    &egui_ctx,
                );
                return;
            }
        };

        let channel: Channel = match channel {
            Ok(c) => c,
            Err(e) => {
                set_status(
                    &shared,
                    StreamStatus::Error(format!("等待模拟器 gRPC 就绪... ({e})")),
                    &egui_ctx,
                );
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(800)) => continue,
                    cmd = cmd_rx.recv() => {
                        if matches!(cmd, None | Some(InputCommand::StopStream)) {
                            break;
                        }
                        continue;
                    }
                }
            }
        };

        let interceptor = BearerAuthInterceptor {
            token: auth_header.clone(),
        };
        let mut screen_client =
            EmulatorControllerClient::with_interceptor(channel.clone(), interceptor.clone())
                .max_decoding_message_size(32 * 1024 * 1024);
        let mut input_client = EmulatorControllerClient::with_interceptor(channel, interceptor)
            .max_decoding_message_size(16 * 1024 * 1024);

        let format = ImageFormat {
            format: ImgFormat::Rgba8888 as i32,
            rotation: None,
            width: stream_width,
            height: stream_height,
            display: 0,
        };

        let mut stream = match screen_client.stream_screenshot(format).await {
            Ok(resp) => resp.into_inner(),
            Err(e) => {
                set_status(
                    &shared,
                    StreamStatus::Error(format!("订阅画面失败: {}", e.message())),
                    &egui_ctx,
                );
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(800)) => continue,
                    cmd = cmd_rx.recv() => {
                        if matches!(cmd, None | Some(InputCommand::StopStream)) {
                            break;
                        }
                        continue;
                    }
                }
            }
        };

        set_status(&shared, StreamStatus::Connected, &egui_ctx);

        let mut last_fps_tick = Instant::now();
        let mut frames_in_window: u32 = 0;
        let mut current_fps: f32 = 0.0;

        loop {
            tokio::select! {
                cmd = cmd_rx.recv() => {
                    match cmd {
                        None | Some(InputCommand::StopStream) => {
                            stop_requested = true;
                            break;
                        }
                        Some(other) => {
                            let _ = handle_input_command(&mut input_client, other).await;
                        }
                    }
                }
                msg = stream.message() => {
                    match msg {
                        Ok(Some(img)) => {
                            let (w, h) = img.format
                                .as_ref()
                                .map(|f| (f.width as usize, f.height as usize))
                                .unwrap_or((stream_width as usize, stream_height as usize));
                            let expected = w.saturating_mul(h).saturating_mul(4);
                            if w > 0 && h > 0 && img.image.len() == expected {
                                frames_in_window += 1;
                                let elapsed = last_fps_tick.elapsed().as_secs_f32();
                                if elapsed >= 0.5 {
                                    current_fps = frames_in_window as f32 / elapsed;
                                    frames_in_window = 0;
                                    last_fps_tick = Instant::now();
                                }
                                let frame = RawFrame {
                                    width: w,
                                    height: h,
                                    rgba: img.image,
                                    seq: img.seq,
                                    fps: current_fps,
                                };
                                if let Ok(mut guard) = shared.latest_frame.lock() {
                                    *guard = Some(frame);
                                }
                                egui_ctx.request_repaint();
                            }
                        }
                        Ok(None) => {
                            set_status(&shared, StreamStatus::Error("画面流已结束，正在重连...".into()), &egui_ctx);
                            tokio::time::sleep(Duration::from_millis(500)).await;
                            break;
                        }
                        Err(e) => {
                            set_status(&shared, StreamStatus::Error(format!("画面流中断: {}", e.message())), &egui_ctx);
                            tokio::time::sleep(Duration::from_millis(700)).await;
                            break;
                        }
                    }
                }
            }
        }
    }

    set_status(&shared, StreamStatus::Disconnected, &egui_ctx);
}

async fn handle_input_command<T>(
    client: &mut EmulatorControllerClient<T>,
    cmd: InputCommand,
) -> Result<(), Box<Status>>
where
    T: tonic::client::GrpcService<tonic::body::BoxBody> + Clone + Send + 'static,
    T::ResponseBody: tonic::codegen::Body<Data = tonic::codegen::Bytes> + Send + 'static,
    <T::ResponseBody as tonic::codegen::Body>::Error: Into<tonic::codegen::StdError> + Send,
{
    match cmd {
        InputCommand::TouchDown { x, y } | InputCommand::TouchMove { x, y } => {
            client
                .send_touch(TouchEvent {
                    touches: vec![Touch {
                        x,
                        y,
                        identifier: 0,
                        pressure: 1,
                        touch_major: 1,
                        touch_minor: 1,
                    }],
                    display: 0,
                })
                .await?;
        }
        InputCommand::TouchUp { x, y } => {
            client
                .send_touch(TouchEvent {
                    touches: vec![Touch {
                        x,
                        y,
                        identifier: 0,
                        pressure: 0,
                        touch_major: 0,
                        touch_minor: 0,
                    }],
                    display: 0,
                })
                .await?;
        }
        InputCommand::KeyPress { key } => {
            client
                .send_key(KeyboardEvent {
                    code_type: KeyCodeType::Usb as i32,
                    event_type: KeyEventType::Keypress as i32,
                    key_code: 0,
                    key,
                    text: String::new(),
                })
                .await?;
        }
        InputCommand::Text { text } => {
            client
                .send_key(KeyboardEvent {
                    code_type: KeyCodeType::Usb as i32,
                    event_type: KeyEventType::Keypress as i32,
                    key_code: 0,
                    key: String::new(),
                    text,
                })
                .await?;
        }
        InputCommand::ShutdownVm => {
            client
                .set_vm_state(VmRunState {
                    state: RunState::Shutdown as i32,
                })
                .await?;
        }
        InputCommand::StopStream => {}
    }
    Ok(())
}

fn set_status(shared: &GrpcSharedState, status: StreamStatus, egui_ctx: &egui::Context) {
    if let Ok(mut guard) = shared.status.lock() {
        *guard = status;
    }
    egui_ctx.request_repaint();
}

/// Maps a screen pointer position inside `rect` to physical Android display coordinates.
pub fn map_pointer_to_device(
    pos: egui::Pos2,
    rect: egui::Rect,
    dev_w: u32,
    dev_h: u32,
) -> (i32, i32) {
    let w = rect.width().max(1.0);
    let h = rect.height().max(1.0);
    let nx = ((pos.x - rect.left()) / w).clamp(0.0, 1.0);
    let ny = ((pos.y - rect.top()) / h).clamp(0.0, 1.0);
    let max_x = dev_w.saturating_sub(1) as f32;
    let max_y = dev_h.saturating_sub(1) as f32;
    ((nx * max_x).round() as i32, (ny * max_y).round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_map_pointer_to_device() {
        let rect = egui::Rect::from_min_size(egui::pos2(100.0, 50.0), egui::vec2(300.0, 600.0));
        assert_eq!(
            map_pointer_to_device(egui::pos2(100.0, 50.0), rect, 1080, 2400),
            (0, 0)
        );
        assert_eq!(
            map_pointer_to_device(egui::pos2(400.0, 650.0), rect, 1080, 2400),
            (1079, 2399)
        );
        assert_eq!(
            map_pointer_to_device(egui::pos2(250.0, 350.0), rect, 1080, 2400),
            (540, 1200)
        );
        // Out-of-bounds clamped
        assert_eq!(
            map_pointer_to_device(egui::pos2(50.0, 999.0), rect, 1080, 2400),
            (0, 2399)
        );
    }

    #[tokio::test]
    #[ignore]
    async fn live_e2e_grpc_and_snapshot_test() {
        let scratch_dir = std::path::PathBuf::from(
            r"C:\Users\15284\.gemini\antigravity\brain\3ecbc204-d925-433a-b1f9-f20fa9ae6206\scratch",
        );
        std::fs::create_dir_all(&scratch_dir).expect("create scratch dir");

        let sdk = crate::sdk::SdkEnv::detect();
        let avds = sdk.scan_avds();
        let avd = avds
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("medium_phone"))
            .expect("medium_phone AVD not found");
        let running = avd
            .running
            .as_ref()
            .expect("medium_phone is not running; start it headless first");
        let grpc_port = running
            .grpc_port
            .expect("running emulator has no grpc.port in pid_*.ini");
        let serial = running
            .adb_serial()
            .expect("running emulator has no serial_port");

        println!(
            "[E2E] Discovered medium_phone: pid={}, serial={}, grpc_port={}, has_token={}",
            running.pid,
            serial,
            grpc_port,
            running.grpc_token.is_some()
        );

        let auth_header = running.grpc_token.as_ref().and_then(|t| {
            let val = format!("Bearer {t}");
            MetadataValue::try_from(val).ok()
        });
        let uri = format!("http://127.0.0.1:{grpc_port}");
        let channel = Endpoint::from_shared(uri)
            .expect("valid uri")
            .connect_timeout(Duration::from_secs(5))
            .tcp_nodelay(true)
            .connect()
            .await
            .expect("connect to emulator gRPC");

        let interceptor = BearerAuthInterceptor { token: auth_header };
        let mut screen_client =
            EmulatorControllerClient::with_interceptor(channel.clone(), interceptor.clone())
                .max_decoding_message_size(32 * 1024 * 1024);
        let mut input_client = EmulatorControllerClient::with_interceptor(channel, interceptor)
            .max_decoding_message_size(16 * 1024 * 1024);

        let format = ImageFormat {
            format: ImgFormat::Rgba8888 as i32,
            rotation: None,
            width: 540,
            height: 1200,
            display: 0,
        };

        // Wake up / return to home screen first so UI is visible and deterministic
        let _ = handle_input_command(
            &mut input_client,
            InputCommand::KeyPress {
                key: "GoHome".to_string(),
            },
        )
        .await;
        tokio::time::sleep(Duration::from_millis(600)).await;

        let t0 = Instant::now();
        let mut stream = screen_client
            .stream_screenshot(format)
            .await
            .expect("stream_screenshot RPC failed")
            .into_inner();

        let mut last_img: Option<(usize, usize, Vec<u8>, u32)> = None;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(8);
        let mut count = 0usize;
        while count < 5 {
            match tokio::time::timeout_at(deadline, stream.message()).await {
                Ok(Ok(Some(img))) => {
                    let (w, h) = img
                        .format
                        .as_ref()
                        .map(|f| (f.width as usize, f.height as usize))
                        .unwrap_or((540, 1200));
                    let expected = w.saturating_mul(h).saturating_mul(4);
                    assert!(w > 0 && h > 0, "invalid frame dimensions {w}x{h}");
                    assert_eq!(
                        img.image.len(),
                        expected,
                        "RGBA buffer size mismatch: got {}, expected {}",
                        img.image.len(),
                        expected
                    );
                    let non_zero = img.image.iter().any(|&b| b != 0);
                    let non_black_rgb = img
                        .image
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0);
                    println!(
                        "[E2E] frame #{count}: {}x{}, seq={}, bytes={}, non_zero={non_zero}, non_black={non_black_rgb}, elapsed={:.0}ms",
                        w,
                        h,
                        img.seq,
                        img.image.len(),
                        t0.elapsed().as_secs_f64() * 1000.0
                    );
                    last_img = Some((w, h, img.image, img.seq));
                    count += 1;
                }
                Ok(Ok(None)) => panic!("stream ended unexpectedly"),
                Ok(Err(e)) => panic!("stream error: {e}"),
                Err(_) => {
                    println!("[E2E] stream read timeout after {count} frames (expected if screen is static)");
                    break;
                }
            }
        }

        let (w1, h1, rgba1, seq1) = last_img.expect("did not receive any screenshot frame");
        assert!(
            rgba1
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[0] > 0 || px[1] > 0 || px[2] > 0),
            "received frame is completely black"
        );
        let frame1_path = scratch_dir.join("grpc_frame_1.png");
        image::RgbaImage::from_raw(w1 as u32, h1 as u32, rgba1.clone())
            .expect("build frame1 image")
            .save_with_format(&frame1_path, image::ImageFormat::Png)
            .expect("save grpc_frame_1.png");
        println!(
            "[E2E] Saved {} (seq={seq1}, {w1}x{h1})",
            frame1_path.display()
        );

        // Input forwarding: GoHome + swipe up to open app drawer
        handle_input_command(
            &mut input_client,
            InputCommand::KeyPress {
                key: "GoHome".to_string(),
            },
        )
        .await
        .expect("send GoHome failed");
        tokio::time::sleep(Duration::from_millis(500)).await;

        let dev_x = (avd.width / 2) as i32;
        let y_start = ((avd.height as f32) * 0.83).round() as i32;
        let y_end = ((avd.height as f32) * 0.33).round() as i32;
        println!("[E2E] Swiping up: ({dev_x}, {y_start}) -> ({dev_x}, {y_end})");

        handle_input_command(
            &mut input_client,
            InputCommand::TouchDown {
                x: dev_x,
                y: y_start,
            },
        )
        .await
        .expect("TouchDown failed");
        let steps = 8;
        for i in 1..=steps {
            tokio::time::sleep(Duration::from_millis(50)).await;
            let t = i as f32 / steps as f32;
            let y = (y_start as f32 + (y_end - y_start) as f32 * t).round() as i32;
            handle_input_command(&mut input_client, InputCommand::TouchMove { x: dev_x, y })
                .await
                .expect("TouchMove failed");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
        handle_input_command(
            &mut input_client,
            InputCommand::TouchUp { x: dev_x, y: y_end },
        )
        .await
        .expect("TouchUp failed");

        tokio::time::sleep(Duration::from_millis(800)).await;

        // Read updated frame via get_screenshot to avoid stale static stream waits
        let after_img = screen_client
            .get_screenshot(format)
            .await
            .expect("get_screenshot after swipe failed")
            .into_inner();
        let (w2, h2) = after_img
            .format
            .as_ref()
            .map(|f| (f.width as usize, f.height as usize))
            .unwrap_or((540, 1200));
        let frame2_path = scratch_dir.join("grpc_frame_2_after_swipe.png");
        image::RgbaImage::from_raw(w2 as u32, h2 as u32, after_img.image.clone())
            .expect("build frame2 image")
            .save_with_format(&frame2_path, image::ImageFormat::Png)
            .expect("save grpc_frame_2_after_swipe.png");

        let diff_bytes = rgba1
            .iter()
            .zip(after_img.image.iter())
            .filter(|(a, b)| a != b)
            .count();
        println!(
            "[E2E] Saved {} ({w2}x{h2}), diff_bytes_vs_frame1={diff_bytes}",
            frame2_path.display()
        );

        // Return to home screen
        let _ = handle_input_command(
            &mut input_client,
            InputCommand::KeyPress {
                key: "GoHome".to_string(),
            },
        )
        .await;

        // Snapshot round-trip
        let snap_name = "e2e_test_snap";
        let save_msg =
            crate::snapshot::save_snapshot(&sdk, &serial, snap_name).expect("save_snapshot failed");
        println!("[E2E] save_snapshot: {save_msg}");
        let snaps_after_save = crate::snapshot::list_snapshots(&avd.avd_dir);
        assert!(
            snaps_after_save.iter().any(|s| s.name == snap_name),
            "snapshot {snap_name} not listed after save"
        );
        let del_msg = crate::snapshot::delete_snapshot(&sdk, &serial, snap_name)
            .expect("delete_snapshot failed");
        println!("[E2E] delete_snapshot: {del_msg}");
        let snaps_after_del = crate::snapshot::list_snapshots(&avd.avd_dir);
        assert!(
            !snaps_after_del.iter().any(|s| s.name == snap_name),
            "snapshot {snap_name} still listed after delete"
        );
        println!("[E2E] Snapshot round-trip passed.");
    }
}
