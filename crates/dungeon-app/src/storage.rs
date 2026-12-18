//! Penyimpanan lokal atomik, pemulihan cadangan, dan ekspor/impor save v2/v3 (Fase 4).
//!
//! Dirancang murni dengan `std` + `dungeon-core` tanpa dependensi crate tambahan:
//! - Penulisan atomik lewat berkas sementara (`dungeon_save.json.tmp` + `sync_all` + `rename`).
//! - Rotasi cadangan terverifikasi (`dungeon_save.json.bak`) hanya dari berkas utama yang valid,
//!   sehingga berkas utama korup tidak pernah menimpa cadangan yang sehat.
//! - Pemulihan otomatis saat startup tanpa pernah panic (`LoadOutcome`).
//! - Penjadwal persistensi (`PersistScheduler`) dengan debounce 400 ms untuk input teks
//!   agar tidak memicu penulisan disk berulang di setiap ketikan (eMMC Android ramah baterai).
//! - Validasi & pratinjau impor JSON kompatibel format ekspor v2 (`dungeon-ml-dl:v1`, maks 1 MB).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use dungeon_core::camp::{validate_and_parse_save_json, MAX_SAVE_FILE_BYTES};
use dungeon_core::dates::{civil_from_days, format_date_key, is_valid_date_key};
use dungeon_core::formulas::get_level_progress;
use dungeon_core::reducer::Action;
use dungeon_core::state::{
    export_save_json, import_save_json, migrate_state_to_v3, GameState, CURRENT_VERSION,
    STORAGE_KEY,
};

/// Nama berkas simpanan utama.
pub const PRIMARY_FILENAME: &str = "dungeon_save.json";
/// Nama berkas staging sementara untuk penulisan atomik.
pub const TEMP_FILENAME: &str = "dungeon_save.json.tmp";
/// Nama berkas cadangan terverifikasi (simpanan sehat sebelumnya).
pub const BACKUP_FILENAME: &str = "dungeon_save.json.bak";
/// Nama berkas staging sementara saat memperbarui cadangan secara atomik.
const BACKUP_TEMP_FILENAME: &str = "dungeon_save.json.bak.tmp";

/// Kunci penyimpanan logis v2 (`dungeon-ml-dl:v1` — paritas `SPEC.md` §3).
pub const SAVE_STORAGE_KEY: &str = STORAGE_KEY;
/// Versi skema save aktif (`3`).
pub const SAVE_SCHEMA_VERSION: i64 = CURRENT_VERSION;
/// Batas maksimal ukuran file simpanan dalam byte (1 MB).
pub const MAX_SAVE_BYTES: usize = MAX_SAVE_FILE_BYTES;
/// Jeda debounce bawaan untuk aksi penyuntingan teks (`400 ms`).
pub const DEFAULT_DEBOUNCE_DURATION: Duration = Duration::from_millis(400);

// ============================================================================
// PENYIMPANAN ATOMIK + PEMULIHAN CADANGAN
// ============================================================================

/// Hasil pembacaan simpanan lokal saat aplikasi dibuka.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadOutcome {
    /// Belum ada berkas utama maupun cadangan (pengguna baru atau setelah reset).
    Fresh,
    /// Berkas utama (`dungeon_save.json`) terbaca dan lolos validasi.
    Loaded(GameState),
    /// Berkas utama hilang/rusak, tetapi cadangan (`.bak`) valid dan berhasil dipulihkan.
    RecoveredFromBackup { state: GameState, warning: String },
    /// Berkas utama dan cadangan keduanya rusak/tidak terbaca; aplikasi aman memakai state awal.
    CorruptedReset { warning: String },
}

impl LoadOutcome {
    /// Mengubah `LoadOutcome` menjadi pasangan `(GameState, Option<peringatan>)`
    /// untuk langsung dipakai saat inisialisasi `App`.
    pub fn into_state_and_warning(self) -> (GameState, Option<String>) {
        match self {
            Self::Fresh => (GameState::default(), None),
            Self::Loaded(state) => (state, None),
            Self::RecoveredFromBackup { state, warning } => (state, Some(warning)),
            Self::CorruptedReset { warning } => (GameState::default(), Some(warning)),
        }
    }
}

/// Pengelola berkas simpanan lokal atomik di direktori data aplikasi
/// (`AndroidApp::internal_data_path()` di Android atau direktori data host).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveStorage {
    base_dir: PathBuf,
}

enum ReadSaveResult {
    Missing,
    Valid {
        state: Box<GameState>,
        raw_bytes: Vec<u8>,
    },
    Invalid(String),
}

impl SaveStorage {
    /// Membuat pengelola penyimpanan dengan direktori dasar tertentu.
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// Direktori penyimpanan bawaan untuk host/desktop (tanpa crate eksternal):
    /// memakai `$XDG_DATA_HOME/dungeonlearning`, lalu `$HOME/.local/share/dungeonlearning`,
    /// dan jatuh kembali ke `std::env::temp_dir().join("dungeonlearning")`.
    pub fn host_default() -> Self {
        let base_dir = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .map(|p| p.join("dungeonlearning"))
            .or_else(|| {
                std::env::var_os("HOME")
                    .filter(|v| !v.is_empty())
                    .map(PathBuf::from)
                    .map(|p| p.join(".local").join("share").join("dungeonlearning"))
            })
            .unwrap_or_else(|| std::env::temp_dir().join("dungeonlearning"));
        Self { base_dir }
    }

    /// Direktori dasar tempat berkas simpanan berada.
    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    /// Path berkas simpanan utama (`dungeon_save.json`).
    pub fn primary_path(&self) -> PathBuf {
        self.base_dir.join(PRIMARY_FILENAME)
    }

    /// Path berkas staging sementara (`dungeon_save.json.tmp`).
    pub fn temp_path(&self) -> PathBuf {
        self.base_dir.join(TEMP_FILENAME)
    }

    /// Path berkas cadangan terverifikasi (`dungeon_save.json.bak`).
    pub fn backup_path(&self) -> PathBuf {
        self.base_dir.join(BACKUP_FILENAME)
    }

    fn backup_temp_path(&self) -> PathBuf {
        self.base_dir.join(BACKUP_TEMP_FILENAME)
    }

