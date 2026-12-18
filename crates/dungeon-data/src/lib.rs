//! `dungeon-data` — model data dan pemuat konten v3.1 (paritas penuh v2.1.0).
//!
//! Semua konten v2.1.0 dipakai ulang apa adanya:
//!
//! - `assets/roadmap.json` — konversi mekanis dari `src/data/roadmap.ts`
//!   v2.1.0 (Node: import + `JSON.stringify`, tanpa perubahan isi), memuat
//!   `FLOORS`, `TOWER_FLOOR`, `DLC_FLOOR`, `AVATARS`, dan `ROADMAP_ASSUMPTIONS`.
//!   Turunan (`all_topics`, `all_floors_with_dlc`, relik, badge) dihitung di Rust.
//! - `assets/floor*.content.json` & `assets/dlc.content.json` — disalin
//!   byte-per-byte dari v2.1.0.
//! - `assets/lessons/floor*.lessons.json` & `assets/lessons/dlc.lessons.json`
//!   — disalin byte-per-byte dari v2.1.0.
//!
//! Seluruh status kurikulum (`reviewed`, `reviewed-wave2`, `reviewed-v2`) dan
//! teks asli v2.1.0 ikut terbawa verbatim (spec Bagian 3). Aset dimuat lewat
//! `include_str!` + serde, sekali per proses (`OnceLock`).

pub mod content;
pub mod lessons;
pub mod pedagogy;
pub mod roadmap;

