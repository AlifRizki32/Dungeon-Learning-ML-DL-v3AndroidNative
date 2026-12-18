//! Jembatan JNI antara lapisan Rust (`dungeon-app`) dan wrapper Android
//! (`dungeonlearning.app.MainActivity`).
//!
//! Kontrak JNI yang dikunci (cocok bit-per-bit dengan `MainActivity.java`):
//!
//! - Outbound (Rust → Java `MainActivity`):
//!   - `showSoftInput()V`
//!   - `hideSoftInput()V`
//!   - `getSafeInsetsPx()[I` → `[top, bottom, left, right]` (piksel fisik)
//!   - `openDungeon3D(Ljava/lang/String;)V`
//!   - `requestSafExport(Ljava/lang/String;Ljava/lang/String;)V`
//!   - `requestSafImport()V`
//!   - `copyToClipboard(Ljava/lang/String;)Z`
//!   - `readFromClipboard()Ljava/lang/String;`
//!
//! - Inbound (Java `MainActivity` `private static native` → Rust):
//!   - `Java_dungeonlearning_app_MainActivity_nativeOnBackPressed()Z`
//!   - `Java_dungeonlearning_app_MainActivity_nativeOnSafImportResult(ZLjava/lang/String;)V`
//!   - `Java_dungeonlearning_app_MainActivity_nativeOnSafExportResult(ZLjava/lang/String;)V`
//!   - `Java_dungeonlearning_app_MainActivity_nativeOnDungeon3DSelectFloor(I)V`
//!   - `Java_dungeonlearning_app_MainActivity_nativeOnImeText(Ljava/lang/String;)V`
//!   - `Java_dungeonlearning_app_MainActivity_nativeOnImeKey(I)V`
//!   - `Java_dungeonlearning_app_MainActivity_nativeOnSafeInsetsChanged(IIII)V`
//!
//! Prinsip keamanan:
//! - Setiap panggilan JNI menangkap dan membersihkan Java exception
//!   (`exception_check` / `exception_describe` / `exception_clear`) agar
//!   tidak pernah meninggalkan exception tertunda atau membuat aplikasi crash.
//! - Setiap ekspor `extern "system"` dibungkus `std::panic::catch_unwind`
//!   agar panic tidak pernah meng-unwind melewati batas FFI.
//! - Semua local reference sementara dibungkus `with_local_frame`, sementara
//!   global reference `Activity` milik `AndroidApp` hanya dipinjam (tidak
//!   pernah di-free ganda) dan `JavaVM` tidak pernah di-destroy.
//! - Pada target non-Android (host Linux/macOS/Windows), seluruh fungsi publik
//!   berkompilasi sebagai stub no-op yang aman sehingga `cargo check` dan
//!   `cargo test` workspace berjalan penuh tanpa Android SDK/NDK.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// Batas antrean event masuk agar memori tetap terjaga meski Java mengirim
/// event beruntun sebelum frame sempat menguras antrean.
const MAX_PENDING_EVENTS: usize = 256;

/// Event asinkron yang dikirim dari lapisan Java (`MainActivity` / SAF /
/// `Dungeon3DActivity`) menuju loop UI Rust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AndroidEvent {
    /// Hasil impor berkas JSON melalui Storage Access Framework (`ACTION_OPEN_DOCUMENT`).
    SafImportResult {
        ok: bool,
        payload_or_error: String,
    },
    /// Hasil ekspor berkas JSON melalui Storage Access Framework (`ACTION_CREATE_DOCUMENT`).
    SafExportResult {
        ok: bool,
        message: String,
    },
    /// Pengguna memilih lantai tertentu dari WebView Dungeon 3D (1..=6).
    Dungeon3DSelectFloor(u8),
    /// Teks yang dikirim oleh soft keyboard (IME) Android melalui `ImeProxyView`.
    ImeText(String),
    /// Tombol Backspace (`KEYCODE_DEL` / `deleteSurroundingText`) dari IME Android.
    ImeBackspace,
    /// Tombol Enter / Done (`KEYCODE_ENTER` / `performEditorAction`) dari IME Android.
    ImeEnter,
}

type WakeCallback = Arc<dyn Fn() + Send + Sync>;

static EVENT_QUEUE: OnceLock<Mutex<VecDeque<AndroidEvent>>> = OnceLock::new();
static CAN_HANDLE_BACK: AtomicBool = AtomicBool::new(false);
static PENDING_BACK_COUNT: AtomicUsize = AtomicUsize::new(0);
static SAFE_INSETS_PX: [AtomicI32; 4] = [
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
    AtomicI32::new(0),
];
#[cfg(target_os = "android")]
static SAFE_INSETS_FALLBACK_TRIED: AtomicBool = AtomicBool::new(false);
static WAKE_CALLBACK: OnceLock<Mutex<Option<WakeCallback>>> = OnceLock::new();

