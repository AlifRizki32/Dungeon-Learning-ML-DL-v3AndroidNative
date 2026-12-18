//! Peta Dungeon (`DungeonMap.tsx` v2, 756 baris).
//!
//! Pemilih 6 pintu lantai, node ruangan zigzag ramah 360 dp, pemilih seluruh
//! chunk pelajaran per topik (+ tombol cepat "Lanjut Chunk Berikutnya"),
//! ruang boss, dan catatan bukti (evidence) Lantai 5 Guild Hall.

use std::collections::BTreeMap;

use dungeon_core::{
    formulas::{calculate_room_xp, is_boss_unlocked, is_floor_unlocked, is_room_unlocked},
    lesson_engine::{get_lesson_chunks_for_topic_number, is_chunk_complete, LessonChunkProgress},
    reducer::Action,
};
use dungeon_data::lessons::LessonChunk;
use egui::Ui;

use crate::{
    app::{App, Dialog, Screen},
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

/// Batas karakter catatan bukti Lantai 5 (paritas reducer core).
const MAX_EVIDENCE_NOTE_CHARS: usize = 300;

/// Ringkasan chunk pelajaran satu topik untuk UI Peta Dungeon.
struct TopicChunkSummary {
    chunks: Vec<&'static LessonChunk>,
    completed: usize,
    /// Indeks chunk pertama yang belum selesai, atau `0` jika semua sudah selesai.
    next_index: usize,
}

impl TopicChunkSummary {
    fn for_topic(
        topic_number: u32,
        progress: &BTreeMap<String, LessonChunkProgress>,
    ) -> Self {
        let chunks = get_lesson_chunks_for_topic_number(topic_number);
        let mut completed = 0usize;
        let mut first_incomplete: Option<usize> = None;
        for (idx, chunk) in chunks.iter().enumerate() {
            if is_chunk_complete(chunk, progress) {
                completed += 1;
            } else if first_incomplete.is_none() {
                first_incomplete = Some(idx);
            }
        }
        Self {
            chunks,
            completed,
            next_index: first_incomplete.unwrap_or(0),
        }
    }

    fn all_done(&self) -> bool {
        !self.chunks.is_empty() && self.completed == self.chunks.len()
    }
}

fn clamp_chars(text: &mut String, max_chars: usize) {
    if text.chars().count() > max_chars {
        *text = text.chars().take(max_chars).collect();
    }
}

pub fn show_dungeon(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Sword, "PETA DUNGEON", 16.0, color::GREEN);
    ui.label(theme::vt_text(
        "Pilih lantai, pelajari chunk, baca scroll, lalu kalahkan monster tiap ruangan.",
        20.0,
        color::MUTED,
    ));
    ui.add_space(8.0);

    // Pemilih pintu lantai (6 pintu, semua chip ≥ 48×48 dp).
    ui.horizontal_wrapped(|ui| {
        for floor in dungeon_data::roadmap::floors() {
            let label = if floor.id == 6 {
                "L6 Menara".to_string()
            } else {
                format!("L{}", floor.id)
            };
            let unlocked = is_floor_unlocked(floor.id, &app.state.defeated_bosses);
            let active = app.state.active_floor_id == floor.id;
            let boss_defeated = app
                .state
                .defeated_bosses
                .iter()
                .any(|b| b == &floor.boss.id);

            let resp = if !unlocked {
                theme::pixel_icon_chip(ui, UiIcon::Lock, &label, false)
            } else if floor.id == 6 {
                theme::pixel_icon_chip(ui, UiIcon::Crown, &label, active)
            } else if boss_defeated {
                theme::pixel_icon_chip(ui, UiIcon::Check, &label, active)
            } else {
                theme::pixel_chip(ui, &label, active)
            };

            if resp.clicked() {
                if unlocked {
                    app.play_sfx(SfxKind::Click);
                    app.apply(Action::SelectFloor { floor_id: floor.id });
                    if floor.id == 6 {
                        app.screen = Screen::Tower;
                    }
                } else {
                    app.play_sfx(SfxKind::Fizzle);
                    app.toast = Some(if floor.id == 6 {
                        "Kalahkan semua 5 boss lantai 1–5 untuk membuka Menara Master.".to_string()
                    } else {
                        format!(
                            "Kalahkan boss Lantai {} untuk membuka Lantai {}.",
                            floor.id.saturating_sub(1),
                            floor.id
                        )
                    });
                }
            }
        }
    });
    ui.add_space(8.0);

    let floor_id = app.state.active_floor_id;
    if floor_id == 6 {
        // Lantai 6 = Menara Master (layar sendiri).
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.set_min_width(ui.available_width());
            sprites::icon_pixel_label(ui, UiIcon::Crown, "LANTAI 6 — MENARA MASTER", 12.0, color::GOLD);
            ui.add_space(4.0);
            ui.label(theme::vt_text(
                "7 quest Road to Master, Penjaga Puncak, dan Piagam Kelulusan.",
                20.0,
                color::CREAM,
            ));
            ui.add_space(8.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Crown,
                "Buka Menara Master",
                color::GOLD_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.screen = Screen::Tower;
            }
        });
        return;
    }

    let Some(floor) = dungeon_data::roadmap::floor(floor_id) else {
        ui.label(theme::vt_text("Lantai tidak dikenal.", 21.0, color::RED));
        return;
    };
    let theme_color = sprites::parse_hex(&floor.theme_color);
    let done_in_floor = floor
        .topics
        .iter()
        .filter(|t| app.state.completed_rooms.iter().any(|r| r == &t.id))
        .count();

    // Kepala lantai.
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            sprites::show(ui, &sprites::DOOR, theme_color, 44.0);
            ui.vertical(|ui| {
                ui.label(theme::pixel_text(&floor.short_title, 12.0, theme_color));
                ui.label(theme::vt_text(&floor.phase_title, 20.0, color::CREAM));
                ui.label(theme::vt_text(
                    &format!(
                        "Monster: {} · {}–{} minggu · {}/{} selesai",
                        floor.monster_family,
                        floor.weeks.min,
                        floor.weeks.max,
                        done_in_floor,
                        floor.topics.len()
                    ),
                    19.0,
                    color::MUTED,
                ));
            });
        });
        if let Some(tag) = &floor.parallel_tag {
            ui.add_space(4.0);
            sprites::icon_label(ui, UiIcon::Sparkle, tag, 18.0, color::GOLD);
        }
    });
    ui.add_space(8.0);

    // Node ruangan (zigzag halus yang tetap lega di layar potret 360 dp).
    let compact_width = ui.available_width() < 380.0;
    for (i, topic) in floor.topics.iter().enumerate() {
        let done = app.state.completed_rooms.iter().any(|r| r == &topic.id);
        let unlocked = is_room_unlocked(
            topic,
            &floor.topics,
            &app.state.completed_rooms,
            &app.state.defeated_bosses,
        );
        let indent = if i % 2 == 0 {
            0.0
        } else if compact_width {
            8.0
        } else {
            16.0
        };
        ui.horizontal(|ui| {
            if indent > 0.0 {
                ui.add_space(indent);
            }
            theme::pixel_box(
                ui,
                if done { PixelBox::Green } else { PixelBox::Normal },
                |ui| {
                    ui.set_min_width(ui.available_width());
                    room_node(app, ui, floor_id, topic, done, unlocked, theme_color);
                },
            );
        });
        ui.add_space(4.0);
    }

    // Ruang boss.
    ui.add_space(8.0);
    let boss_unlocked = is_boss_unlocked(
        floor_id,
        &floor.topics,
        &app.state.completed_rooms,
        &app.state.defeated_bosses,
    );
    let boss_done = app
        .state
        .defeated_bosses
        .iter()
        .any(|b| b == &floor.boss.id);
    theme::pixel_box(
        ui,
        if boss_done { PixelBox::Gold } else { PixelBox::Red },
        |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                sprites::show(
                    ui,
                    sprites::monster_sprite(&floor.boss.sprite_type),
                    color::RED,
                    48.0,
                );
                ui.vertical(|ui| {
                    sprites::icon_pixel_label(ui, UiIcon::Crown, "RUANG BOSS", 11.0, color::RED);
                    ui.label(theme::pixel_text(&floor.boss.name, 13.0, color::CREAM));
                    ui.label(theme::vt_text(&floor.boss.title, 20.0, color::GOLD));
                    ui.label(theme::vt_text(&floor.boss.challenge, 19.0, color::MUTED));
                });
            });
            ui.add_space(8.0);
            if boss_done {
                sprites::icon_label(ui, UiIcon::Check, "Boss sudah dikalahkan.", 21.0, color::GREEN);
            } else if boss_unlocked {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Sword,
                    "Lawan Boss",
                    color::RED_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.apply(Action::SetActiveNode {
                        floor_id,
                        node_id: format!("boss-{floor_id}"),
                    });
                    app.open_boss(floor_id);
                }
            } else {
                sprites::icon_label(
                    ui,
                    UiIcon::Lock,
                    "Terkunci — selesaikan semua ruangan lantai ini dulu.",
                    19.0,
                    color::MUTED,
                );
            }
        },
    );
}