pub use content::{
    BossContent, BossPhase, BossVariant, Certificate, ContentReference, Difficulty,
    Floor6ContentFile, FloorContentFile, Guardian, QuizQuestion, ReferenceLevel,
    ReflectionPrompt, Scroll, Spell, TopicContent, TowerQuestContent, TowerQuestStep,
};
pub use lessons::{
    BarsItem, DotGridGroup, FloorLessonsFile, LessonChunk, LessonFormula, LessonGuess,
    LessonGuide, LessonPracticeActivity, LessonQuestEntry, LessonReviewItem, LessonSceneLine,
    LessonStep, LessonTerm, LessonTopicEntry, LessonVisual, LineDef, MatchPair, MatrixDef,
    PredictSandboxMode, ScenarioBranchOption, ScenarioBranchTurn,
};
pub use pedagogy::{
    ChunkPedagogy, ChunkStepNote, ChunksPedagogyFile, SymbolCategory, SymbolEntry, SymbolsFile,
    TopicPedagogy, TopicsPedagogyFile,
};
pub use roadmap::{
    normalize_tower_quest_id, Avatar, BadgeItem, BossItem, EffectiveTotal, FloorItem, RelicItem,
    Roadmap, RoadmapAssumptions, TopicItem, TotalLabel, TowerFloor, TowerQuest, WeeksRange,
    CANONICAL_TOWER_QUEST_IDS,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn roadmap_parses_and_counts_match_v21() {
        let r = roadmap::roadmap();

        // Core 5 floors & 28 core topics tetap utuh (rumus 79-104 raw / 66-88 efektif).
        assert_eq!(r.floors.len(), 5);
        assert_eq!(roadmap::floors().len(), 5);
        assert!(roadmap::floors().iter().all(|f| !f.optional));
        assert_eq!(roadmap::all_topics().len(), 28);
        let core_counts: Vec<usize> = r.floors.iter().map(|f| f.topics.len()).collect();
        assert_eq!(core_counts, vec![6, 5, 6, 3, 8]);
        let raw_min: u32 = r.floors.iter().map(|f| f.weeks.min).sum();
        let raw_max: u32 = r.floors.iter().map(|f| f.weeks.max).sum();
        assert_eq!((raw_min, raw_max), (79, 104));
        assert_eq!(
            (r.assumptions.total_effective.min, r.assumptions.total_effective.max),
            (66, 88)
        );

        // Floor 5 recommendedFloor (topic-21..28).
        let f5 = roadmap::floor(5).unwrap();
        let rec_floors: Vec<Option<u32>> =
            f5.topics.iter().map(|t| t.recommended_floor).collect();
        assert_eq!(
            rec_floors,
            vec![
                Some(1),
                Some(2),
                Some(4),
                Some(2),
                Some(4),
                Some(4),
                Some(2),
                Some(4)
            ]
        );

        // Floor 7 Optional DLC ("Sayap GenAI & Agen", topics 29..34 + Boss 7).
        let dlc = roadmap::dlc_floor();
        assert_eq!(dlc.id, 7);
        assert_eq!(dlc.floor_number, 7);
        assert!(dlc.optional);
        assert_eq!(dlc.topics.len(), 6);
        assert_eq!(dlc.boss.id, "boss-7");
        assert_eq!(dlc.boss.name, "Ilusionis Halusinasi Agung");
        assert_eq!(dlc.boss.badge.id, "badge-f7");
        assert_eq!(dlc.boss.relic.id, "relic-boss-7");
        assert_eq!(roadmap::floor(7), Some(dlc));
        assert!(roadmap::floor(6).is_none());
        assert!(roadmap::floor(0).is_none());
        assert!(roadmap::floor(8).is_none());

        // Combined totals with DLC.
        assert_eq!(roadmap::all_floors_with_dlc().len(), 6);
        assert_eq!(roadmap::all_topics_with_dlc().len(), 34);
        assert_eq!(roadmap::core_boss_ids().len(), 5);
        assert_eq!(roadmap::all_boss_ids_with_dlc().len(), 6);

        // Tower Floor 6 quests canonical m1..m7 + relic + guardian name.
        assert_eq!(r.tower_floor.guardian_name, "Cermin Puncak");
        assert_eq!(r.tower_floor.quests.len(), 7);
        let quest_ids: Vec<&str> = r.tower_floor.quests.iter().map(|q| q.id.as_str()).collect();
        assert_eq!(quest_ids, CANONICAL_TOWER_QUEST_IDS);
        assert!(r.tower_floor.quests.iter().all(|q| !q.relic.is_empty()));

        // normalize_tower_quest_id handles canonical + legacy master-1..7 + tower-1..7.
        for i in 1..=7 {
            let expected = CANONICAL_TOWER_QUEST_IDS[i - 1];
            assert_eq!(normalize_tower_quest_id(&format!("m{i}")), Some(expected));
            assert_eq!(normalize_tower_quest_id(&format!("  M{i} ")), Some(expected));
            assert_eq!(normalize_tower_quest_id(&format!("master-{i}")), Some(expected));
            assert_eq!(normalize_tower_quest_id(&format!("MASTER-{i}")), Some(expected));
            assert_eq!(normalize_tower_quest_id(&format!("tower-{i}")), Some(expected));
        }
        assert_eq!(normalize_tower_quest_id("master-8"), None);
        assert_eq!(normalize_tower_quest_id("topic-1"), None);

        // Avatars, relics (13 core + 1 DLC = 14 roadmap; + 7 tower = 21 total), badges (5 core + 1 DLC = 6).
        assert_eq!(r.avatars.len(), 4);
        assert_eq!(roadmap::all_relics().len(), 13);
        assert_eq!(roadmap::dlc_relics().len(), 1);
        assert_eq!(roadmap::all_relics_with_dlc().len(), 14);
        assert_eq!(roadmap::all_relics_with_dlc().len() + r.tower_floor.quests.len(), 21);
        assert_eq!(roadmap::all_badges().len(), 5);
        assert_eq!(roadmap::dlc_badges().len(), 1);
        assert_eq!(roadmap::dlc_badges()[0].id, "badge-f7");
        assert_eq!(roadmap::all_badges_with_dlc().len(), 6);

        // Topic lookups & floor mapping covering 1..=34.
        assert_eq!(roadmap::floor_for_topic_number(1), 1);
        assert_eq!(roadmap::floor_for_topic_number(11), 2);
        assert_eq!(roadmap::floor_for_topic_number(17), 3);
        assert_eq!(roadmap::floor_for_topic_number(20), 4);
        assert_eq!(roadmap::floor_for_topic_number(28), 5);
        assert_eq!(roadmap::floor_for_topic_number(29), 7);
        assert_eq!(roadmap::floor_for_topic_number(34), 7);
        assert_eq!(roadmap::try_floor_for_topic_number(29), Some(7));
        assert_eq!(roadmap::try_floor_for_topic_number(34), Some(7));
        assert_eq!(roadmap::try_floor_for_topic_number(35), None);
        assert_eq!(roadmap::topic_by_number(1).unwrap().name, "Matematika dasar");
        assert_eq!(roadmap::topic_by_id("topic-28").unwrap().floor_id, 5);
        assert_eq!(roadmap::topic_by_id("topic-29").unwrap().floor_id, 7);
        assert_eq!(roadmap::topic_by_number(34).unwrap().floor_id, 7);
        for num in 1..=34 {
            assert!(roadmap::topic_by_number(num).is_some(), "topik {num}");
        }
        assert!(roadmap::topic_by_number(35).is_none());
    }

    #[test]
    fn floor_contents_parse_and_match_v21_structure() {
        let f1 = content::floor_content(1).unwrap();
        assert_eq!(f1.review_status, "reviewed");
        assert_eq!(f1.floor, 1);
        assert_eq!(f1.topics.len(), 6);
        assert_eq!(f1.boss.name, "Raja Matematika");
        assert_eq!(f1.boss.phases.len(), 6);

        let f2 = content::floor_content(2).unwrap();
        assert_eq!(f2.review_status, "reviewed");
        assert_eq!(f2.boss.name, "Golem Hutan Keputusan");
        assert_eq!(f2.boss.phases.len(), 6);
        let p6 = &f2.boss.phases[5];
        assert_eq!(p6.title.as_deref(), Some("Gema Lantai 1"));
        assert_eq!(p6.variants[0].spell_id.as_deref(), Some("s5"));
        assert_eq!(p6.variants[1].spell_id.as_deref(), Some("s2"));

        let f3 = content::floor_content(3).unwrap();
        assert_eq!(f3.review_status, "reviewed");
        assert_eq!(f3.boss.name, "Hydra Arsitek Neural");
        assert_eq!(f3.boss.phases.len(), 7);
        assert_eq!(f3.topics[0].mini_lab.as_deref(), Some("neuron"));
        assert_eq!(f3.topics[4].mini_lab.as_deref(), Some("softmax"));

        let f4 = content::floor_content(4).unwrap();
        assert_eq!(f4.review_status, "reviewed");
        assert_eq!(f4.boss.name, "Kolosus Mecha-IoT");
        assert_eq!(f4.boss.phases.len(), 5);
        assert_eq!(f4.topics[1].mini_lab.as_deref(), Some("quant"));
        assert_eq!(f4.topics[2].mini_lab.as_deref(), Some("latency"));

        let f5 = content::floor_content(5).unwrap();
        assert_eq!(f5.review_status, "reviewed-wave2");
        assert_eq!(f5.boss.name, "Raja Deadline Agung");
        assert_eq!(f5.boss.phases.len(), 8);
        assert_eq!(f5.topics.len(), 8);
        assert!(f5.topics.iter().all(|t| t.relic.is_some()));
        assert!(f5
            .topics
            .iter()
            .all(|t| t.evidence_hint.as_ref().is_some_and(|h| !h.is_empty())));

        let f6 = content::floor6_content();
        assert_eq!(f6.review_status, "reviewed-wave2");
        assert_eq!(f6.floor, 6);
        assert!(f6.steps_are_suggestions);
        assert_eq!(f6.quests.len(), 7);
        assert_eq!(f6.specializations.len(), 5);
        assert_eq!(f6.guardian.name, "Cermin Puncak");
        assert_eq!(f6.guardian.reflection_prompts.len(), 5);
        assert_eq!(f6.certificate.title, "Piagam Penyelesai Peta Belajar");
        assert!(f6.quests.iter().all(|q| q.xp == 150));
        assert!(f6.quests.iter().all(|q| q.steps.len() >= 4));

        // Floor 7 DLC content.
        let dlc = content::dlc_content();
        assert_eq!(content::floor_content(7), Some(dlc));
        assert_eq!(dlc.review_status, "reviewed-v2");
        assert_eq!(dlc.floor, 7);
        assert_eq!(dlc.topics.len(), 6);
        assert_eq!(dlc.boss.name, "Ilusionis Halusinasi Agung");
        assert_eq!(dlc.boss.phases.len(), 5);
        assert!(dlc
            .topics
            .iter()
            .all(|t| t.evidence_hint.as_ref().is_some_and(|h| !h.is_empty())));
        assert_eq!(dlc.topics[1].mini_lab.as_deref(), Some("llmSampling"));
        assert_eq!(dlc.topics[4].mini_lab.as_deref(), Some("lora"));
        assert_eq!(dlc.topics[5].mini_lab.as_deref(), Some("rlGrid"));

        assert!(content::floor_content(0).is_none());
        assert!(content::floor_content(6).is_none());
        assert!(content::floor_content(8).is_none());

        // Aggregate counts across all 6 bosses & 34 topics.
        assert_eq!(content::all_floor_contents().len(), 5);
        let all_contents = content::all_floor_contents_with_dlc();
        assert_eq!(all_contents.len(), 6);

        let total_topics: usize = all_contents.iter().map(|f| f.topics.len()).sum();
        let total_quizzes: usize = all_contents
            .iter()
            .flat_map(|f| f.topics.iter())
            .map(|t| t.quiz.len())
            .sum();
        assert_eq!(total_topics, 34);
        assert_eq!(total_quizzes, 170);

        let total_phases: usize = all_contents.iter().map(|f| f.boss.phases.len()).sum();
        let total_variants: usize = all_contents
            .iter()
            .flat_map(|f| f.boss.phases.iter())
            .map(|p| p.variants.len())
            .sum();
        let interactive_variants: usize = all_contents
            .iter()
            .flat_map(|f| f.boss.phases.iter())
            .flat_map(|p| p.variants.iter())
            .filter(|v| v.interactive_challenge.is_some())
            .count();
        assert_eq!(total_phases, 37);
        assert_eq!(total_variants, 74);
        assert_eq!(interactive_variants, 30);

        // Verify all 148 verified free references (98 pemula + 50 lanjutan, 0 null URLs).
        let per_floor_refs: Vec<usize> = vec![
            f1.topics.iter().map(|t| t.references.len()).sum(),
            f2.topics.iter().map(|t| t.references.len()).sum(),
            f3.topics.iter().map(|t| t.references.len()).sum(),
            f4.topics.iter().map(|t| t.references.len()).sum(),
            f5.topics.iter().map(|t| t.references.len()).sum(),
            f6.quests.iter().map(|q| q.references.len()).sum(),
            dlc.topics.iter().map(|t| t.references.len()).sum(),
        ];
        assert_eq!(per_floor_refs, vec![20, 25, 21, 12, 20, 31, 19]);
        let all_refs: Vec<&ContentReference> = all_contents
            .iter()
            .flat_map(|f| f.topics.iter())
            .flat_map(|t| t.references.iter())
            .chain(f6.quests.iter().flat_map(|q| q.references.iter()))
            .collect();
        assert_eq!(all_refs.len(), 148);
        assert!(all_refs.iter().all(|r| {
            r.url
                .as_deref()
                .is_some_and(|u| u.starts_with("http://") || u.starts_with("https://"))
        }));
        let pemula = all_refs
            .iter()
            .filter(|r| r.level == Some(ReferenceLevel::Pemula))
            .count();
        let lanjutan = all_refs
            .iter()
            .filter(|r| r.level == Some(ReferenceLevel::Lanjutan))
            .count();
        assert_eq!((pemula, lanjutan), (98, 50));
    }

    #[test]
    fn lesson_and_boss_activities_match_exact_v21_counts() {
        // Exact chunks & review cards per floor: F1..F6 (core) + F7 (DLC).
        let expected_floors = [
            (1u32, "reviewed", 26usize, 34usize),
            (2, "reviewed", 28, 45),
            (3, "reviewed", 31, 37),
            (4, "reviewed", 13, 15),
            (5, "reviewed-wave2", 30, 31),
            (6, "reviewed-wave2", 20, 20),
            (7, "reviewed-v2", 18, 24),
        ];

        assert_eq!(lessons::all_lesson_files().len(), 6);
        assert_eq!(lessons::all_lesson_files_with_dlc().len(), 7);
        assert_eq!(lessons::lessons_for_floor(7), Some(lessons::dlc_lessons()));
        assert!(lessons::floor_lessons(0).is_none());
        assert!(lessons::floor_lessons(8).is_none());

        let mut total_chunks = 0usize;
        let mut total_reviews = 0usize;
        let mut total_terms = 0usize;
        let mut total_steps = 0usize;
        let mut total_real_tasks = 0usize;
        let mut visual_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut code_blocks_with_lang = 0usize;
        let mut lesson_practice_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut boss_practice_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut slider_labs: BTreeSet<String> = BTreeSet::new();
        let mut sandbox_modes: BTreeSet<PredictSandboxMode> = BTreeSet::new();

        for (floor, expected_status, expected_chunks, expected_reviews) in expected_floors {
            let file = lessons::floor_lessons(floor).unwrap();
            assert_eq!(file.floor, floor);
            assert_eq!(file.review_status, expected_status, "lantai {floor}");

            let chunks: Vec<&LessonChunk> = file
                .topics
                .iter()
                .flat_map(|t| t.chunks.iter())
                .chain(file.quests.iter().flat_map(|q| q.chunks.iter()))
                .collect();
            assert_eq!(chunks.len(), expected_chunks, "chunks lantai {floor}");
            let floor_reviews: usize = chunks.iter().map(|c| c.review_items.len()).sum();
            assert_eq!(floor_reviews, expected_reviews, "review lantai {floor}");

            total_chunks += chunks.len();
            total_reviews += floor_reviews;

            for chunk in chunks {
                total_terms += chunk.terms.len();
                total_steps += chunk.steps.len();
                if chunk.real_task.is_some() {
                    total_real_tasks += 1;
                }

                let visual = chunk.visual.as_ref().expect("setiap chunk punya visual");
                let vkey = match visual {
                    LessonVisual::DotGrid { .. } => "dotGrid",
                    LessonVisual::Bars { .. } => "bars",
                    LessonVisual::LinePlot { .. } => "linePlot",
                    LessonVisual::MatrixGrid { .. } => "matrixGrid",
                    LessonVisual::CodeBlock { language, .. } => {
                        if language.is_some() {
                            code_blocks_with_lang += 1;
                        }
                        "codeBlock"
                    }
                    LessonVisual::InteractiveLab { .. } => "interactiveLab",
                    LessonVisual::Unknown => panic!("visual tidak dikenal pada {}", chunk.chunk_id),
                };
                *visual_counts.entry(vkey).or_default() += 1;

                for act in &chunk.practice {
                    assert_ne!(act.kind(), "unknown", "aktivitas unknown di {}", chunk.chunk_id);
                    assert!(!act.id().is_empty());
                    assert!(!act.prompt_text().is_empty());
                    assert!(!act.why().is_empty());
                    *lesson_practice_counts.entry(act.kind()).or_default() += 1;
                    match act {
                        LessonPracticeActivity::SliderChallenge { lab_id, .. } => {
                            slider_labs.insert(lab_id.clone());
                        }
                        LessonPracticeActivity::PredictSandbox { mode, .. } => {
                            sandbox_modes.insert(*mode);
                        }
                        _ => {}
                    }
                }
            }
        }

        // Collect all 30 boss interactiveChallenge activities.
        for fc in content::all_floor_contents_with_dlc() {
            for phase in &fc.boss.phases {
                for variant in &phase.variants {
                    if let Some(ch) = variant.interactive_challenge.as_deref() {
                        assert_ne!(ch.kind(), "unknown");
                        assert!(!ch.id().is_empty());
                        assert!(!ch.prompt_text().is_empty());
                        assert!(!ch.why().is_empty());
                        *boss_practice_counts.entry(ch.kind()).or_default() += 1;
                        match ch {
                            LessonPracticeActivity::SliderChallenge { lab_id, .. } => {
                                slider_labs.insert(lab_id.clone());
                            }
                            LessonPracticeActivity::PredictSandbox { mode, .. } => {
                                sandbox_modes.insert(*mode);
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        // Exact aggregate curriculum counts (#96).
        assert_eq!(total_chunks, 166);
        assert_eq!(total_reviews, 206);
        assert_eq!(total_terms, 345);
        assert_eq!(total_steps, 991);
        assert_eq!(total_real_tasks, 83);

        // Exact visual counts (166 total, 0 unknown).
        assert_eq!(visual_counts.get("bars").copied().unwrap_or(0), 71);
        assert_eq!(visual_counts.get("codeBlock").copied().unwrap_or(0), 42);
        assert_eq!(code_blocks_with_lang, 35);
        assert_eq!(visual_counts.get("dotGrid").copied().unwrap_or(0), 20);
        assert_eq!(visual_counts.get("matrixGrid").copied().unwrap_or(0), 17);
        assert_eq!(visual_counts.get("linePlot").copied().unwrap_or(0), 16);
        assert_eq!(visual_counts.values().sum::<usize>(), 166);

        // Exact 500 lesson + 30 boss = 530 practices across all 9 formats.
        let lesson_total: usize = lesson_practice_counts.values().sum();
        let boss_total: usize = boss_practice_counts.values().sum();
        assert_eq!(lesson_total, 500);
        assert_eq!(boss_total, 30);
        assert_eq!(lesson_total + boss_total, 530);

        let check_kind = |kind: &str, exp_lesson: usize, exp_boss: usize| {
            assert_eq!(
                lesson_practice_counts.get(kind).copied().unwrap_or(0),
                exp_lesson,
                "lesson count for {kind}"
            );
            assert_eq!(
                boss_practice_counts.get(kind).copied().unwrap_or(0),
                exp_boss,
                "boss count for {kind}"
            );
        };
        check_kind("fillNumber", 181, 0);
        check_kind("choice", 157, 0);
        check_kind("spotTheBug", 41, 9);
        check_kind("pipelineBuilder", 39, 3);
        check_kind("scenarioBranch", 30, 8);
        check_kind("sliderChallenge", 15, 10);
        check_kind("match", 17, 0);
        check_kind("order", 12, 0);
        check_kind("predictSandbox", 8, 0);

        // All 12 slider labs & all 7 predictSandbox modes present.
        let expected_labs: BTreeSet<String> = [
            "diffusion",
            "expLog",
            "gradient",
            "latency",
            "llmSampling",
            "lora",
            "neuron",
            "overfit",
            "quant",
            "rlGrid",
            "softmax",
            "svd",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        assert_eq!(slider_labs, expected_labs);

        let expected_modes: BTreeSet<PredictSandboxMode> = [
            PredictSandboxMode::AttentionWeb,
            PredictSandboxMode::BackpropFlow,
            PredictSandboxMode::CausalMask,
            PredictSandboxMode::MatrixMult,
            PredictSandboxMode::RegressionMse,
            PredictSandboxMode::SvmMargin,
            PredictSandboxMode::ThresholdRocPr,
        ]
        .into_iter()
        .collect();
        assert_eq!(sandbox_modes, expected_modes);
    }

    #[test]
    fn interactive_lab_visual_deserializes() {
        let raw = r#"{"type":"interactiveLab","labId":"lora","title":"Lab LoRA","config":{"rank":8}}"#;
        let v: LessonVisual = serde_json::from_str(raw).unwrap();
        match v {
            LessonVisual::InteractiveLab {
                lab_id,
                title,
                config,
            } => {
                assert_eq!(lab_id, "lora");
                assert_eq!(title.as_deref(), Some("Lab LoRA"));
                assert_eq!(config.unwrap()["rank"], 8);
            }
            other => panic!("expected InteractiveLab, got {other:?}"),
        }
    }
}
