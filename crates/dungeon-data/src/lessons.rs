//! Model serde untuk pelajaran bertahap v2.1.0
//! (`src/data/lessons/floor*.lessons.json` & `src/data/lessons/dlc.lessons.json`,
//! disalin byte-per-byte apa adanya).
//!
//! File JSON disalin byte-per-byte dari v2.1.0 ke `assets/lessons/`; struct di
//! sini hanya memodelkan skemanya. `reviewStatus` ikut terbawa apa adanya
//! sesuai spec Bagian 3.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Satu istilah glosarium.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonTerm {
    pub term: String,
    pub plain: String,
}

/// Satu baris dialog adegan pelajaran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonSceneLine {
    pub who: String,
    pub text: String,
}

/// Tebakan pembuka chunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonGuess {
    pub question: String,
    pub options: Vec<String>,
    #[serde(rename = "correctIndex")]
    pub correct_index: usize,
    pub reveal: String,
}

/// Satu kelompok titik pada visual dotGrid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DotGridGroup {
    pub id: String,
    pub count: u32,
    pub label: String,
    #[serde(rename = "subsetOf", default)]
    pub subset_of: Option<String>,
}

/// Satu batang pada visual bars.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BarsItem {
    pub id: String,
    pub label: String,
    pub value: f64,
}

/// Garis pada visual linePlot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineDef {
    pub m: f64,
    pub c: f64,
}

/// Satu matriks pada visual matrixGrid.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatrixDef {
    pub id: String,
    pub rows: Vec<Vec<f64>>,
    #[serde(rename = "rowLabels", default)]
    pub row_labels: Option<Vec<String>>,
    #[serde(rename = "colLabels", default)]
    pub col_labels: Option<Vec<String>>,
}

/// Visual pelajaran — 6 jenis yang didukung di skema v2.1.0 (`dotGrid`, `bars`,
/// `linePlot`, `matrixGrid`, `codeBlock`, `interactiveLab`). `Unknown` menjaga
/// parse tetap berhasil bila konten nanti menambah jenis baru.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum LessonVisual {
    #[serde(rename = "dotGrid")]
    DotGrid {
        total: u32,
        columns: u32,
        groups: Vec<DotGridGroup>,
    },
    #[serde(rename = "bars")]
    Bars { items: Vec<BarsItem> },
    #[serde(rename = "linePlot")]
    LinePlot {
        points: Vec<(f64, f64)>,
        #[serde(default)]
        line: Option<LineDef>,
    },
    #[serde(rename = "matrixGrid")]
    MatrixGrid { matrices: Vec<MatrixDef> },
    #[serde(rename = "codeBlock")]
    CodeBlock {
        lines: Vec<String>,
        #[serde(default)]
        language: Option<String>,
    },
    #[serde(rename = "interactiveLab")]
    InteractiveLab {
        #[serde(rename = "labId")]
        lab_id: String,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        config: Option<serde_json::Value>,
    },
    #[serde(other)]
    Unknown,
}

/// Satu langkah penjelasan chunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonStep {
    pub text: String,
    pub highlight: Vec<String>,
}

/// Satu pasangan kiri-kanan pada latihan `match`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatchPair {
    pub left: String,
    pub right: String,
}

/// Mode sandbox interaktif pada aktivitas `predictSandbox` (7 mode v2.1.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PredictSandboxMode {
    ThresholdRocPr,
    RegressionMse,
    SvmMargin,
    AttentionWeb,
    CausalMask,
    MatrixMult,
    BackpropFlow,
}

impl PredictSandboxMode {
    /// Nama mode kebab-case persis seperti pada JSON v2.1.0.
    pub fn as_str(&self) -> &'static str {
        match self {
            PredictSandboxMode::ThresholdRocPr => "threshold-roc-pr",
            PredictSandboxMode::RegressionMse => "regression-mse",
            PredictSandboxMode::SvmMargin => "svm-margin",
            PredictSandboxMode::AttentionWeb => "attention-web",
            PredictSandboxMode::CausalMask => "causal-mask",
            PredictSandboxMode::MatrixMult => "matrix-mult",
            PredictSandboxMode::BackpropFlow => "backprop-flow",
        }
    }
}

