//! Menara Master (`TowerPage.tsx` v2, 1299 baris).
//!
//! 7 quest Road to Master (pelajaran bertahap, langkah + bukti), spesialisasi,
//! Penjaga Puncak (refleksi Cermin Puncak), dan Piagam Kelulusan.

use std::collections::BTreeMap;

use dungeon_core::{
    formulas::get_level_progress,
    lesson_engine::{get_lesson_chunks_for_quest, is_chunk_complete},
    reducer::Action,
    spellbook::{
        are_all_reflections_answered, can_complete_tower_quest, can_tick_tower_step,
        can_unlock_cermin_puncak, format_certificate_summary_text, get_tower_quest_step_progress,
        tower_relics, CertificateSummaryInput,
    },
};
use egui::Ui;

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

#[derive(Default)]
pub struct TowerUi {
    pub selected_quest: Option<String>,
    pub reflection_inputs: BTreeMap<String, String>,
    pub show_certificate: bool,
}

pub fn show_tower(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Crown, "MENARA MASTER", 16.0, color::GOLD);
    let f6 = dungeon_data::content::floor6_content();
    ui.label(theme::vt_text(&f6.intro, 20.0, color::MUTED));
    ui.add_space(8.0);

    let completed_count = f6
        .quests
        .iter()
        .filter(|q| is_quest_done(app, &q.id))
        .count();
    let total_quests = f6.quests.len();
    let total_tower_chunks: usize = f6
        .quests
        .iter()
        .map(|q| get_lesson_chunks_for_quest(&q.id).len())
        .sum();
    let done_tower_chunks: usize = f6
        .quests
        .iter()
        .flat_map(|q| get_lesson_chunks_for_quest(&q.id))
        .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
        .count();

    sprites::icon_label(
        ui,
        UiIcon::Trophy,
        &format!(
            "Quest selesai: {completed_count}/{total_quests} · Pelajaran Menara: {done_tower_chunks}/{total_tower_chunks}"
        ),
        20.0,
        color::GREEN,
    );
    ui.add_space(8.0);

    // Daftar 7 quest Road to Master.
    for quest in &f6.quests {
        let done = is_quest_done(app, &quest.id);
        let expanded = app.tower.selected_quest.as_deref() == Some(quest.id.as_str());
        let (ticked, total_steps) =
            get_tower_quest_step_progress(&quest.id, &app.state.tower_steps);
        let chunks = get_lesson_chunks_for_quest(&quest.id);
        let done_chunks = chunks
            .iter()
            .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
            .count();

        theme::pixel_box(
            ui,
            if done {
                PixelBox::Green
            } else {
                PixelBox::Normal
            },
            |ui| {
                ui.horizontal_top(|ui| {
                    sprites::paint_ui_icon(
                        ui,
                        if done { UiIcon::Check } else { UiIcon::Crown },
                        16.0,
                        if done { color::GREEN } else { color::GOLD },
                    );
                    ui.add(
                        egui::Label::new(theme::pixel_text(
                            &quest.title,
                            11.5,
                            if done { color::GREEN } else { color::CREAM },
                        ))
                        .wrap(),
                    );
                });
                ui.add_space(2.0);
                ui.label(theme::vt_text(&quest.summary, 20.0, color::MUTED));
                ui.label(theme::vt_text(
                    &format!(
                        "XP: {} · Relik: {} · Langkah: {ticked}/{total_steps} · Pelajaran: {done_chunks}/{}",
                        quest.xp,
                        quest.relic,
                        chunks.len()
                    ),
                    19.0,
                    color::GOLD,
                ));
                ui.add_space(4.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    if expanded { UiIcon::Cross } else { UiIcon::Eye },
                    if expanded {
                        "Tutup Detail Quest"
                    } else {
                        "Buka Pelajaran & Langkah"
                    },
                    color::DUNGEON,
                    color::CYAN,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.tower.selected_quest = if expanded {
                        None
                    } else {
                        Some(quest.id.clone())
                    };
                }
                if expanded {
                    show_quest_detail(app, ui, quest);
                }
            },
        );
        ui.add_space(6.0);
    }

    // Spesialisasi (syarat langkah m6s3 & penyelesaian quest m6).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Sparkle, "SPESIALISASI", 11.0, color::GOLD);
        ui.label(theme::vt_text(&f6.specialization_note, 19.0, color::MUTED));
        if let Some(spec) = &app.state.specialization {
            sprites::icon_label(
                ui,
                UiIcon::Check,
                &format!("Aktif: {spec}"),
                19.0,
                color::GREEN,
            );
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for spec in &f6.specializations {
                let active = app.state.specialization.as_deref() == Some(spec.as_str());
                if theme::pixel_icon_chip(
                    ui,
                    if active {
                        UiIcon::Check
                    } else {
                        UiIcon::Sparkle
                    },
                    spec,
                    active,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.apply(Action::SetSpecialization {
                        specialization: if active {
                            None
                        } else {
                            Some(spec.clone())
                        },
                    });
                }
            }
        });
    });
    ui.add_space(8.0);

    // Penjaga Puncak (Cermin Puncak).
    let mirror_unlocked = can_unlock_cermin_puncak(&app.state.tower_completed);
    let total_reflections = f6.guardian.reflection_prompts.len();
    let answered_reflections = f6
        .guardian
        .reflection_prompts
        .iter()
        .filter(|p| {
            app.state
                .reflections
                .get(&p.id)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        })
        .count();

    theme::pixel_box(
        ui,
        if mirror_unlocked {
            PixelBox::Gold
        } else {
            PixelBox::Normal
        },
        |ui| {
            sprites::icon_pixel_label(
                ui,
                if mirror_unlocked {
                    UiIcon::Eye
                } else {
                    UiIcon::Lock
                },
                "CERMIN PUNCAK",
                12.0,
                color::GOLD,
            );
            ui.label(theme::vt_text(
                &format!("Penjaga: {}", f6.guardian.name),
                20.0,
                color::CREAM,
            ));
            ui.label(theme::vt_text(&f6.guardian.intro, 19.0, color::MUTED));
            if !mirror_unlocked {
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    sprites::paint_ui_icon(ui, UiIcon::Lock, 16.0, color::MUTED);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!(
                                "Terkunci — selesaikan semua {total_quests} quest Menara Master dulu ({completed_count}/{total_quests})."
                            ),
                            19.0,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                });
            } else {
                ui.add_space(4.0);
                sprites::icon_label(
                    ui,
                    if answered_reflections == total_reflections {
                        UiIcon::Check
                    } else {
                        UiIcon::Scroll
                    },
                    &format!("Refleksi terjawab: {answered_reflections}/{total_reflections}"),
                    19.0,
                    if answered_reflections == total_reflections {
                        color::GREEN
                    } else {
                        color::GOLD
                    },
                );
                ui.add_space(4.0);
                for (idx, prompt) in f6.guardian.reflection_prompts.iter().enumerate() {
                    ui.label(theme::vt_text(
                        &format!("{}. {}", idx + 1, prompt.text),
                        20.0,
                        color::CREAM,
                    ));
                    let mut answer = app
                        .state
                        .reflections
                        .get(&prompt.id)
                        .cloned()
                        .unwrap_or_default();
                    let edit_w = ui.available_width().max(theme::TOUCH_MIN);
                    let resp = ui.add(
                        egui::TextEdit::multiline(&mut answer)
                            .id_salt(("tower_reflection", &prompt.id))
                            .font(egui::TextStyle::Body)
                            .desired_width(edit_w)
                            .desired_rows(2)
                            .min_size(egui::vec2(edit_w, theme::TOUCH_MIN))
                            .hint_text("Tulis refleksimu di sini..."),
                    );
                    if resp.changed() {
                        if answer.chars().count() > 500 {
                            answer = answer.chars().take(500).collect();
                        }
                        app.tower
                            .reflection_inputs
                            .insert(prompt.id.clone(), answer.clone());
                        app.apply(Action::SetReflectionAnswer {
                            prompt_id: prompt.id.clone(),
                            answer,
                        });
                    }
                    ui.add_space(6.0);
                }
            }
        },
    );
    ui.add_space(8.0);

    // Piagam kelulusan (wajib semua 7 quest selesai DAN semua 5 refleksi terjawab).
    let all_reflections_done = are_all_reflections_answered(&app.state.reflections);
    let answered_now = f6
        .guardian
        .reflection_prompts
        .iter()
        .filter(|p| {
            app.state
                .reflections
                .get(&p.id)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        })
        .count();

    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::GradCap, "PIAGAM KELULUSAN", 12.0, color::GOLD);
        if let Some(issued_at) = app.state.certificate_issued_at.clone() {
            let level = get_level_progress(app.state.xp);
            let total_relics = count_all_relics();
            let summary = format_certificate_summary_text(&CertificateSummaryInput {
                player_name: app.state.player_name.clone(),
                level: level.level,
                level_title: level.title.to_string(),
                rooms_defeated: app.state.completed_rooms.len(),
                total_rooms: 28,
                bosses_defeated: app.state.defeated_bosses.len(),
                total_bosses: 5,
                relics_count: app.state.relics.len(),
                total_relics,
                tower_quests_completed: app.state.completed_tower_quests.len(),
                total_tower_quests: f6.quests.len(),
                specialization: app.state.specialization.clone(),
                issued_date_formatted: issued_at.clone(),
            });
            ui.label(theme::vt_text(&f6.certificate.title, 22.0, color::GOLD));
            ui.label(theme::vt_text(&summary, 20.0, color::CREAM));
            ui.label(theme::vt_text(
                &f6.certificate.honest_note,
                19.0,
                color::MUTED,
            ));
            ui.label(theme::vt_text(&f6.certificate.closing, 19.0, color::MUTED));
            ui.label(theme::vt_text(
                &format!("Diterbitkan: {issued_at}"),
                18.0,
                color::MUTED,
            ));
            ui.add_space(6.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Scroll,
                "Salin Ringkasan Piagam",
                color::DUNGEON,
                color::CYAN,
            )
            .clicked()
            {
                app.copy_text_to_clipboard(ui.ctx(), &summary, "Ringkasan piagam disalin!");
            }
        } else if mirror_unlocked && all_reflections_done {
            ui.label(theme::vt_text(
                "Semua 7 quest selesai dan 5/5 refleksi Cermin Puncak terjawab — piagam siap diterbitkan!",
                20.0,
                color::GREEN,
            ));
            ui.add_space(4.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::GradCap,
                "Terbitkan Piagam",
                color::GOLD_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.apply(Action::IssueCertificate);
                app.toast = Some("Piagam Penyelesai Peta Belajar diterbitkan!".to_string());
            }
        } else if mirror_unlocked {
            ui.horizontal_top(|ui| {
                sprites::paint_ui_icon(ui, UiIcon::Lock, 16.0, color::GOLD);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!(
                            "Jawab seluruh refleksi Cermin Puncak dulu untuk membuka Piagam ({answered_now}/{total_reflections} refleksi terjawab)."
                        ),
                        19.0,
                        color::GOLD,
                    ))
                    .wrap(),
                );
            });
            ui.add_space(4.0);
            ui.add_enabled_ui(false, |ui| {
                let _ = theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Lock,
                    &format!("Terbitkan Piagam ({answered_now}/{total_reflections} refleksi)"),
                    color::DUNGEON,
                    color::MUTED,
                );
            });
        } else {
            ui.horizontal_top(|ui| {
                sprites::paint_ui_icon(ui, UiIcon::Lock, 16.0, color::MUTED);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!(
                            "Piagam diterbitkan setelah semua {total_quests} quest Menara Master selesai ({completed_count}/{total_quests}) dan {total_reflections} refleksi Cermin Puncak terjawab."
                        ),
                        19.0,
                        color::MUTED,
                    ))
                    .wrap(),
                );
            });
        }
    });
}