#[cfg(target_os = "android")]
static ANDROID_APP: OnceLock<Mutex<Option<android_activity::AndroidApp>>> = OnceLock::new();

fn event_queue() -> &'static Mutex<VecDeque<AndroidEvent>> {
    EVENT_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn wake_slot() -> &'static Mutex<Option<WakeCallback>> {
    WAKE_CALLBACK.get_or_init(|| Mutex::new(None))
}

fn read_safe_insets_atomic() -> [i32; 4] {
    [
        SAFE_INSETS_PX[0].load(Ordering::Acquire).max(0),
        SAFE_INSETS_PX[1].load(Ordering::Acquire).max(0),
        SAFE_INSETS_PX[2].load(Ordering::Acquire).max(0),
        SAFE_INSETS_PX[3].load(Ordering::Acquire).max(0),
    ]
}

#[cfg(any(target_os = "android", test))]
fn store_safe_insets_atomic(insets: [i32; 4]) {
    SAFE_INSETS_PX[0].store(insets[0].max(0), Ordering::Release);
    SAFE_INSETS_PX[1].store(insets[1].max(0), Ordering::Release);
    SAFE_INSETS_PX[2].store(insets[2].max(0), Ordering::Release);
    SAFE_INSETS_PX[3].store(insets[3].max(0), Ordering::Release);
}

fn notify_wake() {
    let cb = {
        let guard = wake_slot().lock().unwrap_or_else(|e| e.into_inner());
        guard.clone()
    };
    if let Some(cb) = cb {
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            cb();
        }));
    }
}

fn push_event(ev: AndroidEvent) {
    {
        let mut queue = event_queue().lock().unwrap_or_else(|e| e.into_inner());
        if queue.len() >= MAX_PENDING_EVENTS {
            queue.pop_front();
        }
        queue.push_back(ev);
    }
    notify_wake();
}

#[cfg(any(target_os = "android", test))]
fn on_back_pressed_internal() -> bool {
    if CAN_HANDLE_BACK.load(Ordering::Acquire) {
        PENDING_BACK_COUNT.fetch_add(1, Ordering::AcqRel);
        notify_wake();
        true
    } else {
        false
    }
}

#[cfg(any(target_os = "android", test))]
fn on_safe_insets_changed_internal(top: i32, bottom: i32, left: i32, right: i32) {
    store_safe_insets_atomic([top, bottom, left, right]);
    #[cfg(target_os = "android")]
    SAFE_INSETS_FALLBACK_TRIED.store(true, Ordering::Release);
    notify_wake();
}

#[cfg(any(target_os = "android", test))]
fn on_ime_text_internal(text: String) {
    if !text.is_empty() {
        push_event(AndroidEvent::ImeText(text));
    }
}

#[cfg(any(target_os = "android", test))]
fn on_ime_key_internal(key_code: i32) {
    match key_code {
        1 => push_event(AndroidEvent::ImeBackspace),
        2 => push_event(AndroidEvent::ImeEnter),
        other => log::warn!(
            "android_bridge: nativeOnImeKey menerima kode tidak dikenal ({other}), diabaikan"
        ),
    }
}

// ============================================================================
// 1. Android Runtime Handle & Wakeup Hook
// ============================================================================

/// Menyimpan handle [`android_activity::AndroidApp`] untuk panggilan JNI dan
/// akses direktori penyimpanan internal Android.
///
/// Aman dipanggil ulang bila `android_main` dijalankan kembali dalam proses
/// yang sama setelah Activity dibuat ulang: referensi terbaru menggantikan
/// handle lama sehingga tidak pernah memakai `Activity` yang sudah hancur.
#[cfg(target_os = "android")]
pub fn init_android(app: android_activity::AndroidApp) {
    let slot = ANDROID_APP.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(app);
    SAFE_INSETS_FALLBACK_TRIED.store(false, Ordering::Release);
    log::info!("android_bridge: handle AndroidApp terdaftar");
}

#[cfg(target_os = "android")]
fn current_android_app() -> Option<android_activity::AndroidApp> {
    let slot = ANDROID_APP.get()?;
    let guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    guard.clone()
}

