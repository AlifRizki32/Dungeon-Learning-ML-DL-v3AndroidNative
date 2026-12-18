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
use egui::{Align, Align2, Color32, FontFamily, FontId, Layout, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    app::{App, Dialog},
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Merah koral kontras tinggi di atas latar merah gelap `#291324`.
const FEEDBACK_RED_FG: Color32 = Color32::from_rgb(255, 110, 120);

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

#[inline]
fn active_chip_font(size_comfortable: f32, size_retro: f32) -> FontId {
    match theme::current_reading_font() {
        ReadingFont::Comfortable => {
            FontId::new(size_comfortable, FontFamily::Name(theme::FONT_READABLE.into()))
        }
        ReadingFont::Retro => FontId::new(size_retro, FontFamily::Name(theme::FONT_VT.into())),
    }
}

#[inline]
fn chip_pixel_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(theme::FONT_PIXEL.into()))
}

/// Chip chunk pelajaran lebar penuh (≥ 48 dp, terbungkus aman di ≤ 320 dp):
/// selesai = aksen hijau + centang, chunk berikutnya = sorotan emas/cyan "LANJUT".
#[allow(clippy::too_many_arguments)]
fn render_chunk_chip(
    ui: &mut Ui,
    icon: UiIcon,
    icon_color: Color32,
    label: &str,
    badge: Option<(&str, Color32)>,
    bg: Color32,
    fg: Color32,
    border: Color32,
) -> egui::Response {
    let pad_x = 10.0;
    let pad_y = 10.0;
    let icon_size = 15.0;
    let gap = 8.0;
    let avail_w = ui.available_width().max(theme::TOUCH_MIN);

    let badge_w = badge.map(|(text, _)| (text.chars().count() as f32 * 8.0 + 14.0).max(52.0)).unwrap_or(0.0);
    let badge_gap = if badge.is_some() { 8.0 } else { 0.0 };
    let max_text_w = (avail_w - pad_x * 2.0 - icon_size - gap - badge_w - badge_gap).max(60.0);

    let galley = ui.painter().layout(
        label.to_owned(),
        active_chip_font(14.0, 18.0),
        fg,
        max_text_w,
    );
    let desired_h = (pad_y * 2.0 + galley.size().y.max(icon_size)).max(theme::TOUCH_MIN);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, desired_h), egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let fill = if resp.is_pointer_button_down_on() {
            color::PANEL_INNER
        } else if resp.hovered() {
            Color32::from_rgb(
                bg.r().saturating_add(14),
                bg.g().saturating_add(14),
                bg.b().saturating_add(16),
            )
        } else {
            bg
        };
        let stroke_color = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            border
        };

        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, stroke_color),
            StrokeKind::Inside,
        );

        let icon_rect = Rect::from_center_size(
            Pos2::new(rect.left() + pad_x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        sprites::draw_ui_icon(&painter, icon_rect, icon, icon_color);

        let text_pos = Pos2::new(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);

        if let Some((b_text, b_color)) = badge {
            let pill = Rect::from_center_size(
                Pos2::new(rect.right() - pad_x - badge_w * 0.5, rect.center().y),
                Vec2::new(badge_w, 22.0),
            );
            painter.rect_filled(pill, 0.0, color::ABYSS);
            painter.rect_stroke(pill, 0.0, Stroke::new(1.0, b_color), StrokeKind::Inside);
            painter.text(
                pill.center(),
                Align2::CENTER_CENTER,
                b_text,
                chip_pixel_font(7.5),
                b_color,
            );
        }
    }

    resp
}

