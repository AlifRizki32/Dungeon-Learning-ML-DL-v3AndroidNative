//! Menara Master (`TowerPage.tsx` v2, 1299 baris).
//!
//! 7 quest Road to Master (pelajaran bertahap, langkah + bukti), spesialisasi,
//! Penjaga Puncak (refleksi Cermin Puncak), dan Piagam Kelulusan.

use dungeon_core::{
    formulas::{get_level_progress, is_floor_unlocked},
    lesson_engine::{get_lesson_chunks_for_quest, is_chunk_complete},
    reducer::Action,
    spellbook::{
        are_all_reflections_answered, can_complete_tower_quest, can_tick_tower_step,
        can_unlock_cermin_puncak, format_certificate_summary_text, get_tower_quest_step_progress,
        tower_relics, CertificateSummaryInput,
    },
};
use egui::{Color32, Pos2, Rect, Ui};

use crate::{
    app::{App, Screen},
    audio::SfxKind,
    ui::{
        motion::{self, BurstKind},
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

const CORE_BOSS_IDS: [&str; 5] = ["boss-1", "boss-2", "boss-3", "boss-4", "boss-5"];
const DANGER_TEXT: Color32 = Color32::from_rgb(255, 118, 128);

#[derive(Default)]
pub struct TowerUi {
    pub selected_quest: Option<String>,
    pub show_certificate: bool,
}

/// Hitung jumlah boss inti Lantai 1–5 yang sudah dikalahkan.
pub(crate) fn count_core_bosses_defeated(defeated_bosses: &[String]) -> usize {
    CORE_BOSS_IDS
        .iter()
        .filter(|id| defeated_bosses.iter().any(|b| b == *id))
        .count()
}

/// Hitung jumlah ruangan inti Lantai 1–5 (Topik 1–28) yang sudah selesai;
/// topik Lantai 7 DLC (`topic-29..34`) sengaja dikecualikan dari rasio `/28`.
pub(crate) fn count_core_rooms_completed(completed_rooms: &[String]) -> usize {
    dungeon_data::roadmap::all_topics()
        .iter()
        .filter(|t| completed_rooms.iter().any(|r| r == &t.id))
        .count()
}

/// Menara Master hanya terbuka bila seluruh 5 Boss inti (Lantai 1–5) sudah dikalahkan.
pub(crate) fn is_tower_unlocked(defeated_bosses: &[String]) -> bool {
    is_floor_unlocked(6, defeated_bosses)
}

/// Validasi penyelesaian quest Menara Master termasuk syarat kunci Lantai 6.
pub(crate) fn can_complete_tower_quest_guarded(
    defeated_bosses: &[String],
    quest_id: &str,
    tower_steps: &std::collections::BTreeMap<String, std::collections::BTreeMap<String, bool>>,
    tower_completed: &[String],
    specialization: Option<&str>,
) -> bool {
    is_tower_unlocked(defeated_bosses)
        && can_complete_tower_quest(quest_id, tower_steps, tower_completed, specialization)
}

/// Format tanggal terbit Piagam menjadi `YYYY-MM-DD` (potong bagian waktu ISO bila ada).
fn format_issued_date(raw: &str) -> String {
    let trimmed = raw.trim();
    let prefix: String = trimmed.chars().take(10).collect();
    let bytes = prefix.as_bytes();
    if bytes.len() == 10
        && bytes[0..4].iter().all(u8::is_ascii_digit)
        && bytes[4] == b'-'
        && bytes[5..7].iter().all(u8::is_ascii_digit)
        && bytes[7] == b'-'
        && bytes[8..10].iter().all(u8::is_ascii_digit)
    {
        prefix
    } else {
        trimmed.to_string()
    }
}

pub fn show_tower(app: &mut App, ui: &mut Ui) {
    let f = motion::frame_ctx(ui.ctx());
    sprites::icon_pixel_label(ui, UiIcon::Crown, "MENARA MASTER", 16.0, color::GOLD);
    let f6 = dungeon_data::content::floor6_content();
    ui.label(theme::vt_text(&f6.intro, 20.0, color::MUTED));
    ui.add_space(8.0);

    let unlocked = is_tower_unlocked(&app.state.defeated_bosses);
    let bosses_defeated = count_core_bosses_defeated(&app.state.defeated_bosses);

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

    if !unlocked {
        // Banner kunci Menara Master (mencegah bypass sebelum 5 Boss inti kalah).
        theme::pixel_box(ui, PixelBox::Red, |ui| {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Lock,
                "MENARA MASTER TERKUNCI",
                12.0,
                DANGER_TEXT,
            );
            ui.add_space(4.0);
            ui.label(theme::vt_text(
                &format!(
                    "Kalahkan seluruh 5 Boss inti (Lantai 1–5) untuk membuka quest, Cermin Puncak, dan Piagam. Progres boss: {bosses_defeated}/5."
                ),
                19.5,
                color::CREAM,
            ));
            ui.add_space(6.0);
            theme::colored_bar_with_id(
                ui,
                "tower_boss_unlock_bar",
                bosses_defeated as f32 / 5.0,
                color::GOLD,
                &format!("{bosses_defeated}/5 Boss"),
            );
            ui.add_space(8.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Back,
                "Kembali ke Peta Dungeon",
                color::GOLD_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.screen = Screen::Dungeon;
            }
        });
        ui.add_space(8.0);
        sprites::icon_label(
            ui,
            UiIcon::Lock,
            &format!(
                "Pratinjau 7 Quest Road to Master · {total_tower_chunks} Pelajaran Menara (Terkunci)"
            ),
            19.0,
            color::MUTED,
        );
        ui.add_space(8.0);
    } else if total_quests > 0 && completed_count == total_quests {
        let banner_scope = ui.scope(|ui| {
            theme::pixel_box(ui, PixelBox::Gold, |ui| {
                sprites::icon_pixel_label(
                    ui,
                    UiIcon::Crown,
                    "MENARA MASTER DITAKLUKKAN!",
                    11.0,
                    color::GOLD,
                );
                ui.add_space(4.0);
                sprites::icon_label(
                    ui,
                    UiIcon::Trophy,
                    &format!(
                        "Quest selesai: {completed_count}/{total_quests} · Pelajaran Menara: {done_tower_chunks}/{total_tower_chunks}"
                    ),
                    20.0,
                    color::GREEN,
                );
                ui.add_space(4.0);
                theme::colored_bar_with_id(
                    ui,
                    "tower_quests_progress_bar",
                    completed_count as f32 / total_quests.max(1) as f32,
                    color::GOLD,
                    &format!("{completed_count}/{total_quests} Quest"),
                );
            });
        });
        let outer = banner_scope.response.rect;
        let banner_rect = Rect::from_min_max(
            outer.min,
            Pos2::new(
                (outer.max.x - 3.0).max(outer.min.x),
                (outer.max.y - 4.0).max(outer.min.y),
            ),
        );
        if ui.is_rect_visible(banner_rect) {
            motion::paint_celebration_stars(ui.painter(), banner_rect.shrink(3.0), f);
        }
        ui.add_space(8.0);
    } else {
        sprites::icon_label(
            ui,
            UiIcon::Trophy,
            &format!(
                "Quest selesai: {completed_count}/{total_quests} · Pelajaran Menara: {done_tower_chunks}/{total_tower_chunks}"
            ),
            20.0,
            color::GREEN,
        );
        ui.add_space(4.0);
        theme::colored_bar_with_id(
            ui,
            "tower_quests_progress_bar",
            completed_count as f32 / total_quests.max(1) as f32,
            color::GOLD,
            &format!("{completed_count}/{total_quests} Quest"),
        );
        ui.add_space(8.0);
    }

    // Daftar 7 quest Road to Master (mode pratinjau baca-saja bila terkunci).
    for quest in &f6.quests {
        let done = unlocked && is_quest_done(app, &quest.id);
        let expanded = unlocked && app.tower.selected_quest.as_deref() == Some(quest.id.as_str());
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
                sprites::icon_pixel_label(
                    ui,
                    if !unlocked {
                        UiIcon::Lock
                    } else if done {
                        UiIcon::Check
                    } else {
                        UiIcon::Crown
                    },
                    &quest.title,
                    11.5,
                    if !unlocked {
                        color::MUTED
                    } else if done {
                        color::GREEN
                    } else {
                        color::CREAM
                    },
                );
                ui.add_space(2.0);
                ui.label(theme::vt_text(&quest.summary, 20.0, color::MUTED));
                if !unlocked {
                    ui.label(theme::vt_text(
                        &format!(
                            "XP: {} · Relik: {} · {} Langkah · {} Pelajaran",
                            quest.xp,
                            quest.relic,
                            total_steps,
                            chunks.len()
                        ),
                        19.0,
                        color::GOLD,
                    ));
                    ui.add_space(4.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Lock,
                        "Pratinjau terkunci — kalahkan 5 Boss inti untuk membuka quest ini.",
                        18.5,
                        color::MUTED,
                    );
                } else {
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
                    ui.add_space(6.0);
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
                }
            },
        );
        ui.add_space(6.0);
    }

    // Spesialisasi (syarat langkah m6s3 & penyelesaian quest m6).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(
            ui,
            if unlocked {
                UiIcon::Sparkle
            } else {
                UiIcon::Lock
            },
            "SPESIALISASI",
            11.0,
            if unlocked { color::GOLD } else { color::MUTED },
        );
        ui.label(theme::vt_text(&f6.specialization_note, 19.0, color::MUTED));
        if unlocked {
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
        } else {
            ui.add_space(4.0);
            sprites::icon_label(
                ui,
                UiIcon::Lock,
                &format!(
                    "Pilihan spesialisasi terkunci sampai Menara Master terbuka ({bosses_defeated}/5 Boss)."
                ),
                18.5,
                color::MUTED,
            );
        }
    });
    ui.add_space(8.0);

    // Penjaga Puncak (Cermin Puncak).
    let mirror_unlocked = unlocked && can_unlock_cermin_puncak(&app.state.tower_completed);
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
                if mirror_unlocked {
                    color::GOLD
                } else {
                    color::MUTED
                },
            );
            ui.label(theme::vt_text(
                &format!("Penjaga: {}", f6.guardian.name),
                20.0,
                color::CREAM,
            ));
            ui.label(theme::vt_text(&f6.guardian.intro, 19.0, color::MUTED));
            if !unlocked {
                ui.add_space(4.0);
                sprites::icon_label(
                    ui,
                    UiIcon::Lock,
                    &format!(
                        "Terkunci — kalahkan 5 Boss inti ({bosses_defeated}/5) lalu selesaikan semua {total_quests} quest Menara Master."
                    ),
                    19.0,
                    color::MUTED,
                );
            } else if !mirror_unlocked {
                ui.add_space(4.0);
                sprites::icon_label(
                    ui,
                    UiIcon::Lock,
                    &format!(
                        "Terkunci — selesaikan semua {total_quests} quest Menara Master dulu ({completed_count}/{total_quests})."
                    ),
                    19.0,
                    color::MUTED,
                );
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
                ui.add_space(6.0);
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
                            .id_salt(format!("tower_refl_{}", prompt.id))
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

    // Piagam kelulusan (wajib Lantai 6 terbuka, semua 7 quest selesai, DAN semua 5 refleksi terjawab).
    let all_reflections_done = are_all_reflections_answered(&app.state.reflections);
    let piagam_unlocked =
        unlocked && (app.state.certificate_issued_at.is_some() || (mirror_unlocked && all_reflections_done));

    let cert_scope = ui.scope(|ui| {
        theme::pixel_box(
            ui,
            if unlocked {
                PixelBox::Gold
            } else {
                PixelBox::Normal
            },
            |ui| {
                if !unlocked {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Lock,
                        "PIAGAM PENYELESAI PETA BELAJAR",
                        11.5,
                        color::MUTED,
                    );
                    ui.add_space(4.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Lock,
                        &format!(
                            "Terkunci — kalahkan seluruh 5 Boss inti ({bosses_defeated}/5), tuntaskan {total_quests} quest Menara Master, dan jawab {total_reflections} refleksi Cermin Puncak."
                        ),
                        19.0,
                        color::MUTED,
                    );
                } else if let Some(issued_at) = app.state.certificate_issued_at.clone() {
                    let level = get_level_progress(app.state.xp);
                    let core_rooms_done = count_core_rooms_completed(&app.state.completed_rooms);
                    let total_relics = count_all_relics();
                    let issued_date = format_issued_date(&issued_at);
                    let spec_text = match app.state.specialization.as_deref() {
                        Some(s) if !s.trim().is_empty() => s.trim(),
                        _ => "Belum dipilih",
                    };
                    let summary = format_certificate_summary_text(&CertificateSummaryInput {
                        player_name: app.state.player_name.clone(),
                        level: level.level,
                        level_title: level.title.to_string(),
                        rooms_defeated: core_rooms_done,
                        total_rooms: 28,
                        bosses_defeated,
                        total_bosses: 5,
                        relics_count: app.state.relics.len(),
                        total_relics,
                        tower_quests_completed: app.state.completed_tower_quests.len(),
                        total_tower_quests: total_quests,
                        specialization: app.state.specialization.clone(),
                        issued_date_formatted: issued_date.clone(),
                    });

                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::GradCap,
                        "PIAGAM PENYELESAI PETA BELAJAR",
                        11.5,
                        color::GOLD,
                    );
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);

                    ui.label(theme::vt_text(
                        &format!("Nama Petualang: {}", app.state.player_name),
                        20.0,
                        color::CREAM,
                    ));
                    ui.label(theme::vt_text(
                        &format!("Level & Gelar: Level {} — {}", level.level, level.title),
                        20.0,
                        color::CREAM,
                    ));
                    ui.label(theme::vt_text(
                        &format!("Ruang/Quest Inti Dikalahkan: {core_rooms_done}/28"),
                        20.0,
                        color::CREAM,
                    ));
                    ui.label(theme::vt_text(
                        &format!("Boss Inti Dikalahkan: {bosses_defeated}/5"),
                        20.0,
                        color::CREAM,
                    ));
                    ui.label(theme::vt_text(
                        &format!(
                            "Jumlah Relik: {}/{total_relics} Relik",
                            app.state.relics.len()
                        ),
                        20.0,
                        color::CREAM,
                    ));
                    ui.label(theme::vt_text(
                        &format!(
                            "Quest Menara Selesai: {}/{total_quests}",
                            app.state.completed_tower_quests.len()
                        ),
                        20.0,
                        color::CREAM,
                    ));
                    ui.label(theme::vt_text(
                        &format!("Spesialisasi Pilihan: {spec_text}"),
                        20.0,
                        color::CREAM,
                    ));
                    ui.label(theme::vt_text(
                        &format!("Tanggal Terbit: {issued_date}"),
                        19.5,
                        color::GOLD,
                    ));

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(6.0);

                    ui.label(theme::vt_text(
                        &f6.certificate.honest_note,
                        19.0,
                        color::MUTED,
                    ));
                    ui.add_space(4.0);
                    ui.label(theme::vt_text(&f6.certificate.closing, 19.5, color::GOLD));
                    ui.add_space(8.0);
                    if theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Scroll,
                        "Salin Ringkasan Piagam",
                        color::DUNGEON,
                        color::CYAN,
                    )
                    .clicked()
                    {
                        app.copy_text_to_clipboard(
                            ui.ctx(),
                            &summary,
                            "Ringkasan piagam disalin!",
                        );
                    }
                } else if mirror_unlocked && all_reflections_done {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::GradCap,
                        "PIAGAM PENYELESAI PETA BELAJAR",
                        11.5,
                        color::GOLD,
                    );
                    ui.add_space(4.0);
                    ui.label(theme::vt_text(
                        "Semua 7 quest selesai dan 5/5 refleksi Cermin Puncak terjawab — piagam siap diterbitkan!",
                        20.0,
                        color::GREEN,
                    ));
                    ui.add_space(6.0);
                    if theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::GradCap,
                        "Terbitkan Piagam",
                        color::GOLD_DARK,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        app.play_sfx(SfxKind::Victory);
                        app.apply(Action::IssueCertificate);
                        app.motion.trigger_confetti_shower();
                        app.motion
                            .trigger_popup("PIAGAM TERBIT!", color::GOLD, None);
                        app.toast =
                            Some("Piagam Penyelesai Peta Belajar diterbitkan!".to_string());
                    }
                } else if mirror_unlocked {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::GradCap,
                        "PIAGAM PENYELESAI PETA BELAJAR",
                        11.5,
                        color::GOLD,
                    );
                    ui.add_space(4.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Lock,
                        &format!(
                            "Jawab seluruh refleksi Cermin Puncak dulu untuk membuka Piagam ({answered_reflections}/{total_reflections} refleksi terjawab)."
                        ),
                        19.0,
                        color::GOLD,
                    );
                    ui.add_space(6.0);
                    ui.add_enabled_ui(false, |ui| {
                        let _ = theme::pixel_icon_button_full_width(
                            ui,
                            UiIcon::Lock,
                            &format!(
                                "Terbitkan Piagam ({answered_reflections}/{total_reflections} refleksi)"
                            ),
                            color::DUNGEON,
                            color::MUTED,
                        );
                    });
                } else {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::GradCap,
                        "PIAGAM PENYELESAI PETA BELAJAR",
                        11.5,
                        color::GOLD,
                    );
                    ui.add_space(4.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Lock,
                        &format!(
                            "Piagam diterbitkan setelah semua {total_quests} quest Menara Master selesai ({completed_count}/{total_quests}) dan {total_reflections} refleksi Cermin Puncak terjawab."
                        ),
                        19.0,
                        color::MUTED,
                    );
                }
            },
        );
    });
    if piagam_unlocked {
        let outer = cert_scope.response.rect;
        let cert_rect = Rect::from_min_max(
            outer.min,
            Pos2::new(
                (outer.max.x - 3.0).max(outer.min.x),
                (outer.max.y - 4.0).max(outer.min.y),
            ),
        );
        if ui.is_rect_visible(cert_rect) {
            motion::paint_celebration_stars(ui.painter(), cert_rect.shrink(3.0), f);
        }
    }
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
    if !is_tower_unlocked(&app.state.defeated_bosses) {
        return;
    }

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
    let can_complete = can_complete_tower_quest_guarded(
        &app.state.defeated_bosses,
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
            app.play_sfx(SfxKind::Victory);
            app.apply(Action::CompleteTowerQuest {
                quest_id: quest.id.clone(),
            });
            app.motion.trigger_burst(BurstKind::VictoryConfetti, None);
            app.motion
                .trigger_popup(format!("+{} XP!", quest.xp), color::GOLD, None);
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
        sprites::icon_label(ui, UiIcon::Lock, &missing_msg, 19.0, color::GOLD);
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

/// Jumlah seluruh relik: 5 relik boss inti + 8 relik Aula Guild (Lantai 5)
/// + 1 relik boss DLC (Lantai 7) + 7 relik Menara Master = 21.
pub(crate) fn count_all_relics() -> usize {
    dungeon_data::roadmap::all_relics_with_dlc().len() + tower_relics().len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn tower_counts_all_21_relics_and_20_floor6_chunks() {
        assert_eq!(count_all_relics(), 21);
        let f6 = dungeon_data::content::floor6_content();
        let total_chunks: usize = f6
            .quests
            .iter()
            .map(|q| get_lesson_chunks_for_quest(&q.id).len())
            .sum();
        assert_eq!(total_chunks, 20);
    }

    #[test]
    fn locked_tower_blocks_completion_and_unlocked_allows_all_chunks_and_relics() {
        let f6 = dungeon_data::content::floor6_content();
        let first_quest = &f6.quests[0];
        let mut all_steps_ticked = BTreeMap::new();
        let mut quest_steps = BTreeMap::new();
        for step in &first_quest.steps {
            quest_steps.insert(step.id.clone(), true);
        }
        all_steps_ticked.insert(first_quest.id.clone(), quest_steps);

        // Hanya 2 boss kalah -> Menara Master terkunci dan tidak boleh menyelesaikan quest.
        let partial_bosses = vec!["boss-1".to_string(), "boss-2".to_string()];
        assert!(!is_tower_unlocked(&partial_bosses));
        assert_eq!(count_core_bosses_defeated(&partial_bosses), 2);
        assert!(!can_complete_tower_quest_guarded(
            &partial_bosses,
            &first_quest.id,
            &all_steps_ticked,
            &[],
            None,
        ));

        // Seluruh 5 boss inti kalah -> Menara Master terbuka, quest boleh diselesaikan,
        // seluruh 20 chunk Lantai 6 dan 21 relik (inti + DLC + Menara) tersedia.
        let all_bosses: Vec<String> = CORE_BOSS_IDS.iter().map(|s| (*s).to_string()).collect();
        assert!(is_tower_unlocked(&all_bosses));
        assert_eq!(count_core_bosses_defeated(&all_bosses), 5);
        assert!(can_complete_tower_quest_guarded(
            &all_bosses,
            &first_quest.id,
            &all_steps_ticked,
            &[],
            None,
        ));
        assert_eq!(count_all_relics(), 21);
        let total_chunks: usize = f6
            .quests
            .iter()
            .map(|q| get_lesson_chunks_for_quest(&q.id).len())
            .sum();
        assert_eq!(total_chunks, 20);
    }

    #[test]
    fn certificate_issued_date_formats_clean_yyyy_mm_dd() {
        assert_eq!(format_issued_date("2026-12-18T11:32:00.000Z"), "2026-12-18");
        assert_eq!(format_issued_date("2026-12-18"), "2026-12-18");
        assert_eq!(format_issued_date("  2026-01-05 08:15  "), "2026-01-05");
        assert_eq!(format_issued_date("18 Des 2026"), "18 Des 2026");
    }

    #[test]
    fn headless_tower_completion_and_piagam_stars_render_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_tower_motion_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = Screen::Tower;
        app.state.defeated_bosses = CORE_BOSS_IDS.iter().map(|s| (*s).to_string()).collect();
        let f6 = dungeon_data::content::floor6_content();
        app.state.tower_completed = f6.quests.iter().map(|q| q.id.clone()).collect();
        app.state.completed_tower_quests = app.state.tower_completed.clone();
        app.state.certificate_issued_at = Some("2026-12-18T12:00:00Z".to_string());

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        for reduce_motion in [false, true] {
            app.state.reduce_motion = reduce_motion;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(360.0, 640.0))),
                time: Some(2.0),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= 361.0,
                        "Tower text overflow (max_x={:.1}): '{}'",
                        r.max.x,
                        text.galley.text()
                    );
                }
            }
            out.textures_delta.clear();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}