fn room_node(
    app: &mut App,
    ui: &mut Ui,
    floor_id: u32,
    topic: &dungeon_data::roadmap::TopicItem,
    done: bool,
    unlocked: bool,
    theme_color: egui::Color32,
) {
    ui.horizontal(|ui| {
        sprites::show(
            ui,
            sprites::monster_sprite(&topic_monster_type(topic, floor_id)),
            theme_color,
            38.0,
        );
        ui.vertical(|ui| {
            ui.label(theme::pixel_text(
                &format!("No.{} — {}", topic.number, topic.name),
                11.0,
                if done { color::GREEN } else { color::CREAM },
            ));
            if done {
                sprites::icon_label(ui, UiIcon::Check, "SELESAI", 17.0, color::GREEN);
            } else if !unlocked {
                sprites::icon_label(ui, UiIcon::Lock, "TERKUNCI", 17.0, color::MUTED);
            }
            ui.label(theme::vt_text(
                &format!(
                    "{} · {}–{} minggu · ~{} XP",
                    topic.scope,
                    topic.weeks.min,
                    topic.weeks.max,
                    calculate_room_xp(topic.weeks.min, topic.weeks.max)
                ),
                19.0,
                color::MUTED,
            ));
            if let Some(note) = &topic.parallel_note {
                ui.label(theme::vt_text(note, 18.0, color::GOLD));
            }
            if !topic.flavor.is_empty() {
                ui.label(theme::vt_text(&topic.flavor, 18.0, color::MUTED));
            }
        });
    });

    ui.add_space(6.0);
    if !unlocked {
        sprites::icon_label(
            ui,
            UiIcon::Lock,
            "Terkunci — selesaikan ruangan sebelumnya dulu.",
            19.0,
            color::MUTED,
        );
        return;
    }

    if done {
        let best = app
            .state
            .best_score_by_topic
            .get(&topic.id)
            .copied()
            .unwrap_or(0);
        sprites::icon_label(
            ui,
            UiIcon::Trophy,
            &format!("Skor kuis terbaik: {best}%"),
            19.0,
            color::GREEN,
        );
        ui.add_space(4.0);
    }

    // Bagian Pelajaran: ringkasan progres chunk + tombol cepat
    // "Lanjut Chunk Berikutnya" + pemilih semua chunk yang bisa dibuka-tutup.
    let summary = TopicChunkSummary::for_topic(topic.number, &app.state.lesson_progress);
    if !summary.chunks.is_empty() {
        let total = summary.chunks.len();
        let all_done = summary.all_done();
        let next_chunk = summary.chunks[summary.next_index];

        sprites::icon_label(
            ui,
            if all_done {
                UiIcon::Check
            } else {
                UiIcon::Book
            },
            &format!("Pelajaran: {}/{total} chunk selesai", summary.completed),
            19.0,
            if all_done { color::GREEN } else { color::GOLD },
        );
        ui.add_space(4.0);

        let quick_label = if all_done {
            format!("Lanjut Chunk Berikutnya (Ulang 1/{total}: {})", next_chunk.title)
        } else {
            format!(
                "Lanjut Chunk Berikutnya ({}/{total}: {})",
                summary.next_index + 1,
                next_chunk.title
            )
        };
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Book,
            &quick_label,
            color::PANEL_INNER,
            color::GOLD,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            app.open_lesson(&next_chunk.chunk_id);
        }

        ui.add_space(4.0);
        let picker_id = ui.make_persistent_id(("dungeon_chunk_picker", &topic.id));
        let mut expanded = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(picker_id))
            .unwrap_or(false);
        let toggle_label = if expanded {
            format!("Tutup Daftar Chunk ({}/{total})", summary.completed)
        } else {
            format!("Pilih Chunk ({}/{total})", summary.completed)
        };
        if theme::pixel_icon_button_full_width(
            ui,
            if expanded { UiIcon::Back } else { UiIcon::Menu },
            &toggle_label,
            color::DUNGEON,
            color::CREAM,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            expanded = !expanded;
            ui.ctx().data_mut(|d| d.insert_temp(picker_id, expanded));
        }

        if expanded {
            ui.add_space(4.0);
            egui::Frame::default()
                .fill(color::PANEL_DARK)
                .stroke(egui::Stroke::new(1.0, color::BORDER_LIGHT))
                .inner_margin(egui::Margin::same(6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for (idx, chunk) in summary.chunks.iter().enumerate() {
                        let chunk_done = is_chunk_complete(chunk, &app.state.lesson_progress);
                        let is_next = !all_done && idx == summary.next_index;
                        let (icon, bg, fg) = if chunk_done {
                            (UiIcon::Check, color::GREEN_BOX_BG, color::GREEN)
                        } else if is_next {
                            (UiIcon::Play, color::GOLD_BOX_BG, color::GOLD)
                        } else {
                            (UiIcon::Play, color::DUNGEON, color::CREAM)
                        };
                        let chunk_label = format!("{}. {}", idx + 1, chunk.title);
                        if theme::pixel_icon_button_full_width(ui, icon, &chunk_label, bg, fg)
                            .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.open_lesson(&chunk.chunk_id);
                        }
                        if idx + 1 < total {
                            ui.add_space(4.0);
                        }
                    }
                });
        }
        ui.add_space(6.0);
    }

    // Aksi utama ruangan: Baca Scroll & Masuk/Ulang Battle (semua ≥ 48 dp).
    ui.horizontal_wrapped(|ui| {
        if theme::pixel_icon_button(ui, UiIcon::Scroll, "Baca Scroll", color::DUNGEON, color::CYAN)
            .clicked()
        {
            app.play_sfx(SfxKind::Click);
            app.dialog = Some(Dialog::Scroll {
                topic_id: topic.id.clone(),
            });
        }
        if done {
            if theme::pixel_icon_button(
                ui,
                UiIcon::Sword,
                "Ulang Battle",
                color::DUNGEON,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.apply(Action::SetActiveNode {
                    floor_id,
                    node_id: topic.id.clone(),
                });
                app.open_battle(&topic.id);
            }
        } else if theme::pixel_icon_button(
            ui,
            UiIcon::Sword,
            "Masuk Ruangan",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            app.apply(Action::SetActiveNode {
                floor_id,
                node_id: topic.id.clone(),
            });
            app.open_battle(&topic.id);
        }
    });

    // Guild Hall Lantai 5: catatan bukti + nama relik.
    if floor_id == 5 {
        if let Some(content) = dungeon_data::content::floor_content(5)
            .and_then(|fc| fc.topics.iter().find(|t| t.topic_id == topic.number))
        {
            ui.add_space(6.0);
            if let Some(relic) = &content.relic {
                sprites::icon_label_with_colors(
                    ui,
                    UiIcon::Sparkle,
                    color::GOLD,
                    &format!("Relik: {relic}"),
                    19.0,
                    color::GOLD,
                );
            }
            if let Some(hint) = &content.evidence_hint {
                ui.label(theme::vt_text(&format!("Bukti: {hint}"), 19.0, color::MUTED));
            }
            let saved_note = app
                .state
                .evidence_notes
                .get(&topic.id)
                .cloned()
                .unwrap_or_default();
            let mut note = saved_note.clone();
            let resp = ui.add(
                egui::TextEdit::singleline(&mut note)
                    .font(egui::TextStyle::Body)
                    .char_limit(MAX_EVIDENCE_NOTE_CHARS)
                    .desired_width(ui.available_width())
                    .min_size(egui::vec2(ui.available_width(), theme::TOUCH_MIN))
                    .margin(egui::Margin::symmetric(10, 12))
                    .hint_text("Catatan bukti (mis. tautan repo / file)..."),
            );
            if resp.changed() || (resp.lost_focus() && note != saved_note) {
                clamp_chars(&mut note, MAX_EVIDENCE_NOTE_CHARS);
                if note != saved_note {
                    app.apply(Action::SetEvidenceNote {
                        topic_id: topic.id.clone(),
                        note,
                    });
                }
            }
        }
    }
}