/// Mengembalikan direktori data internal aplikasi pada Android
/// (`Context.getFilesDir()`), atau `None` pada host (sehingga `storage.rs`
/// memakai jalur bawaan host).
pub fn internal_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "android")]
    {
        current_android_app().and_then(|app| app.internal_data_path())
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

/// Mendaftarkan callback pembangun event loop (mis. `EventLoopProxy::send_event`)
/// yang dipanggil segera setiap kali Java mendorong [`AndroidEvent`] baru atau
/// tombol Back ditangani oleh Rust — memastikan loop `ControlFlow::Wait`
/// langsung bangun tanpa menunggu sentuhan layar.
pub fn set_wake_callback(f: impl Fn() + Send + Sync + 'static) {
    let mut guard = wake_slot().lock().unwrap_or_else(|e| e.into_inner());
    *guard = Some(Arc::new(f));
}

/// Menghapus callback pembangun event loop yang terdaftar (berguna saat
/// penutupan bersih atau pembersihan uji unit).
pub fn clear_wake_callback() {
    let mut guard = wake_slot().lock().unwrap_or_else(|e| e.into_inner());
    *guard = None;
}

// ============================================================================
// 2. Antrean Event & Handshake Tombol Back (Lintas-Thread, Bebas Deadlock)
// ============================================================================

/// Menguras seluruh [`AndroidEvent`] yang masuk sejak frame terakhir dalam
/// urutan FIFO.
pub fn drain_events() -> Vec<AndroidEvent> {
    let mut queue = event_queue().lock().unwrap_or_else(|e| e.into_inner());
    queue.drain(..).collect()
}

/// Mendorong [`AndroidEvent`] secara manual untuk pengujian unit atau simulasi host.
pub fn push_event_for_test(ev: AndroidEvent) {
    push_event(ev);
}

/// Memperbarui apakah aplikasi Rust dapat menangani tombol/gestur Back Android
/// saat ini (`true` bila ada dialog/drawer terbuka atau layar aktif bukan akar
/// Title/Dungeon).
///
/// Dipanggil dari thread render setiap frame; dibaca secara atomik dari UI
/// thread Android di `nativeOnBackPressed` tanpa mutex/deadlock.
pub fn set_can_handle_back(can_handle: bool) {
    CAN_HANDLE_BACK.store(can_handle, Ordering::Release);
}

/// Mengambil satu permintaan tombol Back yang tertunda (atomic decrement).
/// Mengembalikan `true` bila ada tekanan Back yang perlu ditangani UI.
pub fn take_back_pressed() -> bool {
    let mut current = PENDING_BACK_COUNT.load(Ordering::Acquire);
    while current > 0 {
        match PENDING_BACK_COUNT.compare_exchange_weak(
            current,
            current - 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return true,
            Err(observed) => current = observed,
        }
    }
    false
}

// ============================================================================
// 3. Panggilan Outbound: Rust → Java (`dungeonlearning.app.MainActivity`)
// ============================================================================

/// Menampilkan soft keyboard (IME) Android. No-op di host.
pub fn show_soft_input() {
    #[cfg(target_os = "android")]
    {
        if let Err(err) = android_jni::call_void_no_args("showSoftInput") {
            log::warn!("android_bridge::show_soft_input gagal: {err}");
        }
    }
}

/// Menyembunyikan soft keyboard (IME) Android. No-op di host.
pub fn hide_soft_input() {
    #[cfg(target_os = "android")]
    {
        if let Err(err) = android_jni::call_void_no_args("hideSoftInput") {
            log::warn!("android_bridge::hide_soft_input gagal: {err}");
        }
    }
}

/// Membaca safe-area insets (system bars + display cutout + IME) dalam piksel
/// fisik dengan urutan `[top, bottom, left, right]`.
///
/// Membaca cache atomik bebas-kunci yang didorong langsung oleh UI thread
/// Android via `nativeOnSafeInsetsChanged` (tanpa panggilan JNI per frame).
/// Pada Android, bila seluruh nilai masih nol dan belum pernah dicoba,
/// melakukan fallback JNI satu kali ke `MainActivity.getSafeInsetsPx()`.
pub fn get_safe_insets_px() -> [i32; 4] {
    let cached = read_safe_insets_atomic();
    #[cfg(target_os = "android")]
    {
        if cached == [0, 0, 0, 0] && !SAFE_INSETS_FALLBACK_TRIED.swap(true, Ordering::AcqRel) {
            match android_jni::get_safe_insets_px_jni() {
                Ok(insets) => {
                    if insets != [0, 0, 0, 0] && read_safe_insets_atomic() == [0, 0, 0, 0] {
                        store_safe_insets_atomic(insets);
                        return insets;
                    }
                    let latest = read_safe_insets_atomic();
                    if latest != [0, 0, 0, 0] {
                        return latest;
                    }
                    return insets;
                }
                Err(err) => {
                    log::warn!("android_bridge::get_safe_insets_px fallback JNI gagal: {err}");
                }
            }
        }
    }
    cached
}

/// Membuka `Dungeon3DActivity` (WebView Three.js offline) sambil mengirim
/// snapshot progres pemain sebagai JSON.
pub fn open_dungeon_3d(state_json: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        android_jni::open_dungeon_3d_jni(state_json)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = state_json;
        Err("Dungeon 3D hanya tersedia di perangkat Android.".to_string())
    }
}

