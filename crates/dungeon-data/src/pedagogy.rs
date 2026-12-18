//! Lapisan pedagogi aditif v3.2 (`assets/pedagogy/*.json`).
//!
//! Seluruh aset di modul ini bersifat **aditif** — 15 berkas JSON kurikulum
//! v2.1.0 asli (`roadmap.json`, `floor*.content.json`, `dlc.content.json`,
//! `lessons/*.lessons.json`) tetap utuh 100% verbatim.
//!
//! Isi lapisan pedagogi:
//! - `assets/pedagogy/symbols.json` — Kamus & Dekoder Simbol Universal offline
//!   (50+ simbol matematika, huruf Yunani, probabilitas/statistik, dan notasi ML/DL).
//! - `assets/pedagogy/topics_pedagogy.json` — Suplemen pendalaman 34/34 topik
//!   (terjemahan 1-per-1 rumus, analogi, langkah bernomor, prasyarat,
//!   *Expert Cheat Sheet*, dan *Nuansa Produksi*).
//! - `assets/pedagogy/chunks_f1_f2.json` & `assets/pedagogy/chunks_f3_f4_f7.json`
//!   — Jembatan intuisi, istilah tambahan, catatan langkah, dan ringkasan cepat
//!   untuk 116 chunk prioritas (Lantai 1–4 dan Lantai 7 DLC).

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::lessons::LessonTerm;

/// Kategori simbol pada Kamus & Dekoder Simbol Universal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolCategory {
    Greek,
    MathCalc,
    ProbStats,
    MlDl,
}

impl SymbolCategory {
    /// Seluruh kategori simbol dalam urutan tampilan baku di UI.
    pub const ALL: [SymbolCategory; 4] = [
        SymbolCategory::Greek,
        SymbolCategory::MathCalc,
        SymbolCategory::ProbStats,
        SymbolCategory::MlDl,
    ];

    /// Label berbahasa Indonesia untuk tab/chip filter kategori simbol.
    pub fn label_id(&self) -> &'static str {
        match self {
            SymbolCategory::Greek => "Huruf Yunani",
            SymbolCategory::MathCalc => "Kalkulus & Aljabar",
            SymbolCategory::ProbStats => "Probabilitas & Statistik",
            SymbolCategory::MlDl => "Deep Learning & GenAI",
        }
    }
}

/// Satu entri simbol/notasi dalam Kamus & Dekoder Simbol Universal offline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolEntry {
    pub id: String,
    pub symbol: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    pub name: String,
    pub pronunciation: String,
    pub category: SymbolCategory,
    #[serde(rename = "plainMeaning")]
    pub plain_meaning: String,
    pub analogy: String,
    #[serde(rename = "miniExample")]
    pub mini_example: String,
    #[serde(rename = "relatedTopicIds", default)]
    pub related_topic_ids: Vec<u32>,
}

/// Struktur akar berkas `assets/pedagogy/symbols.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolsFile {
    pub version: u32,
    pub symbols: Vec<SymbolEntry>,
}

/// Suplemen pedagogi satu topik (Pemula Plain-First & Expert Refresher).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicPedagogy {
    #[serde(rename = "topicId")]
    pub topic_id: u32,
    #[serde(rename = "whyItMatters")]
    pub why_it_matters: String,
    #[serde(rename = "everydayAnalogy")]
    pub everyday_analogy: String,
    #[serde(rename = "formulaTranslations")]
    pub formula_translations: Vec<String>,
    #[serde(rename = "workedSteps")]
    pub worked_steps: Vec<String>,
    #[serde(default)]
    pub prerequisites: Vec<u32>,
    #[serde(rename = "expertSummary")]
    pub expert_summary: Vec<String>,
    #[serde(rename = "productionNuances")]
    pub production_nuances: Vec<String>,
}

/// Struktur akar berkas `assets/pedagogy/topics_pedagogy.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicsPedagogyFile {
    pub version: u32,
    pub topics: Vec<TopicPedagogy>,
}

/// Catatan penjelasan tambahan untuk satu langkah (`steps[step_index]`) pada chunk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChunkStepNote {
    #[serde(rename = "stepIndex")]
    pub step_index: usize,
    pub note: String,
}