/// Tombol pilihan jawaban Dojo seragam: lebar penuh, rata kiri konsisten sebelum
/// maupun sesudah memilih (slot lencana kiri tetap 24×24 dp sehingga teks tidak
/// pernah melompat ke kiri/tengah saat jawaban dipilih).
#[allow(clippy::too_many_arguments)]
fn render_dojo_option(
    ui: &mut Ui,
    letter: char,
    state_icon: Option<UiIcon>,
    text: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
    badge_bg: Color32,
    badge_fg: Color32,
) -> egui::Response {
    let pad_x = 10.0;
    let pad_y = 10.0;
    let badge_size = 24.0;
    let gap = 10.0;
    let avail_w = ui.available_width().max(theme::TOUCH_MIN);
    let max_text_w = (avail_w - pad_x * 2.0 - badge_size - gap).max(60.0);

    let galley = ui.painter().layout(
        text.to_owned(),
        active_chip_font(15.0, 19.5),
        fg,
        max_text_w,
    );
    let desired_h = (pad_y * 2.0 + galley.size().y.max(badge_size)).max(theme::TOUCH_MIN);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(avail_w, desired_h), egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let fill = if resp.is_pointer_button_down_on() {
            Color32::from_rgb(
                bg.r().saturating_sub(14),
                bg.g().saturating_sub(14),
                bg.b().saturating_sub(14),
            )
        } else if resp.hovered() {
            Color32::from_rgb(
                bg.r().saturating_add(14),
                bg.g().saturating_add(14),
                bg.b().saturating_add(16),
            )
        } else {
            bg
        };
        let stroke_color = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            border
        };

        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, stroke_color),
            StrokeKind::Inside,
        );

        let badge_rect = Rect::from_center_size(
            Pos2::new(rect.left() + pad_x + badge_size * 0.5, rect.center().y),
            Vec2::splat(badge_size),
        );
        painter.rect_filled(badge_rect, 0.0, badge_bg);
        painter.rect_stroke(
            badge_rect,
            0.0,
            Stroke::new(1.0, badge_fg),
            StrokeKind::Inside,
        );
        if let Some(icon) = state_icon {
            sprites::draw_ui_icon(&painter, badge_rect.shrink(4.0), icon, badge_fg);
        } else {
            painter.text(
                badge_rect.center(),
                Align2::CENTER_CENTER,
                letter.to_string(),
                chip_pixel_font(10.0),
                badge_fg,
            );
        }

        let text_pos = Pos2::new(
            badge_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);
    }

    resp
}

