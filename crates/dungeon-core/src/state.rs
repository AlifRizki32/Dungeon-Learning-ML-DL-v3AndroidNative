//! Game state — paritas penuh `useGameStore.ts` v2.1.0 + `learningMode` v3.2 (51 field persisten + migrasi).
//!
//! Hanya state yang dipersist (51 field, `version: 3`, kunci `dungeon-ml-dl:v1`);
//! state UI transien (`currentView`, `selectedTopicId`, `levelUpModal`, dll.)
//! tinggal di `dungeon-app`, bukan di sini. ZERO field/kode AI Mentor.
//!
//! Migrasi memakai parsing lenient per-field: field yang tipenya tidak cocok
//! jatuh ke bawaan; save v1/v2/v3.0/v3.1 tetap terbaca mulus lewat
//! `#[serde(default)]` maupun `import_save_json`.

use crate::camp::{
    is_forbidden_key, is_valid_badge_id, is_valid_boss_floor_id, is_valid_boss_id,
    is_valid_date_key, is_valid_floor_node_id, is_valid_relic_id, is_valid_spell_id,
    is_valid_topic_id, is_valid_tower_step_id, normalize_study_topic_id,
    validate_and_parse_save_json, StudySession, StudySessionSource, MAX_STUDY_SESSIONS,
};
use crate::lesson_engine::{clamp_interval_scale, LessonChunkProgress, ReviewQueueEntry};
use crate::spellbook::{
    get_initial_boss_potions, get_topic_content, get_tower_relic_id, normalize_avatar_id,
    QuestionStat, SPELLBOOK_FLOORS,
};
use dungeon_data::content::floor6_content;
use dungeon_data::roadmap::normalize_tower_quest_id;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Versi state saat ini (v3).
pub const CURRENT_VERSION: i64 = 3;
/// Kunci penyimpanan v2/v3 (dipertahankan agar save lama tetap terbaca).
pub const STORAGE_KEY: &str = "dungeon-ml-dl:v1";

/// Progres pertarungan boss satu lantai (Lantai 1–5 inti & Lantai 7 DLC).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BossProgressState {
    pub cleared_phases: Vec<u32>,
    pub potions: u32,
    pub last_variant_by_phase: BTreeMap<u32, u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub perks_applied: Option<bool>,
}

impl Default for BossProgressState {
    fn default() -> Self {
        Self {
            cleared_phases: Vec::new(),
            potions: 2,
            last_variant_by_phase: BTreeMap::new(),
            perks_applied: None,
        }
    }
}

/// XP Dojo yang sudah didapat hari ini.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DojoDailyXp {
    pub date: String,
    pub xp: i64,
}

/// Pengaturan review.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub interval_scale: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            interval_scale: 1.0,
        }
    }
}

/// Progres gamifikasi Ulasan Harian (`reviewDailyXP`, v2.1.0).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReviewDailyXp {
    pub date: String,
    pub xp: i64,
    pub cards_reviewed: u32,
    pub potion_progress: u32,
}

/// ID salah satu dari 3 Daily Micro-Quests v2.1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DailyQuestId {
    Chunk,
    Review,
    Battle,
}

/// Status harian 3 Daily Micro-Quests (`dailyQuests`, v2.1.0).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DailyQuestsState {
    pub date: String,
    pub chunk_done: bool,
    pub review_count: u32,
    pub battle_done: bool,
    pub claimed_ids: Vec<DailyQuestId>,
}

/// Status Perisai Streak Mingguan (`streakShield`, v2.1.0).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct StreakShieldState {
    pub last_used_week: Option<String>,
}

/// Status timer Pomodoro (`pomodoro.status`, v2.1.0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PomodoroStatus {
    #[default]
    Idle,
    Running,
    Paused,
}

/// Mode timer Pomodoro (`pomodoro.mode`, v2.1.0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PomodoroMode {
    #[default]
    Focus,
    Break,
}

/// State persisten timer Pomodoro (`pomodoro`, v2.1.0).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PomodoroState {
    pub status: PomodoroStatus,
    pub mode: PomodoroMode,
    pub topic_id: String,
    pub target_minutes: u32,
    pub started_at: Option<i64>,
    pub elapsed_seconds: u32,
}

impl Default for PomodoroState {
    fn default() -> Self {
        Self {
            status: PomodoroStatus::Idle,
            mode: PomodoroMode::Focus,
            topic_id: "topic-1".to_string(),
            target_minutes: 25,
            started_at: None,
            elapsed_seconds: 0,
        }
    }
}

/// Mode performa visual (`performanceMode`, v2.1.0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PerformanceMode {
    #[default]
    Auto,
    Low,
    High,
}

/// Mode font bacaan (`readingFont`, v2.1.0).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReadingFontMode {
    #[default]
    Comfortable,
    Pixel,
}

/// Mode kedalaman materi belajar (`learningMode`, v3.2).
/// Bawaan: `Standard` (seimbang); dapat diganti 1-ketuk kapan saja ke
/// `Beginner` (ramah pemula dari nol) atau `Expert` (ringkas refresher cepat).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LearningMode {
    Beginner,
    #[default]
    Standard,
    Expert,
}

impl LearningMode {
    /// Seluruh mode belajar dalam urutan tampilan baku di UI.
    pub const ALL: [LearningMode; 3] = [
        LearningMode::Beginner,
        LearningMode::Standard,
        LearningMode::Expert,
    ];

    /// Label singkat berbahasa Indonesia untuk chip/pill mode belajar.
    pub fn label_id(self) -> &'static str {
        match self {
            LearningMode::Beginner => "Pemula",
            LearningMode::Standard => "Standar",
            LearningMode::Expert => "Ringkas",
        }
    }

    /// Label lengkap berbahasa Indonesia untuk pilihan pengaturan & layar judul.
    pub fn full_label_id(self) -> &'static str {
        match self {
            LearningMode::Beginner => "Pemula (Dari Nol)",
            LearningMode::Standard => "Standar (Seimbang)",
            LearningMode::Expert => "Ringkas (Expert)",
        }
    }
}

/// Seluruh state persisten game (50 field v2.1.0 + `learningMode` v3.2 = 51 field, tanpa AI Mentor).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GameState {
    pub version: i64,
    pub has_started: bool,
    pub player_name: String,
    pub avatar_id: String,
    pub xp: i64,
    pub streak: i64,
    pub last_active_date: Option<String>,
    pub completed_rooms: Vec<String>,
    pub defeated_bosses: Vec<String>,
    pub completed_tower_quests: Vec<String>,
    pub tower_steps: BTreeMap<String, BTreeMap<String, bool>>,
    pub tower_completed: Vec<String>,
    pub reflections: BTreeMap<String, String>,
    pub specialization: Option<String>,
    pub certificate_issued_at: Option<String>,
    pub relics: Vec<String>,
    pub badges: Vec<String>,
    pub quiz_best_scores: BTreeMap<String, i64>,
    pub best_score_by_topic: BTreeMap<String, i64>,
    pub quiz_bonus_claimed_rooms: Vec<String>,
    pub echo_bonus_claimed_rooms: Vec<String>,
    pub spells_unlocked: Vec<String>,
    pub question_stats: BTreeMap<String, QuestionStat>,
    pub boss_progress: BTreeMap<u32, BossProgressState>,
    /// `dojoDailyXP` — rename eksplisit agar cocok dengan format save v2.
    #[serde(rename = "dojoDailyXP")]
    pub dojo_daily_xp: DojoDailyXp,
    pub evidence_notes: BTreeMap<String, String>,
    pub study_sessions: Vec<StudySession>,
    pub weekly_target_hours: f64,
    pub claimed_weekly_bonus_weeks: Vec<String>,
    pub active_floor_id: u32,
    pub active_node_by_floor: BTreeMap<u32, String>,
    pub sound_enabled: bool,
    pub sfx_volume: f64,
    pub music_enabled: bool,
    pub music_volume: f64,
    pub reduce_motion: bool,
    pub lesson_progress: BTreeMap<String, LessonChunkProgress>,
    pub summaries: BTreeMap<String, String>,
    pub task_done: BTreeMap<String, bool>,
    pub review_queue: BTreeMap<String, ReviewQueueEntry>,
    pub settings: Settings,
    // --- 9 field baru v2.1.0 (total 50 field) ---
    /// `reviewDailyXP` — rename eksplisit agar cocok dengan format save v2.1.0.
    #[serde(rename = "reviewDailyXP")]
    pub review_daily_xp: ReviewDailyXp,
    pub review_memory_potions: u32,
    pub daily_quests: DailyQuestsState,
    pub streak_shield: StreakShieldState,
    pub pomodoro: PomodoroState,
    pub performance_mode: PerformanceMode,
    pub reading_font: ReadingFontMode,
    pub crt_scanlines: bool,
    pub unlocked_dlc_preview: bool,
    // --- Field aditif v3.2 (total 51 field) ---
    #[serde(default)]
    pub learning_mode: LearningMode,
}

