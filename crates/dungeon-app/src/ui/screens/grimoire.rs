//! Grimoire & Dojo (`GrimoirePage.tsx` v2, 583 baris).
//!
//! Kartu mantra (spell) + scroll + seluruh chunk pelajaran per lantai,
//! skor kuis terbaik per topik, dan Dojo: latihan soal berbobot riwayat dari
//! topik yang sudah dikalahkan (`build_dojo_question_set`).

use std::collections::BTreeMap;

use dungeon_core::{
    lesson_engine::{get_lesson_chunks_for_topic_number, is_chunk_complete, LessonChunkProgress},
    reducer::Action,
    spellbook::{build_dojo_question_set, DojoQuestion, DOJO_CORRECT_XP, DOJO_DAILY_XP_CAP},
    state::DojoDailyXp,
};
use dungeon_data::lessons::LessonChunk;
use egui::Ui;

use crate::{
    app::{today_key, App, Dialog},
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

/// Satu sesi Dojo.
pub struct DojoSession {
    pub questions: Vec<DojoQuestion>,
    pub index: usize,
    pub selected: Option<usize>,
    pub correct_count: i64,
    pub xp_earned: i64,
    pub finished: bool,
}

#[derive(Default)]
pub struct GrimoireUi {
    pub floor_tab: u32,
    pub dojo: Option<DojoSession>,
}

impl GrimoireUi {
    fn floor_tab(&self) -> u32 {
        if self.floor_tab == 0 {
            1
        } else {
            self.floor_tab
        }
    }
}

/// XP Dojo efektif hari ini (0 bila catatan terakhir berasal dari hari lain).
fn effective_dojo_daily_xp(dojo: &DojoDailyXp, today: &str) -> i64 {
    if dojo.date == today {
        dojo.xp
    } else {
        0
    }
}

/// Indeks chunk pertama yang belum selesai, atau `0` jika semua sudah selesai.
fn next_incomplete_chunk_index(
    chunks: &[&LessonChunk],
    progress: &BTreeMap<String, LessonChunkProgress>,
) -> usize {
    chunks
        .iter()
        .position(|c| !is_chunk_complete(c, progress))
        .unwrap_or(0)
}

pub fn show_grimoire(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Book, "GRIMOIRE & DOJO", 16.0, color::GREEN);
    ui.label(theme::vt_text(
        "Kumpulan mantra (rumus), scroll, chunk pelajaran, dan Dojo latihan soal.",
        20.0,
        color::MUTED,
    ));
    ui.add_space(8.0);

    // Dojo di atas (bila sesi berjalan). Sesi diambil keluar dulu supaya
    // `show_dojo` bisa memanggil `app.apply` tanpa pinjam ganda.
    let mut dojo_open = app.grimoire.dojo.is_some();
    if dojo_open {
        if let Some(mut session) = app.grimoire.dojo.take() {
            let mut close = false;
            show_dojo(app, ui, &mut session, &mut close);
            if !close {
                app.grimoire.dojo = Some(session);
            }
        }
        dojo_open = app.grimoire.dojo.is_some();
    }

    if !dojo_open {
        let today = today_key();
        let daily_xp = effective_dojo_daily_xp(&app.state.dojo_daily_xp, &today);
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.set_min_width(ui.available_width());
            sprites::icon_pixel_label(ui, UiIcon::Dojo, "DOJO", 12.0, color::GOLD);
            ui.add_space(4.0);
            ui.label(theme::vt_text(
                &format!(
                    "Latihan soal dari topik yang sudah dikalahkan (+{DOJO_CORRECT_XP} XP/benar). XP Dojo hari ini: {daily_xp}/{DOJO_DAILY_XP_CAP} XP (batas harian {DOJO_DAILY_XP_CAP} XP)."
                ),
                20.0,
                color::CREAM,
            ));
            if daily_xp >= DOJO_DAILY_XP_CAP {
                ui.label(theme::vt_text(
                    "Batas XP harian tercapai — tetap bisa berlatih untuk mempertajam ingatan.",
                    18.0,
                    color::GOLD,
                ));
            }
            let can_start = !app.state.completed_rooms.is_empty();
            if !can_start {
                ui.label(theme::vt_text(
                    "Selesaikan satu ruangan dulu untuk membuka Dojo.",
                    19.0,
                    color::MUTED,
                ));
            }
            ui.add_space(6.0);
            let (bg, fg) = if can_start {
                (color::GOLD_DARK, color::CREAM)
            } else {
                (color::DUNGEON, color::MUTED)
            };
            if theme::pixel_icon_button_full_width(ui, UiIcon::Dojo, "Mulai Latihan Dojo", bg, fg)
                .clicked()
            {
                if !can_start {
                    app.play_sfx(SfxKind::Fizzle);
                    app.toast =
                        Some("Selesaikan satu ruangan dulu untuk membuka Dojo.".to_string());
                } else {
                    app.play_sfx(SfxKind::Click);
                    let questions = build_dojo_question_set(
                        &app.state.completed_rooms,
                        &app.state.question_stats,
                        10,
                        &mut app.rng,
                    );
                    if questions.is_empty() {
                        app.toast =
                            Some("Dojo belum punya soal — selesaikan ruangan dulu.".to_string());
                    } else {
                        app.grimoire.dojo = Some(DojoSession {
                            questions,
                            index: 0,
                            selected: None,
                            correct_count: 0,
                            xp_earned: 0,
                            finished: false,
                        });
                    }
                }
            }
        });
        ui.add_space(8.0);
    }

    // Tab lantai (L1–L5, rapi di satu baris 360 dp, semua ≥ 48×48 dp).
    ui.horizontal_wrapped(|ui| {
        for floor_id in 1..=5u32 {
            let active = app.grimoire.floor_tab() == floor_id;
            if theme::pixel_chip(ui, &format!("L{floor_id}"), active).clicked() {
                app.play_sfx(SfxKind::Click);
                app.grimoire.floor_tab = floor_id;
            }
        }
    });
    ui.add_space(8.0);

    let floor_id = app.grimoire.floor_tab();
    let Some(floor) = dungeon_data::roadmap::floor(floor_id) else {
        return;
    };
    let Some(content) = dungeon_data::content::floor_content(floor_id) else {
        return;
    };
    let theme_color = sprites::parse_hex(&floor.theme_color);

    for topic in &floor.topics {
        let Some(tc) = content.topics.iter().find(|t| t.topic_id == topic.number) else {
            continue;
        };
        let unlocked = app.state.spells_unlocked.iter().any(|s| s == &tc.spell.id);
        let done = app.state.completed_rooms.iter().any(|r| r == &topic.id);
        theme::pixel_box(
            ui,
            if unlocked {
                PixelBox::Normal
            } else {
                PixelBox::Red
            },
            |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    sprites::show(ui, &sprites::BOOK, theme_color, 38.0);
                    ui.vertical(|ui| {
                        ui.label(theme::pixel_text(
                            &format!("No.{} — {}", topic.number, topic.name),
                            11.0,
                            if done { color::GREEN } else { color::CREAM },
                        ));
                        ui.label(theme::vt_text(
                            &format!("Mantra: {}", tc.spell.name),
                            21.0,
                            color::GOLD,
                        ));
                    });
                });
                ui.add_space(4.0);

                if unlocked {
                    for formula in &tc.spell.formulas {
                        ui.label(theme::vt_text(&format!("• {formula}"), 20.0, color::CREAM));
                    }
                    ui.label(theme::vt_text(
                        &format!("Scroll: {} paragraf", tc.scroll.paragraphs.len()),
                        19.0,
                        color::MUTED,
                    ));
                    if let Some(best) = app.state.best_score_by_topic.get(&topic.id) {
                        sprites::icon_label(
                            ui,
                            UiIcon::Trophy,
                            &format!("Skor kuis terbaik: {best}%"),
                            19.0,
                            color::GREEN,
                        );
                    }
                    ui.add_space(6.0);

                    let chunks = get_lesson_chunks_for_topic_number(topic.number);
                    let completed_chunks = chunks
                        .iter()
                        .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
                        .count();
                    let all_chunks_done = !chunks.is_empty() && completed_chunks == chunks.len();
                    let next_idx =
                        next_incomplete_chunk_index(&chunks, &app.state.lesson_progress);

                    ui.horizontal_wrapped(|ui| {
                        if theme::pixel_icon_button(
                            ui,
                            UiIcon::Scroll,
                            "Baca Scroll",
                            color::DUNGEON,
                            color::CYAN,
                        )
                        .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.dialog = Some(Dialog::Scroll {
                                topic_id: topic.id.clone(),
                            });
                        }
                        if let Some(next_chunk) = chunks.get(next_idx) {
                            let lesson_label = if all_chunks_done {
                                format!("Ulang Chunk 1/{}", chunks.len())
                            } else {
                                format!("Lanjut Chunk {}/{}", next_idx + 1, chunks.len())
                            };
                            if theme::pixel_icon_button(
                                ui,
                                UiIcon::Book,
                                &lesson_label,
                                color::DUNGEON,
                                color::GOLD,
                            )
                            .clicked()
                            {
                                app.play_sfx(SfxKind::Click);
                                app.open_lesson(&next_chunk.chunk_id);
                            }
                        }
                    });

                    // Tampilkan seluruh chunk topik ini sebagai chip klik ≥ 48 dp
                    // dengan indikator selesai vs belum selesai.
                    if !chunks.is_empty() {
                        ui.add_space(6.0);
                        sprites::icon_label(
                            ui,
                            if all_chunks_done {
                                UiIcon::Check
                            } else {
                                UiIcon::Book
                            },
                            &format!("Chunk Pelajaran ({completed_chunks}/{})", chunks.len()),
                            18.0,
                            if all_chunks_done {
                                color::GREEN
                            } else {
                                color::GOLD
                            },
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            for (idx, chunk) in chunks.iter().enumerate() {
                                let c_done = is_chunk_complete(chunk, &app.state.lesson_progress);
                                let is_next = !all_chunks_done && idx == next_idx;
                                let icon = if c_done { UiIcon::Check } else { UiIcon::Play };
                                let chip_label = format!("{}. {}", idx + 1, chunk.title);
                                if theme::pixel_icon_chip(ui, icon, &chip_label, is_next).clicked()
                                {
                                    app.play_sfx(SfxKind::Click);
                                    app.open_lesson(&chunk.chunk_id);
                                }
                            }
                        });
                    }
                } else {
                    sprites::icon_label(
                        ui,
                        UiIcon::Lock,
                        "Mantra terkunci — kalahkan monster ruangan ini untuk membuka.",
                        19.0,
                        color::MUTED,
                    );
                }
            },
        );
        ui.add_space(4.0);
    }
}

