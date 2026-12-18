//! State aplikasi + navigasi + chrome mobile potret (pengganti `App.tsx` + `useGameStore` v2).
//!
//! Arsitektur satu arah:
//! - UI mengirim `dungeon_core::Action` melalui [`App::apply`]; `dungeon-core`
//!   menghitung state baru + `Effect` secara murni dan deterministik.
//! - Persistensi atomik lokal (M4, [`SaveStorage`] + [`PersistScheduler`]):
//!   aksi normal langsung disimpan pada frame ini; suntingan teks di-debounce
//!   400 ms dan langsung di-flush saat Android `on_suspended()`.
//! - Audio chiptune ringan (M5, [`AudioEngine`]): menyinkronkan pengaturan dan
//!   tema BGM aktif lewat [`MusicTrack::resolve_for_state`], serta memutar 11 SFX.
//! - Jembatan Android & Portal 3D offline (M6): menampung safe-area insets,
//!   tombol Back perangkat keras, impor/ekspor SAF, clipboard, dan peluncuran
//!   WebView Dungeon 3D.
//! - Chrome potret ringkas (360–430 dp): bilah atas `≤ 56 dp` + bilah navigasi
//!   bawah `52 dp` (5 tab sentuh `≥ 48 dp`) + laci menu piksel 2-kolom.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dungeon_core::{
    dates::{civil_from_days, format_date_key},
    formulas::{
        get_display_streak_with_shield, get_level_progress, is_floor_unlocked,
        is_floor_unlocked_with_dlc,
    },
    lesson_engine::{get_due_review_items, MAX_REVIEW_MEMORY_POTIONS},
    reducer::{Action, ActionContext, Effect, Reducer},
    spellbook::{format_journal_markdown, get_active_relic_effects, journal_export_filename},
    state::{DailyQuestId, GameState, LearningMode, PerformanceMode, ReadingFontMode},
};
use egui::{Align, Color32, Layout, Pos2, Rect, Stroke, Ui, Vec2};

use crate::{
    android_bridge::{self, AndroidEvent},
    audio::{AudioEngine, MusicTrack, SfxKind},
    storage::{self, PersistScheduler, SavePreview, SaveStorage},
    ui::{
        dialogs::{battle::BattleUi, boss::BossUi, lesson::LessonUi},
        motion::{self, BurstKind, EdgeFlashKind, FrameMotionCtx, MotionEngine},
        screens::{
            camp::CampUi, grimoire::GrimoireUi, review::ReviewUi, settings::SettingsUi,
            tower::TowerUi,
        },
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Interval minimal penyegaran cache tanggal lokal (mencegah pemanggilan `localtime_r`
/// dan pemindaian `review_queue` setiap frame).
const TODAY_CACHE_REFRESH_INTERVAL: Duration = Duration::from_secs(30);

/// Durasi tampil otomatis banner toast sebelum hilang sendiri.
const TOAST_DURATION: Duration = Duration::from_millis(3500);

/// Durasi animasi pegas masuk banner toast dari bawah (`+18 dp -> 0 dp`).
const TOAST_ENTER_SECS: f32 = 0.18;

/// Durasi pudar halus banner toast di akhir masa tampil.
const TOAST_FADE_OUT_SECS: f32 = 0.25;

/// Tinggi baris utama bilah atas ringkas (48 dp + margin 7 dp = 55 dp ≤ 56 dp,
/// di luar inset safe-area atas).
const TOP_BAR_HEIGHT: f32 = 48.0;

/// Tinggi bilah navigasi bawah (tanpa inset safe-area bawah).
const BOTTOM_NAV_HEIGHT: f32 = 52.0;

#[inline]
fn reading_font_from_mode(mode: ReadingFontMode) -> ReadingFont {
    match mode {
        ReadingFontMode::Comfortable => ReadingFont::Comfortable,
        ReadingFontMode::Pixel => ReadingFont::Retro,
    }
}

#[inline]
fn reading_font_to_mode(font: ReadingFont) -> ReadingFontMode {
    match font {
        ReadingFont::Comfortable => ReadingFontMode::Comfortable,
        ReadingFont::Retro => ReadingFontMode::Pixel,
    }
}

/// Layar aplikasi (9 view v2 — SDD Bagian 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Title,
    Dungeon,
    Grimoire,
    Review,
    Camp,
    Dashboard,
    Inventory,
    Tower,
    Settings,
}

impl Screen {
    /// Nama layar kanonis untuk [`MusicTrack::resolve_for_state`].
    #[inline]
    fn as_music_view(self) -> &'static str {
        match self {
            Screen::Title => "title",
            Screen::Dungeon => "dungeon",
            Screen::Grimoire => "grimoire",
            Screen::Review => "review",
            Screen::Camp => "camp",
            Screen::Dashboard => "dashboard",
            Screen::Inventory => "inventory",
            Screen::Tower => "tower",
            Screen::Settings => "settings",
        }
    }
}

/// Indeks numerik unik per layar untuk deteksi transisi pada [`MotionEngine::begin_frame`].
#[inline]
pub fn screen_index(screen: Screen) -> u8 {
    match screen {
        Screen::Title => 0,
        Screen::Dungeon => 1,
        Screen::Grimoire => 2,
        Screen::Review => 3,
        Screen::Camp => 4,
        Screen::Dashboard => 5,
        Screen::Inventory => 6,
        Screen::Tower => 7,
        Screen::Settings => 8,
    }
}

/// Dialog yang sedang terbuka (di atas layar aktif).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dialog {
    /// Pertarungan ruangan (`BattleModal` v2).
    Battle,
    /// Pertarungan boss (`BossModal` v2).
    Boss,
    /// Penampil scroll materi (`StandaloneScrollModal` v2).
    Scroll { topic_id: String },
    /// Pemain chunk pelajaran (`LessonChunkPlayer` v2).
    Lesson,
    /// Konfirmasi pratinjau sebelum menerapkan save JSON impor (M4).
    ImportConfirm,
    /// Pemberitahuan generik (mis. info Portal 3D di host).
    Notice { title: String, body: String },
}

/// Hadiah ruangan terakhir (untuk layar hasil battle).
#[derive(Debug, Clone, Default)]
pub struct RoomReward {
    pub total_xp: i64,
    pub base_xp: i64,
    pub bonus_xp: i64,
    pub echo_xp: i64,
    pub unlocked_spell_id: Option<String>,
}

/// State aplikasi utama.
pub struct App {
    pub state: GameState,
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    /// Modal naik level yang sedang ditampilkan (dari `Effect::LevelUp`).
    pub level_up: Option<(i64, i64, String)>,
    /// Hadiah battle ruangan terakhir.
    pub room_reward: Option<RoomReward>,
    /// Hadiah boss terakhir (XP).
    pub boss_reward: Option<i64>,
    /// Input nama + avatar di Title.
    pub title_name: String,
    pub title_avatar: String,
    /// State dialog battle/boss/lesson (dibuat saat dialog dibuka).
    pub battle: Option<BattleUi>,
    pub boss: Option<BossUi>,
    pub lesson: Option<LessonUi>,
    /// State mini-lab scroll (slider neuron/softmax/quant/latency).
    pub scroll: crate::ui::dialogs::scroll::ScrollUi,
    /// State per layar.
    pub grimoire: GrimoireUi,
    pub review: ReviewUi,
    pub camp: CampUi,
    pub tower: TowerUi,
    pub settings: SettingsUi,
    /// Pesan singkat mengambang (toast).
    pub toast: Option<String>,
    /// Id layer stabil untuk overlay CRT (dibuat sekali).
    pub crt_layer: egui::Id,
    /// RNG untuk pengacakan deck/latihan (diseed dari waktu).
    pub rng: dungeon_core::rng::XorShift64,
    /// Pengelola penyimpanan lokal atomik (M4).
    pub storage: SaveStorage,
    /// Penjadwal tulis disk immediate / debounced 400 ms (M4).
    pub persist_scheduler: PersistScheduler,
    /// Mesin audio chiptune prosedural ringan (M5).
    pub audio: AudioEngine,
    /// Mesin gerak & VFX piksel 16-bit bergaya Duolingo (partikel, popup, getaran, transisi).
    pub motion: MotionEngine,
    /// Mode font baca aktif (`Comfortable` = Plus Jakarta Sans; `Retro` = VT323).
    pub reading_font: ReadingFont,
    /// Toggle overlay scanline CRT satu-mesh (bawaan MATI demi keterbacaan & hemat GPU).
    pub crt_enabled: bool,
    /// Save yang sedang menunggu konfirmasi pengguna di [`Dialog::ImportConfirm`].
    pub pending_import: Option<(GameState, SavePreview)>,
    /// Laci navigasi 2-kolom (`Lainnya` / tombol `☰`) sedang terbuka.
    pub menu_open: bool,

    // --- State internal terkelola ---
    applied_reading_font: Option<ReadingFont>,
    toast_shown_at: Option<Instant>,
    toast_last_text: Option<String>,
    pending_import_raw: Option<String>,
    safe_top_dp: f32,
    safe_bottom_dp: f32,
    cached_today_key: String,
    cached_today_checked_at: Instant,
    cached_due_review_count: usize,
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl App {
    pub fn new() -> Self {
        let storage = android_bridge::internal_data_dir()
            .map(SaveStorage::new)
            .unwrap_or_else(SaveStorage::host_default);
        Self::new_with_storage(storage)
    }

    /// Konstruktor dengan [`SaveStorage`] eksplisit (dipakai juga oleh uji unit terisolasi).
    pub fn new_with_storage(storage: SaveStorage) -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E3779B97F4A7C15);

        let (state, load_warning) = storage.load().into_state_and_warning();
        let title_name = if state.player_name.trim().is_empty() {
            "Petualang Tensor".to_string()
        } else {
            state.player_name.clone()
        };
        let title_avatar = if state.avatar_id.trim().is_empty() {
            "alchemist".to_string()
        } else {
            state.avatar_id.clone()
        };
        let reading_font = reading_font_from_mode(state.reading_font);
        let crt_enabled = state.crt_scanlines;

        let today = today_key();
        let due_count = get_due_review_items(&state.review_queue, &today, 10).total_due_count;

        let mut audio = AudioEngine::new();
        audio.sync_settings(
            state.sound_enabled,
            state.sfx_volume,
            state.music_enabled,
            state.music_volume,
        );
        audio.set_track(MusicTrack::Title);

