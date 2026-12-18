//! Camp tracker — paritas penuh `campTracker.ts` v2.1.0.
//!
//! Meliputi: ember minggu (8 minggu kalender), tahap api unggun, proyeksi
//! penyelesaian roadmap (ketat 28 topik inti), validasi node lantai (1–5 & 7 DLC),
//! dan validator save JSON (maks 1 MB, 50 field disanitasi per-field,
//! allowlist Floor 7 DLC, tanpa AI Mentor).

use crate::dates;
use crate::spellbook::try_normalize_avatar_id;
use dungeon_data::roadmap::{all_topics, floor, normalize_tower_quest_id};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// KONSTANTA
// ============================================================================

/// Ukuran maksimal file save: 1 MB.
pub const MAX_SAVE_FILE_BYTES: usize = 1024 * 1024;
/// Bonus XP mingguan (sekali per minggu bila target tercapai).
pub const WEEKLY_BONUS_XP: i64 = 50;
/// Target jam belajar mingguan bawaan.
pub const DEFAULT_WEEKLY_TARGET_HOURS: f64 = 9.0;
/// Jam per minggu roadmap (titik tengah asumsi 8-10 jam/minggu).
pub const BASELINE_HOURS_PER_ROADMAP_WEEK: f64 = 9.0;
/// Maksimal jumlah sesi belajar yang disimpan pada save JSON.
pub const MAX_STUDY_SESSIONS: usize = 2000;

// ============================================================================
// TIPE
// ============================================================================

/// Sumber sesi belajar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StudySessionSource {
    Manual,
    Pomodoro,
}

/// Satu sesi belajar tercatat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudySession {
    pub id: String,
    #[serde(rename = "topicId")]
    pub topic_id: String,
    #[serde(rename = "durationMinutes")]
    pub duration_minutes: f64,
    /// Tanggal lokal `YYYY-MM-DD`.
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub source: StudySessionSource,
    #[serde(rename = "createdAt")]
    pub created_at: i64,
}

/// Satu ember minggu kalender (Senin–Minggu).
#[derive(Debug, Clone, PartialEq)]
pub struct WeekBucket {
    /// Kunci Senin minggu ini (`YYYY-MM-DD`).
    pub week_key: String,
    pub short_label: String,
    pub date_range_label: String,
    pub total_minutes: i64,
    pub total_hours: f64,
    pub session_count: usize,
}

/// Tahap visual api unggun.
#[derive(Debug, Clone, PartialEq)]
pub struct CampfireStageInfo {
    pub stage: u8,
    pub percent: i64,
    pub name: &'static str,
    pub description: &'static str,
}

/// Proyeksi penyelesaian roadmap.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedCompletionInfo {
    pub remaining_roadmap_weeks: f64,
    pub remaining_estimated_hours: f64,
    pub actual_avg_hours_per_week: f64,
    pub effective_hours_per_week: f64,
    pub using_actual_average: bool,
    pub estimated_weeks_to_finish: i64,
    pub projected_month_year: String,
}

// ============================================================================
// TANGGAL & EMBER MINGGU
// ============================================================================

/// Kunci Senin (`YYYY-MM-DD`) minggu kalender yang memuat tanggal ini.
/// Kunci tanggal tidak valid jatuh kembali ke `today_key` (mirip v2).
pub fn get_week_start_date_key(date_key: &str, today_key: &str) -> String {
    dates::monday_of_week(date_key).unwrap_or_else(|| today_key.to_string())
}

fn format_week_date_range(monday_key: &str) -> String {
    let Some((_, m, d)) = dates::parse_date_key(monday_key) else {
        return monday_key.to_string();
    };
    let sunday_key = dates::add_days(monday_key, 6, monday_key);
    let Some((_, sm, sd)) = dates::parse_date_key(&sunday_key) else {
        return monday_key.to_string();
    };
    let m_month = dates::MONTHS_SHORT_ID[(m - 1) as usize];
    let s_month = dates::MONTHS_SHORT_ID[(sm - 1) as usize];
    if m == sm {
        format!("{d}-{sd} {m_month}")
    } else {
        format!("{d} {m_month}-{sd} {s_month}")
    }
}

/// 8 ember minggu kalender yang berakhir di minggu `reference_date_key`
/// (terlama dulu, terbaru terakhir).
pub fn get_last8_weeks_buckets(
    sessions: &[StudySession],
    reference_date_key: &str,
) -> Vec<WeekBucket> {
    let current_monday = get_week_start_date_key(reference_date_key, reference_date_key);
    let mut minutes_by_week: BTreeMap<String, f64> = BTreeMap::new();
    let mut count_by_week: BTreeMap<String, usize> = BTreeMap::new();

    for s in sessions {
        if !s.duration_minutes.is_finite() || s.duration_minutes <= 0.0 {
            continue;
        }
        let wk = get_week_start_date_key(&s.date, &current_monday);
        *minutes_by_week.entry(wk.clone()).or_insert(0.0) += s.duration_minutes;
        *count_by_week.entry(wk).or_insert(0) += 1;
    }

    let mut buckets: Vec<WeekBucket> = Vec::new();
    for offset in (0..=7).rev() {
        let wk = dates::add_days(&current_monday, -(offset * 7), &current_monday);
        let total_minutes = minutes_by_week.get(&wk).copied().unwrap_or(0.0).round() as i64;
        let total_hours = ((total_minutes as f64 / 60.0) * 10.0).round() / 10.0;
        buckets.push(WeekBucket {
            week_key: wk.clone(),
            short_label: if offset == 0 {
                "Minggu Ini".to_string()
            } else {
                format!("M-{offset}")
            },
            date_range_label: format_week_date_range(&wk),
            total_minutes,
            total_hours,
            session_count: count_by_week.get(&wk).copied().unwrap_or(0),
        });
    }
    buckets
}

// ============================================================================
// API UNGGUN & PROYEKSI
// ============================================================================

/// Tahap api unggun dari jam mingguan vs target jam.
pub fn get_campfire_stage(weekly_hours: f64, weekly_target_hours: f64) -> CampfireStageInfo {
    let safe_target = if weekly_target_hours == 0.0 || !weekly_target_hours.is_finite() {
        DEFAULT_WEEKLY_TARGET_HOURS
    } else {
        weekly_target_hours.max(1.0)
    };
    let raw_percent = ((weekly_hours.max(0.0) / safe_target) * 100.0).round() as i64;
    let percent = raw_percent.min(100);

    if weekly_hours <= 0.0 {
        return CampfireStageInfo {
            stage: 0,
            percent: 0,
            name: "Bara Kayu Padam",
            description:
                "Belum ada sesi belajar minggu ini. Catat sesi atau mulai Pomodoro untuk menyalakan api!",
        };
    }
    if raw_percent < 40 {
        return CampfireStageInfo {
            stage: 1,
            percent,
            name: "Percikan Api Kecil",
            description: "Api mulai menyala hangat. Teruskan ritme belajarmu minggu ini!",
        };
    }
    if raw_percent < 75 {
        return CampfireStageInfo {
            stage: 2,
            percent,
            name: "Api Unggun Hangat",
            description:
                "Separuh perjalanan target mingguan telah ditempuh. Cahaya perkemahan makin terang!",
        };
    }
    if raw_percent < 100 {
        return CampfireStageInfo {
            stage: 3,
            percent,
            name: "Api Berkobar Terang",
            description:
                "Sedikit lagi menuju target mingguan! Bonus XP mingguan sudah di depan mata.",
        };
    }
    CampfireStageInfo {
        stage: 4,
        percent: 100,
        name: "Api Unggun Legendaris",
        description: "Target jam belajar minggu ini tercapai! Api berkobar penuh dengan berkah XP.",
    }
}

fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Proyeksi kasar bulan selesai berdasarkan 28 topik inti tersisa (Lantai 1–5;
/// Lantai 7 DLC tidak pernah memengaruhi proyeksi inti) dan rata-rata
/// jam/minggu aktual (hanya dari ember yang aktif).
pub fn calculate_projected_completion(
    completed_room_ids: &[String],
    sessions: &[StudySession],
    weekly_target_hours: f64,
    reference_date_key: &str,
) -> ProjectedCompletionInfo {
    let mut remaining_roadmap_weeks = 0.0f64;
    for topic in all_topics() {
        if !completed_room_ids.iter().any(|c| c == &topic.id) {
            remaining_roadmap_weeks += (topic.weeks.min as f64 + topic.weeks.max as f64) / 2.0;
        }
    }
    let remaining_roadmap_weeks = round1(remaining_roadmap_weeks);
    let remaining_estimated_hours =
        round1(remaining_roadmap_weeks * BASELINE_HOURS_PER_ROADMAP_WEEK);

    let buckets = get_last8_weeks_buckets(sessions, reference_date_key);
    let active_buckets: Vec<&WeekBucket> =
        buckets.iter().filter(|b| b.total_minutes > 0).collect();

    let mut actual_avg_hours_per_week = 0.0f64;
    if !active_buckets.is_empty() {
        let sum_hours: f64 = active_buckets
            .iter()
            .map(|b| b.total_minutes as f64 / 60.0)
            .sum();
        actual_avg_hours_per_week = round1(sum_hours / active_buckets.len() as f64);
    }

    let safe_target = if weekly_target_hours == 0.0 || !weekly_target_hours.is_finite() {
        DEFAULT_WEEKLY_TARGET_HOURS
    } else {
        weekly_target_hours.max(1.0)
    };
    let using_actual_average = actual_avg_hours_per_week > 0.0;
    let effective_hours_per_week = if using_actual_average {
        actual_avg_hours_per_week
    } else {
        safe_target
    };

    let (ref_year, ref_month, _) = dates::parse_date_key(reference_date_key)
        .unwrap_or((1970, 1, 1));
    if remaining_estimated_hours <= 0.0 {
        let month_name = dates::MONTHS_FULL_ID[(ref_month - 1) as usize];
        return ProjectedCompletionInfo {
            remaining_roadmap_weeks: 0.0,
            remaining_estimated_hours: 0.0,
            actual_avg_hours_per_week,
            effective_hours_per_week,
            using_actual_average,
            estimated_weeks_to_finish: 0,
            projected_month_year: format!("Selesai ({month_name} {ref_year})"),
        };
    }

    let estimated_weeks_to_finish = (1i64).max(
        (remaining_estimated_hours / effective_hours_per_week.max(0.5)).ceil() as i64,
    );
    let projected_key =
        dates::add_days(reference_date_key, estimated_weeks_to_finish * 7, reference_date_key);
    let (proj_year, proj_month, _) =
        dates::parse_date_key(&projected_key).unwrap_or((ref_year, ref_month, 1));
    let projected_month_year = format!(
        "{} {}",
        dates::MONTHS_FULL_ID[(proj_month - 1) as usize],
        proj_year
    );

    ProjectedCompletionInfo {
        remaining_roadmap_weeks,
        remaining_estimated_hours,
        actual_avg_hours_per_week,
        effective_hours_per_week,
        using_actual_average,
        estimated_weeks_to_finish,
        projected_month_year,
    }
}

// ============================================================================
// VALIDASI NODE LANTAI & ALLOWLIST v2.1.0 (TERMASUK LANTAI 7 DLC)
// ============================================================================

/// Kunci berbahaya prototype pollution yang selalu dibuang oleh sanitizer.
pub fn is_forbidden_key(key: &str) -> bool {
    matches!(key, "__proto__" | "constructor" | "prototype")
}

/// `true` bila `floor_id` adalah lantai yang memiliki pertarungan boss (1–5 inti atau 7 DLC).
pub fn is_valid_boss_floor_id(floor_id: u32) -> bool {
    matches!(floor_id, 1..=5 | 7)
}

/// `true` bila `node_id` adalah id topik atau id boss yang valid di lantai
/// yang diberikan (Lantai 1–5 inti atau Lantai 7 DLC).
pub fn is_valid_floor_node_id(floor_id: u32, node_id: &str) -> bool {
    if node_id.trim().is_empty() {
        return false;
    }
    let Some(f) = floor(floor_id) else {
        return false;
    };
    f.boss.id == node_id || f.topics.iter().any(|t| t.id == node_id)
}

/// Allowlist ID topik valid: `topic-1`..`topic-34`.
pub fn is_valid_topic_id(id: &str) -> bool {
    let Some(num_str) = id.strip_prefix("topic-") else {
        return false;
    };
    if num_str.is_empty() || !num_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    num_str
        .parse::<u32>()
        .is_ok_and(|n| (1..=34).contains(&n))
}

/// Allowlist ID boss valid: `boss-1`..`boss-5` + `boss-7`.
pub fn is_valid_boss_id(id: &str) -> bool {
    matches!(
        id,
        "boss-1" | "boss-2" | "boss-3" | "boss-4" | "boss-5" | "boss-7"
    )
}

/// Allowlist ID mantra valid: `s1`..`s34`.
pub fn is_valid_spell_id(id: &str) -> bool {
    let Some(num_str) = id.strip_prefix('s') else {
        return false;
    };
    if num_str.is_empty() || !num_str.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    num_str
        .parse::<u32>()
        .is_ok_and(|n| (1..=34).contains(&n))
}

/// Allowlist ID badge valid: `badge-f1..f5`, `badge-f7`, serta legacy `badge-1..5`.
pub fn is_valid_badge_id(id: &str) -> bool {
    matches!(
        id,
        "badge-f1"
            | "badge-f2"
            | "badge-f3"
            | "badge-f4"
            | "badge-f5"
            | "badge-f7"
            | "badge-1"
            | "badge-2"
            | "badge-3"
            | "badge-4"
            | "badge-5"
    )
}

/// Allowlist ID relik valid: `relic-boss-1..5`, `relic-boss-7`, `relic-gq-21..28`,
/// `relic-m1..m7`, serta legacy `relic-1..5` & `relic-g1..g8`.
pub fn is_valid_relic_id(id: &str) -> bool {
    if matches!(
        id,
        "relic-boss-1"
            | "relic-boss-2"
            | "relic-boss-3"
            | "relic-boss-4"
            | "relic-boss-5"
            | "relic-boss-7"
            | "relic-1"
            | "relic-2"
            | "relic-3"
            | "relic-4"
            | "relic-5"
    ) {
        return true;
    }
    if let Some(rest) = id.strip_prefix("relic-gq-") {
        return !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
            && rest.parse::<u32>().is_ok_and(|n| (21..=28).contains(&n));
    }
    if let Some(rest) = id.strip_prefix("relic-m") {
        return !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
            && rest.parse::<u32>().is_ok_and(|n| (1..=7).contains(&n));
    }
    if let Some(rest) = id.strip_prefix("relic-g") {
        return !rest.is_empty()
            && rest.bytes().all(|b| b.is_ascii_digit())
            && rest.parse::<u32>().is_ok_and(|n| (1..=8).contains(&n));
    }
    false
}

/// Allowlist ID langkah Menara Master: cocok dengan `/^m[1-7]s\d+$/`.
pub fn is_valid_tower_step_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    if bytes.len() < 4 || bytes[0] != b'm' || !(b'1'..=b'7').contains(&bytes[1]) || bytes[2] != b's'
    {
        return false;
    }
    bytes[3..].iter().all(|b| b.is_ascii_digit())
}

