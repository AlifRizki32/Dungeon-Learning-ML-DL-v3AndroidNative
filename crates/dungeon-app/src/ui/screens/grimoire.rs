//! Grimoire & Dojo (`GrimoirePage.tsx` v2.1.0).
//!
//! Kartu 34 mantra (`s1..s34`: 28 inti Lantai 1–5 + 6 Ekspansi Lantai 7 DLC)
//! via `get_all_spells()`, scroll + seluruh chunk pelajaran per lantai
//! (termasuk 18 chunk DLC Lantai 7), skor kuis terbaik per topik, dan Dojo:
//! latihan soal berbobot riwayat dari seluruh topik inti & DLC yang sudah
//! dikalahkan (`build_dojo_question_set`).

use std::collections::{BTreeMap, BTreeSet};

use dungeon_core::{
    formulas::is_floor_unlocked_with_dlc,
    lesson_engine::{get_lesson_chunks_for_topic_number, is_chunk_complete, LessonChunkProgress},
    pedagogy::{detect_symbols_in_texts, filter_symbols},
    reducer::Action,
    spellbook::{
        build_dojo_question_set, get_all_spells, get_topic_content, spell_visual, DojoQuestion,
        EnrichedSpell, DOJO_CORRECT_XP, DOJO_DAILY_XP_CAP, SPELLBOOK_FLOORS,
    },
    state::{DojoDailyXp, LearningMode},
};
use dungeon_data::{
    lessons::LessonChunk,
    pedagogy::{all_symbols, topic_pedagogy, SymbolCategory},
};
use egui::{Align, Align2, Color32, FontFamily, FontId, Layout, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    app::{App, Dialog},
    audio::SfxKind,
    ui::{
        motion::{self, BurstKind, EdgeFlashKind},
        sprites::{self, UiIcon},
        symbol_decoder,
        theme::{self, color, PixelBox, ReadingFont},
    },
};

#[inline]
fn current_motion_time(ctx: &egui::Context, f: motion::FrameMotionCtx) -> f64 {
    if f.now > 0.0 {
        f.now
    } else {
        ctx.input(|i| i.time)
    }
}

/// Merah koral kontras tinggi di atas latar merah gelap `#291324`.
const FEEDBACK_RED_FG: Color32 = Color32::from_rgb(255, 110, 120);

/// Cyan hangat lembut kontras tinggi di atas latar `#0d0a1a` untuk terjemahan 1:1 rumus mode Pemula.
const FORMULA_TRANSLATION_CYAN: Color32 = Color32::from_rgb(0x8a, 0xd8, 0xe8);

/// Susunan tab lantai Grimoire: 2 baris × 3 kolom seimbang (`L1–L5` inti + `L7 DLC`).
/// Setiap chip ≥ 95 dp × 48 dp di layar 320–360 dp (nol overflow).
pub(crate) const GRIMOIRE_TAB_ROWS: [[u32; 3]; 2] = [[1, 2, 3], [4, 5, 7]];

/// Ringkasan jumlah mantra yang terbuka (inti L1–L5 terpisah dari Ekspansi L7 DLC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SpellUnlockCounts {
    pub core_unlocked: usize,
    pub core_total: usize,
    pub dlc_unlocked: usize,
    pub dlc_total: usize,
}

impl SpellUnlockCounts {
    #[inline]
    pub(crate) fn total_unlocked(self) -> usize {
        self.core_unlocked + self.dlc_unlocked
    }

    #[inline]
    pub(crate) fn total_spells(self) -> usize {
        self.core_total + self.dlc_total
    }
}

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
    pub show_symbols: bool,
    pub symbol_query: String,
    pub symbol_category: Option<SymbolCategory>,
    pub active_spell_symbol: Option<String>,
    /// ID mantra pemilik kartu detail simbol aktif agar simbol bersama tidak
    /// menggandakan kartu detail di beberapa kartu mantra sekaligus.
    active_spell_card_id: Option<String>,
}

impl GrimoireUi {
    pub(crate) fn floor_tab(&self) -> u32 {
        if SPELLBOOK_FLOORS.contains(&self.floor_tab) {
            self.floor_tab
        } else {
            1
        }
    }
}

/// Hitung mantra terbuka untuk inti (L1–L5) dan Ekspansi GenAI (L7 DLC) dari seluruh 34 mantra.
pub(crate) fn count_unlocked_spells(
    all_spells: &[EnrichedSpell],
    unlocked_ids: &[String],
) -> SpellUnlockCounts {
    let unlocked_set: BTreeSet<&str> = unlocked_ids.iter().map(String::as_str).collect();
    let mut counts = SpellUnlockCounts {
        core_unlocked: 0,
        core_total: 0,
        dlc_unlocked: 0,
        dlc_total: 0,
    };
    for spell in all_spells {
        let is_unlocked = unlocked_set.contains(spell.id.as_str());
        if spell.floor_id == 7 {
            counts.dlc_total += 1;
            if is_unlocked {
                counts.dlc_unlocked += 1;
            }
        } else {
            counts.core_total += 1;
            if is_unlocked {
                counts.core_unlocked += 1;
            }
        }
    }
    counts
}

/// Hitung `(terbuka, total)` mantra pada satu tab lantai (`1..=5` atau `7`).
pub(crate) fn count_floor_spells(
    all_spells: &[EnrichedSpell],
    unlocked_ids: &[String],
    floor_id: u32,
) -> (usize, usize) {
    let unlocked_set: BTreeSet<&str> = unlocked_ids.iter().map(String::as_str).collect();
    let mut unlocked = 0usize;
    let mut total = 0usize;
    for spell in all_spells {
        if spell.floor_id == floor_id {
            total += 1;
            if unlocked_set.contains(spell.id.as_str()) {
                unlocked += 1;
            }
        }
    }
    (unlocked, total)
}