        Self {
            state,
            screen: Screen::Title,
            dialog: None,
            level_up: None,
            room_reward: None,
            boss_reward: None,
            title_name,
            title_avatar,
            battle: None,
            boss: None,
            lesson: None,
            scroll: crate::ui::dialogs::scroll::ScrollUi::default(),
            grimoire: GrimoireUi::default(),
            review: ReviewUi::default(),
            camp: CampUi::default(),
            tower: TowerUi::default(),
            settings: SettingsUi::default(),
            toast: load_warning,
            crt_layer: egui::Id::unique("crt_overlay"),
            rng: dungeon_core::rng::XorShift64::new(seed),
            storage,
            persist_scheduler: PersistScheduler::new(),
            audio,
            motion: MotionEngine::new(),
            reading_font,
            crt_enabled,
            pending_import: None,
            menu_open: false,
            applied_reading_font: None,
            toast_shown_at: None,
            toast_last_text: None,
            pending_import_raw: None,
            safe_top_dp: 0.0,
            safe_bottom_dp: 0.0,
            cached_today_key: today,
            cached_today_checked_at: Instant::now(),
            cached_due_review_count: due_count,
        }
    }

    // ========================================================================
    // 7 HOOK SIKLUS HIDUP & JEMBATAN ANDROID (DIPANGGIL OLEH `engine.rs`)
    // ========================================================================

    /// Perbarui inset safe-area Android (status bar, notch, gesture bar / IME) dalam dp.
    pub fn set_safe_insets(&mut self, top_dp: f32, bottom_dp: f32) {
        self.safe_top_dp = if top_dp.is_finite() {
            top_dp.clamp(0.0, 200.0)
        } else {
            0.0
        };
        self.safe_bottom_dp = if bottom_dp.is_finite() {
            bottom_dp.clamp(0.0, 480.0)
        } else {
            0.0
        };
    }

    /// Proses seluruh event asinkron dari Java (`MainActivity` / SAF / `Dungeon3DActivity`).
    pub fn handle_android_events(&mut self, events: Vec<AndroidEvent>) {
        for event in events {
            match event {
                AndroidEvent::SafImportResult {
                    ok: true,
                    payload_or_error,
                } => {
                    self.prepare_import_from_text(&payload_or_error);
                }
                AndroidEvent::SafImportResult {
                    ok: false,
                    payload_or_error,
                } => {
                    self.show_toast(payload_or_error);
                    self.audio.play_sfx(SfxKind::Fizzle);
                }
                AndroidEvent::SafExportResult { ok, message } => {
                    self.show_toast(message);
                    if ok {
                        self.audio.play_sfx(SfxKind::Victory);
                    }
                }
                AndroidEvent::Dungeon3DSelectFloor(floor) => {
                    self.handle_dungeon_3d_floor_select(floor);
                }
                // Event IME (ImeText/ImeBackspace/ImeEnter) dicegat langsung oleh `engine.rs`.
                #[allow(unreachable_patterns)]
                _ => {}
            }
        }
    }

    fn handle_dungeon_3d_floor_select(&mut self, floor: u8) {
        let floor_id = floor as u32;
        if floor_id == 6 {
            self.menu_open = false;
            self.close_dialog();
            self.apply(Action::SelectFloor { floor_id: 6 });
            self.screen = Screen::Tower;
            self.audio.play_sfx(SfxKind::Click);
            self.sync_audio_state();
            return;
        }
        if (1..=5).contains(&floor_id) || floor_id == 7 {
            if is_floor_unlocked_with_dlc(
                floor_id,
                &self.state.defeated_bosses,
                self.state.unlocked_dlc_preview,
            ) {
                self.menu_open = false;
                self.close_dialog();
                self.apply(Action::SelectFloor { floor_id });
                self.screen = Screen::Dungeon;
                self.audio.play_sfx(SfxKind::Click);
                self.sync_audio_state();
            } else if floor_id == 7 {
                self.show_toast(
                    "Sayap GenAI (Lantai 7 DLC) masih terkunci. Kalahkan Boss Lantai 3 atau aktifkan Pratinjau DLC di Pengaturan!",
                );
                self.audio.play_sfx(SfxKind::Fizzle);
            } else {
                let prev = floor_id.saturating_sub(1);
                self.show_toast(format!(
                    "Lantai {floor_id} masih terkunci. Kalahkan Boss Lantai {prev} terlebih dulu!"
                ));
                self.audio.play_sfx(SfxKind::Fizzle);
            }
        } else {
            self.show_toast(format!(
                "Lantai {floor_id} belum tersedia pada peta 2D saat ini."
            ));
        }
    }

    /// Tangani tombol Back perangkat keras / gestur kembali Android.
    ///
    /// Prioritas: modal naik level -> dialog aktif -> laci menu -> kembali ke Peta Dungeon.
    pub fn handle_back_pressed(&mut self) {
        if self.level_up.is_some() {
            self.level_up = None;
            self.audio.play_sfx(SfxKind::Click);
        } else if self.dialog.is_some() {
            self.close_dialog();
            self.audio.play_sfx(SfxKind::Click);
        } else if self.menu_open {
            self.menu_open = false;
            self.audio.play_sfx(SfxKind::Click);
        } else if self.screen != Screen::Dungeon && self.screen != Screen::Title {
            self.screen = Screen::Dungeon;
            self.audio.play_sfx(SfxKind::Click);
            self.sync_audio_state();
        }
    }

    /// Apakah aplikasi dapat menangani tombol Back sendiri (jika `false`, Android
    /// meminimalkan aplikasi seperti perilaku standar).
    pub fn can_handle_back(&self) -> bool {
        self.level_up.is_some()
            || self.dialog.is_some()
            || self.menu_open
            || (self.screen != Screen::Title && self.screen != Screen::Dungeon)
    }

    /// Dipanggil saat activity dijeda (`Suspended` / background / menutup):
    /// segera simpan perubahan tertunda ke disk secara atomik dan jeda stream audio.
    pub fn on_suspended(&mut self) {
        if self.persist_scheduler.has_pending() {
            self.flush_save_now();
        }
        self.audio.suspend();
    }

    /// Dipanggil saat activity kembali aktif (`Resumed`): lanjutkan audio bila diaktifkan.
    pub fn on_resumed(&mut self) {
        self.audio.resume();
        self.sync_audio_state();
    }

    /// Tenggat waktu tersisa untuk flush persistensi debounced (dibaca `engine.rs`
    /// untuk menjadwalkan `ControlFlow::WaitUntil` tanpa polling CPU).
    pub fn next_persist_delay(&self) -> Option<Duration> {
        self.persist_scheduler.next_flush_delay(Instant::now())
    }

    // ========================================================================
    // HELPER BERSAMA UNTUK SELURUH LAYAR & DIALOG
    // ========================================================================

    /// Inset safe-area atas (dp) untuk padding layar penuh seperti Title.
    #[inline]
    pub fn safe_top_dp(&self) -> f32 {
        self.safe_top_dp
    }

    /// Inset safe-area bawah (dp) untuk padding layar penuh seperti Title.
    #[inline]
    pub fn safe_bottom_dp(&self) -> f32 {
        self.safe_bottom_dp
    }

    /// Inset safe-area atas efektif (pada Android melindungi frame awal sebelum
    /// `OnApplyWindowInsetsListener` mengirim inset nyata).
    #[inline]
    fn effective_safe_top_dp(&self) -> f32 {
        #[cfg(target_os = "android")]
        {
            if self.safe_top_dp <= 0.0 {
                theme::SAFE_TOP
            } else {
                self.safe_top_dp
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.safe_top_dp
        }
    }

    /// Inset safe-area bawah efektif (menghormati tinggi gesture bar / IME Android).
    #[inline]
    fn effective_safe_bottom_dp(&self) -> f32 {
        #[cfg(target_os = "android")]
        {
            if self.safe_top_dp <= 0.0 && self.safe_bottom_dp <= 0.0 {
                theme::SAFE_BOTTOM
            } else {
                self.safe_bottom_dp
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.safe_bottom_dp
        }
    }

    /// Tampilkan banner toast singkat yang otomatis hilang setelah ~3.5 detik.
    pub fn show_toast(&mut self, msg: impl Into<String>) {
        let text = msg.into();
        self.toast_last_text = Some(text.clone());
        self.toast = Some(text);
        self.toast_shown_at = Some(Instant::now());
    }

    /// Lebar responsif maksimum dialog pada potret 360–430 dp (menghindari terpotong
    /// di tepi layar maupun penyusutan antar frame pada `egui::Window`).
    pub fn dialog_max_width(&self, ui: &egui::Ui) -> f32 {
        let viewport_w = ui.ctx().viewport_rect().width();
        let base_w = if viewport_w.is_finite() && viewport_w > 1.0 {
            viewport_w
        } else {
            ui.available_width()
        };
        (base_w - 24.0).clamp(260.0, 420.0)
    }

    /// Ganti font baca aktif (`Comfortable` = Plus Jakarta Sans vs `Retro` = VT323) saat runtime
    /// sekaligus menyimpannya secara persisten di `GameState`.
    pub fn set_reading_font(&mut self, ctx: &egui::Context, mode: ReadingFont) {
        self.apply(Action::SetReadingFont(reading_font_to_mode(mode)));
        self.reading_font = mode;
        theme::apply_reading_font(ctx, mode);
        self.applied_reading_font = Some(mode);
    }

    /// Aktifkan atau matikan overlay scanline CRT satu-mesh sekaligus menyimpannya secara persisten.
    pub fn set_crt_scanlines(&mut self, enabled: bool) {
        self.apply(Action::SetCrtScanlines(enabled));
        self.crt_enabled = self.state.crt_scanlines;
    }

    /// Ubah mode kedalaman materi (`Pemula` / `Standar` / `Ringkas`) secara persisten.
    pub fn set_learning_mode(&mut self, mode: LearningMode) {
        if self.state.learning_mode != mode {
            self.apply(Action::SetLearningMode { mode });
            self.audio.play_sfx(SfxKind::Click);
        }
    }

    /// Sinkronkan field runtime `reading_font` dan `crt_enabled` dari `self.state`.
    fn sync_visual_settings_from_state(&mut self) {
        self.reading_font = reading_font_from_mode(self.state.reading_font);
        self.crt_enabled = self.state.crt_scanlines;
    }

    /// Pastikan `egui::Context` menerapkan font baca yang dipersist (saat startup,
    /// setelah impor save, atau setelah reset progres).
    pub fn sync_reading_font_to_ctx(&mut self, ctx: &egui::Context) {
        let desired = self.reading_font;
        let needs_apply = theme::current_reading_font() != desired
            || (self.applied_reading_font.is_some() && self.applied_reading_font != Some(desired));
        if needs_apply {
            theme::apply_reading_font(ctx, desired);
            ctx.request_repaint();
        }
        self.applied_reading_font = Some(desired);
    }

    /// Putar efek suara chiptune prosedural (no-op jika SFX dimatikan).
    pub fn play_sfx(&mut self, kind: SfxKind) {
        self.audio.play_sfx(kind);
    }

    /// Serialisasi state saat ini ke JSON save yang kompatibel dengan v2/v3.
    pub fn export_json_string(&self) -> Result<String, String> {
        storage::export_for_user(&self.state)
    }

    /// Format seluruh ringkasan chunk pribadi menjadi dokumen Markdown v2.1.0.
    pub fn export_journal_markdown_string(&self) -> String {
        format_journal_markdown(&self.state, self.cached_today_key())
    }

    /// Luncurkan dialog SAF Android (`ACTION_CREATE_DOCUMENT`) untuk ekspor jurnal Markdown (`.md`).
    pub fn trigger_saf_export_markdown(&mut self) {
        let md = self.export_journal_markdown_string();
        let filename = journal_export_filename(self.cached_today_key());
        match android_bridge::request_saf_export(&filename, &md) {
            Ok(()) => {
                self.show_toast(format!("Membuka dialog simpan jurnal ({filename})..."));
                self.audio.play_sfx(SfxKind::Click);
            }
            Err(err) => {
                if android_bridge::copy_to_clipboard(&md) {
                    self.show_toast(format!(
                        "Ekspor SAF tidak tersedia ({err}). Jurnal Markdown disalin ke clipboard!"
                    ));
                    self.audio.play_sfx(SfxKind::Click);
                } else {
                    self.show_toast(format!(
                        "Ekspor berkas SAF hanya tersedia di Android ({err}). Gunakan 'Salin Markdown'."
                    ));
                }
            }
        }
    }

    /// Luncurkan dialog SAF Android (`ACTION_CREATE_DOCUMENT`) untuk ekspor file `.json`.
    pub fn trigger_saf_export(&mut self) {
        let json = match self.export_json_string() {
            Ok(s) => s,
            Err(err) => {
                self.show_toast(format!("Gagal menyiapkan ekspor save: {err}"));
                self.audio.play_sfx(SfxKind::Fizzle);
                return;
            }
        };
        let filename = storage::suggested_export_filename(&self.cached_today_key);
        match android_bridge::request_saf_export(&filename, &json) {
            Ok(()) => {
                self.show_toast(format!("Membuka dialog simpan ({filename})..."));
                self.audio.play_sfx(SfxKind::Click);
            }
            Err(err) => {
                self.show_toast(format!(
                    "Ekspor berkas SAF hanya tersedia di Android ({err}). Gunakan 'Salin JSON Save'."
                ));
            }
        }
    }

    /// Luncurkan dialog SAF Android (`ACTION_OPEN_DOCUMENT`) untuk memilih file save `.json`.
    pub fn trigger_saf_import(&mut self) {
        match android_bridge::request_saf_import() {
            Ok(()) => {
                self.show_toast("Memilih file save (.json)...");
                self.audio.play_sfx(SfxKind::Click);
            }
            Err(err) => {
                self.show_toast(format!(
                    "Impor berkas SAF hanya tersedia di Android ({err}). Gunakan 'Tempel JSON Save'."
                ));
            }
        }
    }

    /// Validasi teks JSON save v2/v3 lalu buka dialog konfirmasi pratinjau [`Dialog::ImportConfirm`].
    pub fn prepare_import_from_text(&mut self, raw_json: &str) {
        match storage::prepare_import(raw_json) {
            Ok((parsed_state, preview)) => {
                self.pending_import = Some((parsed_state, preview));
                self.pending_import_raw = Some(raw_json.to_string());
                self.menu_open = false;
                self.dialog = Some(Dialog::ImportConfirm);
                self.audio.play_sfx(SfxKind::Click);
            }
            Err(err) => {
                self.show_toast(format!("Save tidak valid: {err}"));
                self.audio.play_sfx(SfxKind::Fizzle);
            }
        }
    }

    /// Salin teks ke papan klip (Android native `ClipboardManager` atau fallback `egui` di host).
    pub fn copy_text_to_clipboard(&mut self, ctx: &egui::Context, text: &str, ok_msg: &str) {
        if !android_bridge::copy_to_clipboard(text) {
            ctx.copy_text(text.to_owned());
        }
        self.show_toast(ok_msg);
        self.audio.play_sfx(SfxKind::Click);
    }

    /// Baca teks polos dari papan klip sistem (Android native `ClipboardManager`;
    /// mengembalikan `None` pada host atau bila clipboard kosong).
    pub fn read_text_from_clipboard(&self) -> Option<String> {
        android_bridge::read_from_clipboard()
    }

    /// Reset seluruh progres permainan sekaligus menghapus berkas simpanan lokal (`.json` + `.bak`)
    /// dan seluruh state UI sementara tiap layar.
    pub fn reset_all_progress(&mut self) {
        self.close_dialog();
        self.level_up = None;
        self.room_reward = None;
        self.boss_reward = None;
        self.menu_open = false;
        self.pending_import = None;
        self.pending_import_raw = None;
        self.camp = CampUi::default();
        self.grimoire = GrimoireUi::default();
        self.review = ReviewUi::default();
        self.tower = TowerUi::default();
        self.settings = SettingsUi::default();
        self.scroll = crate::ui::dialogs::scroll::ScrollUi::default();
        self.motion.clear();
        self.apply(Action::ResetProgress);
        if let Err(err) = self.storage.delete_all() {
            log::warn!("gagal menghapus berkas save lokal saat reset: {err}");
        }
        self.persist_scheduler.mark_flushed();
        self.screen = Screen::Title;
        self.show_toast("Seluruh progres berhasil direset.");
        self.audio.play_sfx(SfxKind::Click);
        self.sync_audio_state();
    }

    /// Susun payload JSON kontrak M6 (`window.__DUNGEON_3D_STATE__`) untuk WebView Dungeon 3D offline.
    pub fn build_dungeon_3d_payload(&self) -> String {
        let level = get_level_progress(self.state.xp).level;
        let performance_mode = match self.state.performance_mode {
            PerformanceMode::Auto => "auto",
            PerformanceMode::Low => "low",
            PerformanceMode::High => "high",
        };
        serde_json::json!({
            "playerName": self.state.player_name,
            "level": level,
            "xp": self.state.xp,
            "activeFloorId": self.state.active_floor_id,
            "completedRooms": self.state.completed_rooms,
            "defeatedBosses": self.state.defeated_bosses,
            "unlockedRelics": self.state.relics,
            "completedTowerQuests": self.state.completed_tower_quests,
            "reduceMotion": self.state.reduce_motion,
            "specialization": self.state.specialization,
            "performanceMode": performance_mode,
        })
        .to_string()
    }

    /// Buka Portal Dimensi 3D offline (`Dungeon3DActivity` WebView pada Android).
    pub fn open_dungeon_3d(&mut self) {
        self.menu_open = false;
        let payload = self.build_dungeon_3d_payload();
        match android_bridge::open_dungeon_3d(&payload) {
            Ok(()) => {
                self.audio.play_sfx(SfxKind::Cast);
            }
            Err(err) => {
                self.dialog = Some(Dialog::Notice {
                    title: "Portal Dimensi 3D".to_string(),
                    body: format!(
                        "Portal Dungeon 3D offline berjalan di WebView khusus perangkat Android.\n\nDetail: {err}"
                    ),
                });
                self.show_toast("Portal 3D berjalan di perangkat Android.");
            }
        }
    }

    // ========================================================================
    // REDUCER, PERSISTENSI, AUDIO & DIALOG
    // ========================================================================

    /// Konteks aksi: tanggal lokal hari ini + stempel ISO sekarang.
    pub fn ctx(&self) -> ActionContext {
        ActionContext {
            today_key: today_key(),
            now_iso: now_iso(),
        }
    }

    /// Kirim aksi ke reducer; jadwalkan persistensi atomik, segarkan cache review,
    /// dan sinkronkan audio/SFX.
    pub fn apply(&mut self, action: Action) {
        let is_debounced = PersistScheduler::is_debounced_action(&action);
        let sync_profile = matches!(
            action,
            Action::StartAdventure { .. }
                | Action::UpdateProfile { .. }
                | Action::ResetProgress
                | Action::ImportSave { .. }
        );

        let ctx = self.ctx();
        let old = std::mem::take(&mut self.state);
        let (new_state, effects) = Reducer::apply(old, action, &ctx);
        self.state = new_state;
        self.sync_visual_settings_from_state();

        let mut should_persist = false;
        for effect in effects {
            if matches!(effect, Effect::Persist) {
                should_persist = true;
            }
            self.handle_effect(effect);
        }

        if sync_profile {
            self.title_name = self.state.player_name.clone();
            self.title_avatar = self.state.avatar_id.clone();
        }

        if should_persist {
            if is_debounced {
                self.persist_scheduler.mark_debounced(Instant::now());
            } else {
                self.persist_scheduler.mark_immediate();
            }
        }

        self.cached_today_key = ctx.today_key;
        self.cached_today_checked_at = Instant::now();
        self.recompute_due_review_count();
        self.sync_audio_state();
    }

    fn handle_effect(&mut self, effect: Effect) {
        match effect {
            Effect::LevelUp {
                old_level,
                new_level,
                new_title,
            } => {
                self.level_up = Some((old_level, new_level, new_title));
                self.audio.play_sfx(SfxKind::LevelUp);
                self.motion.trigger_confetti_shower();
                self.motion.trigger_popup(
                    format!("NAIK LEVEL {new_level}!"),
                    color::GOLD,
                    None,
                );
                self.motion
                    .trigger_shake(3.0, 0.22, Some(EdgeFlashKind::VictoryGold));
            }
            Effect::DailyQuestClaimed {
                quest_id,
                xp_gained,
            } => {
                let label = match quest_id {
                    DailyQuestId::Chunk => "1 Chunk Pelajaran",
                    DailyQuestId::Review => "5 Kartu Ulasan",
                    DailyQuestId::Battle => "1 Pertarungan/Dojo",
                };
                self.audio.play_sfx(SfxKind::Victory);
                self.show_toast(format!("Misi Harian selesai ({label})! +{xp_gained} XP"));
                self.motion.trigger_burst(BurstKind::GoldCoins, None);
                self.motion.trigger_popup(
                    format!("+{xp_gained} XP! MISI TUNTAS"),
                    color::GOLD,
                    None,
                );
            }
            Effect::ReviewPotionRefilled { total_potions } => {
                self.audio.play_sfx(SfxKind::Victory);
                self.show_toast(format!(
                    "Ramuan Memori terisi! ({total_potions}/{MAX_REVIEW_MEMORY_POTIONS})"
                ));
                self.motion.trigger_burst(BurstKind::MagicCast, None);
                self.motion
                    .trigger_popup("+1 RAMUAN MEMORI!", color::CYAN, None);
            }
            Effect::StreakShieldConsumed {
                preserved_streak, ..
            } => {
                self.show_toast(format!(
                    "Perisai Streak aktif! Streak {preserved_streak} hari terjaga."
                ));
                self.motion.trigger_burst(BurstKind::MagicCast, None);
                self.motion
                    .trigger_popup("PERISAI STREAK!", color::CYAN, None);
            }
            Effect::ChunkCompletionDenied { .. } => {
                self.audio.play_sfx(SfxKind::Fizzle);
                self.show_toast("Selesaikan semua latihan chunk terlebih dahulu.");
            }
            Effect::RoomDefeated {
                xp_gained,
                base_xp_gained,
                bonus_xp_gained,
                echo_xp_gained,
                unlocked_spell_id,
                ..
            } => {
                self.room_reward = Some(RoomReward {
                    total_xp: xp_gained,
                    base_xp: base_xp_gained,
                    bonus_xp: bonus_xp_gained,
                    echo_xp: echo_xp_gained,
                    unlocked_spell_id,
                });
                self.motion.trigger_confetti_shower();
                self.motion
                    .trigger_popup(format!("+{xp_gained} XP!"), color::GREEN, None);
            }
            Effect::BossDefeated { xp_gained, .. } => {
                self.boss_reward = Some(xp_gained);
                self.motion.trigger_confetti_shower();
                self.motion.trigger_burst(BurstKind::GoldCoins, None);
                self.motion.trigger_popup("BOS KALAH!", color::GOLD, None);
            }
            Effect::TowerQuestCompleted { .. } => {
                self.audio.play_sfx(SfxKind::Victory);
            }
            Effect::CertificateIssued {
                already_issued: false,
                ..
            } => {
                self.audio.play_sfx(SfxKind::Victory);
            }
            Effect::StudySessionLogged {
                bonus_xp_awarded, ..
            } if bonus_xp_awarded > 0 => {
                self.audio.play_sfx(SfxKind::Victory);
            }
            Effect::BossPotionUsed { .. } => {
                self.audio.play_sfx(SfxKind::Cast);
            }
            Effect::BossPotionDenied { .. } | Effect::TowerStepDenied { .. } => {
                self.audio.play_sfx(SfxKind::Fizzle);
            }
            Effect::ImportSucceeded => {
                self.show_toast("Save berhasil diimpor dan disimpan!");
                self.audio.play_sfx(SfxKind::Victory);
            }
            Effect::ImportFailed { message } => {
                self.show_toast(format!("Gagal impor save: {message}"));
                self.audio.play_sfx(SfxKind::Fizzle);
            }
            _ => {}
        }
    }

    /// Sinkronkan pengaturan & tema BGM chiptune aktif sesuai layar/dialog saat ini.
    pub fn sync_audio_state(&mut self) {
        self.audio.sync_settings(
            self.state.sound_enabled,
            self.state.sfx_volume,
            self.state.music_enabled,
            self.state.music_volume,
        );
        let selected_boss_floor_id = match self.dialog {
            Some(Dialog::Boss) => self.boss.as_ref().map(|b| b.floor_id),
            _ => None,
        };
        let is_boss_victory = match self.dialog {
            Some(Dialog::Boss) => self.boss.as_ref().map(|b| b.defeated).unwrap_or(false),
            _ => false,
        };
        let scroll_only_topic_id = match &self.dialog {
            Some(Dialog::Scroll { topic_id }) => Some(topic_id.as_str()),
            _ => None,
        };
        let track = MusicTrack::resolve_for_state(
            self.screen.as_music_view(),
            self.state.active_floor_id,
            selected_boss_floor_id,
            &self.state.defeated_bosses,
            scroll_only_topic_id,
            is_boss_victory,
        );
        self.audio.set_track(track);
    }

    fn flush_save_now(&mut self) {
        match self.storage.save_atomic(&self.state) {
            Ok(()) => {
                self.persist_scheduler.mark_flushed();
            }
            Err(err) => {
                log::error!("gagal menyimpan save atomik: {err}");
                // Tetap tandai flushed agar tidak memicu percobaan tulis tiap frame.
                self.persist_scheduler.mark_flushed();
                self.show_toast(format!("Gagal menyimpan progres lokal: {err}"));
            }
        }
    }

    fn refresh_today_cache_if_stale(&mut self) {
        let now = Instant::now();
        if now.saturating_duration_since(self.cached_today_checked_at)
            >= TODAY_CACHE_REFRESH_INTERVAL
        {
            self.cached_today_checked_at = now;
            let fresh = today_key();
            if fresh != self.cached_today_key {
                self.cached_today_key = fresh;
                self.recompute_due_review_count();
            }
        }
    }

    fn recompute_due_review_count(&mut self) {
        self.cached_due_review_count =
            get_due_review_items(&self.state.review_queue, &self.cached_today_key, 10)
                .total_due_count;
    }

    /// Buka battle ruangan (dari peta dungeon).
    pub fn open_battle(&mut self, topic_id: &str) {
        self.menu_open = false;
        self.boss = None;
        self.lesson = None;
        self.pending_import = None;
        self.pending_import_raw = None;
        self.battle = Some(BattleUi::open(self, topic_id));
        self.dialog = Some(Dialog::Battle);
        self.sync_audio_state();
    }

    /// Buka battle boss lantai.
    pub fn open_boss(&mut self, floor_id: u32) {
        self.menu_open = false;
        self.battle = None;
        self.lesson = None;
        self.pending_import = None;
        self.pending_import_raw = None;
        self.boss = Some(BossUi::open(self, floor_id));
        self.dialog = Some(Dialog::Boss);
        self.sync_audio_state();
    }

    /// Buka pemain chunk pelajaran dengan pengacakan latihan memakai RNG aplikasi.
    pub fn open_lesson(&mut self, chunk_id: &str) {
        self.menu_open = false;
        self.battle = None;
        self.boss = None;
        self.pending_import = None;
        self.pending_import_raw = None;
        self.lesson = Some(LessonUi::open_with_rng(chunk_id, &mut self.rng));
        self.dialog = Some(Dialog::Lesson);
        self.audio.play_sfx(SfxKind::Click);
        self.sync_audio_state();
    }

    /// Buka modal scroll materi untuk nomor topik (`1..=34`, mis. dari tautan Dekoder Simbol).
    pub fn open_scroll_for_topic_num(&mut self, topic_num: u32) {
        if !(1..=34).contains(&topic_num) {
            return;
        }
        let topic_id = format!("topic-{topic_num}");
        if dungeon_data::roadmap::topic_by_id(&topic_id).is_none() {
            return;
        }
        self.menu_open = false;
        self.battle = None;
        self.boss = None;
        self.lesson = None;
        self.pending_import = None;
        self.pending_import_raw = None;
        self.dialog = Some(Dialog::Scroll { topic_id });
        self.audio.play_sfx(SfxKind::Click);
        self.sync_audio_state();
    }

    /// Tutup dialog yang sedang terbuka.
    pub fn close_dialog(&mut self) {
        self.dialog = None;
        self.battle = None;
        self.boss = None;
        self.lesson = None;
        self.pending_import = None;
        self.pending_import_raw = None;
        self.sync_audio_state();
    }

    /// Jumlah item review yang jatuh tempo hari ini (di-cache agar O(1) tiap frame).
    #[inline]
    pub fn due_review_count(&self) -> usize {
        self.cached_due_review_count
    }

    /// Kunci tanggal lokal hari ini yang sedang di-cache (`YYYY-MM-DD`).
    #[inline]
    pub fn cached_today_key(&self) -> &str {
        &self.cached_today_key
    }

    /// Majukan timer Pomodoro latar saat pengguna berada di luar layar Camp
    /// (1 Hz repaint hanya saat berjalan — nol beban CPU saat mati).
    fn tick_background_pomodoro(&mut self, ui: &Ui) {
        if self.screen == Screen::Camp || !self.camp.pomodoro_running {
            return;
        }
        if let Some(last) = self.camp.pomodoro_last_tick {
            let elapsed = last.elapsed();
            if let Some(left) = self.camp.pomodoro_left {
                if elapsed >= left {
                    self.camp.pomodoro_left = Some(Duration::ZERO);
                    self.camp.pomodoro_running = false;
                    self.camp.pomodoro_last_tick = None;
                    self.audio.play_sfx(SfxKind::Victory);
                    self.show_toast(
                        "Pomodoro 25 menit selesai! Buka Camp untuk mencatat sesi.",
                    );
                    return;
                } else {
                    self.camp.pomodoro_left = Some(left - elapsed);
                }
            }
        }
        self.camp.pomodoro_last_tick = Some(Instant::now());
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    // ========================================================================
    // RENDER UTAMA SATU FRAME
    // ========================================================================

    /// Gambar seluruh UI untuk satu frame (`egui 0.37`: panel & konten di dalam `Ui` root).
    pub fn show(&mut self, ui: &mut Ui) {
        // 0a. Mulai frame mesin gerak piksel 16-bit (hormati reduce_motion & PerformanceMode).
        let frame_motion = self.motion.begin_frame(
            ui.ctx(),
            screen_index(self.screen),
            self.state.reduce_motion,
            self.state.performance_mode,
        );
        // 0b. Pastikan font baca yang dipersist sudah sinkron dengan `egui::Context`.
        self.sync_reading_font_to_ctx(ui.ctx());
        // 1. Flush simpanan lokal bila jadwal immediate / debounce 400 ms sudah jatuh tempo.
        if self.persist_scheduler.should_flush(Instant::now()) {
            self.flush_save_now();
        }
        // 2. Segarkan cache tanggal & due review hanya setiap 30 detik / pergantian hari.
        self.refresh_today_cache_if_stale();
        // 3. Jaga timer Pomodoro tetap jalan di latar (1 Hz) bila pengguna pindah layar.
        self.tick_background_pomodoro(ui);

        if self.screen == Screen::Title {
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(color::ABYSS))
                .show(ui, |ui| {
                    crate::ui::screens::title::show_title(self, ui);
                });
        } else {
            self.show_top_bar(ui, frame_motion);
            self.show_bottom_nav(ui, frame_motion);
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(color::ABYSS))
                .show(ui, |ui| {
                    let avail = ui.available_width();
                    let max_w = theme::CONTENT_MAX_WIDTH.min((avail - 20.0).max(280.0));
                    let gutter = ((avail - max_w) * 0.5).max(10.0);
                    egui::ScrollArea::vertical()
                        .id_salt(("screen_scroll", self.screen.as_music_view()))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            with_horizontal_gutter(ui, gutter, |ui| {
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    let inner_w = max_w.min(ui.available_width());
                                    ui.set_min_width(inner_w);
                                    ui.set_max_width(inner_w);
                                    let slide_offset = frame_motion.screen_slide_y.max(0.0);
                                    ui.add_space(8.0 + slide_offset);
                                    match self.screen {
                                        Screen::Dungeon => {
                                            crate::ui::screens::dungeon::show_dungeon(self, ui)
                                        }
                                        Screen::Grimoire => {
                                            crate::ui::screens::grimoire::show_grimoire(self, ui)
                                        }
                                        Screen::Review => {
                                            crate::ui::screens::review::show_review(self, ui)
                                        }
                                        Screen::Camp => {
                                            crate::ui::screens::camp::show_camp(self, ui)
                                        }
                                        Screen::Dashboard => {
                                            crate::ui::screens::dashboard::show_dashboard(self, ui)
                                        }
                                        Screen::Inventory => {
                                            crate::ui::screens::inventory::show_inventory(self, ui)
                                        }
                                        Screen::Tower => {
                                            crate::ui::screens::tower::show_tower(self, ui)
                                        }
                                        Screen::Settings => {
                                            crate::ui::screens::settings::show_settings(self, ui)
                                        }
                                        Screen::Title => unreachable!(),
                                    }
                                    let extra_bottom =
                                        if self.toast.is_some() { 68.0 } else { 12.0 };
                                    ui.add_space(extra_bottom);
                                });
                            });
                        });
                });
        }

        // Laci navigasi 2-kolom (`Lainnya` / `☰`).
        if self.menu_open && self.screen != Screen::Title {
            self.show_nav_drawer(ui, frame_motion);
        } else {
            ui.ctx().data_mut(|d| {
                d.remove_temp::<(u64, f64)>(egui::Id::unique("nav_drawer_open_anim"));
            });
        }

        // Toast mengambang yang otomatis hilang setelah 3.5 dtk (Order::Foreground).
        self.show_toast_banner(ui, frame_motion);

        // Dialog & modal naik level di atas layar.
        self.show_dialog(ui);
        self.show_level_up(ui, frame_motion);

        // Sinkronkan tema BGM bila layar atau dialog baru saja berubah pada frame ini.
        self.sync_audio_state();

        // Serap antrean VFX lintas-widget, gambar partikel/popup/kilatan lapisan depan,
        // lalu terbitkan jadwal repaint tunggal optimal (0% beban idle saat tenang).
        self.motion.drain_queued(ui.ctx());
        self.motion.paint_overlay(ui.ctx());
        motion::flush_schedule(ui.ctx());

        // Overlay CRT satu-mesh (bawaan MATI; juga nonaktif saat reduce_motion).
        if self.crt_enabled && !self.state.reduce_motion {
            self.paint_crt(ui);
        }
    }

    // ========================================================================
    // CHROME PORTRET RINGKAS (BILAH ATAS ≤ 56 dp + NAV BAWAH 52 dp + LACI)
    // ========================================================================

    /// Bilah atas ringkas (`≤ 56 dp` + `safe_top_dp`):
    /// Avatar 30px + Baris 1 (18 dp: Nama + `Lv.X` + Streak + pil Pomodoro 16 dp)
    /// + celah 4 dp + Baris 2 (15 dp slim XP bar berbayang) + tombol `☰` 48×48 dp.
    fn show_top_bar(&mut self, ui: &mut Ui, frame_motion: FrameMotionCtx) {
        let level = get_level_progress(self.state.xp);
        let relic_effects = get_active_relic_effects(&self.state.relics);
        let streak = get_display_streak_with_shield(
            self.state.streak,
            self.state.last_active_date.as_deref(),
            &self.cached_today_key,
            self.state.streak_shield.last_used_week.as_deref(),
            relic_effects.streak_shield_enabled,
        );
        let pomodoro_pill = if self.camp.pomodoro_running {
            self.camp.pomodoro_left.map(|left| {
                let secs = left.as_secs();
                format!("{:02}:{:02}", secs / 60, secs % 60)
            })
        } else {
            None
        };
        let max_name_chars = if pomodoro_pill.is_some() { 8 } else { 12 };
        let short_name = truncate_with_ellipsis(&self.state.player_name, max_name_chars);
        let xp_frac = (level.progress_percent as f32 / 100.0).clamp(0.0, 1.0);
        let xp_label = format!(
            "{}/{} XP",
            level.xp_in_current_level, level.xp_needed_for_next_level
        );

        let safe_top = self.effective_safe_top_dp();
        let mut open_camp = false;
        let mut toggle_menu = false;

        let panel_resp = egui::Panel::top("top_chrome")
            .show_separator_line(false)
            .frame(
                egui::Frame::default()
                    .fill(color::DUNGEON)
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 2,
                        bottom: 5,
                    }),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if safe_top > 0.0 {
                    ui.add_space(safe_top);
                }
                let avail = ui.available_width();
                let bar_w = theme::CONTENT_MAX_WIDTH.min(avail);
                let side_gutter = ((avail - bar_w) * 0.5).max(0.0);

                with_horizontal_gutter(ui, side_gutter, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(bar_w, TOP_BAR_HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);

                            // Avatar ringkas 30×30 dp (sprite di dalam bingkai emas).
                            let (av_rect, _) = ui.allocate_exact_size(
                                egui::vec2(30.0, 30.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(av_rect, 0.0, color::PANEL_DARK);
                            ui.painter().rect_stroke(
                                av_rect,
                                0.0,
                                Stroke::new(1.5, color::GOLD),
                                egui::StrokeKind::Inside,
                            );
                            sprites::draw_avatar(
                                ui.painter(),
                                av_rect.shrink(2.0),
                                &self.state.avatar_id,
                            );

                            // Area tengah: Baris 1 (18 dp) + celah 4 dp + Baris 2 XP bar (15 dp) = 37 dp.
                            // Sisakan ruang tepat untuk tombol menu 48 dp + jarak 6 dp.
                            let mid_w = (ui.available_width() - theme::TOUCH_MIN - 6.0).max(120.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(mid_w, 37.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                                    // Baris 1 (tinggi ketat 18 dp): Nama + Lv.X + Api Streak + pil Pomodoro 16 dp.
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(mid_w, 18.0),
                                        Layout::left_to_right(Align::Center),
                                        |ui| {
                                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 0.0);
                                            ui.label(theme::pixel_text(
                                                &short_name,
                                                9.0,
                                                color::CREAM,
                                            ));
                                            ui.label(theme::pixel_text(
                                                &format!("Lv.{}", level.level),
                                                8.5,
                                                color::GOLD,
                                            ));
                                            let (fire_rect, _) = ui.allocate_exact_size(
                                                egui::vec2(12.0, 12.0),
                                                egui::Sense::hover(),
                                            );
                                            motion::paint_streak_flame_badge(
                                                ui.painter(),
                                                fire_rect,
                                                streak > 0,
                                                frame_motion,
                                            );
                                            ui.label(theme::readable_text(
                                                &format!("{streak}"),
                                                12.0,
                                                if streak > 0 {
                                                    color::GREEN
                                                } else {
                                                    color::MUTED
                                                },
                                            ));

                                            if let Some(ref timer) = pomodoro_pill {
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if draw_top_pomodoro_pill(
                                                            ui,
                                                            timer,
                                                            frame_motion,
                                                        )
                                                        .clicked()
                                                        {
                                                            open_camp = true;
                                                        }
                                                    },
                                                );
                                            }
                                        },
                                    );

                                    // Celah vertikal bersih 4 dp.
                                    ui.add_space(4.0);

                                    // Baris 2 (tinggi ketat 15 dp): Slim XP bar berbayang tajam + animasi kilau.
                                    draw_slim_xp_bar(
                                        ui,
                                        mid_w,
                                        15.0,
                                        xp_frac,
                                        &xp_label,
                                        frame_motion,
                                    );
                                },
                            );

                            // Tombol menu ☰ 48×48 dp sejajar tengah vertikal.
                            let menu_bg = if self.menu_open {
                                color::GREEN_DARK
                            } else {
                                color::PANEL
                            };
                            let menu_fg = if self.menu_open {
                                color::GOLD
                            } else {
                                color::CREAM
                            };
                            if theme::pixel_icon_only_button(
                                ui,
                                UiIcon::Menu,
                                "Menu Navigasi",
                                menu_bg,
                                menu_fg,
                            )
                            .clicked()
                            {
                                toggle_menu = true;
                            }
                        },
                    );
                });
            });

        // Satu garis pemisah piksel 2 dp tepat di tepi bawah bilah atas (tanpa duplikat).
        let bar_rect = panel_resp.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(bar_rect.left(), bar_rect.bottom() - 1.0),
                Pos2::new(bar_rect.right(), bar_rect.bottom() - 1.0),
            ],
            Stroke::new(2.0, color::BORDER_LIGHT),
        );

        if open_camp {
            self.menu_open = false;
            self.screen = Screen::Camp;
            self.audio.play_sfx(SfxKind::Click);
        }
        if toggle_menu {
            self.menu_open = !self.menu_open;
            self.audio.play_sfx(SfxKind::Click);
        }
    }

    /// Bilah navigasi bawah ringkas (`52 dp` + `safe_bottom_dp`) dengan 5 tab sentuh `≥ 48 dp`.
    fn show_bottom_nav(&mut self, ui: &mut Ui, frame_motion: FrameMotionCtx) {
        let due = self.due_review_count();
        let screen = self.screen;
        let menu_open = self.menu_open;
        let pomodoro_active = self.camp.pomodoro_running;
        let in_more_screen = matches!(
            screen,
            Screen::Dashboard | Screen::Inventory | Screen::Tower | Screen::Settings
        );
        let safe_bottom = self.effective_safe_bottom_dp();

        let target_idx: usize = if menu_open || in_more_screen {
            4
        } else {
            match screen {
                Screen::Dungeon => 0,
                Screen::Grimoire => 1,
                Screen::Review => 2,
                Screen::Camp => 3,
                _ => 4,
            }
        };
        let nav_ind_id = egui::Id::unique("bottom_nav_indicator_x");
        let nav_init_id = egui::Id::unique("bottom_nav_indicator_init");
        let nav_was_init = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(nav_init_id))
            .unwrap_or(false);
        if !nav_was_init {
            ui.ctx().data_mut(|d| d.insert_temp(nav_init_id, true));
        }
        let ind_time = if !nav_was_init || frame_motion.quality.is_minimal() {
            0.0
        } else {
            0.18
        };
        let animated_idx = ui
            .ctx()
            .animate_value_with_time(nav_ind_id, target_idx as f32, ind_time)
            .clamp(0.0, 4.0);
        if !frame_motion.quality.is_minimal() && (animated_idx - target_idx as f32).abs() > 0.005 {
            motion::request_active_frame(ui.ctx());
        }

        let mut next_screen: Option<Screen> = None;
        let mut toggle_drawer = false;

        let nav_resp = egui::Panel::bottom("bottom_nav")
            .show_separator_line(false)
            .frame(
                egui::Frame::default()
                    .fill(color::DUNGEON)
                    .inner_margin(egui::Margin {
                        left: 4,
                        right: 4,
                        top: 2,
                        bottom: 2,
                    }),
            )
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                let avail = ui.available_width();
                let bar_w = theme::CONTENT_MAX_WIDTH.min(avail);
                let side_gutter = ((avail - bar_w) * 0.5).max(0.0);
                let tab_w = (bar_w / 5.0).max(theme::TOUCH_MIN);

                with_horizontal_gutter(ui, side_gutter, |ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(bar_w, BOTTOM_NAV_HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing = Vec2::ZERO;

                            let tab0_resp = draw_bottom_tab(
                                ui,
                                tab_w,
                                BOTTOM_NAV_HEIGHT,
                                UiIcon::Sword,
                                "Dungeon",
                                !menu_open && screen == Screen::Dungeon,
                                None,
                                false,
                                frame_motion,
                            );
                            if tab0_resp.clicked() {
                                next_screen = Some(Screen::Dungeon);
                            }

                            if draw_bottom_tab(
                                ui,
                                tab_w,
                                BOTTOM_NAV_HEIGHT,
                                UiIcon::Book,
                                "Grimoire",
                                !menu_open && screen == Screen::Grimoire,
                                None,
                                false,
                                frame_motion,
                            )
                            .clicked()
                            {
                                next_screen = Some(Screen::Grimoire);
                            }

                            let due_badge = if due > 0 {
                                Some(if due > 99 {
                                    "99+".to_string()
                                } else {
                                    due.to_string()
                                })
                            } else {
                                None
                            };
                            if draw_bottom_tab(
                                ui,
                                tab_w,
                                BOTTOM_NAV_HEIGHT,
                                UiIcon::Refresh,
                                "Ulasan",
                                !menu_open && screen == Screen::Review,
                                due_badge.as_deref(),
                                false,
                                frame_motion,
                            )
                            .clicked()
                            {
                                next_screen = Some(Screen::Review);
                            }

                            if draw_bottom_tab(
                                ui,
                                tab_w,
                                BOTTOM_NAV_HEIGHT,
                                UiIcon::Campfire,
                                "Camp",
                                !menu_open && screen == Screen::Camp,
                                None,
                                pomodoro_active,
                                frame_motion,
                            )
                            .clicked()
                            {
                                next_screen = Some(Screen::Camp);
                            }

                            let tab4_resp = draw_bottom_tab(
                                ui,
                                tab_w,
                                BOTTOM_NAV_HEIGHT,
                                UiIcon::Menu,
                                "Lainnya",
                                menu_open || in_more_screen,
                                None,
                                false,
                                frame_motion,
                            );
                            if tab4_resp.clicked() {
                                toggle_drawer = true;
                            }

                            // Bilah indikator hijau piksel 3 dp yang meluncur mulus antar-tab.
                            let strip_left = tab0_resp.rect.left();
                            let strip_right = tab4_resp.rect.right();
                            let raw_w = tab0_resp.rect.width();
                            let ind_left = motion::pixel_snap(strip_left + animated_idx * raw_w)
                                .clamp(strip_left, (strip_right - 2.0).max(strip_left));
                            let ind_right = motion::pixel_snap(ind_left + raw_w).min(strip_right);
                            let ind_w = (ind_right - ind_left).max(2.0);
                            let ind_top = tab0_resp.rect.top();
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(ind_left, ind_top),
                                    Vec2::new(ind_w, 3.0),
                                ),
                                0.0,
                                color::GREEN,
                            );
                            if ind_w >= 8.0 {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(
                                        Pos2::new(ind_left + 2.0, ind_top),
                                        Vec2::new(ind_w - 4.0, 1.0),
                                    ),
                                    0.0,
                                    Color32::from_rgba_unmultiplied(0xc8, 0xff, 0xd8, 180),
                                );
                            }
                        },
                    );
                });

                if safe_bottom > 0.0 {
                    ui.add_space(safe_bottom);
                }
            });

        // Satu garis pemisah piksel 2 dp tepat di tepi atas bilah navigasi bawah.
        let nav_rect = nav_resp.response.rect;
        ui.painter().line_segment(
            [
                Pos2::new(nav_rect.left(), nav_rect.top() + 1.0),
                Pos2::new(nav_rect.right(), nav_rect.top() + 1.0),
            ],
            Stroke::new(2.0, color::BORDER_LIGHT),
        );

        if let Some(target) = next_screen {
            self.menu_open = false;
            self.screen = target;
            self.audio.play_sfx(SfxKind::Click);
        }
        if toggle_drawer {
            self.menu_open = !self.menu_open;
            self.audio.play_sfx(SfxKind::Click);
        }
    }

    /// Laci navigasi 2-kolom piksel (`Dashboard`, `Inventory`, `Menara`, `Settings`,
    /// `Portal 3D`, `Aula Guild`, toggle cepat Font Baca `Aa`, dan toggle cepat Suara).
    fn show_nav_drawer(&mut self, ui: &mut Ui, frame_motion: FrameMotionCtx) {
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_rect();
        let mut close = false;

        // Lacak waktu buka laci dengan reset berbasis pass counter (instan di Minimal / frame awal headless).
        let cur_pass = ctx.cumulative_pass_nr();
        let drawer_anim_id = egui::Id::unique("nav_drawer_open_anim");
        let open_t = if frame_motion.quality.is_minimal() || frame_motion.now <= 0.01 {
            ctx.data_mut(|d| d.insert_temp(drawer_anim_id, (cur_pass, frame_motion.now - 1.0)));
            1.0_f32
        } else {
            let opened_at = ctx.data_mut(|d| {
                let prev = d.get_temp::<(u64, f64)>(drawer_anim_id);
                let start = match prev {
                    Some((last_pass, start_t)) if cur_pass <= last_pass.saturating_add(2) => {
                        start_t
                    }
                    _ => frame_motion.now,
                };
                d.insert_temp(drawer_anim_id, (cur_pass, start));
                start
            });
            let elapsed = (frame_motion.now - opened_at).max(0.0) as f32;
            const DRAWER_SLIDE_SECS: f32 = 0.18;
            if elapsed < DRAWER_SLIDE_SECS {
                motion::request_active_frame(&ctx);
                motion::ease_out_cubic(elapsed / DRAWER_SLIDE_SECS)
            } else {
                1.0
            }
        };
        let drawer_slide_y = motion::pixel_snap((1.0 - open_t) * 24.0);
        let scrim_alpha = (180.0 * open_t).round().clamp(0.0, 180.0) as u8;

        // Lapisan latar redup di Order::Foreground (sama dengan laci) + Sense::click_and_drag
        // agar seretan maupun ketukan di latar tidak pernah menggulir atau menembus layar belakang.
        egui::Area::new(egui::Id::unique("nav_drawer_backdrop"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .fixed_pos(viewport.min)
            .show(&ctx, |ui| {
                let (rect, resp) =
                    ui.allocate_exact_size(viewport.size(), egui::Sense::click_and_drag());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(scrim_alpha));
                if resp.clicked() {
                    close = true;
                }
            });

        let drawer_w = self.dialog_max_width(ui);
        let safe_top = self.effective_safe_top_dp();
        let safe_bottom = self.effective_safe_bottom_dp();
        let bottom_offset = -(BOTTOM_NAV_HEIGHT + safe_bottom + 10.0) + drawer_slide_y;
        let tower_unlocked = is_floor_unlocked(6, &self.state.defeated_bosses);
        let guild_unlocked = is_floor_unlocked(5, &self.state.defeated_bosses);
        let dlc_unlocked = is_floor_unlocked_with_dlc(
            7,
            &self.state.defeated_bosses,
            self.state.unlocked_dlc_preview,
        );
        let cur_screen = self.screen;
        let cur_font = self.reading_font;
        let sound_on = self.state.sound_enabled;

        let mut nav_target: Option<Screen> = None;
        let mut launch_3d = false;
        let mut open_guild = false;
        let mut open_dlc = false;
        let mut toggle_font = false;
        let mut toggle_sound = false;

        let sheet_resp = egui::Area::new(egui::Id::unique("nav_drawer_sheet"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, bottom_offset])
            .show(&ctx, |ui| {
                ui.set_width(drawer_w);
                theme::pixel_box(ui, PixelBox::Gold, |ui| {
                    // Baris header: `MENU PETUALANG` dan tombol `×` 48×48 dp sejajar satu baris.
                    let header_w = ui.available_width();
                    ui.allocate_ui_with_layout(
                        egui::vec2(header_w, theme::TOUCH_MIN),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let title_w = (header_w - theme::TOUCH_MIN - 8.0).max(100.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(title_w, theme::TOUCH_MIN),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    sprites::paint_ui_icon(ui, UiIcon::Menu, 14.0, color::GOLD);
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::Label::new(theme::pixel_text(
                                            "MENU PETUALANG",
                                            11.0,
                                            color::GOLD,
                                        ))
                                        .wrap(),
                                    );
                                },
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::pixel_icon_only_button(
                                    ui,
                                    UiIcon::Cross,
                                    "Tutup Menu",
                                    color::DUNGEON,
                                    color::CREAM,
                                )
                                .clicked()
                                {
                                    close = true;
                                }
                            });
                        },
                    );
                    ui.add_space(6.0);

                    let max_drawer_h = (viewport.height()
                        - TOP_BAR_HEIGHT
                        - BOTTOM_NAV_HEIGHT
                        - safe_top
                        - safe_bottom
                        - 120.0)
                        .max(180.0);
                    egui::ScrollArea::vertical()
                        .max_height(max_drawer_h)
                        .show(ui, |ui| {
                            let col_w = ((ui.available_width() - 8.0) * 0.5).floor().max(110.0);
                            egui::Grid::new("nav_drawer_grid")
                                .num_columns(2)
                                .spacing([8.0, 8.0])
                                .min_col_width(col_w)
                                .show(ui, |ui| {
                                    // Baris 1: Statistik | Inventori
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            let (bg, fg) =
                                                drawer_btn_colors(cur_screen == Screen::Dashboard);
                                            if theme::pixel_icon_button_full_width(
                                                ui,
                                                UiIcon::Trophy,
                                                "Statistik",
                                                bg,
                                                fg,
                                            )
                                            .clicked()
                                            {
                                                nav_target = Some(Screen::Dashboard);
                                            }
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            let (bg, fg) =
                                                drawer_btn_colors(cur_screen == Screen::Inventory);
                                            if theme::pixel_icon_button_full_width(
                                                ui,
                                                UiIcon::Shield,
                                                "Inventori",
                                                bg,
                                                fg,
                                            )
                                            .clicked()
                                            {
                                                nav_target = Some(Screen::Inventory);
                                            }
                                        },
                                    );
                                    ui.end_row();

                                    // Baris 2: Menara Master (dengan lencana gembok saat terkunci) | Pengaturan
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            let (icon, label, bg, fg) = if tower_unlocked {
                                                let (bg, fg) =
                                                    drawer_btn_colors(cur_screen == Screen::Tower);
                                                (UiIcon::Crown, "Menara L6", bg, fg)
                                            } else if cur_screen == Screen::Tower {
                                                (
                                                    UiIcon::Lock,
                                                    "Menara (L6)",
                                                    color::PANEL,
                                                    color::MUTED,
                                                )
                                            } else {
                                                (
                                                    UiIcon::Lock,
                                                    "Menara (L6)",
                                                    color::DUNGEON,
                                                    color::MUTED,
                                                )
                                            };
                                            if theme::pixel_icon_button_full_width(
                                                ui, icon, label, bg, fg,
                                            )
                                            .clicked()
                                            {
                                                nav_target = Some(Screen::Tower);
                                            }
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            let (bg, fg) =
                                                drawer_btn_colors(cur_screen == Screen::Settings);
                                            if theme::pixel_icon_button_full_width(
                                                ui,
                                                UiIcon::Scroll,
                                                "Pengaturan",
                                                bg,
                                                fg,
                                            )
                                            .clicked()
                                            {
                                                nav_target = Some(Screen::Settings);
                                            }
                                        },
                                    );
                                    ui.end_row();

                                    // Baris 3: Portal 3D | Aula Guild (1 baris seragam 48 dp)
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            if theme::pixel_icon_button_full_width(
                                                ui,
                                                UiIcon::Portal3D,
                                                "Portal 3D",
                                                color::DUNGEON,
                                                color::CYAN,
                                            )
                                            .clicked()
                                            {
                                                launch_3d = true;
                                            }
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            let icon = if guild_unlocked {
                                                UiIcon::Sword
                                            } else {
                                                UiIcon::Lock
                                            };
                                            if theme::pixel_icon_button_full_width(
                                                ui,
                                                icon,
                                                "Aula Guild",
                                                color::RED_BOX_BG,
                                                color::GOLD,
                                            )
                                            .clicked()
                                            {
                                                open_guild = true;
                                            }
                                        },
                                    );
                                    ui.end_row();

                                    // Baris 4: Toggle cepat Reading Font (Aa) | Toggle cepat Audio
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            let font_label = match cur_font {
                                                ReadingFont::Comfortable => "Aa: Nyaman",
                                                ReadingFont::Retro => "Aa: Retro",
                                            };
                                            if theme::pixel_icon_button_full_width(
                                                ui,
                                                UiIcon::Eye,
                                                font_label,
                                                color::PANEL_INNER,
                                                color::CREAM,
                                            )
                                            .clicked()
                                            {
                                                toggle_font = true;
                                            }
                                        },
                                    );
                                    ui.allocate_ui_with_layout(
                                        egui::vec2(col_w, theme::TOUCH_MIN),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_width(col_w);
                                            let (icon, label, bg) = if sound_on {
                                                (UiIcon::SoundOn, "Suara: ON", color::GREEN_DARK)
                                            } else {
                                                (UiIcon::SoundOff, "Suara: OFF", color::DUNGEON)
                                            };
                                            if theme::pixel_icon_button_full_width(
                                                ui,
                                                icon,
                                                label,
                                                bg,
                                                color::CREAM,
                                            )
                                            .clicked()
                                            {
                                                toggle_sound = true;
                                            }
                                        },
                                    );
                                    ui.end_row();
                                });

                            if dlc_unlocked {
                                ui.add_space(8.0);
                                if theme::pixel_icon_button_full_width(
                                    ui,
                                    UiIcon::Dlc,
                                    "Sayap GenAI (L7 DLC)",
                                    color::PURPLE_BOX_BG,
                                    color::PURPLE,
                                )
                                .clicked()
                                {
                                    open_dlc = true;
                                }
                            }
                        });

                    let core_rooms = crate::ui::screens::tower::count_core_rooms_completed(
                        &self.state.completed_rooms,
                    );
                    let core_bosses = crate::ui::screens::tower::count_core_bosses_defeated(
                        &self.state.defeated_bosses,
                    );
                    let total_relics = crate::ui::screens::tower::count_all_relics();
                    ui.add_space(8.0);
                    ui.add(
                        egui::Label::new(theme::readable_text(
                            &format!(
                                "Progres: {core_rooms}/28 Inti · {core_bosses}/5 Boss · {}/{total_relics} Relik",
                                self.state.relics.len(),
                            ),
                            12.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(8.0);
                });
            });

        // Jaga lembar laci tetap di atas scrim meski pengguna menyeret backdrop.
        if self.dialog.is_none() && self.level_up.is_none() {
            ctx.move_to_top(sheet_resp.response.layer_id);
        }

        if close {
            self.menu_open = false;
            self.audio.play_sfx(SfxKind::Click);
        }
        if let Some(target) = nav_target {
            self.menu_open = false;
            self.screen = target;
            self.audio.play_sfx(SfxKind::Click);
        }
        if launch_3d {
            self.open_dungeon_3d();
        }
        if open_guild {
            self.menu_open = false;
            if guild_unlocked {
                self.apply(Action::SelectFloor { floor_id: 5 });
                self.screen = Screen::Dungeon;
                self.audio.play_sfx(SfxKind::Click);
            } else {
                self.show_toast(
                    "Aula Guild (Lantai 5) terbuka setelah mengalahkan Boss Lantai 4.",
                );
                self.audio.play_sfx(SfxKind::Fizzle);
            }
        }
        if open_dlc {
            self.menu_open = false;
            self.apply(Action::SelectFloor { floor_id: 7 });
            self.screen = Screen::Dungeon;
            self.audio.play_sfx(SfxKind::Click);
        }
        if toggle_font {
            let next = match cur_font {
                ReadingFont::Comfortable => ReadingFont::Retro,
                ReadingFont::Retro => ReadingFont::Comfortable,
            };
            self.set_reading_font(&ctx, next);
            self.audio.play_sfx(SfxKind::Click);
        }
        if toggle_sound {
            self.apply(Action::ToggleSound);
            self.audio.play_sfx(SfxKind::Click);
        }
    }

    /// Banner toast mengambang yang otomatis hilang setelah ~3.5 detik (atau satu ketukan).
    fn show_toast_banner(&mut self, ui: &mut Ui, frame_motion: FrameMotionCtx) {
        let Some(msg) = self.toast.clone() else {
            self.toast_shown_at = None;
            self.toast_last_text = None;
            return;
        };

        let now = Instant::now();
        let is_new_message = self.toast_last_text.as_deref() != Some(msg.as_str());
        if self.toast_shown_at.is_none() || is_new_message {
            self.toast_shown_at = Some(now);
            self.toast_last_text = Some(msg.clone());
        }

        let (elapsed, remaining) = if let Some(shown_at) = self.toast_shown_at {
            let elapsed = now.saturating_duration_since(shown_at);
            if elapsed >= TOAST_DURATION {
                self.toast = None;
                self.toast_shown_at = None;
                self.toast_last_text = None;
                return;
            }
            (elapsed, TOAST_DURATION - elapsed)
        } else {
            (Duration::ZERO, TOAST_DURATION)
        };

        // Jangan tutupi footer modal/dialog atau laci navigasi yang sedang terbuka.
        if self.dialog.is_some() || self.level_up.is_some() || self.menu_open {
            ui.ctx().request_repaint_after(remaining);
            return;
        }

        let elapsed_s = elapsed.as_secs_f32();
        let remaining_s = remaining.as_secs_f32();

        let (slide_y, opacity) = if frame_motion.quality.is_minimal() {
            ui.ctx().request_repaint_after(remaining);
            (0.0_f32, 1.0_f32)
        } else {
            let enter_y = if frame_motion.now <= 0.01 || elapsed_s >= TOAST_ENTER_SECS {
                0.0
            } else {
                let eased = motion::ease_out_back(elapsed_s / TOAST_ENTER_SECS);
                motion::request_active_frame(ui.ctx());
                motion::pixel_snap((1.0 - eased) * 18.0)
            };

            let fade_alpha = if remaining_s < TOAST_FADE_OUT_SECS {
                motion::request_active_frame(ui.ctx());
                motion::clamp01(remaining_s / TOAST_FADE_OUT_SECS)
            } else {
                let until_fade = remaining
                    .saturating_sub(Duration::from_millis(250))
                    .max(Duration::from_millis(16));
                ui.ctx().request_repaint_after(until_fade);
                1.0
            };

            (enter_y, fade_alpha)
        };

        let ctx = ui.ctx().clone();
        let max_w = self.dialog_max_width(ui);
        let safe_bottom = self.effective_safe_bottom_dp();
        let base_bottom_offset = if self.screen == Screen::Title {
            -(safe_bottom + 12.0)
        } else {
            -(BOTTOM_NAV_HEIGHT + safe_bottom + 10.0)
        };
        let bottom_offset = base_bottom_offset + slide_y;
        let mut dismiss = false;

        egui::Area::new(egui::Id::unique("app_toast_banner"))
            .order(egui::Order::Foreground)
            .fade_in(false)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, bottom_offset])
            .show(&ctx, |ui| {
                ui.set_max_width(max_w);
                ui.multiply_opacity(opacity);
                egui::Frame::default()
                    .fill(color::GOLD_BOX_BG)
                    .stroke(Stroke::new(2.0, color::GOLD))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            let (sparkle_col, sparkle_scale) =
                                if frame_motion.quality.is_minimal() {
                                    (color::GOLD, 1.0_f32)
                                } else {
                                    let wave = ((frame_motion.now as f32 * 7.5).sin() * 0.5 + 0.5)
                                        .clamp(0.0, 1.0);
                                    motion::request_ambient_frame(&ctx);
                                    if wave > 0.65 {
                                        (color::CREAM, 1.12)
                                    } else if wave > 0.30 {
                                        (color::GOLD, 1.0)
                                    } else {
                                        (color::ORANGE, 0.90)
                                    }
                                };
                            let (sp_rect, _) = ui.allocate_exact_size(
                                egui::vec2(16.0, 16.0),
                                egui::Sense::hover(),
                            );
                            let draw_sz =
                                motion::pixel_snap(16.0 * sparkle_scale).clamp(12.0, 18.0);
                            sprites::draw_ui_icon(
                                ui.painter(),
                                Rect::from_center_size(sp_rect.center(), Vec2::splat(draw_sz)),
                                UiIcon::Sparkle,
                                sparkle_col,
                            );

                            let label_w = (max_w - 104.0).max(120.0);
                            ui.allocate_ui(egui::vec2(label_w, 0.0), |ui| {
                                ui.add(
                                    egui::Label::new(theme::readable_text(
                                        &msg,
                                        13.5,
                                        color::CREAM,
                                    ))
                                    .wrap(),
                                );
                            });
                            if theme::pixel_icon_only_button(
                                ui,
                                UiIcon::Cross,
                                "Tutup Notifikasi",
                                color::DUNGEON,
                                color::GOLD,
                            )
                            .clicked()
                            {
                                dismiss = true;
                            }
                        });
                    });
            });

        if dismiss {
            self.toast = None;
            self.toast_shown_at = None;
            self.toast_last_text = None;
        }
    }

    // ========================================================================
    // DIALOG & MODAL
    // ========================================================================

    /// Dialog modal yang sedang terbuka.
    fn show_dialog(&mut self, ui: &mut Ui) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let ctx = ui.ctx().clone();

        match dialog {
            Dialog::Battle => {
                if let Some(mut battle) = self.battle.take() {
                    let open = crate::ui::dialogs::battle::show_battle(self, &ctx, &mut battle);
                    if open {
                        self.battle = Some(battle);
                    } else {
                        self.dialog = None;
                    }
                }
            }
            Dialog::Boss => {
                if let Some(mut boss) = self.boss.take() {
                    let open = crate::ui::dialogs::boss::show_boss(self, &ctx, &mut boss);
                    if open {
                        self.boss = Some(boss);
                    } else {
                        self.dialog = None;
                    }
                }
            }
            Dialog::Scroll { topic_id } => {
                let open = crate::ui::dialogs::scroll::show_scroll(self, &ctx, &topic_id);
                if !open
                    && matches!(&self.dialog, Some(Dialog::Scroll { topic_id: cur }) if cur == &topic_id)
                {
                    self.dialog = None;
                }
            }
            Dialog::Lesson => {
                if let Some(mut lesson) = self.lesson.take() {
                    let open = crate::ui::dialogs::lesson::show_lesson(self, &ctx, &mut lesson);
                    if matches!(self.dialog, Some(Dialog::Lesson)) {
                        if open {
                            self.lesson = Some(lesson);
                        } else {
                            self.dialog = None;
                        }
                    }
                }
            }
            Dialog::ImportConfirm => {
                self.show_import_confirm_dialog(&ctx);
            }
            Dialog::Notice { title, body } => {
                let mut open = true;
                let mut close = false;
                theme::show_compact_mobile_modal_with_footer(
                    &ctx,
                    "modal_notice",
                    &title,
                    self.effective_safe_top_dp(),
                    self.effective_safe_bottom_dp(),
                    340.0,
                    &mut open,
                    |ui| {
                        theme::pixel_box(ui, PixelBox::Normal, |ui| {
                            ui.add(
                                egui::Label::new(theme::vt_text(&body, 20.0, color::CREAM)).wrap(),
                            );
                        });
                    },
                    |ui| {
                        if theme::pixel_icon_button_full_width(
                            ui,
                            UiIcon::Check,
                            "Tutup",
                            color::GREEN_DARK,
                            color::CREAM,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    },
                );
                if close || !open {
                    self.dialog = None;
                    self.audio.play_sfx(SfxKind::Click);
                }
            }
        }
    }

    /// Dialog pratinjau & konfirmasi sebelum menimpa progres lokal dengan file save impor (M4).
    fn show_import_confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some((_, preview)) = self.pending_import.clone() else {
            self.dialog = None;
            return;
        };

        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;

        theme::show_compact_mobile_modal_with_footer(
            ctx,
            "modal_import_confirm",
            "KONFIRMASI IMPOR SAVE",
            self.effective_safe_top_dp(),
            self.effective_safe_bottom_dp(),
            460.0,
            &mut open,
            |ui| {
                theme::pixel_box(ui, PixelBox::Gold, |ui| {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Scroll,
                        &preview.player_name,
                        12.0,
                        color::CREAM,
                    );
                    ui.add_space(6.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("Level {} · {} XP", preview.level, preview.xp),
                            20.0,
                            color::GOLD,
                        ))
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!(
                                "Ruangan selesai: {}/28 · Boss dikalahkan: {}/5",
                                preview.completed_rooms, preview.defeated_bosses
                            ),
                            19.0,
                            color::GREEN,
                        ))
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!(
                                "Quest Menara: {}/7 · Kartu ulasan: {}",
                                preview.completed_tower_quests, preview.review_items
                            ),
                            19.0,
                            color::CYAN,
                        ))
                        .wrap(),
                    );
                });
                ui.add_space(10.0);
                theme::pixel_box(ui, PixelBox::Red, |ui| {
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Menerapkan save ini akan menggantikan progres lokal saat ini. Lanjutkan?",
                            19.0,
                            Color32::from_rgb(255, 130, 140),
                        ))
                        .wrap(),
                    );
                });
            },
            |ui| {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Check,
                    "Terapkan Save",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    confirm = true;
                }
                ui.add_space(6.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Cross,
                    "Batal",
                    color::DUNGEON,
                    color::CREAM,
                )
                .clicked()
                {
                    cancel = true;
                }
            },
        );

        if confirm {
            self.confirm_pending_import();
        } else if cancel || !open {
            self.pending_import = None;
            self.pending_import_raw = None;
            self.dialog = None;
            self.audio.play_sfx(SfxKind::Click);
        }
    }

    /// Terapkan save yang sedang menunggu di `pending_import` melalui `Action::ImportSave`
    /// dan segera tulis secara atomik ke disk.
    pub fn confirm_pending_import(&mut self) {
        let parsed = self.pending_import.take();
        let raw_opt = self.pending_import_raw.take();
        self.dialog = None;

        let raw_json = match raw_opt {
            Some(raw) => raw,
            None => match parsed.and_then(|(st, _)| storage::export_for_user(&st).ok()) {
                Some(serialized) => serialized,
                None => {
                    self.show_toast("Tidak ada data impor yang siap diterapkan.");
                    return;
                }
            },
        };

        self.apply(Action::ImportSave { raw_json });
        self.flush_save_now();
        if self.state.has_started {
            self.screen = Screen::Dungeon;
        }
        self.sync_audio_state();
    }

    /// Modal naik level (dari `Effect::LevelUp`).
    fn show_level_up(&mut self, ui: &mut Ui, frame_motion: FrameMotionCtx) {
        let Some((old_level, new_level, title)) = self.level_up.clone() else {
            return;
        };
        let avatar_id = self.state.avatar_id.clone();
        let ctx = ui.ctx().clone();
        let mut open = true;
        let mut close = false;

        theme::show_compact_mobile_modal_with_footer(
            &ctx,
            "modal_level_up",
            "NAIK LEVEL!",
            self.effective_safe_top_dp(),
            self.effective_safe_bottom_dp(),
            380.0,
            &mut open,
            |ui| {
                theme::pixel_box(ui, PixelBox::Gold, |ui| {
                    ui.vertical_centered(|ui| {
                        let hero_w = ui.available_width().max(160.0);
                        let (hero_box_rect, _) = ui.allocate_exact_size(
                            egui::vec2(hero_w, 72.0),
                            egui::Sense::hover(),
                        );
                        motion::paint_celebration_stars(ui.painter(), hero_box_rect, frame_motion);

                        let bob_y = if frame_motion.quality.is_minimal() {
                            0.0
                        } else {
                            motion::pixel_snap(((frame_motion.now as f32) * 6.0).sin().abs() * -4.0)
                        };
                        let lift_frac = (-bob_y / 4.0).clamp(0.0, 1.0);
                        let shadow_w = motion::pixel_snap(34.0 - lift_frac * 6.0);
                        let base_y = hero_box_rect.center().y + 2.0;
                        let avatar_cx = motion::pixel_snap(hero_box_rect.center().x - 28.0);
                        let trophy_cx = motion::pixel_snap(hero_box_rect.center().x + 28.0);

                        // Bayangan piksel di bawah avatar (mengecil halus saat melompat).
                        ui.painter().rect_filled(
                            Rect::from_center_size(
                                Pos2::new(avatar_cx, base_y + 22.0),
                                Vec2::new(shadow_w, 5.0),
                            ),
                            0.0,
                            Color32::from_rgba_unmultiplied(0x08, 0x06, 0x12, 165),
                        );
                        let avatar_rect = Rect::from_center_size(
                            Pos2::new(avatar_cx, base_y + bob_y),
                            Vec2::splat(44.0),
                        );
                        sprites::draw_avatar(ui.painter(), avatar_rect, &avatar_id);

                        let trophy_rect = Rect::from_center_size(
                            Pos2::new(trophy_cx, base_y),
                            Vec2::splat(40.0),
                        );
                        sprites::draw_ui_icon(ui.painter(), trophy_rect, UiIcon::Trophy, color::GOLD);

                        ui.add_space(8.0);
                        ui.label(theme::pixel_text(
                            &format!("Lv.{old_level} → Lv.{new_level}"),
                            16.0,
                            color::GREEN,
                        ));
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("Gelar baru: {title}"),
                                22.0,
                                color::GOLD,
                            ))
                            .wrap(),
                        );
                        ui.add_space(8.0);
                    });
                });
            },
            |ui| {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Check,
                    "Lanjutkan Petualangan",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    close = true;
                }
            },
        );

        if close || !open {
            self.level_up = None;
            self.audio.play_sfx(SfxKind::Click);
        }
    }

    // ========================================================================
    // OVERLAY CRT SATU-MESH (1 DRAW CALL, BAWAAN MATI)
    // ========================================================================

    /// Overlay scanline CRT + vignette halus digabung dalam **1 `egui::Mesh` tunggal**
    /// (1 draw call GPU, alih-alih 200+ `rect_filled`). Bawaan mati (`crt_enabled = false`).
    fn paint_crt(&self, ui: &mut Ui) {
        let ctx = ui.ctx();
        let screen = ctx.viewport_rect();
        if !screen.is_positive() {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            self.crt_layer,
        ));
        let mesh = build_crt_scanline_mesh(screen);
        painter.add(egui::Shape::mesh(mesh));
    }
}

