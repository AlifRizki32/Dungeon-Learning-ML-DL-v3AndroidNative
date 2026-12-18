//! Rumus dan aturan angka permainan — paritas penuh `src/game/formulas.ts` v2.1.0.
//!
//! Semua angka di sini adalah spesifikasi (spec Bagian 3): bila hasil porting
//! berbeda dari angka ini, portingnya yang salah.

use crate::dates;
use dungeon_data::roadmap::{self, TopicItem};

/// XP mengalahkan boss lantai.
pub const BOSS_XP: i64 = 300;
/// XP menyelesaikan satu quest Menara Master.
pub const TOWER_QUEST_XP: i64 = 150;

/// Tabel gelar petualang v2.1.0 (ambang level minimum -> gelar Bahasa Indonesia).
pub const LEVEL_TITLES: &[(i64, &str)] = &[
    (1, "Penjelajah Angka"),
    (3, "Pembaca Rumus"),
    (5, "Pengukir Matriks"),
    (6, "Pelatih Model Klasik"),
    (8, "Neural Knight"),
    (10, "Arsitek Edge"),
    (11, "Penjaga Guild"),
    (12, "Grandmaster ML/DL"),
];

/// XP ruangan = round(((min + max) / 2) * 50).
pub fn calculate_room_xp(min_weeks: u32, max_weeks: u32) -> i64 {
    (((min_weeks as f64 + max_weeks as f64) / 2.0) * 50.0).round() as i64
}

/// XP yang dibutuhkan untuk mencapai level L = 60 * (L - 1)^2.
/// L1 = 0, L2 = 60, L3 = 240, L10 = 4860.
pub fn xp_required_for_level(level: i64) -> i64 {
    if level <= 1 {
        0
    } else {
        60 * (level - 1).pow(2)
    }
}

/// Level saat ini dari total XP (tanpa batas level).
pub fn calculate_level_from_xp(xp: i64) -> i64 {
    if xp <= 0 {
        1
    } else {
        ((xp as f64 / 60.0).sqrt().floor() as i64) + 1
    }
}

/// Gelar per level v2.1.0:
/// Lv1-2 "Penjelajah Angka", Lv3-4 "Pembaca Rumus", Lv5 "Pengukir Matriks",
/// Lv6-7 "Pelatih Model Klasik", Lv8-9 "Neural Knight", Lv10 "Arsitek Edge",
/// Lv11 "Penjaga Guild", Lv12+ "Grandmaster ML/DL".
pub fn get_title_for_level(level: i64) -> &'static str {
    for &(min_level, title) in LEVEL_TITLES.iter().rev() {
        if level >= min_level {
            return title;
        }
    }
    LEVEL_TITLES[0].1
}

/// Kemajuan level pemain.
#[derive(Debug, Clone, PartialEq)]
pub struct LevelProgress {
    pub level: i64,
    pub title: &'static str,
    pub current_level_xp: i64,
    pub next_level_xp: i64,
    pub xp_in_current_level: i64,
    pub xp_needed_for_next_level: i64,
    pub progress_percent: i64,
}

pub fn get_level_progress(xp: i64) -> LevelProgress {
    let safe_xp = xp.max(0);
    let level = calculate_level_from_xp(safe_xp);
    let current_level_xp = xp_required_for_level(level);
    let next_level_xp = xp_required_for_level(level + 1);
    let xp_in_current_level = safe_xp - current_level_xp;
    let xp_needed_for_next_level = next_level_xp - current_level_xp;
    let progress_percent = if xp_needed_for_next_level > 0 {
        (((xp_in_current_level as f64 / xp_needed_for_next_level as f64) * 100.0).round()
            as i64)
            .clamp(0, 100)
    } else {
        100
    };
    LevelProgress {
        level,
        title: get_title_for_level(level),
        current_level_xp,
        next_level_xp,
        xp_in_current_level,
        xp_needed_for_next_level,
        progress_percent,
    }
}