/// Satu pilihan keputusan pada giliran aktivitas `scenarioBranch`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioBranchOption {
    pub label: String,
    #[serde(rename = "credibilityDelta")]
    pub credibility_delta: i32,
    #[serde(rename = "timeDelta")]
    pub time_delta: i32,
    pub feedback: String,
    #[serde(rename = "isOptimal", default)]
    pub is_optimal: Option<bool>,
}

/// Satu giliran situasi pada aktivitas `scenarioBranch`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScenarioBranchTurn {
    pub situation: String,
    pub options: Vec<ScenarioBranchOption>,
}

/// Satu aktivitas latihan — seluruh 9 format v2.1.0 (`choice`, `fillNumber`,
/// `order`, `match`, `sliderChallenge`, `predictSandbox`, `spotTheBug`,
/// `pipelineBuilder`, `scenarioBranch`). `Unknown` menjaga parse tetap
/// berhasil bila konten nanti menambah jenis baru.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum LessonPracticeActivity {
    #[serde(rename = "choice")]
    Choice {
        id: String,
        question: String,
        options: Vec<String>,
        #[serde(rename = "correctIndex")]
        correct_index: usize,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "fillNumber")]
    FillNumber {
        id: String,
        question: String,
        answer: f64,
        tolerance: f64,
        unit: String,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "order")]
    Order {
        id: String,
        question: String,
        items: Vec<String>,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "match")]
    Match {
        id: String,
        question: String,
        pairs: Vec<MatchPair>,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "sliderChallenge")]
    SliderChallenge {
        id: String,
        prompt: String,
        #[serde(default)]
        question: Option<String>,
        #[serde(rename = "labId")]
        lab_id: String,
        #[serde(default)]
        params: serde_json::Map<String, serde_json::Value>,
        #[serde(rename = "targetLabel")]
        target_label: String,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "predictSandbox")]
    PredictSandbox {
        id: String,
        prompt: String,
        #[serde(default)]
        question: Option<String>,
        mode: PredictSandboxMode,
        mission: String,
        #[serde(default)]
        config: Option<serde_json::Value>,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "spotTheBug")]
    SpotTheBug {
        id: String,
        prompt: String,
        #[serde(default)]
        question: Option<String>,
        #[serde(rename = "codeLines")]
        code_lines: Vec<String>,
        #[serde(rename = "bugLineIndex")]
        bug_line_index: usize,
        #[serde(rename = "fixedLine")]
        fixed_line: String,
        #[serde(default)]
        language: Option<String>,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "pipelineBuilder")]
    PipelineBuilder {
        id: String,
        prompt: String,
        #[serde(default)]
        question: Option<String>,
        blocks: Vec<String>,
        #[serde(rename = "correctOrder")]
        correct_order: Vec<usize>,
        #[serde(default)]
        diagnostics: BTreeMap<String, String>,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(rename = "scenarioBranch")]
    ScenarioBranch {
        id: String,
        prompt: String,
        #[serde(default)]
        question: Option<String>,
        #[serde(rename = "initialCredibility", default)]
        initial_credibility: Option<i32>,
        #[serde(rename = "initialTime", default)]
        initial_time: Option<i32>,
        turns: Vec<ScenarioBranchTurn>,
        #[serde(default)]
        hint: Option<String>,
        why: String,
    },
    #[serde(other)]
    Unknown,
}

impl LessonPracticeActivity {
    /// Id aktivitas (dipakai pelacak progres chunk & tantangan interaktif boss).
    pub fn id(&self) -> &str {
        match self {
            LessonPracticeActivity::Choice { id, .. }
            | LessonPracticeActivity::FillNumber { id, .. }
            | LessonPracticeActivity::Order { id, .. }
            | LessonPracticeActivity::Match { id, .. }
            | LessonPracticeActivity::SliderChallenge { id, .. }
            | LessonPracticeActivity::PredictSandbox { id, .. }
            | LessonPracticeActivity::SpotTheBug { id, .. }
            | LessonPracticeActivity::PipelineBuilder { id, .. }
            | LessonPracticeActivity::ScenarioBranch { id, .. } => id,
            LessonPracticeActivity::Unknown => "",
        }
    }