    /// Memuat state permainan dari penyimpanan lokal dengan pemulihan otomatis
    /// dari `.bak` bila berkas utama hilang atau korup. Tidak pernah panic.
    pub fn load(&self) -> LoadOutcome {
        let primary_path = self.primary_path();
        let backup_path = self.backup_path();

        let primary_err = match read_and_parse_save_file(&primary_path) {
            ReadSaveResult::Valid { state, .. } => return LoadOutcome::Loaded(*state),
            ReadSaveResult::Missing => None,
            ReadSaveResult::Invalid(reason) => Some(reason),
        };

        match read_and_parse_save_file(&backup_path) {
            ReadSaveResult::Valid { state, raw_bytes } => {
                // Pulihkan berkas utama dari cadangan sehat secara atomik (upaya terbaik).
                let _ = write_bytes_atomically(
                    &self.base_dir,
                    &self.temp_path(),
                    &primary_path,
                    &raw_bytes,
                );
                let warning = if primary_err.is_none() {
                    "Berkas simpanan utama tidak ditemukan; progres dipulihkan otomatis dari cadangan (.bak)."
                        .to_string()
                } else {
                    "Berkas simpanan utama rusak sehingga progres dipulihkan otomatis dari cadangan (.bak)."
                        .to_string()
                };
                LoadOutcome::RecoveredFromBackup {
                    state: *state,
                    warning,
                }
            }
            ReadSaveResult::Missing => match primary_err {
                None => LoadOutcome::Fresh,
                Some(err) => LoadOutcome::CorruptedReset {
                    warning: format!(
                        "Berkas simpanan lokal rusak dan cadangan tidak ditemukan ({err}). \
                         Progres dimulai ulang; jika kamu punya cadangan JSON, impor di Pengaturan."
                    ),
                },
            },
            ReadSaveResult::Invalid(bak_err) => match primary_err {
                None => LoadOutcome::CorruptedReset {
                    warning: format!(
                        "Berkas simpanan utama tidak ditemukan dan berkas cadangan rusak ({bak_err}). \
                         Progres dimulai ulang; impor file ekspor JSON di Pengaturan bila tersedia."
                    ),
                },
                Some(err) => LoadOutcome::CorruptedReset {
                    warning: format!(
                        "Berkas simpanan utama dan cadangan keduanya rusak ({err}; cadangan: {bak_err}). \
                         Progres dimulai ulang agar aplikasi tetap berjalan; impor cadangan JSON di Pengaturan bila tersedia."
                    ),
                },
            },
        }
    }

    /// Menyimpan `GameState` secara atomik dengan rotasi cadangan `.bak`:
    /// 1. Pastikan `base_dir` ada.
    /// 2. Serialisasi melalui `dungeon_core::state::export_save_json`.
    /// 3. Tulis ke `dungeon_save.json.tmp` lalu `sync_all()`.
    /// 4. Jika `dungeon_save.json` lama ada dan terbaca valid, salin atomik ke `dungeon_save.json.bak` + `sync_all()`.
    /// 5. Rename atomik `dungeon_save.json.tmp` -> `dungeon_save.json` + sinkron direktori.
    pub fn save_atomic(&self, state: &GameState) -> Result<(), String> {
        self.save_atomic_with_timestamp(state, &utc_now_iso())
    }

    /// Varian deterministik `save_atomic` dengan stempel waktu `exported_at` dari pemanggil.
    pub fn save_atomic_with_timestamp(
        &self,
        state: &GameState,
        exported_at: &str,
    ) -> Result<(), String> {
        fs::create_dir_all(&self.base_dir).map_err(|e| {
            format!(
                "Gagal membuat direktori simpanan '{}': {e}",
                self.base_dir.display()
            )
        })?;

        let json = export_for_user_at(state, exported_at)?;
        let primary_path = self.primary_path();
        let temp_path = self.temp_path();
        let backup_path = self.backup_path();
        let backup_temp_path = self.backup_temp_path();

        // Tulis data baru ke berkas staging + fsync.
        write_and_sync_file(&temp_path, json.as_bytes()).map_err(|e| {
            let _ = fs::remove_file(&temp_path);
            format!("Gagal menulis berkas sementara simpanan: {e}")
        })?;

        // Rotasi berkas utama lama -> .bak HANYA bila berkas utama lama valid,
        // agar berkas utama yang korup tidak merusak cadangan yang masih sehat.
        if let ReadSaveResult::Valid { raw_bytes, .. } = read_and_parse_save_file(&primary_path) {
            if let Err(e) =
                write_bytes_atomically(&self.base_dir, &backup_temp_path, &backup_path, &raw_bytes)
            {
                let _ = fs::remove_file(&temp_path);
                return Err(format!("Gagal memperbarui berkas cadangan (.bak): {e}"));
            }
        }

        // Rename atomik staging -> utama.
        if let Err(e) = fs::rename(&temp_path, &primary_path) {
            let _ = fs::remove_file(&temp_path);
            return Err(format!(
                "Gagal mengganti berkas simpanan utama secara atomik: {e}"
            ));
        }

        sync_directory_best_effort(&self.base_dir);
        Ok(())
    }

    /// Menghapus seluruh berkas simpanan lokal (utama, cadangan, dan staging).
    /// Idempoten: berkas yang tidak ada dianggap sudah terhapus.
    pub fn delete_all(&self) -> Result<(), String> {
        let mut errors = Vec::new();
        for path in [
            self.primary_path(),
            self.temp_path(),
            self.backup_path(),
            self.backup_temp_path(),
        ] {
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => errors.push(format!("{}: {e}", path.display())),
            }
        }
        sync_directory_best_effort(&self.base_dir);
        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "Sebagian berkas simpanan gagal dihapus: {}",
                errors.join("; ")
            ))
        }
    }
}

// ============================================================================
// PENJADWAL PERSISTENSI (DEBOUNCE VS SEGERA)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingSave {
    None,
    Immediate,
    Debounced { due_at: Instant },
}

/// Penjadwal penyimpanan untuk mencegah penulisan disk berlebihan saat mengetik
/// (misalnya `Action::SetEvidenceNote`, `SetReflectionAnswer`, `SetChunkSummary`),
/// sambil tetap menyimpan segera pada aksi penting (pertarungan, boss, review, pengaturan, impor, reset).
#[derive(Debug, Clone)]
pub struct PersistScheduler {
    debounce: Duration,
    pending: PendingSave,
}

impl Default for PersistScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl PersistScheduler {
    /// Membuat penjadwal dengan jeda debounce bawaan (`400 ms`).
    pub fn new() -> Self {
        Self::with_debounce(DEFAULT_DEBOUNCE_DURATION)
    }

    /// Membuat penjadwal dengan jeda debounce kustom.
    pub fn with_debounce(debounce: Duration) -> Self {
        Self {
            debounce,
            pending: PendingSave::None,
        }
    }

    /// Menandai state harus segera ditulis pada siklus flush berikutnya
    /// (mengesampingkan debounce yang sedang berjalan).
    pub fn mark_immediate(&mut self) {
        self.pending = PendingSave::Immediate;
    }

    /// Menandai state perlu ditulis setelah jeda debounce (400 ms dari `now`).
    /// Bila sebelumnya sudah ada tanda `Immediate` yang belum di-flush,
    /// prioritas segera tetap dipertahankan.
    pub fn mark_debounced(&mut self, now: Instant) {
        if matches!(self.pending, PendingSave::Immediate) {
            return;
        }
        match now.checked_add(self.debounce) {
            Some(due_at) => self.pending = PendingSave::Debounced { due_at },
            None => self.pending = PendingSave::Immediate,
        }
    }

    /// Memilih jadwal segera vs debounce berdasarkan jenis `Action` reducer.
    pub fn schedule_for_action(&mut self, action: &Action, now: Instant) {
        if Self::is_debounced_action(action) {
            self.mark_debounced(now);
        } else {
            self.mark_immediate();
        }
    }

    /// `true` untuk aksi input teks per-ketikan dan geser slider kontinu
    /// yang aman di-debounce 400 ms agar tidak memicu badai `fsync()` di Android.
    pub fn is_debounced_action(action: &Action) -> bool {
        matches!(
            action,
            Action::SetEvidenceNote { .. }
                | Action::SetReflectionAnswer { .. }
                | Action::SetChunkSummary { .. }
                | Action::SetSfxVolume { .. }
                | Action::SetMusicVolume { .. }
                | Action::SetIntervalScale { .. }
        )
    }