/// Saring daftar mantra milik tab lantai aktif dari katalog penuh 34 mantra.
pub(crate) fn spells_for_tab(all_spells: &[EnrichedSpell], floor_tab: u32) -> Vec<&EnrichedSpell> {
    let valid_tab = if SPELLBOOK_FLOORS.contains(&floor_tab) {
        floor_tab
    } else {
        1
    };
    all_spells
        .iter()
        .filter(|spell| spell.floor_id == valid_tab)
        .collect()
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

/// Bilah 2-mode Grimoire (`Mantra (34)` vs `Kamus Simbol (52)`) seimbang 2 kolom,
/// tinggi seragam `>= 48 dp`, dan nol overflow di layar potret `320–360 dp`.
fn render_grimoire_mode_bar(
    ui: &mut Ui,
    show_symbols: bool,
    spell_count: usize,
    symbol_count: usize,
) -> Option<bool> {
    const GAP: f32 = 6.0;
    const PAD_X: f32 = 8.0;
    const PAD_Y: f32 = 8.0;
    const ICON_SZ: f32 = 14.0;
    const ICON_GAP: f32 = 6.0;

    let avail_w = ui.available_width().max(theme::TOUCH_MIN * 2.0 + GAP);
    let col_w = ((avail_w - GAP) * 0.5).floor().max(theme::TOUCH_MIN);
    let max_text_w = (col_w - PAD_X * 2.0 - ICON_SZ - ICON_GAP).max(40.0);
    let font = active_chip_font(13.5, 17.5);

    let items = [
        (false, UiIcon::Book, format!("Mantra ({spell_count})"), color::GREEN),
        (
            true,
            UiIcon::Lens,
            format!("Kamus Simbol ({symbol_count})"),
            color::CYAN,
        ),
    ];

    let galleys: Vec<_> = items
        .iter()
        .map(|(is_sym, _, label, _)| {
            let active = *is_sym == show_symbols;
            let fg = if active { color::ABYSS } else { color::CREAM };
            ui.painter()
                .layout(label.clone(), font.clone(), fg, max_text_w)
        })
        .collect();

    let max_text_h = galleys
        .iter()
        .map(|g| g.size().y)
        .fold(ICON_SZ, f32::max);
    let btn_h = (PAD_Y * 2.0 + max_text_h).max(theme::TOUCH_MIN);

    let mut next_mode: Option<bool> = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        for (idx, ((is_sym, icon, _, active_bg), galley)) in
            items.into_iter().zip(galleys).enumerate()
        {
            let active = is_sym == show_symbols;
            let (bg, fg, border) = if active {
                (active_bg, color::ABYSS, color::CREAM)
            } else {
                (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
            };

            let clicked = ui
                .push_id(("grimoire_mode_tab", idx), |ui| {
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(col_w, btn_h), egui::Sense::click());
                    if ui.is_rect_visible(rect) {
                        let painter = ui.painter().with_clip_rect(rect);
                        let fill = if resp.is_pointer_button_down_on() || (resp.hovered() && !active)
                        {
                            color::PANEL_INNER
                        } else {
                            bg
                        };
                        let stroke = if resp.hovered() || resp.has_focus() {
                            if active {
                                color::CREAM
                            } else {
                                color::GOLD
                            }
                        } else {
                            border
                        };
                        painter.rect_filled(rect, 0.0, fill);
                        painter.rect_stroke(
                            rect,
                            0.0,
                            Stroke::new(2.0, stroke),
                            StrokeKind::Inside,
                        );

                        let content_w = ICON_SZ + ICON_GAP + galley.size().x;
                        let start_x =
                            (rect.center().x - content_w * 0.5).max(rect.left() + PAD_X);
                        let icon_rect = Rect::from_center_size(
                            Pos2::new(start_x + ICON_SZ * 0.5, rect.center().y),
                            Vec2::splat(ICON_SZ),
                        );
                        sprites::draw_ui_icon(&painter, icon_rect, icon, fg);
                        let text_pos = Pos2::new(
                            icon_rect.right() + ICON_GAP,
                            rect.center().y - galley.size().y * 0.5,
                        );
                        painter.galley(text_pos, galley, fg);
                    }
                    resp.clicked()
                })
                .inner;

            if clicked && !active {
                next_mode = Some(is_sym);
            }
        }
    });

    next_mode
}

/// Chip filter kategori terbungkus (`>= 48 dp` tinggi) yang mengukur lebarnya
/// terhadap lebar baris penuh `row_max_w` agar membungkus rapi di `320–360 dp`.
fn render_wrapped_filter_chip(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    active: bool,
    row_max_w: f32,
) -> egui::Response {
    const PAD_X: f32 = 10.0;
    const PAD_Y: f32 = 8.0;

    let (bg, fg, border) = if active {
        (color::CYAN, color::ABYSS, color::CREAM)
    } else {
        (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
    };
    let max_chip_w = row_max_w.max(theme::TOUCH_MIN);
    let max_text_w = (max_chip_w - PAD_X * 2.0).max(32.0);
    let galley = ui.painter().layout(
        theme::sanitize_display_text(label).into_owned(),
        active_chip_font(13.5, 17.5),
        fg,
        max_text_w,
    );
    let desired_w = (PAD_X * 2.0 + galley.size().x)
        .max(theme::TOUCH_MIN)
        .min(max_chip_w);
    let desired_h = (PAD_Y * 2.0 + galley.size().y).max(theme::TOUCH_MIN);

    let (_, rect) = ui.allocate_space(Vec2::new(desired_w, desired_h));
    let chip_id = ui.scope_id().with(id_salt);
    let resp = ui.interact(rect, chip_id, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let fill = if resp.hovered() && !active {
            color::PANEL_INNER
        } else {
            bg
        };
        let stroke = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            border
        };
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(rect, 0.0, Stroke::new(2.0, stroke), StrokeKind::Inside);
        let text_pos = Pos2::new(
            (rect.center().x - galley.size().x * 0.5).max(rect.left() + PAD_X),
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);
    }

    resp
}