/// Bangun 1 `egui::Mesh` berisi seluruh garis scanline CRT (tiap 4 dp) + vignette
/// tepi atas & bawah dalam satu draw call tunggal.
fn build_crt_scanline_mesh(screen: Rect) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    if !screen.is_positive() {
        return mesh;
    }
    let step = 4.0_f32;
    let est_lines = ((screen.height() / step).ceil() as usize).saturating_add(3);
    mesh.reserve_vertices(est_lines * 4);
    mesh.reserve_triangles(est_lines * 2);

    let line_color = Color32::from_black_alpha(15);
    let edge_color = Color32::from_black_alpha(28);

    let push_quad = |mesh: &mut egui::Mesh, rect: Rect, color: Color32| {
        let base = mesh.vertices.len() as u32;
        let uv = egui::epaint::WHITE_UV;
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.left_top(),
            uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.right_top(),
            uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.right_bottom(),
            uv,
            color,
        });
        mesh.vertices.push(egui::epaint::Vertex {
            pos: rect.left_bottom(),
            uv,
            color,
        });
        mesh.indices.extend_from_slice(&[
            base,
            base + 1,
            base + 2,
            base,
            base + 2,
            base + 3,
        ]);
    };

    let mut y = screen.top();
    while y < screen.bottom() {
        let top = y + 2.0;
        if top < screen.bottom() {
            let bottom = (top + 2.0).min(screen.bottom());
            push_quad(
                &mut mesh,
                Rect::from_min_max(Pos2::new(screen.left(), top), Pos2::new(screen.right(), bottom)),
                line_color,
            );
        }
        y += step;
    }

    let edge_h = 10.0_f32.min(screen.height() * 0.25);
    push_quad(
        &mut mesh,
        Rect::from_min_size(screen.left_top(), Vec2::new(screen.width(), edge_h)),
        edge_color,
    );
    push_quad(
        &mut mesh,
        Rect::from_min_size(
            Pos2::new(screen.left(), screen.bottom() - edge_h),
            Vec2::new(screen.width(), edge_h),
        ),
        edge_color,
    );

    mesh
}