/// Tipe monster ruangan: dari `monsterType` lantai (v2 memakai satu
/// keluarga monster per lantai).
fn topic_monster_type(topic: &dungeon_data::roadmap::TopicItem, _floor_id: u32) -> String {
    dungeon_data::roadmap::floor(topic.floor_id)
        .map(|f| f.monster_type.clone())
        .unwrap_or_else(|| "slime".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_chunk_summary_exposes_all_109_topic_chunks_and_picks_next_incomplete() {
        // Pastikan seluruh 28 topik Lantai 1–5 memiliki total 109 chunk yang terjangkau.
        let empty = BTreeMap::new();
        let total_chunks: usize = (1..=28)
            .map(|n| TopicChunkSummary::for_topic(n, &empty).chunks.len())
            .sum();
        assert_eq!(total_chunks, 109);

        // Topik 1 punya 3 chunk: progres bertahap menggeser next_index 0 -> 1 -> 2 -> 0.
        let mut progress = BTreeMap::new();
        let s0 = TopicChunkSummary::for_topic(1, &progress);
        assert_eq!(s0.chunks.len(), 3);
        assert_eq!(s0.completed, 0);
        assert_eq!(s0.next_index, 0);
        assert!(!s0.all_done());

        progress.insert(
            s0.chunks[0].chunk_id.clone(),
            LessonChunkProgress {
                done: true,
                attempts: 1,
                attempted_activities: Vec::new(),
            },
        );
        let s1 = TopicChunkSummary::for_topic(1, &progress);
        assert_eq!(s1.completed, 1);
        assert_eq!(s1.next_index, 1);

        progress.insert(
            s0.chunks[1].chunk_id.clone(),
            LessonChunkProgress {
                done: true,
                attempts: 1,
                attempted_activities: Vec::new(),
            },
        );
        let s2 = TopicChunkSummary::for_topic(1, &progress);
        assert_eq!(s2.completed, 2);
        assert_eq!(s2.next_index, 2);

        progress.insert(
            s0.chunks[2].chunk_id.clone(),
            LessonChunkProgress {
                done: true,
                attempts: 1,
                attempted_activities: Vec::new(),
            },
        );
        let s3 = TopicChunkSummary::for_topic(1, &progress);
        assert_eq!(s3.completed, 3);
        assert!(s3.all_done());
        assert_eq!(s3.next_index, 0);
    }
}