impl Default for GameState {
    fn default() -> Self {
        Self {
            version: CURRENT_VERSION,
            has_started: false,
            player_name: "Petualang Tensor".to_string(),
            avatar_id: "alchemist".to_string(),
            xp: 0,
            streak: 0,
            last_active_date: None,
            completed_rooms: Vec::new(),
            defeated_bosses: Vec::new(),
            completed_tower_quests: Vec::new(),
            tower_steps: BTreeMap::new(),
            tower_completed: Vec::new(),
            reflections: BTreeMap::new(),
            specialization: None,
            certificate_issued_at: None,
            relics: Vec::new(),
            badges: Vec::new(),
            quiz_best_scores: BTreeMap::new(),
            best_score_by_topic: BTreeMap::new(),
            quiz_bonus_claimed_rooms: Vec::new(),
            echo_bonus_claimed_rooms: Vec::new(),
            spells_unlocked: Vec::new(),
            question_stats: BTreeMap::new(),
            boss_progress: create_initial_boss_progress_map(),
            dojo_daily_xp: DojoDailyXp::default(),
            evidence_notes: BTreeMap::new(),
            study_sessions: Vec::new(),
            weekly_target_hours: 9.0,
            claimed_weekly_bonus_weeks: Vec::new(),
            active_floor_id: 1,
            active_node_by_floor: [
                (1, "topic-1".to_string()),
                (2, "topic-7".to_string()),
                (3, "topic-12".to_string()),
                (4, "topic-18".to_string()),
                (5, "topic-21".to_string()),
                (7, "topic-29".to_string()),
            ]
            .into_iter()
            .collect(),
            sound_enabled: false,
            sfx_volume: 0.75,
            music_enabled: false,
            music_volume: 0.35,
            reduce_motion: false,
            lesson_progress: BTreeMap::new(),
            summaries: BTreeMap::new(),
            task_done: BTreeMap::new(),
            review_queue: BTreeMap::new(),
            settings: Settings::default(),
            review_daily_xp: ReviewDailyXp::default(),
            review_memory_potions: 0,
            daily_quests: DailyQuestsState::default(),
            streak_shield: StreakShieldState::default(),
            pomodoro: PomodoroState::default(),
            performance_mode: PerformanceMode::Auto,
            reading_font: ReadingFontMode::Comfortable,
            crt_scanlines: false,
            unlocked_dlc_preview: false,
            learning_mode: LearningMode::Standard,
        }
    }
}

/// Progres boss bawaan untuk satu lantai (F1/2/4 = 2 ramuan, F3/5/7 = 3 ramuan).
pub fn create_default_boss_progress_for_floor(floor_id: u32) -> BossProgressState {
    BossProgressState {
        cleared_phases: Vec::new(),
        potions: get_initial_boss_potions(floor_id),
        last_variant_by_phase: BTreeMap::new(),
        perks_applied: None,
    }
}

/// Peta progres boss bawaan untuk semua 6 lantai boss (Lantai 1–5 + Lantai 7 DLC).
pub fn create_initial_boss_progress_map() -> BTreeMap<u32, BossProgressState> {
    SPELLBOOK_FLOORS
        .into_iter()
        .map(|f| (f, create_default_boss_progress_for_floor(f)))
        .collect()
}

// ============================================================================
// HELPER PARSING LENIENT
// ============================================================================

fn as_finite_f64(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

fn as_i64(v: &Value) -> Option<i64> {
    as_finite_f64(v).map(|x| x.floor() as i64)
}

fn get_string(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::to_string)
}

fn get_bool(map: &Map<String, Value>, key: &str) -> Option<bool> {
    map.get(key).and_then(Value::as_bool)
}

fn get_i64(map: &Map<String, Value>, key: &str) -> Option<i64> {
    map.get(key).and_then(as_i64)
}

fn get_f64(map: &Map<String, Value>, key: &str) -> Option<f64> {
    map.get(key).and_then(as_finite_f64)
}

fn get_string_vec(map: &Map<String, Value>, key: &str) -> Vec<String> {
    match map.get(key).and_then(Value::as_array) {
        Some(arr) => arr
            .iter()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect(),
        None => Vec::new(),
    }
}

fn get_string_map(map: &Map<String, Value>, key: &str) -> BTreeMap<String, String> {
    match map.get(key).and_then(Value::as_object) {
        Some(obj) => obj
            .iter()
            .filter(|(k, _)| !is_forbidden_key(k))
            .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
            .collect(),
        None => BTreeMap::new(),
    }
}

fn truncate_chars(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn round2_clamp01(v: f64) -> f64 {
    ((v * 100.0).round() / 100.0).clamp(0.0, 1.0)
}

fn dedup_filtered(items: Vec<String>, pred: impl Fn(&str) -> bool) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let t = item.trim();
        if pred(t) && seen.insert(t.to_string()) {
            out.push(t.to_string());
        }
    }
    out
}

// ============================================================================
// NORMALISASI SATU PROGRES BOSS
// ============================================================================

fn normalize_single_boss_progress(raw: Option<&Value>, floor_id: u32) -> BossProgressState {
    let default_potions = get_initial_boss_potions(floor_id);
    let Some(obj) = raw.and_then(Value::as_object) else {
        return create_default_boss_progress_for_floor(floor_id);
    };
    let mut cleared_phases: Vec<u32> = obj
        .get("clearedPhases")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(as_i64)
                .filter(|n| (1..=20).contains(n))
                .map(|n| n as u32)
                .collect()
        })
        .unwrap_or_default();
    cleared_phases.sort_unstable();
    cleared_phases.dedup();

    let potions: u32 = obj
        .get("potions")
        .and_then(as_i64)
        .map(|n| n.clamp(0, 20) as u32)
        .unwrap_or(default_potions);

    let mut last_variant_by_phase: BTreeMap<u32, u8> = BTreeMap::new();
    if let Some(variants) = obj.get("lastVariantByPhase").and_then(Value::as_object) {
        for (k, v) in variants {
            if is_forbidden_key(k) {
                continue;
            }
            if let (Ok(phase), Some(idx)) = (k.parse::<u32>(), as_i64(v)) {
                if (1..=20).contains(&phase) && (idx == 0 || idx == 1) {
                    last_variant_by_phase.insert(phase, idx as u8);
                }
            }
        }
    }
    let perks_applied = obj.get("perksApplied").and_then(Value::as_bool);

    BossProgressState {
        cleared_phases,
        potions,
        last_variant_by_phase,
        perks_applied,
    }
}

// ============================================================================
// MIGRASI v1/v2/v3.0 -> v3 (v2.1.0 PARITY — 50 FIELD)
// ============================================================================