/// Tab interaktif **Kamus Simbol & Notasi (52)** di dalam Grimoire: pencarian offline,
/// filter kategori terbungkus, penghitung kecocokan, dan kartu detail lengkap dengan
/// tombol lompat langsung ke scroll topik terkait.
fn show_symbol_dictionary(app: &mut App, ui: &mut Ui) {
    let total_symbols = all_symbols().len();
    let header_title = format!("KAMUS SIMBOL & NOTASI ({total_symbols})");
    sprites::icon_pixel_label(ui, UiIcon::Lens, &header_title, 11.0, color::CYAN);
    ui.add_space(6.0);

    // Bilah pencarian tunggal + tombol hapus `X` (muncul saat kueri tidak kosong).
    let avail_w = ui.available_width().max(theme::TOUCH_MIN);
    let has_query = !app.grimoire.symbol_query.is_empty();
    let clear_gap = 6.0_f32;
    let edit_w = if has_query {
        (avail_w - theme::TOUCH_MIN - clear_gap).max(theme::TOUCH_MIN)
    } else {
        avail_w
    };
    let search_font = match theme::current_reading_font() {
        ReadingFont::Comfortable => {
            FontId::new(12.0, FontFamily::Name(theme::FONT_READABLE.into()))
        }
        ReadingFont::Retro => FontId::new(16.0, FontFamily::Name(theme::FONT_VT.into())),
    };

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = clear_gap;
        ui.add(
            egui::TextEdit::singleline(&mut app.grimoire.symbol_query)
                .id_salt("grimoire_symbol_search")
                .font(search_font)
                .desired_width(edit_w)
                .min_size(Vec2::new(edit_w, theme::TOUCH_MIN))
                .align(Align2::LEFT_CENTER)
                .hint_text("Cari simbol/kata: gradien, sigma, softmax..."),
        );
        if has_query
            && ui
                .push_id("grimoire_symbol_clear", |ui| {
                    theme::pixel_icon_only_button(
                        ui,
                        UiIcon::Cross,
                        "Hapus kata kunci",
                        color::RED_DARK,
                        color::CREAM,
                    )
                })
                .inner
                .clicked()
        {
            app.grimoire.symbol_query.clear();
            app.play_sfx(SfxKind::Click);
        }
    });
    ui.add_space(6.0);

    // Chip filter kategori terbungkus: `Semua` + 4 kategori `SymbolCategory::ALL`.
    let row_max_w = ui.available_width().max(theme::TOUCH_MIN);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        if render_wrapped_filter_chip(
            ui,
            ("sym_cat_chip", 0u8),
            "Semua",
            app.grimoire.symbol_category.is_none(),
            row_max_w,
        )
        .clicked()
            && app.grimoire.symbol_category.is_some()
        {
            app.grimoire.symbol_category = None;
            app.play_sfx(SfxKind::Click);
        }
        for (idx, cat) in SymbolCategory::ALL.into_iter().enumerate() {
            let active = app.grimoire.symbol_category == Some(cat);
            if render_wrapped_filter_chip(
                ui,
                ("sym_cat_chip", (idx + 1) as u8),
                cat.label_id(),
                active,
                row_max_w,
            )
            .clicked()
                && !active
            {
                app.grimoire.symbol_category = Some(cat);
                app.play_sfx(SfxKind::Click);
            }
        }
    });
    ui.add_space(6.0);

    let filtered = filter_symbols(&app.grimoire.symbol_query, app.grimoire.symbol_category);
    ui.add(
        egui::Label::new(theme::vt_text(
            &format!("Menampilkan {} / {} simbol", filtered.len(), total_symbols),
            18.0,
            color::CYAN,
        ))
        .wrap(),
    );
    ui.add_space(6.0);

    if filtered.is_empty() {
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Tidak ada simbol yang cocok dengan kata kunci atau kategori ini.",
                    18.5,
                    color::MUTED,
                ))
                .wrap(),
            );
            ui.add_space(6.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Refresh,
                "Reset Pencarian & Filter",
                color::DUNGEON,
                color::CYAN,
            )
            .clicked()
            {
                app.grimoire.symbol_query.clear();
                app.grimoire.symbol_category = None;
                app.play_sfx(SfxKind::Click);
            }
        });
        return;
    }

    let mut jump_topic: Option<u32> = None;
    for sym in &filtered {
        let clicked = ui
            .push_id(("grimoire_kamus_sym", sym.id.as_str()), |ui| {
                symbol_decoder::show_symbol_detail_card(ui, sym, true)
            })
            .inner;
        if let Some(tid) = clicked {
            jump_topic = Some(tid);
        }
        ui.add_space(8.0);
    }
    if let Some(tid) = jump_topic {
        app.open_scroll_for_topic_num(tid);
    }
}

