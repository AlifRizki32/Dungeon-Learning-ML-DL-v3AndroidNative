//! Model serde untuk konten spellbook, Menara Master, dan Lantai 7 DLC v2.1.0
//! (`src/data/floor*.content.json` & `src/data/dlc.content.json`, disalin
//! byte-per-byte apa adanya).
//!
//! File JSON disalin byte-per-byte dari v2.1.0 ke `assets/`; struct di sini
//! hanya memodelkan skemanya. `reviewStatus` ikut terbawa apa adanya sesuai
//! spec Bagian 3.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

/// Tingkat kesulitan soal kuis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Mudah,
    Sedang,
    Sulit,
}

/// Tingkat bacaan tautan referensi belajar gratis (`pemula` / `lanjutan`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReferenceLevel {
    Pemula,
    Lanjutan,
}

/// Satu mantra (spell) per topik.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spell {
    pub id: String,
    pub name: String,
    pub formulas: Vec<String>,
}

/// Naskah bacaan (scroll) per topik.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scroll {
    pub paragraphs: Vec<String>,
    #[serde(rename = "workedExample")]
    pub worked_example: String,
    #[serde(rename = "commonMistake")]
    pub common_mistake: String,
}

/// Satu referensi belajar gratis (URL tetap `Option<String>` untuk kompatibilitas,
/// meski di v2.1.0 seluruh 148 referensi memiliki URL non-null terverifikasi).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContentReference {
    pub label: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub level: Option<ReferenceLevel>,
}

/// Satu soal kuis spellbook.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuizQuestion {
    pub id: String,
    pub difficulty: Difficulty,
    pub question: String,
    pub options: Vec<String>,
    #[serde(rename = "correctIndex")]
    pub correct_index: usize,
    pub explanation: String,
}

/// Konten satu topik di file konten lantai (Lantai 1–5 inti dan Lantai 7 DLC).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TopicContent {
    #[serde(rename = "topicId")]
    pub topic_id: u32,
    /// Nama relik Guild Quest — ada di Lantai 5.
    #[serde(default)]
    pub relic: Option<String>,
    /// Petunjuk bukti — ada di Lantai 5 (Guild Quest) dan Lantai 7 (DLC).
    #[serde(rename = "evidenceHint", default)]
    pub evidence_hint: Option<String>,
    /// Mini-lab numerik/interaktif (`neuron`, `softmax`, `quant`, `latency`,
    /// `llmSampling`, `lora`, `rlGrid`).
    #[serde(rename = "miniLab", default)]
    pub mini_lab: Option<String>,
    pub spell: Spell,
    pub scroll: Scroll,
    pub references: Vec<ContentReference>,
    pub quiz: Vec<QuizQuestion>,
}

/// Satu varian soal fase boss (A/B). Di v2.1.0 varian juga dapat menyematkan
/// `interactiveChallenge` (menggunakan ulang `LessonPracticeActivity`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossVariant {
    /// Override spellId varian (mis. "Gema Lantai 1"); bila kosong,
    /// pakai `spell_id` fasenya.
    #[serde(rename = "spellId", default)]
    pub spell_id: Option<String>,
    pub scenario: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(rename = "correctIndex", default)]
    pub correct_index: usize,
    #[serde(default)]
    pub explanation: String,
    /// Tantangan interaktif opsional boss (slider/bug/pipeline/scenario/sandbox).
    #[serde(rename = "interactiveChallenge", default)]
    pub interactive_challenge: Option<Box<crate::lessons::LessonPracticeActivity>>,
}

/// Satu fase pertarungan boss.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossPhase {
    pub phase: u32,
    #[serde(rename = "topicId")]
    pub topic_id: u32,
    #[serde(rename = "spellId")]
    pub spell_id: String,
    /// Judul fase (mis. "Gema Lantai 1"); hanya ada di fase gema.
    #[serde(default)]
    pub title: Option<String>,
    pub variants: Vec<BossVariant>,
}

/// Boss satu lantai.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BossContent {
    pub name: String,
    pub phases: Vec<BossPhase>,
}