/// Memicu dialog Storage Access Framework (`ACTION_CREATE_DOCUMENT`) untuk
/// mengekspor berkas JSON save. Hasilnya dikirim kembali via
/// [`AndroidEvent::SafExportResult`].
pub fn request_saf_export(suggested_name: &str, json_content: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        android_jni::request_saf_export_jni(suggested_name, json_content)
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (suggested_name, json_content);
        Err("Ekspor berkas SAF hanya tersedia di perangkat Android.".to_string())
    }
}

/// Memicu dialog Storage Access Framework (`ACTION_OPEN_DOCUMENT`) untuk
/// mengimpor berkas JSON save. Hasilnya dikirim kembali via
/// [`AndroidEvent::SafImportResult`].
pub fn request_saf_import() -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        android_jni::call_void_no_args("requestSafImport")
    }
    #[cfg(not(target_os = "android"))]
    {
        Err("Impor berkas SAF hanya tersedia di perangkat Android.".to_string())
    }
}

/// Menyalin teks polos ke clipboard sistem Android.
/// Mengembalikan `false` di host atau bila panggilan JNI gagal.
pub fn copy_to_clipboard(text: &str) -> bool {
    #[cfg(target_os = "android")]
    {
        match android_jni::copy_to_clipboard_jni(text) {
            Ok(ok) => ok,
            Err(err) => {
                log::warn!("android_bridge::copy_to_clipboard gagal: {err}");
                false
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = text;
        false
    }
}

/// Membaca teks polos dari clipboard sistem Android.
/// Mengembalikan `None` bila clipboard kosong, bukan teks, di host, atau bila
/// panggilan JNI gagal.
pub fn read_from_clipboard() -> Option<String> {
    #[cfg(target_os = "android")]
    {
        match android_jni::read_from_clipboard_jni() {
            Ok(text) => text,
            Err(err) => {
                log::warn!("android_bridge::read_from_clipboard gagal: {err}");
                None
            }
        }
    }
    #[cfg(not(target_os = "android"))]
    {
        None
    }
}

// ============================================================================
// 4. Implementasi JNI Outbound (Khusus Target Android)
// ============================================================================

#[cfg(target_os = "android")]
mod android_jni {
    use super::*;
    use jni::{
        objects::{JIntArray, JObject, JString, JValue},
        JNIEnv, JavaVM,
    };

    pub(super) enum JniBridgeError {
        Jni(jni::errors::Error),
        Message(String),
    }

    impl From<jni::errors::Error> for JniBridgeError {
        fn from(err: jni::errors::Error) -> Self {
            Self::Jni(err)
        }
    }

    impl std::fmt::Display for JniBridgeError {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                Self::Jni(e) => write!(f, "{e}"),
                Self::Message(m) => f.write_str(m),
            }
        }
    }

    /// Memeriksa apakah ada Java exception tertunda; jika ada, catat jejaknya
    /// ke logcat lalu bersihkan agar JNI tetap sehat dan tidak pernah abort.
    pub(super) fn clear_pending_exception(env: &mut JNIEnv<'_>, context: &str) -> bool {
        match env.exception_check() {
            Ok(true) => {
                log::error!("android_bridge: Java exception tertangkap pada {context}");
                let _ = env.exception_describe();
                let _ = env.exception_clear();
                true
            }
            Ok(false) => false,
            Err(err) => {
                log::error!("android_bridge: exception_check gagal pada {context}: {err:?}");
                let _ = env.exception_clear();
                true
            }
        }
    }

    /// Mengeksekusi operasi JNI terhadap instance `MainActivity` aktif di dalam
    /// local reference frame yang bersih.
    fn with_activity<T, F>(context: &str, f: F) -> Result<T, String>
    where
        F: for<'local> FnOnce(
            &mut JNIEnv<'local>,
            &JObject<'local>,
        ) -> Result<T, JniBridgeError>,
    {
        let app = current_android_app()
            .ok_or_else(|| format!("{context}: AndroidApp belum diinisialisasi"))?;

        let vm_ptr = app.vm_as_ptr();
        if vm_ptr.is_null() {
            return Err(format!("{context}: pointer JavaVM null"));
        }

        let activity_ptr = app.activity_as_ptr();
        if activity_ptr.is_null() {
            return Err(format!("{context}: pointer Activity null"));
        }

        // SAFETY: `vm_ptr` berasal dari `AndroidApp::vm_as_ptr()` yang valid
        // selama proses JVM hidup. Pada `jni` 0.21, `JavaVM` tidak memiliki
        // `Drop` sehingga tidak menghancurkan JVM saat keluar dari scope.
        let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) }
            .map_err(|e| format!("{context}: JavaVM::from_raw gagal: {e}"))?;

        let mut env_guard = vm
            .attach_current_thread()
            .map_err(|e| format!("{context}: attach_current_thread gagal: {e}"))?;

        // Bersihkan bila ada exception lama yang tidak sengaja tertinggal.
        let _ = clear_pending_exception(&mut env_guard, context);

        // Gunakan local frame agar seluruh local reference sementara (JString,
        // JIntArray, return object) otomatis dibebaskan saat frame selesai
        // tanpa menyentuh global reference `activity` milik `AndroidApp`.
        let frame_res: Result<T, JniBridgeError> = env_guard.with_local_frame(16, |env| {
            // SAFETY: `activity_ptr` adalah JNI global reference tak dimiliki
            // milik `app` (yang tetap hidup selama fungsi ini). Pada `jni` 0.21,
            // `JObject` tidak mengimplementasikan `Drop` dan kita hanya meminjam
            // `&activity` tanpa memanggil `delete_local_ref` atau `GlobalRef::from_raw`,
            // sehingga tidak ada double-free pada referensi global Activity.
            let activity = unsafe { JObject::from_raw(activity_ptr.cast()) };
            let call_res = f(env, &activity);
            let had_exc = clear_pending_exception(env, context);
            match call_res {
                Ok(val) if !had_exc => Ok(val),
                Ok(_) => Err(JniBridgeError::Message(format!(
                    "Java exception terjadi saat memanggil {context}"
                ))),
                Err(err) => Err(err),
            }
        });

        // Pengaman tambahan bila `push_local_frame` memicu OutOfMemoryError.
        let _ = clear_pending_exception(&mut env_guard, context);

        // Pastikan `app` tetap hidup sampai seluruh penggunaan `activity_ptr` selesai.
        drop(app);

        frame_res.map_err(|err| format!("{context}: {err}"))
    }

    pub(super) fn call_void_no_args(method_name: &str) -> Result<(), String> {
        with_activity(method_name, |env, activity| {
            env.call_method(activity, method_name, "()V", &[])?.v()?;
            Ok(())
        })
    }

    pub(super) fn get_safe_insets_px_jni() -> Result<[i32; 4], String> {
        with_activity("getSafeInsetsPx", |env, activity| {
            let obj = env
                .call_method(activity, "getSafeInsetsPx", "()[I", &[])?
                .l()?;
            if obj.is_null() {
                return Ok([0, 0, 0, 0]);
            }
            let array = JIntArray::from(obj);
            let len = env.get_array_length(&array)?;
            if len < 4 {
                return Err(JniBridgeError::Message(format!(
                    "panjang array safe insets kurang dari 4 (dapat {len})"
                )));
            }
            let mut buf = [0i32; 4];
            env.get_int_array_region(&array, 0, &mut buf)?;
            Ok(buf.map(|v| v.max(0)))
        })
    }

    pub(super) fn open_dungeon_3d_jni(state_json: &str) -> Result<(), String> {
        with_activity("openDungeon3D", |env, activity| {
            let jstate = env.new_string(state_json)?;
            env.call_method(
                activity,
                "openDungeon3D",
                "(Ljava/lang/String;)V",
                &[JValue::Object(&jstate)],
            )?
            .v()?;
            Ok(())
        })
    }

    pub(super) fn request_saf_export_jni(
        suggested_name: &str,
        json_content: &str,
    ) -> Result<(), String> {
        with_activity("requestSafExport", |env, activity| {
            let jname = env.new_string(suggested_name)?;
            let jjson = env.new_string(json_content)?;
            env.call_method(
                activity,
                "requestSafExport",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&jname), JValue::Object(&jjson)],
            )?
            .v()?;
            Ok(())
        })
    }

    pub(super) fn copy_to_clipboard_jni(text: &str) -> Result<bool, String> {
        with_activity("copyToClipboard", |env, activity| {
            let jtext = env.new_string(text)?;
            let copied = env
                .call_method(
                    activity,
                    "copyToClipboard",
                    "(Ljava/lang/String;)Z",
                    &[JValue::Object(&jtext)],
                )?
                .z()?;
            Ok(copied)
        })
    }

    pub(super) fn read_from_clipboard_jni() -> Result<Option<String>, String> {
        with_activity("readFromClipboard", |env, activity| {
            let obj = env
                .call_method(activity, "readFromClipboard", "()Ljava/lang/String;", &[])?
                .l()?;
            if obj.is_null() {
                return Ok(None);
            }
            let jstr = JString::from(obj);
            let rust_str: String = env.get_string(&jstr)?.into();
            Ok(Some(rust_str))
        })
    }

    /// Membaca parameter `JString` dari callback inbound Java dengan aman
    /// (menangani `null`, membebaskan local ref internal `get_string`, dan
    /// membersihkan Java exception jika terjadi kesalahan).
    pub(super) fn extract_inbound_jstring(
        env: &mut JNIEnv<'_>,
        input: &JString<'_>,
        context: &str,
    ) -> Result<String, String> {
        if input.is_null() {
            return Ok(String::new());
        }
        let res: Result<String, jni::errors::Error> = env.with_local_frame(8, |env| {
            let java_str = env.get_string(input)?;
            Ok(String::from(java_str))
        });
        let had_exc = clear_pending_exception(env, context);
        match res {
            Ok(s) if !had_exc => Ok(s),
            Ok(_) => Err(format!("{context}: Java exception saat membaca string")),
            Err(err) => Err(format!("{context}: gagal membaca JString: {err}")),
        }
    }
}

