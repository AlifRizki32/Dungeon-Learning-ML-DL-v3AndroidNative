//! Peta Dungeon (`DungeonMap.tsx` v2.1.0).
//!
//! Pemilih 6 pintu lantai inti (`L1–L5` + `L6 Menara Master`), portal Ekspansi
//! Opsional Lantai 7 (*Sayap GenAI & Agen*), node ruangan ramah 360 dp dengan
//! lencana rujukan lantai paralel Lantai 5, pemilih seluruh 166 chunk pelajaran,
//! ruang boss (termasuk Boss 7 *Ilusionis Halusinasi Agung*), dan catatan bukti
//! (evidence) Lantai 5 & Lantai 7.

use std::collections::BTreeMap;

use dungeon_core::{
    formulas::{
        calculate_room_xp, is_boss_unlocked_with_dlc, is_floor_unlocked_with_dlc,
        is_room_unlocked_with_dlc,
    },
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
        motion::{self, BurstKind},
        sprites::{self, SpriteMotion, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Batas karakter catatan bukti Lantai 5 & Lantai 7 (paritas reducer core).
const MAX_EVIDENCE_NOTE_CHARS: usize = 300;
/// Pesan toast saat portal Lantai 7 DLC diketuk dalam keadaan terkunci.
const DLC_LOCKED_TOAST: &str =
    "Kalahkan Boss Lantai 3 atau aktifkan Pratinjau DLC di Pengaturan";

/// Kilau sudut emas/hijau berdenyut lembut pada pintu lantai aktif (non-Minimal).
fn paint_active_door_glint(
    painter: &egui::Painter,
    rect: Rect,
    boss_defeated: bool,
    f: motion::FrameMotionCtx,
) {
    if f.quality.is_minimal() || !rect.is_positive() {
        return;
    }
    let t = if f.now.is_finite() { f.now as f32 } else { 0.0 };
    let wave = ((t * 3.0).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let alpha = (85.0 + wave * 165.0).round().clamp(0.0, 255.0) as u8;
    let base = if boss_defeated {
        color::GREEN
    } else {
        color::GOLD
    };
    let tint = Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), alpha);
    let cream = Color32::from_rgba_unmultiplied(
        color::CREAM.r(),
        color::CREAM.g(),
        color::CREAM.b(),
        alpha,
    );

    let inner = rect.shrink(3.0);
    if inner.width() < 20.0 || inner.height() < 20.0 {
        return;
    }
    let arm = 6.0_f32;
    let th = 2.0_f32;
    // Sudut kiri-atas
    painter.rect_filled(Rect::from_min_size(inner.left_top(), Vec2::new(arm, th)), 0.0, tint);
    painter.rect_filled(Rect::from_min_size(inner.left_top(), Vec2::new(th, arm)), 0.0, tint);
    // Sudut kanan-atas
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(inner.right() - arm, inner.top()), Vec2::new(arm, th)),
        0.0,
        tint,
    );
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(inner.right() - th, inner.top()), Vec2::new(th, arm)),
        0.0,
        tint,
    );
    // Sudut kiri-bawah
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(inner.left(), inner.bottom() - th), Vec2::new(arm, th)),
        0.0,
        tint,
    );
    painter.rect_filled(
        Rect::from_min_size(Pos2::new(inner.left(), inner.bottom() - arm), Vec2::new(th, arm)),
        0.0,
        tint,
    );
    // Sudut kanan-bawah
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(inner.right() - arm, inner.bottom() - th),
            Vec2::new(arm, th),
        ),
        0.0,
        tint,
    );
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(inner.right() - th, inner.bottom() - arm),
            Vec2::new(th, arm),
        ),
        0.0,
        tint,
    );

    if wave > 0.52 {
        painter.rect_filled(
            Rect::from_min_size(inner.left_top(), Vec2::splat(2.0)),
            0.0,
            cream,
        );
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(inner.right() - 2.0, inner.bottom() - 2.0), Vec2::splat(2.0)),
            0.0,
            cream,
        );
    }

    motion::request_ambient_frame(painter.ctx());
}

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

/// Data portal Ekspansi Opsional Lantai 7 (*Sayap GenAI & Agen*).
#[derive(Debug, Clone, PartialEq)]
struct DlcPortalCard {
    floor_id: u32,
    title: String,
    weeks_badge: String,
    done: usize,
    total: usize,
    unlocked: bool,
    boss_defeated: bool,
    preview_active: bool,
    active: bool,
    status_text: String,
    status_color: Color32,
}