/// Buka-kunci lantai (termasuk opsi pratinjau bebas Lantai 7 DLC):
/// - Lantai 1 dan 5 (Guild Hall) terbuka sejak awal.
/// - Lantai 2-4 terbuka setelah boss lantai sebelumnya kalah (`boss-1..boss-3`).
/// - Lantai 6 (Menara Master) terbuka setelah **kelima boss inti** (`boss-1..boss-5`) kalah.
///   Lantai 7 (`boss-7`) TIDAK pernah memblokir Lantai 4 maupun Lantai 6.
/// - Lantai 7 (Ekspansi GenAI & Agen — DLC opsional) terbuka bila
///   `free_explore_dlc == true` ATAU `boss-3` sudah dikalahkan.
pub fn is_floor_unlocked_with_dlc(
    floor_id: u32,
    defeated_bosses: &[String],
    free_explore_dlc: bool,
) -> bool {
    match floor_id {
        1 | 5 => true,
        2 => defeated_bosses.iter().any(|b| b == "boss-1"),
        3 => defeated_bosses.iter().any(|b| b == "boss-2"),
        4 => defeated_bosses.iter().any(|b| b == "boss-3"),
        6 => roadmap::core_boss_ids()
            .iter()
            .all(|id| defeated_bosses.iter().any(|b| b == id)),
        7 => free_explore_dlc || defeated_bosses.iter().any(|b| b == "boss-3"),
        _ => false,
    }
}

/// Buka-kunci lantai tanpa pratinjau bebas DLC (`free_explore_dlc = false`).
pub fn is_floor_unlocked(floor_id: u32, defeated_bosses: &[String]) -> bool {
    is_floor_unlocked_with_dlc(floor_id, defeated_bosses, false)
}

/// Buka-kunci ruangan (mendukung opsi `free_explore_dlc` untuk Lantai 7):
/// - Lantai harus terbuka.
/// - Topik `parallel` (Topik 6 di Lantai 1, Topik 21-28 di Lantai 5)
///   terbuka sejak awal lantainya.
/// - Topik sekuensial terbuka bila topik non-paralel sebelumnya selesai.
pub fn is_room_unlocked_with_dlc(
    topic: &TopicItem,
    floor_topics: &[TopicItem],
    completed_rooms: &[String],
    defeated_bosses: &[String],
    free_explore_dlc: bool,
) -> bool {
    if !is_floor_unlocked_with_dlc(topic.floor_id, defeated_bosses, free_explore_dlc) {
        return false;
    }
    if topic.parallel {
        return true;
    }
    let sequential: Vec<&TopicItem> = floor_topics.iter().filter(|t| !t.parallel).collect();
    let idx = match sequential.iter().position(|t| t.id == topic.id) {
        Some(i) => i,
        None => return false,
    };
    if idx == 0 {
        return true;
    }
    let prev = sequential[idx - 1];
    completed_rooms.iter().any(|r| r == &prev.id)
}

/// Buka-kunci ruangan tanpa pratinjau bebas DLC.
pub fn is_room_unlocked(
    topic: &TopicItem,
    floor_topics: &[TopicItem],
    completed_rooms: &[String],
    defeated_bosses: &[String],
) -> bool {
    is_room_unlocked_with_dlc(topic, floor_topics, completed_rooms, defeated_bosses, false)
}

/// Boss terbuka bila lantainya terbuka dan semua ruangan lantainya selesai.
pub fn is_boss_unlocked_with_dlc(
    floor_id: u32,
    floor_topics: &[TopicItem],
    completed_rooms: &[String],
    defeated_bosses: &[String],
    free_explore_dlc: bool,
) -> bool {
    if !is_floor_unlocked_with_dlc(floor_id, defeated_bosses, free_explore_dlc) {
        return false;
    }
    floor_topics
        .iter()
        .all(|t| completed_rooms.iter().any(|r| r == &t.id))
}

/// Boss terbuka tanpa pratinjau bebas DLC.
pub fn is_boss_unlocked(
    floor_id: u32,
    floor_topics: &[TopicItem],
    completed_rooms: &[String],
    defeated_bosses: &[String],
) -> bool {
    is_boss_unlocked_with_dlc(floor_id, floor_topics, completed_rooms, defeated_bosses, false)
}

