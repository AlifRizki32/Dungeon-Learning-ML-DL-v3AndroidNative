//! Loop aplikasi: winit + wgpu + egui (SDD Bagian 4–5).
//!
//! Pola integrasi mengikuti praktik resmi `egui-wgpu` + `egui-winit` (winit 0.30,
//! egui 0.37, wgpu 30) yang dioptimalkan untuk Android kelas ringan ("enteng"):
//! - `android_main` memanggil `run_android(app)` yang segera mendaftarkan
//!   `AndroidApp` ke `android_bridge` sebelum `App::new()` memuat save lokal.
//! - Window & surface `wgpu` dibuat saat `Resumed` dan dibuang saat `Suspended`
//!   (di Android, surface tidak valid saat activity dijeda); `device`, `queue`,
//!   dan `egui_wgpu::Renderer` dipertahankan agar atlas font tetap utuh dan
//!   resume berlangsung instan (di-reset penuh hanya jika `device_lost`).
//! - Swapchain surface HANYA dikonfigurasi saat belum terkonfigurasi, saat ukuran
//!   window berubah, setelah `Resumed`, atau setelah `Outdated`/`Lost` — TIDAK
//!   pernah setiap frame.
//! - Adapter & device `wgpu` memakai `PowerPreference::LowPower`,
//!   `MemoryHints::MemoryUsage`, dan limit `downlevel_webgl2_defaults()` dengan
//!   resolusi adapter supaya hemat baterai/RAM serta aman di GPU Vulkan mobile
//!   kelas bawah maupun fallback OpenGL ES 3.0.
//! - Repaint dijadwalkan aman dengan `checked_add` dan batas tidur maksimum;
//!   saat diam (`Duration::MAX` dari egui dan tanpa persistensi tertunda), loop
//!   tidur penuh di `ControlFlow::Wait` (0% CPU/GPU) dan bangun seketika lewat
//!   sentuhan, timer debounced persist, atau wake callback dari `android_bridge`.
//! - Nol `unwrap()` dan nol `expect()` di seluruh berkas ini.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

use egui::{Context, ViewportId};
use winit::{
    application::ApplicationHandler,
    event::{StartCause, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowAttributes, WindowId},
};

use crate::app::App;

/// Event internal untuk membangunkan loop winit dari thread lain
/// (mis. permintaan repaint egui, tombol Back, atau hasil SAF/Dungeon 3D dari JNI).
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
enum AppEvent {
    Repaint,
}

/// Jadwal repaint berikutnya untuk mengontrol `ControlFlow` winit tanpa
/// overflow `Instant` dan tanpa polling sia-sia saat layar diam.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RepaintSchedule {
    /// Gambar ulang secepatnya pada iterasi berikutnya (`ControlFlow::Poll`).
    Immediate,
    /// Tidur hingga tenggat waktu tertentu (`ControlFlow::WaitUntil`).
    WaitUntil(Instant),
    /// Layar diam total: tidur tanpa batas di 0% CPU sampai ada input/event (`ControlFlow::Wait`).
    Idle,
}

/// Hasil eksekusi render satu frame terhadap swapchain `wgpu`.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameOutcome {
    Presented,
    Skipped,
    Outdated,
    Lost,
    Validation,
}

/// Batas delay maksimum untuk `ControlFlow::WaitUntil`.
/// Nilai di atas batas ini (termasuk `Duration::MAX` dari egui saat diam)
/// langsung dikonversi ke `ControlFlow::Wait` (0% CPU, bebas overflow `Instant`).
#[allow(dead_code)]
const MAX_WAIT_UNTIL_DELAY: Duration = Duration::from_secs(3600);

/// Jeda percobaan ulang `request_adapter` saat GPU sementara gagal (hindari spam CPU/log).
#[allow(dead_code)]
const ADAPTER_RETRY_COOLDOWN: Duration = Duration::from_secs(2);

/// Jumlah kegagalan `CurrentSurfaceTexture::Lost` berturut-turut sebelum
/// device + renderer dianggap rusak dan dibangun ulang penuh.
#[allow(dead_code)]
const MAX_CONSECUTIVE_SURFACE_LOST: u32 = 2;

/// Guard RAII yang memastikan `queue.submit([])` tetap dipanggil apabila frame
/// batal dipresentasikan (mis. `Timeout`/`Occluded`/`Outdated`/`Lost`) setelah
/// `renderer.update_texture()` menulis ke staging buffer `wgpu`.
#[allow(dead_code)]
struct QueueSubmitGuard<'q> {
    queue: &'q wgpu::Queue,
    submitted: bool,
}

#[allow(dead_code)]
impl<'q> QueueSubmitGuard<'q> {
    fn new(queue: &'q wgpu::Queue) -> Self {
        Self {
            queue,
            submitted: false,
        }
    }

    fn mark_submitted(&mut self) {
        self.submitted = true;
    }
}

impl Drop for QueueSubmitGuard<'_> {
    fn drop(&mut self) {
        if !self.submitted {
            self.queue.submit([]);
        }
    }
}

/// Warna latar abyss v2 (`#0d0a1a`), disesuaikan untuk format surface linear/sRGB.
#[allow(dead_code)]
fn clear_color_for_format(format: wgpu::TextureFormat) -> wgpu::Color {
    let r = 0x0d as f64 / 255.0;
    let g = 0x0a as f64 / 255.0;
    let b = 0x1a as f64 / 255.0;
    if format.is_srgb() {
        wgpu::Color {
            r: srgb_to_linear(r),
            g: srgb_to_linear(g),
            b: srgb_to_linear(b),
            a: 1.0,
        }
    } else {
        wgpu::Color { r, g, b, a: 1.0 }
    }
}