/// Terapkan margin kiri-kanan simetris tanpa `vertical_centered` (aman untuk layar
/// lebar > 684 dp karena `egui::Margin` memakai `i8` maks 127 dp).
fn with_horizontal_gutter(ui: &mut Ui, total_gutter: f32, add_contents: impl FnOnce(&mut Ui)) {
    let rem = total_gutter.round().max(0.0);
    if rem <= 0.0 {
        add_contents(ui);
    } else if rem <= 127.0 {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(rem as i8, 0))
            .show(ui, add_contents);
    } else {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(127, 0))
            .show(ui, |ui| {
                with_horizontal_gutter(ui, rem - 127.0, add_contents);
            });
    }
}

/// Pil Pomodoro ringkas 16 dp di Baris 1 bilah atas (tidak pernah menabrak XP bar di Baris 2).
fn draw_top_pomodoro_pill(
    ui: &mut Ui,
    timer: &str,
    frame_motion: FrameMotionCtx,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(44.0, 16.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            Color32::from_rgb(0xff, 0xd1, 0x66)
        } else {
            color::GOLD
        };
        let painter = ui.painter();
        if !frame_motion.quality.is_minimal() {
            let pulse = ((frame_motion.now as f32 * 4.5).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let glow_alpha = (65.0 + pulse * 145.0).round().clamp(0.0, 255.0) as u8;
            painter.rect_stroke(
                rect.expand(1.0),
                0.0,
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(0xf5, 0xb9, 0x35, glow_alpha)),
                egui::StrokeKind::Inside,
            );
            motion::request_ambient_frame(ui.ctx());
        }
        painter.rect_filled(rect, 0.0, fill);
        let stroke_col = if !frame_motion.quality.is_minimal()
            && ((frame_motion.now as f32 * 4.5).sin() > 0.3)
        {
            Color32::from_rgb(0xff, 0xfb, 0xec)
        } else {
            color::CREAM
        };
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, stroke_col),
            egui::StrokeKind::Inside,
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            timer,
            egui::FontId::new(10.5, egui::FontFamily::Monospace),
            color::ABYSS,
        );
    }
    resp.on_hover_text("Pomodoro berjalan — ketuk untuk membuka Camp")
}