/// File konten satu lantai (Lantai 1–5 inti dan Lantai 7 DLC).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorContentFile {
    #[serde(rename = "reviewStatus")]
    pub review_status: String,
    pub floor: u32,
    pub topics: Vec<TopicContent>,
    pub boss: BossContent,
}

/// Satu langkah quest Menara Master.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TowerQuestStep {
    pub id: String,
    pub text: String,
}

/// Satu quest Menara Master (Lantai 6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TowerQuestContent {
    pub id: String,
    pub title: String,
    pub summary: String,
    pub xp: u32,
    pub relic: String,
    #[serde(rename = "evidenceHint")]
    pub evidence_hint: String,
    pub steps: Vec<TowerQuestStep>,
    pub references: Vec<ContentReference>,
}

/// Satu prompt refleksi Penjaga Puncak.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReflectionPrompt {
    pub id: String,
    pub text: String,
}

/// Penjaga Puncak (Cermin Puncak) Lantai 6.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Guardian {
    pub name: String,
    pub intro: String,
    #[serde(rename = "reflectionPrompts")]
    pub reflection_prompts: Vec<ReflectionPrompt>,
}

/// Piagam kelulusan Menara Master.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Certificate {
    pub title: String,
    #[serde(rename = "honestNote")]
    pub honest_note: String,
    pub closing: String,
}

/// File konten Lantai 6 (Menara Master).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Floor6ContentFile {
    #[serde(rename = "reviewStatus")]
    pub review_status: String,
    pub floor: u32,
    #[serde(rename = "stepsAreSuggestions")]
    pub steps_are_suggestions: bool,
    pub intro: String,
    #[serde(rename = "specializationNote")]
    pub specialization_note: String,
    pub specializations: Vec<String>,
    pub quests: Vec<TowerQuestContent>,
    pub guardian: Guardian,
    pub certificate: Certificate,
}

static FLOOR_CONTENTS: [OnceLock<FloorContentFile>; 5] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

static FLOOR6_CONTENT: OnceLock<Floor6ContentFile> = OnceLock::new();
static DLC_CONTENT: OnceLock<FloorContentFile> = OnceLock::new();

/// Memuat konten Lantai 7 DLC ("Sayap GenAI & Agen") dari aset bundel.
pub fn dlc_content() -> &'static FloorContentFile {
    DLC_CONTENT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/dlc.content.json"))
            .expect("assets/dlc.content.json rusak: tidak bisa di-parse")
    })
}

/// Memuat konten satu lantai (1–5 inti atau 7 DLC) dari aset bundel;
/// `None` untuk lantai lain (termasuk 6, yang memakai `floor6_content()`).
pub fn floor_content(floor_id: u32) -> Option<&'static FloorContentFile> {
    if floor_id == 7 {
        return Some(dlc_content());
    }
    if !(1..=5).contains(&floor_id) {
        return None;
    }
    let idx = (floor_id - 1) as usize;
    let json: &'static str = match floor_id {
        1 => include_str!("../assets/floor1.content.json"),
        2 => include_str!("../assets/floor2.content.json"),
        3 => include_str!("../assets/floor3.content.json"),
        4 => include_str!("../assets/floor4.content.json"),
        _ => include_str!("../assets/floor5.content.json"),
    };
    Some(FLOOR_CONTENTS[idx].get_or_init(|| {
        serde_json::from_str(json).unwrap_or_else(|e| {
            panic!("assets/floor{floor_id}.content.json rusak: {e}")
        })
    }))
}

/// Memuat konten Lantai 6 (Menara Master) dari aset bundel.
pub fn floor6_content() -> &'static Floor6ContentFile {
    FLOOR6_CONTENT.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/floor6.content.json"))
            .expect("assets/floor6.content.json rusak: tidak bisa di-parse")
    })
}

/// Semua file konten Lantai 1–5 inti, urutan lantai.
pub fn all_floor_contents() -> Vec<&'static FloorContentFile> {
    (1..=5).filter_map(floor_content).collect()
}

/// Semua file konten Lantai 1–5 inti ditambah Lantai 7 DLC (6 file konten).
pub fn all_floor_contents_with_dlc() -> Vec<&'static FloorContentFile> {
    let mut all = all_floor_contents();
    all.push(dlc_content());
    all
}
