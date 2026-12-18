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
    state::GameState,
};
use dungeon_data::lessons::LessonChunk;
use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    app::{App, Dialog, Screen},
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Batas karakter catatan bukti Lantai 5 (paritas reducer core).
const MAX_EVIDENCE_NOTE_CHARS: usize = 300;

/// Data satu kartu pintu lantai pada grid 2×3 Gerbang Dungeon (L1–L5 + L6 Menara Master).
#[derive(Debug, Clone, PartialEq)]
struct FloorDoorCard {
    floor_id: u32,
    title: String,
    badge: String,
    phase_label: String,
    done: usize,
    total: usize,
    unlocked: bool,
    boss_defeated: bool,
    active: bool,
    status_text: String,
    status_color: Color32,
    accent: Color32,
}

/// Susun seluruh 6 pintu lantai (Lantai 1–5 + Lantai 6 Menara Master) sesuai state pemain.
fn build_floor_door_cards(state: &GameState) -> Vec<FloorDoorCard> {
    let mut cards = Vec::with_capacity(6);

    for floor in dungeon_data::roadmap::floors() {
        let unlocked = is_floor_unlocked(floor.id, &state.defeated_bosses);
        let boss_defeated = state.defeated_bosses.iter().any(|b| b == &floor.boss.id);
        let done = floor
            .topics
            .iter()
            .filter(|t| state.completed_rooms.iter().any(|r| r == &t.id))
            .count();
        let total = floor.topics.len();
        let phase_label = if floor.is_guild_hall {
            "Aula Guild (F5)".to_string()
        } else {
            format!("Fase {}", floor.floor_number)
        };
        let (status_text, status_color) = if !unlocked {
            ("KUNCI".to_string(), color::MUTED)
        } else if boss_defeated {
            ("★ BOS".to_string(), color::GOLD)
        } else {
            ("BUKA".to_string(), color::GREEN)
        };

        cards.push(FloorDoorCard {
            floor_id: floor.id,
            title: format!("LANTAI {}", floor.floor_number),
            badge: format!("{}-{} mgg", floor.weeks.min, floor.weeks.max),
            phase_label,
            done,
            total,
            unlocked,
            boss_defeated,
            active: state.active_floor_id == floor.id,
            status_text,
            status_color,
            accent: sprites::parse_hex(&floor.theme_color),
        });
    }

    let tower = &dungeon_data::roadmap::roadmap().tower_floor;
    let tower_unlocked = is_floor_unlocked(tower.id, &state.defeated_bosses);
    let tower_content_quests = &dungeon_data::content::floor6_content().quests;
    let tower_total = tower_content_quests.len().max(tower.quests.len());
    let tower_done = tower_content_quests
        .iter()
        .filter(|q| {
            state.tower_completed.iter().any(|c| c == &q.id)
                || state.completed_tower_quests.iter().any(|c| c == &q.id)
        })
        .count()
        .min(tower_total);
    let tower_complete =
        state.certificate_issued_at.is_some() || (tower_total > 0 && tower_done == tower_total);
    let (tower_status, tower_status_color) = if !tower_unlocked {
        ("5 BOS".to_string(), color::GOLD)
    } else if tower_complete {
        ("★ MASTER".to_string(), color::GOLD)
    } else {
        ("BUKA".to_string(), color::GREEN)
    };

    cards.push(FloorDoorCard {
        floor_id: tower.id,
        title: format!("LANTAI {}", tower.floor_number),
        badge: "Endgame".to_string(),
        phase_label: "Menara Master".to_string(),
        done: tower_done,
        total: tower_total,
        unlocked: tower_unlocked,
        boss_defeated: tower_complete,
        active: state.active_floor_id == tower.id,
        status_text: tower_status,
        status_color: tower_status_color,
        accent: color::PURPLE,
    });

    cards
}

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

#[inline]
fn door_body_font(size_comfortable: f32, size_retro: f32) -> FontId {
    match theme::current_reading_font() {
        ReadingFont::Comfortable => FontId::new(size_comfortable, FontFamily::Name(theme::FONT_READABLE.into())),
        ReadingFont::Retro => FontId::new(size_retro, FontFamily::Name(theme::FONT_VT.into())),
    }
}