/// Susun seluruh 6 pintu lantai inti (Lantai 1–5 + Lantai 6 Menara Master) sesuai state pemain.
fn build_floor_door_cards(state: &GameState) -> Vec<FloorDoorCard> {
    let mut cards = Vec::with_capacity(6);

    for floor in dungeon_data::roadmap::floors() {
        let unlocked =
            is_floor_unlocked_with_dlc(floor.id, &state.defeated_bosses, state.unlocked_dlc_preview);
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
    let tower_unlocked =
        is_floor_unlocked_with_dlc(tower.id, &state.defeated_bosses, state.unlocked_dlc_preview);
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

/// Susun data kartu portal Lantai 7 DLC (*Sayap GenAI & Agen — Ekspansi Opsional*).
fn build_dlc_portal_card(state: &GameState) -> DlcPortalCard {
    let dlc = dungeon_data::roadmap::dlc_floor();
    let unlocked =
        is_floor_unlocked_with_dlc(dlc.id, &state.defeated_bosses, state.unlocked_dlc_preview);
    let boss_defeated = state.defeated_bosses.iter().any(|b| b == &dlc.boss.id);
    let has_boss_3 = state.defeated_bosses.iter().any(|b| b == "boss-3");
    let preview_active = unlocked && state.unlocked_dlc_preview && !has_boss_3;
    let done = dlc
        .topics
        .iter()
        .filter(|t| state.completed_rooms.iter().any(|r| r == &t.id))
        .count();
    let total = dlc.topics.len();
    let (status_text, status_color) = if !unlocked {
        ("KUNCI".to_string(), color::MUTED)
    } else if boss_defeated {
        ("★ BOS".to_string(), color::GOLD)
    } else if preview_active {
        ("PRATINJAU".to_string(), color::CYAN)
    } else {
        ("BUKA".to_string(), color::GREEN)
    };

    DlcPortalCard {
        floor_id: dlc.id,
        title: "Sayap GenAI & Agen — L7 Ekspansi Opsional".to_string(),
        weeks_badge: format!("{}–{} mgg (Opsional)", dlc.weeks.min, dlc.weeks.max),
        done,
        total,
        unlocked,
        boss_defeated,
        preview_active,
        active: state.active_floor_id == dlc.id,
        status_text,
        status_color,
    }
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
fn render_floor_door_card(
    ui: &mut Ui,
    door: &FloorDoorCard,
    f: motion::FrameMotionCtx,
) -> egui::Response {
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
        if door.active && door.unlocked {
            paint_active_door_glint(&painter, rect, door.boss_defeated, f);
        }

        let pad = 8.0;
        let inner_w = (rect.width() - pad * 2.0).max(40.0);

        // Kiri atas: sprite monster aktif (bernafas) / pintu / gembok dalam bingkai gelap 30×30 dp.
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
            if door.active {
                if door.floor_id <= 5 {
                    sprites::draw_monster_animated(
                        &painter,
                        icon_box.shrink(2.0),
                        door.floor_id,
                        SpriteMotion::IdleBob { phase: 0.0 },
                        f,
                    );
                } else {
                    sprites::draw_animated(
                        &painter,
                        icon_box.shrink(2.0),
                        &sprites::DOOR,
                        door.accent,
                        SpriteMotion::IdleBob { phase: 0.0 },
                        f,
                    );
                }
            } else {
                sprites::draw(&painter, icon_box.shrink(4.0), &sprites::DOOR, door.accent);
            }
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

/// Gambar kartu portal Lantai 7 Ekspansi Opsional (*Sayap GenAI & Agen*) dalam
/// `PixelBox::Purple`, mengembalikan `true` saat pemain mengetuk portal.
fn render_dlc_portal_card(ui: &mut Ui, card: &DlcPortalCard, f: motion::FrameMotionCtx) -> bool {
    let mut tapped = false;
    let scope_resp = ui.scope(|ui| {
        theme::pixel_box(ui, PixelBox::Purple, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(46.0), egui::Sense::hover());
                let frame_border = if card.active {
                    color::GOLD
                } else if card.unlocked {
                    color::PURPLE_LIGHT
                } else {
                    color::PANEL_LIGHT
                };
                ui.painter().rect_filled(icon_rect, 0.0, color::ABYSS);
                ui.painter().rect_stroke(
                    icon_rect,
                    0.0,
                    Stroke::new(1.5, frame_border),
                    StrokeKind::Inside,
                );
                sprites::draw_animated(
                    ui.painter(),
                    icon_rect.shrink(3.0),
                    &sprites::ILLUSIONIST,
                    if card.unlocked {
                        color::PURPLE_LIGHT
                    } else {
                        color::MUTED
                    },
                    SpriteMotion::HoverFloat { phase: 0.4 },
                    f,
                );
                if !card.unlocked || card.boss_defeated {
                    let corner = Rect::from_min_size(
                        Pos2::new(icon_rect.right() - 12.0, icon_rect.top() - 2.0),
                        Vec2::splat(13.0),
                    );
                    ui.painter().rect_filled(corner, 0.0, color::ABYSS);
                    let (c_icon, c_color) = if !card.unlocked {
                        (UiIcon::Lock, color::RED)
                    } else {
                        (UiIcon::Check, color::GOLD)
                    };
                    sprites::draw_ui_icon(ui.painter(), corner.shrink(1.5), c_icon, c_color);
                }

                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width());
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Dlc,
                        "SAYAP GENAI & AGEN — L7 EKSPANSI OPSIONAL",
                        8.5,
                        color::PURPLE_LIGHT,
                    );
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        egui::Frame::default()
                            .fill(color::ABYSS)
                            .stroke(Stroke::new(1.0, card.status_color))
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(theme::pixel_text(&card.status_text, 7.5, card.status_color));
                            });
                        ui.label(theme::vt_text(
                            &format!("{}/{} topik · {}", card.done, card.total, card.weeks_badge),
                            17.5,
                            if card.unlocked {
                                color::CREAM
                            } else {
                                color::MUTED
                            },
                        ));
                    });
                });
            });

            ui.add_space(5.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Opsional — tidak menghambat Lantai 4 atau Menara Master.",
                    17.5,
                    color::MUTED,
                ))
                .wrap(),
            );
            ui.add_space(6.0);

            let (btn_icon, btn_label, btn_bg, btn_fg) = if card.active {
                (
                    UiIcon::Check,
                    "Aktif: Sayap GenAI & Agen (L7)",
                    color::PURPLE,
                    color::CREAM,
                )
            } else if card.unlocked {
                (
                    UiIcon::Dlc,
                    "Masuk Sayap GenAI & Agen (L7)",
                    color::PURPLE,
                    color::CREAM,
                )
            } else {
                (
                    UiIcon::Lock,
                    "Terkunci — Sayap GenAI & Agen (L7)",
                    color::DUNGEON,
                    color::MUTED,
                )
            };
            if theme::pixel_icon_button_full_width(ui, btn_icon, btn_label, btn_bg, btn_fg)
                .clicked()
            {
                tapped = true;
            }
        });
    });
    let outer = scope_resp.response.rect;
    let card_rect = Rect::from_min_max(
        outer.min,
        Pos2::new(
            (outer.max.x - 3.0).max(outer.min.x),
            (outer.max.y - 4.0).max(outer.min.y),
        ),
    );
    if ui.is_rect_visible(card_rect) {
        motion::paint_arcane_motes(ui.painter(), card_rect.shrink(4.0), color::PURPLE_LIGHT, f);
    }
    tapped
}