/// Hasil perhitungan streak: (streak_baru, tanggal_aktif_terakhir).
///
/// Streak dasar tanpa perisai: +1 per hari kalender lokal berturut-turut;
/// reset ke 1 bila ada hari yang terlewat. `today_key` dipasok pemanggil
/// (core tidak membaca jam sistem).
pub fn compute_next_streak(
    current_streak: i64,
    last_active_date: Option<&str>,
    today_key: &str,
) -> (i64, String) {
    let last = match last_active_date {
        None => return (1, today_key.to_string()),
        Some(d) => d,
    };
    match dates::diff_days(last, today_key) {
        Some(0) => (current_streak.max(1), today_key.to_string()),
        Some(1) => (current_streak.max(0) + 1, today_key.to_string()),
        // Terlewat >= 1 hari, atau kunci tanggal tidak valid / jam mundur:
        // reset ke 1 untuk aktivitas hari ini (sama seperti v2).
        _ => (1, today_key.to_string()),
    }
}

/// Streak yang ditampilkan (tanpa perisai): 0 bila jeda dari aktivitas terakhir > 1 hari.
pub fn get_display_streak(
    current_streak: i64,
    last_active_date: Option<&str>,
    today_key: &str,
) -> i64 {
    let last = match last_active_date {
        None => return 0,
        Some(d) => d,
    };
    if current_streak <= 0 {
        return 0;
    }
    match dates::diff_days(last, today_key) {
        Some(0) | Some(1) => current_streak,
        _ => 0,
    }
}

/// Hasil perhitungan streak dengan Perisai Streak Mingguan (Weekly Streak Shield v2.1.0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreakShieldResult {
    pub streak: i64,
    pub last_active_date: String,
    pub shield_consumed: bool,
    pub last_used_week: Option<String>,
}

/// Apakah Perisai Streak Mingguan masih tersedia pada minggu ISO `today_key`
/// (maksimal 1× per minggu Senin–Minggu).
pub fn is_streak_shield_available(today_key: &str, last_used_week: Option<&str>) -> bool {
    let current_week_key =
        dates::monday_of_week(today_key).unwrap_or_else(|| today_key.to_string());
    last_used_week != Some(current_week_key.as_str())
}

/// Menghitung streak baru dengan Perisai Streak Mingguan v2.1.0:
/// - Dasar: melindungi jeda 1 hari bolos (`day_diff <= 2`) jika `current_streak >= 2`.
/// - Dengan relik pelindung (`relic-boss-5` / `relic-gq-25` / `relic-m5`):
///   melindungi jeda 2 hari bolos (`day_diff <= 3`) jika `current_streak >= 1`.
/// - Perisai hanya bisa dipakai 1× per minggu kalender (Senin–Minggu).
pub fn compute_next_streak_with_shield(
    current_streak: i64,
    last_active_date: Option<&str>,
    today_key: &str,
    last_used_week: Option<&str>,
    has_relic_shield: bool,
) -> StreakShieldResult {
    let prev_used = last_used_week.map(str::to_string);
    let Some(last) = last_active_date else {
        return StreakShieldResult {
            streak: 1,
            last_active_date: today_key.to_string(),
            shield_consumed: false,
            last_used_week: prev_used,
        };
    };

    match dates::diff_days(last, today_key) {
        Some(0) => StreakShieldResult {
            streak: current_streak.max(1),
            last_active_date: today_key.to_string(),
            shield_consumed: false,
            last_used_week: prev_used,
        },
        Some(1) => StreakShieldResult {
            streak: current_streak.max(0) + 1,
            last_active_date: today_key.to_string(),
            shield_consumed: false,
            last_used_week: prev_used,
        },
        Some(day_diff) if day_diff > 1 => {
            let current_week_key =
                dates::monday_of_week(today_key).unwrap_or_else(|| today_key.to_string());
            let shield_available = last_used_week != Some(current_week_key.as_str());
            let max_protected_gap = if has_relic_shield { 3 } else { 2 };
            let min_streak = if has_relic_shield { 1 } else { 2 };
            if shield_available && day_diff <= max_protected_gap && current_streak >= min_streak {
                StreakShieldResult {
                    streak: current_streak + 1,
                    last_active_date: today_key.to_string(),
                    shield_consumed: true,
                    last_used_week: Some(current_week_key),
                }
            } else {
                StreakShieldResult {
                    streak: 1,
                    last_active_date: today_key.to_string(),
                    shield_consumed: false,
                    last_used_week: prev_used,
                }
            }
        }
        _ => StreakShieldResult {
            streak: 1,
            last_active_date: today_key.to_string(),
            shield_consumed: false,
            last_used_week: prev_used,
        },
    }
}