// ============================================================================
// 5. Ekspor Callback Inbound: Java (`MainActivity`) → Rust
// ============================================================================

/// Callback JNI untuk `MainActivity.nativeOnBackPressed()Z`.
///
/// Dipanggil dari UI thread Android saat pengguna menekan tombol/gestur Back.
/// Mengembalikan `JNI_TRUE` jika Rust menangani navigasi mundur (dan
/// menaikkan `PENDING_BACK_COUNT` + membangunkan loop render), atau `JNI_FALSE`
/// agar Android menangani keluar/latar belakang.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dungeonlearning_app_MainActivity_nativeOnBackPressed<'local>(
    _env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
) -> jni::sys::jboolean {
    let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(on_back_pressed_internal))
        .unwrap_or_else(|_| {
            log::error!("android_bridge: panic tertangkap pada nativeOnBackPressed");
            false
        });
    if handled {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

/// Callback JNI untuk `MainActivity.nativeOnSafImportResult(ZLjava/lang/String;)V`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dungeonlearning_app_MainActivity_nativeOnSafImportResult<'local>(
    mut env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    ok: jni::sys::jboolean,
    payload: jni::objects::JString<'local>,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let is_ok = ok != jni::sys::JNI_FALSE;
        match android_jni::extract_inbound_jstring(&mut env, &payload, "nativeOnSafImportResult") {
            Ok(payload_or_error) => {
                push_event(AndroidEvent::SafImportResult {
                    ok: is_ok,
                    payload_or_error,
                });
            }
            Err(err) => {
                log::error!("android_bridge: {err}");
                push_event(AndroidEvent::SafImportResult {
                    ok: false,
                    payload_or_error: err,
                });
            }
        }
    }));
    if result.is_err() {
        log::error!("android_bridge: panic tertangkap pada nativeOnSafImportResult");
    }
}

