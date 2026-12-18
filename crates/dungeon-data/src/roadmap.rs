//! Model serde untuk roadmap v2.1.0 (`src/data/roadmap.ts`).
//!
//! `roadmap.ts` adalah modul TypeScript, bukan JSON. Isinya dikonversi secara
//! mekanis menjadi `assets/roadmap.json` (Node: import + `JSON.stringify`,
//! tanpa perubahan isi) lalu dimuat di sini dengan serde. Konten tidak ditulis
//! ulang; seluruh teks v2.1.0 dipertahankan verbatim.
//!
//! Turunan (`ALL_TOPICS`, `ALL_FLOORS_WITH_DLC`, relik, badge) dihitung di Rust
//! seperti di v2.1.0 (`FLOORS.flatMap(...)`), bukan disalin sebagai data.
//! `DLC_FLOOR` (Lantai 7: Sayap GenAI & Agen) sengaja dipisah dari `FLOORS`
//! agar total 5 lantai inti / 28 topik inti / 79–104 minggu mentah / 66–88
//! minggu efektif tidak pernah menggelembung.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// ID kanonis 7 quest Menara Master (Lantai 6).
pub const CANONICAL_TOWER_QUEST_IDS: [&str; 7] = ["m1", "m2", "m3", "m4", "m5", "m6", "m7"];

/// Menormalkan ID quest Menara Master legacy (`master-1..7`, `tower-1..7`)
/// maupun kanonis (`m1..m7`) menjadi ID kanonis `"m1"`..`"m7"`.
pub fn normalize_tower_quest_id(raw_id: &str) -> Option<&'static str> {
    match raw_id.trim().to_ascii_lowercase().as_str() {
        "m1" | "master-1" | "tower-1" => Some("m1"),
        "m2" | "master-2" | "tower-2" => Some("m2"),
        "m3" | "master-3" | "tower-3" => Some("m3"),
        "m4" | "master-4" | "tower-4" => Some("m4"),
        "m5" | "master-5" | "tower-5" => Some("m5"),
        "m6" | "master-6" | "tower-6" => Some("m6"),
        "m7" | "master-7" | "tower-7" => Some("m7"),
        _ => None,
    }
}

/// Rentang minggu estimasi sebuah topik/lantai.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeeksRange {
    pub min: u32,
    pub max: u32,
}

/// Relik (hadiah boss lantai atau Guild Quest).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelicItem {
    pub id: String,
    pub name: String,
    pub source: String,
    #[serde(rename = "iconType")]
    pub icon_type: String,
    pub description: String,
}

/// Lencana (badge) boss lantai.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BadgeItem {
    pub id: String,
    pub name: String,
    pub description: String,
}

/// Satu topik (ruangan) di roadmap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicItem {
    pub id: String,
    pub number: u32,
    #[serde(rename = "floorId")]
    pub floor_id: u32,
    pub name: String,
    pub scope: String,
    pub weeks: WeeksRange,
    #[serde(rename = "understandingSign")]
    pub understanding_sign: String,
    pub parallel: bool,
    #[serde(rename = "parallelNote", default)]
    pub parallel_note: Option<String>,
    /// Lantai rujukan paralel untuk Guild Quest Lantai 5 (`topic-21..28`).
    #[serde(rename = "recommendedFloor", default)]
    pub recommended_floor: Option<u32>,
    #[serde(rename = "monsterName")]
    pub monster_name: String,
    pub flavor: String,
    #[serde(default)]
    pub relic: Option<RelicItem>,
}

/// Boss satu lantai.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossItem {
    pub id: String,
    #[serde(rename = "floorId")]
    pub floor_id: u32,
    pub name: String,
    pub title: String,
    #[serde(rename = "spriteType")]
    pub sprite_type: String,
    pub challenge: String,
    pub badge: BadgeItem,
    pub relic: RelicItem,
}

/// Satu lantai (fase) roadmap (Lantai 1–5 inti atau Lantai 7 DLC opsional).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorItem {
    pub id: u32,
    #[serde(rename = "floorNumber")]
    pub floor_number: u32,
    #[serde(rename = "phaseTitle")]
    pub phase_title: String,
    #[serde(rename = "shortTitle")]
    pub short_title: String,
    pub subtitle: String,
    pub weeks: WeeksRange,
    #[serde(rename = "monsterFamily")]
    pub monster_family: String,
    #[serde(rename = "monsterType")]
    pub monster_type: String,
    #[serde(rename = "themeColor")]
    pub theme_color: String,
    #[serde(rename = "isGuildHall")]
    pub is_guild_hall: bool,
    /// `true` untuk lantai DLC opsional (Lantai 7: Sayap GenAI & Agen).
    #[serde(default)]
    pub optional: bool,
    #[serde(rename = "parallelTag", default)]
    pub parallel_tag: Option<String>,
    pub boss: BossItem,
    pub topics: Vec<TopicItem>,
}