/// Streak yang ditampilkan dengan memperhitungkan Perisai Streak Mingguan v2.1.0:
/// tetap menampilkan `current_streak` bila jeda masih terlindungi oleh perisai
/// yang tersedia pada minggu `today_key`.
pub fn get_display_streak_with_shield(
    current_streak: i64,
    last_active_date: Option<&str>,
    today_key: &str,
    last_used_week: Option<&str>,
    has_relic_shield: bool,
) -> i64 {
    let Some(last) = last_active_date else {
        return 0;
    };
    if current_streak <= 0 {
        return 0;
    }
    match dates::diff_days(last, today_key) {
        Some(0) | Some(1) => current_streak,
        Some(day_diff) if day_diff > 1 => {
            let current_week_key =
                dates::monday_of_week(today_key).unwrap_or_else(|| today_key.to_string());
            let shield_available = last_used_week != Some(current_week_key.as_str());
            let max_protected_gap = if has_relic_shield { 3 } else { 2 };
            let min_streak = if has_relic_shield { 1 } else { 2 };
            if shield_available && day_diff <= max_protected_gap && current_streak >= min_streak {
                current_streak
            } else {
                0
            }
        }
        _ => 0,
    }
}

/// Minggu roadmap yang sudah ditaklukkan.
#[derive(Debug, Clone, PartialEq)]
pub struct WeeksConquered {
    pub conquered_min: u32,
    pub conquered_max: u32,
    pub raw_total_min: u32,
    pub raw_total_max: u32,
    pub effective_conquered_min: u32,
    pub effective_conquered_max: u32,
    pub effective_total_min: u32,
    pub effective_total_max: u32,
    pub percent_conquered: u32,
}