    /// Teks perintah/pertanyaan utama aktivitas (mengambil `question` untuk 4
    /// format klasik dan `prompt` — fallback `question` — untuk 5 format baru).
    pub fn prompt_text(&self) -> &str {
        match self {
            LessonPracticeActivity::Choice { question, .. }
            | LessonPracticeActivity::FillNumber { question, .. }
            | LessonPracticeActivity::Order { question, .. }
            | LessonPracticeActivity::Match { question, .. } => question,
            LessonPracticeActivity::SliderChallenge { prompt, question, .. }
            | LessonPracticeActivity::PredictSandbox { prompt, question, .. }
            | LessonPracticeActivity::SpotTheBug { prompt, question, .. }
            | LessonPracticeActivity::PipelineBuilder { prompt, question, .. }
            | LessonPracticeActivity::ScenarioBranch { prompt, question, .. } => {
                if !prompt.is_empty() {
                    prompt
                } else {
                    question.as_deref().unwrap_or("")
                }
            }
            LessonPracticeActivity::Unknown => "",
        }
    }

    /// Petunjuk (hint) opsional aktivitas.
    pub fn hint(&self) -> Option<&str> {
        match self {
            LessonPracticeActivity::Choice { hint, .. }
            | LessonPracticeActivity::FillNumber { hint, .. }
            | LessonPracticeActivity::Order { hint, .. }
            | LessonPracticeActivity::Match { hint, .. }
            | LessonPracticeActivity::SliderChallenge { hint, .. }
            | LessonPracticeActivity::PredictSandbox { hint, .. }
            | LessonPracticeActivity::SpotTheBug { hint, .. }
            | LessonPracticeActivity::PipelineBuilder { hint, .. }
            | LessonPracticeActivity::ScenarioBranch { hint, .. } => hint.as_deref(),
            LessonPracticeActivity::Unknown => None,
        }
    }

    /// Penjelasan mengapa jawaban benar (`why`).
    pub fn why(&self) -> &str {
        match self {
            LessonPracticeActivity::Choice { why, .. }
            | LessonPracticeActivity::FillNumber { why, .. }
            | LessonPracticeActivity::Order { why, .. }
            | LessonPracticeActivity::Match { why, .. }
            | LessonPracticeActivity::SliderChallenge { why, .. }
            | LessonPracticeActivity::PredictSandbox { why, .. }
            | LessonPracticeActivity::SpotTheBug { why, .. }
            | LessonPracticeActivity::PipelineBuilder { why, .. }
            | LessonPracticeActivity::ScenarioBranch { why, .. } => why,
            LessonPracticeActivity::Unknown => "",
        }
    }

    /// Tag tipe JSON aktivitas (`"choice"`, `"sliderChallenge"`, dst.).
    pub fn kind(&self) -> &'static str {
        match self {
            LessonPracticeActivity::Choice { .. } => "choice",
            LessonPracticeActivity::FillNumber { .. } => "fillNumber",
            LessonPracticeActivity::Order { .. } => "order",
            LessonPracticeActivity::Match { .. } => "match",
            LessonPracticeActivity::SliderChallenge { .. } => "sliderChallenge",
            LessonPracticeActivity::PredictSandbox { .. } => "predictSandbox",
            LessonPracticeActivity::SpotTheBug { .. } => "spotTheBug",
            LessonPracticeActivity::PipelineBuilder { .. } => "pipelineBuilder",
            LessonPracticeActivity::ScenarioBranch { .. } => "scenarioBranch",
            LessonPracticeActivity::Unknown => "unknown",
        }
    }
}

/// Rumus chunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonFormula {
    pub lines: Vec<String>,
    #[serde(rename = "readAloud")]
    pub read_aloud: String,
}

/// Satu kartu review (flashcard) chunk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonReviewItem {
    pub id: String,
    pub front: String,
    pub back: String,
}