/// Suplemen pedagogi satu chunk pelajaran (Lantai 1–4 & Lantai 7 DLC).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChunkPedagogy {
    #[serde(rename = "chunkId")]
    pub chunk_id: String,
    #[serde(rename = "intuitionBridge")]
    pub intuition_bridge: String,
    #[serde(rename = "extraTerms", default)]
    pub extra_terms: Vec<LessonTerm>,
    #[serde(rename = "stepNotes", default)]
    pub step_notes: Vec<ChunkStepNote>,
    #[serde(rename = "quickRecap", default)]
    pub quick_recap: Vec<String>,
}

/// Struktur akar berkas `assets/pedagogy/chunks_*.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChunksPedagogyFile {
    pub version: u32,
    pub chunks: Vec<ChunkPedagogy>,
}

static SYMBOLS_FILE: OnceLock<SymbolsFile> = OnceLock::new();
static TOPICS_PEDAGOGY_FILE: OnceLock<TopicsPedagogyFile> = OnceLock::new();
static ALL_CHUNK_PEDAGOGY: OnceLock<Vec<ChunkPedagogy>> = OnceLock::new();

/// Memuat seluruh entri Kamus Simbol Universal dari `assets/pedagogy/symbols.json`.
pub fn all_symbols() -> &'static [SymbolEntry] {
    &SYMBOLS_FILE
        .get_or_init(|| {
            serde_json::from_str(include_str!("../assets/pedagogy/symbols.json"))
                .expect("assets/pedagogy/symbols.json rusak: tidak bisa di-parse")
        })
        .symbols
}

/// Mencari satu entri simbol berdasarkan `id` kanonisnya (mis. `"nabla"`).
pub fn symbol_by_id(id: &str) -> Option<&'static SymbolEntry> {
    all_symbols().iter().find(|entry| entry.id == id)
}

/// Memuat seluruh suplemen pedagogi 34 topik dari `assets/pedagogy/topics_pedagogy.json`.
pub fn all_topic_pedagogy() -> &'static [TopicPedagogy] {
    &TOPICS_PEDAGOGY_FILE
        .get_or_init(|| {
            serde_json::from_str(include_str!("../assets/pedagogy/topics_pedagogy.json"))
                .expect("assets/pedagogy/topics_pedagogy.json rusak: tidak bisa di-parse")
        })
        .topics
}

/// Mencari suplemen pedagogi satu topik (`1..=34`).
pub fn topic_pedagogy(topic_id: u32) -> Option<&'static TopicPedagogy> {
    all_topic_pedagogy()
        .iter()
        .find(|entry| entry.topic_id == topic_id)
}

/// Memuat gabungan seluruh suplemen pedagogi chunk dari `chunks_f1_f2.json`
/// dan `chunks_f3_f4_f7.json`.
pub fn all_chunk_pedagogy() -> &'static [ChunkPedagogy] {
    ALL_CHUNK_PEDAGOGY
        .get_or_init(|| {
            let f1_f2: ChunksPedagogyFile =
                serde_json::from_str(include_str!("../assets/pedagogy/chunks_f1_f2.json"))
                    .expect("assets/pedagogy/chunks_f1_f2.json rusak: tidak bisa di-parse");
            let f3_f4_f7: ChunksPedagogyFile =
                serde_json::from_str(include_str!("../assets/pedagogy/chunks_f3_f4_f7.json"))
                    .expect("assets/pedagogy/chunks_f3_f4_f7.json rusak: tidak bisa di-parse");
            let mut merged = Vec::with_capacity(f1_f2.chunks.len() + f3_f4_f7.chunks.len());
            merged.extend(f1_f2.chunks);
            merged.extend(f3_f4_f7.chunks);
            merged
        })
        .as_slice()
}