pub fn show_dungeon(app: &mut App, ui: &mut Ui) {
    let f = motion::frame_ctx(ui.ctx());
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

    // Gerbang Dungeon: grid 2-kolom × 3-baris untuk seluruh 6 pintu lantai inti (L1–L5 + L6 Menara Master).
    let doors = build_floor_door_cards(&app.state);
    let dlc_card = build_dlc_portal_card(&app.state);
    let defeated_core_bosses = dungeon_data::roadmap::floors()
        .iter()
        .filter(|fl| app.state.defeated_bosses.iter().any(|b| b == &fl.boss.id))
        .count();
    let mut clicked_floor: Option<u32> = None;

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(
            egui::Label::new(theme::pixel_text(
                "GERBANG DUNGEON (6 LANTAI INTI)",
                10.0,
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
                    if render_floor_door_card(&mut cols[col_idx], door, f).clicked() {
                        clicked_floor = Some(door.floor_id);
                    }
                }
            });
            if row_idx + 1 < rows.len() {
                ui.add_space(8.0);
            }
        }
    });

    ui.add_space(8.0);
    // Portal Ekspansi Opsional Lantai 7 (Sayap GenAI & Agen) tepat di bawah grid 2×3 inti.
    if render_dlc_portal_card(ui, &dlc_card, f) {
        clicked_floor = Some(dlc_card.floor_id);
    }

    if let Some(target_floor) = clicked_floor {
        if target_floor == 6 {
            app.play_sfx(SfxKind::Click);
            if is_floor_unlocked_with_dlc(
                6,
                &app.state.defeated_bosses,
                app.state.unlocked_dlc_preview,
            ) {
                app.apply(Action::SelectFloor { floor_id: 6 });
            }
            app.screen = Screen::Tower;
            return;
        }
        let unlocked = is_floor_unlocked_with_dlc(
            target_floor,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview,
        );
        if unlocked {
            app.play_sfx(SfxKind::Click);
            if target_floor == 7 && app.state.active_floor_id != 7 {
                app.motion.trigger_burst(BurstKind::MagicCast, None);
            }
            app.apply(Action::SelectFloor {
                floor_id: target_floor,
            });
        } else {
            app.play_sfx(SfxKind::Fizzle);
            if target_floor == 7 {
                app.show_toast(DLC_LOCKED_TOAST);
            } else {
                app.show_toast(format!(
                    "Kalahkan boss Lantai {} untuk membuka Lantai {}.",
                    target_floor.saturating_sub(1),
                    target_floor
                ));
            }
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

    if floor_id == 7
        && !is_floor_unlocked_with_dlc(
            7,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview,
        )
    {
        theme::pixel_box(ui, PixelBox::Purple, |ui| {
            ui.set_min_width(ui.available_width());
            sprites::icon_pixel_label(
                ui,
                UiIcon::Lock,
                "SAYAP GENAI & AGEN TERKUNCI",
                10.0,
                color::PURPLE_LIGHT,
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(DLC_LOCKED_TOAST, 18.5, color::CREAM)).wrap(),
            );
            ui.add_space(8.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Back,
                "Kembali ke Lantai 1",
                color::DUNGEON,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.apply(Action::SelectFloor { floor_id: 1 });
            }
        });
        return;
    }

    let Some(floor) = dungeon_data::roadmap::floor(floor_id) else {
        ui.add(egui::Label::new(theme::vt_text("Lantai tidak dikenal.", 20.0, color::RED)).wrap());
        return;
    };
    let is_dlc_floor = floor_id == 7;
    let theme_color = if is_dlc_floor {
        color::PURPLE_LIGHT
    } else {
        sprites::parse_hex(&floor.theme_color)
    };
    let done_in_floor = floor
        .topics
        .iter()
        .filter(|t| app.state.completed_rooms.iter().any(|r| r == &t.id))
        .count();

    // Kepala lantai aktif.
    let floor_header_scope = ui.scope(|ui| {
        theme::pixel_box(
            ui,
            if is_dlc_floor {
                PixelBox::Purple
            } else {
                PixelBox::Normal
            },
            |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
                    ui.painter().rect_filled(icon_rect, 0.0, color::PANEL_DARK);
                    ui.painter().rect_stroke(
                        icon_rect,
                        0.0,
                        Stroke::new(1.5, theme_color),
                        StrokeKind::Inside,
                    );
                    if is_dlc_floor {
                        sprites::draw_animated(
                            ui.painter(),
                            icon_rect.shrink(3.0),
                            &sprites::ILLUSIONIST,
                            theme_color,
                            SpriteMotion::HoverFloat { phase: 0.4 },
                            f,
                        );
                    } else {
                        sprites::draw(
                            ui.painter(),
                            icon_rect.shrink(6.0),
                            &sprites::DOOR,
                            theme_color,
                        );
                    }

                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width());
                        ui.add(
                            egui::Label::new(theme::pixel_text(
                                &floor.short_title,
                                10.5,
                                theme_color,
                            ))
                            .wrap(),
                        );
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &floor.phase_title,
                                19.0,
                                color::CREAM,
                            ))
                            .wrap(),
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
                    let (tag_bg, tag_stroke, tag_fg, tag_icon) = if is_dlc_floor {
                        (
                            color::CYAN_BOX_BG,
                            color::CYAN,
                            color::CYAN,
                            UiIcon::Dlc,
                        )
                    } else {
                        (
                            color::GOLD_BOX_BG,
                            color::GOLD_DARK,
                            color::GOLD,
                            UiIcon::Sparkle,
                        )
                    };
                    egui::Frame::default()
                        .fill(tag_bg)
                        .stroke(Stroke::new(1.0, tag_stroke))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                sprites::paint_ui_icon(ui, tag_icon, 14.0, tag_fg);
                                ui.add(egui::Label::new(theme::vt_text(tag, 17.5, tag_fg)).wrap());
                            });
                        });
                }
            },
        );
    });
    if is_dlc_floor {
        let outer = floor_header_scope.response.rect;
        let card_rect = Rect::from_min_max(
            outer.min,
            Pos2::new(
                (outer.max.x - 3.0).max(outer.min.x),
                (outer.max.y - 4.0).max(outer.min.y),
            ),
        );
        if ui.is_rect_visible(card_rect) {
            motion::paint_arcane_motes(
                ui.painter(),
                card_rect.shrink(4.0),
                color::PURPLE_LIGHT,
                f,
            );
        }
    }
    ui.add_space(8.0);

    // Seluruh kartu ruangan dirender langsung dalam aliran vertikal lebar penuh
    // (tanpa pembungkus `ui.horizontal`) agar nol overflow horizontal pada 360 dp.
    for topic in &floor.topics {
        let done = app.state.completed_rooms.iter().any(|r| r == &topic.id);
        let unlocked = is_room_unlocked_with_dlc(
            topic,
            &floor.topics,
            &app.state.completed_rooms,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview,
        );
        let box_style = if done {
            PixelBox::Green
        } else if is_dlc_floor {
            PixelBox::Purple
        } else {
            PixelBox::Normal
        };
        theme::pixel_box(ui, box_style, |ui| {
            ui.set_min_width(ui.available_width());
            room_node(app, ui, floor_id, topic, done, unlocked, theme_color);
        });
        ui.add_space(6.0);
    }

    // Ruang boss (Lantai 1–5 + Boss 7 Ilusionis Halusinasi Agung).
    ui.add_space(4.0);
    let boss_unlocked = is_boss_unlocked_with_dlc(
        floor_id,
        &floor.topics,
        &app.state.completed_rooms,
        &app.state.defeated_bosses,
        app.state.unlocked_dlc_preview,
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
                    Stroke::new(
                        1.5,
                        if boss_done {
                            color::GOLD
                        } else if is_dlc_floor {
                            color::PURPLE_LIGHT
                        } else {
                            color::RED
                        },
                    ),
                    StrokeKind::Inside,
                );
                sprites::draw(
                    ui.painter(),
                    boss_rect.shrink(6.0),
                    sprites::monster_sprite(&floor.boss.sprite_type),
                    if boss_done {
                        color::GOLD
                    } else if is_dlc_floor {
                        color::PURPLE_LIGHT
                    } else {
                        color::RED
                    },
                );

                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width());
                    let boss_heading = if is_dlc_floor {
                        "RUANG BOSS EKSPANSI (L7)"
                    } else {
                        "RUANG BOSS"
                    };
                    sprites::icon_pixel_label(ui, UiIcon::Crown, boss_heading, 10.0, color::GOLD);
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
    fn topic_chunk_summary_exposes_all_146_topic_chunks_and_picks_next_incomplete() {
        // Pastikan seluruh 28 topik inti Lantai 1–5 memiliki 128 chunk + 6 topik DLC Lantai 7 memiliki 18 chunk.
        let empty = BTreeMap::new();
        let core_chunks: usize = (1..=28)
            .map(|n| TopicChunkSummary::for_topic(n, &empty).chunks.len())
            .sum();
        assert_eq!(core_chunks, 128);
        let dlc_chunks: usize = (29..=34)
            .map(|n| TopicChunkSummary::for_topic(n, &empty).chunks.len())
            .sum();
        assert_eq!(dlc_chunks, 18);

        // Topik 1 punya 4 chunk (t1c1..t1c4): progres bertahap menggeser next_index 0 -> 1 -> 2 -> 3 -> 0.
        let mut progress = BTreeMap::new();
        let s0 = TopicChunkSummary::for_topic(1, &progress);
        assert_eq!(s0.chunks.len(), 4);
        assert_eq!(s0.completed, 0);
        assert_eq!(s0.next_index, 0);
        assert!(!s0.all_done());

        for (i, chunk) in s0.chunks.iter().enumerate() {
            progress.insert(
                chunk.chunk_id.clone(),
                LessonChunkProgress {
                    done: true,
                    attempts: 1,
                    attempted_activities: Vec::new(),
                },
            );
            let st = TopicChunkSummary::for_topic(1, &progress);
            assert_eq!(st.completed, i + 1);
            if i + 1 < s0.chunks.len() {
                assert!(!st.all_done());
                assert_eq!(st.next_index, i + 1);
            } else {
                assert!(st.all_done());
                assert_eq!(st.next_index, 0);
            }
        }
    }

    #[test]
    fn headless_dungeon_motion_renders_without_overflow_at_360x640_and_360x780() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_map_motion_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.state.unlocked_dlc_preview = true;
        app.screen = Screen::Dungeon;

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        for (floor_id, reduce_motion, h) in [
            (1u32, false, 780.0_f32),
            (7u32, false, 640.0_f32),
            (7u32, true, 640.0_f32),
        ] {
            app.state.active_floor_id = floor_id;
            app.state.reduce_motion = reduce_motion;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, h))),
                time: Some(1.25),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= 361.0,
                        "Dungeon text overflow at floor {floor_id} (max_x={:.1}): '{}'",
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