    /// `true` bila penyimpanan sudah jatuh tempo untuk ditulis sekarang.
    pub fn should_flush(&self, now: Instant) -> bool {
        match self.pending {
            PendingSave::None => false,
            PendingSave::Immediate => true,
            PendingSave::Debounced { due_at } => now >= due_at,
        }
    }

    /// Sisa waktu hingga flush berikutnya (`None` bila tidak ada perubahan tertunda,
    /// `Some(Duration::ZERO)` bila harus di-flush segera).
    pub fn next_flush_delay(&self, now: Instant) -> Option<Duration> {
        match self.pending {
            PendingSave::None => None,
            PendingSave::Immediate => Some(Duration::ZERO),
            PendingSave::Debounced { due_at } => Some(due_at.saturating_duration_since(now)),
        }
    }

    /// Menandai penulisan selesai dan menghapus status tertunda.
    pub fn mark_flushed(&mut self) {
        self.pending = PendingSave::None;
    }

    /// `true` bila masih ada perubahan yang belum ditulis ke disk
    /// (wajib di-flush saat Android memasuki `Suspended` / background).
    pub fn has_pending(&self) -> bool {
        !matches!(self.pending, PendingSave::None)
    }
}

// ============================================================================
// EKSPOR / IMPOR SAVE PENGGUNA & PRATINJAU KONFIRMASI
// ============================================================================

/// Ringkasan simpanan untuk pratinjau konfirmasi sebelum menimpa progres lokal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePreview {
    pub player_name: String,
    pub level: u32,
    pub xp: u32,
    pub completed_rooms: usize,
    pub defeated_bosses: usize,
    pub completed_tower_quests: usize,
    pub review_items: usize,
}

impl SavePreview {
    /// Membangun pratinjau terukur dari `GameState` yang sudah tervalidasi.
    pub fn from_state(state: &GameState) -> Self {
        let progress = get_level_progress(state.xp);
        Self {
            player_name: state.player_name.clone(),
            level: progress.level.clamp(1, u32::MAX as i64) as u32,
            xp: state.xp.clamp(0, u32::MAX as i64) as u32,
            completed_rooms: state.completed_rooms.len(),
            defeated_bosses: state.defeated_bosses.len(),
            completed_tower_quests: state.completed_tower_quests.len(),
            review_items: state.review_queue.len(),
        }
    }

    /// Ringkasan satu baris berbahasa Indonesia untuk dialog konfirmasi impor.
    pub fn summary_line(&self) -> String {
        format!(
            "{} · Lv.{} ({} XP) · {} ruangan · {} boss · {} quest menara · {} kartu ulasan",
            self.player_name,
            self.level,
            self.xp,
            self.completed_rooms,
            self.defeated_bosses,
            self.completed_tower_quests,
            self.review_items,
        )
    }
}

/// Memvalidasi string JSON impor pengguna (batas <= 1 MB, sanitasi & migrasi v1/v2 -> v3
/// lewat `dungeon-core`), lalu mengembalikan `(GameState, SavePreview)` untuk pratinjau UI.
pub fn prepare_import(raw_json: &str) -> Result<(GameState, SavePreview), String> {
    if raw_json.len() > MAX_SAVE_BYTES {
        return Err(
            "Ukuran file terlalu besar (maksimal 1 MB). File simpanan ditolak.".to_string(),
        );
    }
    let cleaned = strip_utf8_bom(raw_json);
    if cleaned.trim().is_empty() {
        return Err("Teks atau file JSON kosong.".to_string());
    }
    let state = import_save_json(cleaned)?;
    let preview = SavePreview::from_state(&state);
    Ok((state, preview))
}

/// Mengekspor `GameState` menjadi JSON terformat sesuai spesifikasi ekspor v2/v3
/// (`{ "version": 3, "exportedAt": "...", "state": { ... } }`).
pub fn export_for_user(state: &GameState) -> Result<String, String> {
    export_for_user_at(state, &utc_now_iso())
}

/// Varian deterministik `export_for_user` dengan stempel waktu `exported_at` eksplisit.
pub fn export_for_user_at(state: &GameState, exported_at: &str) -> Result<String, String> {
    let json = export_save_json(state, exported_at);
    if json.is_empty() {
        return Err("Gagal mengekspor data simpanan ke format JSON.".to_string());
    }
    if json.len() > MAX_SAVE_BYTES {
        return Err(format!(
            "Ukuran data ekspor melebihi batas maksimal {} byte (1 MB).",
            MAX_SAVE_BYTES
        ));
    }
    Ok(json)
}

/// Nama berkas ekspor yang disarankan: `dungeon-learning-save-YYYY-MM-DD.json`.
/// Bila `date_key` bukan `YYYY-MM-DD` valid, jatuh kembali ke tanggal UTC saat ini.
pub fn suggested_export_filename(date_key: &str) -> String {
    let trimmed = date_key.trim();
    if is_valid_date_key(trimmed) {
        format!("dungeon-learning-save-{trimmed}.json")
    } else {
        format!("dungeon-learning-save-{}.json", utc_today_key())
    }
}

/// Nama berkas ekspor yang disarankan untuk tanggal UTC hari ini
/// (`dungeon-learning-save-YYYY-MM-DD.json`).
pub fn suggested_export_filename_today() -> String {
    suggested_export_filename(&utc_today_key())
}

// ============================================================================
// HELPER INTERNAL (I/O TERBATAS, ATOMIC WRITE, WAKTU UTC)
// ============================================================================

fn strip_utf8_bom(s: &str) -> &str {
    s.strip_prefix('\u{feff}').unwrap_or(s)
}

/// Parsing berkas lokal tanpa memaksa `has_started = true` (berbeda dari impor manual
/// `import_save_json`, sehingga round-trip lokal mempertahankan nilai `has_started` asli).
fn parse_persisted_save_json(raw_json: &str) -> Result<GameState, String> {
    if raw_json.len() > MAX_SAVE_BYTES {
        return Err(
            "Ukuran file terlalu besar (maksimal 1 MB). File simpanan ditolak.".to_string(),
        );
    }
    let cleaned = strip_utf8_bom(raw_json);
    let mut sanitized = validate_and_parse_save_json(cleaned)?;
    // Pertahankan field aditif v3.2 `learningMode` (validator v2.1.0 di camp.rs
    // hanya menyalin 50 field klasik; nilai hilang/tak dikenal jatuh ke `Standard`).
    if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(cleaned) {
        if let Some(obj) = parsed.as_object() {
            let candidate = match obj.get("state") {
                Some(serde_json::Value::Object(inner)) => inner,
                _ => obj,
            };
            if let Some(raw_mode) = candidate
                .get("learningMode")
                .and_then(serde_json::Value::as_str)
            {
                sanitized.insert(
                    "learningMode".to_string(),
                    serde_json::Value::String(raw_mode.to_string()),
                );
            }
        }
    }
    Ok(migrate_state_to_v3(&sanitized))
}