/// Migrasi tanpa kehilangan data dari state v1/v2/v3.0 ke skema penuh 50 field v2.1.0:
/// - Menurunkan mantra `s1..s34` dari ruangan yang sudah selesai (`topic-1..34`).
/// - `bossProgress` datar v2 → dipindah ke Lantai 1 + bawaan Lantai 2–5 & 7 DLC.
/// - Normalisasi `master-1..7` & `tower-1..7` → `m1..m7`; quest selesai mendapat
///   semua langkah dicentang + reliknya.
/// - Normalisasi alias avatar (`tensor-mage`→`alchemist`, dll.).
/// - Normalisasi seluruh 9 field baru v2.1.0 (`reviewDailyXP`, `reviewMemoryPotions`,
///   `dailyQuests`, `streakShield`, `pomodoro`, `performanceMode`, `readingFont`,
///   `crtScanlines`, `unlockedDlcPreview`).
pub fn migrate_state_to_v3(raw_state: &Map<String, Value>) -> GameState {
    let mut state = GameState::default();

    // --- Field dasar ---
    if let Some(b) = get_bool(raw_state, "hasStarted") {
        state.has_started = b;
    }
    if let Some(s) = get_string(raw_state, "playerName") {
        let trimmed = truncate_chars(s.trim(), 28);
        state.player_name = if trimmed.is_empty() {
            "Petualang Tensor".to_string()
        } else {
            trimmed
        };
    }
    if let Some(s) = get_string(raw_state, "avatarId") {
        state.avatar_id = normalize_avatar_id(&s).to_string();
    }
    if let Some(x) = get_i64(raw_state, "xp") {
        state.xp = x.clamp(0, 10_000_000);
    }
    if let Some(x) = get_i64(raw_state, "streak") {
        state.streak = x.clamp(0, 100_000);
    }
    match raw_state.get("lastActiveDate") {
        Some(Value::Null) => state.last_active_date = None,
        Some(Value::String(s)) if is_valid_date_key(s) => {
            state.last_active_date = Some(s.trim().to_string());
        }
        _ => {}
    }

    state.defeated_bosses =
        dedup_filtered(get_string_vec(raw_state, "defeatedBosses"), is_valid_boss_id);
    state.badges = dedup_filtered(get_string_vec(raw_state, "badges"), is_valid_badge_id);
    state.quiz_bonus_claimed_rooms = dedup_filtered(
        get_string_vec(raw_state, "quizBonusClaimedRooms"),
        is_valid_topic_id,
    );
    state.echo_bonus_claimed_rooms = dedup_filtered(
        get_string_vec(raw_state, "echoBonusClaimedRooms"),
        is_valid_topic_id,
    );

    if let Some(obj) = raw_state.get("dojoDailyXP").and_then(Value::as_object) {
        let date = obj
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|d| d.is_empty() || is_valid_date_key(d))
            .unwrap_or("")
            .to_string();
        let xp = obj
            .get("xp")
            .and_then(as_i64)
            .map(|x| x.clamp(0, 1000))
            .unwrap_or(0);
        state.dojo_daily_xp = DojoDailyXp { date, xp };
    }

    // --- studySessions (maks 2000, dedup id <= 100, topic valid, durasi 1..=1440, note <= 500) ---
    if let Some(arr) = raw_state.get("studySessions").and_then(Value::as_array) {
        let mut seen_ids: BTreeSet<String> = BTreeSet::new();
        let mut sessions: Vec<StudySession> = Vec::new();
        for v in arr {
            if sessions.len() >= MAX_STUDY_SESSIONS {
                break;
            }
            let Some(o) = v.as_object() else {
                continue;
            };
            let Some(raw_id) = o.get("id").and_then(Value::as_str) else {
                continue;
            };
            let id = truncate_chars(raw_id.trim(), 100);
            if id.is_empty() || !seen_ids.insert(id.clone()) {
                continue;
            }
            let Some(raw_topic) = o.get("topicId").and_then(Value::as_str) else {
                continue;
            };
            let Some(topic_id) = normalize_study_topic_id(raw_topic) else {
                continue;
            };
            let Some(raw_dur) = o.get("durationMinutes").and_then(as_finite_f64) else {
                continue;
            };
            if raw_dur <= 0.0 {
                continue;
            }
            let Some(raw_date) = o.get("date").and_then(Value::as_str) else {
                continue;
            };
            if !is_valid_date_key(raw_date) {
                continue;
            }
            let note = o
                .get("note")
                .and_then(Value::as_str)
                .map(|s| truncate_chars(s.trim(), 500))
                .filter(|s| !s.is_empty());
            let source = match o.get("source").and_then(Value::as_str) {
                Some("pomodoro") => StudySessionSource::Pomodoro,
                _ => StudySessionSource::Manual,
            };
            let created_at = o.get("createdAt").and_then(as_i64).unwrap_or(0);
            sessions.push(StudySession {
                id,
                topic_id,
                duration_minutes: raw_dur.clamp(1.0, 1440.0),
                date: raw_date.trim().to_string(),
                note,
                source,
                created_at,
            });
        }
        state.study_sessions = sessions;
    }

    if let Some(h) = get_f64(raw_state, "weeklyTargetHours") {
        if h >= 1.0 {
            state.weekly_target_hours = ((h * 10.0).round() / 10.0).clamp(1.0, 60.0);
        }
    }
    state.claimed_weekly_bonus_weeks = dedup_filtered(
        get_string_vec(raw_state, "claimedWeeklyBonusWeeks"),
        is_valid_date_key,
    );
    if let Some(b) = get_bool(raw_state, "soundEnabled") {
        state.sound_enabled = b;
    }
    if let Some(b) = get_bool(raw_state, "reduceMotion") {
        state.reduce_motion = b;
    }

    // --- completedRooms + mantra turunan (s1..s34, termasuk Lantai 7 DLC) ---
    let completed_rooms = dedup_filtered(
        get_string_vec(raw_state, "completedRooms"),
        is_valid_topic_id,
    );
    state.completed_rooms = completed_rooms.clone();
    let mut derived_spells: Vec<String> = dedup_filtered(
        get_string_vec(raw_state, "spellsUnlocked"),
        is_valid_spell_id,
    );
    for room_id in &completed_rooms {
        if let Some(content) = get_topic_content(room_id) {
            let spell_id = content.topic.spell.id.clone();
            if !derived_spells.contains(&spell_id) {
                derived_spells.push(spell_id);
            }
        }
    }
    state.spells_unlocked = derived_spells;

    // --- Skor terbaik: bestScoreByTopic menang atas quizBestScores ---
    let prev_best_scores: BTreeMap<String, i64> = {
        let source = raw_state
            .get("bestScoreByTopic")
            .and_then(Value::as_object)
            .or_else(|| raw_state.get("quizBestScores").and_then(Value::as_object));
        match source {
            Some(obj) => obj
                .iter()
                .filter(|(k, _)| !is_forbidden_key(k) && is_valid_topic_id(k))
                .filter_map(|(k, v)| as_i64(v).filter(|n| (0..=100).contains(n)).map(|n| (k.clone(), n)))
                .collect(),
            None => BTreeMap::new(),
        }
    };
    state.quiz_best_scores = prev_best_scores.clone();
    state.best_score_by_topic = prev_best_scores;

    // --- bossProgress: datar v2 vs berkunci lantai v3 ({1,2,3,4,5,7}) ---
    let raw_boss = raw_state.get("bossProgress");
    let boss_map: BTreeMap<u32, BossProgressState> = match raw_boss.and_then(Value::as_object) {
        Some(obj) if obj.contains_key("clearedPhases") || obj.contains_key("potions") => {
            SPELLBOOK_FLOORS
                .into_iter()
                .map(|f| {
                    let entry = if f == 1 {
                        normalize_single_boss_progress(raw_boss, 1)
                    } else {
                        create_default_boss_progress_for_floor(f)
                    };
                    (f, entry)
                })
                .collect()
        }
        Some(obj) => SPELLBOOK_FLOORS
            .into_iter()
            .map(|f| {
                let key = f.to_string();
                let entry = normalize_single_boss_progress(obj.get(&key), f);
                (f, entry)
            })
            .collect(),
        None => create_initial_boss_progress_map(),
    };
    state.boss_progress = boss_map;

    // --- evidenceNotes (<= 300 karakter, mirror 'N' <-> 'topic-N' untuk 1..=34) ---
    let raw_evidence = get_string_map(raw_state, "evidenceNotes");
    let mut clean_evidence: BTreeMap<String, String> = BTreeMap::new();
    for (k, v) in &raw_evidence {
        let clipped = truncate_chars(v, 300);
        if let Some(canonical_q) = normalize_tower_quest_id(k) {
            clean_evidence.insert(canonical_q.to_string(), clipped);
        } else {
            clean_evidence.insert(k.clone(), clipped.clone());
            if let Some(num_str) = k.strip_prefix("topic-") {
                if !num_str.is_empty()
                    && num_str.bytes().all(|b| b.is_ascii_digit())
                    && num_str.parse::<u32>().is_ok_and(|n| (1..=34).contains(&n))
                    && !raw_evidence.contains_key(num_str)
                {
                    clean_evidence
                        .entry(num_str.to_string())
                        .or_insert(clipped);
                }
            } else if !k.is_empty()
                && k.bytes().all(|b| b.is_ascii_digit())
                && k.parse::<u32>().is_ok_and(|n| (1..=34).contains(&n))
            {
                let mirror = format!("topic-{k}");
                if !raw_evidence.contains_key(&mirror) {
                    clean_evidence.entry(mirror).or_insert(clipped);
                }
            }
        }
    }
    state.evidence_notes = clean_evidence;

    // --- towerSteps (normalisasi master-1..7 / tower-1..7 -> m1..m7, step /^m[1-7]s\d+$/, hanya true) ---
    let mut tower_steps: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    if let Some(obj) = raw_state.get("towerSteps").and_then(Value::as_object) {
        for (q_id, step_obj) in obj {
            if is_forbidden_key(q_id) {
                continue;
            }
            let Some(canonical_q) = normalize_tower_quest_id(q_id) else {
                continue;
            };
            if let Some(inner) = step_obj.as_object() {
                let entry = tower_steps.entry(canonical_q.to_string()).or_default();
                for (s_id, val) in inner {
                    if !is_forbidden_key(s_id)
                        && is_valid_tower_step_id(s_id)
                        && val.as_bool() == Some(true)
                    {
                        entry.insert(s_id.clone(), true);
                    }
                }
            }
        }
    }

    // --- towerCompleted / completedTowerQuests (normalisasi master-1..7 & tower-1..7 -> m1..m7) ---
    let mut tower_set: Vec<String> = Vec::new();
    let mut push_tower = |items: &[String]| {
        for item in items {
            if let Some(canonical) = normalize_tower_quest_id(item) {
                let q_id = canonical.to_string();
                if floor6_content().quests.iter().any(|q| q.id == q_id)
                    && !tower_set.contains(&q_id)
                {
                    tower_set.push(q_id);
                }
            }
        }
    };
    push_tower(&get_string_vec(raw_state, "towerCompleted"));
    push_tower(&get_string_vec(raw_state, "completedTowerQuests"));

    // --- Relik: allowlist yang sudah ada + relik quest Menara yang selesai ---
    let mut relics = dedup_filtered(get_string_vec(raw_state, "relics"), is_valid_relic_id);
    for q_id in &tower_set {
        if let Some(quest) = floor6_content().quests.iter().find(|q| &q.id == q_id) {
            let entry = tower_steps.entry(q_id.clone()).or_default();
            for s in &quest.steps {
                entry.insert(s.id.clone(), true);
            }
            let relic_id = get_tower_relic_id(&quest.id);
            if !relics.contains(&relic_id) {
                relics.push(relic_id);
            }
        }
    }
    state.relics = relics;
    state.completed_tower_quests = tower_set.clone();
    state.tower_completed = tower_set;
    state.tower_steps = tower_steps;

    // --- reflections (<= 500 karakter) ---
    state.reflections = get_string_map(raw_state, "reflections")
        .into_iter()
        .map(|(k, v)| (k, truncate_chars(&v, 500)))
        .collect();

    // --- specialization (<= 120) / certificateIssuedAt (<= 64) ---
    state.specialization = get_string(raw_state, "specialization")
        .map(|s| truncate_chars(s.trim(), 120))
        .filter(|s| !s.is_empty());
    state.certificate_issued_at = get_string(raw_state, "certificateIssuedAt")
        .map(|s| truncate_chars(s.trim(), 64))
        .filter(|s| !s.is_empty());

    // --- questionStats (entri valid saja) ---
    if let Some(obj) = raw_state.get("questionStats").and_then(Value::as_object) {
        let mut stats: BTreeMap<String, QuestionStat> = BTreeMap::new();
        for (k, v) in obj {
            if is_forbidden_key(k) {
                continue;
            }
            if let Ok(stat) = serde_json::from_value::<QuestionStat>(v.clone()) {
                stats.insert(k.clone(), stat);
            }
        }
        state.question_stats = stats;
    }

    // --- activeFloorId (1..=7) ---
    if let Some(n) = get_i64(raw_state, "activeFloorId") {
        if (1..=7).contains(&n) {
            state.active_floor_id = n as u32;
        }
    }

    // --- activeNodeByFloor (bawaan 1..5 & 7 + override valid) ---
    let mut nodes = state.active_node_by_floor.clone();
    if let Some(obj) = raw_state.get("activeNodeByFloor").and_then(Value::as_object) {
        for (f_key, node_val) in obj {
            if is_forbidden_key(f_key) {
                continue;
            }
            if let Ok(floor_num) = f_key.parse::<u32>() {
                if is_valid_boss_floor_id(floor_num) {
                    if let Some(node) = node_val.as_str() {
                        if is_valid_floor_node_id(floor_num, node) {
                            nodes.insert(floor_num, node.to_string());
                        }
                    }
                }
            }
        }
    }
    state.active_node_by_floor = nodes;

    // --- lessonProgress ---
    if let Some(obj) = raw_state.get("lessonProgress").and_then(Value::as_object) {
        let mut progress: BTreeMap<String, LessonChunkProgress> = BTreeMap::new();
        for (c_id, val) in obj {
            if is_forbidden_key(c_id) {
                continue;
            }
            if let Some(o) = val.as_object() {
                let done = o.get("done").and_then(Value::as_bool).unwrap_or(false);
                let attempts = o
                    .get("attempts")
                    .and_then(as_finite_f64)
                    .filter(|n| *n >= 0.0)
                    .map(|n| n.floor() as u32)
                    .unwrap_or(0);
                let activities: Vec<String> = o
                    .get("attemptedActivities")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default();
                progress.insert(
                    c_id.clone(),
                    LessonChunkProgress {
                        done,
                        attempts,
                        attempted_activities: activities,
                    },
                );
            }
        }
        state.lesson_progress = progress;
    }

    // --- summaries (<= 400 karakter) ---
    state.summaries = get_string_map(raw_state, "summaries")
        .into_iter()
        .map(|(k, v)| (k, truncate_chars(&v, 400)))
        .collect();

    // --- taskDone (boolean saja) ---
    if let Some(obj) = raw_state.get("taskDone").and_then(Value::as_object) {
        state.task_done = obj
            .iter()
            .filter(|(k, _)| !is_forbidden_key(k))
            .filter_map(|(k, v)| v.as_bool().map(|b| (k.clone(), b)))
            .collect();
    }

    // --- reviewQueue (box 0-4, due YYYY-MM-DD) ---
    if let Some(obj) = raw_state.get("reviewQueue").and_then(Value::as_object) {
        let mut queue: BTreeMap<String, ReviewQueueEntry> = BTreeMap::new();
        for (item_id, val) in obj {
            if is_forbidden_key(item_id) {
                continue;
            }
            if let Some(o) = val.as_object() {
                let box_n = o.get("box").and_then(as_finite_f64);
                let due = o.get("due").and_then(Value::as_str);
                if let (Some(box_n), Some(due)) = (box_n, due) {
                    let due_t = due.trim();
                    if is_valid_date_key(due_t) {
                        queue.insert(
                            item_id.clone(),
                            ReviewQueueEntry {
                                box_: (box_n.floor() as i64).clamp(0, 4) as u8,
                                due: due_t.to_string(),
                            },
                        );
                    }
                }
            }
        }
        state.review_queue = queue;
    }

    // --- settings.intervalScale ---
    if let Some(obj) = raw_state.get("settings").and_then(Value::as_object) {
        let scale = obj
            .get("intervalScale")
            .and_then(as_finite_f64)
            .unwrap_or(1.0);
        state.settings.interval_scale = clamp_interval_scale(scale);
    }

    // --- musik & sfx ---
    if let Some(b) = get_bool(raw_state, "musicEnabled") {
        state.music_enabled = b;
    }
    if let Some(v) = get_f64(raw_state, "musicVolume") {
        state.music_volume = round2_clamp01(v);
    }
    if let Some(v) = get_f64(raw_state, "sfxVolume") {
        state.sfx_volume = round2_clamp01(v);
    }

    // --- 9 field baru v2.1.0 ---
    // 42. reviewDailyXP
    if let Some(obj) = raw_state.get("reviewDailyXP").and_then(Value::as_object) {
        let date = obj
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|d| d.is_empty() || is_valid_date_key(d))
            .unwrap_or("")
            .to_string();
        let xp = obj
            .get("xp")
            .and_then(as_i64)
            .map(|n| n.clamp(0, 500))
            .unwrap_or(0);
        let cards_reviewed = obj
            .get("cardsReviewed")
            .and_then(as_i64)
            .map(|n| n.clamp(0, 500) as u32)
            .unwrap_or(0);
        let potion_progress = obj
            .get("potionProgress")
            .and_then(as_i64)
            .map(|n| n.clamp(0, 9) as u32)
            .unwrap_or(0);
        state.review_daily_xp = ReviewDailyXp {
            date,
            xp,
            cards_reviewed,
            potion_progress,
        };
    }
    // 43. reviewMemoryPotions (0..=5)
    if let Some(v) = get_i64(raw_state, "reviewMemoryPotions") {
        state.review_memory_potions = v.clamp(0, 5) as u32;
    }
    // 44. dailyQuests
    if let Some(obj) = raw_state.get("dailyQuests").and_then(Value::as_object) {
        let date = obj
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|d| d.is_empty() || is_valid_date_key(d))
            .unwrap_or("")
            .to_string();
        let chunk_done = obj
            .get("chunkDone")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let review_count = obj
            .get("reviewCount")
            .and_then(as_i64)
            .map(|n| n.clamp(0, 500) as u32)
            .unwrap_or(0);
        let battle_done = obj
            .get("battleDone")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut claimed_ids: Vec<DailyQuestId> = Vec::new();
        if let Some(arr) = obj.get("claimedIds").and_then(Value::as_array) {
            for item in arr {
                let parsed_id = match item.as_str() {
                    Some("chunk") => Some(DailyQuestId::Chunk),
                    Some("review") => Some(DailyQuestId::Review),
                    Some("battle") => Some(DailyQuestId::Battle),
                    _ => None,
                };
                if let Some(qid) = parsed_id {
                    if !claimed_ids.contains(&qid) {
                        claimed_ids.push(qid);
                    }
                }
            }
        }
        state.daily_quests = DailyQuestsState {
            date,
            chunk_done,
            review_count,
            battle_done,
            claimed_ids,
        };
    }
    // 45. streakShield
    if let Some(obj) = raw_state.get("streakShield").and_then(Value::as_object) {
        let last_used_week = match obj.get("lastUsedWeek") {
            Some(Value::String(s)) if is_valid_date_key(s) => Some(s.trim().to_string()),
            _ => None,
        };
        state.streak_shield = StreakShieldState { last_used_week };
    }
    // 46. pomodoro
    if let Some(obj) = raw_state.get("pomodoro").and_then(Value::as_object) {
        let mode = match obj.get("mode").and_then(Value::as_str) {
            Some("break") => PomodoroMode::Break,
            _ => PomodoroMode::Focus,
        };
        let mut status = match obj.get("status").and_then(Value::as_str) {
            Some("running") => PomodoroStatus::Running,
            Some("paused") => PomodoroStatus::Paused,
            _ => PomodoroStatus::Idle,
        };
        let topic_id = obj
            .get("topicId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| is_valid_topic_id(t))
            .unwrap_or("topic-1")
            .to_string();
        let fallback_minutes = match mode {
            PomodoroMode::Break => 5,
            PomodoroMode::Focus => 25,
        };
        let target_minutes = obj
            .get("targetMinutes")
            .and_then(as_finite_f64)
            .filter(|n| *n > 0.0)
            .map(|n| (n.floor() as i64).clamp(5, 60) as u32)
            .unwrap_or(fallback_minutes);
        let started_at = if status == PomodoroStatus::Running {
            match obj.get("startedAt").and_then(as_i64).filter(|ts| *ts > 0) {
                Some(ts) => Some(ts),
                None => {
                    status = PomodoroStatus::Paused;
                    None
                }
            }
        } else {
            None
        };
        let elapsed_seconds = obj
            .get("elapsedSeconds")
            .and_then(as_i64)
            .map(|n| n.clamp(0, 10_800) as u32)
            .unwrap_or(0);
        state.pomodoro = PomodoroState {
            status,
            mode,
            topic_id,
            target_minutes,
            started_at,
            elapsed_seconds,
        };
    }
    // 47. performanceMode
    if let Some(s) = get_string(raw_state, "performanceMode") {
        state.performance_mode = match s.as_str() {
            "low" => PerformanceMode::Low,
            "high" => PerformanceMode::High,
            _ => PerformanceMode::Auto,
        };
    }
    // 48. readingFont
    if let Some(s) = get_string(raw_state, "readingFont") {
        state.reading_font = match s.as_str() {
            "pixel" => ReadingFontMode::Pixel,
            _ => ReadingFontMode::Comfortable,
        };
    }
    // 49. crtScanlines
    if let Some(b) = get_bool(raw_state, "crtScanlines") {
        state.crt_scanlines = b;
    }
    // 50. unlockedDlcPreview
    if let Some(b) = get_bool(raw_state, "unlockedDlcPreview") {
        state.unlocked_dlc_preview = b;
    }
    // 51. learningMode (v3.2: "beginner" | "standard" | "expert", default "standard")
    if let Some(s) = get_string(raw_state, "learningMode") {
        state.learning_mode = parse_learning_mode_lenient(&s);
    }

    state.version = CURRENT_VERSION;
    state
}

