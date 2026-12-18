//! `dungeon-app` — lapis aplikasi Android Native (SPEC v1.3).
//!
//! Satu-satunya crate yang menyentuh Android. Entry point memakai
//! `android-activity` (NativeActivity) dibungkus Thin Gradle (`MainActivity` +
//! `Dungeon3DActivity`) + winit 0.30 + egui 0.37 / wgpu 30:
//! - `storage`: penyimpanan lokal atomik `.tmp` + `.bak`, debounce 400 ms, impor/ekspor v2/v3 (M4).
//! - `audio`: sintesis chiptune 4-kanal murni Rust (7 BGM + 11 SFX, opsional `kira-audio`) (M5).
//! - `android_bridge`: jembatan JNI untuk IME, safe-area insets, Back, SAF, clipboard, dan Portal 3D offline (M6).
//! - `engine`: loop render winit/wgpu hemat daya (0% CPU saat idle, bebas swapchain thrashing).
//! - `app` & `ui`: 9 layar v2 + 6 dialog responsif potret 360–430 dp; tanpa AI Mentor.

pub mod android_bridge;
pub mod app;
pub mod audio;
pub mod engine;
pub mod logging;
pub mod storage;
pub mod ui;

#[cfg(target_os = "android")]
use android_activity::AndroidApp;

/// Entry point NativeActivity. Dipanggil sistem Android saat activity dibuat.
///
/// Hanya dikompilasi untuk target Android; di host, modul tetap dikompilasi
/// untuk `cargo check` dan `cargo test` tanpa memerlukan Android SDK/NDK.
///
/// Logging + panic hook dipasang PALING AWAL (sebelum event loop), dan seluruh
/// `run_android` dibungkus `catch_unwind` agar panic tidak pernah meng-unwind
/// melewati batas FFI `android_main` (tercatat ke logcat tag `dungeon` dan
/// menutup bersih tanpa abort).
#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: AndroidApp) {
    logging::init();
    log::info!("android_main mulai (dungeonlearning.app)");
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        engine::run_android(app);
    }));
    match result {
        Ok(()) => log::info!("android_main selesai normal"),
        Err(payload) => {
            let msg = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "panic tanpa pesan".to_string());
            log::error!("android_main menangkap panic (bukan abort): {msg}");
        }
    }
}