/// Satu quest Road to Master (Lantai 6, versi roadmap; ID kanonis `m1..m7`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TowerQuest {
    pub id: String,
    pub number: u32,
    pub title: String,
    pub description: String,
    pub relic: String,
    pub references: Vec<String>,
    pub xp: u32,
}

/// Lantai 6: Menara Master (versi roadmap; konten lengkap ada di `content.rs`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TowerFloor {
    pub id: u32,
    #[serde(rename = "floorNumber")]
    pub floor_number: u32,
    pub title: String,
    pub subtitle: String,
    #[serde(rename = "unverifiedLinksNote")]
    pub unverified_links_note: String,
    #[serde(rename = "guardianName")]
    pub guardian_name: String,
    pub quests: Vec<TowerQuest>,
}

/// Satu avatar yang bisa dipilih pemain.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Avatar {
    pub id: String,
    pub name: String,
    pub role: String,
    pub color: String,
}

/// Asumsi estimasi waktu roadmap (teks apa adanya dari v2.1.0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoadmapAssumptions {
    #[serde(rename = "summaryShort")]
    pub summary_short: String,
    #[serde(rename = "totalBeforeOverlap")]
    pub total_before_overlap: TotalLabel,
    #[serde(rename = "totalAfterPythonParallel")]
    pub total_after_python_parallel: TotalLabel,
    #[serde(rename = "totalEffective")]
    pub total_effective: EffectiveTotal,
    pub disclaimer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TotalLabel {
    pub min: u32,
    pub max: u32,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EffectiveTotal {
    pub min: u32,
    pub max: u32,
    #[serde(rename = "monthsMin")]
    pub months_min: u32,
    #[serde(rename = "monthsMax")]
    pub months_max: u32,
    #[serde(rename = "hoursPerWeek")]
    pub hours_per_week: String,
    pub label: String,
}

/// Akar `assets/roadmap.json` (konversi mekanis `roadmap.ts` v2.1.0).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Roadmap {
    #[serde(rename = "ROADMAP_ASSUMPTIONS")]
    pub assumptions: RoadmapAssumptions,
    #[serde(rename = "AVATARS")]
    pub avatars: Vec<Avatar>,
    #[serde(rename = "FLOORS")]
    pub floors: Vec<FloorItem>,
    #[serde(rename = "DLC_FLOOR")]
    pub dlc_floor: FloorItem,
    #[serde(rename = "TOWER_FLOOR")]
    pub tower_floor: TowerFloor,
}

static ROADMAP: OnceLock<Roadmap> = OnceLock::new();

/// Memuat roadmap dari aset yang dibundel (di-parse sekali, lalu dipakai ulang).
///
/// Panic hanya bila aset bundel rusak — aset ini diverifikasi oleh tes
/// `dungeon-data` (`roadmap_parses_and_counts_match_v2`).
pub fn roadmap() -> &'static Roadmap {
    ROADMAP.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/roadmap.json"))
            .expect("assets/roadmap.json rusak: tidak bisa di-parse")
    })
}

/// Semua 5 lantai inti (Lantai 1–5; TIDAK termasuk Lantai 7 DLC agar rumus
/// inti 66–88 minggu efektif & 28 topik inti tetap utuh).
pub fn floors() -> &'static [FloorItem] {
    &roadmap().floors
}

/// Lantai 7 DLC opsional ("Sayap GenAI & Agen", Topik 29–34 + Boss 7).
pub fn dlc_floor() -> &'static FloorItem {
    &roadmap().dlc_floor
}

/// Seluruh lantai dungeon termasuk Lantai 7 DLC opsional (Lantai 1–5 + 7).
pub fn all_floors_with_dlc() -> Vec<&'static FloorItem> {
    let mut all: Vec<&'static FloorItem> = floors().iter().collect();
    all.push(dlc_floor());
    all
}

/// Lantai berdasarkan id (1–5 inti atau 7 DLC), `None` untuk selain itu (termasuk 6).
pub fn floor(floor_id: u32) -> Option<&'static FloorItem> {
    if let Some(core) = floors().iter().find(|f| f.id == floor_id) {
        return Some(core);
    }
    let dlc = dlc_floor();
    if dlc.id == floor_id {
        Some(dlc)
    } else {
        None
    }
}