pub fn show_grimoire(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Book, "GRIMOIRE & DOJO", 15.0, color::GREEN);
    ui.add(
        egui::Label::new(theme::vt_text(
            "Kumpulan mantra (rumus), scroll, chunk pelajaran, dan Dojo latihan soal.",
            19.0,
            color::MUTED,
        ))
        .wrap(),
    );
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
        let daily_xp =
            effective_dojo_daily_xp(&app.state.dojo_daily_xp, app.cached_today_key());
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.set_min_width(ui.available_width());
            sprites::icon_pixel_label(ui, UiIcon::Dojo, "DOJO", 11.5, color::GOLD);
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!(
                        "Latihan soal dari topik yang sudah dikalahkan (+{DOJO_CORRECT_XP} XP/benar). XP Dojo hari ini: {daily_xp}/{DOJO_DAILY_XP_CAP} XP (batas harian {DOJO_DAILY_XP_CAP} XP)."
                    ),
                    19.0,
                    color::CREAM,
                ))
                .wrap(),
            );
            if daily_xp >= DOJO_DAILY_XP_CAP {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        "Batas XP harian tercapai — tetap bisa berlatih untuk mempertajam ingatan.",
                        18.0,
                        color::GOLD,
                    ))
                    .wrap(),
                );
            }
            let can_start = !app.state.completed_rooms.is_empty();
            if !can_start {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        "Selesaikan satu ruangan dulu untuk membuka Dojo.",
                        18.5,
                        color::MUTED,
                    ))
                    .wrap(),
                );
            }
            ui.add_space(8.0);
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

    // Tab lantai (L1–L5) dalam 5 kolom seimbang selebar kartu, semua ≥ 48 dp.
    let active_tab = app.grimoire.floor_tab();
    let mut picked_tab: Option<u32> = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.columns(5, |cols| {
            for (i, col) in cols.iter_mut().enumerate() {
                let floor_id = (i + 1) as u32;
                let active = active_tab == floor_id;
                let (bg, fg, border) = if active {
                    (color::GREEN, color::ABYSS, color::CREAM)
                } else {
                    (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
                };
                let w = col.available_width().max(theme::TOUCH_MIN);
                let (rect, resp) =
                    col.allocate_exact_size(Vec2::new(w, theme::TOUCH_MIN), egui::Sense::click());
                if col.is_rect_visible(rect) {
                    let painter = col.painter().with_clip_rect(rect);
                    let fill = if resp.hovered() && !active {
                        color::PANEL_INNER
                    } else {
                        bg
                    };
                    painter.rect_filled(rect, 0.0, fill);
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(2.0, if resp.hovered() { color::GOLD } else { border }),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        format!("L{floor_id}"),
                        chip_pixel_font(10.0),
                        fg,
                    );
                }
                if resp.clicked() {
                    picked_tab = Some(floor_id);
                }
            }
        });
    });
    if let Some(tab) = picked_tab {
        app.play_sfx(SfxKind::Click);
        app.grimoire.floor_tab = tab;
    }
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
                ui.horizontal_top(|ui| {
                    let (book_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(40.0), egui::Sense::hover());
                    ui.painter().rect_filled(book_rect, 0.0, color::PANEL_DARK);
                    ui.painter().rect_stroke(
                        book_rect,
                        0.0,
                        Stroke::new(1.5, if unlocked { theme_color } else { color::RED }),
                        StrokeKind::Inside,
                    );
                    sprites::draw(
                        ui.painter(),
                        book_rect.shrink(5.0),
                        &sprites::BOOK,
                        if unlocked { theme_color } else { color::MUTED },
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
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("Mantra: {}", tc.spell.name),
                                19.5,
                                color::GOLD,
                            ))
                            .wrap(),
                        );
                    });
                });
                ui.add_space(6.0);

                if unlocked {
                    // Kotak rumus monospace gelap `#0d0a1a` dengan bingkai tajam.
                    if !tc.spell.formulas.is_empty() {
                        egui::Frame::default()
                            .fill(color::ABYSS)
                            .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
                            .inner_margin(egui::Margin::symmetric(10, 8))
                            .show(ui, |ui| {
                                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(theme::pixel_text("RUMUS MANTRA", 8.5, color::CYAN));
                                    ui.add_space(4.0);
                                    for (idx, formula) in tc.spell.formulas.iter().enumerate() {
                                        ui.add(
                                            egui::Label::new(theme::mono_text(
                                                &format!("• {formula}"),
                                                13.0,
                                                color::CREAM,
                                            ))
                                            .wrap(),
                                        );
                                        if idx + 1 < tc.spell.formulas.len() {
                                            ui.add_space(3.0);
                                        }
                                    }
                                });
                            });
                        ui.add_space(6.0);
                    }

                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("Scroll: {} paragraf", tc.scroll.paragraphs.len()),
                            18.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                    if let Some(best) = app.state.best_score_by_topic.get(&topic.id) {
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
                    if let Some(next_chunk) = chunks.get(next_idx) {
                        ui.add_space(6.0);
                        let lesson_label = if all_chunks_done {
                            format!("Ulang Chunk 1/{}", chunks.len())
                        } else {
                            format!("Lanjut Chunk {}/{}", next_idx + 1, chunks.len())
                        };
                        if theme::pixel_icon_button_full_width(
                            ui,
                            UiIcon::Book,
                            &lesson_label,
                            color::PANEL_INNER,
                            color::GOLD,
                        )
                        .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.open_lesson(&next_chunk.chunk_id);
                        }
                    }

                    // Seluruh chunk topik sebagai chip sentuh ≥ 48 dp terbungkus rapi di ≤ 320 dp:
                    // selesai = hijau + centang, chunk berikutnya = sorotan emas + lencana cyan "LANJUT".
                    if !chunks.is_empty() {
                        ui.add_space(8.0);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            sprites::paint_ui_icon(
                                ui,
                                if all_chunks_done {
                                    UiIcon::Check
                                } else {
                                    UiIcon::Book
                                },
                                14.0,
                                if all_chunks_done {
                                    color::GREEN
                                } else {
                                    color::GOLD
                                },
                            );
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    &format!("Chunk Pelajaran ({completed_chunks}/{})", chunks.len()),
                                    18.0,
                                    if all_chunks_done {
                                        color::GREEN
                                    } else {
                                        color::GOLD
                                    },
                                ))
                                .wrap(),
                            );
                        });
                        ui.add_space(4.0);
                        for (idx, chunk) in chunks.iter().enumerate() {
                            let c_done = is_chunk_complete(chunk, &app.state.lesson_progress);
                            let is_next = !all_chunks_done && idx == next_idx;
                            let chip_label = format!("{}. {}", idx + 1, chunk.title);
                            let resp = if c_done {
                                render_chunk_chip(
                                    ui,
                                    UiIcon::Check,
                                    color::GREEN,
                                    &chip_label,
                                    Some(("SELESAI", color::GREEN)),
                                    color::GREEN_BOX_BG,
                                    color::CREAM,
                                    color::GREEN,
                                )
                            } else if is_next {
                                render_chunk_chip(
                                    ui,
                                    UiIcon::Play,
                                    color::GOLD,
                                    &chip_label,
                                    Some(("LANJUT", color::CYAN)),
                                    color::GOLD_BOX_BG,
                                    color::GOLD,
                                    color::GOLD,
                                )
                            } else {
                                render_chunk_chip(
                                    ui,
                                    UiIcon::Play,
                                    color::MUTED,
                                    &chip_label,
                                    None,
                                    color::PANEL_DARK,
                                    color::MUTED,
                                    color::BORDER_LIGHT,
                                )
                            };
                            if resp.clicked() {
                                app.play_sfx(SfxKind::Click);
                                app.open_lesson(&chunk.chunk_id);
                            }
                            if idx + 1 < chunks.len() {
                                ui.add_space(4.0);
                            }
                        }
                    }
                } else {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        sprites::paint_ui_icon(ui, UiIcon::Lock, 14.0, color::MUTED);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                "Mantra terkunci — kalahkan monster ruangan ini untuk membuka.",
                                18.5,
                                color::MUTED,
                            ))
                            .wrap(),
                        );
                    });
                }
            },
        );
        ui.add_space(6.0);
    }
}