/// Minggu ditaklukkan vs total estimasi inti (mentah 79-104, efektif 66-88).
/// Secara ketat hanya menghitung 28 topik inti (Lantai 1–5); Lantai 7 DLC
/// tidak pernah menggelembungkan total minggu atau persentase roadmap inti.
pub fn calculate_weeks_conquered(completed_rooms: &[String]) -> WeeksConquered {
    let mut conquered_min: u32 = 0;
    let mut conquered_max: u32 = 0;
    for topic in roadmap::all_topics() {
        if completed_rooms.iter().any(|r| r == &topic.id) {
            conquered_min += topic.weeks.min;
            conquered_max += topic.weeks.max;
        }
    }
    let raw_total_min: u32 = roadmap::floors().iter().map(|f| f.weeks.min).sum();
    let raw_total_max: u32 = roadmap::floors().iter().map(|f| f.weeks.max).sum();
    let ratio_min = if raw_total_min > 0 {
        conquered_min as f64 / raw_total_min as f64
    } else {
        0.0
    };
    let ratio_max = if raw_total_max > 0 {
        conquered_max as f64 / raw_total_max as f64
    } else {
        0.0
    };
    let effective_conquered_min = (ratio_min * 66.0).round() as u32;
    let effective_conquered_max = (ratio_max * 88.0).round() as u32;
    let percent_conquered = (((conquered_min + conquered_max) as f64
        / (raw_total_min + raw_total_max) as f64)
        * 100.0)
        .round() as u32;
    WeeksConquered {
        conquered_min,
        conquered_max,
        raw_total_min,
        raw_total_max,
        effective_conquered_min,
        effective_conquered_max,
        effective_total_min: 66,
        effective_total_max: 88,
        percent_conquered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_xp_formula() {
        // Port formulas.test.ts: round(((min + max) / 2) * 50).
        assert_eq!(calculate_room_xp(1, 2), 75);
        assert_eq!(calculate_room_xp(3, 4), 175);
        assert_eq!(calculate_room_xp(4, 5), 225);
        assert_eq!(calculate_room_xp(3, 3), 150);
        assert_eq!(calculate_room_xp(6, 8), 350);
        assert_eq!(BOSS_XP, 300);
        assert_eq!(TOWER_QUEST_XP, 150);
    }

    #[test]
    fn level_xp_threshold_formula() {
        assert_eq!(xp_required_for_level(1), 0);
        assert_eq!(xp_required_for_level(2), 60);
        assert_eq!(xp_required_for_level(3), 240);
        assert_eq!(xp_required_for_level(4), 540);
        assert_eq!(xp_required_for_level(10), 4860);

        assert_eq!(calculate_level_from_xp(0), 1);
        assert_eq!(calculate_level_from_xp(59), 1);
        assert_eq!(calculate_level_from_xp(60), 2);
        assert_eq!(calculate_level_from_xp(239), 2);
        assert_eq!(calculate_level_from_xp(240), 3);
        assert_eq!(calculate_level_from_xp(4860), 10);
    }

    #[test]
    fn titles_match_v21_indonesian_level_brackets() {
        assert_eq!(get_title_for_level(0), "Penjelajah Angka");
        assert_eq!(get_title_for_level(1), "Penjelajah Angka");
        assert_eq!(get_title_for_level(2), "Penjelajah Angka");
        assert_eq!(get_title_for_level(3), "Pembaca Rumus");
        assert_eq!(get_title_for_level(4), "Pembaca Rumus");
        assert_eq!(get_title_for_level(5), "Pengukir Matriks");
        assert_eq!(get_title_for_level(6), "Pelatih Model Klasik");
        assert_eq!(get_title_for_level(7), "Pelatih Model Klasik");
        assert_eq!(get_title_for_level(8), "Neural Knight");
        assert_eq!(get_title_for_level(9), "Neural Knight");
        assert_eq!(get_title_for_level(10), "Arsitek Edge");
        assert_eq!(get_title_for_level(11), "Penjaga Guild");
        assert_eq!(get_title_for_level(12), "Grandmaster ML/DL");
        assert_eq!(get_title_for_level(20), "Grandmaster ML/DL");
    }

    #[test]
    fn parallel_sequential_and_floor7_dlc_unlock_rules() {
        let floors = roadmap::floors();
        let floor1 = &floors[0];
        let floor5 = &floors[4];
        let dlc = roadmap::dlc_floor();

        assert!(is_floor_unlocked(1, &[]));
        assert!(!is_floor_unlocked(2, &[]));
        assert!(is_floor_unlocked(5, &[]));
        assert!(!is_floor_unlocked(6, &[]));
        assert!(!is_floor_unlocked(7, &[]));

        // Lantai 7 DLC terbuka via free_explore_dlc atau boss-3, dan TIDAK memblokir F4/F6.
        assert!(is_floor_unlocked_with_dlc(7, &[], true));
        assert!(is_floor_unlocked_with_dlc(7, &["boss-3".to_string()], false));
        assert!(!is_floor_unlocked_with_dlc(4, &["boss-7".to_string()], true));
        assert!(is_floor_unlocked_with_dlc(4, &["boss-3".to_string()], false));

        let no_rooms: Vec<String> = vec![];
        let no_bosses: Vec<String> = vec![];
        // Topik 1 (sekuensial pertama) dan Topik 6 (paralel) terbuka di awal.
        assert!(is_room_unlocked(
            &floor1.topics[0],
            &floor1.topics,
            &no_rooms,
            &no_bosses
        ));
        assert!(!is_room_unlocked(
            &floor1.topics[1],
            &floor1.topics,
            &no_rooms,
            &no_bosses
        ));
        assert!(is_room_unlocked(
            &floor1.topics[5],
            &floor1.topics,
            &no_rooms,
            &no_bosses
        ));
        // Menyelesaikan Topik 1 membuka Topik 2.
        assert!(is_room_unlocked(
            &floor1.topics[1],
            &floor1.topics,
            &["topic-1".to_string()],
            &no_bosses
        ));
        // Semua 8 Guild Quest Lantai 5 terbuka sejak awal.
        for gq in &floor5.topics {
            assert!(is_room_unlocked(gq, &floor5.topics, &no_rooms, &no_bosses));
        }
        // Lantai 7 DLC: topic-29 terbuka saat free_explore_dlc=true; topic-30 setelah topic-29.
        assert!(!is_room_unlocked_with_dlc(
            &dlc.topics[0],
            &dlc.topics,
            &no_rooms,
            &no_bosses,
            false
        ));
        assert!(is_room_unlocked_with_dlc(
            &dlc.topics[0],
            &dlc.topics,
            &no_rooms,
            &no_bosses,
            true
        ));
        assert!(!is_room_unlocked_with_dlc(
            &dlc.topics[1],
            &dlc.topics,
            &no_rooms,
            &no_bosses,
            true
        ));
        assert!(is_room_unlocked_with_dlc(
            &dlc.topics[1],
            &dlc.topics,
            &["topic-29".to_string()],
            &no_bosses,
            true
        ));
        let all_dlc_rooms: Vec<String> = (29..=34).map(|i| format!("topic-{i}")).collect();
        assert!(is_boss_unlocked_with_dlc(
            7,
            &dlc.topics,
            &all_dlc_rooms,
            &no_bosses,
            true
        ));

        // Boss 1 terbuka hanya bila keenam topik Lantai 1 selesai.
        let five: Vec<String> = (1..=5).map(|i| format!("topic-{i}")).collect();
        assert!(!is_boss_unlocked(1, &floor1.topics, &five, &no_bosses));
        let six: Vec<String> = (1..=6).map(|i| format!("topic-{i}")).collect();
        assert!(is_boss_unlocked(1, &floor1.topics, &six, &no_bosses));

        // Lantai 6 terbuka hanya bila kelima boss inti kalah (tanpa butuh boss-7!).
        let core_bosses: Vec<String> = (1..=5).map(|i| format!("boss-{i}")).collect();
        assert!(is_floor_unlocked_with_dlc(6, &core_bosses, false));
        // Boss-7 tidak bisa menggantikan salah satu boss inti.
        let missing_b5_with_b7: Vec<String> = ["boss-1", "boss-2", "boss-3", "boss-4", "boss-7"]
            .into_iter()
            .map(String::from)
            .collect();
        assert!(!is_floor_unlocked_with_dlc(6, &missing_b5_with_b7, true));
    }

    #[test]
    fn streak_increments_resets_and_weekly_shield_protects() {
        let (s1, last1) = compute_next_streak(0, None, "2026-10-28");
        assert_eq!(s1, 1);
        let (s1_same, _) = compute_next_streak(s1, Some(&last1), "2026-10-28");
        assert_eq!(s1_same, 1);
        let (s2, last2) = compute_next_streak(s1, Some(&last1), "2026-10-29");
        assert_eq!(s2, 2);
        assert_eq!(get_display_streak(s2, Some(&last2), "2026-10-31"), 0);
        let (s_reset, _) = compute_next_streak(s2, Some(&last2), "2026-10-31");
        assert_eq!(s_reset, 1);

        // Perisai dasar: melindungi jeda 1 hari bolos (day_diff = 2) bila streak >= 2.
        // 2026-10-28 (Rabu) -> terlewat 29 -> aktif 2026-10-30 (Jumat, minggu Senin 2026-10-26).
        assert_eq!(
            get_display_streak_with_shield(3, Some("2026-10-28"), "2026-10-30", None, false),
            3
        );
        let shielded =
            compute_next_streak_with_shield(3, Some("2026-10-28"), "2026-10-30", None, false);
        assert_eq!(shielded.streak, 4);
        assert!(shielded.shield_consumed);
        assert_eq!(shielded.last_used_week.as_deref(), Some("2026-10-26"));

        // Perisai dasar menolak streak == 1 (min_streak = 2) dan menolak jeda 2 hari bolos (day_diff = 3).
        let low_streak =
            compute_next_streak_with_shield(1, Some("2026-10-28"), "2026-10-30", None, false);
        assert_eq!(low_streak.streak, 1);
        assert!(!low_streak.shield_consumed);
        let two_day_miss_no_relic =
            compute_next_streak_with_shield(5, Some("2026-10-28"), "2026-10-31", None, false);
        assert_eq!(two_day_miss_no_relic.streak, 1);
        assert!(!two_day_miss_no_relic.shield_consumed);

        // Sudah terpakai pada minggu yang sama -> tidak melindungi lagi di minggu itu.
        assert!(!is_streak_shield_available("2026-11-01", Some("2026-10-26")));
        assert_eq!(
            get_display_streak_with_shield(
                4,
                Some("2026-10-30"),
                "2026-11-01",
                Some("2026-10-26"),
                false
            ),
            0
        );
        let already_used = compute_next_streak_with_shield(
            4,
            Some("2026-10-30"),
            "2026-11-01",
            Some("2026-10-26"),
            false,
        );
        assert_eq!(already_used.streak, 1);
        assert!(!already_used.shield_consumed);

        // Minggu baru (Senin 2026-11-02): perisai tersedia lagi!
        assert!(is_streak_shield_available("2026-11-02", Some("2026-10-26")));

        // Dengan relik pelindung: melindungi jeda 2 hari bolos (day_diff = 3) dan min_streak = 1!
        assert_eq!(
            get_display_streak_with_shield(1, Some("2026-10-28"), "2026-10-31", None, true),
            1
        );
        let relic_shielded =
            compute_next_streak_with_shield(1, Some("2026-10-28"), "2026-10-31", None, true);
        assert_eq!(relic_shielded.streak, 2);
        assert!(relic_shielded.shield_consumed);
        assert_eq!(relic_shielded.last_used_week.as_deref(), Some("2026-10-26"));

        // Jeda 3 hari bolos (day_diff = 4) tetap reset meski punya relik.
        let too_long =
            compute_next_streak_with_shield(5, Some("2026-10-28"), "2026-11-01", None, true);
        assert_eq!(too_long.streak, 1);
        assert!(!too_long.shield_consumed);
    }

    #[test]
    fn roadmap_data_integrity_excludes_dlc_floor7_from_core_weeks() {
        let core_all: Vec<String> = roadmap::all_topics().iter().map(|t| t.id.clone()).collect();
        assert_eq!(core_all.len(), 28);
        let weeks = calculate_weeks_conquered(&core_all);
        assert_eq!(weeks.conquered_min, 79);
        assert_eq!(weeks.conquered_max, 104);
        assert_eq!(weeks.effective_total_min, 66);
        assert_eq!(weeks.effective_total_max, 88);
        assert_eq!(weeks.percent_conquered, 100);

        // Hanya ruangan DLC selesai: 0 minggu inti.
        let dlc_only: Vec<String> = (29..=34).map(|i| format!("topic-{i}")).collect();
        let weeks_dlc_only = calculate_weeks_conquered(&dlc_only);
        assert_eq!(weeks_dlc_only.conquered_min, 0);
        assert_eq!(weeks_dlc_only.conquered_max, 0);
        assert_eq!(weeks_dlc_only.percent_conquered, 0);

        // Semua 28 inti + 6 DLC: tetap 79-104 raw / 66-88 efektif / 100%.
        let mut combined = core_all;
        combined.extend(dlc_only);
        let weeks_combined = calculate_weeks_conquered(&combined);
        assert_eq!(weeks_combined, weeks);
    }
}