/// Satu chunk pelajaran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonChunk {
    #[serde(rename = "chunkId")]
    pub chunk_id: String,
    pub title: String,
    pub goal: String,
    /// Mini-lab numerik/interaktif (`neuron`/`softmax`/`quant`/`latency`/
    /// `llmSampling`/`lora`/`rlGrid`).
    #[serde(rename = "miniLab", default)]
    pub mini_lab: Option<String>,
    /// Alias opsional ID mini-lab (kompatibilitas skema TS v2.1.0).
    #[serde(rename = "miniLabId", default)]
    pub mini_lab_id: Option<String>,
    pub terms: Vec<LessonTerm>,
    pub scene: Vec<LessonSceneLine>,
    pub guess: LessonGuess,
    #[serde(default)]
    pub visual: Option<LessonVisual>,
    pub steps: Vec<LessonStep>,
    pub practice: Vec<LessonPracticeActivity>,
    #[serde(rename = "formulaTitle", default)]
    pub formula_title: Option<String>,
    pub formula: LessonFormula,
    #[serde(rename = "commonMistake")]
    pub common_mistake: String,
    /// Tugas nyata — ada di chunk lintas lantai v2.1.0.
    #[serde(rename = "realTask", default)]
    pub real_task: Option<String>,
    /// Petunjuk bukti opsional (kompatibilitas skema TS v2.1.0).
    #[serde(rename = "evidenceHint", default)]
    pub evidence_hint: Option<String>,
    #[serde(rename = "summaryPrompt")]
    pub summary_prompt: String,
    #[serde(rename = "reviewItems")]
    pub review_items: Vec<LessonReviewItem>,
}

/// Entri topik di file pelajaran (Lantai 1–5 inti dan Lantai 7 DLC).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonTopicEntry {
    #[serde(rename = "topicId")]
    pub topic_id: u32,
    pub chunks: Vec<LessonChunk>,
}

/// Entri quest di file pelajaran (Lantai 6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonQuestEntry {
    #[serde(rename = "questId")]
    pub quest_id: String,
    pub chunks: Vec<LessonChunk>,
}

/// Pemandu pelajaran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonGuide {
    pub name: String,
    pub role: String,
}

/// Satu file pelajaran per lantai.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FloorLessonsFile {
    #[serde(rename = "reviewStatus")]
    pub review_status: String,
    pub floor: u32,
    #[serde(rename = "lessonVersion")]
    pub lesson_version: u32,
    pub guide: LessonGuide,
    #[serde(default)]
    pub topics: Vec<LessonTopicEntry>,
    #[serde(default)]
    pub quests: Vec<LessonQuestEntry>,
}

static LESSON_FILES: [OnceLock<FloorLessonsFile>; 6] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

static DLC_LESSONS: OnceLock<FloorLessonsFile> = OnceLock::new();

/// Memuat file pelajaran Lantai 7 DLC ("Sayap GenAI & Agen") dari aset bundel.
pub fn dlc_lessons() -> &'static FloorLessonsFile {
    DLC_LESSONS.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/lessons/dlc.lessons.json"))
            .expect("assets/lessons/dlc.lessons.json rusak: tidak bisa di-parse")
    })
}

/// Memuat file pelajaran satu lantai (1–6 inti atau 7 DLC) dari aset bundel;
/// `None` di luar itu.
pub fn floor_lessons(floor: u32) -> Option<&'static FloorLessonsFile> {
    if floor == 7 {
        return Some(dlc_lessons());
    }
    if !(1..=6).contains(&floor) {
        return None;
    }
    let idx = (floor - 1) as usize;
    let json: &'static str = match floor {
        1 => include_str!("../assets/lessons/floor1.lessons.json"),
        2 => include_str!("../assets/lessons/floor2.lessons.json"),
        3 => include_str!("../assets/lessons/floor3.lessons.json"),
        4 => include_str!("../assets/lessons/floor4.lessons.json"),
        5 => include_str!("../assets/lessons/floor5.lessons.json"),
        _ => include_str!("../assets/lessons/floor6.lessons.json"),
    };
    Some(LESSON_FILES[idx].get_or_init(|| {
        serde_json::from_str(json)
            .unwrap_or_else(|e| panic!("assets/lessons/floor{floor}.lessons.json rusak: {e}"))
    }))
}

/// Alias untuk `floor_lessons(floor)` (mendukung Lantai 1–6 inti dan 7 DLC).
pub fn lessons_for_floor(floor: u32) -> Option<&'static FloorLessonsFile> {
    floor_lessons(floor)
}

/// Semua 6 file pelajaran inti (Lantai 1–6), urutan lantai.
pub fn all_lesson_files() -> Vec<&'static FloorLessonsFile> {
    (1..=6).filter_map(floor_lessons).collect()
}

/// Semua 7 file pelajaran termasuk Lantai 7 DLC (Lantai 1–6 + 7), urutan lantai.
pub fn all_lesson_files_with_dlc() -> Vec<&'static FloorLessonsFile> {
    let mut all = all_lesson_files();
    all.push(dlc_lessons());
    all
}