/// Normalisasi `topicId` untuk `studySessions`: `topic-1..34` atau quest Menara `m1..m7`
/// (menerima alias legacy `master-1..7` / `tower-1..7`).
pub fn normalize_study_topic_id(raw: &str) -> Option<String> {
    let t = raw.trim();
    if is_valid_topic_id(t) {
        return Some(t.to_string());
    }
    normalize_tower_quest_id(t).map(str::to_string)
}

// ============================================================================
// VALIDATOR SAVE JSON (50 FIELD v2.1.0)
// ============================================================================

pub fn is_valid_date_key(s: &str) -> bool {
    dates::is_valid_date_key(s.trim())
}

fn as_finite_number(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

fn floor_i64(x: f64) -> i64 {
    x.floor() as i64
}

fn dedup_filtered_strings(arr: &[Value], pred: impl Fn(&str) -> bool) -> Vec<Value> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut out: Vec<Value> = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str() {
            let trimmed = s.trim();
            if pred(trimmed) && seen.insert(trimmed.to_string()) {
                out.push(Value::String(trimmed.to_string()));
            }
        }
    }
    out
}

fn sanitize_single_boss_entry(obj: &Map<String, Value>) -> Map<String, Value> {
    let mut clean: Map<String, Value> = Map::new();
    if let Some(arr) = obj.get("clearedPhases").and_then(Value::as_array) {
        let mut phases: Vec<u32> = arr
            .iter()
            .filter_map(as_finite_number)
            .map(floor_i64)
            .filter(|n| (1..=20).contains(n))
            .map(|n| n as u32)
            .collect();
        phases.sort_unstable();
        phases.dedup();
        clean.insert(
            "clearedPhases".to_string(),
            Value::Array(phases.into_iter().map(Value::from).collect()),
        );
    }
    if let Some(p) = obj.get("potions").and_then(as_finite_number) {
        clean.insert(
            "potions".to_string(),
            Value::from(floor_i64(p).clamp(0, 20)),
        );
    }
    if let Some(variants) = obj.get("lastVariantByPhase").and_then(Value::as_object) {
        let mut clean_v: Map<String, Value> = Map::new();
        for (k, v) in variants {
            if is_forbidden_key(k) {
                continue;
            }
            if let (Ok(phase), Some(n)) = (k.parse::<u32>(), as_finite_number(v)) {
                let idx = floor_i64(n);
                if (1..=20).contains(&phase) && (idx == 0 || idx == 1) {
                    clean_v.insert(phase.to_string(), Value::from(idx));
                }
            }
        }
        clean.insert("lastVariantByPhase".to_string(), Value::Object(clean_v));
    }
    if let Some(b) = obj.get("perksApplied").and_then(Value::as_bool) {
        clean.insert("perksApplied".to_string(), Value::Bool(b));
    }
    clean
}