#[allow(dead_code)]
fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Pilih format surface terbaik untuk `egui-wgpu`:
/// prioritaskan `Rgba8Unorm`/`Bgra8Unorm` (ruang gamma pilihan egui, hemat shader),
/// lalu fallback bersih ke `Rgba8UnormSrgb`/`Bgra8UnormSrgb`, lalu format pertama
/// yang tersedia, dan terakhir `Rgba8Unorm` jika daftar kosong.
#[allow(dead_code)]
fn select_surface_format(formats: &[wgpu::TextureFormat]) -> wgpu::TextureFormat {
    formats
        .iter()
        .copied()
        .find(|f| {
            matches!(
                f,
                wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Bgra8Unorm
            )
        })
        .or_else(|| {
            formats.iter().copied().find(|f| {
                matches!(
                    f,
                    wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
                )
            })
        })
        .or_else(|| formats.first().copied())
        .unwrap_or_else(|| {
            log::warn!(
                "surface.get_capabilities mengembalikan formats kosong; fallback ke Rgba8Unorm"
            );
            wgpu::TextureFormat::Rgba8Unorm
        })
}

/// Pilih present mode hemat baterai tanpa tearing (`Fifo` bila tersedia,
/// selainnya `AutoVsync` yang didukung di semua backend wgpu 30).
#[allow(dead_code)]
fn select_present_mode(present_modes: &[wgpu::PresentMode]) -> wgpu::PresentMode {
    if present_modes.contains(&wgpu::PresentMode::Fifo) {
        wgpu::PresentMode::Fifo
    } else {
        wgpu::PresentMode::AutoVsync
    }
}

/// Gabungkan delay repaint egui dengan delay flush persistensi debounced
/// (ambil yang paling cepat agar penyimpanan tidak tertunda saat pengguna berhenti menyentuh layar).
#[allow(dead_code)]
fn combine_repaint_delays(egui_delay: Duration, persist_delay: Option<Duration>) -> Duration {
    match persist_delay {
        Some(persist) => egui_delay.min(persist),
        None => egui_delay,
    }
}

/// Hitung jadwal repaint berikutnya secara aman (anti-overflow `Instant::now() + Duration::MAX`).
#[allow(dead_code)]
fn compute_repaint_schedule(now: Instant, delay: Duration) -> RepaintSchedule {
    if delay.is_zero() {
        RepaintSchedule::Immediate
    } else if delay > MAX_WAIT_UNTIL_DELAY {
        RepaintSchedule::Idle
    } else {
        match now.checked_add(delay) {
            Some(at) => RepaintSchedule::WaitUntil(at),
            None => RepaintSchedule::Idle,
        }
    }
}

/// Konversi inset piksel fisik dari Android (`WindowInsets`) ke satuan logis dp (`px / scale`).
#[allow(dead_code)]
fn px_to_dp(px: i32, scale_factor: f64) -> f32 {
    let clamped_px = px.max(0) as f32;
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        (scale_factor as f32).max(0.5)
    } else {
        1.0
    };
    clamped_px / scale
}