fn is_quest_done(app: &App, quest_id: &str) -> bool {
    app.state.tower_completed.iter().any(|q| q == quest_id)
        || app
            .state
            .completed_tower_quests
            .iter()
            .any(|q| q == quest_id)
}

/// Detail satu quest: panduan pelajaran bertahap (19 chunk Lantai 6),
/// langkah (tombol sentuh >= 48dp), petunjuk bukti, referensi, tombol selesaikan.
fn show_quest_detail(
    app: &mut App,
    ui: &mut Ui,
    quest: &dungeon_data::content::TowerQuestContent,
) {
    ui.add_space(6.0);

    // 1. Panduan / Pelajaran bertahap (Floor 6 chunks).
    let chunks = get_lesson_chunks_for_quest(&quest.id);
    if !chunks.is_empty() {
        let done_chunks = chunks
            .iter()
            .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
            .count();
        sprites::icon_pixel_label(
            ui,
            UiIcon::Book,
            &format!("PANDUAN / PELAJARAN ({done_chunks}/{})", chunks.len()),
            10.0,
            color::CYAN,
        );
        ui.add_space(4.0);
        for (idx, chunk) in chunks.iter().enumerate() {
            let chunk_done = is_chunk_complete(chunk, &app.state.lesson_progress);
            let btn_bg = if chunk_done {
                color::GREEN_BOX_BG
            } else {
                color::DUNGEON
            };
            let btn_fg = if chunk_done {
                color::GREEN
            } else {
                color::CREAM
            };
            let btn_icon = if chunk_done {
                UiIcon::Check
            } else {
                UiIcon::Book
            };
            let label = format!("{}. {}", idx + 1, chunk.title);
            if theme::pixel_icon_button_full_width(ui, btn_icon, &label, btn_bg, btn_fg).clicked() {
                app.open_lesson(&chunk.chunk_id);
            }
            if !chunk.goal.trim().is_empty() {
                ui.label(theme::vt_text(&chunk.goal, 18.0, color::MUTED));
            }
            ui.add_space(4.0);
        }
        ui.separator();
    }

    // 2. Langkah quest (target sentuh >= 48dp).
    let done = is_quest_done(app, &quest.id);
    let (ticked, total_steps) = get_tower_quest_step_progress(&quest.id, &app.state.tower_steps);
    sprites::icon_pixel_label(
        ui,
        UiIcon::Check,
        &format!("LANGKAH ({ticked}/{total_steps})"),
        10.0,
        color::GOLD,
    );
    ui.add_space(4.0);

    let steps_state = app
        .state
        .tower_steps
        .get(&quest.id)
        .cloned()
        .unwrap_or_default();
    for step in &quest.steps {
        let checked = steps_state.get(&step.id).copied().unwrap_or(false);
        let allowed =
            checked || can_tick_tower_step(&quest.id, &step.id, app.state.specialization.as_deref());
        let (icon, bg, fg) = if checked {
            (UiIcon::Check, color::GREEN_BOX_BG, color::GREEN)
        } else if !allowed {
            (UiIcon::Lock, color::DUNGEON, color::MUTED)
        } else {
            (UiIcon::Sparkle, color::PANEL_INNER, color::CREAM)
        };

        let resp = ui.add_enabled_ui(!done, |ui| {
            theme::pixel_icon_button_full_width(ui, icon, &step.text, bg, fg)
        });
        if resp.inner.clicked() && !done {
            if !allowed {
                app.play_sfx(SfxKind::Fizzle);
                app.toast = Some(
                    "Pilih satu Spesialisasi di bagian bawah dulu untuk mencentang langkah ini."
                        .to_string(),
                );
            } else {
                app.play_sfx(SfxKind::Click);
                app.apply(Action::ToggleTowerStep {
                    quest_id: quest.id.clone(),
                    step_id: step.id.clone(),
                });
            }
        }
        if !checked && !allowed {
            ui.label(theme::vt_text(
                "Membutuhkan pilihan Spesialisasi di bagian bawah layar.",
                18.0,
                color::GOLD,
            ));
        }
        ui.add_space(4.0);
    }

    ui.label(theme::vt_text(
        &format!("Petunjuk bukti: {}", quest.evidence_hint),
        19.0,
        color::MUTED,
    ));
    if !quest.references.is_empty() {
        ui.add_space(4.0);
        ui.label(theme::pixel_text("REFERENSI", 10.0, color::GOLD));
        for r in &quest.references {
            let text = match &r.url {
                Some(url) => format!("- {} ({url})", r.label),
                None => format!("- {}", r.label),
            };
            ui.label(theme::vt_text(&text, 18.0, color::CYAN));
        }
    }
    ui.add_space(8.0);

    // 3. Tombol selesaikan quest dengan validasi & umpan balik eksplisit.
    let can_complete = can_complete_tower_quest(
        &quest.id,
        &app.state.tower_steps,
        &app.state.tower_completed,
        app.state.specialization.as_deref(),
    );
    let needs_spec = quest.id == "m6"
        && app
            .state
            .specialization
            .as_deref()
            .map(|s| s.trim().is_empty())
            .unwrap_or(true);

    if done {
        sprites::icon_label(
            ui,
            UiIcon::Check,
            "Quest selesai — XP & relik sudah diklaim.",
            20.0,
            color::GREEN,
        );
    } else if can_complete {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Trophy,
            "Tandai Quest Selesai",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.apply(Action::CompleteTowerQuest {
                quest_id: quest.id.clone(),
            });
            app.toast = Some(format!(
                "Quest selesai! +{} XP & Relik: {}",
                quest.xp, quest.relic
            ));
        }
    } else {
        let remaining_steps = total_steps.saturating_sub(ticked);
        let missing_msg = match (remaining_steps > 0, needs_spec) {
            (true, true) => format!(
                "Belum bisa diselesaikan: masih ada {remaining_steps} langkah belum dicentang ({ticked}/{total_steps}) dan pilih Spesialisasi di bawah."
            ),
            (false, true) => {
                "Belum bisa diselesaikan: pilih satu Spesialisasi di bagian bawah dulu.".to_string()
            }
            (true, false) => format!(
                "Belum bisa diselesaikan: centang semua langkah dulu ({ticked}/{total_steps} selesai)."
            ),
            (false, false) => "Quest belum siap diselesaikan.".to_string(),
        };
        ui.horizontal_top(|ui| {
            sprites::paint_ui_icon(ui, UiIcon::Lock, 16.0, color::GOLD);
            ui.add(egui::Label::new(theme::vt_text(&missing_msg, 19.0, color::GOLD)).wrap());
        });
        ui.add_space(4.0);
        ui.add_enabled_ui(false, |ui| {
            let _ = theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Lock,
                "Tandai Quest Selesai",
                color::DUNGEON,
                color::MUTED,
            );
        });
    }
}

/// Jumlah seluruh relik: 5 relik boss + 8 relik Aula Guild (Lantai 5) + 7 relik Menara Master = 20.
pub(crate) fn count_all_relics() -> usize {
    dungeon_data::roadmap::all_relics().len() + tower_relics().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tower_counts_all_20_relics_and_19_floor6_chunks() {
        assert_eq!(count_all_relics(), 20);
        let f6 = dungeon_data::content::floor6_content();
        let total_chunks: usize = f6
            .quests
            .iter()
            .map(|q| get_lesson_chunks_for_quest(&q.id).len())
            .sum();
        assert_eq!(total_chunks, 19);
    }
}