/// Panel Dojo: satu soal per langkah, pilihan jawaban rata kiri seragam ≥ 48 dp,
/// umpan balik otomatis tergulir ke tampilan (`scroll_to_me`), dan XP dicatat sekali.
fn show_dojo(app: &mut App, ui: &mut Ui, session: &mut DojoSession, close: &mut bool) {
    let scroll_id = ui.make_persistent_id("dojo_scroll_to_feedback_frames");

    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        ui.set_min_width(ui.available_width());
        sprites::icon_pixel_label(ui, UiIcon::Dojo, "DOJO — LATIHAN", 11.5, color::GOLD);
        ui.add_space(6.0);

        if session.finished {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                sprites::paint_ui_icon(ui, UiIcon::Trophy, 16.0, color::GREEN);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!(
                            "Selesai! Benar {}/{} · XP Dojo diperoleh: +{} XP",
                            session.correct_count,
                            session.questions.len(),
                            session.xp_earned
                        ),
                        20.5,
                        color::GREEN,
                    ))
                    .wrap(),
                );
            });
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
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "Soal {}/{} · Topik: {} (bobot {})",
                    session.index + 1,
                    total,
                    dq.question.spell_name,
                    dq.weight
                ),
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
        ui.add(egui::Label::new(theme::vt_text(&dq.question.question, 20.5, color::CREAM)).wrap());
        ui.add_space(8.0);

        let selected_before = session.selected;
        for (i, opt) in dq.question.shuffled_options.iter().enumerate() {
            let letter = (b'A' + i as u8) as char;
            let chosen = selected_before == Some(i);
            let (bg, fg, border, badge_bg, badge_fg, state_icon) = if selected_before.is_some() {
                if opt.is_correct {
                    (
                        color::GREEN_DARK,
                        color::CREAM,
                        color::GREEN,
                        color::GREEN_BOX_BG,
                        color::GREEN,
                        Some(UiIcon::Check),
                    )
                } else if chosen {
                    (
                        color::RED_DARK,
                        color::CREAM,
                        color::RED,
                        color::RED_BOX_BG,
                        FEEDBACK_RED_FG,
                        Some(UiIcon::Cross),
                    )
                } else {
                    (
                        color::DUNGEON,
                        color::MUTED,
                        color::BORDER_LIGHT,
                        color::PANEL_DARK,
                        color::MUTED,
                        None,
                    )
                }
            } else {
                (
                    color::DUNGEON,
                    color::CREAM,
                    color::CREAM,
                    color::PANEL_DARK,
                    color::GOLD,
                    None,
                )
            };

            let resp = render_dojo_option(
                ui, letter, state_icon, &opt.text, bg, fg, border, badge_bg, badge_fg,
            );
            if resp.clicked() && selected_before.is_none() {
                session.selected = Some(i);
                ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 2u8));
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
            ui.add_space(6.0);
        }

        if let Some(i) = session.selected {
            let opt = &dq.question.shuffled_options[i];
            ui.add_space(4.0);
            let (fb_bg, fb_border) = if opt.is_correct {
                (color::GREEN_BOX_BG, color::GREEN)
            } else {
                (color::RED_BOX_BG, color::RED)
            };
            egui::Frame::default()
                .fill(fb_bg)
                .stroke(Stroke::new(1.5, fb_border))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    if opt.is_correct {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            sprites::paint_ui_icon(ui, UiIcon::Check, 15.0, color::GREEN);
                            ui.add(
                                egui::Label::new(theme::vt_text("Benar!", 20.0, color::GREEN))
                                    .wrap(),
                            );
                        });
                    } else {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            sprites::paint_ui_icon(ui, UiIcon::Cross, 15.0, FEEDBACK_RED_FG);
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    "Salah — jawaban benar ditandai hijau.",
                                    19.5,
                                    FEEDBACK_RED_FG,
                                ))
                                .wrap(),
                            );
                        });
                    }
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &dq.question.explanation,
                            18.5,
                            color::CREAM,
                        ))
                        .wrap(),
                    );
                });

            ui.add_space(8.0);
            let last = session.index + 1 >= total;
            let (icon, label) = if last {
                (UiIcon::Trophy, "Lihat Hasil")
            } else {
                (UiIcon::Play, "Soal Berikutnya")
            };
            let next_resp = theme::pixel_icon_button_full_width(
                ui,
                icon,
                label,
                color::GREEN_DARK,
                color::CREAM,
            );
            let pending_scroll = ui
                .ctx()
                .data(|d| d.get_temp::<u8>(scroll_id))
                .unwrap_or(0);
            if pending_scroll > 0 {
                next_resp.scroll_to_me(Some(Align::BOTTOM));
                let next_count = pending_scroll - 1;
                ui.ctx().data_mut(|d| d.insert_temp(scroll_id, next_count));
                if next_count > 0 {
                    ui.ctx().request_repaint();
                }
            }
            if next_resp.clicked() {
                ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 0u8));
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
            ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 0u8));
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