/// Dorong pasangan event tekan + lepas (`pressed: true`, lalu `pressed: false`)
/// untuk tombol IME sintetis seperti `Key::Backspace` dan `Key::Enter`.
#[allow(dead_code)]
fn push_key_press_and_release(events: &mut Vec<egui::Event>, key: egui::Key) {
    events.push(egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    events.push(egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: false,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
}

/// Pisahkan event Android inbound: suntikkan event IME (`ImeText`, `ImeBackspace`,
/// `ImeEnter`) langsung ke `raw_input.events` milik egui, lalu kembalikan sisa event
/// aplikasi (SAF / Dungeon 3D) dalam urutan FIFO untuk `App::handle_android_events`.
#[allow(dead_code)]
fn partition_android_events(
    android_events: Vec<crate::android_bridge::AndroidEvent>,
    egui_events: &mut Vec<egui::Event>,
) -> Vec<crate::android_bridge::AndroidEvent> {
    let mut remaining = Vec::new();
    for event in android_events {
        match event {
            crate::android_bridge::AndroidEvent::ImeText(text) => {
                if !text.is_empty() {
                    egui_events.push(egui::Event::Text(text));
                }
            }
            crate::android_bridge::AndroidEvent::ImeBackspace => {
                push_key_press_and_release(egui_events, egui::Key::Backspace);
            }
            crate::android_bridge::AndroidEvent::ImeEnter => {
                push_key_press_and_release(egui_events, egui::Key::Enter);
            }
            other => remaining.push(other),
        }
    }
    remaining
}

/// Titik masuk Android: dipanggil dari `android_main` di `lib.rs`.
///
/// Tidak ada `expect()`/`unwrap()` di jalur ini. Kegagalan membuat event loop
/// dicatat ke logcat lalu kembali aman (bukan panic melewati batas FFI).
#[cfg(target_os = "android")]
pub fn run_android(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;

    // Daftarkan handle `AndroidApp` ke bridge JNI paling awal sebelum `App::new()`
    // membaca `internal_data_dir()` untuk memuat berkas simpanan lokal.
    crate::android_bridge::init_android(app.clone());

    log::info!("membuat event loop winit…");
    let event_loop = match EventLoop::<AppEvent>::with_user_event()
        .with_android_app(app)
        .build()
    {
        Ok(el) => el,
        Err(e) => {
            log::error!(
                "FATAL: gagal membuat event loop winit: {e:?}; aplikasi berhenti bersih"
            );
            return;
        }
    };
    log::info!("event loop winit dibuat; membuat Engine…");
    let mut engine = Engine::new(&event_loop);
    log::info!("Engine dibuat; masuk run_app");
    if let Err(e) = event_loop.run_app(&mut engine) {
        log::error!("run_app berhenti dengan error: {e:?}");
    }
    crate::android_bridge::clear_wake_callback();
    log::info!("run_app selesai");
}

/// State loop + grafis + jembatan lifecycle Android.
/// Dibuat sekali per proses; window/surface dibuat ulang tiap `Resumed` dan
/// dibuang bersih saat `Suspended`.
#[allow(dead_code)]
pub struct Engine {
    egui_ctx: Context,
    egui_state: Option<egui_winit::State>,
    window: Option<Arc<Window>>,
    instance: Option<wgpu::Instance>,
    adapter: Option<wgpu::Adapter>,
    device: Option<wgpu::Device>,
    queue: Option<wgpu::Queue>,
    surface: Option<wgpu::Surface<'static>>,
    surface_format: wgpu::TextureFormat,
    present_mode: wgpu::PresentMode,
    /// Status konfigurasi swapchain agar `surface.configure` TIDAK dipanggil tiap frame.
    surface_configured: bool,
    /// Dimensi fisik terakhir `(width, height)` yang dikonfigurasi pada swapchain.
    configured_size: (u32, u32),
    renderer: Option<egui_wgpu::Renderer>,
    app: App,
    proxy: EventLoopProxy<AppEvent>,
    /// Jadwal repaint aman (`Immediate` / `WaitUntil` / `Idle`).
    repaint_schedule: RepaintSchedule,
    /// Status tampilan soft keyboard Android terakhir yang diminta via `android_bridge`.
    ime_visible: bool,
    destroyed: bool,
    /// Flag dari `device.set_device_lost_callback` bila GPU driver mereset konteks.
    device_lost: Arc<AtomicBool>,
    /// Penghitung `CurrentSurfaceTexture::Lost` berturut-turut.
    consecutive_surface_lost: u32,
    /// Error grafis terakhir — dicatat dan ditampilkan via toast jika grafis pulih.
    graphics_error: Option<String>,
    /// Cooldown percobaan `request_adapter` agar tidak membanjiri log/CPU.
    last_adapter_attempt: Option<Instant>,
    /// Frame pertama sudah berhasil dipresentasikan (log milestone startup).
    first_frame_done: bool,
    /// Pesan "grafis belum siap" sudah dicatat sekali (hindari spam logcat).
    logged_no_graphics: bool,
}

#[allow(dead_code)]
impl Engine {
    fn new(event_loop: &EventLoop<AppEvent>) -> Self {
        let proxy = event_loop.create_proxy();
        let egui_ctx = Context::default();

        // Bangunkan event loop winit begitu egui meminta repaint (animasi, timer, dsb.).
        let egui_wake_proxy = proxy.clone();
        egui_ctx.set_request_repaint_callback(move |_| {
            let _ = egui_wake_proxy.send_event(AppEvent::Repaint);
        });

        // Bangunkan event loop winit saat Java mengirim Back / SAF / Dungeon 3D / IME / insets
        // sementara engine sedang tidur di `ControlFlow::Wait`.
        let bridge_wake_proxy = proxy.clone();
        crate::android_bridge::set_wake_callback(move || {
            let _ = bridge_wake_proxy.send_event(AppEvent::Repaint);
        });

        let app = App::new();
        crate::ui::theme::install_theme_with_font(&egui_ctx, app.reading_font);
        crate::android_bridge::set_can_handle_back(app.can_handle_back());

        log::info!("Engine::new: tema dipasang, bridge wake terdaftar, App dibuat");
        Self {
            egui_ctx,
            egui_state: None,
            window: None,
            instance: None,
            adapter: None,
            device: None,
            queue: None,
            surface: None,
            surface_format: wgpu::TextureFormat::Rgba8Unorm,
            present_mode: wgpu::PresentMode::Fifo,
            surface_configured: false,
            configured_size: (0, 0),
            renderer: None,
            app,
            proxy,
            repaint_schedule: RepaintSchedule::Idle,
            ime_visible: false,
            destroyed: false,
            device_lost: Arc::new(AtomicBool::new(false)),
            consecutive_surface_lost: 0,
            graphics_error: None,
            last_adapter_attempt: None,
            first_frame_done: false,
            logged_no_graphics: false,
        }
    }

    /// Sinkronkan inset safe-area Android (status bar, notch, gesture bar, dan IME)
    /// dari cache atomik bebas-kunci ke dp logis lalu teruskan ke `App` (tanpa JNI per frame).
    fn sync_safe_insets(&mut self, window: &Window) {
        let [top_px, bottom_px, _left_px, _right_px] = crate::android_bridge::get_safe_insets_px();
        let scale = window.scale_factor();
        let top_dp = px_to_dp(top_px, scale);
        let bottom_dp = px_to_dp(bottom_px, scale);
        self.app.set_safe_insets(top_dp, bottom_dp);
    }

    /// Sembunyikan soft keyboard Android bila saat ini tercatat aktif.
    fn hide_soft_keyboard_if_visible(&mut self) {
        if self.ime_visible {
            self.ime_visible = false;
            crate::android_bridge::hide_soft_input();
        }
    }

    /// Sinkronkan visibilitas soft keyboard Android berdasarkan fokus teks egui.
    fn sync_soft_keyboard(&mut self, wants_kb: bool) {
        if wants_kb != self.ime_visible {
            self.ime_visible = wants_kb;
            if wants_kb {
                crate::android_bridge::show_soft_input();
            } else {
                crate::android_bridge::hide_soft_input();
            }
        }
    }

    /// Paksa egui mengunggah ulang atlas font ke `egui_wgpu::Renderer` yang baru dibuat.
    fn force_font_atlas_reupload(&self) {
        // egui 0.37 melewati upload font jika FontDefinitions sama persis;
        // kosongkan dulu lalu pasang ulang agar atlas font diunggah ke Renderer baru.
        self.egui_ctx.set_fonts(egui::FontDefinitions::empty());
        crate::ui::theme::install_theme_with_font(&self.egui_ctx, self.app.reading_font);
    }

    /// Lepas adapter + device + queue + renderer saat terjadi `device_lost` sesungguhnya
    /// dan paksa egui mengunggah ulang atlas font ke renderer baru.
    fn reset_device_and_renderer(&mut self) {
        log::warn!("mereset device + renderer wgpu untuk pemulihan GPU penuh");
        self.surface = None;
        self.surface_configured = false;
        self.configured_size = (0, 0);
        self.renderer = None;
        self.queue = None;
        self.device = None;
        self.adapter = None;
        self.consecutive_surface_lost = 0;
        self.last_adapter_attempt = None;
        self.force_font_atlas_reupload();
    }

    /// Pastikan window, instance, surface, device, queue, dan renderer tersedia.
    /// TIDAK pernah memanggil `surface.configure` secara tak bersyarat — konfigurasi
    /// swapchain hanya dijalankan lewat [`Self::configure_surface_if_needed`].
    fn ensure_graphics(&mut self, event_loop: &ActiveEventLoop) {
        if self.device_lost.swap(false, Ordering::AcqRel) {
            self.reset_device_and_renderer();
        }

        if self.window.is_none() {
            match event_loop
                .create_window(WindowAttributes::default().with_title("Dungeon Learning"))
            {
                Ok(window) => {
                    log::info!(
                        "window dibuat: {:?} (scale={:.2})",
                        window.inner_size(),
                        window.scale_factor()
                    );
                    self.window = Some(Arc::new(window));
                }
                Err(e) => {
                    log::error!("gagal membuat window winit: {e:?}; coba lagi nanti");
                    return;
                }
            }
        }
        let Some(window) = self.window.clone() else {
            return;
        };

        if self.instance.is_none() {
            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
            desc.backends = wgpu::Backends::all();
            self.instance = Some(wgpu::Instance::new(desc));
            log::info!("wgpu Instance dibuat (backends=all: Vulkan + GLES)");
        }
        let Some(instance) = self.instance.as_ref() else {
            return;
        };

        let mut surface_recreated = false;
        if self.surface.is_none() {
            match instance.create_surface(Arc::clone(&window)) {
                Ok(surface) => {
                    log::info!("surface wgpu dibuat");
                    self.surface = Some(surface);
                    self.surface_configured = false;
                    self.configured_size = (0, 0);
                    surface_recreated = true;
                }
                Err(e) => {
                    log::warn!("create_surface gagal ({e:?}); coba lagi nanti");
                    return;
                }
            }
            let max_texture_side = self
                .device
                .as_ref()
                .map(|d| d.limits().max_texture_dimension_2d as usize);
            self.egui_state = Some(egui_winit::State::new(
                self.egui_ctx.clone(),
                ViewportId::ROOT,
                &window,
                Some(window.scale_factor() as f32),
                None,
                max_texture_side,
            ));
        }
        let Some(surface) = self.surface.as_ref() else {
            return;
        };

        if self.device.is_none() {
            let now = Instant::now();
            if let Some(last) = self.last_adapter_attempt {
                if now.duration_since(last) < ADAPTER_RETRY_COOLDOWN {
                    return;
                }
            }
            self.last_adapter_attempt = Some(now);

            // Prioritaskan GPU hemat daya (`LowPower`) untuk menjaga suhu & baterai HP.
            let adapter = match pollster::block_on(instance.request_adapter(
                &wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::LowPower,
                    compatible_surface: Some(surface),
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                },
            )) {
                Ok(a) => a,
                Err(first_err) => {
                    log::warn!(
                        "request_adapter LowPower gagal ({first_err:?}); mencoba fallback adapter…"
                    );
                    match pollster::block_on(instance.request_adapter(
                        &wgpu::RequestAdapterOptions {
                            power_preference: wgpu::PowerPreference::None,
                            compatible_surface: Some(surface),
                            force_fallback_adapter: true,
                            apply_limit_buckets: false,
                        },
                    )) {
                        Ok(a) => a,
                        Err(fallback_err) => {
                            let msg = format!(
                                "tidak ada adapter wgpu yang cocok: {first_err:?} (fallback: {fallback_err:?})"
                            );
                            log::error!(
                                "{msg} (HP mungkin tanpa Vulkan & GLES cocok — lihat logcat)"
                            );
                            self.graphics_error = Some(msg);
                            return;
                        }
                    }
                }
            };

            let info = adapter.get_info();
            log::info!(
                "adapter ketemu: '{}' (backend {:?}, tipe {:?})",
                info.name,
                info.backend,
                info.device_type
            );

            let caps = surface.get_capabilities(&adapter);
            self.surface_format = select_surface_format(&caps.formats);
            self.present_mode = select_present_mode(&caps.present_modes);
            log::info!(
                "format surface: {:?}, present_mode: {:?}",
                self.surface_format,
                self.present_mode
            );

            // Limit downlevel WebGL2/GLES3 + resolusi aktual adapter agar kompatibel
            // dengan Adreno/Mali kelas bawah dan fallback OpenGL ES 3.0.
            let required_limits =
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
            let (device, queue) = match pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("dungeon-device"),
                    required_features: wgpu::Features::empty(),
                    required_limits,
                    memory_hints: wgpu::MemoryHints::MemoryUsage,
                    ..Default::default()
                },
            )) {
                Ok(pair) => pair,
                Err(e) => {
                    let msg = format!("gagal membuat device wgpu: {e:?}");
                    log::error!("{msg}");
                    self.graphics_error = Some(msg);
                    return;
                }
            };

            // Tangkap error tak terduga & device_lost secara aman (tanpa abort/panic).
            device.on_uncaptured_error(Arc::new(|err| {
                log::error!("wgpu uncaptured error: {err}");
            }));
            let lost_flag = Arc::clone(&self.device_lost);
            let lost_proxy = self.proxy.clone();
            device.set_device_lost_callback(move |reason, message| {
                if !matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                    log::error!("wgpu device hilang ({reason:?}): {message}");
                    lost_flag.store(true, Ordering::Release);
                    let _ = lost_proxy.send_event(AppEvent::Repaint);
                }
            });

            let max_tex_2d = device.limits().max_texture_dimension_2d as usize;
            if let Some(egui_state) = self.egui_state.as_mut() {
                egui_state.set_max_texture_side(max_tex_2d);
            }
            log::info!("device + queue wgpu dibuat (max_texture_2d={max_tex_2d})");

            self.renderer = Some(egui_wgpu::Renderer::new(
                &device,
                self.surface_format,
                egui_wgpu::RendererOptions::default(),
            ));
            self.adapter = Some(adapter);
            self.device = Some(device);
            self.queue = Some(queue);
            self.surface_configured = false;
            self.configured_size = (0, 0);

            if let Some(prev) = self.graphics_error.take() {
                log::info!("grafis pulih setelah error sebelumnya: {prev}");
                self.app.toast = Some(format!("Grafis sempat gagal lalu pulih: {prev}"));
            }
        } else if surface_recreated {
            // Pemulihan format GPU saat resume / surface baru (#60 #14):
            // verifikasi kapabilitas surface baru terhadap adapter dan bangun ulang
            // `egui_wgpu::Renderer` + unggah ulang atlas font bila format berubah.
            if let (Some(adapter), Some(device)) = (self.adapter.as_ref(), self.device.as_ref()) {
                let caps = surface.get_capabilities(adapter);
                if !caps.present_modes.is_empty() {
                    self.present_mode = select_present_mode(&caps.present_modes);
                }
                if !caps.formats.is_empty() {
                    let new_format = select_surface_format(&caps.formats);
                    if new_format != self.surface_format || self.renderer.is_none() {
                        log::warn!(
                            "format surface berubah saat resume ({:?} -> {:?}); membangun ulang egui_wgpu::Renderer",
                            self.surface_format,
                            new_format
                        );
                        self.surface_format = new_format;
                        self.renderer = Some(egui_wgpu::Renderer::new(
                            device,
                            self.surface_format,
                            egui_wgpu::RendererOptions::default(),
                        ));
                        self.surface_configured = false;
                        self.configured_size = (0, 0);
                        self.force_font_atlas_reupload();
                    }
                }
            }
        }
    }

    /// Konfigurasi swapchain surface HANYA bila diperlukan:
    /// - `!self.surface_configured`, ATAU
    /// - dimensi fisik window berubah dari `self.configured_size`, ATAU
    /// - `force == true` (setelah `CurrentSurfaceTexture::Outdated`).
    ///
    /// Mengembalikan `true` jika surface siap dirender dengan ukuran > 0×0.
    fn configure_surface_if_needed(&mut self, force: bool) -> bool {
        let (Some(window), Some(surface), Some(device)) = (
            self.window.as_ref(),
            self.surface.as_ref(),
            self.device.as_ref(),
        ) else {
            return false;
        };

        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            self.surface_configured = false;
            self.configured_size = (0, 0);
            return false;
        }

        let dims = (size.width, size.height);
        if !force && self.surface_configured && self.configured_size == dims {
            return true;
        }

        log::info!(
            "konfigurasi surface wgpu: {}x{} (format {:?}, present_mode {:?}, force={})",
            size.width,
            size.height,
            self.surface_format,
            self.present_mode,
            force
        );
        surface.configure(
            device,
            &wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: self.surface_format,
                color_space: wgpu::SurfaceColorSpace::Auto,
                width: size.width,
                height: size.height,
                present_mode: self.present_mode,
                alpha_mode: wgpu::CompositeAlphaMode::Auto,
                view_formats: vec![],
                desired_maximum_frame_latency: 2,
            },
        );
        self.surface_configured = true;
        self.configured_size = dims;
        true
    }

    /// Terapkan jadwal repaint ke `self.repaint_schedule` dan `event_loop`.
    fn apply_repaint_schedule(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        egui_delay: Duration,
    ) {
        let effective_delay = combine_repaint_delays(egui_delay, self.app.next_persist_delay());
        let schedule = compute_repaint_schedule(Instant::now(), effective_delay);
        self.repaint_schedule = schedule;
        match schedule {
            RepaintSchedule::Immediate => {
                window.request_redraw();
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            RepaintSchedule::WaitUntil(at) => {
                event_loop.set_control_flow(ControlFlow::WaitUntil(at));
            }
            RepaintSchedule::Idle => {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
        }
    }

    /// Render satu frame egui + wgpu. Dipanggil dari `WindowEvent::RedrawRequested`.
    fn paint(&mut self, event_loop: &ActiveEventLoop) {
        self.ensure_graphics(event_loop);

        let surface_ready = self.configure_surface_if_needed(false);
        if !surface_ready
            || self.window.is_none()
            || self.device.is_none()
            || self.queue.is_none()
            || self.surface.is_none()
            || self.renderer.is_none()
            || self.egui_state.is_none()
        {
            if self.device.is_none() {
                if !self.logged_no_graphics {
                    self.logged_no_graphics = true;
                    log::warn!(
                        "paint dilewati: grafis belum siap (error: {:?})",
                        self.graphics_error
                    );
                }
                // Coba ulang setelah cooldown tanpa memutar CPU di ControlFlow::Poll.
                let retry_schedule =
                    compute_repaint_schedule(Instant::now(), ADAPTER_RETRY_COOLDOWN);
                self.repaint_schedule = retry_schedule;
                match retry_schedule {
                    RepaintSchedule::WaitUntil(at) => {
                        event_loop.set_control_flow(ControlFlow::WaitUntil(at));
                    }
                    _ => {
                        event_loop.set_control_flow(ControlFlow::Wait);
                    }
                }
            } else {
                // Window sementara berukuran 0×0: tidur sampai event `Resized` tiba.
                self.repaint_schedule = RepaintSchedule::Idle;
                event_loop.set_control_flow(ControlFlow::Wait);
            }
            return;
        }
        self.logged_no_graphics = false;

        let Some(window) = self.window.clone() else {
            return;
        };

        // 1. Perbarui safe-area insets (status bar / notch / gesture bar / IME) bebas-kunci.
        self.sync_safe_insets(&window);

        // 2. Ambil input egui lalu kuras event inbound Android:
        //    event IME (`ImeText`, `ImeBackspace`, `ImeEnter`) disuntikkan ke `raw_input.events`,
        //    sedangkan SAF import/export & Dungeon 3D floor select diteruskan ke `App`.
        let mut raw_input = match self.egui_state.as_mut() {
            Some(state) => state.take_egui_input(&window),
            None => return,
        };
        let android_events = crate::android_bridge::drain_events();
        if !android_events.is_empty() {
            let remaining = partition_android_events(android_events, &mut raw_input.events);
            if !remaining.is_empty() {
                self.app.handle_android_events(remaining);
            }
        }
        while crate::android_bridge::take_back_pressed() {
            self.app.handle_back_pressed();
        }

        // 3. Jalankan satu frame egui.
        let mut full_output = self.egui_ctx.run_ui(raw_input, |ui| {
            self.app.show(ui);
        });

        // 4. Sinkronkan status tombol Back & soft keyboard (IME) Android.
        crate::android_bridge::set_can_handle_back(self.app.can_handle_back());

        let wants_kb = self.egui_ctx.egui_wants_keyboard_input()
            || full_output.platform_output.ime.is_some();
        self.sync_soft_keyboard(wants_kb);

        #[cfg(target_os = "android")]
        {
            for command in &full_output.platform_output.commands {
                if let egui::OutputCommand::CopyText(text) = command {
                    let _ = crate::android_bridge::copy_to_clipboard(text);
                }
            }
            // Kosongkan `ime` sebelum diserahkan ke `egui_winit` agar `winit` tidak
            // memanggil `set_ime_allowed` yang bentrok dengan `ImeProxyView` di `MainActivity`.
            full_output.platform_output.ime = None;
        }

        if let Some(egui_state) = self.egui_state.as_mut() {
            egui_state.handle_platform_output(&window, full_output.platform_output);
        }

        let pixels_per_point = full_output.pixels_per_point;
        let clipped = self
            .egui_ctx
            .tessellate(full_output.shapes, pixels_per_point);
        let clear_color = clear_color_for_format(self.surface_format);

        // 5. Unggah tekstur, ambil swapchain frame, gambar, submit, lalu bebaskan tekstur lama.
        let outcome = {
            let (Some(device), Some(queue), Some(surface), Some(renderer)) = (
                self.device.as_ref(),
                self.queue.as_ref(),
                self.surface.as_ref(),
                self.renderer.as_mut(),
            ) else {
                full_output.textures_delta.clear();
                return;
            };

            let mut submit_guard = QueueSubmitGuard::new(queue);

            for (id, deltas) in &full_output.textures_delta.set {
                for delta in deltas {
                    renderer.update_texture(device, queue, *id, delta);
                }
            }

            // Catatan Vulkan Android: `Suboptimal` sering muncul tiap frame pada layar
            // potret yang memakai pre-transform SurfaceFlinger — tetap dipresentasikan
            // tanpa mengkonfigurasi ulang swapchain setiap frame.
            match surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame)
                | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                    let screen_descriptor = egui_wgpu::ScreenDescriptor {
                        size_in_pixels: [frame.texture.width(), frame.texture.height()],
                        pixels_per_point,
                    };
                    let view = frame
                        .texture
                        .create_view(&wgpu::TextureViewDescriptor::default());
                    let mut encoder = device.create_command_encoder(
                        &wgpu::CommandEncoderDescriptor {
                            label: Some("egui"),
                        },
                    );
                    let extra_buffers = renderer.update_buffers(
                        device,
                        queue,
                        &mut encoder,
                        &clipped,
                        &screen_descriptor,
                    );
                    {
                        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("egui"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: &view,
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(clear_color),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        // `forget_lifetime` (wgpu 30): egui-wgpu 0.37 meminta
                        // `RenderPass<'static>`; pass selesai sebelum `encoder.finish()`.
                        renderer.render(&mut pass.forget_lifetime(), &clipped, &screen_descriptor);
                    }
                    queue.submit(
                        extra_buffers
                            .into_iter()
                            .chain(std::iter::once(encoder.finish())),
                    );
                    submit_guard.mark_submitted();

                    // Bebaskan tekstur SETELAH `queue.submit` agar command buffer aktif aman.
                    for id in &full_output.textures_delta.free {
                        renderer.free_texture(id);
                    }

                    window.pre_present_notify();
                    queue.present(frame);
                    FrameOutcome::Presented
                }
                wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => {
                    drop(submit_guard);
                    for id in &full_output.textures_delta.free {
                        renderer.free_texture(id);
                    }
                    FrameOutcome::Skipped
                }
                wgpu::CurrentSurfaceTexture::Outdated => {
                    drop(submit_guard);
                    for id in &full_output.textures_delta.free {
                        renderer.free_texture(id);
                    }
                    FrameOutcome::Outdated
                }
                wgpu::CurrentSurfaceTexture::Lost => {
                    drop(submit_guard);
                    for id in &full_output.textures_delta.free {
                        renderer.free_texture(id);
                    }
                    FrameOutcome::Lost
                }
                wgpu::CurrentSurfaceTexture::Validation => {
                    drop(submit_guard);
                    for id in &full_output.textures_delta.free {
                        renderer.free_texture(id);
                    }
                    FrameOutcome::Validation
                }
            }
        };
        // Kosongkan `textures_delta` setelah seluruh `set` & `free` diproses agar
        // `epaint 0.37`'s debug drop-check tidak pernah panic (#61 #14).
        full_output.textures_delta.clear();

        // 6. Tangani hasil swapchain + jadwalkan repaint berikutnya secara aman.
        let egui_delay = full_output
            .viewport_output
            .get(&ViewportId::ROOT)
            .map(|o| o.repaint_delay)
            .unwrap_or(Duration::MAX);

        match outcome {
            FrameOutcome::Presented => {
                self.consecutive_surface_lost = 0;
                if !self.first_frame_done {
                    self.first_frame_done = true;
                    log::info!("frame pertama berhasil dipresentasikan (startup grafis selesai)");
                }
                self.apply_repaint_schedule(event_loop, &window, egui_delay);
            }
            FrameOutcome::Outdated => {
                log::warn!("surface wgpu Outdated; konfigurasi ulang sekali lalu gambar ulang");
                self.surface_configured = false;
                self.configured_size = (0, 0);
                self.configure_surface_if_needed(true);
                self.repaint_schedule = RepaintSchedule::Immediate;
                window.request_redraw();
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            FrameOutcome::Lost => {
                self.consecutive_surface_lost = self.consecutive_surface_lost.saturating_add(1);
                log::warn!(
                    "surface wgpu Lost (berturut={}); membuang surface untuk dibuat ulang",
                    self.consecutive_surface_lost
                );
                self.surface = None;
                self.surface_configured = false;
                self.configured_size = (0, 0);
                if self.consecutive_surface_lost >= MAX_CONSECUTIVE_SURFACE_LOST {
                    self.reset_device_and_renderer();
                }
                self.repaint_schedule = RepaintSchedule::Immediate;
                window.request_redraw();
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            FrameOutcome::Skipped | FrameOutcome::Validation => {
                if outcome == FrameOutcome::Validation {
                    log::warn!("surface.get_current_texture mengembalikan Validation");
                }
                self.apply_repaint_schedule(event_loop, &window, egui_delay);
            }
        }
    }
}

impl ApplicationHandler<AppEvent> for Engine {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        log::info!("resumed: memulihkan app + menyiapkan surface grafis…");
        self.app.on_resumed();
        self.surface_configured = false;
        self.configured_size = (0, 0);
        self.ensure_graphics(event_loop);
        let _ = self.configure_surface_if_needed(false);
        if let Some(window) = self.window.clone() {
            self.sync_safe_insets(&window);
            window.request_redraw();
        }
    }

    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        log::info!("suspended: flush save + jeda audio + buang surface/window");
        // Wajib flush persistensi atomik & jeda audio sebelum Android membekukan proses.
        self.app.on_suspended();
        self.hide_soft_keyboard_if_visible();
        // Android: buang surface + window sebelum callback selesai; device & renderer
        // dipertahankan agar atlas font egui tetap valid dan resume cepat.
        self.surface = None;
        self.surface_configured = false;
        self.configured_size = (0, 0);
        self.window = None;
        self.egui_state = None;
        self.repaint_schedule = RepaintSchedule::Idle;
        event_loop.set_control_flow(ControlFlow::Wait);
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        let Some(window) = self.window.clone() else {
            return;
        };
        match event {
            WindowEvent::CloseRequested => {
                self.destroyed = true;
                self.app.on_suspended();
                self.hide_soft_keyboard_if_visible();
                self.surface = None;
                self.surface_configured = false;
                self.configured_size = (0, 0);
                event_loop.exit();
                return;
            }
            WindowEvent::RedrawRequested => {
                // Jangan teruskan `RedrawRequested` ke `egui_state.on_window_event`,
                // karena `egui-winit` selalu membalas `repaint: true` untuk event ini
                // yang akan memicu busy-loop 60–120 FPS saat layar diam.
                self.paint(event_loop);
                return;
            }
            _ => {}
        }

        match &event {
            WindowEvent::Resized(_) => {
                self.sync_safe_insets(&window);
                let _ = self.configure_surface_if_needed(false);
            }
            WindowEvent::ScaleFactorChanged { .. } | WindowEvent::Focused(true) => {
                self.sync_safe_insets(&window);
            }
            _ => {}
        }

        // Teruskan semua event input (sentuh/gulir, keyboard, IME, fokus, dsb.) ke egui
        // dan hormati sinyal `resp.repaint` agar layar segera menggambar ulang dari tidur.
        let mut needs_redraw = matches!(
            event,
            WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Focused(_)
                | WindowEvent::Touch(_)
        );
        if let Some(state) = self.egui_state.as_mut() {
            let resp = state.on_window_event(&window, &event);
            if resp.repaint {
                needs_redraw = true;
            }
        }
        if needs_redraw {
            window.request_redraw();
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: AppEvent) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.destroyed || self.window.is_none() {
            event_loop.set_control_flow(ControlFlow::Wait);
            return;
        }
        match self.repaint_schedule {
            RepaintSchedule::Immediate => {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::Poll);
            }
            RepaintSchedule::WaitUntil(at) => {
                if at <= Instant::now() {
                    if let Some(window) = &self.window {
                        window.request_redraw();
                    }
                    event_loop.set_control_flow(ControlFlow::Poll);
                } else {
                    event_loop.set_control_flow(ControlFlow::WaitUntil(at));
                }
            }
            RepaintSchedule::Idle => {
                event_loop.set_control_flow(ControlFlow::Wait);
            }
        }
    }

    fn new_events(&mut self, _event_loop: &ActiveEventLoop, cause: StartCause) {
        if matches!(cause, StartCause::ResumeTimeReached { .. }) {
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        }
    }

    fn memory_warning(&mut self, _event_loop: &ActiveEventLoop) {
        log::warn!("memory_warning dari OS: membersihkan buffer GPU selesai");
        if let Some(device) = self.device.as_ref() {
            let _ = device.poll(wgpu::PollType::Poll);
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        log::info!("exiting: flush save + hentikan audio + bersihkan sumber daya grafis");
        self.destroyed = true;
        self.app.on_suspended();
        self.hide_soft_keyboard_if_visible();
        self.surface = None;
        self.surface_configured = false;
        self.configured_size = (0, 0);
        self.window = None;
        self.egui_state = None;
        crate::android_bridge::clear_wake_callback();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repaint_schedule_handles_zero_and_duration_max_without_panic() {
        let now = Instant::now();

        assert_eq!(
            compute_repaint_schedule(now, Duration::ZERO),
            RepaintSchedule::Immediate
        );
        // Bug #1: `Duration::MAX` dari egui saat diam tidak boleh panic overflow.
        assert_eq!(
            compute_repaint_schedule(now, Duration::MAX),
            RepaintSchedule::Idle
        );
        assert_eq!(
            compute_repaint_schedule(now, Duration::from_secs(3601)),
            RepaintSchedule::Idle
        );

        let finite = compute_repaint_schedule(now, Duration::from_millis(400));
        assert!(matches!(finite, RepaintSchedule::WaitUntil(_)));

        let boundary = compute_repaint_schedule(now, MAX_WAIT_UNTIL_DELAY);
        assert!(matches!(boundary, RepaintSchedule::WaitUntil(_)));
    }

    #[test]
    fn combine_delays_respects_debounced_persist_timer() {
        assert_eq!(
            combine_repaint_delays(Duration::MAX, Some(Duration::from_millis(400))),
            Duration::from_millis(400)
        );
        assert_eq!(
            combine_repaint_delays(Duration::from_millis(16), Some(Duration::from_millis(400))),
            Duration::from_millis(16)
        );
        assert_eq!(
            combine_repaint_delays(Duration::MAX, None),
            Duration::MAX
        );
        assert_eq!(
            combine_repaint_delays(Duration::from_secs(1), Some(Duration::ZERO)),
            Duration::ZERO
        );
    }

    #[test]
    fn surface_format_selection_prefers_unorm_with_safe_fallbacks() {
        assert_eq!(
            select_surface_format(&[
                wgpu::TextureFormat::Rgba8UnormSrgb,
                wgpu::TextureFormat::Rgba8Unorm,
            ]),
            wgpu::TextureFormat::Rgba8Unorm
        );
        assert_eq!(
            select_surface_format(&[wgpu::TextureFormat::Bgra8UnormSrgb]),
            wgpu::TextureFormat::Bgra8UnormSrgb
        );
        assert_eq!(
            select_surface_format(&[wgpu::TextureFormat::Rgba16Float]),
            wgpu::TextureFormat::Rgba16Float
        );
        assert_eq!(
            select_surface_format(&[]),
            wgpu::TextureFormat::Rgba8Unorm
        );
    }

    #[test]
    fn present_mode_selection_prefers_fifo_else_auto_vsync() {
        assert_eq!(
            select_present_mode(&[wgpu::PresentMode::Mailbox, wgpu::PresentMode::Fifo]),
            wgpu::PresentMode::Fifo
        );
        assert_eq!(
            select_present_mode(&[wgpu::PresentMode::Immediate]),
            wgpu::PresentMode::AutoVsync
        );
        assert_eq!(select_present_mode(&[]), wgpu::PresentMode::AutoVsync);
    }

    #[test]
    fn px_to_dp_handles_valid_negative_and_zero_scale() {
        assert!((px_to_dp(84, 3.0) - 28.0).abs() < 1e-4);
        assert_eq!(px_to_dp(-10, 3.0), 0.0);
        assert!((px_to_dp(24, 0.0) - 24.0).abs() < 1e-4);
        assert!((px_to_dp(24, f64::NAN) - 24.0).abs() < 1e-4);
    }

    #[test]
    fn clear_color_handles_srgb_and_unorm_formats() {
        let unorm = clear_color_for_format(wgpu::TextureFormat::Rgba8Unorm);
        let srgb = clear_color_for_format(wgpu::TextureFormat::Rgba8UnormSrgb);
        assert!((unorm.a - 1.0).abs() < 1e-9);
        assert!((srgb.a - 1.0).abs() < 1e-9);
        // Konversi sRGB -> linear mengecilkan nilai gelap (#0d0a1a).
        assert!(srgb.r < unorm.r);
        assert!(srgb.g < unorm.g);
        assert!(srgb.b < unorm.b);
    }

    #[test]
    fn partition_android_events_routes_ime_to_egui_and_preserves_app_events() {
        use crate::android_bridge::AndroidEvent;

        let mut egui_events = Vec::new();
        let remaining = partition_android_events(
            vec![
                AndroidEvent::ImeText(String::new()),
                AndroidEvent::ImeText("Tensor".to_string()),
                AndroidEvent::Dungeon3DSelectFloor(4),
                AndroidEvent::ImeBackspace,
                AndroidEvent::SafExportResult {
                    ok: true,
                    message: "OK".to_string(),
                },
                AndroidEvent::ImeEnter,
            ],
            &mut egui_events,
        );

        assert_eq!(
            remaining,
            vec![
                AndroidEvent::Dungeon3DSelectFloor(4),
                AndroidEvent::SafExportResult {
                    ok: true,
                    message: "OK".to_string(),
                },
            ]
        );
        assert_eq!(egui_events.len(), 5);
        assert_eq!(egui_events[0], egui::Event::Text("Tensor".to_string()));
        assert_eq!(
            egui_events[1],
            egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: Some(egui::Key::Backspace),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        );
        assert_eq!(
            egui_events[2],
            egui::Event::Key {
                key: egui::Key::Backspace,
                physical_key: Some(egui::Key::Backspace),
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        );
        assert_eq!(
            egui_events[3],
            egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: Some(egui::Key::Enter),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        );
        assert_eq!(
            egui_events[4],
            egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: Some(egui::Key::Enter),
                pressed: false,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        );
    }
}