fn read_and_parse_save_file(path: &Path) -> ReadSaveResult {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return ReadSaveResult::Missing,
        Err(e) => return ReadSaveResult::Invalid(format!("gagal membuka berkas: {e}")),
    };

    if let Ok(meta) = file.metadata() {
        if meta.is_dir() {
            return ReadSaveResult::Invalid("path simpanan berupa direktori".to_string());
        }
        if meta.len() > MAX_SAVE_BYTES as u64 {
            return ReadSaveResult::Invalid("ukuran berkas melebihi batas 1 MB".to_string());
        }
    }

    let mut raw_bytes = Vec::new();
    let limit = (MAX_SAVE_BYTES as u64).saturating_add(1);
    if let Err(e) = file.take(limit).read_to_end(&mut raw_bytes) {
        return ReadSaveResult::Invalid(format!("gagal membaca isi berkas: {e}"));
    }
    if raw_bytes.len() > MAX_SAVE_BYTES {
        return ReadSaveResult::Invalid("ukuran berkas melebihi batas 1 MB".to_string());
    }

    let text = match String::from_utf8(raw_bytes.clone()) {
        Ok(s) => s,
        Err(_) => return ReadSaveResult::Invalid("berkas bukan teks UTF-8 valid".to_string()),
    };

    match parse_persisted_save_json(&text) {
        Ok(state) => ReadSaveResult::Valid {
            state: Box::new(state),
            raw_bytes,
        },
        Err(err) => ReadSaveResult::Invalid(err),
    }
}

fn write_and_sync_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.flush()?;
    file.sync_all()?;
    Ok(())
}

fn write_bytes_atomically(
    base_dir: &Path,
    tmp_path: &Path,
    target_path: &Path,
    bytes: &[u8],
) -> io::Result<()> {
    write_and_sync_file(tmp_path, bytes).inspect_err(|_| {
        let _ = fs::remove_file(tmp_path);
    })?;
    fs::rename(tmp_path, target_path).inspect_err(|_| {
        let _ = fs::remove_file(tmp_path);
    })?;
    sync_directory_best_effort(base_dir);
    Ok(())
}

fn sync_directory_best_effort(dir: &Path) {
    if let Ok(handle) = File::open(dir) {
        let _ = handle.sync_all();
    }
}

fn utc_now_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    let (hh, mm, ss) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}.000Z")
}

fn utc_today_key() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (y, m, d) = civil_from_days(secs.div_euclid(86_400));
    format_date_key(y, m, d)
}

