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
    formulas::{get_display_streak, get_level_progress, is_floor_unlocked},
    lesson_engine::get_due_review_items,
    reducer::{Action, ActionContext, Effect, Reducer},
    state::GameState,
};
use egui::{Align, Color32, Layout, Pos2, Rect, Stroke, Ui, Vec2};

use crate::{
    android_bridge::{self, AndroidEvent},
    audio::{AudioEngine, MusicTrack, SfxKind},
    storage::{self, PersistScheduler, SavePreview, SaveStorage},
    ui::{
        dialogs::{battle::BattleUi, boss::BossUi, lesson::LessonUi},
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

/// Tinggi baris utama bilah atas ringkas (48 dp + margin 7 dp = 55 dp ≤ 56 dp,
/// di luar inset safe-area atas).
const TOP_BAR_HEIGHT: f32 = 48.0;

/// Tinggi bilah navigasi bawah (tanpa inset safe-area bawah).
const BOTTOM_NAV_HEIGHT: f32 = 52.0;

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
    /// Mode font baca aktif (`Comfortable` = Plus Jakarta Sans; `Retro` = VT323).
    pub reading_font: ReadingFont,
    /// Toggle overlay scanline CRT satu-mesh (bawaan MATI demi keterbacaan & hemat GPU).
    pub crt_enabled: bool,
    /// Save yang sedang menunggu konfirmasi pengguna di [`Dialog::ImportConfirm`].
    pub pending_import: Option<(GameState, SavePreview)>,
    /// Laci navigasi 2-kolom (`Lainnya` / tombol `☰`) sedang terbuka.
    pub menu_open: bool,

    // --- State internal terkelola ---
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
            reading_font: theme::current_reading_font(),
            crt_enabled: false,
            pending_import: None,
            menu_open: false,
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
                    self.toast = Some(payload_or_error);
                    self.audio.play_sfx(SfxKind::Fizzle);
                }
                AndroidEvent::SafExportResult { ok, message } => {
                    self.toast = Some(message);
                    if ok {
                        self.audio.play_sfx(SfxKind::Victory);
                    }
                }
                AndroidEvent::Dungeon3DSelectFloor(floor) => {
                    self.handle_dungeon_3d_floor_select(floor);
                }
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
        if (1..=5).contains(&floor_id) {
            if is_floor_unlocked(floor_id, &self.state.defeated_bosses) {
                self.menu_open = false;
                self.close_dialog();
                self.apply(Action::SelectFloor { floor_id });
                self.screen = Screen::Dungeon;
                self.audio.play_sfx(SfxKind::Click);
                self.sync_audio_state();
            } else {
                let prev = floor_id.saturating_sub(1);
                self.toast = Some(format!(
                    "Lantai {floor_id} masih terkunci. Kalahkan Boss Lantai {prev} terlebih dulu!"
                ));
                self.audio.play_sfx(SfxKind::Fizzle);
            }
        } else {
            self.toast = Some(format!(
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

    /// Ganti font baca aktif (`Comfortable` = Plus Jakarta Sans vs `Retro` = VT323) saat runtime.
    pub fn set_reading_font(&mut self, ctx: &egui::Context, mode: ReadingFont) {
        self.reading_font = mode;
        theme::apply_reading_font(ctx, mode);
    }

    /// Putar efek suara chiptune prosedural (no-op jika SFX dimatikan).
    pub fn play_sfx(&mut self, kind: SfxKind) {
        self.audio.play_sfx(kind);
    }

    /// Serialisasi state saat ini ke JSON save yang kompatibel dengan v2/v3.
    pub fn export_json_string(&self) -> Result<String, String> {
        storage::export_for_user(&self.state)
    }

    /// Luncurkan dialog SAF Android (`ACTION_CREATE_DOCUMENT`) untuk ekspor file `.json`.
    pub fn trigger_saf_export(&mut self) {
        let json = match self.export_json_string() {
            Ok(s) => s,
            Err(err) => {
                self.toast = Some(format!("Gagal menyiapkan ekspor save: {err}"));
                self.audio.play_sfx(SfxKind::Fizzle);
                return;
            }
        };
        let filename = storage::suggested_export_filename(&self.cached_today_key);
        match android_bridge::request_saf_export(&filename, &json) {
            Ok(()) => {
                self.toast = Some(format!("Membuka dialog simpan ({filename})..."));
                self.audio.play_sfx(SfxKind::Click);
            }
            Err(err) => {
                self.toast = Some(format!(
                    "Ekspor berkas SAF hanya tersedia di Android ({err}). Gunakan 'Salin JSON Save'."
                ));
            }
        }
    }

    /// Luncurkan dialog SAF Android (`ACTION_OPEN_DOCUMENT`) untuk memilih file save `.json`.
    pub fn trigger_saf_import(&mut self) {
        match android_bridge::request_saf_import() {
            Ok(()) => {
                self.toast = Some("Memilih file save (.json)...".to_string());
                self.audio.play_sfx(SfxKind::Click);
            }
            Err(err) => {
                self.toast = Some(format!(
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
                self.toast = Some(format!("Save tidak valid: {err}"));
                self.audio.play_sfx(SfxKind::Fizzle);
            }
        }
    }

    /// Salin teks ke papan klip (Android native `ClipboardManager` atau fallback `egui` di host).
    pub fn copy_text_to_clipboard(&mut self, ctx: &egui::Context, text: &str, ok_msg: &str) {
        if !android_bridge::copy_to_clipboard(text) {
            ctx.copy_text(text.to_owned());
        }
        self.toast = Some(ok_msg.to_string());
        self.audio.play_sfx(SfxKind::Click);
    }

    /// Reset seluruh progres permainan sekaligus menghapus berkas simpanan lokal (`.json` + `.bak`).
    pub fn reset_all_progress(&mut self) {
        self.close_dialog();
        self.level_up = None;
        self.room_reward = None;
        self.boss_reward = None;
        self.menu_open = false;
        self.apply(Action::ResetProgress);
        if let Err(err) = self.storage.delete_all() {
            log::warn!("gagal menghapus berkas save lokal saat reset: {err}");
        }
        self.persist_scheduler.mark_flushed();
        self.screen = Screen::Title;
        self.toast = Some("Seluruh progres berhasil direset.".to_string());
        self.audio.play_sfx(SfxKind::Click);
        self.sync_audio_state();
    }

    /// Susun payload JSON kontrak M6 (`window.__DUNGEON_3D_STATE__`) untuk WebView Dungeon 3D offline.
    pub fn build_dungeon_3d_payload(&self) -> String {
        let level = get_level_progress(self.state.xp).level;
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
            "performanceMode": "auto",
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
                self.toast = Some("Portal 3D berjalan di perangkat Android.".to_string());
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
            Action::StartAdventure { .. } | Action::ResetProgress | Action::ImportSave { .. }
        );

        let ctx = self.ctx();
        let old = std::mem::take(&mut self.state);
        let (new_state, effects) = Reducer::apply(old, action, &ctx);
        self.state = new_state;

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
            }
            Effect::BossDefeated { xp_gained, .. } => {
                self.boss_reward = Some(xp_gained);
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
                self.toast = Some("Save berhasil diimpor dan disimpan!".to_string());
                self.audio.play_sfx(SfxKind::Victory);
            }
            Effect::ImportFailed { message } => {
                self.toast = Some(format!("Gagal impor save: {message}"));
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
                self.toast = Some(format!("Gagal menyimpan progres lokal: {err}"));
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
                    self.toast =
                        Some("Pomodoro 25 menit selesai! Buka Camp untuk mencatat sesi.".to_string());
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
            self.show_top_bar(ui);
            self.show_bottom_nav(ui);
            egui::CentralPanel::default()
                .frame(egui::Frame::default().fill(color::ABYSS))
                .show(ui, |ui| {
                    let avail = ui.available_width();
                    let max_w = theme::CONTENT_MAX_WIDTH.min(avail);
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(max_w);
                        egui::ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.add_space(6.0);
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
                                let extra_bottom = if self.toast.is_some() { 64.0 } else { 14.0 };
                                ui.add_space(extra_bottom);
                            });
                    });
                });
        }

        // Laci navigasi 2-kolom (`Lainnya` / `☰`).
        if self.menu_open && self.screen != Screen::Title {
            self.show_nav_drawer(ui);
        }

        // Toast mengambang yang selalu terlihat tanpa harus menggulir ke bawah.
        self.show_toast_banner(ui);

        // Dialog & modal naik level di atas layar.
        self.show_dialog(ui);
        self.show_level_up(ui);

        // Sinkronkan tema BGM bila layar atau dialog baru saja berubah pada frame ini.
        self.sync_audio_state();

        // Overlay CRT satu-mesh (bawaan MATI; juga nonaktif saat reduce_motion).
        if self.crt_enabled && !self.state.reduce_motion {
            self.paint_crt(ui);
        }
    }

    // ========================================================================
    // CHROME PORTRET RINGKAS (BILAH ATAS ≤ 56 dp + NAV BAWAH 52 dp + LACI)
    // ========================================================================

    /// Bilah atas ringkas (`≤ 56 dp` + `safe_top_dp`):
    /// Avatar 24px + Nama & `Lv.X` + Streak + mini Pomodoro + slim XP bar + tombol `☰` 48×48 dp.
    fn show_top_bar(&mut self, ui: &mut Ui) {
        let level = get_level_progress(self.state.xp);
        let streak = get_display_streak(
            self.state.streak,
            self.state.last_active_date.as_deref(),
            &self.cached_today_key,
        );
        let pomodoro_pill = if self.camp.pomodoro_running {
            self.camp.pomodoro_left.map(|left| {
                let secs = left.as_secs();
                format!("{:02}:{:02}", secs / 60, secs % 60)
            })
        } else {
            None
        };
        let short_name = truncate_with_ellipsis(&self.state.player_name, 14);
        let xp_frac = (level.progress_percent as f32 / 100.0).clamp(0.0, 1.0);
        let xp_label = format!(
            "{}/{} XP",
            level.xp_in_current_level, level.xp_needed_for_next_level
        );

        let mut open_camp = false;
        let mut toggle_menu = false;

        egui::Panel::top("top_chrome")
            .frame(
                egui::Frame::default()
                    .fill(color::DUNGEON)
                    .inner_margin(egui::Margin {
                        left: 6,
                        right: 6,
                        top: 2,
                        bottom: 4,
                    }),
            )
            .show(ui, |ui| {
                if self.safe_top_dp > 0.0 {
                    ui.add_space(self.safe_top_dp);
                }
                let avail = ui.available_width();
                let bar_w = theme::CONTENT_MAX_WIDTH.min(avail);
                ui.vertical_centered(|ui| {
                    ui.set_max_width(bar_w);
                    ui.allocate_ui_with_layout(
                        egui::vec2(bar_w, TOP_BAR_HEIGHT),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(6.0, 2.0);

                            // Avatar ringkas 28×28 dp (sprite 24×24 di dalam bingkai emas).
                            let (av_rect, _) = ui.allocate_exact_size(
                                egui::vec2(28.0, 28.0),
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

                            // Area tengah: baris info + slim XP bar (sisakan ruang tombol menu 48 dp).
                            let mid_w = (ui.available_width() - theme::TOUCH_MIN - 8.0).max(120.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(mid_w, TOP_BAR_HEIGHT - 2.0),
                                Layout::top_down(Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing = egui::vec2(4.0, 3.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        ui.label(theme::pixel_text(
                                            &short_name,
                                            9.5,
                                            color::CREAM,
                                        ));
                                        ui.label(theme::pixel_text(
                                            &format!("Lv.{}", level.level),
                                            9.0,
                                            color::GOLD,
                                        ));
                                        sprites::paint_ui_icon(
                                            ui,
                                            UiIcon::Fire,
                                            12.0,
                                            if streak > 0 {
                                                color::ORANGE
                                            } else {
                                                color::MUTED
                                            },
                                        );
                                        ui.label(theme::readable_text(
                                            &format!("{streak}"),
                                            12.5,
                                            if streak > 0 {
                                                color::GREEN
                                            } else {
                                                color::MUTED
                                            },
                                        ));
                                        if let Some(ref timer) = pomodoro_pill {
                                            let pill = egui::Button::new(theme::mono_text(
                                                timer,
                                                11.0,
                                                color::ABYSS,
                                            ))
                                            .fill(color::GOLD)
                                            .stroke(Stroke::new(1.0, color::CREAM))
                                            .min_size(egui::vec2(44.0, 18.0));
                                            if ui.add(pill).clicked() {
                                                open_camp = true;
                                            }
                                        }
                                    });

                                    // Bilah XP tipis inline (tinggi 13 dp).
                                    draw_slim_xp_bar(ui, mid_w, 13.0, xp_frac, &xp_label);
                                },
                            );

                            // Tombol menu ☰ 48×48 dp.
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

                // Garis tepi piksel bawah bilah atas.
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(rect.left() - 6.0, rect.bottom() + 3.0),
                        Pos2::new(rect.right() + 6.0, rect.bottom() + 3.0),
                    ],
                    Stroke::new(2.0, color::BORDER_LIGHT),
                );
            });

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
    fn show_bottom_nav(&mut self, ui: &mut Ui) {
        let due = self.due_review_count();
        let screen = self.screen;
        let menu_open = self.menu_open;
        let pomodoro_active = self.camp.pomodoro_running;
        let in_more_screen = matches!(
            screen,
            Screen::Dashboard | Screen::Inventory | Screen::Tower | Screen::Settings
        );

        let mut next_screen: Option<Screen> = None;
        let mut toggle_drawer = false;

        egui::Panel::bottom("bottom_nav")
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
                // Garis batas atas bilah bawah.
                let outer = ui.max_rect();
                ui.painter().line_segment(
                    [
                        Pos2::new(outer.left() - 4.0, outer.top() - 1.0),
                        Pos2::new(outer.right() + 4.0, outer.top() - 1.0),
                    ],
                    Stroke::new(2.0, color::BORDER_LIGHT),
                );

                let avail = ui.available_width();
                let bar_w = theme::CONTENT_MAX_WIDTH.min(avail);
                let tab_w = (bar_w / 5.0).max(theme::TOUCH_MIN);

                ui.vertical_centered(|ui| {
                    ui.set_max_width(bar_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::ZERO;

                        if draw_bottom_tab(
                            ui,
                            tab_w,
                            BOTTOM_NAV_HEIGHT,
                            UiIcon::Sword,
                            "Dungeon",
                            !menu_open && screen == Screen::Dungeon,
                            None,
                            false,
                        )
                        .clicked()
                        {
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
                        )
                        .clicked()
                        {
                            next_screen = Some(Screen::Camp);
                        }

                        if draw_bottom_tab(
                            ui,
                            tab_w,
                            BOTTOM_NAV_HEIGHT,
                            UiIcon::Menu,
                            "Lainnya",
                            menu_open || in_more_screen,
                            None,
                            false,
                        )
                        .clicked()
                        {
                            toggle_drawer = true;
                        }
                    });
                });

                if self.safe_bottom_dp > 0.0 {
                    ui.add_space(self.safe_bottom_dp);
                }
            });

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
    /// `Portal 3D`, `Aula Guild (L5)`, toggle cepat Font Baca `Aa`, dan toggle cepat Suara).
    fn show_nav_drawer(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let viewport = ctx.viewport_rect();
        let mut close = false;

        // Lapisan latar redup: ketuk di luar laci untuk menutup.
        egui::Area::new(egui::Id::unique("nav_drawer_backdrop"))
            .order(egui::Order::Middle)
            .fixed_pos(viewport.min)
            .show(&ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(viewport.size(), egui::Sense::click());
                ui.painter()
                    .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
                if resp.clicked() {
                    close = true;
                }
            });

        let drawer_w = self.dialog_max_width(ui);
        let bottom_offset = -(BOTTOM_NAV_HEIGHT + self.safe_bottom_dp + 10.0);
        let tower_unlocked = is_floor_unlocked(6, &self.state.defeated_bosses);
        let guild_unlocked = is_floor_unlocked(5, &self.state.defeated_bosses);
        let cur_screen = self.screen;
        let cur_font = self.reading_font;
        let sound_on = self.state.sound_enabled;

        let mut nav_target: Option<Screen> = None;
        let mut launch_3d = false;
        let mut open_guild = false;
        let mut toggle_font = false;
        let mut toggle_sound = false;

        egui::Area::new(egui::Id::unique("nav_drawer_sheet"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, bottom_offset])
            .show(&ctx, |ui| {
                ui.set_width(drawer_w);
                theme::pixel_box(ui, PixelBox::Gold, |ui| {
                    // Header laci.
                    ui.horizontal(|ui| {
                        sprites::icon_pixel_label(
                            ui,
                            UiIcon::Menu,
                            "MENU PETUALANG",
                            11.5,
                            color::GOLD,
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
                    });
                    ui.add_space(6.0);

                    let max_drawer_h = (viewport.height() - 180.0).max(200.0);
                    egui::ScrollArea::vertical()
                        .max_height(max_drawer_h)
                        .show(ui, |ui| {
                            let col_w = ((ui.available_width() - 8.0) * 0.5).max(110.0);
                            egui::Grid::new("nav_drawer_grid")
                                .num_columns(2)
                                .spacing([8.0, 8.0])
                                .min_col_width(col_w)
                                .show(ui, |ui| {
                            // Baris 1: Dashboard | Inventory
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
                                let (bg, fg) = drawer_btn_colors(cur_screen == Screen::Dashboard);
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
                            });
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
                                let (bg, fg) = drawer_btn_colors(cur_screen == Screen::Inventory);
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
                            });
                            ui.end_row();

                            // Baris 2: Menara Master | Pengaturan
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
                                let (bg, fg) = drawer_btn_colors(cur_screen == Screen::Tower);
                                let label = if tower_unlocked {
                                    "Menara L6"
                                } else {
                                    "Menara (L6)"
                                };
                                if theme::pixel_icon_button_full_width(
                                    ui,
                                    UiIcon::Crown,
                                    label,
                                    bg,
                                    fg,
                                )
                                .clicked()
                                {
                                    nav_target = Some(Screen::Tower);
                                }
                            });
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
                                let (bg, fg) = drawer_btn_colors(cur_screen == Screen::Settings);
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
                            });
                            ui.end_row();

                            // Baris 3: Portal 3D | Aula Guild (L5)
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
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
                            });
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
                                let icon = if guild_unlocked {
                                    UiIcon::Sword
                                } else {
                                    UiIcon::Lock
                                };
                                if theme::pixel_icon_button_full_width(
                                    ui,
                                    icon,
                                    "Aula Guild L5",
                                    color::RED_BOX_BG,
                                    color::GOLD,
                                )
                                .clicked()
                                {
                                    open_guild = true;
                                }
                            });
                            ui.end_row();

                            // Baris 4: Toggle cepat Reading Font (Aa) | Toggle cepat Audio
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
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
                            });
                            ui.allocate_ui(egui::vec2(col_w, theme::TOUCH_MIN), |ui| {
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
                            });
                            ui.end_row();
                                });
                        });

                    ui.add_space(6.0);
                    ui.label(theme::readable_text(
                        &format!(
                            "Progres: {}/28 Ruangan · {}/5 Boss · {}/20 Relik",
                            self.state.completed_rooms.len(),
                            self.state.defeated_bosses.len(),
                            self.state.relics.len(),
                        ),
                        12.5,
                        color::MUTED,
                    ));
                });
            });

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
                self.toast = Some(
                    "Aula Guild (Lantai 5) terbuka setelah mengalahkan Boss Lantai 4.".to_string(),
                );
                self.audio.play_sfx(SfxKind::Fizzle);
            }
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

    /// Banner toast mengambang yang dapat ditutup dengan satu ketukan.
    fn show_toast_banner(&mut self, ui: &mut Ui) {
        let Some(msg) = self.toast.clone() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let max_w = self.dialog_max_width(ui);
        let bottom_offset = if self.screen == Screen::Title {
            -(self.safe_bottom_dp + 12.0)
        } else {
            -(BOTTOM_NAV_HEIGHT + self.safe_bottom_dp + 8.0)
        };
        let mut dismiss = false;

        egui::Area::new(egui::Id::unique("app_toast_banner"))
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, bottom_offset])
            .show(&ctx, |ui| {
                ui.set_max_width(max_w);
                egui::Frame::default()
                    .fill(color::GOLD_BOX_BG)
                    .stroke(Stroke::new(2.0, color::GOLD))
                    .inner_margin(egui::Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            sprites::paint_ui_icon(ui, UiIcon::Sparkle, 16.0, color::GOLD);
                            let label_w = (max_w - 96.0).max(120.0);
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
        let max_w = self.dialog_max_width(ui);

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
                if !open {
                    self.dialog = None;
                }
            }
            Dialog::Lesson => {
                if let Some(mut lesson) = self.lesson.take() {
                    let open = crate::ui::dialogs::lesson::show_lesson(self, &ctx, &mut lesson);
                    if open {
                        self.lesson = Some(lesson);
                    } else {
                        self.dialog = None;
                    }
                }
            }
            Dialog::ImportConfirm => {
                self.show_import_confirm_dialog(&ctx, max_w);
            }
            Dialog::Notice { title, body } => {
                let mut open = true;
                let mut close = false;
                egui::Window::new(theme::pixel_text(&title, 13.0, color::GOLD))
                    .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut open)
                    .show(&ctx, |ui| {
                        ui.set_max_width(max_w);
                        egui::ScrollArea::vertical()
                            .max_height(360.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(theme::vt_text(&body, 20.0, color::CREAM))
                                        .wrap(),
                                );
                            });
                        ui.add_space(10.0);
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
                    });
                if close || !open {
                    self.dialog = None;
                    self.audio.play_sfx(SfxKind::Click);
                }
            }
        }
    }

    /// Dialog pratinjau & konfirmasi sebelum menimpa progres lokal dengan file save impor (M4).
    fn show_import_confirm_dialog(&mut self, ctx: &egui::Context, max_w: f32) {
        let Some((_, preview)) = self.pending_import.clone() else {
            self.dialog = None;
            return;
        };

        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;

        egui::Window::new(theme::pixel_text("KONFIRMASI IMPOR SAVE", 12.0, color::GOLD))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.set_max_width(max_w);
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        theme::pixel_box(ui, PixelBox::Gold, |ui| {
                            sprites::icon_pixel_label(
                                ui,
                                UiIcon::Scroll,
                                &preview.player_name,
                                12.0,
                                color::CREAM,
                            );
                            ui.add_space(4.0);
                            ui.label(theme::vt_text(
                                &format!("Level {} · {} XP", preview.level, preview.xp),
                                20.0,
                                color::GOLD,
                            ));
                            ui.label(theme::vt_text(
                                &format!(
                                    "Ruangan selesai: {}/28 · Boss dikalahkan: {}/5",
                                    preview.completed_rooms, preview.defeated_bosses
                                ),
                                19.0,
                                color::GREEN,
                            ));
                            ui.label(theme::vt_text(
                                &format!(
                                    "Quest Menara: {}/7 · Kartu ulasan: {}",
                                    preview.completed_tower_quests, preview.review_items
                                ),
                                19.0,
                                color::CYAN,
                            ));
                        });
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                "Menerapkan save ini akan menggantikan progres lokal saat ini. Lanjutkan?",
                                19.0,
                                color::RED,
                            ))
                            .wrap(),
                        );
                    });
                ui.add_space(10.0);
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
            });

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
                    self.toast = Some("Tidak ada data impor yang siap diterapkan.".to_string());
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
    fn show_level_up(&mut self, ui: &mut Ui) {
        let Some((old_level, new_level, title)) = self.level_up.clone() else {
            return;
        };
        let ctx = ui.ctx().clone();
        let max_w = self.dialog_max_width(ui);
        let mut open = true;
        let mut close = false;

        egui::Window::new(theme::pixel_text("NAIK LEVEL!", 13.0, color::GOLD))
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(&ctx, |ui| {
                ui.set_max_width(max_w);
                ui.vertical_centered(|ui| {
                    sprites::paint_ui_icon(ui, UiIcon::Trophy, 36.0, color::GOLD);
                    ui.add_space(6.0);
                    ui.label(theme::pixel_text(
                        &format!("Lv.{old_level} → Lv.{new_level}"),
                        15.0,
                        color::GREEN,
                    ));
                    ui.add_space(4.0);
                    ui.label(theme::vt_text(
                        &format!("Gelar baru: {title}"),
                        22.0,
                        color::GOLD,
                    ));
                    ui.add_space(10.0);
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
                });
            });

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

/// Bilah XP tipis inline untuk bilah atas ringkas (tinggi ~13 dp).
fn draw_slim_xp_bar(ui: &mut Ui, width: f32, height: f32, fraction: f32, label: &str) {
    let frac = fraction.clamp(0.0, 1.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color::PANEL_DARK);
    let inner = rect.shrink(1.5);
    if inner.width() > 0.0 && frac > 0.0 {
        let fill_w = (inner.width() * frac).max(2.0).min(inner.width());
        let fill = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        painter.rect_filled(fill, 0.0, color::GREEN_DARK);
        let hi_h = (inner.height() * 0.35).max(1.5);
        painter.rect_filled(
            Rect::from_min_size(inner.min, Vec2::new(fill_w, hi_h)),
            0.0,
            color::GREEN,
        );
    }
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(1.5, color::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::new(10.0, egui::FontFamily::Name(theme::FONT_READABLE.into())),
        color::CREAM,
    );
}

/// Gambar 1 tab navigasi bawah (`≥ 48×52 dp`) dengan ikon piksel 8×8, label ringkas,
/// serta badge opsional (jumlah review jatuh tempo / titik Pomodoro aktif).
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
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if active {
            painter.rect_filled(rect, 0.0, color::PANEL_INNER);
            painter.rect_filled(
                Rect::from_min_size(rect.left_top(), Vec2::new(rect.width(), 3.0)),
                0.0,
                color::GREEN,
            );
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

        let icon_center = Pos2::new(rect.center().x, rect.top() + 19.0);
        let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(18.0));
        sprites::draw_ui_icon(painter, icon_rect, icon, fg);

        if let Some(badge_text) = badge {
            let badge_w = if badge_text.len() > 2 { 26.0 } else { 20.0 };
            let badge_rect = Rect::from_center_size(
                Pos2::new(icon_rect.right() + 7.0, icon_rect.top() + 2.0),
                Vec2::new(badge_w, 14.0),
            );
            painter.rect_filled(badge_rect, 0.0, color::RED);
            painter.rect_stroke(
                badge_rect,
                0.0,
                Stroke::new(1.0, color::CREAM),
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
            let dot_rect = Rect::from_center_size(
                Pos2::new(icon_rect.right() + 4.0, icon_rect.top() + 2.0),
                Vec2::splat(7.0),
            );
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
        let reloaded = App::new_with_storage(store);
        assert!(reloaded.state.has_started);
        assert_eq!(reloaded.state.player_name, "Jamal");
        assert_eq!(reloaded.state.avatar_id, "mage");
        assert_eq!(reloaded.title_name, "Jamal");
        assert_eq!(reloaded.title_avatar, "mage");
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
    fn headless_portrait_chrome_and_overlays_render_without_panic() {
        let (store, dir) = temp_storage("headless_ui");
        let mut app = App::new_with_storage(store);
        app.set_safe_insets(28.0, 20.0);
        app.screen = Screen::Dungeon;
        app.menu_open = true;
        app.crt_enabled = true;
        app.toast = Some("Progres tersimpan lokal dengan aman.".to_string());
        let sample = app.export_json_string().expect("export json");
        app.prepare_import_from_text(&sample);
        app.menu_open = true;

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 780.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            app.show(ui);
        });
        assert!(!output.shapes.is_empty());
        output.textures_delta.clear();

        let _ = std::fs::remove_dir_all(dir);
    }
}