fn parse_learning_mode_lenient(raw: &str) -> LearningMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "beginner" => LearningMode::Beginner,
        "expert" => LearningMode::Expert,
        _ => LearningMode::Standard,
    }
}

/// Alias `migrate_state_to_v3` (kompatibilitas v2: `migrateV1ToV2State`).
pub fn migrate_v1_to_v2_state(raw_state: &Map<String, Value>) -> GameState {
    migrate_state_to_v3(raw_state)
}

// ============================================================================
// EXPORT / IMPORT SAVE JSON
// ============================================================================

/// Mengekspor state menjadi string JSON save v3.2:
/// `{ version: 3, exportedAt, state: {...51 field...} }`.
/// `exported_at` dipasok pemanggil (core tidak membaca jam sistem).
pub fn export_save_json(state: &GameState, exported_at: &str) -> String {
    let payload = serde_json::json!({
        "version": CURRENT_VERSION,
        "exportedAt": exported_at,
        "state": state,
    });
    serde_json::to_string_pretty(&payload).unwrap_or_default()
}

/// Mengimpor string JSON save: validasi (sanitasi per-field) lalu migrasi
/// ke skema v3.2 (51 field: 50 v2.1.0 + `learningMode`), dengan `hasStarted: true`.
/// `Err` berisi pesan galat berbahasa Indonesia; pemanggil tetap memakai state lama bila impor gagal.
pub fn import_save_json(raw_json: &str) -> Result<GameState, String> {
    let mut sanitized = validate_and_parse_save_json(raw_json)?;
    // Pertahankan field aditif v3.2 `learningMode` (validator v2.1.0 di camp.rs
    // menyalin 50 field klasik); nilai hilang/tak dikenal jatuh ke "standard".
    if let Ok(parsed) = serde_json::from_str::<Value>(raw_json) {
        if let Some(obj) = parsed.as_object() {
            let candidate = match obj.get("state") {
                Some(Value::Object(inner)) => inner,
                _ => obj,
            };
            if let Some(raw_mode) = candidate.get("learningMode").and_then(Value::as_str) {
                let canonical = match parse_learning_mode_lenient(raw_mode) {
                    LearningMode::Beginner => "beginner",
                    LearningMode::Standard => "standard",
                    LearningMode::Expert => "expert",
                };
                sanitized.insert(
                    "learningMode".to_string(),
                    Value::String(canonical.to_string()),
                );
            }
        }
    }
    let mut state = migrate_state_to_v3(&sanitized);
    state.has_started = true;
    state.version = CURRENT_VERSION;
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camp::StudySessionSource;
    use crate::lesson_engine::ReviewRating;

    fn str_vec(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn default_state_has_exact_51_persisted_fields_and_zero_ai_mentor() {
        let state = GameState::default();
        assert_eq!(state.learning_mode, LearningMode::Standard);
        let val = serde_json::to_value(&state).unwrap();
        let obj = val.as_object().unwrap();
        assert_eq!(
            obj.len(),
            51,
            "GameState harus memiliki tepat 51 field persisten (50 v2.1.0 + learningMode v3.2)"
        );

        // Pastikan seluruh 9 field v2.1.0 + learningMode v3.2 hadir dengan nama camelCase eksak.
        for key in [
            "reviewDailyXP",
            "reviewMemoryPotions",
            "dailyQuests",
            "streakShield",
            "pomodoro",
            "performanceMode",
            "readingFont",
            "crtScanlines",
            "unlockedDlcPreview",
            "learningMode",
        ] {
            assert!(obj.contains_key(key), "field wajib hilang: {key}");
        }
        assert_eq!(obj.get("learningMode").and_then(Value::as_str), Some("standard"));
        // Pastikan nol field AI Mentor.
        for key in obj.keys() {
            let lower = key.to_ascii_lowercase();
            assert!(!lower.contains("mentor"), "tidak boleh ada field AI Mentor: {key}");
            assert!(!lower.contains("gemini"), "tidak boleh ada field Gemini: {key}");
        }
        // Default bossProgress memuat 6 lantai boss (1–5 + 7 DLC) dan node aktif F7 -> topic-29.
        assert_eq!(state.boss_progress.len(), 6);
        assert_eq!(state.boss_progress[&7].potions, 3);
        assert_eq!(
            state.active_node_by_floor.get(&7).map(String::as_str),
            Some("topic-29")
        );
    }

    #[test]
    fn migrate_v2_flat_boss_progress_to_v3_with_dlc_floor7() {
        let raw = serde_json::json!({
            "version": 2,
            "completedRooms": ["topic-1", "topic-7", "topic-12", "topic-18", "topic-21", "topic-29"],
            "evidenceNotes": { "topic-21": "Repo GitHub dengan tag v1.0" },
            "bossProgress": {
                "clearedPhases": [1, 2, 3, 4, 5, 6],
                "potions": 1,
                "lastVariantByPhase": { "1": 0 }
            }
        });
        let migrated = migrate_state_to_v3(raw.as_object().unwrap());
        assert_eq!(migrated.version, 3);
        for s in ["s1", "s7", "s12", "s18", "s21", "s29"] {
            assert!(
                migrated.spells_unlocked.contains(&s.to_string()),
                "mantra {s} harus terbuka dari ruangan selesai"
            );
        }
        assert_eq!(
            migrated.evidence_notes.get("topic-21").map(String::as_str),
            Some("Repo GitHub dengan tag v1.0")
        );
        assert_eq!(
            migrated.evidence_notes.get("21").map(String::as_str),
            Some("Repo GitHub dengan tag v1.0")
        );
        assert_eq!(
            migrated.boss_progress[&1].cleared_phases,
            vec![1, 2, 3, 4, 5, 6]
        );
        assert_eq!(migrated.boss_progress[&1].potions, 1);
        assert_eq!(migrated.boss_progress[&2].potions, 2);
        assert_eq!(migrated.boss_progress[&3].potions, 3);
        assert_eq!(migrated.boss_progress[&4].potions, 2);
        assert_eq!(migrated.boss_progress[&5].potions, 3);
        assert_eq!(migrated.boss_progress[&7].potions, 3);
    }

    fn p06_full_state() -> GameState {
        let mut state = GameState::default();
        state.version = 3;
        state.has_started = true;
        state.player_name = "Ratu Tensor Nusantara".to_string();
        state.avatar_id = "ranger".to_string();
        state.xp = 1450;
        state.streak = 5;
        state.last_active_date = Some("2026-11-03".to_string());
        state.completed_rooms =
            str_vec(&["topic-1", "topic-6", "topic-7", "topic-12", "topic-21", "topic-29"]);
        state.defeated_bosses = str_vec(&["boss-1", "boss-7"]);
        state.completed_tower_quests = str_vec(&["m1"]);
        state.tower_steps = [
            (
                "m1".to_string(),
                [
                    ("m1s1".to_string(), true),
                    ("m1s2".to_string(), true),
                    ("m1s3".to_string(), true),
                    ("m1s4".to_string(), true),
                    ("m1s5".to_string(), true),
                ]
                .into_iter()
                .collect(),
            ),
            (
                "m2".to_string(),
                [("m2s1".to_string(), true)].into_iter().collect(),
            ),
        ]
        .into_iter()
        .collect();
        state.tower_completed = str_vec(&["m1"]);
        state.reflections = [
            (
                "p1".to_string(),
                "Refleksi mendalam tentang fondasi matematika dan aljabar linear.".to_string(),
            ),
            (
                "p2".to_string(),
                "Catatan evaluasi diri proyek ML.".to_string(),
            ),
        ]
        .into_iter()
        .collect();
        state.specialization = Some("Embedded ML / TinyML & Edge AI".to_string());
        state.certificate_issued_at = Some("2026-11-03T10:00:00.000Z".to_string());
        state.relics = str_vec(&["relic-1", "relic-g1", "relic-boss-7", "relic-m1"]);
        state.badges = str_vec(&["badge-1", "badge-f7"]);
        state.quiz_best_scores = [
            ("topic-1".to_string(), 100),
            ("topic-6".to_string(), 80),
            ("topic-29".to_string(), 100),
        ]
        .into_iter()
        .collect();
        state.best_score_by_topic = state.quiz_best_scores.clone();
        state.quiz_bonus_claimed_rooms = str_vec(&["topic-1"]);
        state.echo_bonus_claimed_rooms = str_vec(&["topic-6"]);
        state.spells_unlocked = str_vec(&["s1", "s6", "s7", "s12", "s21", "s29"]);
        state.question_stats = [(
            "t1q1".to_string(),
            QuestionStat {
                seen: 3,
                wrong: 1,
                correct_streak: 2,
            },
        )]
        .into_iter()
        .collect();
        state.boss_progress = [
            (
                1,
                BossProgressState {
                    cleared_phases: vec![1, 2, 3, 4, 5, 6],
                    potions: 1,
                    last_variant_by_phase: [(1, 0), (2, 1)].into_iter().collect(),
                    perks_applied: Some(true),
                },
            ),
            (
                2,
                BossProgressState {
                    cleared_phases: vec![1, 2],
                    potions: 2,
                    last_variant_by_phase: [(1, 0)].into_iter().collect(),
                    perks_applied: None,
                },
            ),
            (3, create_default_boss_progress_for_floor(3)),
            (4, create_default_boss_progress_for_floor(4)),
            (
                5,
                BossProgressState {
                    cleared_phases: vec![1],
                    potions: 2,
                    last_variant_by_phase: [(1, 1)].into_iter().collect(),
                    perks_applied: None,
                },
            ),
            (
                7,
                BossProgressState {
                    cleared_phases: vec![1, 2, 3, 4, 5],
                    potions: 3,
                    last_variant_by_phase: [(1, 1)].into_iter().collect(),
                    perks_applied: Some(true),
                },
            ),
        ]
        .into_iter()
        .collect();
        state.dojo_daily_xp = DojoDailyXp {
            date: "2026-11-03".to_string(),
            xp: 14,
        };
        state.evidence_notes = [
            (
                "topic-21".to_string(),
                "Repo Git dengan 12 commit rapi dan pytest hijau.".to_string(),
            ),
            (
                "21".to_string(),
                "Repo Git dengan 12 commit rapi dan pytest hijau.".to_string(),
            ),
            (
                "m1".to_string(),
                "Catatan bukti selesai membaca bab ISLP.".to_string(),
            ),
        ]
        .into_iter()
        .collect();
        state.study_sessions = vec![StudySession {
            id: "ses-test-1".to_string(),
            topic_id: "topic-29".to_string(),
            duration_minutes: 90.0,
            date: "2026-11-03".to_string(),
            note: Some("Latihan tokenisasi BPE & embeddings".to_string()),
            source: StudySessionSource::Manual,
            created_at: 1762170000000,
        }];
        state.weekly_target_hours = 12.0;
        state.claimed_weekly_bonus_weeks = str_vec(&["2026-11-02"]);
        state.active_floor_id = 7;
        state.active_node_by_floor = [
            (1, "boss-1".to_string()),
            (2, "topic-8".to_string()),
            (3, "topic-13".to_string()),
            (4, "topic-19".to_string()),
            (5, "topic-22".to_string()),
            (7, "topic-30".to_string()),
        ]
        .into_iter()
        .collect();
        state.sound_enabled = true;
        state.sfx_volume = 0.6;
        state.music_enabled = true;
        state.music_volume = 0.25;
        state.reduce_motion = true;
        state.lesson_progress = [(
            "t1c1".to_string(),
            LessonChunkProgress {
                done: true,
                attempts: 3,
                attempted_activities: str_vec(&["t1c1p1", "t1c1p2", "t1c1p3"]),
            },
        )]
        .into_iter()
        .collect();
        state.summaries = [(
            "t1c1".to_string(),
            "Rata-rata adalah jumlah seluruh nilai dibagi banyaknya data.".to_string(),
        )]
        .into_iter()
        .collect();
        state.task_done = [
            ("t21c1".to_string(), true),
            ("m1c1".to_string(), true),
        ]
        .into_iter()
        .collect();
        state.review_queue = [(
            "t1c1r1".to_string(),
            ReviewQueueEntry {
                box_: 2,
                due: "2026-11-10".to_string(),
            },
        )]
        .into_iter()
        .collect();
        state.settings.interval_scale = 1.5;
        // 9 field baru v2.1.0
        state.review_daily_xp = ReviewDailyXp {
            date: "2026-11-03".to_string(),
            xp: 18,
            cards_reviewed: 6,
            potion_progress: 6,
        };
        state.review_memory_potions = 2;
        state.daily_quests = DailyQuestsState {
            date: "2026-11-03".to_string(),
            chunk_done: true,
            review_count: 5,
            battle_done: false,
            claimed_ids: vec![DailyQuestId::Chunk, DailyQuestId::Review],
        };
        state.streak_shield = StreakShieldState {
            last_used_week: Some("2026-11-02".to_string()),
        };
        state.pomodoro = PomodoroState {
            status: PomodoroStatus::Running,
            mode: PomodoroMode::Focus,
            topic_id: "topic-29".to_string(),
            target_minutes: 30,
            started_at: Some(1762170000000),
            elapsed_seconds: 120,
        };
        state.performance_mode = PerformanceMode::High;
        state.reading_font = ReadingFontMode::Pixel;
        state.crt_scanlines = true;
        state.unlocked_dlc_preview = true;
        state.learning_mode = LearningMode::Expert;
        state
    }

    #[test]
    fn p06_export_reset_import_preserves_all_51_persisted_keys() {
        let state = p06_full_state();
        let exported = export_save_json(&state, "2026-11-03T10:00:00.000Z");
        let exported_parsed: Value = serde_json::from_str(&exported).unwrap();

        // Reset total ke bawaan.
        let reset = GameState::default();
        assert_eq!(reset.xp, 0);
        assert!(reset.lesson_progress.is_empty());
        assert_eq!(reset.review_memory_potions, 0);
        assert!(!reset.unlocked_dlc_preview);
        assert_eq!(reset.learning_mode, LearningMode::Standard);

        // Impor save yang diekspor -> re-export harus identik di semua 51 field!
        let imported = import_save_json(&exported).unwrap();
        assert_eq!(imported.learning_mode, LearningMode::Expert);
        let re_exported = export_save_json(&imported, "2026-11-03T11:00:00.000Z");
        let re_parsed: Value = serde_json::from_str(&re_exported).unwrap();

        assert_eq!(re_parsed["version"], exported_parsed["version"]);
        assert_eq!(re_parsed["state"], exported_parsed["state"]);
        assert_eq!(re_parsed["state"].as_object().unwrap().len(), 51);
        assert_eq!(ReviewRating::Ingat, ReviewRating::Ingat);
    }

    #[test]
    fn backwards_compatible_serde_and_import_for_v1_v2_v30_saves() {
        // 1. Save v3.0 (41 field, tanpa 9 field baru v2.1.0 & tanpa learningMode v3.2) lewat serde langsung:
        let v30_json = serde_json::json!({
            "version": 3,
            "hasStarted": true,
            "playerName": "Veteran V3.0",
            "avatarId": "knight",
            "xp": 500
        })
        .to_string();
        let parsed_v30: GameState = serde_json::from_str(&v30_json).unwrap();
        assert_eq!(parsed_v30.player_name, "Veteran V3.0");
        assert_eq!(parsed_v30.review_memory_potions, 0);
        assert_eq!(parsed_v30.performance_mode, PerformanceMode::Auto);
        assert_eq!(parsed_v30.reading_font, ReadingFontMode::Comfortable);
        assert!(!parsed_v30.crt_scanlines);
        assert!(!parsed_v30.unlocked_dlc_preview);
        assert_eq!(parsed_v30.pomodoro.target_minutes, 25);
        assert_eq!(parsed_v30.learning_mode, LearningMode::Standard);

        // 2. Bentuk v1 (tanpa spellsUnlocked, alias avatar, alias master-1/tower-2).
        let v1 = serde_json::json!({
            "version": 1,
            "state": {
                "playerName": "Veteran V1",
                "avatarId": "data-knight",
                "xp": 850,
                "streak": 3,
                "lastActiveDate": "2026-11-01",
                "completedRooms": ["topic-1", "topic-6", "topic-7"],
                "defeatedBosses": ["boss-1"],
                "completedTowerQuests": ["master-1", "tower-2"],
                "quizBestScores": { "topic-1": 100, "topic-6": 80 },
                "relics": ["relic-1"],
                "badges": ["badge-1"]
            }
        })
        .to_string();
        let s1 = import_save_json(&v1).unwrap();
        assert_eq!(s1.player_name, "Veteran V1");
        assert_eq!(s1.avatar_id, "knight");
        assert_eq!(s1.xp, 850);
        assert_eq!(s1.learning_mode, LearningMode::Standard);
        assert_eq!(s1.completed_rooms, str_vec(&["topic-1", "topic-6", "topic-7"]));
        let mut spells = s1.spells_unlocked.clone();
        spells.sort();
        assert_eq!(spells, str_vec(&["s1", "s6", "s7"]));
        let mut towers = s1.tower_completed.clone();
        towers.sort();
        assert_eq!(towers, str_vec(&["m1", "m2"]));
        assert_eq!(s1.best_score_by_topic.get("topic-1"), Some(&100));
        assert!(s1.relics.contains(&"relic-m1".to_string()));
        assert!(s1.relics.contains(&"relic-m2".to_string()));

        // 3. Bentuk v2 (bossProgress datar).
        let v2 = serde_json::json!({
            "version": 2,
            "state": {
                "playerName": "Veteran V2",
                "xp": 1200,
                "completedRooms": ["topic-1", "topic-2"],
                "bossProgress": {
                    "clearedPhases": [1, 2, 3],
                    "potions": 1,
                    "lastVariantByPhase": { "1": 0, "2": 1 }
                },
                "evidenceNotes": { "21": "Catatan bukti v2" }
            }
        })
        .to_string();
        let s2 = import_save_json(&v2).unwrap();
        assert_eq!(s2.player_name, "Veteran V2");
        assert_eq!(s2.learning_mode, LearningMode::Standard);
        assert_eq!(s2.boss_progress[&1].cleared_phases, vec![1, 2, 3]);
        assert_eq!(s2.boss_progress[&1].potions, 1);
        assert_eq!(s2.boss_progress[&7].potions, 3);
        assert_eq!(
            s2.evidence_notes.get("21").map(String::as_str),
            Some("Catatan bukti v2")
        );
        assert_eq!(
            s2.evidence_notes.get("topic-21").map(String::as_str),
            Some("Catatan bukti v2")
        );
    }

    #[test]
    fn learning_mode_default_labels_serde_and_lenient_import() {
        // Default adalah Standard.
        assert_eq!(LearningMode::default(), LearningMode::Standard);
        assert_eq!(GameState::default().learning_mode, LearningMode::Standard);

        // Label bahasa Indonesia.
        assert_eq!(LearningMode::Beginner.label_id(), "Pemula");
        assert_eq!(LearningMode::Standard.label_id(), "Standar");
        assert_eq!(LearningMode::Expert.label_id(), "Ringkas");
        assert_eq!(LearningMode::Beginner.full_label_id(), "Pemula (Dari Nol)");
        assert_eq!(LearningMode::Standard.full_label_id(), "Standar (Seimbang)");
        assert_eq!(LearningMode::Expert.full_label_id(), "Ringkas (Expert)");

        // JSON roundtrip lowercase.
        for (mode, expected) in [
            (LearningMode::Beginner, "\"beginner\""),
            (LearningMode::Standard, "\"standard\""),
            (LearningMode::Expert, "\"expert\""),
        ] {
            let s = serde_json::to_string(&mode).unwrap();
            assert_eq!(s, expected);
            let parsed: LearningMode = serde_json::from_str(&s).unwrap();
            assert_eq!(parsed, mode);
        }

        // Impor lenient (wrapped & flat): beginner, standard, expert, case-insensitive, unknown & wrong type -> Standard.
        for (raw_val, expected) in [
            (serde_json::json!("beginner"), LearningMode::Beginner),
            (serde_json::json!("standard"), LearningMode::Standard),
            (serde_json::json!("expert"), LearningMode::Expert),
            (serde_json::json!("  BEGINNER "), LearningMode::Beginner),
            (serde_json::json!("unknown-mode"), LearningMode::Standard),
            (serde_json::json!(12345), LearningMode::Standard),
            (serde_json::Value::Null, LearningMode::Standard),
        ] {
            let wrapped = serde_json::json!({
                "version": 3,
                "state": {
                    "playerName": "Uji Mode",
                    "xp": 100,
                    "learningMode": raw_val
                }
            })
            .to_string();
            let imported = import_save_json(&wrapped).unwrap();
            assert_eq!(imported.learning_mode, expected);
        }

        // Flat save (tanpa pembungkus `state`) + v3.1 save tanpa `learningMode`.
        let flat_expert = serde_json::json!({
            "playerName": "Flat Expert",
            "xp": 200,
            "learningMode": "expert"
        })
        .to_string();
        assert_eq!(
            import_save_json(&flat_expert).unwrap().learning_mode,
            LearningMode::Expert
        );

        let v31_without_mode = serde_json::json!({
            "version": 3,
            "state": {
                "playerName": "Veteran V3.1",
                "xp": 999,
                "unlockedDlcPreview": true
            }
        })
        .to_string();
        let imported_v31 = import_save_json(&v31_without_mode).unwrap();
        assert_eq!(imported_v31.learning_mode, LearningMode::Standard);
        assert!(imported_v31.unlocked_dlc_preview);
    }

    #[test]
    fn p06_dirty_payload_bounds_and_failed_imports_keep_save() {
        let dirty = serde_json::json!({
            "version": 3,
            "state": {
                "playerName": "A".repeat(50),
                "avatarId": "sensor-archer",
                "summaries": { "t1c1": "S".repeat(500), "badType": 12345 },
                "evidenceNotes": { "21": "E".repeat(400), "badNote": null },
                "reflections": { "q1": "R".repeat(600), "q2": "Valid reflection", "badRefl": 999 },
                "reviewQueue": {
                    "validCard": { "box": 4, "due": "2026-11-15" },
                    "clampedBox": { "box": 99, "due": "2026-11-16" },
                    "badDate": { "box": 2, "due": "not-a-date" }
                },
                "settings": { "intervalScale": 9.9 },
                "taskDone": { "t1c1": true, "t1c2": false, "t1c3": "not-a-bool" },
                "lessonProgress": {
                    "t1c1": { "done": true, "attempts": 3, "attemptedActivities": ["guess", 999, "p0"] },
                    "badEntry": "invalid"
                },
                "pomodoro": {
                    "status": "running",
                    "mode": "break",
                    "topicId": "invalid",
                    "targetMinutes": 0,
                    "startedAt": null,
                    "elapsedSeconds": 50000
                },
                "activeFloorId": 99,
                "activeNodeByFloor": {
                    "1": "topic-2",
                    "2": "topic-999",
                    "3": "topic-1",
                    "4": "boss-4",
                    "7": "boss-7"
                },
                "learningMode": "tidak-valid"
            }
        })
        .to_string();
        let imported = import_save_json(&dirty).unwrap();
        assert_eq!(imported.player_name.chars().count(), 28);
        assert_eq!(imported.avatar_id, "ranger");
        assert_eq!(imported.summaries["t1c1"].chars().count(), 400);
        assert!(!imported.summaries.contains_key("badType"));
        assert_eq!(imported.evidence_notes["21"].chars().count(), 300);
        assert_eq!(imported.evidence_notes["topic-21"].chars().count(), 300);
        assert!(!imported.evidence_notes.contains_key("badNote"));
        assert_eq!(imported.reflections["q1"].chars().count(), 500);
        assert_eq!(imported.reflections["q2"], "Valid reflection");
        assert_eq!(imported.review_queue["validCard"].box_, 4);
        assert_eq!(imported.review_queue["clampedBox"].box_, 4);
        assert!(!imported.review_queue.contains_key("badDate"));
        assert_eq!(imported.settings.interval_scale, 2.0);
        assert_eq!(imported.pomodoro.status, PomodoroStatus::Paused);
        assert_eq!(imported.pomodoro.mode, PomodoroMode::Break);
        assert_eq!(imported.pomodoro.topic_id, "topic-1");
        assert_eq!(imported.pomodoro.target_minutes, 5);
        assert_eq!(imported.pomodoro.started_at, None);
        assert_eq!(imported.pomodoro.elapsed_seconds, 10_800);
        assert_eq!(imported.active_floor_id, 1);
        assert_eq!(imported.active_node_by_floor[&1], "topic-2");
        assert_eq!(imported.active_node_by_floor[&2], "topic-7");
        assert_eq!(imported.active_node_by_floor[&3], "topic-12");
        assert_eq!(imported.active_node_by_floor[&4], "boss-4");
        assert_eq!(imported.active_node_by_floor[&7], "boss-7");
        assert_eq!(imported.learning_mode, LearningMode::Standard);

        // Impor gagal / oversized ditolak.
        let oversized = "x".repeat(1024 * 1024 + 10);
        assert!(import_save_json(&oversized).unwrap_err().contains("1 MB"));
        assert!(import_save_json("{not valid json").is_err());
    }
}