/// Mencari suplemen pedagogi untuk satu `chunk_id` (mis. `"t1c1"`).
pub fn chunk_pedagogy(chunk_id: &str) -> Option<&'static ChunkPedagogy> {
    all_chunk_pedagogy()
        .iter()
        .find(|entry| entry.chunk_id == chunk_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    fn contains_raw_emoji(s: &str) -> bool {
        s.chars().any(|ch| {
            let cp = ch as u32;
            (0x1F300..=0x1FAFF).contains(&cp)
                || (0x2600..=0x27BF).contains(&cp)
                || cp == 0x200D
                || cp == 0xFE0F
        })
    }

    #[test]
    fn symbols_parse_and_satisfy_pedagogy_invariants() {
        let symbols = all_symbols();
        assert!(
            symbols.len() >= 48,
            "diharapkan >= 48 simbol, ditemukan {}",
            symbols.len()
        );

        let mut seen_ids = BTreeSet::new();
        let mut category_counts: BTreeMap<SymbolCategory, usize> = BTreeMap::new();

        for s in symbols {
            assert!(!s.id.trim().is_empty(), "id simbol kosong");
            assert!(
                seen_ids.insert(s.id.as_str()),
                "duplikat id simbol: {}",
                s.id
            );
            assert_eq!(
                symbol_by_id(&s.id),
                Some(s),
                "lookup symbol_by_id({})",
                s.id
            );

            assert!(!s.symbol.trim().is_empty(), "symbol kosong pada {}", s.id);
            assert!(!s.name.trim().is_empty(), "name kosong pada {}", s.id);
            assert!(
                !s.pronunciation.trim().is_empty(),
                "pronunciation kosong pada {}",
                s.id
            );
            assert!(
                !s.plain_meaning.trim().is_empty(),
                "plain_meaning kosong pada {}",
                s.id
            );
            assert!(!s.analogy.trim().is_empty(), "analogy kosong pada {}", s.id);
            assert!(
                !s.mini_example.trim().is_empty(),
                "mini_example kosong pada {}",
                s.id
            );
            assert!(
                !s.related_topic_ids.is_empty(),
                "related_topic_ids kosong pada {}",
                s.id
            );
            for &tid in &s.related_topic_ids {
                assert!(
                    (1..=34).contains(&tid),
                    "relatedTopicId tidak valid ({tid}) pada {}",
                    s.id
                );
            }

            assert!(!contains_raw_emoji(&s.symbol), "emoji di symbol {}", s.id);
            assert!(!contains_raw_emoji(&s.name), "emoji di name {}", s.id);
            assert!(
                !contains_raw_emoji(&s.plain_meaning),
                "emoji di plainMeaning {}",
                s.id
            );
            assert!(!contains_raw_emoji(&s.analogy), "emoji di analogy {}", s.id);
            assert!(
                !contains_raw_emoji(&s.mini_example),
                "emoji di miniExample {}",
                s.id
            );

            *category_counts.entry(s.category).or_default() += 1;
        }

        for cat in SymbolCategory::ALL {
            assert!(!cat.label_id().is_empty());
            assert!(
                category_counts.get(&cat).copied().unwrap_or(0) > 0,
                "kategori {cat:?} kosong"
            );
        }
        assert!(symbol_by_id("tidak-ada").is_none());
    }

    #[test]
    fn topic_pedagogy_covers_all_34_topics_with_exact_formula_translations() {
        let topics = all_topic_pedagogy();
        assert_eq!(topics.len(), 34, "harus mencakup tepat 34 topik");

        let mut formula_counts: BTreeMap<u32, usize> = BTreeMap::new();
        for fc in crate::content::all_floor_contents_with_dlc() {
            for tc in &fc.topics {
                formula_counts.insert(tc.topic_id, tc.spell.formulas.len());
            }
        }
        assert_eq!(formula_counts.len(), 34);

        let mut seen_ids = BTreeSet::new();
        for tp in topics {
            assert!(
                (1..=34).contains(&tp.topic_id),
                "topic_id di luar 1..=34: {}",
                tp.topic_id
            );
            assert!(
                seen_ids.insert(tp.topic_id),
                "duplikat topic_id {}",
                tp.topic_id
            );
            assert_eq!(topic_pedagogy(tp.topic_id), Some(tp));

            let expected_formulas = formula_counts[&tp.topic_id];
            assert_eq!(
                tp.formula_translations.len(),
                expected_formulas,
                "topik {}: jumlah formula_translations ({}) != spell.formulas ({})",
                tp.topic_id,
                tp.formula_translations.len(),
                expected_formulas
            );
            assert!(
                tp.formula_translations.iter().all(|t| !t.trim().is_empty()),
                "terjemahan rumus kosong pada topik {}",
                tp.topic_id
            );
            assert!(
                !tp.why_it_matters.trim().is_empty(),
                "why_it_matters kosong pada topik {}",
                tp.topic_id
            );
            assert!(
                !tp.everyday_analogy.trim().is_empty(),
                "everyday_analogy kosong pada topik {}",
                tp.topic_id
            );
            assert!(
                !tp.worked_steps.is_empty() && tp.worked_steps.iter().all(|s| !s.trim().is_empty()),
                "worked_steps kosong pada topik {}",
                tp.topic_id
            );
            assert!(
                !tp.expert_summary.is_empty()
                    && tp.expert_summary.iter().all(|s| !s.trim().is_empty()),
                "expert_summary kosong pada topik {}",
                tp.topic_id
            );
            assert!(
                !tp.production_nuances.is_empty()
                    && tp.production_nuances.iter().all(|s| !s.trim().is_empty()),
                "production_nuances kosong pada topik {}",
                tp.topic_id
            );

            for &prereq in &tp.prerequisites {
                assert!(
                    (1..=34).contains(&prereq) && prereq != tp.topic_id,
                    "prerequisite tidak valid ({prereq}) pada topik {}",
                    tp.topic_id
                );
            }
        }

        for tid in 1..=34 {
            assert!(
                seen_ids.contains(&tid),
                "topik {tid} hilang di topics_pedagogy.json"
            );
        }
        assert!(topic_pedagogy(0).is_none());
        assert!(topic_pedagogy(35).is_none());
    }

    #[test]
    fn chunk_pedagogy_matches_existing_chunks_and_step_bounds() {
        let chunks = all_chunk_pedagogy();
        assert!(
            chunks.len() >= 100,
            "diharapkan >= 100 chunk pedagogi, ditemukan {}",
            chunks.len()
        );

        let mut lesson_chunks: BTreeMap<&str, &crate::lessons::LessonChunk> = BTreeMap::new();
        for lf in crate::lessons::all_lesson_files_with_dlc() {
            for t in &lf.topics {
                for ch in &t.chunks {
                    lesson_chunks.insert(ch.chunk_id.as_str(), ch);
                }
            }
            for q in &lf.quests {
                for ch in &q.chunks {
                    lesson_chunks.insert(ch.chunk_id.as_str(), ch);
                }
            }
        }

        let mut seen_ids = BTreeSet::new();
        for cp in chunks {
            assert!(
                seen_ids.insert(cp.chunk_id.as_str()),
                "duplikat chunk_id pedagogi: {}",
                cp.chunk_id
            );
            assert_eq!(chunk_pedagogy(&cp.chunk_id), Some(cp));

            let lesson_chunk = lesson_chunks.get(cp.chunk_id.as_str()).unwrap_or_else(|| {
                panic!(
                    "chunk_id '{}' di pedagogy tidak ditemukan di all_lesson_files_with_dlc()",
                    cp.chunk_id
                )
            });

            assert!(
                !cp.intuition_bridge.trim().is_empty(),
                "intuition_bridge kosong pada {}",
                cp.chunk_id
            );
            assert!(
                !cp.quick_recap.is_empty() && cp.quick_recap.iter().all(|r| !r.trim().is_empty()),
                "quick_recap kosong pada {}",
                cp.chunk_id
            );
            for term in &cp.extra_terms {
                assert!(
                    !term.term.trim().is_empty() && !term.plain.trim().is_empty(),
                    "extra_term kosong pada {}",
                    cp.chunk_id
                );
            }
            for sn in &cp.step_notes {
                assert!(
                    sn.step_index < lesson_chunk.steps.len(),
                    "step_index {} di luar batas ({}) pada {}",
                    sn.step_index,
                    lesson_chunk.steps.len(),
                    cp.chunk_id
                );
                assert!(
                    !sn.note.trim().is_empty(),
                    "step_note kosong pada {} langkah {}",
                    cp.chunk_id,
                    sn.step_index
                );
            }
        }

        assert!(chunk_pedagogy("tidak-ada").is_none());
    }
}