fn drawer_btn_colors(active: bool) -> (Color32, Color32) {
    if active {
        (color::GREEN, color::ABYSS)
    } else {
        (color::PANEL_INNER, color::CREAM)
    }
}

/// Potong teks secara aman pada batas karakter Unicode dengan elipsis ASCII (`...`)
/// jika melebihi `max_chars` agar tetap tampil tajam pada font `PressStart2P`.
fn truncate_with_ellipsis(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        text.to_string()
    } else if max_chars <= 3 {
        text.chars().take(max_chars).collect()
    } else {
        let mut out: String = text.chars().take(max_chars - 3).collect();
        out.push_str("...");
        out
    }
}

/// Bilah XP tipis inline untuk bilah atas ringkas (tinggi 15 dp) dengan animasi halus,
/// kilau piksel saat XP naik, dan teks berbayang tajam.
fn draw_slim_xp_bar(
    ui: &mut Ui,
    width: f32,
    height: f32,
    fraction: f32,
    label: &str,
    frame_motion: FrameMotionCtx,
) {
    let frac = fraction.clamp(0.0, 1.0);
    let xp_anim_id = egui::Id::unique("top_xp_frac");
    let xp_init_id = egui::Id::unique("top_xp_frac_init");
    let was_init = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(xp_init_id))
        .unwrap_or(false);
    if !was_init {
        ui.ctx().data_mut(|d| d.insert_temp(xp_init_id, true));
    }
    let anim_time = if !was_init || frame_motion.quality.is_minimal() {
        0.0
    } else {
        0.35
    };
    let displayed_frac = ui
        .ctx()
        .animate_value_with_time(xp_anim_id, frac, anim_time)
        .clamp(0.0, 1.0);
    if !frame_motion.quality.is_minimal() && (displayed_frac - frac).abs() > 0.001 {
        motion::request_active_frame(ui.ctx());
    }

    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color::PANEL_DARK);
    let inner = rect.shrink(1.5);
    if inner.width() > 0.0 && displayed_frac > 0.0 {
        let fill_w = (inner.width() * displayed_frac).max(2.0).min(inner.width());
        let fill = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        painter.rect_filled(fill, 0.0, color::GREEN_DARK);
        let hi_h = (inner.height() * 0.35).max(1.5);
        painter.rect_filled(
            Rect::from_min_size(inner.min, Vec2::new(fill_w, hi_h)),
            0.0,
            color::GREEN,
        );

        // Kilau piksel terang di ujung kanan selama bar sedang naik mengisi XP baru.
        if !frame_motion.quality.is_minimal() && displayed_frac + 0.002 < frac {
            let glint_w = 4.0_f32.min(fill_w);
            let glint_x = motion::pixel_snap(fill.right() - glint_w).max(inner.left());
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(glint_x, inner.top()),
                    Vec2::new(glint_w, inner.height()),
                ),
                0.0,
                Color32::from_rgba_unmultiplied(0xff, 0xf8, 0xdc, 225),
            );
            if fill_w > glint_w + 3.0 {
                painter.rect_filled(
                    Rect::from_min_size(
                        Pos2::new((glint_x - 3.0).max(inner.left()), inner.top()),
                        Vec2::new(3.0, inner.height()),
                    ),
                    0.0,
                    Color32::from_rgba_unmultiplied(0xf5, 0xb9, 0x35, 135),
                );
            }
        }
    }
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.5, color::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );
    let font = egui::FontId::new(10.0, egui::FontFamily::Name(theme::FONT_READABLE.into()));
    let center = rect.center();
    let shadow_col = Color32::from_rgba_unmultiplied(0x08, 0x06, 0x12, 235);
    for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] {
        painter.text(
            center + Vec2::new(dx, dy),
            egui::Align2::CENTER_CENTER,
            label,
            font.clone(),
            shadow_col,
        );
    }
    painter.text(center, egui::Align2::CENTER_CENTER, label, font, color::CREAM);
}