/// Panel Dojo: satu soal per langkah, pilihan jawaban ≥ 48 dp, umpan balik,
/// XP & statistik dicatat sekali lewat `Action::AwardDojoAnswerXp`.
fn show_dojo(app: &mut App, ui: &mut Ui, session: &mut DojoSession, close: &mut bool) {
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        ui.set_min_width(ui.available_width());
        sprites::icon_pixel_label(ui, UiIcon::Dojo, "DOJO — LATIHAN", 12.0, color::GOLD);
        ui.add_space(6.0);

        if session.finished {
            sprites::icon_label(
                ui,
                UiIcon::Trophy,
                &format!(
                    "Selesai! Benar {}/{} · XP Dojo diperoleh: +{} XP",
                    session.correct_count,
                    session.questions.len(),
                    session.xp_earned
                ),
                22.0,
                color::GREEN,
            );
            ui.add_space(8.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Check,
                "Tutup Dojo",
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                *close = true;
            }
            return;
        }

        let Some(dq) = session.questions.get(session.index) else {
            session.finished = true;
            return;
        };
        let total = session.questions.len();
        ui.label(theme::vt_text(
            &format!(
                "Soal {}/{} · Topik: {} (bobot {})",
                session.index + 1,
                total,
                dq.question.spell_name,
                dq.weight
            ),
            19.0,
            color::MUTED,
        ));
        ui.label(theme::vt_text(&dq.question.question, 21.0, color::CREAM));
        ui.add_space(6.0);

        let selected = session.selected;
        for (i, opt) in dq.question.shuffled_options.iter().enumerate() {
            let chosen = selected == Some(i);
            let bg = if selected.is_some() {
                if opt.is_correct {
                    color::GREEN_DARK
                } else if chosen {
                    color::RED_DARK
                } else {
                    color::DUNGEON
                }
            } else {
                color::DUNGEON
            };
            let label = format!("{}. {}", (b'A' + i as u8) as char, opt.text);
            let resp = if selected.is_some() && opt.is_correct {
                theme::pixel_icon_button_full_width(ui, UiIcon::Check, &label, bg, color::CREAM)
            } else if chosen && !opt.is_correct {
                theme::pixel_icon_button_full_width(ui, UiIcon::Cross, &label, bg, color::CREAM)
            } else {
                theme::pixel_button_full_width(ui, &label, bg, color::CREAM)
            };
            if resp.clicked() && selected.is_none() {
                session.selected = Some(i);
                let correct = opt.is_correct;
                if correct {
                    session.correct_count += 1;
                    app.play_sfx(SfxKind::Attack);
                } else {
                    app.play_sfx(SfxKind::PlayerHit);
                }
                // `AwardDojoAnswerXp` sudah memperbarui `question_stats` sekaligus
                // menghitung XP harian (maks `DOJO_DAILY_XP_CAP`) di reducer.
                let xp_before = app.state.xp;
                app.apply(Action::AwardDojoAnswerXp {
                    question_id: dq.question.id.clone(),
                    is_correct: correct,
                });
                let gained = (app.state.xp - xp_before).max(0);
                session.xp_earned += gained;
            }
            ui.add_space(4.0);
        }

        if let Some(i) = selected {
            let opt = &dq.question.shuffled_options[i];
            ui.add_space(4.0);
            if opt.is_correct {
                sprites::icon_label(ui, UiIcon::Check, "Benar!", 21.0, color::GREEN);
            } else {
                sprites::icon_label(
                    ui,
                    UiIcon::Cross,
                    "Salah — jawaban benar ditandai hijau.",
                    21.0,
                    color::RED,
                );
            }
            ui.label(theme::vt_text(&dq.question.explanation, 19.0, color::MUTED));
            ui.add_space(8.0);
            let last = session.index + 1 >= total;
            let (icon, label) = if last {
                (UiIcon::Trophy, "Lihat Hasil")
            } else {
                (UiIcon::Play, "Soal Berikutnya")
            };
            if theme::pixel_icon_button_full_width(ui, icon, label, color::GREEN_DARK, color::CREAM)
                .clicked()
            {
                if last {
                    session.finished = true;
                    app.play_sfx(if session.correct_count > 0 {
                        SfxKind::Victory
                    } else {
                        SfxKind::Click
                    });
                } else {
                    app.play_sfx(SfxKind::Click);
                    session.index += 1;
                    session.selected = None;
                }
            }
        }

        ui.add_space(6.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Back,
            "Keluar Dojo",
            color::DUNGEON,
            color::MUTED,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            *close = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_core::{
        reducer::{ActionContext, Reducer},
        state::GameState,
    };

    #[test]
    fn dojo_daily_xp_respects_date_and_core_cap_constant() {
        assert_eq!(DOJO_DAILY_XP_CAP, 20);
        let yesterday = DojoDailyXp {
            date: "2026-12-17".to_string(),
            xp: 20,
        };
        assert_eq!(effective_dojo_daily_xp(&yesterday, "2026-12-18"), 0);
        assert_eq!(effective_dojo_daily_xp(&yesterday, "2026-12-17"), 20);
    }

    #[test]
    fn dojo_award_action_alone_updates_question_stats_once_and_caps_at_20_xp() {
        let ctx = ActionContext {
            today_key: "2026-12-18".to_string(),
            now_iso: "2026-12-18T10:00:00Z".to_string(),
        };
        let mut state = GameState::default();
        // Jawab 12 soal benar di Dojo -> seen per soal = 1 (tidak double-count),
        // XP harian mentok di DOJO_DAILY_XP_CAP (20 XP).
        for idx in 0..12 {
            let qid = format!("t1q{}", idx % 5 + 1);
            let (next, _) = Reducer::apply(
                state,
                Action::AwardDojoAnswerXp {
                    question_id: qid,
                    is_correct: true,
                },
                &ctx,
            );
            state = next;
        }
        let total_seen: u32 = state.question_stats.values().map(|s| s.seen).sum();
        assert_eq!(total_seen, 12);
        assert_eq!(state.dojo_daily_xp.xp, DOJO_DAILY_XP_CAP);
        assert_eq!(state.xp, DOJO_DAILY_XP_CAP);
    }

    #[test]
    fn next_incomplete_chunk_index_selects_first_incomplete_then_wraps() {
        let chunks = get_lesson_chunks_for_topic_number(2);
        assert!(chunks.len() >= 3);
        let mut progress = BTreeMap::new();
        assert_eq!(next_incomplete_chunk_index(&chunks, &progress), 0);

        progress.insert(
            chunks[0].chunk_id.clone(),
            LessonChunkProgress {
                done: true,
                attempts: 1,
                attempted_activities: Vec::new(),
            },
        );
        assert_eq!(next_incomplete_chunk_index(&chunks, &progress), 1);

        for c in &chunks {
            progress.insert(
                c.chunk_id.clone(),
                LessonChunkProgress {
                    done: true,
                    attempts: 1,
                    attempted_activities: Vec::new(),
                },
            );
        }
        assert_eq!(next_incomplete_chunk_index(&chunks, &progress), 0);
    }
}