/// Callback JNI untuk `MainActivity.nativeOnSafExportResult(ZLjava/lang/String;)V`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dungeonlearning_app_MainActivity_nativeOnSafExportResult<'local>(
    mut env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    ok: jni::sys::jboolean,
    msg: jni::objects::JString<'local>,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let is_ok = ok != jni::sys::JNI_FALSE;
        match android_jni::extract_inbound_jstring(&mut env, &msg, "nativeOnSafExportResult") {
            Ok(message) => {
                push_event(AndroidEvent::SafExportResult {
                    ok: is_ok,
                    message,
                });
            }
            Err(err) => {
                log::error!("android_bridge: {err}");
                push_event(AndroidEvent::SafExportResult {
                    ok: false,
                    message: err,
                });
            }
        }
    }));
    if result.is_err() {
        log::error!("android_bridge: panic tertangkap pada nativeOnSafExportResult");
    }
}

/// Callback JNI untuk `MainActivity.nativeOnDungeon3DSelectFloor(I)V`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dungeonlearning_app_MainActivity_nativeOnDungeon3DSelectFloor<'local>(
    _env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    floor: jni::sys::jint,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match u8::try_from(floor) {
            Ok(f) if f > 0 => push_event(AndroidEvent::Dungeon3DSelectFloor(f)),
            _ => log::warn!(
                "android_bridge: nativeOnDungeon3DSelectFloor menerima lantai tidak valid ({floor}), diabaikan"
            ),
        }
    }));
    if result.is_err() {
        log::error!("android_bridge: panic tertangkap pada nativeOnDungeon3DSelectFloor");
    }
}

/// Callback JNI untuk `MainActivity.nativeOnImeText(Ljava/lang/String;)V`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dungeonlearning_app_MainActivity_nativeOnImeText<'local>(
    mut env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    text: jni::objects::JString<'local>,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        match android_jni::extract_inbound_jstring(&mut env, &text, "nativeOnImeText") {
            Ok(s) if !s.is_empty() => on_ime_text_internal(s),
            Ok(_) => {}
            Err(err) => {
                log::error!("android_bridge: {err}");
            }
        }
    }));
    if result.is_err() {
        log::error!("android_bridge: panic tertangkap pada nativeOnImeText");
    }
}