/// Semua 28 topik inti (Lantai 1–5), urutan sama seperti `ALL_TOPICS` v2.1.0.
pub fn all_topics() -> Vec<&'static TopicItem> {
    floors().iter().flat_map(|f| f.topics.iter()).collect()
}

/// Semua 34 topik termasuk Lantai 7 DLC (28 inti + 6 DLC), urutan sama seperti
/// `ALL_TOPICS_WITH_DLC` v2.1.0.
pub fn all_topics_with_dlc() -> Vec<&'static TopicItem> {
    all_floors_with_dlc()
        .into_iter()
        .flat_map(|f| f.topics.iter())
        .collect()
}

/// Topik berdasarkan id roadmap (`"topic-1"` .. `"topic-34"`).
pub fn topic_by_id(topic_id: &str) -> Option<&'static TopicItem> {
    all_floors_with_dlc()
        .into_iter()
        .flat_map(|f| f.topics.iter())
        .find(|t| t.id == topic_id)
}

/// Topik berdasarkan nomor (1–34).
pub fn topic_by_number(number: u32) -> Option<&'static TopicItem> {
    topic_by_id(&format!("topic-{number}"))
}

/// Lantai untuk nomor topik (1–6 -> 1, 7–11 -> 2, 12–17 -> 3, 18–20 -> 4,
/// 21–28 -> 5, 29–34 -> 7), `None` bila di luar rentang.
pub fn try_floor_for_topic_number(number: u32) -> Option<u32> {
    match number {
        1..=6 => Some(1),
        7..=11 => Some(2),
        12..=17 => Some(3),
        18..=20 => Some(4),
        21..=28 => Some(5),
        29..=34 => Some(7),
        _ => None,
    }
}

/// Lantai untuk nomor topik (1–6 -> 1, 7–11 -> 2, 12–17 -> 3, 18–20 -> 4,
/// 21–28 -> 5, 29–34 -> 7). Di luar itu kembali 1, sama seperti
/// `getFloorForTopicNumber` v2.1.0.
pub fn floor_for_topic_number(number: u32) -> u32 {
    try_floor_for_topic_number(number).unwrap_or(1)
}

/// ID 5 boss inti (`boss-1`..`boss-5`).
pub fn core_boss_ids() -> Vec<&'static str> {
    floors().iter().map(|f| f.boss.id.as_str()).collect()
}

/// ID 6 boss termasuk DLC (`boss-1`..`boss-5`, `boss-7`).
pub fn all_boss_ids_with_dlc() -> Vec<&'static str> {
    all_floors_with_dlc()
        .into_iter()
        .map(|f| f.boss.id.as_str())
        .collect()
}

/// Semua 13 relik inti: 5 relik boss inti + 8 relik Guild Quest (Lantai 5).
pub fn all_relics() -> Vec<&'static RelicItem> {
    let mut relics: Vec<&'static RelicItem> =
        floors().iter().map(|f| &f.boss.relic).collect();
    if let Some(f5) = floor(5) {
        relics.extend(f5.topics.iter().filter_map(|t| t.relic.as_ref()));
    }
    relics
}

/// Relik Lantai 7 DLC (`relic-boss-7`).
pub fn dlc_relics() -> Vec<&'static RelicItem> {
    vec![&dlc_floor().boss.relic]
}

/// Semua 14 relik roadmap termasuk Lantai 7 DLC (13 inti + 1 DLC).
pub fn all_relics_with_dlc() -> Vec<&'static RelicItem> {
    let mut relics = all_relics();
    relics.extend(dlc_relics());
    relics
}

/// Semua 5 badge boss lantai inti (`badge-f1`..`badge-f5`).
pub fn all_badges() -> Vec<&'static BadgeItem> {
    floors().iter().map(|f| &f.boss.badge).collect()
}

/// Badge Lantai 7 DLC (`badge-f7`).
pub fn dlc_badges() -> Vec<&'static BadgeItem> {
    vec![&dlc_floor().boss.badge]
}

/// Semua 6 badge boss termasuk Lantai 7 DLC (`badge-f1`..`badge-f5`, `badge-f7`).
pub fn all_badges_with_dlc() -> Vec<&'static BadgeItem> {
    let mut badges = all_badges();
    badges.extend(dlc_badges());
    badges
}