#[inline]
fn door_pixel_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(theme::FONT_PIXEL.into()))
}

/// Gambar satu kartu pintu lantai bergaya v2 (`v2_02_dungeon_f1.png`) dengan
/// area sentuh penuh ≥ 48 dp dan nol overflow horizontal.
fn render_floor_door_card(ui: &mut Ui, door: &FloorDoorCard) -> egui::Response {
    let w = ui.available_width().max(theme::TOUCH_MIN);
    let card_h = 98.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, card_h), egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let base_bg = if door.active {
            color::GOLD_BOX_BG
        } else if !door.unlocked {
            color::DUNGEON
        } else if door.boss_defeated {
            color::GREEN_BOX_BG
        } else {
            color::PANEL_DARK
        };
        let fill = if resp.is_pointer_button_down_on() {
            color::PANEL_INNER
        } else if resp.hovered() {
            Color32::from_rgb(
                base_bg.r().saturating_add(12),
                base_bg.g().saturating_add(12),
                base_bg.b().saturating_add(16),
            )
        } else {
            base_bg
        };
        let (border_w, border_color) = if door.active {
            (2.5, color::GOLD)
        } else if resp.hovered() {
            (2.0, color::GOLD)
        } else if door.boss_defeated {
            (2.0, color::GREEN)
        } else if door.unlocked {
            (2.0, color::BORDER_LIGHT)
        } else {
            (1.5, color::PANEL_LIGHT)
        };

        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(border_w, border_color),
            StrokeKind::Inside,
        );

        let pad = 8.0;
        let inner_w = (rect.width() - pad * 2.0).max(40.0);

        // Kiri atas: sprite pintu / gembok dalam bingkai gelap 30×30 dp.
        let icon_box = Rect::from_min_size(
            Pos2::new(rect.left() + pad, rect.top() + pad),
            Vec2::splat(30.0),
        );
        painter.rect_filled(icon_box, 0.0, color::ABYSS);
        painter.rect_stroke(
            icon_box,
            0.0,
            Stroke::new(
                1.0,
                if door.unlocked {
                    door.accent
                } else {
                    color::PANEL_LIGHT
                },
            ),
            StrokeKind::Inside,
        );
        if !door.unlocked {
            sprites::draw(&painter, icon_box.shrink(4.0), &sprites::LOCK, color::RED);
        } else {
            sprites::draw(&painter, icon_box.shrink(4.0), &sprites::DOOR, door.accent);
            if door.boss_defeated || door.floor_id == 6 {
                let badge_icon = if door.floor_id == 6 {
                    UiIcon::Crown
                } else {
                    UiIcon::Check
                };
                let badge_color = if door.floor_id == 6 {
                    color::GOLD
                } else {
                    color::GREEN
                };
                let badge_rect = Rect::from_min_size(
                    Pos2::new(icon_box.right() - 10.0, icon_box.top() - 2.0),
                    Vec2::splat(11.0),
                );
                painter.rect_filled(badge_rect, 0.0, color::ABYSS);
                sprites::draw_ui_icon(&painter, badge_rect.shrink(1.0), badge_icon, badge_color);
            }
        }

        // Kanan atas: judul `LANTAI N` + badge rentang minggu / Endgame.
        let title_color = if door.floor_id == 6 {
            color::PURPLE
        } else if door.unlocked {
            color::GOLD
        } else {
            color::MUTED
        };
        painter.text(
            Pos2::new(rect.right() - pad, rect.top() + pad + 1.0),
            Align2::RIGHT_TOP,
            &door.title,
            door_pixel_font(8.5),
            title_color,
        );
        painter.text(
            Pos2::new(rect.right() - pad, rect.top() + pad + 16.0),
            Align2::RIGHT_TOP,
            &door.badge,
            door_body_font(12.0, 15.0),
            color::MUTED,
        );

        // Tengah: nama fase / Aula Guild / Menara Master (dibungkus aman dalam inner_w).
        let phase_color = if door.unlocked {
            color::CREAM
        } else {
            color::MUTED
        };
        let phase_galley = painter.layout(
            door.phase_label.clone(),
            door_pixel_font(8.0),
            phase_color,
            inner_w,
        );
        painter.galley(
            Pos2::new(rect.left() + pad, rect.top() + 45.0),
            phase_galley,
            phase_color,
        );

        // Bawah: progres `done/total` di kiri + status (`★ BOS` / `BUKA` / `KUNCI` / `5 BOS`) di kanan.
        let count_color = if door.floor_id == 6 {
            color::GOLD
        } else if door.done > 0 {
            color::GREEN
        } else {
            color::MUTED
        };
        painter.text(
            Pos2::new(rect.left() + pad, rect.bottom() - pad),
            Align2::LEFT_BOTTOM,
            format!("{}/{}", door.done, door.total),
            door_body_font(13.0, 16.5),
            count_color,
        );
        painter.text(
            Pos2::new(rect.right() - pad, rect.bottom() - pad),
            Align2::RIGHT_BOTTOM,
            &door.status_text,
            door_body_font(12.5, 16.0),
            door.status_color,
        );
    }

    resp
}