pub fn show_grimoire(app: &mut App, ui: &mut Ui) {
    let f = motion::frame_ctx(ui.ctx());
    let all_spells = get_all_spells();
    let counts = count_unlocked_spells(&all_spells, &app.state.spells_unlocked);

    sprites::icon_pixel_label(ui, UiIcon::Book, "GRIMOIRE & DOJO", 15.0, color::GREEN);
    ui.add(
        egui::Label::new(theme::vt_text(
            "34 mantra (28 inti + 6 DLC GenAI), 52 kamus simbol, scroll, chunk pelajaran, dan Dojo.",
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
            show_dojo(app, ui, &mut session, &mut close, f);
            if !close {
                app.grimoire.dojo = Some(session);
            }
        }
        dojo_open = app.grimoire.dojo.is_some();
    }

    if !dojo_open {
        if let Some(next_show_symbols) = render_grimoire_mode_bar(
            ui,
            app.grimoire.show_symbols,
            all_spells.len(),
            all_symbols().len(),
        ) {
            app.play_sfx(SfxKind::Click);
            app.grimoire.show_symbols = next_show_symbols;
            app.grimoire.active_spell_symbol = None;
            app.grimoire.active_spell_card_id = None;
        }
        ui.add_space(8.0);

        if app.grimoire.show_symbols {
            show_symbol_dictionary(app, ui);
            return;
        }

        // Ringkasan koleksi 34 mantra (28 Inti L1–L5 + 6 DLC L7 GenAI).
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            ui.set_min_width(ui.available_width());
            sprites::icon_pixel_label(ui, UiIcon::Book, "KOLEKSI MANTRA", 10.5, color::GOLD);
            ui.add_space(6.0);
            let frac = counts.total_unlocked() as f32 / counts.total_spells().max(1) as f32;
            theme::colored_bar_with_id(
                ui,
                "grimoire_spell_collection",
                frac,
                color::GREEN,
                &format!("{}/{} Mantra", counts.total_unlocked(), counts.total_spells()),
            );
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!(
                        "{}/{} Inti (L1–L5) + {}/{} DLC (L7 GenAI)",
                        counts.core_unlocked,
                        counts.core_total,
                        counts.dlc_unlocked,
                        counts.dlc_total
                    ),
                    18.5,
                    color::CREAM,
                ))
                .wrap(),
            );
        });
        ui.add_space(8.0);

        let daily_xp =
            effective_dojo_daily_xp(&app.state.dojo_daily_xp, app.cached_today_key());
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.set_min_width(ui.available_width());
            sprites::icon_pixel_label(ui, UiIcon::Dojo, "DOJO", 11.5, color::GOLD);
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!(
                        "Latihan soal dari topik inti & DLC yang sudah dikalahkan (+{DOJO_CORRECT_XP} XP/benar). XP Dojo hari ini: {daily_xp}/{DOJO_DAILY_XP_CAP} XP (batas harian {DOJO_DAILY_XP_CAP} XP)."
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
                    app.motion.reset_combo();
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

    // Tab lantai (L1–L5 inti + L7 DLC) dalam grid 2 baris × 3 kolom seimbang,
    // setiap chip ≥ 95 dp × 48 dp di layar 320–360 dp (tidak pernah meluber).
    let active_tab = app.grimoire.floor_tab();
    let mut picked_tab: Option<u32> = None;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (row_idx, row) in GRIMOIRE_TAB_ROWS.iter().enumerate() {
            if row_idx > 0 {
                ui.add_space(6.0);
            }
            ui.columns(3, |cols| {
                for (col, &floor_id) in cols.iter_mut().zip(row.iter()) {
                    let active = active_tab == floor_id;
                    let is_dlc = floor_id == 7;
                    let (floor_unlocked, floor_total) =
                        count_floor_spells(&all_spells, &app.state.spells_unlocked, floor_id);
                    let (bg, fg, sub_fg, border) = if is_dlc {
                        if active {
                            (
                                color::PURPLE_LIGHT,
                                color::ABYSS,
                                color::ABYSS,
                                color::CREAM,
                            )
                        } else {
                            (
                                color::PURPLE_BOX_BG,
                                color::PURPLE_LIGHT,
                                color::MUTED,
                                color::PURPLE,
                            )
                        }
                    } else if active {
                        (color::GREEN, color::ABYSS, color::ABYSS, color::CREAM)
                    } else {
                        (
                            color::DUNGEON,
                            color::CREAM,
                            color::MUTED,
                            color::BORDER_LIGHT,
                        )
                    };
                    let w = col.available_width().max(theme::TOUCH_MIN);
                    let (rect, resp) = col
                        .allocate_exact_size(Vec2::new(w, theme::TOUCH_MIN), egui::Sense::click());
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
                        let top_label = if is_dlc {
                            "L7 DLC".to_string()
                        } else {
                            format!("L{floor_id}")
                        };
                        let top_size = if is_dlc { 8.5 } else { 9.5 };
                        painter.text(
                            Pos2::new(rect.center().x, rect.top() + 15.0),
                            Align2::CENTER_CENTER,
                            top_label,
                            chip_pixel_font(top_size),
                            fg,
                        );
                        painter.text(
                            Pos2::new(rect.center().x, rect.bottom() - 12.0),
                            Align2::CENTER_CENTER,
                            format!("{floor_unlocked}/{floor_total}"),
                            active_chip_font(11.5, 14.5),
                            sub_fg,
                        );
                    }
                    if resp.clicked() {
                        picked_tab = Some(floor_id);
                    }
                }
            });
        }
    });
    if let Some(tab) = picked_tab {
        app.play_sfx(SfxKind::Click);
        app.grimoire.floor_tab = tab;
        app.grimoire.active_spell_symbol = None;
        app.grimoire.active_spell_card_id = None;
    }
    ui.add_space(8.0);

    let floor_id = app.grimoire.floor_tab();
    let Some(floor) = dungeon_data::roadmap::floor(floor_id) else {
        return;
    };
    let theme_color = sprites::parse_hex(&floor.theme_color);
    let tab_spells = spells_for_tab(&all_spells, floor_id);
    let (floor_unlocked, floor_total) =
        count_floor_spells(&all_spells, &app.state.spells_unlocked, floor_id);

    if floor_id == 7 {
        let dlc_wing_open = is_floor_unlocked_with_dlc(
            7,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview,
        );
        let dlc_chunks_total: usize = tab_spells
            .iter()
            .map(|s| get_lesson_chunks_for_topic_number(s.topic_id).len())
            .sum();
        let dlc_chunks_done: usize = tab_spells
            .iter()
            .flat_map(|s| get_lesson_chunks_for_topic_number(s.topic_id))
            .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
            .count();
        let dlc_banner_scope = ui.scope(|ui| {
            theme::pixel_box(ui, PixelBox::Purple, |ui| {
                ui.set_min_width(ui.available_width());
                sprites::icon_pixel_label(
                    ui,
                    UiIcon::Dlc,
                    "LANTAI 7 · SAYAP GENAI & AGEN (DLC)",
                    9.5,
                    color::PURPLE_LIGHT,
                );
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!(
                            "{} · {floor_unlocked}/{floor_total} mantra · {dlc_chunks_done}/{dlc_chunks_total} chunk selesai.",
                            floor.subtitle
                        ),
                        18.0,
                        color::CREAM,
                    ))
                    .wrap(),
                );
                if !dlc_wing_open {
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Ekspansi opsional — kalahkan Boss Lantai 3 atau aktifkan Pratinjau DLC di Pengaturan.",
                            17.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                }
            });
        });
        let outer = dlc_banner_scope.response.rect;
        let banner_rect = Rect::from_min_max(
            outer.min,
            Pos2::new(
                (outer.max.x - 3.0).max(outer.min.x),
                (outer.max.y - 4.0).max(outer.min.y),
            ),
        );
        if ui.is_rect_visible(banner_rect) {
            motion::paint_arcane_motes(
                ui.painter(),
                banner_rect.shrink(4.0),
                color::PURPLE_LIGHT,
                f,
            );
        }
        ui.add_space(8.0);
    } else {
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "{} · {floor_unlocked}/{floor_total} mantra terbuka",
                    floor.short_title
                ),
                18.5,
                theme_color,
            ))
            .wrap(),
        );
        ui.add_space(6.0);
    }

    let mut jump_topic: Option<u32> = None;
    let mut detail_shown_this_frame = false;

    for spell in tab_spells {
        let topic_name = dungeon_data::roadmap::topic_by_number(spell.topic_id)
            .map(|t| t.name.as_str())
            .unwrap_or("Topik");
        let scroll_para_count = get_topic_content(&spell.roadmap_topic_id)
            .map(|tc| tc.topic.scroll.paragraphs.len())
            .unwrap_or(0);
        let rune_symbol = spell_visual(&spell.id).map(|v| v.rune_symbol);
        let unlocked = app.state.spells_unlocked.iter().any(|s| s == &spell.id);
        let done = app
            .state
            .completed_rooms
            .iter()
            .any(|r| r == &spell.roadmap_topic_id);
        let card_box = if !unlocked {
            PixelBox::Red
        } else if floor_id == 7 {
            PixelBox::Purple
        } else {
            PixelBox::Normal
        };
        let title_text = if floor_id == 7 {
            format!("No.{} [DLC] — {topic_name}", spell.topic_id)
        } else {
            format!("No.{} — {topic_name}", spell.topic_id)
        };

        theme::pixel_box(ui, card_box, |ui| {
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
                            &title_text,
                            10.0,
                            if done { color::GREEN } else { color::CREAM },
                        ))
                        .wrap(),
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("Mantra: {}", spell.name),
                            19.5,
                            color::GOLD,
                        ))
                        .wrap(),
                    );
                    if let Some(rune) = rune_symbol {
                        ui.add(
                            egui::Label::new(theme::mono_text(
                                &format!("Rune: {rune}"),
                                12.0,
                                if floor_id == 7 {
                                    color::PURPLE_LIGHT
                                } else {
                                    color::CYAN
                                },
                            ))
                            .wrap(),
                        );
                    }
                });
            });
            ui.add_space(6.0);

            if unlocked {
                let ped = topic_pedagogy(spell.topic_id);
                // Kotak rumus monospace gelap `#0d0a1a` dengan bingkai tajam.
                if !spell.formulas.is_empty() {
                    egui::Frame::default()
                        .fill(color::ABYSS)
                        .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| {
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.label(theme::pixel_text("RUMUS MANTRA", 8.5, color::CYAN));
                                ui.add_space(4.0);
                                for (idx, formula) in spell.formulas.iter().enumerate() {
                                    ui.add(
                                        egui::Label::new(theme::mono_text(
                                            &format!("• {formula}"),
                                            13.0,
                                            color::CREAM,
                                        ))
                                        .wrap(),
                                    );
                                    if app.state.learning_mode == LearningMode::Beginner {
                                        if let Some(translation) =
                                            ped.and_then(|p| p.formula_translations.get(idx))
                                        {
                                            ui.add_space(2.0);
                                            ui.add(
                                                egui::Label::new(theme::vt_text(
                                                    &format!("-> {translation}"),
                                                    17.0,
                                                    FORMULA_TRANSLATION_CYAN,
                                                ))
                                                .wrap(),
                                            );
                                        }
                                    }
                                    if idx + 1 < spell.formulas.len() {
                                        ui.add_space(
                                            if app.state.learning_mode == LearningMode::Beginner {
                                                5.0
                                            } else {
                                                3.0
                                            },
                                        );
                                    }
                                }
                            });
                        });
                    ui.add_space(6.0);

                    if app.state.learning_mode == LearningMode::Expert {
                        if let Some(summary) = ped.and_then(|p| p.expert_summary.first()) {
                            egui::Frame::default()
                                .fill(color::GOLD_BOX_BG)
                                .stroke(Stroke::new(1.5, color::GOLD))
                                .inner_margin(egui::Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    sprites::icon_pixel_label(
                                        ui,
                                        UiIcon::Sparkle,
                                        "INTISARI EXPERT",
                                        8.0,
                                        color::GOLD,
                                    );
                                    ui.add_space(2.0);
                                    ui.add(
                                        egui::Label::new(theme::vt_text(summary, 17.5, color::GOLD))
                                            .wrap(),
                                    );
                                });
                            ui.add_space(6.0);
                        }
                    }

                    // Dekoder Simbol interaktif tepat di bawah kotak rumus.
                    // Hanya satu kartu mantra pemilik simbol aktif yang menampilkan kartu detail
                    // agar simbol bersama lintas mantra tidak pernah digandakan.
                    let formula_refs: Vec<&str> =
                        spell.formulas.iter().map(String::as_str).collect();
                    let sym_salt = format!("grim_sym_{}", spell.id);
                    let owned_by_this_card =
                        if let Some(owner_id) = app.grimoire.active_spell_card_id.as_deref() {
                            owner_id == spell.id
                        } else if let Some(active_id) = app.grimoire.active_spell_symbol.as_deref()
                        {
                            !detail_shown_this_frame
                                && detect_symbols_in_texts(formula_refs.iter().copied())
                                    .iter()
                                    .any(|sym| sym.id == active_id)
                        } else {
                            false
                        };
                    if owned_by_this_card {
                        detail_shown_this_frame = true;
                    }
                    let prev_local_active = if owned_by_this_card {
                        app.grimoire.active_spell_symbol.clone()
                    } else {
                        None
                    };
                    let mut local_active = prev_local_active.clone();
                    let sym_top = ui.cursor().top();
                    let sym_out = symbol_decoder::show_symbol_chip_bar(
                        ui,
                        &sym_salt,
                        &formula_refs,
                        &mut local_active,
                        app.state.learning_mode,
                        true,
                    );
                    if local_active != prev_local_active {
                        if let Some(new_sym) = local_active {
                            app.grimoire.active_spell_symbol = Some(new_sym);
                            app.grimoire.active_spell_card_id = Some(spell.id.clone());
                        } else if owned_by_this_card {
                            app.grimoire.active_spell_symbol = None;
                            app.grimoire.active_spell_card_id = None;
                        }
                    }
                    if sym_out.toggled_symbol {
                        app.play_sfx(SfxKind::Click);
                        ui.ctx().request_repaint();
                    }
                    if let Some(tid) = sym_out.clicked_topic_id {
                        jump_topic = Some(tid);
                    }
                    if ui.cursor().top() > sym_top {
                        ui.add_space(6.0);
                    }
                }

                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!("Scroll: {scroll_para_count} paragraf"),
                        18.5,
                        color::MUTED,
                    ))
                    .wrap(),
                );
                if let Some(best) = app.state.best_score_by_topic.get(&spell.roadmap_topic_id) {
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

                let chunks = get_lesson_chunks_for_topic_number(spell.topic_id);
                let completed_chunks = chunks
                    .iter()
                    .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
                    .count();
                let all_chunks_done = !chunks.is_empty() && completed_chunks == chunks.len();
                let next_idx = next_incomplete_chunk_index(&chunks, &app.state.lesson_progress);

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
                        topic_id: spell.roadmap_topic_id.clone(),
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
                let locked_msg = if floor_id == 7 {
                    "Mantra DLC terkunci — kalahkan monster ruangan Sayap GenAI ini untuk membuka."
                } else {
                    "Mantra terkunci — kalahkan monster ruangan ini untuk membuka."
                };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    sprites::paint_ui_icon(ui, UiIcon::Lock, 14.0, color::MUTED);
                    ui.add(egui::Label::new(theme::vt_text(locked_msg, 18.5, color::MUTED)).wrap());
                });
            }
        });
        ui.add_space(6.0);
    }

    if let Some(tid) = jump_topic {
        app.open_scroll_for_topic_num(tid);
    }
}