// ============================================================================
// TEST UNIT (M4 PERSISTENCE & KOMPATIBILITAS EKSPOR V2)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_core::camp::{StudySession, StudySessionSource};
    use dungeon_core::lesson_engine::{LessonChunkProgress, ReviewQueueEntry};
    use dungeon_core::spellbook::QuestionStat;
    use dungeon_core::state::{
        BossProgressState, DailyQuestId, DailyQuestsState, DojoDailyXp, LearningMode,
        PerformanceMode, PomodoroMode, PomodoroState, PomodoroStatus, ReadingFontMode,
        ReviewDailyXp, StreakShieldState,
    };
    use std::collections::BTreeMap;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

    struct TempTestDir {
        path: PathBuf,
    }

    impl TempTestDir {
        fn new(label: &str) -> Self {
            let seq = TEST_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
            let pid = std::process::id();
            let path = std::env::temp_dir()
                .join(format!("dungeon_storage_test_{pid}_{seq}_{label}"));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("gagal membuat direktori uji sementara");
            Self { path }
        }

        fn storage(&self) -> SaveStorage {
            SaveStorage::new(self.path.clone())
        }
    }

    impl Drop for TempTestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn sample_state(name: &str, xp: i64, has_started: bool) -> GameState {
        let mut s = GameState {
            has_started,
            player_name: name.to_string(),
            avatar_id: "ranger".to_string(),
            xp,
            streak: 4,
            last_active_date: Some("2026-12-18".to_string()),
            completed_rooms: vec!["topic-1".to_string(), "topic-6".to_string()],
            spells_unlocked: vec!["s1".to_string(), "s6".to_string()],
            defeated_bosses: vec!["boss-1".to_string()],
            dojo_daily_xp: DojoDailyXp {
                date: "2026-12-18".to_string(),
                xp: 8,
            },
            ..Default::default()
        };
        s.evidence_notes.insert(
            "topic-21".to_string(),
            "Commit Git rapi + unit test hijau".to_string(),
        );
        s.evidence_notes.insert(
            "21".to_string(),
            "Commit Git rapi + unit test hijau".to_string(),
        );
        s.review_queue.insert(
            "t1c1r1".to_string(),
            ReviewQueueEntry {
                box_: 2,
                due: "2026-12-25".to_string(),
            },
        );
        s.study_sessions.push(StudySession {
            id: "ses-1".to_string(),
            topic_id: "topic-1".to_string(),
            duration_minutes: 45.0,
            date: "2026-12-18".to_string(),
            note: Some("Latihan aljabar".to_string()),
            source: StudySessionSource::Pomodoro,
            created_at: 1766040000000,
        });
        s.question_stats.insert(
            "t1q1".to_string(),
            QuestionStat {
                seen: 2,
                wrong: 0,
                correct_streak: 2,
            },
        );
        s.boss_progress.insert(
            1,
            BossProgressState {
                cleared_phases: vec![1, 2, 3],
                potions: 1,
                last_variant_by_phase: BTreeMap::from([(1, 0), (2, 1)]),
                perks_applied: None,
            },
        );
        s.lesson_progress.insert(
            "t1c1".to_string(),
            LessonChunkProgress {
                done: true,
                attempts: 2,
                attempted_activities: vec!["t1c1p1".to_string(), "t1c1p2".to_string()],
            },
        );
        s.settings.interval_scale = 1.2;
        s
    }

    #[test]
    fn load_returns_fresh_when_no_files_exist() {
        let dir = TempTestDir::new("fresh");
        let storage = dir.storage();
        assert_eq!(storage.load(), LoadOutcome::Fresh);
        assert_eq!(
            storage.load().into_state_and_warning(),
            (GameState::default(), None)
        );

        // Direktori yang belum pernah dibuat pun harus mengembalikan Fresh tanpa panic.
        let nonexistent = SaveStorage::new(dir.path.join("belum_ada/sub"));
        assert_eq!(nonexistent.load(), LoadOutcome::Fresh);
    }

    #[test]
    fn save_atomic_creates_nested_base_dir_and_host_default_is_valid() {
        let dir = TempTestDir::new("nested_dir");
        let nested = SaveStorage::new(dir.path.join("a/b/c"));
        let state = sample_state("Direktori Bersarang", 180, true);
        nested
            .save_atomic(&state)
            .expect("save_atomic harus membuat direktori induk otomatis");
        assert_eq!(nested.load(), LoadOutcome::Loaded(state));

        let host = SaveStorage::host_default();
        assert!(host.base_dir().ends_with("dungeonlearning"));
        assert!(host.primary_path().ends_with(PRIMARY_FILENAME));
        assert!(host.temp_path().ends_with(TEMP_FILENAME));
        assert!(host.backup_path().ends_with(BACKUP_FILENAME));
    }

    #[test]
    fn empty_zero_byte_primary_recovers_from_backup() {
        let dir = TempTestDir::new("zero_byte");
        let storage = dir.storage();

        let state_v1 = sample_state("Sebelum Mati Listrik", 420, true);
        let state_v2 = sample_state("Sesudah", 840, true);
        storage.save_atomic(&state_v1).unwrap();
        storage.save_atomic(&state_v2).unwrap();

        // Simulasi berkas terpotong menjadi 0 byte akibat mati daya.
        fs::write(storage.primary_path(), b"").unwrap();
        match storage.load() {
            LoadOutcome::RecoveredFromBackup { state, warning } => {
                assert_eq!(state, state_v1);
                assert!(!warning.is_empty());
            }
            other => panic!("diharapkan RecoveredFromBackup, dapat: {other:?}"),
        }
    }

    #[test]
    fn roundtrip_atomic_save_cleans_tmp_and_creates_backup_on_second_save() {
        let dir = TempTestDir::new("roundtrip");
        let storage = dir.storage();

        // Simpanan pertama: memastikan has_started=false juga tetap terjaga utuh.
        let first = sample_state("Petualang Satu", 300, false);
        storage
            .save_atomic_with_timestamp(&first, "2026-12-18T08:00:00.000Z")
            .expect("simpanan pertama harus berhasil");

        assert!(storage.primary_path().exists(), "berkas utama harus ada");
        assert!(
            !storage.temp_path().exists(),
            "berkas .tmp harus bersih setelah rename atomik"
        );
        assert!(
            !storage.backup_path().exists(),
            "berkas .bak belum dibuat pada simpanan pertama"
        );
        assert_eq!(storage.load(), LoadOutcome::Loaded(first.clone()));

        // Simpanan kedua: .bak harus dibuat berisi simpanan pertama, utama berisi simpanan kedua.
        let second = sample_state("Petualang Dua", 960, true);
        storage
            .save_atomic_with_timestamp(&second, "2026-12-18T09:00:00.000Z")
            .expect("simpanan kedua harus berhasil");

        assert!(storage.primary_path().exists());
        assert!(!storage.temp_path().exists());
        assert!(
            storage.backup_path().exists(),
            "berkas .bak harus dibuat saat simpanan kedua"
        );
        assert_eq!(storage.load(), LoadOutcome::Loaded(second));

        // Pastikan isi .bak benar-benar simpanan pertama.
        let bak_raw = fs::read_to_string(storage.backup_path()).unwrap();
        let bak_state = parse_persisted_save_json(&bak_raw).unwrap();
        assert_eq!(bak_state, first);
    }

    #[test]
    fn corrupted_primary_recovers_exact_state_from_backup_and_repairs_primary() {
        let dir = TempTestDir::new("recover_corrupt");
        let storage = dir.storage();

        let state_v1 = sample_state("Penjaga Cadangan", 540, true);
        let state_v2 = sample_state("Simpanan Terbaru", 1200, true);

        storage.save_atomic(&state_v1).unwrap();
        storage.save_atomic(&state_v2).unwrap();

        // Rusak berkas utama (JSON terpotong di tengah).
        fs::write(
            storage.primary_path(),
            b"{\"version\":3,\"state\":{\"playerName\":\"Terpotong\",\"xp\":12",
        )
        .unwrap();

        let outcome = storage.load();
        match outcome {
            LoadOutcome::RecoveredFromBackup { state, warning } => {
                assert_eq!(state, state_v1);
                assert!(!warning.is_empty());
            }
            other => panic!("diharapkan RecoveredFromBackup, dapat: {other:?}"),
        }

        // Berkas utama semestinya sudah dipulihkan dari .bak sehingga load berikutnya langsung Loaded.
        assert_eq!(storage.load(), LoadOutcome::Loaded(state_v1));
    }

    #[test]
    fn missing_primary_recovers_from_backup() {
        let dir = TempTestDir::new("recover_missing");
        let storage = dir.storage();

        let state_v1 = sample_state("Backup Selamat", 720, true);
        let state_v2 = sample_state("Utama Hilang", 1500, true);

        storage.save_atomic(&state_v1).unwrap();
        storage.save_atomic(&state_v2).unwrap();
        fs::remove_file(storage.primary_path()).unwrap();

        match storage.load() {
            LoadOutcome::RecoveredFromBackup { state, warning } => {
                assert_eq!(state, state_v1);
                assert!(warning.contains("cadangan"));
            }
            other => panic!("diharapkan RecoveredFromBackup, dapat: {other:?}"),
        }
        assert!(storage.primary_path().exists());
    }

    #[test]
    fn saving_over_corrupt_primary_preserves_healthy_backup() {
        let dir = TempTestDir::new("preserve_healthy_bak");
        let storage = dir.storage();

        let state_v1 = sample_state("Cadangan Sehat", 480, true);
        let state_v2 = sample_state("Utama Sebelum Rusak", 900, true);
        let state_v3 = sample_state("Simpanan Baru", 1300, true);

        storage.save_atomic(&state_v1).unwrap();
        storage.save_atomic(&state_v2).unwrap();

        // Korupsikan primary dengan byte non-UTF8.
        fs::write(storage.primary_path(), [0xFF, 0xFE, 0x00, 0x42]).unwrap();

        // Simpan state_v3 — .bak harus tetap state_v1 (bukan byte rusak!).
        storage.save_atomic(&state_v3).unwrap();
        assert_eq!(storage.load(), LoadOutcome::Loaded(state_v3));

        let bak_raw = fs::read_to_string(storage.backup_path()).unwrap();
        let bak_state = parse_persisted_save_json(&bak_raw).unwrap();
        assert_eq!(bak_state, state_v1);
    }

    #[test]
    fn both_primary_and_backup_corrupted_returns_corrupted_reset_without_panicking() {
        let dir = TempTestDir::new("both_corrupt");
        let storage = dir.storage();

        fs::write(storage.primary_path(), b"{invalid json truncated").unwrap();
        fs::write(storage.backup_path(), [0xFF, 0x00, 0xFE, 0xAA]).unwrap();

        match storage.load() {
            LoadOutcome::CorruptedReset { warning } => {
                assert!(!warning.is_empty());
            }
            other => panic!("diharapkan CorruptedReset, dapat: {other:?}"),
        }

        // Kasus primer korup + cadangan tidak ada juga harus CorruptedReset.
        fs::remove_file(storage.backup_path()).unwrap();
        assert!(matches!(storage.load(), LoadOutcome::CorruptedReset { .. }));

        // Kasus primer > 1 MB (oversized) + cadangan tidak ada juga tidak boleh panic.
        fs::write(storage.primary_path(), vec![b'x'; MAX_SAVE_BYTES + 64]).unwrap();
        assert!(matches!(storage.load(), LoadOutcome::CorruptedReset { .. }));
    }

    #[test]
    fn delete_all_clears_all_files_and_is_idempotent() {
        let dir = TempTestDir::new("delete_all");
        let storage = dir.storage();

        let s1 = sample_state("A", 100, true);
        let s2 = sample_state("B", 200, true);
        storage.save_atomic(&s1).unwrap();
        storage.save_atomic(&s2).unwrap();
        fs::write(storage.temp_path(), b"stale tmp").unwrap();

        storage.delete_all().expect("delete_all harus berhasil");
        assert!(!storage.primary_path().exists());
        assert!(!storage.backup_path().exists());
        assert!(!storage.temp_path().exists());
        assert_eq!(storage.load(), LoadOutcome::Fresh);

        // Panggilan ulang saat sudah kosong tetap Ok.
        storage
            .delete_all()
            .expect("delete_all kedua harus idempoten");
    }

    #[test]
    fn prepare_import_rejects_oversized_and_invalid_payloads() {
        let oversized = "x".repeat(MAX_SAVE_BYTES + 1);
        let err = prepare_import(&oversized).unwrap_err();
        assert!(err.contains("1 MB"), "pesan galat harus menyebut 1 MB: {err}");

        assert!(prepare_import("").is_err());
        assert!(prepare_import("   \n\t ").is_err());
        assert!(prepare_import("{broken json").is_err());
        assert!(prepare_import(r#"{"foo":"bar"}"#).is_err());
        assert!(prepare_import(r#"{"version":3,"state":null}"#).is_err());
    }

    #[test]
    fn prepare_import_authentic_v2_export_fixture_and_legacy_v2_migration() {
        // Berkas ekspor asli format v2 (`useGameStore.ts:exportSaveJSON`, kunci `dungeon-ml-dl:v1`),
        // lengkap dengan seluruh 50 field camelCase v2.1.0 (termasuk reviewDailyXP,
        // reviewMemoryPotions, dailyQuests, streakShield, pomodoro, performanceMode,
        // readingFont, crtScanlines, unlockedDlcPreview, serta bossProgress Lantai 7 DLC).
        let authentic_v2_export = r#"{
  "version": 3,
  "exportedAt": "2026-12-18T05:45:12.000Z",
  "state": {
    "version": 3,
    "hasStarted": true,
    "playerName": "Ratu Tensor Nusantara",
    "avatarId": "ranger",
    "xp": 1450,
    "streak": 7,
    "lastActiveDate": "2026-12-18",
    "completedRooms": ["topic-1", "topic-2", "topic-6", "topic-7", "topic-21"],
    "defeatedBosses": ["boss-1"],
    "completedTowerQuests": ["m1"],
    "towerSteps": {
      "m1": { "m1s1": true, "m1s2": true, "m1s3": true, "m1s4": true, "m1s5": true },
      "m2": { "m2s1": true }
    },
    "towerCompleted": ["m1"],
    "reflections": {
      "p1": "Memahami aljabar linear membuat arsitektur neural jauh lebih masuk akal."
    },
    "specialization": "Embedded ML / TinyML & Edge AI",
    "certificateIssuedAt": null,
    "relics": ["relic-1", "relic-g1", "relic-m1"],
    "badges": ["badge-1"],
    "quizBestScores": { "topic-1": 100, "topic-2": 80, "topic-6": 100 },
    "bestScoreByTopic": { "topic-1": 100, "topic-2": 80, "topic-6": 100 },
    "quizBonusClaimedRooms": ["topic-1", "topic-6"],
    "echoBonusClaimedRooms": ["topic-6"],
    "spellsUnlocked": ["s1", "s2", "s6", "s7", "s21"],
    "questionStats": {
      "t1q1": { "seen": 4, "wrong": 1, "correctStreak": 3 }
    },
    "bossProgress": {
      "1": { "clearedPhases": [1, 2, 3, 4, 5, 6], "potions": 1, "lastVariantByPhase": { "1": 0, "2": 1 } },
      "2": { "clearedPhases": [1, 2], "potions": 2, "lastVariantByPhase": { "1": 0 } },
      "3": { "clearedPhases": [], "potions": 3, "lastVariantByPhase": {} },
      "4": { "clearedPhases": [], "potions": 2, "lastVariantByPhase": {} },
      "5": { "clearedPhases": [1], "potions": 2, "lastVariantByPhase": { "1": 1 } },
      "7": { "clearedPhases": [], "potions": 3, "lastVariantByPhase": {} }
    },
    "dojoDailyXP": { "date": "2026-12-18", "xp": 14 },
    "reviewDailyXP": { "date": "2026-12-18", "xp": 12, "cardsReviewed": 4, "potionProgress": 4 },
    "reviewMemoryPotions": 2,
    "dailyQuests": { "date": "2026-12-18", "chunkDone": true, "reviewCount": 4, "battleDone": true, "claimedIds": ["chunk"] },
    "streakShield": { "lastUsedWeek": "2026-12-14" },
    "pomodoro": { "status": "paused", "mode": "focus", "topicId": "topic-6", "targetMinutes": 25, "startedAt": null, "elapsedSeconds": 300 },
    "evidenceNotes": {
      "topic-21": "Repo GitHub dengan 12 commit bersih dan pytest hijau.",
      "m1": "Ringkasan bab ISLP selesai."
    },
    "studySessions": [
      {
        "id": "ses-v2-1",
        "topicId": "topic-1",
        "durationMinutes": 90,
        "date": "2026-12-17",
        "note": "Latihan pecahan dan regresi garis",
        "source": "manual",
        "createdAt": 1765950000000
      },
      {
        "id": "ses-v2-2",
        "topicId": "topic-6",
        "durationMinutes": 50,
        "date": "2026-12-18",
        "source": "pomodoro",
        "createdAt": 1766030000000
      }
    ],
    "weeklyTargetHours": 10.5,
    "claimedWeeklyBonusWeeks": ["2026-12-14"],
    "activeFloorId": 2,
    "activeNodeByFloor": {
      "1": "boss-1",
      "2": "topic-8",
      "3": "topic-12",
      "4": "topic-18",
      "5": "topic-22"
    },
    "soundEnabled": true,
    "sfxVolume": 0.65,
    "musicEnabled": true,
    "musicVolume": 0.3,
    "reduceMotion": false,
    "performanceMode": "low",
    "readingFont": "comfortable",
    "crtScanlines": false,
    "unlockedDlcPreview": false,
    "lessonProgress": {
      "t1c1": { "done": true, "attempts": 3, "attemptedActivities": ["t1c1p1", "t1c1p2", "t1c1p3"] }
    },
    "summaries": {
      "t1c1": "Mean sensitif outlier sedangkan median lebih tahan."
    },
    "taskDone": { "t21c1": true, "m1c1": true },
    "reviewQueue": {
      "t1c1r1": { "box": 2, "due": "2026-12-25" },
      "t1c2r1": { "box": 0, "due": "2026-12-18" },
      "t2c1r1": { "box": 4, "due": "2027-01-15" }
    },
    "settings": { "intervalScale": 1.5 }
  }
}"#;

        // Uji juga dengan awalan UTF-8 BOM yang sering muncul pada file unduhan.
        let with_bom = format!("\u{feff}{authentic_v2_export}");
        let (state, preview) =
            prepare_import(&with_bom).expect("ekspor v2 asli harus terimpor mulus");

        // Kurva level SPEC §3: 60 * (L - 1)^2 -> Lv5 = 960, Lv6 = 1500 -> 1450 XP = Level 5.
        assert!(state.has_started);
        assert_eq!(state.version, SAVE_SCHEMA_VERSION);
        assert_eq!(state.player_name, "Ratu Tensor Nusantara");
        assert_eq!(state.avatar_id, "ranger");
        assert_eq!(state.xp, 1450);
        assert_eq!(state.streak, 7);
        assert_eq!(state.completed_rooms.len(), 5);
        assert_eq!(state.defeated_bosses, vec!["boss-1".to_string()]);
        assert_eq!(state.completed_tower_quests, vec!["m1".to_string()]);
        assert_eq!(state.review_queue.len(), 3);
        assert_eq!(state.review_queue["t1c1r1"].box_, 2);
        assert_eq!(state.review_queue["t1c2r1"].due, "2026-12-18");
        assert_eq!(state.review_queue["t2c1r1"].box_, 4);
        assert_eq!(state.study_sessions.len(), 2);
        assert_eq!(state.study_sessions[0].duration_minutes, 90.0);
        assert_eq!(state.study_sessions[1].source, StudySessionSource::Pomodoro);
        assert_eq!(state.weekly_target_hours, 10.5);
        assert_eq!(state.boss_progress[&1].cleared_phases, vec![1, 2, 3, 4, 5, 6]);
        assert_eq!(state.boss_progress[&2].cleared_phases, vec![1, 2]);
        assert_eq!(state.settings.interval_scale, 1.5);
        assert_eq!(state.dojo_daily_xp.xp, 14);
        assert_eq!(
            state.evidence_notes.get("topic-21").map(String::as_str),
            Some("Repo GitHub dengan 12 commit bersih dan pytest hijau.")
        );
        // Verifikasi seluruh 9 field baru v2.1.0 (skema 50-field) terjaga utuh saat impor.
        assert_eq!(state.review_daily_xp.date, "2026-12-18");
        assert_eq!(state.review_daily_xp.xp, 12);
        assert_eq!(state.review_daily_xp.cards_reviewed, 4);
        assert_eq!(state.review_daily_xp.potion_progress, 4);
        assert_eq!(state.review_memory_potions, 2);
        assert_eq!(state.daily_quests.date, "2026-12-18");
        assert!(state.daily_quests.chunk_done);
        assert_eq!(state.daily_quests.review_count, 4);
        assert!(state.daily_quests.battle_done);
        assert_eq!(state.daily_quests.claimed_ids, vec![DailyQuestId::Chunk]);
        assert_eq!(
            state.streak_shield.last_used_week.as_deref(),
            Some("2026-12-14")
        );
        assert_eq!(state.pomodoro.status, PomodoroStatus::Paused);
        assert_eq!(state.pomodoro.mode, PomodoroMode::Focus);
        assert_eq!(state.pomodoro.topic_id, "topic-6");
        assert_eq!(state.pomodoro.target_minutes, 25);
        assert_eq!(state.pomodoro.elapsed_seconds, 300);
        assert_eq!(state.performance_mode, PerformanceMode::Low);
        assert_eq!(state.reading_font, ReadingFontMode::Comfortable);
        assert!(!state.crt_scanlines);
        assert!(!state.unlocked_dlc_preview);
        assert_eq!(state.learning_mode, LearningMode::Standard);
        assert_eq!(state.boss_progress[&7].potions, 3);

        assert_eq!(
            preview,
            SavePreview {
                player_name: "Ratu Tensor Nusantara".to_string(),
                level: 5,
                xp: 1450,
                completed_rooms: 5,
                defeated_bosses: 1,
                completed_tower_quests: 1,
                review_items: 3,
            }
        );
        let summary = preview.summary_line();
        assert!(summary.contains("Ratu Tensor Nusantara"));
        assert!(summary.contains("Lv.5"));
        assert!(summary.contains("1450 XP"));

        // Uji pula format skema v2 lawas (bossProgress datar + ID quest tower-1).
        let legacy_v2 = r#"{
  "version": 2,
  "state": {
    "playerName": "Veteran Skema V2",
    "xp": 600,
    "completedRooms": ["topic-1", "topic-2", "topic-6"],
    "defeatedBosses": ["boss-1"],
    "completedTowerQuests": ["tower-1"],
    "bossProgress": {
      "clearedPhases": [1, 2, 3],
      "potions": 1,
      "lastVariantByPhase": { "1": 0, "2": 1 }
    },
    "reviewQueue": {
      "t1c1r1": { "box": 1, "due": "2026-12-20" }
    }
  }
}"#;
        let (v2_state, v2_preview) =
            prepare_import(legacy_v2).expect("save skema v2 lawas harus termigrasi mulus");
        // 600 XP -> Lv4 (540 <= 600 < 960).
        assert_eq!(v2_preview.level, 4);
        assert_eq!(v2_preview.xp, 600);
        assert_eq!(v2_preview.completed_rooms, 3);
        assert_eq!(v2_preview.defeated_bosses, 1);
        assert_eq!(v2_preview.completed_tower_quests, 1);
        assert_eq!(v2_preview.review_items, 1);
        assert_eq!(v2_state.tower_completed, vec!["m1".to_string()]);
        assert_eq!(v2_state.boss_progress[&1].cleared_phases, vec![1, 2, 3]);
        assert_eq!(v2_state.learning_mode, LearningMode::Standard);
        assert!(v2_state.spells_unlocked.contains(&"s1".to_string()));
        assert!(v2_state.spells_unlocked.contains(&"s2".to_string()));
        assert!(v2_state.spells_unlocked.contains(&"s6".to_string()));
    }

    #[test]
    fn export_for_user_and_suggested_filename_match_v2_format() {
        let state = sample_state("Alkemis Ekspor", 960, true);
        let exported = export_for_user(&state).expect("ekspor harus berhasil");
        assert!(exported.contains("\"version\": 3"));
        assert!(exported.contains("\"exportedAt\":"));
        assert!(exported.contains("\"state\":"));

        let (reimported, preview) =
            prepare_import(&exported).expect("hasil ekspor harus bisa diimpor ulang");
        assert_eq!(reimported, state);
        assert_eq!(preview.player_name, "Alkemis Ekspor");
        assert_eq!(preview.level, 5); // 60 * (5-1)^2 = 960
        assert_eq!(preview.xp, 960);

        assert_eq!(
            suggested_export_filename("2026-12-18"),
            "dungeon-learning-save-2026-12-18.json"
        );
        let fallback = suggested_export_filename("invalid-date");
        assert!(fallback.starts_with("dungeon-learning-save-"));
        assert!(fallback.ends_with(".json"));
        assert_eq!(fallback.len(), "dungeon-learning-save-YYYY-MM-DD.json".len());
    }

    #[test]
    fn persist_scheduler_debounce_vs_immediate_timing() {
        let mut sched = PersistScheduler::new();
        let t0 = Instant::now();

        assert!(!sched.has_pending());
        assert!(!sched.should_flush(t0));
        assert_eq!(sched.next_flush_delay(t0), None);

        // Ketikan pertama: tunda 400 ms.
        sched.mark_debounced(t0);
        assert!(sched.has_pending());
        assert!(!sched.should_flush(t0));
        assert_eq!(
            sched.next_flush_delay(t0),
            Some(Duration::from_millis(400))
        );

        let t_200 = t0 + Duration::from_millis(200);
        assert!(!sched.should_flush(t_200));
        assert_eq!(
            sched.next_flush_delay(t_200),
            Some(Duration::from_millis(200))
        );

        // Ketikan kedua di +200 ms menggeser batas debounce ke +600 ms.
        sched.mark_debounced(t_200);
        let t_400 = t0 + Duration::from_millis(400);
        assert!(!sched.should_flush(t_400));
        assert_eq!(
            sched.next_flush_delay(t_400),
            Some(Duration::from_millis(200))
        );

        let t_600 = t0 + Duration::from_millis(600);
        assert!(sched.should_flush(t_600));
        assert_eq!(sched.next_flush_delay(t_600), Some(Duration::ZERO));

        // Flush membersihkan status tertunda.
        sched.mark_flushed();
        assert!(!sched.has_pending());
        assert!(!sched.should_flush(t_600));
        assert_eq!(sched.next_flush_delay(t_600), None);

        // Immediate langsung siap flush tanpa menunggu 400 ms.
        sched.mark_debounced(t_600);
        assert!(!sched.should_flush(t_600));
        sched.mark_immediate();
        assert!(sched.has_pending());
        assert!(sched.should_flush(t_600));
        assert_eq!(sched.next_flush_delay(t_600), Some(Duration::ZERO));

        // Debounce setelah Immediate tidak boleh menurunkan prioritas Immediate.
        sched.mark_debounced(t_600);
        assert!(sched.should_flush(t_600));
        assert_eq!(sched.next_flush_delay(t_600), Some(Duration::ZERO));

        // Klasifikasi aksi teks vs aksi segera.
        sched.mark_flushed();
        sched.schedule_for_action(
            &Action::SetEvidenceNote {
                topic_id: "topic-21".to_string(),
                note: "draft".to_string(),
            },
            t_600,
        );
        assert!(!sched.should_flush(t_600));
        assert_eq!(
            sched.next_flush_delay(t_600),
            Some(Duration::from_millis(400))
        );

        sched.schedule_for_action(&Action::ToggleSound, t_600);
        assert!(sched.should_flush(t_600));
    }

    #[test]
    fn persist_scheduler_debounces_slider_actions() {
        let slider_actions = [
            Action::SetSfxVolume { volume: 0.75 },
            Action::SetMusicVolume { volume: 0.35 },
            Action::SetIntervalScale { scale: 1.4 },
        ];
        let t0 = Instant::now();
        for action in &slider_actions {
            assert!(
                PersistScheduler::is_debounced_action(action),
                "slider action must be debounced: {action:?}"
            );
            let mut sched = PersistScheduler::new();
            sched.schedule_for_action(action, t0);
            assert!(sched.has_pending());
            assert!(
                !sched.should_flush(t0),
                "slider action should not flush synchronously on drag frame: {action:?}"
            );
            assert_eq!(sched.next_flush_delay(t0), Some(DEFAULT_DEBOUNCE_DURATION));
            assert!(sched.should_flush(t0 + DEFAULT_DEBOUNCE_DURATION));
        }
    }

    #[test]
    fn roundtrip_v32_51_field_save_preserves_all_fields_including_dlc_and_settings() {
        let dir = TempTestDir::new("v32_51_field");
        let storage = dir.storage();

        let mut s = sample_state("Arsitek GenAI", 2400, true);
        s.completed_rooms.push("topic-29".to_string());
        s.defeated_bosses.push("boss-3".to_string());
        s.defeated_bosses.push("boss-7".to_string());
        s.spells_unlocked.push("s29".to_string());
        s.relics.push("relic-boss-7".to_string());
        s.badges.push("badge-f7".to_string());
        s.active_floor_id = 7;
        s.active_node_by_floor.insert(7, "boss-7".to_string());
        s.boss_progress.insert(
            7,
            BossProgressState {
                cleared_phases: vec![1, 2, 3, 4, 5],
                potions: 2,
                last_variant_by_phase: BTreeMap::from([(1, 1), (5, 0)]),
                perks_applied: Some(true),
            },
        );
        s.summaries.insert(
            "d29c1".to_string(),
            "Attention memberi bobot relevansi antar token dalam konteks.".to_string(),
        );
        s.review_daily_xp = ReviewDailyXp {
            date: "2026-12-18".to_string(),
            xp: 18,
            cards_reviewed: 6,
            potion_progress: 6,
        };
        s.review_memory_potions = 3;
        s.daily_quests = DailyQuestsState {
            date: "2026-12-18".to_string(),
            chunk_done: true,
            review_count: 5,
            battle_done: true,
            claimed_ids: vec![
                DailyQuestId::Chunk,
                DailyQuestId::Review,
                DailyQuestId::Battle,
            ],
        };
        s.streak_shield = StreakShieldState {
            last_used_week: Some("2026-12-14".to_string()),
        };
        s.pomodoro = PomodoroState {
            status: PomodoroStatus::Paused,
            mode: PomodoroMode::Focus,
            topic_id: "topic-29".to_string(),
            target_minutes: 30,
            started_at: None,
            elapsed_seconds: 420,
        };
        s.performance_mode = PerformanceMode::High;
        s.reading_font = ReadingFontMode::Pixel;
        s.crt_scanlines = true;
        s.unlocked_dlc_preview = true;
        s.learning_mode = LearningMode::Beginner;

        // 1. Round-trip penyimpanan lokal atomik.
        storage
            .save_atomic_with_timestamp(&s, "2026-12-18T14:00:00.000Z")
            .expect("save_atomic 51-field harus berhasil");
        assert_eq!(storage.load(), LoadOutcome::Loaded(s.clone()));

        // 2. Round-trip ekspor -> impor pengguna (51 field termasuk learningMode).
        let exported = export_for_user_at(&s, "2026-12-18T14:00:00.000Z")
            .expect("export_for_user 51-field harus berhasil");
        let mut parsed_json: serde_json::Value =
            serde_json::from_str(&exported).expect("JSON ekspor harus valid");
        let state_obj = parsed_json["state"]
            .as_object()
            .expect("field state harus berupa objek JSON");
        assert_eq!(
            state_obj.len(),
            51,
            "skema save v3.2 wajib tepat 51 field persisten (50 field v2.1.0 + learningMode)"
        );
        assert_eq!(
            state_obj.get("learningMode"),
            Some(&serde_json::json!("beginner")),
            "field learningMode wajib terekspor dalam camelCase"
        );

        let (reimported, preview) =
            prepare_import(&exported).expect("prepare_import 51-field harus berhasil");
        assert_eq!(reimported, s);
        assert_eq!(reimported.learning_mode, LearningMode::Beginner);
        assert_eq!(preview.completed_rooms, 3);
        assert_eq!(preview.defeated_bosses, 3);

        // 3. Save lama 50-field (tanpa learningMode) tetap terimpor mulus dengan bawaan Standard.
        let legacy_state = parsed_json["state"]
            .as_object_mut()
            .expect("field state harus berupa objek JSON");
        assert!(legacy_state.remove("learningMode").is_some());
        assert_eq!(legacy_state.len(), 50);
        let legacy_50_json =
            serde_json::to_string_pretty(&parsed_json).expect("serialisasi 50-field harus valid");
        let (legacy_imported, _) =
            prepare_import(&legacy_50_json).expect("prepare_import 50-field lama harus berhasil");
        assert_eq!(legacy_imported.learning_mode, LearningMode::Standard);
        assert_eq!(legacy_imported.player_name, s.player_name);
        assert_eq!(legacy_imported.xp, s.xp);
    }
}