/// Memvalidasi & menormalisasi string JSON save impor (seluruh 50 field v2.1.0).
///
/// Mengembalikan peta field yang sudah disanitasi (hanya field yang dikenali
/// dan lolos allowlist/batas, tanpa kunci `__proto__`/`constructor`/`prototype`
/// dan tanpa field AI Mentor), atau pesan galat berbahasa Indonesia.
/// Mendukung pembungkus Zustand `{ state, version }` maupun objek state langsung.
pub fn validate_and_parse_save_json(raw_json: &str) -> Result<Map<String, Value>, String> {
    if raw_json.trim().is_empty() {
        return Err("Teks atau file JSON kosong.".to_string());
    }
    if raw_json.len() > MAX_SAVE_FILE_BYTES {
        return Err(
            "Ukuran file terlalu besar (maksimal 1 MB). File simpanan ditolak.".to_string(),
        );
    }
    let parsed: Value = serde_json::from_str(raw_json).map_err(|_| {
        "Gagal membaca JSON. Pastikan format tanda kurung dan tanda kutip sudah benar."
            .to_string()
    })?;
    let Some(obj) = parsed.as_object() else {
        return Err("Format JSON tidak valid: harus berupa objek data.".to_string());
    };
    let candidate: &Map<String, Value> = match obj.get("state") {
        Some(Value::Object(inner)) => inner,
        _ => obj,
    };

    let has_known_keys = [
        "xp",
        "playerName",
        "completedRooms",
        "defeatedBosses",
        "towerCompleted",
        "completedTowerQuests",
        "studySessions",
        "lessonProgress",
        "reviewQueue",
        "dailyQuests",
        "reviewDailyXP",
        "pomodoro",
    ]
    .iter()
    .any(|k| candidate.contains_key(*k));
    if !has_known_keys {
        return Err(
            "JSON tidak dikenali sebagai data simpanan Dungeon Belajar ML & DL.".to_string(),
        );
    }

    let mut sanitized: Map<String, Value> = Map::new();
    let get = |k: &str| candidate.get(k);

    // 1. version
    if let Some(v) = get("version").and_then(as_finite_number) {
        if v >= 1.0 {
            sanitized.insert("version".to_string(), Value::from(floor_i64(v)));
        }
    }
    // 2. hasStarted
    if let Some(b) = get("hasStarted").and_then(Value::as_bool) {
        sanitized.insert("hasStarted".to_string(), Value::Bool(b));
    }
    // 3. playerName (<= 28 karakter)
    if let Some(s) = get("playerName").and_then(Value::as_str) {
        let trimmed: String = s.trim().chars().take(28).collect();
        let name = if trimmed.is_empty() {
            "Petualang Tensor".to_string()
        } else {
            trimmed
        };
        sanitized.insert("playerName".to_string(), Value::String(name));
    }
    // 4. avatarId (kanonis + alias legacy -> default alchemist)
    if let Some(s) = get("avatarId").and_then(Value::as_str) {
        let canonical = try_normalize_avatar_id(s).unwrap_or("alchemist");
        sanitized.insert("avatarId".to_string(), Value::String(canonical.to_string()));
    }
    // 5. xp (0..=10_000_000)
    if let Some(v) = get("xp").and_then(as_finite_number) {
        if v >= 0.0 {
            sanitized.insert(
                "xp".to_string(),
                Value::from(floor_i64(v).clamp(0, 10_000_000)),
            );
        }
    }
    // 6. streak (0..=100_000)
    if let Some(v) = get("streak").and_then(as_finite_number) {
        if v >= 0.0 {
            sanitized.insert(
                "streak".to_string(),
                Value::from(floor_i64(v).clamp(0, 100_000)),
            );
        }
    }
    // 7. lastActiveDate (null atau YYYY-MM-DD)
    match get("lastActiveDate") {
        Some(Value::Null) => {
            sanitized.insert("lastActiveDate".to_string(), Value::Null);
        }
        Some(Value::String(s)) if is_valid_date_key(s) => {
            sanitized.insert(
                "lastActiveDate".to_string(),
                Value::String(s.trim().to_string()),
            );
        }
        _ => {}
    }
    // 8, 20, 21. Array ID topik valid (topic-1..topic-34)
    for key in [
        "completedRooms",
        "quizBonusClaimedRooms",
        "echoBonusClaimedRooms",
    ] {
        if let Some(arr) = get(key).and_then(Value::as_array) {
            sanitized.insert(
                key.to_string(),
                Value::Array(dedup_filtered_strings(arr, is_valid_topic_id)),
            );
        }
    }
    // 9. defeatedBosses (boss-1..boss-5 + boss-7)
    if let Some(arr) = get("defeatedBosses").and_then(Value::as_array) {
        sanitized.insert(
            "defeatedBosses".to_string(),
            Value::Array(dedup_filtered_strings(arr, is_valid_boss_id)),
        );
    }
    // 10 & 12. completedTowerQuests / towerCompleted (normalisasi master-1..7 & tower-1..7 -> m1..m7)
    for key in ["completedTowerQuests", "towerCompleted"] {
        if let Some(arr) = get(key).and_then(Value::as_array) {
            let mut seen: BTreeSet<&'static str> = BTreeSet::new();
            let mut clean: Vec<Value> = Vec::new();
            for item in arr {
                if let Some(s) = item.as_str() {
                    if let Some(canonical) = normalize_tower_quest_id(s) {
                        if seen.insert(canonical) {
                            clean.push(Value::String(canonical.to_string()));
                        }
                    }
                }
            }
            sanitized.insert(key.to_string(), Value::Array(clean));
        }
    }
    // 11. towerSteps (kunci dinormalisasi m1..m7, step ID /^m[1-7]s\d+$/, hanya boolean true)
    if let Some(Value::Object(steps)) = get("towerSteps") {
        let mut clean: Map<String, Value> = Map::new();
        for (q_id, step_map) in steps {
            if is_forbidden_key(q_id) {
                continue;
            }
            let Some(canonical_q) = normalize_tower_quest_id(q_id) else {
                continue;
            };
            if let Value::Object(inner) = step_map {
                let entry = clean
                    .entry(canonical_q.to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(clean_inner) = entry {
                    for (s_id, val) in inner {
                        if !is_forbidden_key(s_id)
                            && is_valid_tower_step_id(s_id)
                            && val.as_bool() == Some(true)
                        {
                            clean_inner.insert(s_id.clone(), Value::Bool(true));
                        }
                    }
                }
            }
        }
        sanitized.insert("towerSteps".to_string(), Value::Object(clean));
    }
    // 13. reflections (<= 500 karakter, buang forbidden keys)
    if let Some(Value::Object(m)) = get("reflections") {
        let mut clean: Map<String, Value> = Map::new();
        for (k, v) in m {
            if is_forbidden_key(k) {
                continue;
            }
            if let Some(s) = v.as_str() {
                let clipped: String = s.chars().take(500).collect();
                clean.insert(k.clone(), Value::String(clipped));
            }
        }
        sanitized.insert("reflections".to_string(), Value::Object(clean));
    }
    // 14. specialization (<= 120 karakter)
    match get("specialization") {
        Some(Value::Null) => {
            sanitized.insert("specialization".to_string(), Value::Null);
        }
        Some(Value::String(s)) => {
            let t: String = s.trim().chars().take(120).collect();
            sanitized.insert(
                "specialization".to_string(),
                if t.is_empty() {
                    Value::Null
                } else {
                    Value::String(t)
                },
            );
        }
        _ => {}
    }
    // 15. certificateIssuedAt (<= 64 karakter atau null)
    match get("certificateIssuedAt") {
        Some(Value::Null) => {
            sanitized.insert("certificateIssuedAt".to_string(), Value::Null);
        }
        Some(Value::String(s)) => {
            let t: String = s.trim().chars().take(64).collect();
            sanitized.insert(
                "certificateIssuedAt".to_string(),
                if t.is_empty() {
                    Value::Null
                } else {
                    Value::String(t)
                },
            );
        }
        _ => {}
    }
    // 16. relics (allowlist v2.1.0 + legacy)
    if let Some(arr) = get("relics").and_then(Value::as_array) {
        sanitized.insert(
            "relics".to_string(),
            Value::Array(dedup_filtered_strings(arr, is_valid_relic_id)),
        );
    }
    // 17. badges (allowlist v2.1.0 + legacy)
    if let Some(arr) = get("badges").and_then(Value::as_array) {
        sanitized.insert(
            "badges".to_string(),
            Value::Array(dedup_filtered_strings(arr, is_valid_badge_id)),
        );
    }
    // 18-19. quizBestScores / bestScoreByTopic (kunci topic-1..34, angka 0..=100)
    for key in ["quizBestScores", "bestScoreByTopic"] {
        if let Some(Value::Object(m)) = get(key) {
            let mut clean: Map<String, Value> = Map::new();
            for (k, v) in m {
                if is_forbidden_key(k) || !is_valid_topic_id(k) {
                    continue;
                }
                if let Some(n) = as_finite_number(v) {
                    if (0.0..=100.0).contains(&n) {
                        clean.insert(k.clone(), Value::from(floor_i64(n)));
                    }
                }
            }
            sanitized.insert(key.to_string(), Value::Object(clean));
        }
    }
    // 22. spellsUnlocked (s1..s34)
    if let Some(arr) = get("spellsUnlocked").and_then(Value::as_array) {
        sanitized.insert(
            "spellsUnlocked".to_string(),
            Value::Array(dedup_filtered_strings(arr, is_valid_spell_id)),
        );
    }
    // 23. questionStats
    if let Some(Value::Object(m)) = get("questionStats") {
        let mut clean: Map<String, Value> = Map::new();
        for (q_id, raw) in m {
            if is_forbidden_key(q_id) {
                continue;
            }
            if let Value::Object(st) = raw {
                let seen = st.get("seen").and_then(as_finite_number);
                let wrong = st.get("wrong").and_then(as_finite_number);
                let streak = st.get("correctStreak").and_then(as_finite_number);
                if let (Some(seen), Some(wrong), Some(streak)) = (seen, wrong, streak) {
                    if seen >= 0.0 && wrong >= 0.0 && streak >= 0.0 {
                        let mut entry: Map<String, Value> = Map::new();
                        entry.insert("seen".to_string(), Value::from(floor_i64(seen)));
                        entry.insert("wrong".to_string(), Value::from(floor_i64(wrong)));
                        entry.insert(
                            "correctStreak".to_string(),
                            Value::from(floor_i64(streak)),
                        );
                        clean.insert(q_id.clone(), Value::Object(entry));
                    }
                }
            }
        }
        sanitized.insert("questionStats".to_string(), Value::Object(clean));
    }
    // 24. bossProgress (flat v2 maupun berkunci lantai {1,2,3,4,5,7} v3)
    if let Some(Value::Object(bp_obj)) = get("bossProgress") {
        if bp_obj.contains_key("clearedPhases") || bp_obj.contains_key("potions") {
            sanitized.insert(
                "bossProgress".to_string(),
                Value::Object(sanitize_single_boss_entry(bp_obj)),
            );
        } else {
            let mut clean_bp: Map<String, Value> = Map::new();
            for (f_key, val) in bp_obj {
                if is_forbidden_key(f_key) {
                    continue;
                }
                if let Ok(floor_num) = f_key.parse::<u32>() {
                    if is_valid_boss_floor_id(floor_num) {
                        if let Value::Object(entry_obj) = val {
                            clean_bp.insert(
                                floor_num.to_string(),
                                Value::Object(sanitize_single_boss_entry(entry_obj)),
                            );
                        }
                    }
                }
            }
            sanitized.insert("bossProgress".to_string(), Value::Object(clean_bp));
        }
    }
    // 25. dojoDailyXP (date "" atau YYYY-MM-DD, xp 0..=1000)
    if let Some(Value::Object(dj)) = get("dojoDailyXP") {
        if let Some(date_raw) = dj.get("date").and_then(Value::as_str) {
            let date_t = date_raw.trim();
            let date_ok = date_t.is_empty() || is_valid_date_key(date_t);
            if date_ok {
                if let Some(xp) = dj.get("xp").and_then(as_finite_number) {
                    if xp >= 0.0 {
                        let mut entry: Map<String, Value> = Map::new();
                        entry.insert("date".to_string(), Value::String(date_t.to_string()));
                        entry.insert("xp".to_string(), Value::from(floor_i64(xp).clamp(0, 1000)));
                        sanitized.insert("dojoDailyXP".to_string(), Value::Object(entry));
                    }
                }
            }
        }
    }
    // 26. evidenceNotes (<= 300 karakter, mirror 'N' <-> 'topic-N' untuk 1..=34)
    if let Some(Value::Object(m)) = get("evidenceNotes") {
        let mut clean: Map<String, Value> = Map::new();
        for (k, v) in m {
            if is_forbidden_key(k) {
                continue;
            }
            if let Some(s) = v.as_str() {
                let clipped: String = s.chars().take(300).collect();
                if let Some(canonical_q) = normalize_tower_quest_id(k) {
                    clean.insert(canonical_q.to_string(), Value::String(clipped));
                } else {
                    clean.insert(k.clone(), Value::String(clipped.clone()));
                    if let Some(num_str) = k.strip_prefix("topic-") {
                        if !num_str.is_empty()
                            && num_str.bytes().all(|b| b.is_ascii_digit())
                            && num_str.parse::<u32>().is_ok_and(|n| (1..=34).contains(&n))
                            && !m.contains_key(num_str)
                        {
                            clean
                                .entry(num_str.to_string())
                                .or_insert_with(|| Value::String(clipped));
                        }
                    } else if !k.is_empty()
                        && k.bytes().all(|b| b.is_ascii_digit())
                        && k.parse::<u32>().is_ok_and(|n| (1..=34).contains(&n))
                    {
                        let mirror_key = format!("topic-{k}");
                        if !m.contains_key(&mirror_key) {
                            clean
                                .entry(mirror_key)
                                .or_insert_with(|| Value::String(clipped));
                        }
                    }
                }
            }
        }
        sanitized.insert("evidenceNotes".to_string(), Value::Object(clean));
    }
    // 27. studySessions (maks 2000, dedup by id <= 100, topicId in topic-1..34 ∪ m1..m7, duration 1..=1440, note <= 500)
    if let Some(arr) = get("studySessions").and_then(Value::as_array) {
        let mut seen_ids: BTreeSet<String> = BTreeSet::new();
        let mut clean: Vec<Value> = Vec::new();
        for s in arr {
            if clean.len() >= MAX_STUDY_SESSIONS {
                break;
            }
            let Some(o) = s.as_object() else {
                continue;
            };
            let Some(raw_id) = o.get("id").and_then(Value::as_str) else {
                continue;
            };
            let id: String = raw_id.trim().chars().take(100).collect();
            if id.is_empty() || !seen_ids.insert(id.clone()) {
                continue;
            }
            let Some(raw_topic) = o.get("topicId").and_then(Value::as_str) else {
                continue;
            };
            let Some(topic_id) = normalize_study_topic_id(raw_topic) else {
                continue;
            };
            let Some(raw_dur) = o.get("durationMinutes").and_then(as_finite_number) else {
                continue;
            };
            if raw_dur <= 0.0 {
                continue;
            }
            let duration_minutes = raw_dur.clamp(1.0, 1440.0);
            let Some(raw_date) = o.get("date").and_then(Value::as_str) else {
                continue;
            };
            if !is_valid_date_key(raw_date) {
                continue;
            }
            let source = match o.get("source").and_then(Value::as_str) {
                Some("pomodoro") => "pomodoro",
                _ => "manual",
            };
            let created_at = o
                .get("createdAt")
                .and_then(as_finite_number)
                .map(floor_i64)
                .unwrap_or(0);
            let mut entry: Map<String, Value> = Map::new();
            entry.insert("id".to_string(), Value::String(id));
            entry.insert("topicId".to_string(), Value::String(topic_id));
            entry.insert("durationMinutes".to_string(), Value::from(duration_minutes));
            entry.insert("date".to_string(), Value::String(raw_date.trim().to_string()));
            if let Some(raw_note) = o.get("note").and_then(Value::as_str) {
                let clipped: String = raw_note.trim().chars().take(500).collect();
                if !clipped.is_empty() {
                    entry.insert("note".to_string(), Value::String(clipped));
                }
            }
            entry.insert("source".to_string(), Value::String(source.to_string()));
            entry.insert("createdAt".to_string(), Value::from(created_at));
            clean.push(Value::Object(entry));
        }
        sanitized.insert("studySessions".to_string(), Value::Array(clean));
    }
    // 28. weeklyTargetHours (1.0..=60.0, 1 desimal)
    if let Some(v) = get("weeklyTargetHours").and_then(as_finite_number) {
        if v >= 1.0 {
            let rounded = round1(v).clamp(1.0, 60.0);
            sanitized.insert("weeklyTargetHours".to_string(), Value::from(rounded));
        }
    }
    // 29. claimedWeeklyBonusWeeks (dedup tanggal YYYY-MM-DD valid)
    if let Some(arr) = get("claimedWeeklyBonusWeeks").and_then(Value::as_array) {
        sanitized.insert(
            "claimedWeeklyBonusWeeks".to_string(),
            Value::Array(dedup_filtered_strings(arr, is_valid_date_key)),
        );
    }
    // 30. activeFloorId (1..=7, bilangan bulat)
    if let Some(v) = get("activeFloorId").and_then(as_finite_number) {
        if v.fract() == 0.0 && (1.0..=7.0).contains(&v) {
            sanitized.insert("activeFloorId".to_string(), Value::from(v as i64));
        }
    }
    // 31. activeNodeByFloor (lantai {1,2,3,4,5,7} -> node valid di lantai itu)
    if let Some(Value::Object(m)) = get("activeNodeByFloor") {
        let mut clean: Map<String, Value> = Map::new();
        for (f_key, node_val) in m {
            if is_forbidden_key(f_key) {
                continue;
            }
            if let Ok(floor_num) = f_key.parse::<u32>() {
                if is_valid_boss_floor_id(floor_num) {
                    if let Some(node) = node_val.as_str() {
                        if is_valid_floor_node_id(floor_num, node) {
                            clean.insert(floor_num.to_string(), Value::String(node.to_string()));
                        }
                    }
                }
            }
        }
        sanitized.insert("activeNodeByFloor".to_string(), Value::Object(clean));
    }
    // 32/34/36/49/50. boolean (termasuk crtScanlines & unlockedDlcPreview)
    for key in [
        "soundEnabled",
        "musicEnabled",
        "reduceMotion",
        "crtScanlines",
        "unlockedDlcPreview",
    ] {
        if let Some(b) = get(key).and_then(Value::as_bool) {
            sanitized.insert(key.to_string(), Value::Bool(b));
        }
    }
    // 33/35. volume (0-1, dibulatkan 2 desimal)
    for key in ["sfxVolume", "musicVolume"] {
        if let Some(v) = get(key).and_then(as_finite_number) {
            let rounded = (v * 100.0).round() / 100.0;
            sanitized.insert(key.to_string(), Value::from(rounded.clamp(0.0, 1.0)));
        }
    }
    // 37. lessonProgress
    if let Some(Value::Object(m)) = get("lessonProgress") {
        let mut clean: Map<String, Value> = Map::new();
        for (c_id, val) in m {
            if is_forbidden_key(c_id) {
                continue;
            }
            let Some(o) = val.as_object() else {
                continue;
            };
            if let Some(done) = o.get("done") {
                if done.as_bool().is_none() {
                    continue;
                }
            }
            if let Some(att) = o.get("attempts") {
                match as_finite_number(att) {
                    Some(n) if n >= 0.0 => {}
                    _ => continue,
                }
            }
            if let Some(act) = o.get("attemptedActivities") {
                if !act.is_array() {
                    continue;
                }
            }
            let done = o.get("done").and_then(Value::as_bool).unwrap_or(false);
            let attempts = o
                .get("attempts")
                .and_then(as_finite_number)
                .map(floor_i64)
                .unwrap_or(0);
            let activities: Vec<Value> = o
                .get("attemptedActivities")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| Value::String(s.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            let mut entry: Map<String, Value> = Map::new();
            entry.insert("done".to_string(), Value::Bool(done));
            entry.insert("attempts".to_string(), Value::from(attempts));
            entry.insert("attemptedActivities".to_string(), Value::Array(activities));
            clean.insert(c_id.clone(), Value::Object(entry));
        }
        sanitized.insert("lessonProgress".to_string(), Value::Object(clean));
    }
    // 38. summaries (<= 400 karakter)
    if let Some(Value::Object(m)) = get("summaries") {
        let mut clean: Map<String, Value> = Map::new();
        for (k, v) in m {
            if is_forbidden_key(k) {
                continue;
            }
            if let Some(s) = v.as_str() {
                let clipped: String = s.chars().take(400).collect();
                clean.insert(k.clone(), Value::String(clipped));
            }
        }
        sanitized.insert("summaries".to_string(), Value::Object(clean));
    }
    // 39. taskDone (boolean saja)
    if let Some(Value::Object(m)) = get("taskDone") {
        let mut clean: Map<String, Value> = Map::new();
        for (k, v) in m {
            if is_forbidden_key(k) {
                continue;
            }
            if let Some(b) = v.as_bool() {
                clean.insert(k.clone(), Value::Bool(b));
            }
        }
        sanitized.insert("taskDone".to_string(), Value::Object(clean));
    }
    // 40. reviewQueue (box 0-4, due YYYY-MM-DD)
    if let Some(Value::Object(m)) = get("reviewQueue") {
        let mut clean: Map<String, Value> = Map::new();
        for (item_id, val) in m {
            if is_forbidden_key(item_id) {
                continue;
            }
            let Some(o) = val.as_object() else {
                continue;
            };
            let Some(box_n) = o.get("box").and_then(as_finite_number) else {
                continue;
            };
            let Some(due) = o.get("due").and_then(Value::as_str) else {
                continue;
            };
            if !is_valid_date_key(due) {
                continue;
            }
            let mut entry: Map<String, Value> = Map::new();
            entry.insert(
                "box".to_string(),
                Value::from(floor_i64(box_n).clamp(0, 4)),
            );
            entry.insert("due".to_string(), Value::String(due.trim().to_string()));
            clean.insert(item_id.clone(), Value::Object(entry));
        }
        sanitized.insert("reviewQueue".to_string(), Value::Object(clean));
    }
    // 41. settings (intervalScale 0,5-2, dibulatkan 1 desimal)
    if let Some(Value::Object(raw)) = get("settings") {
        if let Some(scale) = raw.get("intervalScale").and_then(as_finite_number) {
            let clamped = round1(scale).clamp(0.5, 2.0);
            let mut entry: Map<String, Value> = Map::new();
            entry.insert("intervalScale".to_string(), Value::from(clamped));
            sanitized.insert("settings".to_string(), Value::Object(entry));
        }
    }
    // 42. reviewDailyXP (date "" atau YYYY-MM-DD, xp 0..=500, cardsReviewed 0..=500, potionProgress 0..=9)
    if let Some(Value::Object(rd)) = get("reviewDailyXP") {
        let date = rd
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|d| d.is_empty() || is_valid_date_key(d))
            .unwrap_or("")
            .to_string();
        let xp = rd
            .get("xp")
            .and_then(as_finite_number)
            .map(|n| floor_i64(n).clamp(0, 500))
            .unwrap_or(0);
        let cards_reviewed = rd
            .get("cardsReviewed")
            .and_then(as_finite_number)
            .map(|n| floor_i64(n).clamp(0, 500))
            .unwrap_or(0);
        let potion_progress = rd
            .get("potionProgress")
            .and_then(as_finite_number)
            .map(|n| floor_i64(n).clamp(0, 9))
            .unwrap_or(0);
        let mut entry: Map<String, Value> = Map::new();
        entry.insert("date".to_string(), Value::String(date));
        entry.insert("xp".to_string(), Value::from(xp));
        entry.insert("cardsReviewed".to_string(), Value::from(cards_reviewed));
        entry.insert("potionProgress".to_string(), Value::from(potion_progress));
        sanitized.insert("reviewDailyXP".to_string(), Value::Object(entry));
    }
    // 43. reviewMemoryPotions (0..=5)
    if let Some(v) = get("reviewMemoryPotions").and_then(as_finite_number) {
        sanitized.insert(
            "reviewMemoryPotions".to_string(),
            Value::from(floor_i64(v).clamp(0, 5)),
        );
    }
    // 44. dailyQuests (date "" atau YYYY-MM-DD, chunkDone bool, reviewCount 0..=500, battleDone bool, claimedIds dedup allowlist)
    if let Some(Value::Object(dq)) = get("dailyQuests") {
        let date = dq
            .get("date")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|d| d.is_empty() || is_valid_date_key(d))
            .unwrap_or("")
            .to_string();
        let chunk_done = dq.get("chunkDone").and_then(Value::as_bool).unwrap_or(false);
        let review_count = dq
            .get("reviewCount")
            .and_then(as_finite_number)
            .map(|n| floor_i64(n).clamp(0, 500))
            .unwrap_or(0);
        let battle_done = dq
            .get("battleDone")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let claimed_ids = dq
            .get("claimedIds")
            .and_then(Value::as_array)
            .map(|arr| {
                dedup_filtered_strings(arr, |id| matches!(id, "chunk" | "review" | "battle"))
            })
            .unwrap_or_default();
        let mut entry: Map<String, Value> = Map::new();
        entry.insert("date".to_string(), Value::String(date));
        entry.insert("chunkDone".to_string(), Value::Bool(chunk_done));
        entry.insert("reviewCount".to_string(), Value::from(review_count));
        entry.insert("battleDone".to_string(), Value::Bool(battle_done));
        entry.insert("claimedIds".to_string(), Value::Array(claimed_ids));
        sanitized.insert("dailyQuests".to_string(), Value::Object(entry));
    }
    // 45. streakShield ({ lastUsedWeek: null | YYYY-MM-DD })
    if let Some(Value::Object(ss)) = get("streakShield") {
        let last_used = match ss.get("lastUsedWeek") {
            Some(Value::String(s)) if is_valid_date_key(s) => Value::String(s.trim().to_string()),
            _ => Value::Null,
        };
        let mut entry: Map<String, Value> = Map::new();
        entry.insert("lastUsedWeek".to_string(), last_used);
        sanitized.insert("streakShield".to_string(), Value::Object(entry));
    }
    // 46. pomodoro ({ status, mode, topicId, targetMinutes, startedAt, elapsedSeconds })
    if let Some(Value::Object(pm)) = get("pomodoro") {
        let mode = match pm.get("mode").and_then(Value::as_str) {
            Some("break") => "break",
            _ => "focus",
        };
        let mut status = match pm.get("status").and_then(Value::as_str) {
            Some("running") => "running",
            Some("paused") => "paused",
            _ => "idle",
        };
        let topic_id = pm
            .get("topicId")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| is_valid_topic_id(t))
            .unwrap_or("topic-1")
            .to_string();
        let fallback_minutes: i64 = if mode == "break" { 5 } else { 25 };
        let target_minutes = pm
            .get("targetMinutes")
            .and_then(as_finite_number)
            .filter(|n| *n > 0.0)
            .map(|n| floor_i64(n).clamp(5, 60))
            .unwrap_or(fallback_minutes);
        let started_at = if status == "running" {
            match pm
                .get("startedAt")
                .and_then(as_finite_number)
                .map(floor_i64)
                .filter(|ts| *ts > 0)
            {
                Some(ts) => Value::from(ts),
                None => {
                    status = "paused";
                    Value::Null
                }
            }
        } else {
            Value::Null
        };
        let elapsed_seconds = pm
            .get("elapsedSeconds")
            .and_then(as_finite_number)
            .map(|n| floor_i64(n).clamp(0, 10_800))
            .unwrap_or(0);
        let mut entry: Map<String, Value> = Map::new();
        entry.insert("status".to_string(), Value::String(status.to_string()));
        entry.insert("mode".to_string(), Value::String(mode.to_string()));
        entry.insert("topicId".to_string(), Value::String(topic_id));
        entry.insert("targetMinutes".to_string(), Value::from(target_minutes));
        entry.insert("startedAt".to_string(), started_at);
        entry.insert("elapsedSeconds".to_string(), Value::from(elapsed_seconds));
        sanitized.insert("pomodoro".to_string(), Value::Object(entry));
    }
    // 47. performanceMode ("auto" | "low" | "high", invalid -> "auto")
    if let Some(raw_pm) = get("performanceMode") {
        let mode = match raw_pm.as_str() {
            Some("low") => "low",
            Some("high") => "high",
            _ => "auto",
        };
        sanitized.insert("performanceMode".to_string(), Value::String(mode.to_string()));
    }
    // 48. readingFont ("comfortable" | "pixel", invalid -> "comfortable")
    if let Some(raw_rf) = get("readingFont") {
        let font = match raw_rf.as_str() {
            Some("pixel") => "pixel",
            _ => "comfortable",
        };
        sanitized.insert("readingFont".to_string(), Value::String(font.to_string()));
    }

    Ok(sanitized)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, topic: &str, minutes: f64, date: &str, created: i64) -> StudySession {
        StudySession {
            id: id.to_string(),
            topic_id: topic.to_string(),
            duration_minutes: minutes,
            date: date.to_string(),
            note: None,
            source: StudySessionSource::Manual,
            created_at: created,
        }
    }

    #[test]
    fn week_start_is_monday_for_any_weekday() {
        assert_eq!(
            get_week_start_date_key("2026-10-30", "2026-10-30"),
            "2026-10-26"
        );
        assert_eq!(
            get_week_start_date_key("2026-11-01", "2026-11-01"),
            "2026-10-26"
        );
        assert_eq!(
            get_week_start_date_key("2026-10-26", "2026-10-26"),
            "2026-10-26"
        );
    }

    #[test]
    fn last8_weeks_buckets_aggregate_hours() {
        let sessions = vec![
            session("s1", "topic-1", 120.0, "2026-10-30", 1),
            session("s2", "topic-2", 90.0, "2026-10-27", 2),
            session("s3", "topic-1", 180.0, "2026-10-20", 3),
        ];
        let buckets = get_last8_weeks_buckets(&sessions, "2026-10-30");
        assert_eq!(buckets.len(), 8);
        assert_eq!(buckets[7].short_label, "Minggu Ini");
        assert_eq!(buckets[7].total_hours, 3.5);
        assert_eq!(buckets[7].session_count, 2);
        assert_eq!(buckets[6].short_label, "M-1");
        assert_eq!(buckets[6].total_hours, 3.0);
        assert_eq!(buckets[6].session_count, 1);
    }

    #[test]
    fn campfire_stage_scales_0_to_4() {
        assert_eq!(get_campfire_stage(0.0, 9.0).stage, 0);
        assert_eq!(get_campfire_stage(2.0, 9.0).stage, 1);
        assert_eq!(get_campfire_stage(4.5, 9.0).stage, 2);
        assert_eq!(get_campfire_stage(7.5, 9.0).stage, 3);
        assert_eq!(get_campfire_stage(9.0, 9.0).stage, 4);
        assert_eq!(get_campfire_stage(12.0, 9.0).stage, 4);
    }

    #[test]
    fn projected_completion_uses_actual_average_and_ignores_dlc_rooms() {
        let sessions = vec![session("s1", "topic-1", 600.0, "2026-10-30", 1)];
        let proj_empty = calculate_projected_completion(&[], &sessions, 9.0, "2026-10-30");
        assert!(proj_empty.using_actual_average);
        assert_eq!(proj_empty.actual_avg_hours_per_week, 10.0);
        assert!(proj_empty.estimated_weeks_to_finish > 0);

        let dlc_rooms: Vec<String> = (29..=34).map(|i| format!("topic-{i}")).collect();
        let proj_with_dlc =
            calculate_projected_completion(&dlc_rooms, &sessions, 9.0, "2026-10-30");
        assert_eq!(
            proj_with_dlc.remaining_roadmap_weeks,
            proj_empty.remaining_roadmap_weeks
        );
    }

    #[test]
    fn floor7_node_and_allowlist_checks() {
        assert!(is_valid_floor_node_id(7, "topic-29"));
        assert!(is_valid_floor_node_id(7, "topic-34"));
        assert!(is_valid_floor_node_id(7, "boss-7"));
        assert!(!is_valid_floor_node_id(7, "topic-1"));
        assert!(!is_valid_floor_node_id(6, "m1"));

        assert!(is_valid_topic_id("topic-1"));
        assert!(is_valid_topic_id("topic-34"));
        assert!(!is_valid_topic_id("topic-35"));
        assert!(is_valid_boss_id("boss-7"));
        assert!(!is_valid_boss_id("boss-6"));
        assert!(is_valid_spell_id("s34"));
        assert!(!is_valid_spell_id("s35"));
        assert!(is_valid_badge_id("badge-f7"));
        assert!(is_valid_badge_id("badge-1"));
        assert!(is_valid_relic_id("relic-boss-7"));
        assert!(is_valid_relic_id("relic-gq-28"));
        assert!(is_valid_relic_id("relic-m7"));
        assert!(is_valid_relic_id("relic-g8"));
        assert!(!is_valid_relic_id("relic-unknown"));
        assert!(is_valid_tower_step_id("m1s1"));
        assert!(is_valid_tower_step_id("m7s12"));
        assert!(!is_valid_tower_step_id("m8s1"));
        assert!(!is_valid_tower_step_id("tower-1s1"));
    }

    #[test]
    fn validate_save_accepts_valid_and_rejects_broken() {
        let good = serde_json::json!({
            "state": {
                "playerName": "Arsitek Neural",
                "xp": 450,
                "completedRooms": ["topic-1", "topic-6", "topic-29"],
                "weeklyTargetHours": 12
            },
            "version": 1
        })
        .to_string();
        let res = validate_and_parse_save_json(&good).unwrap();
        assert_eq!(res["playerName"], "Arsitek Neural");
        assert_eq!(res["xp"], 450);
        assert_eq!(res["weeklyTargetHours"].as_f64(), Some(12.0));
        assert_eq!(
            res["completedRooms"],
            serde_json::json!(["topic-1", "topic-6", "topic-29"])
        );

        assert!(validate_and_parse_save_json("{ broken json ").is_err());
        assert!(validate_and_parse_save_json("").is_err());
        assert!(validate_and_parse_save_json("{}").is_err());
    }

    #[test]
    fn validate_save_sanitizes_dirty_v21_payload_all_50_fields() {
        let dirty = serde_json::json!({
            "version": 3,
            "state": {
                "playerName": "A".repeat(50),
                "avatarId": "circuit-engineer",
                "xp": 99_999_999,
                "streak": 500_000,
                "weeklyTargetHours": 75.56,
                "completedRooms": ["topic-1", "topic-29", "topic-29", "topic-999"],
                "defeatedBosses": ["boss-1", "boss-7", "boss-6", "boss-7"],
                "completedTowerQuests": ["master-1", "tower-2", "m1", "master-9"],
                "towerSteps": {
                    "master-1": { "m1s1": true, "badStep": true, "__proto__": true },
                    "__proto__": { "m1s2": true }
                },
                "spellsUnlocked": ["s1", "s34", "s99"],
                "badges": ["badge-f1", "badge-f7", "badge-bad"],
                "relics": ["relic-boss-7", "relic-gq-21", "relic-m1", "relic-fake"],
                "summaries": { "t1c1": "S".repeat(500), "badType": 12345, "__proto__": "x" },
                "evidenceNotes": { "21": "E".repeat(400), "badNote": null, "constructor": "bad" },
                "reflections": { "q1": "R".repeat(600), "q2": "Valid reflection", "badRefl": 999 },
                "specialization": "  ".to_string() + &"X".repeat(200),
                "certificateIssuedAt": "C".repeat(100),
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
                "bossProgress": {
                    "7": {
                        "clearedPhases": [3, 1, 3, 25, 0],
                        "potions": 99,
                        "lastVariantByPhase": { "1": 1, "2": 5, "99": 0 },
                        "perksApplied": true
                    },
                    "6": { "clearedPhases": [1], "potions": 2 }
                },
                "dojoDailyXP": { "date": "2026-12-18", "xp": 9999 },
                "reviewDailyXP": { "date": "2026-12-18", "xp": 999, "cardsReviewed": 999, "potionProgress": 25 },
                "reviewMemoryPotions": 12,
                "dailyQuests": {
                    "date": "2026-12-18",
                    "chunkDone": true,
                    "reviewCount": 999,
                    "battleDone": false,
                    "claimedIds": ["chunk", "chunk", "invalid", "review"]
                },
                "streakShield": { "lastUsedWeek": "2026-12-14" },
                "pomodoro": {
                    "status": "running",
                    "mode": "focus",
                    "topicId": "topic-999",
                    "targetMinutes": 90,
                    "startedAt": null,
                    "elapsedSeconds": 99_999
                },
                "performanceMode": "ultra",
                "readingFont": "pixel",
                "crtScanlines": true,
                "unlockedDlcPreview": true,
                "activeFloorId": 7,
                "activeNodeByFloor": {
                    "1": "topic-2",
                    "2": "topic-999",
                    "3": "topic-1",
                    "4": "boss-4",
                    "7": "topic-30"
                }
            }
        })
        .to_string();
        let res = validate_and_parse_save_json(&dirty).unwrap();
        assert_eq!(res["playerName"].as_str().unwrap().chars().count(), 28);
        assert_eq!(res["avatarId"], "tinker");
        assert_eq!(res["xp"], 10_000_000);
        assert_eq!(res["streak"], 100_000);
        assert_eq!(res["weeklyTargetHours"], 60.0);
        assert_eq!(res["completedRooms"], serde_json::json!(["topic-1", "topic-29"]));
        assert_eq!(res["defeatedBosses"], serde_json::json!(["boss-1", "boss-7"]));
        assert_eq!(res["completedTowerQuests"], serde_json::json!(["m1", "m2"]));
        assert_eq!(res["towerSteps"]["m1"]["m1s1"], true);
        assert!(res["towerSteps"]["m1"].get("badStep").is_none());
        assert!(res["towerSteps"].get("__proto__").is_none());
        assert_eq!(res["spellsUnlocked"], serde_json::json!(["s1", "s34"]));
        assert_eq!(res["badges"], serde_json::json!(["badge-f1", "badge-f7"]));
        assert_eq!(
            res["relics"],
            serde_json::json!(["relic-boss-7", "relic-gq-21", "relic-m1"])
        );
        assert_eq!(res["summaries"]["t1c1"].as_str().unwrap().chars().count(), 400);
        assert!(res["summaries"].get("__proto__").is_none());
        assert_eq!(
            res["evidenceNotes"]["21"].as_str().unwrap().chars().count(),
            300
        );
        assert_eq!(
            res["evidenceNotes"]["topic-21"].as_str().unwrap().chars().count(),
            300
        );
        assert!(res["evidenceNotes"].get("constructor").is_none());
        assert_eq!(res["specialization"].as_str().unwrap().chars().count(), 120);
        assert_eq!(res["certificateIssuedAt"].as_str().unwrap().chars().count(), 64);
        assert_eq!(res["bossProgress"]["7"]["clearedPhases"], serde_json::json!([1, 3]));
        assert_eq!(res["bossProgress"]["7"]["potions"], 20);
        assert_eq!(res["bossProgress"]["7"]["lastVariantByPhase"], serde_json::json!({"1": 1}));
        assert_eq!(res["bossProgress"]["7"]["perksApplied"], true);
        assert!(res["bossProgress"].get("6").is_none());
        assert_eq!(res["dojoDailyXP"]["xp"], 1000);
        assert_eq!(res["reviewDailyXP"]["xp"], 500);
        assert_eq!(res["reviewDailyXP"]["cardsReviewed"], 500);
        assert_eq!(res["reviewDailyXP"]["potionProgress"], 9);
        assert_eq!(res["reviewMemoryPotions"], 5);
        assert_eq!(res["dailyQuests"]["reviewCount"], 500);
        assert_eq!(res["dailyQuests"]["claimedIds"], serde_json::json!(["chunk", "review"]));
        assert_eq!(res["streakShield"]["lastUsedWeek"], "2026-12-14");
        // running + null startedAt -> coerced to paused!
        assert_eq!(res["pomodoro"]["status"], "paused");
        assert_eq!(res["pomodoro"]["topicId"], "topic-1");
        assert_eq!(res["pomodoro"]["targetMinutes"], 60);
        assert_eq!(res["pomodoro"]["elapsedSeconds"], 10_800);
        assert_eq!(res["performanceMode"], "auto");
        assert_eq!(res["readingFont"], "pixel");
        assert_eq!(res["crtScanlines"], true);
        assert_eq!(res["unlockedDlcPreview"], true);
        assert_eq!(res["activeFloorId"], 7);
        assert_eq!(res["activeNodeByFloor"]["7"], "topic-30");
        assert!(res["activeNodeByFloor"].get("2").is_none());
        assert_eq!(res["activeNodeByFloor"]["4"], "boss-4");

        // Oversized ditolak.
        let oversized = "x".repeat(1024 * 1024 + 10);
        let err = validate_and_parse_save_json(&oversized).unwrap_err();
        assert!(err.contains("1 MB"));
    }
}