pub fn show_dungeon(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Sword, "PETA DUNGEON", 15.0, color::GREEN);
    ui.add(
        egui::Label::new(theme::vt_text(
            "Pilih pintu lantai, pelajari chunk, baca scroll, lalu kalahkan monster tiap ruangan.",
            19.0,
            color::MUTED,
        ))
        .wrap(),
    );
    ui.add_space(8.0);

    // Gerbang Dungeon: grid 2-kolom × 3-baris untuk seluruh 6 pintu lantai (L1–L5 + L6 Menara Master).
    let doors = build_floor_door_cards(&app.state);
    let defeated_core_bosses = dungeon_data::roadmap::floors()
        .iter()
        .filter(|f| app.state.defeated_bosses.iter().any(|b| b == &f.boss.id))
        .count();
    let mut clicked_floor: Option<u32> = None;

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(
            egui::Label::new(theme::pixel_text(
                "GERBANG DUNGEON (6 LANTAI)",
                10.5,
                color::GOLD,
            ))
            .wrap(),
        );
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "Lantai 1 & Aula Guild (L5) terbuka sejak awal · Bos Inti: {defeated_core_bosses}/5"
                ),
                18.0,
                color::GREEN,
            ))
            .wrap(),
        );
        ui.add_space(8.0);

        let rows: Vec<&[FloorDoorCard]> = doors.chunks(2).collect();
        for (row_idx, pair) in rows.iter().enumerate() {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.columns(2, |cols| {
                for (col_idx, door) in pair.iter().enumerate() {
                    if render_floor_door_card(&mut cols[col_idx], door).clicked() {
                        clicked_floor = Some(door.floor_id);
                    }
                }
            });
            if row_idx + 1 < rows.len() {
                ui.add_space(8.0);
            }
        }
    });

    if let Some(target_floor) = clicked_floor {
        if target_floor == 6 {
            app.play_sfx(SfxKind::Click);
            if is_floor_unlocked(6, &app.state.defeated_bosses) {
                app.apply(Action::SelectFloor { floor_id: 6 });
            }
            app.screen = Screen::Tower;
            return;
        }
        let unlocked = is_floor_unlocked(target_floor, &app.state.defeated_bosses);
        if unlocked {
            app.play_sfx(SfxKind::Click);
            app.apply(Action::SelectFloor {
                floor_id: target_floor,
            });
        } else {
            app.play_sfx(SfxKind::Fizzle);
            app.toast = Some(format!(
                "Kalahkan boss Lantai {} untuk membuka Lantai {}.",
                target_floor.saturating_sub(1),
                target_floor
            ));
        }
    }

    ui.add_space(8.0);

    let floor_id = app.state.active_floor_id;
    if floor_id == 6 {
        // Lantai 6 = Menara Master (layar sendiri).
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.set_min_width(ui.available_width());
            sprites::icon_pixel_label(ui, UiIcon::Crown, "LANTAI 6 — MENARA MASTER", 11.5, color::GOLD);
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "7 quest Road to Master, Penjaga Puncak, dan Piagam Kelulusan.",
                    19.0,
                    color::CREAM,
                ))
                .wrap(),
            );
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
        ui.add(egui::Label::new(theme::vt_text("Lantai tidak dikenal.", 20.0, color::RED)).wrap());
        return;
    };
    let theme_color = sprites::parse_hex(&floor.theme_color);
    let done_in_floor = floor
        .topics
        .iter()
        .filter(|t| app.state.completed_rooms.iter().any(|r| r == &t.id))
        .count();

    // Kepala lantai aktif.
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_top(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
            ui.painter().rect_filled(icon_rect, 0.0, color::PANEL_DARK);
            ui.painter().rect_stroke(
                icon_rect,
                0.0,
                Stroke::new(1.5, theme_color),
                StrokeKind::Inside,
            );
            sprites::draw(ui.painter(), icon_rect.shrink(6.0), &sprites::DOOR, theme_color);

            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width());
                ui.add(
                    egui::Label::new(theme::pixel_text(&floor.short_title, 11.0, theme_color))
                        .wrap(),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(theme::vt_text(&floor.phase_title, 19.0, color::CREAM)).wrap(),
                );
            });
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "Monster: {} · {}–{} minggu · {}/{} selesai",
                    floor.monster_family,
                    floor.weeks.min,
                    floor.weeks.max,
                    done_in_floor,
                    floor.topics.len()
                ),
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
        if let Some(tag) = &floor.parallel_tag {
            ui.add_space(6.0);
            egui::Frame::default()
                .fill(color::GOLD_BOX_BG)
                .stroke(Stroke::new(1.0, color::GOLD_DARK))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        sprites::paint_ui_icon(ui, UiIcon::Sparkle, 14.0, color::GOLD);
                        ui.add(egui::Label::new(theme::vt_text(tag, 17.5, color::GOLD)).wrap());
                    });
                });
        }
    });
    ui.add_space(8.0);

    // Seluruh kartu ruangan dirender langsung dalam aliran vertikal lebar penuh
    // (tanpa pembungkus `ui.horizontal`) agar nol overflow horizontal pada 360 dp.
    for topic in &floor.topics {
        let done = app.state.completed_rooms.iter().any(|r| r == &topic.id);
        let unlocked = is_room_unlocked(
            topic,
            &floor.topics,
            &app.state.completed_rooms,
            &app.state.defeated_bosses,
        );
        theme::pixel_box(
            ui,
            if done { PixelBox::Green } else { PixelBox::Normal },
            |ui| {
                ui.set_min_width(ui.available_width());
                room_node(app, ui, floor_id, topic, done, unlocked, theme_color);
            },
        );
        ui.add_space(6.0);
    }

    // Ruang boss.
    ui.add_space(4.0);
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
            ui.horizontal_top(|ui| {
                let (boss_rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
                ui.painter().rect_filled(boss_rect, 0.0, color::PANEL_DARK);
                ui.painter().rect_stroke(
                    boss_rect,
                    0.0,
                    Stroke::new(1.5, if boss_done { color::GOLD } else { color::RED }),
                    StrokeKind::Inside,
                );
                sprites::draw(
                    ui.painter(),
                    boss_rect.shrink(6.0),
                    sprites::monster_sprite(&floor.boss.sprite_type),
                    if boss_done { color::GOLD } else { color::RED },
                );

                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width());
                    sprites::icon_pixel_label(ui, UiIcon::Crown, "RUANG BOSS", 10.5, color::GOLD);
                    ui.add(
                        egui::Label::new(theme::pixel_text(&floor.boss.name, 12.0, color::CREAM))
                            .wrap(),
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(&floor.boss.title, 19.0, color::GOLD))
                            .wrap(),
                    );
                });
            });
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(theme::vt_text(&floor.boss.challenge, 18.5, color::MUTED)).wrap(),
            );
            ui.add_space(8.0);
            if boss_done {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    sprites::paint_ui_icon(ui, UiIcon::Check, 16.0, color::GREEN);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Boss sudah dikalahkan.",
                            20.0,
                            color::GREEN,
                        ))
                        .wrap(),
                    );
                });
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
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    sprites::paint_ui_icon(ui, UiIcon::Lock, 15.0, color::MUTED);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Terkunci — selesaikan semua ruangan lantai ini dulu.",
                            18.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                });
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
    theme_color: Color32,
) {
    // Baris kepala: sprite monster + judul ruangan + status (selalu terbungkus aman).
    ui.horizontal_top(|ui| {
        let (sprite_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), egui::Sense::hover());
        ui.painter().rect_filled(sprite_rect, 0.0, color::PANEL_DARK);
        ui.painter().rect_stroke(
            sprite_rect,
            0.0,
            Stroke::new(
                1.5,
                if done {
                    color::GREEN
                } else if unlocked {
                    theme_color
                } else {
                    color::PANEL_LIGHT
                },
            ),
            StrokeKind::Inside,
        );
        sprites::draw(
            ui.painter(),
            sprite_rect.shrink(5.0),
            sprites::monster_sprite(&topic_monster_type(topic, floor_id)),
            if unlocked || done {
                theme_color
            } else {
                color::MUTED
            },
        );

        ui.vertical(|ui| {
            ui.set_max_width(ui.available_width());
            ui.add(
                egui::Label::new(theme::pixel_text(
                    &format!("No.{} — {}", topic.number, topic.name),
                    10.5,
                    if done { color::GREEN } else { color::CREAM },
                ))
                .wrap(),
            );
            ui.add_space(2.0);
            if done {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    sprites::paint_ui_icon(ui, UiIcon::Check, 13.0, color::GREEN);
                    ui.add(egui::Label::new(theme::vt_text("SELESAI", 17.0, color::GREEN)).wrap());
                });
            } else if !unlocked {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    sprites::paint_ui_icon(ui, UiIcon::Lock, 13.0, color::MUTED);
                    ui.add(egui::Label::new(theme::vt_text("TERKUNCI", 17.0, color::MUTED)).wrap());
                });
            } else {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    sprites::paint_ui_icon(ui, UiIcon::Sword, 13.0, color::CYAN);
                    ui.add(
                        egui::Label::new(theme::vt_text(&topic.monster_name, 17.0, color::CYAN))
                            .wrap(),
                    );
                });
            }
        });
    });

    // Deskripsi ruang lebar penuh di bawah kepala agar bebas kepotong di 360 dp & mode Retro.
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(theme::vt_text(
            &format!(
                "{} · {}–{} minggu · ~{} XP",
                topic.scope,
                topic.weeks.min,
                topic.weeks.max,
                calculate_room_xp(topic.weeks.min, topic.weeks.max)
            ),
            18.5,
            color::MUTED,
        ))
        .wrap(),
    );
    if let Some(note) = &topic.parallel_note {
        ui.add_space(2.0);
        ui.add(egui::Label::new(theme::vt_text(note, 17.5, color::GOLD)).wrap());
    }
    if !topic.flavor.is_empty() {
        ui.add_space(2.0);
        ui.add(egui::Label::new(theme::vt_text(&topic.flavor, 17.5, color::MUTED)).wrap());
    }

    ui.add_space(6.0);
    if !unlocked {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            sprites::paint_ui_icon(ui, UiIcon::Lock, 14.0, color::MUTED);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Terkunci — selesaikan ruangan sebelumnya dulu.",
                    18.0,
                    color::MUTED,
                ))
                .wrap(),
            );
        });
        return;
    }

    if done {
        let best = app
            .state
            .best_score_by_topic
            .get(&topic.id)
            .copied()
            .unwrap_or(0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            sprites::paint_ui_icon(ui, UiIcon::Trophy, 14.0, color::GREEN);
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!("Skor kuis terbaik: {best}%"),
                    18.5,
                    color::GREEN,
                ))
                .wrap(),
            );
        });
        ui.add_space(4.0);
    }

    // Bagian Pelajaran: ringkasan progres chunk + tombol cepat
    // "Lanjut Chunk Berikutnya" + pemilih semua chunk yang bisa dibuka-tutup.
    let summary = TopicChunkSummary::for_topic(topic.number, &app.state.lesson_progress);
    if !summary.chunks.is_empty() {
        let total = summary.chunks.len();
        let all_done = summary.all_done();
        let next_chunk = summary.chunks[summary.next_index];

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            sprites::paint_ui_icon(
                ui,
                if all_done { UiIcon::Check } else { UiIcon::Book },
                14.0,
                if all_done { color::GREEN } else { color::GOLD },
            );
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!("Pelajaran: {}/{total} chunk selesai", summary.completed),
                    18.5,
                    if all_done { color::GREEN } else { color::GOLD },
                ))
                .wrap(),
            );
        });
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

        ui.add_space(6.0);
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
            ui.add_space(6.0);
            egui::Frame::default()
                .fill(color::PANEL_DARK)
                .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
                .inner_margin(egui::Margin::same(8))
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
                        let chunk_label = if is_next {
                            format!("{}. {} · Lanjut", idx + 1, chunk.title)
                        } else {
                            format!("{}. {}", idx + 1, chunk.title)
                        };
                        if theme::pixel_icon_button_full_width(ui, icon, &chunk_label, bg, fg)
                            .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.open_lesson(&chunk.chunk_id);
                        }
                        if idx + 1 < total {
                            ui.add_space(6.0);
                        }
                    }
                });
        }
        ui.add_space(6.0);
    }

    // Aksi utama ruangan: tombol penuh ≥ 48 dp bertumpuk rapi tanpa terpotong di 360 dp.
    if theme::pixel_icon_button_full_width(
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
    ui.add_space(6.0);
    if done {
        if theme::pixel_icon_button_full_width(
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
    } else if theme::pixel_icon_button_full_width(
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

    // Guild Hall Lantai 5: catatan bukti + nama relik.
    if floor_id == 5 {
        if let Some(content) = dungeon_data::content::floor_content(5)
            .and_then(|fc| fc.topics.iter().find(|t| t.topic_id == topic.number))
        {
            ui.add_space(8.0);
            egui::Frame::default()
                .fill(color::PANEL_DARK)
                .stroke(Stroke::new(1.5, color::GOLD_DARK))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if let Some(relic) = &content.relic {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            sprites::paint_ui_icon(ui, UiIcon::Sparkle, 14.0, color::GOLD);
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    &format!("Relik: {relic}"),
                                    18.5,
                                    color::GOLD,
                                ))
                                .wrap(),
                            );
                        });
                    }
                    if let Some(hint) = &content.evidence_hint {
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("Bukti: {hint}"),
                                18.0,
                                color::MUTED,
                            ))
                            .wrap(),
                        );
                    }
                    ui.add_space(6.0);
                    let saved_note = app
                        .state
                        .evidence_notes
                        .get(&topic.id)
                        .cloned()
                        .unwrap_or_default();
                    let mut note = saved_note.clone();
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut note)
                            .id_salt(format!("evidence_note_{}", topic.id))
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
                });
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
    fn floor_door_cards_expose_all_6_floors_including_tower_and_track_unlocks() {
        let mut state = GameState::default();
        let initial = build_floor_door_cards(&state);
        assert_eq!(initial.len(), 6);
        assert_eq!(
            initial.iter().map(|d| d.floor_id).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5, 6]
        );
        // Lantai 1 & Lantai 5 (Aula Guild) terbuka sejak awal; L2-L4 & L6 terkunci.
        assert!(initial[0].unlocked);
        assert!(!initial[1].unlocked);
        assert!(!initial[2].unlocked);
        assert!(!initial[3].unlocked);
        assert!(initial[4].unlocked);
        assert!(!initial[5].unlocked);
        assert_eq!(initial[5].title, "LANTAI 6");
        assert_eq!(initial[5].phase_label, "Menara Master");
        assert_eq!(initial[5].badge, "Endgame");
        assert_eq!(initial[5].total, 7);
        assert_eq!(initial[5].status_text, "5 BOS");

        // Kalahkan seluruh 5 boss inti -> seluruh 6 pintu terbuka termasuk L6 Menara Master.
        for floor in dungeon_data::roadmap::floors() {
            state.defeated_bosses.push(floor.boss.id.clone());
        }
        state.completed_tower_quests.push("m1".to_string());
        let unlocked_all = build_floor_door_cards(&state);
        assert!(unlocked_all.iter().all(|d| d.unlocked));
        assert_eq!(unlocked_all[0].status_text, "★ BOS");
        assert_eq!(unlocked_all[5].done, 1);
        assert_eq!(unlocked_all[5].total, 7);
        assert_eq!(unlocked_all[5].status_text, "BUKA");

        state.certificate_issued_at = Some("2026-12-18T10:00:00Z".to_string());
        let master_done = build_floor_door_cards(&state);
        assert_eq!(master_done[5].status_text, "★ MASTER");
    }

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