/// Gambar 1 tab navigasi bawah (`≥ 48×52 dp`) dengan ikon piksel 8×8, label ringkas,
/// pantulan mikro aktif `-2.5 dp`, serta badge opsional (jumlah review jatuh tempo / titik Pomodoro).
#[allow(clippy::too_many_arguments)]
fn draw_bottom_tab(
    ui: &mut Ui,
    width: f32,
    height: f32,
    icon: UiIcon,
    label: &str,
    active: bool,
    badge: Option<&str>,
    pulse_dot: bool,
    frame_motion: FrameMotionCtx,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    let bounce_t = ui.ctx().animate_bool_with_time(
        egui::Id::unique(("bottom_tab_bounce", label)),
        active,
        if frame_motion.quality.is_minimal() {
            0.0
        } else {
            0.14
        },
    );
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active {
            painter.rect_filled(rect, 0.0, color::PANEL_INNER);
        } else if resp.hovered() {
            painter.rect_filled(rect, 0.0, color::PANEL);
        }

        let fg = if active {
            color::GREEN
        } else if resp.hovered() {
            color::CREAM
        } else {
            color::MUTED
        };

        let bounce_y = if frame_motion.quality.is_minimal() {
            0.0
        } else {
            motion::pixel_snap(-2.5 * bounce_t)
        };
        let icon_center = Pos2::new(rect.center().x, rect.top() + 19.0 + bounce_y);
        let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(18.0));
        sprites::draw_ui_icon(painter, icon_rect, icon, fg);

        if let Some(badge_text) = badge {
            let badge_w = if badge_text.len() > 2 { 26.0 } else { 20.0 };
            let badge_rect = Rect::from_center_size(
                Pos2::new(icon_rect.right() + 7.0, icon_rect.top() + 2.0),
                Vec2::new(badge_w, 14.0),
            );
            let badge_stroke = if !frame_motion.quality.is_minimal() {
                let pulse = ((frame_motion.now as f32 * 4.2).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let halo_alpha = (60.0 + pulse * 135.0).round().clamp(0.0, 255.0) as u8;
                painter.rect_stroke(
                    badge_rect.expand(1.0),
                    0.0,
                    Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(0xe8, 0x3b, 0x47, halo_alpha),
                    ),
                    egui::StrokeKind::Inside,
                );
                motion::request_ambient_frame(ui.ctx());
                if pulse > 0.55 {
                    color::GOLD
                } else {
                    color::CREAM
                }
            } else {
                color::CREAM
            };
            painter.rect_filled(badge_rect, 0.0, color::RED);
            painter.rect_stroke(
                badge_rect,
                0.0,
                Stroke::new(1.0, badge_stroke),
                egui::StrokeKind::Inside,
            );
            painter.text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                badge_text,
                egui::FontId::new(9.5, egui::FontFamily::Name(theme::FONT_READABLE.into())),
                color::CREAM,
            );
        } else if pulse_dot {
            let dot_center = Pos2::new(icon_rect.right() + 4.0, icon_rect.top() + 2.0);
            if !frame_motion.quality.is_minimal() {
                let pulse = ((frame_motion.now as f32 * 5.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
                let halo_alpha = (55.0 + pulse * 145.0).round().clamp(0.0, 255.0) as u8;
                let halo_size = if pulse > 0.5 { 11.0 } else { 9.0 };
                painter.rect_filled(
                    Rect::from_center_size(dot_center, Vec2::splat(halo_size)),
                    0.0,
                    Color32::from_rgba_unmultiplied(0xf5, 0xb9, 0x35, halo_alpha),
                );
                motion::request_ambient_frame(ui.ctx());
            }
            let dot_rect = Rect::from_center_size(dot_center, Vec2::splat(7.0));
            painter.rect_filled(dot_rect, 0.0, color::GOLD);
        }

        painter.text(
            Pos2::new(rect.center().x, rect.bottom() - 10.0),
            egui::Align2::CENTER_CENTER,
            label,
            egui::FontId::new(11.0, egui::FontFamily::Name(theme::FONT_READABLE.into())),
            fg,
        );
    }
    resp
}