/// Panel Dojo: satu soal per langkah, pilihan jawaban rata kiri seragam ≥ 48 dp,
/// umpan balik otomatis tergulir ke tampilan (`scroll_to_me`), dan XP dicatat sekali.
fn show_dojo(
    app: &mut App,
    ui: &mut Ui,
    session: &mut DojoSession,
    close: &mut bool,
    f: motion::FrameMotionCtx,
) {
    let scroll_id = ui.make_persistent_id("dojo_scroll_to_feedback_frames");
    let now = current_motion_time(ui.ctx(), f);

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
                app.motion.reset_combo();
                *close = true;
            }
            return;
        }

        if app.motion.combo_count() >= 2 {
            motion::paint_combo_pill(
                ui,
                app.motion.combo_count(),
                app.motion.combo_pop_scale(now),
                f,
            );
            ui.add_space(4.0);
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
            let letter = (b'A' + (i as u8).min(25)) as char;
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
                    app.motion.trigger_burst(BurstKind::CorrectSpark, None);
                    app.motion.record_combo_hit(None);
                    app.motion.trigger_popup("TEPAT!", color::GREEN, None);
                } else {
                    app.play_sfx(SfxKind::PlayerHit);
                    app.motion.reset_combo();
                    app.motion
                        .trigger_shake(4.0, 0.22, Some(EdgeFlashKind::HitRed));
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

        if let Some(opt) = session
            .selected
            .and_then(|i| dq.question.shuffled_options.get(i))
        {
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
            app.motion.reset_combo();
            ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 0u8));
            *close = true;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_core::{
        lesson_engine::DAILY_QUEST_REWARD_XP,
        reducer::{ActionContext, Reducer},
        rng::ConstRng,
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
        // XP harian Dojo mentok di DOJO_DAILY_XP_CAP (20 XP) + Daily Micro-Quest Battle (+15 XP).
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
        assert_eq!(state.xp, DOJO_DAILY_XP_CAP + DAILY_QUEST_REWARD_XP);
        assert!(state.daily_quests.battle_done);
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

    #[test]
    fn all_34_spells_and_l7_dlc_tab_filter_cover_core_and_18_dlc_chunks() {
        let all_spells = get_all_spells();
        assert_eq!(all_spells.len(), 34);

        // Grid 2x3 mencakup tepat seluruh 6 lantai spellbook (L1..L5 + L7 DLC).
        let flat_tabs: Vec<u32> = GRIMOIRE_TAB_ROWS.iter().flatten().copied().collect();
        assert_eq!(flat_tabs, SPELLBOOK_FLOORS.to_vec());

        // Validasi GrimoireUi::floor_tab(): default 0 & invalid 6 -> 1; L1..L5 & L7 terjaga.
        let mut ui = GrimoireUi::default();
        assert_eq!(ui.floor_tab(), 1);
        ui.floor_tab = 6;
        assert_eq!(ui.floor_tab(), 1);
        for f in SPELLBOOK_FLOORS {
            ui.floor_tab = f;
            assert_eq!(ui.floor_tab(), f);
        }

        // Filter tab inti (L1..L5) = 28 mantra, tab L7 DLC = 6 mantra (s29..s34, topik 29..=34).
        let core_count: usize = (1..=5u32).map(|f| spells_for_tab(&all_spells, f).len()).sum();
        assert_eq!(core_count, 28);

        let l7_spells = spells_for_tab(&all_spells, 7);
        assert_eq!(l7_spells.len(), 6);
        let l7_ids: Vec<&str> = l7_spells.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(l7_ids, vec!["s29", "s30", "s31", "s32", "s33", "s34"]);

        // Semua 34 mantra punya metadata topik, konten scroll, visual rune, & chunk pelajaran;
        // Floor 7 DLC memiliki tepat 18 chunk (3 per topik).
        let mut dlc_chunks_total = 0usize;
        for spell in &all_spells {
            assert!(dungeon_data::roadmap::topic_by_number(spell.topic_id).is_some());
            assert!(get_topic_content(&spell.roadmap_topic_id).is_some());
            assert!(spell_visual(&spell.id).is_some());
            let chunks = get_lesson_chunks_for_topic_number(spell.topic_id);
            assert!(!chunks.is_empty(), "Topik {} wajib punya chunk", spell.topic_id);
            if spell.floor_id == 7 {
                assert_eq!(chunks.len(), 3);
                dlc_chunks_total += chunks.len();
            }
        }
        assert_eq!(dlc_chunks_total, 18);

        // Hitung koleksi terbuka: pisahkan inti (28) dan DLC (6), abaikan duplikat/ID asing.
        let unlocked = vec![
            "s1".to_string(),
            "s1".to_string(),
            "s12".to_string(),
            "s29".to_string(),
            "s34".to_string(),
            "s999".to_string(),
        ];
        let counts = count_unlocked_spells(&all_spells, &unlocked);
        assert_eq!(counts.core_unlocked, 2);
        assert_eq!(counts.core_total, 28);
        assert_eq!(counts.dlc_unlocked, 2);
        assert_eq!(counts.dlc_total, 6);
        assert_eq!(counts.total_unlocked(), 4);
        assert_eq!(counts.total_spells(), 34);
        assert_eq!(count_floor_spells(&all_spells, &unlocked, 7), (2, 6));
    }

    #[test]
    fn dojo_draws_questions_from_completed_core_and_dlc_rooms() {
        let completed_dlc_only = vec!["topic-29".to_string(), "topic-30".to_string()];
        let stats = BTreeMap::new();
        let qs = build_dojo_question_set(&completed_dlc_only, &stats, 10, &mut ConstRng(0.25));
        assert_eq!(qs.len(), 10);
        assert!(qs.iter().all(|dq| dq.question.floor_id == 7));

        let completed_mixed = vec!["topic-1".to_string(), "topic-29".to_string()];
        let mixed_qs = build_dojo_question_set(&completed_mixed, &stats, 10, &mut ConstRng(0.35));
        assert_eq!(mixed_qs.len(), 10);
        assert!(mixed_qs.iter().any(|dq| dq.question.floor_id == 1));
        assert!(mixed_qs.iter().any(|dq| dq.question.floor_id == 7));
    }

    #[test]
    fn headless_grimoire_dojo_combo_and_dlc_motes_render_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_grimoire_motion_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.state.completed_rooms = vec!["topic-1".to_string(), "topic-29".to_string()];
        app.state.spells_unlocked = vec!["s1".to_string(), "s29".to_string()];
        app.screen = crate::app::Screen::Grimoire;
        app.grimoire.floor_tab = 7;

        let qs = build_dojo_question_set(
            &app.state.completed_rooms,
            &app.state.question_stats,
            5,
            &mut ConstRng(0.25),
        );
        app.grimoire.dojo = Some(DojoSession {
            questions: qs,
            index: 0,
            selected: None,
            correct_count: 2,
            xp_earned: 4,
            finished: false,
        });
        app.motion.record_combo_hit(None);
        app.motion.record_combo_hit(None);
        app.motion.record_combo_hit(None);

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        for reduce_motion in [false, true] {
            app.state.reduce_motion = reduce_motion;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 640.0))),
                time: Some(1.5),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= 361.0,
                        "Grimoire text overflow (max_x={:.1}): '{}'",
                        r.max.x,
                        text.galley.text()
                    );
                }
            }
            out.textures_delta.clear();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn collect_grimoire_texts(
        shapes: &[egui::epaint::ClippedShape],
        max_w: f32,
        label: &str,
    ) -> Vec<(String, Rect)> {
        fn walk(
            shape: &egui::Shape,
            max_w: f32,
            label: &str,
            out: &mut Vec<(String, Rect)>,
        ) {
            match shape {
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, max_w, label, out);
                    }
                }
                egui::Shape::Text(text) => {
                    let s = text.galley.text();
                    if s.is_empty() {
                        return;
                    }
                    let r = text.visual_bounding_rect();
                    if r.width() > 0.5 {
                        assert!(
                            r.max.x <= max_w + 1.0 && r.min.x >= -1.0,
                            "[{label}] Grimoire text overflow (rect=[{:.1}..{:.1}], max_w={max_w}): '{s}'",
                            r.min.x,
                            r.max.x,
                        );
                    }
                    out.push((s.to_string(), r));
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in shapes {
            walk(&clipped.shape, max_w, label, &mut out);
        }
        out
    }

    fn click_grimoire_pos(
        ctx: &egui::Context,
        app: &mut App,
        size: Vec2,
        pos: Pos2,
        t_base: f64,
    ) -> egui::FullOutput {
        let press = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(t_base),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut out_down = ctx.run_ui(press, |ui| app.show(ui));
        out_down.textures_delta.clear();

        let release = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(t_base + 0.05),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let mut out_up = ctx.run_ui(release, |ui| app.show(ui));
        out_up.textures_delta.clear();
        out_up
    }

    #[test]
    fn grimoire_kamus_simbol_search_filter_and_topic_jump_render_cleanly_at_360x780() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_grimoire_kamus_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = crate::app::Screen::Grimoire;

        // Default GrimoireUi state: Mantra mode aktif, query kosong, kategori None.
        assert!(!app.grimoire.show_symbols);
        assert!(app.grimoire.symbol_query.is_empty());
        assert!(app.grimoire.symbol_category.is_none());
        assert!(app.grimoire.active_spell_symbol.is_none());

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let size_780 = Vec2::new(360.0, 780.0);

        // 1. Render mode Mantra -> klik tombol "Kamus Simbol (52)" untuk berpindah tab.
        let mut out0 = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_780)),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out0.textures_delta.clear();
        let texts0 = collect_grimoire_texts(&out0.shapes, 360.0, "grimoire_mantra_mode_bar");
        assert!(texts0.iter().any(|(t, _)| t.contains("Mantra (34)")));
        let kamus_btn_rect = texts0
            .iter()
            .find(|(t, _)| t.contains("Kamus Simbol (52)"))
            .map(|(_, r)| *r)
            .expect("mode bar must render Kamus Simbol (52)");

        let _ = click_grimoire_pos(&ctx, &mut app, size_780, kamus_btn_rect.center(), 1.2);
        assert!(app.grimoire.show_symbols, "clicking Kamus Simbol must toggle show_symbols");

        // 2. Render Kamus Simbol (52) penuh di 360x780 & 360x640 -> nol overflow!
        for (w, h, label) in [
            (360.0_f32, 780.0_f32, "kamus_all_360x780"),
            (360.0_f32, 640.0_f32, "kamus_all_360x640"),
            (320.0_f32, 640.0_f32, "kamus_all_320x640"),
        ] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                    time: Some(1.4),
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            out.textures_delta.clear();
            let texts = collect_grimoire_texts(&out.shapes, w, label);
            assert!(
                texts
                    .iter()
                    .any(|(t, _)| t.contains("KAMUS SIMBOL & NOTASI (52)")),
                "{label}: header missing"
            );
            assert!(
                texts
                    .iter()
                    .any(|(t, _)| t.contains("Menampilkan 52 / 52 simbol")),
                "{label}: full match count missing"
            );
            assert!(texts.iter().any(|(t, _)| t == "Semua"));
            for cat in SymbolCategory::ALL {
                assert!(
                    texts.iter().any(|(t, _)| t == cat.label_id()),
                    "{label}: category chip '{}' missing",
                    cat.label_id()
                );
            }
        }

        // 3. Filter kategori `Huruf Yunani` + pencarian `"softmax"` + lompat ke scroll topik!
        app.grimoire.symbol_category = Some(SymbolCategory::Greek);
        let greek_expected = filter_symbols("", Some(SymbolCategory::Greek)).len();
        let mut out_greek = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_780)),
                time: Some(1.6),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out_greek.textures_delta.clear();
        let greek_texts = collect_grimoire_texts(&out_greek.shapes, 360.0, "kamus_greek_360x780");
        assert!(greek_texts.iter().any(|(t, _)| {
            t.contains(&format!("Menampilkan {greek_expected} / 52 simbol"))
        }));

        app.grimoire.symbol_category = None;
        app.grimoire.symbol_query = "softmax".to_string();
        let softmax_matches = filter_symbols("softmax", None);
        assert!(!softmax_matches.is_empty());
        let target_tid = softmax_matches[0]
            .related_topic_ids
            .first()
            .copied()
            .expect("softmax symbol must have related topic id");
        let target_jump_label = format!("Pelajari T{target_tid}");

        let mut out_search = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 1200.0))),
                time: Some(1.8),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out_search.textures_delta.clear();
        let search_texts =
            collect_grimoire_texts(&out_search.shapes, 360.0, "kamus_search_softmax");
        assert!(search_texts.iter().any(|(t, _)| {
            t.contains(&format!("Menampilkan {} / 52 simbol", softmax_matches.len()))
        }));
        let jump_rect = search_texts
            .iter()
            .find(|(t, _)| t == &target_jump_label)
            .map(|(_, r)| *r)
            .expect("Kamus Simbol card must display Pelajari T* jump button");

        let _ = click_grimoire_pos(
            &ctx,
            &mut app,
            Vec2::new(360.0, 1200.0),
            jump_rect.center(),
            2.0,
        );
        assert_eq!(
            app.dialog,
            Some(Dialog::Scroll {
                topic_id: format!("topic-{target_tid}"),
            }),
            "clicking Pelajari T* inside Kamus Simbol must open topic scroll"
        );

        // 4. Kueri nihil -> tampilkan status kosong + tombol reset tanpa overflow.
        app.dialog = None;
        app.grimoire.symbol_query = "zzz_tidak_ada_simbol".to_string();
        let mut out_empty = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_780)),
                time: Some(2.2),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out_empty.textures_delta.clear();
        let empty_texts = collect_grimoire_texts(&out_empty.shapes, 360.0, "kamus_empty_360x780");
        assert!(empty_texts
            .iter()
            .any(|(t, _)| t.contains("Menampilkan 0 / 52 simbol")));
        assert!(empty_texts
            .iter()
            .any(|(t, _)| t.contains("Reset Pencarian & Filter")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn grimoire_spell_cards_adapt_to_learning_modes_and_never_duplicate_symbol_detail() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_grimoire_pedagogy_modes_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = crate::app::Screen::Grimoire;
        app.grimoire.floor_tab = 1;
        // Buka semua mantra Lantai 1 (s1..s6) sehingga beberapa kartu berbagi simbol yang sama.
        let all_spells = get_all_spells();
        let f1_spells = spells_for_tab(&all_spells, 1);
        app.state.spells_unlocked = f1_spells.iter().map(|s| s.id.clone()).collect();

        // Cari simbol yang muncul pada minimal 2 mantra Lantai 1 (atau minimal 1 bila unik).
        let mut sym_counts: BTreeMap<String, usize> = BTreeMap::new();
        for spell in &f1_spells {
            let refs: Vec<&str> = spell.formulas.iter().map(String::as_str).collect();
            for sym in detect_symbols_in_texts(refs) {
                *sym_counts.entry(sym.id.clone()).or_insert(0) += 1;
            }
        }
        let shared_sym = sym_counts
            .iter()
            .max_by_key(|(_, &c)| c)
            .map(|(id, _)| id.clone())
            .expect("Floor 1 spells must contain detectable symbols");

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let tall_360 = Vec2::new(360.0, 4200.0);

        // 1. Beginner: terjemahan 1:1 `-> ...` tampil & header Pemula Dekoder Simbol tampil.
        app.state.learning_mode = LearningMode::Beginner;
        app.grimoire.active_spell_symbol = Some(shared_sym.clone());
        let mut out_beg = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, tall_360)),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out_beg.textures_delta.clear();
        let beg_texts = collect_grimoire_texts(&out_beg.shapes, 360.0, "grimoire_spells_beginner");
        assert!(
            beg_texts.iter().any(|(t, _)| t.starts_with("-> ")),
            "Beginner mode must render 1:1 formula translations prefixed with '-> '"
        );
        let detail_count_beg = beg_texts
            .iter()
            .filter(|(t, _)| t == "ARTI SEDERHANA")
            .count();
        assert_eq!(
            detail_count_beg, 1,
            "shared active_spell_symbol must render detail card on exactly ONE spell card"
        );

        // 2. Standard: kartu detail tetap tunggal & header Standar muncul.
        app.state.learning_mode = LearningMode::Standard;
        let mut out_std = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, tall_360)),
                time: Some(1.2),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out_std.textures_delta.clear();
        let std_texts = collect_grimoire_texts(&out_std.shapes, 360.0, "grimoire_spells_standard");
        assert!(std_texts
            .iter()
            .any(|(t, _)| t.contains("DEKODER SIMBOL (KETUK ARTI)")));
        let detail_count_std = std_texts
            .iter()
            .filter(|(t, _)| t == "ARTI SEDERHANA")
            .count();
        assert_eq!(detail_count_std, 1);

        // 3. Expert: sorotan emas `INTISARI EXPERT` + chip lipat `Dekoder Simbol (` muncul.
        app.state.learning_mode = LearningMode::Expert;
        let mut out_exp = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, tall_360)),
                time: Some(1.4),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        out_exp.textures_delta.clear();
        let exp_texts = collect_grimoire_texts(&out_exp.shapes, 360.0, "grimoire_spells_expert");
        assert!(
            exp_texts.iter().any(|(t, _)| t.contains("INTISARI EXPERT")),
            "Expert mode must render compact gold INTISARI EXPERT highlight"
        );
        assert!(
            exp_texts.iter().any(|(t, _)| t.contains("Dekoder Simbol (")),
            "Expert mode must render collapsed Dekoder Simbol toggle chip"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