/// Callback JNI untuk `MainActivity.nativeOnImeKey(I)V`.
///
/// Kontrak kode tombol dengan `MainActivity.java`:
/// - `1` = Backspace (`AndroidEvent::ImeBackspace`)
/// - `2` = Enter / Done (`AndroidEvent::ImeEnter`)
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dungeonlearning_app_MainActivity_nativeOnImeKey<'local>(
    _env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    key_code: jni::sys::jint,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        on_ime_key_internal(key_code);
    }));
    if result.is_err() {
        log::error!("android_bridge: panic tertangkap pada nativeOnImeKey");
    }
}

/// Callback JNI untuk `MainActivity.nativeOnSafeInsetsChanged(IIII)V`.
///
/// Dipanggil dari UI thread Android saat `OnApplyWindowInsetsListener` atau
/// `onAttachedToWindow` menerima inset systemBars + displayCutout + IME baru.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_dungeonlearning_app_MainActivity_nativeOnSafeInsetsChanged<'local>(
    _env: jni::JNIEnv<'local>,
    _class: jni::objects::JClass<'local>,
    top: jni::sys::jint,
    bottom: jni::sys::jint,
    left: jni::sys::jint,
    right: jni::sys::jint,
) {
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        on_safe_insets_changed_internal(top, bottom, left, right);
    }));
    if result.is_err() {
        log::error!("android_bridge: panic tertangkap pada nativeOnSafeInsetsChanged");
    }
}