/// Kunci tanggal lokal hari ini (`YYYY-MM-DD`), memakai zona waktu
/// perangkat via `localtime_r` (bionic Android). Core tidak pernah
/// membaca jam; aplikasi yang memasoknya (keputusan desain Fase 2).
pub fn today_key() -> String {
    let (y, m, d) = local_ymd();
    format_date_key(y, m, d)
}

/// Stempel ISO 8601 UTC sekarang (setara `new Date().toISOString()` v2).
pub fn now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z")
}

/// Tanggal lokal perangkat (tahun, bulan, hari) via `libc::localtime_r`.
fn local_ymd() -> (i32, u32, u32) {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() {
            // Fallback: UTC bila localtime gagal.
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            return civil_from_days(secs.div_euclid(86_400));
        }
        (
            tm.tm_year + 1900,
            (tm.tm_mon + 1) as u32,
            tm.tm_mday as u32,
        )
    }
}

/// Bantuan: label `Lv.{level} ({title})`.
pub fn level_label(level: i64, title: &str) -> String {
    format!("Lv.{level} ({title})")
}

/// Bantuan: susun `Ui` horizontal dengan label kiri + konten kanan.
pub fn labeled_row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(theme::pixel_text(label, 10.0, color::GOLD));
        ui.with_layout(Layout::left_to_right(Align::Center), add);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(1);

    fn temp_storage(label: &str) -> (SaveStorage, PathBuf) {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dungeon_app_shell_test_{label}_{}_{id}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        (SaveStorage::new(dir.clone()), dir)
    }

    #[test]
    fn engine_hooks_safe_insets_and_back_navigation_priority() {
        let (store, dir) = temp_storage("back_insets");
        let mut app = App::new_with_storage(store);

        // Safe insets clamping & sanitization
        app.set_safe_insets(32.5, 24.0);
        assert_eq!(app.safe_top_dp(), 32.5);
        assert_eq!(app.safe_bottom_dp(), 24.0);
        app.set_safe_insets(f32::NAN, -10.0);
        assert_eq!(app.safe_top_dp(), 0.0);
        assert_eq!(app.safe_bottom_dp(), 0.0);

        // On Title with nothing open: cannot handle back (let Android exit/minimize)
        assert!(!app.can_handle_back());

        // Move to Settings with drawer + dialog + level_up open: verify exact unwind order
        app.screen = Screen::Settings;
        app.menu_open = true;
        app.dialog = Some(Dialog::Notice {
            title: "T".into(),
            body: "B".into(),
        });
        app.level_up = Some((1, 2, "Pemula".into()));

        assert!(app.can_handle_back());
        app.handle_back_pressed(); // 1. closes level_up
        assert!(app.level_up.is_none());
        assert!(app.dialog.is_some());

        app.handle_back_pressed(); // 2. closes dialog
        assert!(app.dialog.is_none());
        assert!(app.menu_open);

        app.handle_back_pressed(); // 3. closes drawer
        assert!(!app.menu_open);
        assert_eq!(app.screen, Screen::Settings);

        app.handle_back_pressed(); // 4. navigates to Dungeon
        assert_eq!(app.screen, Screen::Dungeon);
        assert!(!app.can_handle_back());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn android_events_handle_saf_and_3d_floor_selection() {
        let (store, dir) = temp_storage("android_events");
        let mut app = App::new_with_storage(store);

        // Selecting locked Floor 3 shows toast and stays put
        app.screen = Screen::Dungeon;
        app.handle_android_events(vec![AndroidEvent::Dungeon3DSelectFloor(3)]);
        assert_eq!(app.state.active_floor_id, 1);
        assert!(app.toast.as_deref().unwrap_or("").contains("terkunci"));

        // Selecting unlocked Floor 1 succeeds
        app.handle_android_events(vec![AndroidEvent::Dungeon3DSelectFloor(1)]);
        assert_eq!(app.state.active_floor_id, 1);
        assert_eq!(app.screen, Screen::Dungeon);

        // Selecting Floor 6 jumps to Tower
        app.handle_android_events(vec![AndroidEvent::Dungeon3DSelectFloor(6)]);
        assert_eq!(app.screen, Screen::Tower);

        // SAF export result updates toast
        app.handle_android_events(vec![AndroidEvent::SafExportResult {
            ok: true,
            message: "Berhasil disimpan".to_string(),
        }]);
        assert_eq!(app.toast.as_deref(), Some("Berhasil disimpan"));

        // SAF import result opens ImportConfirm preview modal
        let sample = app.export_json_string().expect("export json");
        app.handle_android_events(vec![AndroidEvent::SafImportResult {
            ok: true,
            payload_or_error: sample,
        }]);
        assert_eq!(app.dialog, Some(Dialog::ImportConfirm));
        assert!(app.pending_import.is_some());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn persistence_debounce_suspend_flush_and_reload() {
        let (store, dir) = temp_storage("persist_cycle");
        {
            let mut app = App::new_with_storage(store.clone());
            // Debounced text action schedules ~400 ms delay
            app.apply(Action::SetEvidenceNote {
                topic_id: "topic-21".to_string(),
                note: "Bukti eksperimen model".to_string(),
            });
            assert!(app.persist_scheduler.has_pending());
            let delay = app.next_persist_delay();
            assert!(delay.is_some());

            // Immediate action upgrades priority to 0 delay
            app.apply(Action::StartAdventure {
                name: "Jamal".to_string(),
                avatar_id: "mage".to_string(),
            });
            assert_eq!(app.next_persist_delay(), Some(Duration::ZERO));

            // on_suspended flushes immediately to disk & suspends audio
            app.on_suspended();
            assert!(!app.persist_scheduler.has_pending());
            assert!(app.audio.is_suspended());

            app.on_resumed();
            assert!(!app.audio.is_suspended());
        }

        // Reload in a brand-new App instance and verify state persisted atomically
        // (legacy avatar "mage" ternormalisasi menjadi "alchemist" di v2.1.0).
        let reloaded = App::new_with_storage(store);
        assert!(reloaded.state.has_started);
        assert_eq!(reloaded.state.player_name, "Jamal");
        assert_eq!(reloaded.state.avatar_id, "alchemist");
        assert_eq!(reloaded.title_name, "Jamal");
        assert_eq!(reloaded.title_avatar, "alchemist");
        assert_eq!(reloaded.screen, Screen::Title);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn dungeon_3d_payload_matches_m6_contract() {
        let (store, dir) = temp_storage("d3d_payload");
        let mut app = App::new_with_storage(store);
        app.apply(Action::StartAdventure {
            name: "Alif".to_string(),
            avatar_id: "knight".to_string(),
        });
        let raw = app.build_dungeon_3d_payload();
        let v: serde_json::Value = serde_json::from_str(&raw).expect("valid json");
        assert_eq!(v["playerName"], "Alif");
        assert_eq!(v["level"], 1);
        assert_eq!(v["xp"], 0);
        assert_eq!(v["performanceMode"], "auto");
        assert!(v["completedRooms"].is_array());
        assert!(v["defeatedBosses"].is_array());
        assert!(v["unlockedRelics"].is_array());
        assert!(v["completedTowerQuests"].is_array());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn single_mesh_crt_builds_one_mesh_and_defaults_off() {
        let (store, dir) = temp_storage("crt_mesh");
        let app = App::new_with_storage(store);
        assert!(!app.crt_enabled);

        let mesh = build_crt_scanline_mesh(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 780.0)));
        assert!(!mesh.vertices.is_empty());
        assert_eq!(mesh.indices.len() % 3, 0);
        // 780 / 4 = 195 scanline quads + 2 edge vignette quads = 197 quads = 788 vertices
        assert!(mesh.vertices.len() >= 780);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn audio_track_resolves_across_screens() {
        let (store, dir) = temp_storage("audio_tracks");
        let mut app = App::new_with_storage(store);
        assert_eq!(app.audio.current_track(), MusicTrack::Title);

        app.screen = Screen::Dungeon;
        app.sync_audio_state();
        assert_eq!(app.audio.current_track(), MusicTrack::DungeonExplore);

        app.screen = Screen::Camp;
        app.sync_audio_state();
        assert_eq!(app.audio.current_track(), MusicTrack::CampfireFocus);

        app.screen = Screen::Tower;
        app.sync_audio_state();
        assert_eq!(app.audio.current_track(), MusicTrack::MasterTower);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reset_all_progress_clears_all_screen_ui_state_and_overlays() {
        let (store, dir) = temp_storage("reset_all_ui");
        let mut app = App::new_with_storage(store);
        app.apply(Action::StartAdventure {
            name: "Alif".to_string(),
            avatar_id: "mage".to_string(),
        });
        app.screen = Screen::Camp;
        app.menu_open = true;
        app.level_up = Some((1, 2, "Pemula".to_string()));
        app.room_reward = Some(RoomReward {
            total_xp: 120,
            ..Default::default()
        });
        app.boss_reward = Some(300);
        app.camp.pomodoro_running = true;
        app.camp.pomodoro_left = Some(Duration::from_secs(600));
        let sample = app.export_json_string().expect("export json");
        app.prepare_import_from_text(&sample);
        app.menu_open = true;

        app.reset_all_progress();

        assert_eq!(app.screen, Screen::Title);
        assert!(!app.state.has_started);
        assert!(!app.menu_open);
        assert!(app.dialog.is_none());
        assert!(app.level_up.is_none());
        assert!(app.room_reward.is_none());
        assert!(app.boss_reward.is_none());
        assert!(app.pending_import.is_none());
        assert!(!app.camp.pomodoro_running);
        assert!(app.camp.pomodoro_left.is_none());
        assert!(app.toast.as_deref().unwrap_or("").contains("direset"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn toast_auto_dismisses_and_tracks_direct_assignments() {
        let (store, dir) = temp_storage("toast_auto_dismiss");
        let mut app = App::new_with_storage(store);
        app.screen = Screen::Dungeon;

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let make_input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 780.0))),
            ..Default::default()
        };

        // Direct assignment by a screen starts the auto-dismiss timer on render.
        app.toast = Some("Pesan langsung dari layar".to_string());
        assert!(app.toast_shown_at.is_none());
        let mut out1 = ctx.run_ui(make_input(), |ui| app.show(ui));
        out1.textures_delta.clear();
        assert!(app.toast.is_some());
        assert!(app.toast_shown_at.is_some());

        // Simulating elapsed > 3.5 s clears the toast automatically on next frame.
        app.toast_shown_at = Some(Instant::now() - (TOAST_DURATION + Duration::from_millis(50)));
        let mut out2 = ctx.run_ui(make_input(), |ui| app.show(ui));
        out2.textures_delta.clear();
        assert!(app.toast.is_none());
        assert!(app.toast_shown_at.is_none());

        // show_toast sets message and timestamp immediately.
        app.show_toast("Notifikasi via helper");
        assert_eq!(app.toast.as_deref(), Some("Notifikasi via helper"));
        assert!(app.toast_shown_at.is_some());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clipboard_reader_returns_none_on_host() {
        let (store, dir) = temp_storage("clipboard_host");
        let app = App::new_with_storage(store);
        assert_eq!(app.read_text_from_clipboard(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn headless_portrait_chrome_and_overlays_render_without_panic() {
        let (store, dir) = temp_storage("headless_ui");
        let mut app = App::new_with_storage(store);
        app.set_safe_insets(28.0, 20.0);
        app.screen = Screen::Dungeon;
        app.camp.pomodoro_running = true;
        app.camp.pomodoro_left = Some(Duration::from_secs(18 * 60 + 41));
        app.crt_enabled = true;
        app.show_toast("Progres tersimpan lokal dengan aman.");

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let make_input = || egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 780.0))),
            ..Default::default()
        };

        // 1. Top bar (with running Pomodoro pill) + bottom nav + toast banner
        let mut output = ctx.run_ui(make_input(), |ui| app.show(ui));
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();

        // 2. Nav drawer (locked Tower state)
        app.menu_open = true;
        let mut output = ctx.run_ui(make_input(), |ui| app.show(ui));
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();
        app.menu_open = false;

        // 3. ImportConfirm mobile modal
        let sample = app.export_json_string().expect("export json");
        app.prepare_import_from_text(&sample);
        let mut output = ctx.run_ui(make_input(), |ui| app.show(ui));
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();

        // 4. Notice mobile modal + LevelUp mobile modal
        app.dialog = Some(Dialog::Notice {
            title: "Portal Dimensi 3D".to_string(),
            body: "Info portal 3D offline.".to_string(),
        });
        app.level_up = Some((4, 5, "Pengukir Matriks".to_string()));
        let mut output = ctx.run_ui(make_input(), |ui| app.show(ui));
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn v31_app_shell_persists_visual_settings_exports_markdown_and_routes_floor7() {
        let (store, dir) = temp_storage("v31_app_shell");
        let mut app = App::new_with_storage(store);

        // 1. PerformanceMode terpantul di payload WebView 3D.
        app.apply(Action::SetPerformanceMode(PerformanceMode::Low));
        let payload_low: serde_json::Value =
            serde_json::from_str(&app.build_dungeon_3d_payload()).expect("valid json");
        assert_eq!(payload_low["performanceMode"], "low");

        app.apply(Action::SetPerformanceMode(PerformanceMode::High));
        let payload_high: serde_json::Value =
            serde_json::from_str(&app.build_dungeon_3d_payload()).expect("valid json");
        assert_eq!(payload_high["performanceMode"], "high");

        // 2. CRT scanlines & ReadingFont persisten + sinkron.
        app.set_crt_scanlines(true);
        assert!(app.crt_enabled);
        assert!(app.state.crt_scanlines);
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        app.set_reading_font(&ctx, ReadingFont::Retro);
        assert_eq!(app.reading_font, ReadingFont::Retro);
        assert_eq!(app.state.reading_font, ReadingFontMode::Pixel);
        app.set_reading_font(&ctx, ReadingFont::Comfortable);
        assert_eq!(app.reading_font, ReadingFont::Comfortable);
        assert_eq!(app.state.reading_font, ReadingFontMode::Comfortable);

        // 3. Ekspor Jurnal Markdown memuat ringkasan pribadi.
        app.apply(Action::SetChunkSummary {
            chunk_id: "d29c1".to_string(),
            summary: "Attention menghitung bobot konteks antar token.".to_string(),
        });
        let md = app.export_journal_markdown_string();
        assert!(md.contains("Attention menghitung bobot konteks antar token."));

        // 4. Dungeon3DSelectFloor(7) menolak saat terkunci & menerima setelah DLC Preview aktif.
        app.handle_android_events(vec![AndroidEvent::Dungeon3DSelectFloor(7)]);
        assert_ne!(app.state.active_floor_id, 7);
        app.apply(Action::SetUnlockedDlcPreview(true));
        app.handle_android_events(vec![AndroidEvent::Dungeon3DSelectFloor(7)]);
        assert_eq!(app.state.active_floor_id, 7);
        assert_eq!(app.screen, Screen::Dungeon);

        // 5. Effect v2.1.0 menghasilkan toast informatif.
        app.handle_effect(Effect::DailyQuestClaimed {
            quest_id: DailyQuestId::Chunk,
            xp_gained: 15,
        });
        assert!(app.toast.as_deref().unwrap_or("").contains("+15 XP"));
        app.handle_effect(Effect::ReviewPotionRefilled { total_potions: 2 });
        assert!(app.toast.as_deref().unwrap_or("").contains("2/5"));
        app.handle_effect(Effect::StreakShieldConsumed {
            week_key: "2026-12-14".to_string(),
            preserved_streak: 4,
        });
        assert!(app.toast.as_deref().unwrap_or("").contains("4 hari"));
        app.handle_effect(Effect::ChunkCompletionDenied {
            chunk_id: "t1c1".to_string(),
        });
        assert!(app.toast.as_deref().unwrap_or("").contains("latihan"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn motion_engine_wiring_effects_reset_and_screen_indices() {
        let screens = [
            Screen::Title,
            Screen::Dungeon,
            Screen::Grimoire,
            Screen::Review,
            Screen::Camp,
            Screen::Dashboard,
            Screen::Inventory,
            Screen::Tower,
            Screen::Settings,
        ];
        let mut seen = [false; 9];
        for s in screens {
            let idx = screen_index(s) as usize;
            assert!(idx < 9, "screen_index out of range: {idx}");
            assert!(!seen[idx], "duplicate screen_index {idx} for {s:?}");
            seen[idx] = true;
        }

        let (store, dir) = temp_storage("motion_effects");
        let mut app = App::new_with_storage(store);
        assert!(!app.motion.has_active_effects());

        // 1. LevelUp triggers confetti + popup + victory shake/flash.
        app.handle_effect(Effect::LevelUp {
            old_level: 1,
            new_level: 2,
            new_title: "Murid Tensor".to_string(),
        });
        assert!(app.motion.has_active_effects());
        assert!(app.motion.particle_count() > 0);
        assert!(app.motion.popup_count() >= 1);

        // 2. DailyQuestClaimed triggers gold coins + popup.
        app.motion.clear();
        app.handle_effect(Effect::DailyQuestClaimed {
            quest_id: DailyQuestId::Battle,
            xp_gained: 15,
        });
        assert!(app.motion.particle_count() > 0);
        assert_eq!(app.motion.popup_count(), 1);

        // 3. ReviewPotionRefilled triggers magic cast + popup.
        app.motion.clear();
        app.handle_effect(Effect::ReviewPotionRefilled { total_potions: 3 });
        assert!(app.motion.particle_count() > 0);
        assert_eq!(app.motion.popup_count(), 1);

        // 4. RoomDefeated triggers confetti + popup.
        app.motion.clear();
        app.handle_effect(Effect::RoomDefeated {
            xp_gained: 85,
            base_xp_gained: 60,
            bonus_xp_gained: 25,
            echo_xp_gained: 0,
            unlocked_spell_id: None,
            newly_unlocked_ids: Vec::new(),
            new_level: 2,
        });
        assert!(app.motion.particle_count() > 0);
        assert_eq!(app.motion.popup_count(), 1);

        // 5. BossDefeated triggers confetti + gold coins + popup.
        app.motion.clear();
        app.handle_effect(Effect::BossDefeated {
            xp_gained: 250,
            new_level: 3,
        });
        assert!(app.motion.particle_count() > 0);
        assert_eq!(app.motion.popup_count(), 1);

        // 6. StreakShieldConsumed triggers magic cast + popup.
        app.motion.clear();
        app.handle_effect(Effect::StreakShieldConsumed {
            week_key: "2026-12-14".to_string(),
            preserved_streak: 5,
        });
        assert!(app.motion.particle_count() > 0);
        assert_eq!(app.motion.popup_count(), 1);

        // 7. reset_all_progress clears motion engine cleanly.
        app.reset_all_progress();
        assert!(!app.motion.has_active_effects());
        assert_eq!(app.motion.particle_count(), 0);
        assert_eq!(app.motion.popup_count(), 0);

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn motion_lifecycle_chrome_constraints_and_minimal_idle_repaint() {
        // Chrome height invariants: TOP_BAR_HEIGHT (48) + BOTTOM_NAV_HEIGHT (52) + margins < 30%
        let chrome_total = (TOP_BAR_HEIGHT + 7.0) + (BOTTOM_NAV_HEIGHT + 4.0);
        assert!(chrome_total / 780.0 < 0.30);
        assert!(chrome_total / 640.0 < 0.30);

        let (store, dir) = temp_storage("motion_lifecycle");
        let mut app = App::new_with_storage(store);
        app.screen = Screen::Dungeon;
        app.state.streak = 3;
        app.state.last_active_date = Some(app.cached_today_key().to_string());
        app.state.xp = 45;

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let run_frame = |app: &mut App, w: f32, h: f32, time: f64| -> Option<Duration> {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                time: Some(time),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            out.textures_delta.clear();
            out.viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
        };

        // Render on both 360x780 and 360x640, exercising XP gain, tab slide, drawer, toast fade, level-up.
        let _ = run_frame(&mut app, 360.0, 780.0, 1.00);
        app.state.xp = 90;
        app.screen = Screen::Camp;
        let _ = run_frame(&mut app, 360.0, 780.0, 1.04);
        assert!(app.motion.has_active_effects()); // 160ms screen transition active

        // Nav drawer opening + settling on compact 360x640
        app.menu_open = true;
        let _ = run_frame(&mut app, 360.0, 640.0, 1.08);
        let _ = run_frame(&mut app, 360.0, 640.0, 1.30);
        app.menu_open = false;

        // Toast spring pop-in + final 0.25s fade-out
        app.show_toast("Uji animasi toast pegas");
        let _ = run_frame(&mut app, 360.0, 640.0, 1.35);
        app.toast_shown_at = Some(Instant::now() - Duration::from_millis(3350));
        let _ = run_frame(&mut app, 360.0, 640.0, 1.40);
        app.toast = None;
        app.toast_shown_at = None;

        // Level-up modal with celebration stars & bobbing avatar + foreground VFX
        app.handle_effect(Effect::LevelUp {
            old_level: 2,
            new_level: 3,
            new_title: "Ahli Gradien".to_string(),
        });
        let _ = run_frame(&mut app, 360.0, 640.0, 1.45);
        app.level_up = None;

        // Switch to Minimal (reduce_motion = true): clears VFX and settles to Duration::MAX idle repaint.
        app.state.reduce_motion = true;
        app.screen = Screen::Settings;
        let _ = run_frame(&mut app, 360.0, 780.0, 2.00);
        let _ = run_frame(&mut app, 360.0, 780.0, 2.05);
        let idle_delay = run_frame(&mut app, 360.0, 780.0, 2.10);
        assert!(!app.motion.has_active_effects());
        assert_eq!(app.motion.particle_count(), 0);
        assert_eq!(app.motion.popup_count(), 0);
        assert_eq!(
            idle_delay,
            Some(Duration::MAX),
            "Minimal mode settled frame must schedule zero idle repaints"
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn learning_mode_and_open_scroll_for_topic_num_helpers_work_cleanly() {
        let (store, dir) = temp_storage("learning_mode_scroll_helpers");
        let mut app = App::new_with_storage(store);

        // Bawaan wajib LearningMode::Standard.
        assert_eq!(app.state.learning_mode, LearningMode::Standard);
        assert!(!app.persist_scheduler.has_pending());

        // Memilih mode yang sama bersifat no-op (tidak menjadwalkan persist baru).
        app.set_learning_mode(LearningMode::Standard);
        assert_eq!(app.state.learning_mode, LearningMode::Standard);
        assert!(!app.persist_scheduler.has_pending());

        // Pindah ke Pemula -> state berubah + dijadwalkan simpan segera.
        app.set_learning_mode(LearningMode::Beginner);
        assert_eq!(app.state.learning_mode, LearningMode::Beginner);
        assert_eq!(app.next_persist_delay(), Some(Duration::ZERO));

        // Pindah ke Ringkas (Expert), flush ke disk, lalu muat ulang App untuk memastikan persistensi.
        app.set_learning_mode(LearningMode::Expert);
        assert_eq!(app.state.learning_mode, LearningMode::Expert);
        app.on_suspended();
        let reloaded = App::new_with_storage(SaveStorage::new(dir.clone()));
        assert_eq!(reloaded.state.learning_mode, LearningMode::Expert);

        app.set_learning_mode(LearningMode::Standard);
        assert_eq!(app.state.learning_mode, LearningMode::Standard);

        // open_scroll_for_topic_num menolak nomor di luar rentang 1..=34.
        app.menu_open = true;
        app.open_scroll_for_topic_num(0);
        assert_eq!(app.dialog, None);
        assert!(app.menu_open);

        app.open_scroll_for_topic_num(35);
        assert_eq!(app.dialog, None);
        assert!(app.menu_open);

        // Topik inti (1) membuka Dialog::Scroll { topic_id: "topic-1" } & menutup menu_open.
        app.open_scroll_for_topic_num(1);
        assert_eq!(
            app.dialog,
            Some(Dialog::Scroll {
                topic_id: "topic-1".to_string()
            })
        );
        assert!(!app.menu_open);

        // Topik DLC (34) juga terbuka mulus.
        app.menu_open = true;
        app.open_scroll_for_topic_num(34);
        assert_eq!(
            app.dialog,
            Some(Dialog::Scroll {
                topic_id: "topic-34".to_string()
            })
        );
        assert!(!app.menu_open);

        let _ = std::fs::remove_dir_all(dir);
    }
}