// ============================================================================
// 6. Uji Unit (Berjalan di Host Tanpa Android)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::MutexGuard;
    use std::thread;

    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    fn lock_and_reset() -> MutexGuard<'static, ()> {
        let guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let _ = drain_events();
        set_can_handle_back(false);
        PENDING_BACK_COUNT.store(0, Ordering::SeqCst);
        store_safe_insets_atomic([0, 0, 0, 0]);
        clear_wake_callback();
        guard
    }

    #[test]
    fn event_queue_fifo_and_drain_clears() {
        let _g = lock_and_reset();

        assert!(drain_events().is_empty());

        push_event_for_test(AndroidEvent::SafImportResult {
            ok: true,
            payload_or_error: "{\"schemaVersion\":3}".to_string(),
        });
        push_event_for_test(AndroidEvent::SafExportResult {
            ok: false,
            message: "Dibatalkan pengguna".to_string(),
        });
        push_event_for_test(AndroidEvent::Dungeon3DSelectFloor(3));

        let drained = drain_events();
        assert_eq!(
            drained,
            vec![
                AndroidEvent::SafImportResult {
                    ok: true,
                    payload_or_error: "{\"schemaVersion\":3}".to_string(),
                },
                AndroidEvent::SafExportResult {
                    ok: false,
                    message: "Dibatalkan pengguna".to_string(),
                },
                AndroidEvent::Dungeon3DSelectFloor(3),
            ]
        );
        assert!(drain_events().is_empty());
    }

    #[test]
    fn event_queue_respects_max_capacity_dropping_oldest() {
        let _g = lock_and_reset();

        for i in 0..(MAX_PENDING_EVENTS + 10) {
            push_event_for_test(AndroidEvent::SafExportResult {
                ok: true,
                message: format!("ev-{i}"),
            });
        }

        let drained = drain_events();
        assert_eq!(drained.len(), MAX_PENDING_EVENTS);
        assert_eq!(
            drained.first(),
            Some(&AndroidEvent::SafExportResult {
                ok: true,
                message: "ev-10".to_string(),
            })
        );
        assert_eq!(
            drained.last(),
            Some(&AndroidEvent::SafExportResult {
                ok: true,
                message: format!("ev-{}", MAX_PENDING_EVENTS + 9),
            })
        );
    }

    #[test]
    fn back_button_handshake_atomic_flow() {
        let _g = lock_and_reset();

        // Saat berada di layar root (can_handle = false), Back tidak ditahan Rust.
        set_can_handle_back(false);
        assert!(!on_back_pressed_internal());
        assert!(!take_back_pressed());

        // Saat dialog/sub-layar terbuka (can_handle = true), Back diterima dan dihitung.
        set_can_handle_back(true);
        assert!(on_back_pressed_internal());
        assert!(on_back_pressed_internal());

        // Pengambilan konsumsi satu per satu secara atomik tanpa underflow.
        assert!(take_back_pressed());
        assert!(take_back_pressed());
        assert!(!take_back_pressed());
        assert!(!take_back_pressed());

        // Kembali ke root menolak Back lagi.
        set_can_handle_back(false);
        assert!(!on_back_pressed_internal());
        assert!(!take_back_pressed());
    }

    #[test]
    fn wake_callback_invoked_on_events_and_handled_back_only() {
        let _g = lock_and_reset();

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_clone = Arc::clone(&wakes);
        set_wake_callback(move || {
            wakes_clone.fetch_add(1, Ordering::SeqCst);
        });

        // Push event harus membangunkan loop.
        push_event_for_test(AndroidEvent::Dungeon3DSelectFloor(2));
        assert_eq!(wakes.load(Ordering::SeqCst), 1);

        // Back yang tidak ditangani tidak membangunkan loop.
        set_can_handle_back(false);
        assert!(!on_back_pressed_internal());
        assert_eq!(wakes.load(Ordering::SeqCst), 1);

        // Back yang ditangani membangunkan loop.
        set_can_handle_back(true);
        assert!(on_back_pressed_internal());
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        assert!(take_back_pressed());

        // Setelah clear_wake_callback, tidak dipanggil lagi.
        clear_wake_callback();
        push_event_for_test(AndroidEvent::Dungeon3DSelectFloor(4));
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
        let _ = drain_events();
    }

    #[test]
    fn ime_callbacks_enqueue_events_and_wake() {
        let _g = lock_and_reset();

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_clone = Arc::clone(&wakes);
        set_wake_callback(move || {
            wakes_clone.fetch_add(1, Ordering::SeqCst);
        });

        on_ime_text_internal(String::new());
        on_ime_text_internal("Alif".to_string());
        on_ime_key_internal(1);
        on_ime_key_internal(2);
        on_ime_key_internal(99);

        assert_eq!(wakes.load(Ordering::SeqCst), 3);
        assert_eq!(
            drain_events(),
            vec![
                AndroidEvent::ImeText("Alif".to_string()),
                AndroidEvent::ImeBackspace,
                AndroidEvent::ImeEnter,
            ]
        );
    }

    #[test]
    fn safe_insets_push_updates_atomics_clamps_negatives_and_wakes() {
        let _g = lock_and_reset();

        let wakes = Arc::new(AtomicUsize::new(0));
        let wakes_clone = Arc::clone(&wakes);
        set_wake_callback(move || {
            wakes_clone.fetch_add(1, Ordering::SeqCst);
        });

        assert_eq!(get_safe_insets_px(), [0, 0, 0, 0]);
        on_safe_insets_changed_internal(96, 720, -4, 12);
        assert_eq!(get_safe_insets_px(), [96, 720, 0, 12]);
        assert_eq!(wakes.load(Ordering::SeqCst), 1);

        // Saat IME ditutup, bottom kembali ke tinggi nav bar saja.
        on_safe_insets_changed_internal(96, 48, 0, 0);
        assert_eq!(get_safe_insets_px(), [96, 48, 0, 0]);
        assert_eq!(wakes.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn panicking_wake_callback_is_isolated() {
        let _g = lock_and_reset();

        set_wake_callback(|| {
            panic!("simulasi panic pada callback wake");
        });

        // Tidak boleh panic keluar dan event tetap tersimpan.
        push_event_for_test(AndroidEvent::Dungeon3DSelectFloor(5));
        assert_eq!(drain_events(), vec![AndroidEvent::Dungeon3DSelectFloor(5)]);

        set_can_handle_back(true);
        assert!(on_back_pressed_internal());
        assert!(take_back_pressed());

        clear_wake_callback();
    }

    #[test]
    fn multithreaded_event_and_back_handshake() {
        let _g = lock_and_reset();
        set_can_handle_back(true);

        let producer = thread::spawn(|| {
            for floor in 1..=6u8 {
                push_event_for_test(AndroidEvent::Dungeon3DSelectFloor(floor));
                assert!(on_back_pressed_internal());
            }
        });
        producer.join().expect("thread produser selesai");

        let events = drain_events();
        assert_eq!(events.len(), 6);
        for idx in 0..6 {
            assert!(take_back_pressed(), "back ke-{idx} harus tersedia");
        }
        assert!(!take_back_pressed());
    }

    #[cfg(not(target_os = "android"))]
    #[test]
    fn host_stubs_compile_and_behave_safely() {
        let _g = lock_and_reset();

        assert!(internal_data_dir().is_none());
        show_soft_input();
        hide_soft_input();
        assert_eq!(get_safe_insets_px(), [0, 0, 0, 0]);
        assert!(open_dungeon_3d("{}").is_err());
        assert!(request_saf_export("save.json", "{}").is_err());
        assert!(request_saf_import().is_err());
        assert!(!copy_to_clipboard("halo"));
        assert!(read_from_clipboard().is_none());
    }
}
