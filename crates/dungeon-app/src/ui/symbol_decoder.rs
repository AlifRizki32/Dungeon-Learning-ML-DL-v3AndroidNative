//! Komponen UI reusable 16-bit piksel untuk **Dekoder Simbol** &
//! **Pemilih 3-Mode Belajar** (`LearningMode`: `Pemula` | `Standar` | `Ringkas`).
//!
//! Dirancang ketat untuk layar potret seluler `320–360 dp`:
//! - Target sentuh minimum `TOUCH_MIN = 48.0 dp` pada seluruh kontrol interaktif.
//! - Nol overflow/clipping horizontal (`horizontal_wrapped` terukur & grid 3-kolom
//!   berlebar eksplisit `(available_width - 8.0) / 3.0`).
//! - Isolasi `ui.push_id(...)` agar kilau klik (*click glint*) tidak pernah bocor
//!   ke tombol tetangga atau antar layar.
//! - Zero emoji mentah (`□`) dan zero `unwrap()`/`expect()` di kode produksi.

use std::hash::Hash;

use dungeon_core::{pedagogy::detect_symbols_in_texts, state::LearningMode};
use dungeon_data::pedagogy::SymbolEntry;
use egui::{
    text::LayoutJob, Align, Color32, FontFamily, FontId, Layout, Margin, Pos2, Rect, Stroke,
    StrokeKind, TextFormat, Ui, Vec2,
};

use crate::ui::{
    motion,
    sprites::{self, UiIcon},
    theme::{self, color, PixelBox, ReadingFont},
};

/// Durasi sapuan kilau klik 16-bit (sinkron dengan `theme::pixel_button`).
const GLINT_SECS: f64 = 0.16;
/// Jumlah maksimum simbol yang diringkas dalam kotak legenda cepat mode Pemula.
const BEGINNER_QUICK_LEGEND_LIMIT: usize = 4;

/// Keluaran interaksi dari [`show_symbol_chip_bar`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SymbolChipBarOutput {
    /// Diisi `Some(topic_id)` bila pengguna mengetuk tombol `"Pelajari T{id}"`
    /// di dalam kartu detail simbol (hanya tampil saat `allow_topic_jump == true`).
    pub clicked_topic_id: Option<u32>,
    /// Bernilai `true` bila pengguna mengetuk chip simbol (buka/tutup/ganti simbol)
    /// atau mengetuk tombol lipat Dekoder Simbol pada mode Expert.
    pub toggled_symbol: bool,
}

/// Teks keterangan singkat 1 baris untuk masing-masing [`LearningMode`].
pub fn learning_mode_short_hint(mode: LearningMode) -> &'static str {
    match mode {
        LearningMode::Beginner => {
            "Mode Pemula: bahasa sederhana dulu, analogi harian, legenda simbol terbuka & contoh pelan."
        }
        LearningMode::Standard => {
            "Mode Standar: alur seimbang v2.1 + chip Dekoder Simbol siap ketuk kapan saja."
        }
        LearningMode::Expert => {
            "Mode Ringkas Expert: intisari padat, nuansa produksi & lompat cepat langsung ke latihan."
        }
    }
}

/// Pemilih 3-kolom 16-bit (`Pemula` | `Standar` | `Ringkas`) dengan lebar kolom
/// setara `(ui.available_width() - 8.0) / 3.0`, tinggi `>= 48 dp`, dan isolasi ID
/// eksplisit `(id_salt, mode)` agar kilau klik tidak pernah bocor.
///
/// Mengembalikan `Some(next_mode)` jika pengguna mengetuk mode yang berbeda dari
/// `current`, atau `None` jika tidak ada perubahan.
pub fn show_learning_mode_bar(
    ui: &mut Ui,
    current: LearningMode,
    id_salt: &str,
) -> Option<LearningMode> {
    const COL_GAP: f32 = 4.0;

    let raw_avail = ui.available_width();
    let avail = if raw_avail.is_finite() && raw_avail > 0.0 {
        raw_avail
    } else {
        theme::CONTENT_MAX_WIDTH
    };
    let col_w = ((avail - 8.0) / 3.0)
        .floor()
        .max(theme::TOUCH_MIN)
        .min(avail.max(theme::TOUCH_MIN));

    let mut picked: Option<LearningMode> = None;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = COL_GAP;
        for mode in LearningMode::ALL {
            let active = mode == current;
            let (bg, fg, border) = if active {
                let active_bg = match mode {
                    LearningMode::Beginner => color::GREEN,
                    LearningMode::Standard => color::CYAN,
                    LearningMode::Expert => color::GOLD,
                };
                (active_bg, color::ABYSS, color::CREAM)
            } else {
                (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
            };

            let clicked = ui
                .push_id((id_salt, mode_id_key(mode)), |ui| {
                    render_segmented_mode_button(ui, mode.label_id(), col_w, bg, fg, border, active)
                        .clicked()
                })
                .inner;

            if clicked && !active {
                picked = Some(mode);
            }
        }
    });

    picked
}

/// Bilah Dekoder Simbol adaptif terhadap [`LearningMode`]:
/// - Bila tidak ada simbol terdeteksi pada `texts`, tidak menggambar apa pun dan
///   mengembalikan [`SymbolChipBarOutput::default`].
/// - `Expert`: chip lipat ringkas `"Dekoder Simbol ({n})"` (ikon `UiIcon::Lens`),
///   status buka/tutup disimpan di `ui.ctx().data` berkunci `(id_salt, "sym_open")`.
/// - `Standard`: header `"DEKODER SIMBOL (KETUK ARTI)"` + chip sentuh terbungkus
///   (`horizontal_wrapped`); mengetuk chip aktif menutupnya, mengetuk chip lain
///   membuka [`show_symbol_detail_card`] di bawahnya.
/// - `Beginner`: header `"DEKODER SIMBOL (KETUK UNTUK DETAIL)"` + kotak legenda
///   cepat 1-baris untuk hingga 4 simbol terdeteksi + chip sentuh terbungkus untuk
///   membuka kartu detail penuh.
/// - Saat `allow_topic_jump == false` (di `Battle`/`Boss`), tombol `"Pelajari T{id}"`
///   disembunyikan agar pemain tidak keluar dari pertarungan aktif.
pub fn show_symbol_chip_bar(
    ui: &mut Ui,
    id_salt: &str,
    texts: &[&str],
    active_symbol_id: &mut Option<String>,
    mode: LearningMode,
    allow_topic_jump: bool,
) -> SymbolChipBarOutput {
    let detected = detect_symbols_in_texts(texts.iter().copied());
    if detected.is_empty() {
        return SymbolChipBarOutput::default();
    }

    let mut output = SymbolChipBarOutput::default();

    match mode {
        LearningMode::Expert => {
            let open_id = egui::Id::unique((id_salt, "sym_open"));
            let mut is_open = ui
                .ctx()
                .data(|d| d.get_temp::<bool>(open_id))
                .unwrap_or(false);

            let toggle_label = format!("Dekoder Simbol ({})", detected.len());
            let toggle_clicked = ui
                .push_id((id_salt, "sym_expert_toggle"), |ui| {
                    theme::pixel_icon_chip(ui, UiIcon::Lens, &toggle_label, is_open).clicked()
                })
                .inner;

            if toggle_clicked {
                is_open = !is_open;
                ui.ctx().data_mut(|d| d.insert_temp(open_id, is_open));
                output.toggled_symbol = true;
            }

            if is_open {
                ui.add_space(6.0);
                if render_symbol_chips_wrapped(ui, id_salt, &detected, active_symbol_id) {
                    output.toggled_symbol = true;
                }
                if let Some(active_sym) = find_active_symbol(&detected, active_symbol_id.as_deref())
                {
                    ui.add_space(6.0);
                    output.clicked_topic_id = ui
                        .push_id((id_salt, "sym_detail", active_sym.id.as_str()), |ui| {
                            show_symbol_detail_card(ui, active_sym, allow_topic_jump)
                        })
                        .inner;
                }
            }
        }
        LearningMode::Standard => {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Lens,
                "DEKODER SIMBOL (KETUK ARTI)",
                9.0,
                color::CYAN,
            );
            ui.add_space(4.0);
            if render_symbol_chips_wrapped(ui, id_salt, &detected, active_symbol_id) {
                output.toggled_symbol = true;
            }
            if let Some(active_sym) = find_active_symbol(&detected, active_symbol_id.as_deref()) {
                ui.add_space(6.0);
                output.clicked_topic_id = ui
                    .push_id((id_salt, "sym_detail", active_sym.id.as_str()), |ui| {
                        show_symbol_detail_card(ui, active_sym, allow_topic_jump)
                    })
                    .inner;
            }
        }
        LearningMode::Beginner => {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Lens,
                "DEKODER SIMBOL (KETUK UNTUK DETAIL)",
                9.0,
                color::GREEN,
            );
            ui.add_space(4.0);
            render_beginner_quick_legend(ui, &detected);
            ui.add_space(6.0);
            if render_symbol_chips_wrapped(ui, id_salt, &detected, active_symbol_id) {
                output.toggled_symbol = true;
            }
            if let Some(active_sym) = find_active_symbol(&detected, active_symbol_id.as_deref()) {
                ui.add_space(6.0);
                output.clicked_topic_id = ui
                    .push_id((id_salt, "sym_detail", active_sym.id.as_str()), |ui| {
                        show_symbol_detail_card(ui, active_sym, allow_topic_jump)
                    })
                    .inner;
            }
        }
    }

    output
}

/// Kartu detail simbol bergaya `PixelBox::Cyan`:
/// - Baris atas: kotak lencana simbol besar (`color::GOLD` di dalam `color::ABYSS`) +
///   nama lengkap (`sym.name`) + tag kategori (`sym.category.label_id()`) +
///   `"Dibaca: {pronunciation}"` berwarna cyan.
/// - **Arti Sederhana**: `sym.plain_meaning` (`color::CREAM`).
/// - **Analogi**: `sym.analogy` (`color::GOLD`).
/// - **Contoh Mini**: `sym.mini_example` di dalam kotak gelap terbenam.
/// - Bila `allow_topic_jump && !sym.related_topic_ids.is_empty()`: baris terbungkus
///   tombol ringkas `"Pelajari T{id}"` (`>= 48 dp`) yang mengembalikan `Some(topic_id)`.
pub fn show_symbol_detail_card(
    ui: &mut Ui,
    sym: &SymbolEntry,
    allow_topic_jump: bool,
) -> Option<u32> {
    theme::pixel_box(ui, PixelBox::Cyan, |ui| {
        let inner_w = ui.available_width().max(120.0);

        // Baris atas: lencana simbol besar + (nama, kategori, pelafalan).
        let sym_clean = theme::sanitize_display_text(&sym.symbol);
        let sym_chars = sym_clean.chars().count();
        let badge_gap = 10.0_f32;
        let max_badge_w = (inner_w * 0.36).clamp(52.0, 104.0);
        let badge_font_size = if sym_chars <= 3 {
            22.0
        } else if sym_chars <= 7 {
            14.5
        } else {
            12.0
        };
        let badge_font = FontId::new(badge_font_size, FontFamily::Monospace);
        let badge_max_text_w = (max_badge_w - 14.0).max(34.0);
        let badge_galley = ui.painter().layout(
            sym_clean.into_owned(),
            badge_font,
            color::GOLD,
            badge_max_text_w,
        );
        let badge_w = (badge_galley.size().x + 16.0).clamp(52.0, max_badge_w);
        let badge_h = (badge_galley.size().y + 16.0).max(52.0);
        let right_w = (inner_w - badge_w - badge_gap).max(80.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = badge_gap;

            let (badge_rect, _) =
                ui.allocate_exact_size(Vec2::new(badge_w, badge_h), egui::Sense::hover());
            if ui.is_rect_visible(badge_rect) {
                let painter = ui.painter();
                painter.rect_filled(badge_rect, 0.0, color::ABYSS);
                painter.rect_stroke(
                    badge_rect,
                    0.0,
                    Stroke::new(2.0, color::GOLD),
                    StrokeKind::Inside,
                );
                let inner_bevel = badge_rect.shrink(2.0);
                if inner_bevel.width() >= 4.0 && inner_bevel.height() >= 4.0 {
                    painter.rect_filled(
                        Rect::from_min_max(
                            inner_bevel.left_top(),
                            Pos2::new(inner_bevel.right(), inner_bevel.top() + 1.5),
                        ),
                        0.0,
                        color::GOLD_DARK,
                    );
                }
                let text_pos = Pos2::new(
                    badge_rect.center().x - badge_galley.size().x * 0.5,
                    badge_rect.center().y - badge_galley.size().y * 0.5,
                );
                painter.galley(text_pos, badge_galley, color::GOLD);
            }

            ui.allocate_ui_with_layout(
                Vec2::new(right_w, 0.0),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_max_width(right_w);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

                    ui.add(egui::Label::new(theme::vt_text(&sym.name, 20.5, color::CREAM)).wrap());
                    ui.add_space(3.0);

                    egui::Frame::default()
                        .fill(color::PANEL_DARK)
                        .stroke(Stroke::new(1.0, color::BORDER_LIGHT))
                        .inner_margin(Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.set_max_width((right_w - 14.0).max(48.0));
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    sym.category.label_id(),
                                    15.0,
                                    color::MUTED,
                                ))
                                .wrap(),
                            );
                        });

                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("Dibaca: {}", sym.pronunciation),
                            16.5,
                            color::CYAN,
                        ))
                        .wrap(),
                    );
                },
            );
        });

        // Arti Sederhana
        ui.add_space(8.0);
        sprites::icon_pixel_label(ui, UiIcon::Book, "ARTI SEDERHANA", 8.5, color::CYAN);
        ui.add_space(2.0);
        ui.add(egui::Label::new(theme::vt_text(&sym.plain_meaning, 18.0, color::CREAM)).wrap());

        // Analogi
        ui.add_space(6.0);
        sprites::icon_pixel_label(ui, UiIcon::Sparkle, "ANALOGI", 8.5, color::GOLD);
        ui.add_space(2.0);
        ui.add(egui::Label::new(theme::vt_text(&sym.analogy, 18.0, color::GOLD)).wrap());

        // Contoh Mini (kotak inset gelap)
        ui.add_space(6.0);
        sprites::icon_pixel_label(ui, UiIcon::Scroll, "CONTOH MINI", 8.5, color::GREEN);
        ui.add_space(3.0);
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::Label::new(theme::mono_text(&sym.mini_example, 13.0, color::CREAM))
                        .wrap(),
                );
            });

        // Tombol lompat ke topik terkait (hanya bila allow_topic_jump == true)
        let mut clicked_topic: Option<u32> = None;
        if allow_topic_jump && !sym.related_topic_ids.is_empty() {
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(theme::pixel_text(
                    "PELAJARI TOPIK TERKAIT",
                    8.0,
                    color::MUTED,
                ))
                .wrap(),
            );
            ui.add_space(4.0);

            let row_max_w = ui.available_width().max(theme::TOUCH_MIN);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for &topic_id in &sym.related_topic_ids {
                    let label = format!("Pelajari T{topic_id}");
                    if render_wrapped_pixel_chip(
                        ui,
                        ("sym_topic_jump", sym.id.as_str(), topic_id),
                        Some(UiIcon::Scroll),
                        None,
                        &label,
                        color::PANEL_INNER,
                        color::CYAN,
                        color::CYAN,
                        row_max_w,
                    )
                    .clicked()
                    {
                        clicked_topic = Some(topic_id);
                    }
                }
            });
        }

        clicked_topic
    })
}

// =========================================================================
// Helper Internal (Tata Letak, Pemformatan, dan Gaya Piksel 16-bit)
// =========================================================================

#[inline]
fn mode_id_key(mode: LearningMode) -> u8 {
    match mode {
        LearningMode::Beginner => 0,
        LearningMode::Standard => 1,
        LearningMode::Expert => 2,
    }
}

#[inline]
fn find_active_symbol<'a>(
    detected: &[&'a SymbolEntry],
    active_id: Option<&str>,
) -> Option<&'a SymbolEntry> {
    let target = active_id?;
    detected.iter().copied().find(|sym| sym.id == target)
}

#[inline]
fn active_ui_font_id(comfortable_dp: f32, retro_pt: f32) -> FontId {
    match theme::current_reading_font() {
        ReadingFont::Comfortable => {
            FontId::new(comfortable_dp, FontFamily::Name(theme::FONT_READABLE.into()))
        }
        ReadingFont::Retro => FontId::new(retro_pt, FontFamily::Name(theme::FONT_VT.into())),
    }
}

#[inline]
fn current_motion_time(ctx: &egui::Context, f: motion::FrameMotionCtx) -> f64 {
    if f.now > 0.0 {
        f.now
    } else {
        ctx.input(|i| i.time)
    }
}

#[inline]
fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

#[inline]
fn brighten_fill(c: Color32, delta: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r().saturating_add(delta),
        c.g().saturating_add(delta),
        c.b().saturating_add(delta),
        c.a(),
    )
}

#[inline]
fn darken_fill(c: Color32, factor: f32) -> Color32 {
    let scale = |v: u8| -> u8 { ((v as f32) * factor).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(scale(c.r()), scale(c.g()), scale(c.b()), c.a())
}

#[inline]
fn pressed_fill(bg: Color32) -> Color32 {
    let lum = bg.r() as u16 + bg.g() as u16 + bg.b() as u16;
    if lum < 96 {
        brighten_fill(bg, 14)
    } else {
        darken_fill(bg, 0.75)
    }
}

/// Memotong string secara aman pada batas kata Unicode hingga maksimum `max_chars`
/// karakter (menambahkan `"…"` bila dipotong), tanpa pernah membelah *code point*.
fn truncate_words_utf8(input: &str, max_chars: usize) -> String {
    let trimmed = input.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    if max_chars <= 1 {
        return "…".to_string();
    }

    let limit = max_chars - 1;
    let mut out = String::new();
    for word in trimmed.split_whitespace() {
        let word_len = word.chars().count();
        let next_len = if out.is_empty() {
            word_len
        } else {
            out.chars().count() + 1 + word_len
        };
        if next_len <= limit {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(word);
        } else {
            break;
        }
    }

    if out.is_empty() {
        out = trimmed.chars().take(limit).collect();
    }
    while matches!(out.chars().last(), Some(',' | ';' | ':' | '(' | '-' | '—')) {
        out.pop();
    }
    out.push('…');
    out
}

/// Ambil nama pendek sebelum tanda kurung penjelasan (mis. `"Gradien (Nabla)"` → `"Gradien"`).
fn short_symbol_name(sym: &SymbolEntry) -> &str {
    sym.name
        .split(" (")
        .next()
        .unwrap_or(&sym.name)
        .trim()
}

/// Susun pasangan `(prefix_simbol, nama_ringkas)` untuk chip sentuh agar selalu
/// memuat simbol aslinya dan tetap ringkas di layar potret `320–360 dp`.
fn symbol_chip_parts(sym: &SymbolEntry) -> (String, String) {
    let clean_sym = theme::sanitize_display_text(&sym.symbol).into_owned();
    let head = short_symbol_name(sym);
    let sym_chars = clean_sym.chars().count();

    if sym_chars >= 5
        || head.eq_ignore_ascii_case(&clean_sym)
        || (sym_chars >= 3 && head.to_ascii_lowercase().contains(&clean_sym.to_ascii_lowercase()))
    {
        return (clean_sym, String::new());
    }

    let compact_name = truncate_words_utf8(head, 16);
    (clean_sym, compact_name)
}

/// Ambil ringkasan arti 1-baris singkat untuk kotak legenda cepat mode Pemula.
fn compact_plain_summary(plain_meaning: &str) -> String {
    let first_sentence = plain_meaning
        .split(". ")
        .next()
        .unwrap_or(plain_meaning)
        .trim()
        .trim_end_matches('.');
    truncate_words_utf8(first_sentence, 72)
}

/// Kotak legenda cepat 1-baris (maks 4 simbol) untuk `LearningMode::Beginner`.
fn render_beginner_quick_legend(ui: &mut Ui, detected: &[&SymbolEntry]) {
    let shown = detected.len().min(BEGINNER_QUICK_LEGEND_LIMIT);
    let body_font = active_ui_font_id(13.5, 17.5);
    let sym_font = FontId::new(
        match theme::current_reading_font() {
            ReadingFont::Comfortable => 13.5,
            ReadingFont::Retro => 15.0,
        },
        FontFamily::Monospace,
    );

    egui::Frame::default()
        .fill(color::PANEL_DARK)
        .stroke(Stroke::new(1.5, color::GREEN_DARK))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);

            for (idx, sym) in detected.iter().take(shown).enumerate() {
                if idx > 0 {
                    ui.add_space(4.0);
                }
                let sym_text = theme::sanitize_display_text(&sym.symbol);
                let name_text = theme::sanitize_display_text(short_symbol_name(sym));
                let summary_raw = compact_plain_summary(&sym.plain_meaning);
                let summary_text = theme::sanitize_display_text(&summary_raw);

                let mut job = LayoutJob::default();
                job.append(
                    sym_text.as_ref(),
                    0.0,
                    TextFormat {
                        font_id: sym_font.clone(),
                        color: color::GOLD,
                        ..Default::default()
                    },
                );
                job.append(
                    &format!(" = {name_text}: "),
                    0.0,
                    TextFormat {
                        font_id: body_font.clone(),
                        color: color::CYAN,
                        ..Default::default()
                    },
                );
                job.append(
                    summary_text.as_ref(),
                    0.0,
                    TextFormat {
                        font_id: body_font.clone(),
                        color: color::CREAM,
                        ..Default::default()
                    },
                );
                ui.add(egui::Label::new(job).wrap());
            }

            if detected.len() > shown {
                ui.add_space(4.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!(
                            "+{} simbol lain — ketuk chip di bawah untuk detail lengkap.",
                            detected.len() - shown
                        ),
                        15.5,
                        color::MUTED,
                    ))
                    .wrap(),
                );
            }
        });
}

/// Render baris chip simbol terbungkus (`horizontal_wrapped`) dengan target sentuh
/// `>= 48 dp` dan tanpa penyempitan paksa saat berpindah baris.
fn render_symbol_chips_wrapped(
    ui: &mut Ui,
    id_salt: &str,
    detected: &[&SymbolEntry],
    active_symbol_id: &mut Option<String>,
) -> bool {
    let row_max_w = ui.available_width().max(theme::TOUCH_MIN);
    let mut toggled = false;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for &sym in detected {
            let is_active = active_symbol_id.as_deref() == Some(sym.id.as_str());
            let (sym_prefix, short_name) = symbol_chip_parts(sym);
            let (bg, fg, border, prefix_color) = if is_active {
                (color::CYAN, color::ABYSS, color::CREAM, color::ABYSS)
            } else {
                (color::DUNGEON, color::CREAM, color::BORDER_LIGHT, color::GOLD)
            };

            let clicked = render_wrapped_pixel_chip(
                ui,
                (id_salt, "sym_chip", sym.id.as_str()),
                None,
                Some((&sym_prefix, prefix_color)),
                &short_name,
                bg,
                fg,
                border,
                row_max_w,
            )
            .clicked();

            if clicked {
                if is_active {
                    *active_symbol_id = None;
                } else {
                    *active_symbol_id = Some(sym.id.clone());
                }
                toggled = true;
            }
        }
    });

    toggled
}

/// Tombol segmen 16-bit untuk [`show_learning_mode_bar`] dengan lebar eksplisit
/// `col_w`, tinggi `>= TOUCH_MIN`, bayangan piksel tercadang, bevel 2 px, dan
/// kilau klik 160 ms terisolasi per `resp.id`.
fn render_segmented_mode_button(
    ui: &mut Ui,
    label: &str,
    col_w: f32,
    bg: Color32,
    fg: Color32,
    border: Color32,
    active: bool,
) -> egui::Response {
    let shadow_y = 2.0_f32;
    let pad_x = 6.0_f32;
    let pad_y = 8.0_f32;
    let max_text_w = (col_w - pad_x * 2.0).max(28.0);

    let font_id = active_ui_font_id(14.0, 18.5);
    let galley = ui.painter().layout(
        theme::sanitize_display_text(label).into_owned(),
        font_id,
        fg,
        max_text_w,
    );

    let face_h = (pad_y * 2.0 + galley.size().y).max(theme::TOUCH_MIN);
    let desired_h = face_h + shadow_y;
    let (outer_rect, resp) =
        ui.allocate_exact_size(Vec2::new(col_w, desired_h), egui::Sense::click());

    let f = motion::frame_ctx(ui.ctx());
    let now = current_motion_time(ui.ctx(), f);
    let glint_id = resp.id.with("mode_glint");
    if resp.clicked() && !f.quality.is_minimal() {
        ui.ctx().data_mut(|d| d.insert_temp(glint_id, now));
    }

    if ui.is_rect_visible(outer_rect) {
        let is_pressed = resp.is_pointer_button_down_on();
        let fill = if is_pressed {
            pressed_fill(bg)
        } else if resp.hovered() {
            brighten_fill(bg, 16)
        } else {
            bg
        };
        let stroke_color = if resp.hovered() || resp.has_focus() {
            if active {
                color::CREAM
            } else {
                color::GOLD
            }
        } else {
            border
        };

        let base_face = Rect::from_min_max(
            outer_rect.min,
            Pos2::new(
                outer_rect.max.x,
                (outer_rect.max.y - shadow_y).max(outer_rect.min.y),
            ),
        );
        let press_dy = if is_pressed { 1.5 } else { 0.0 };
        let face_rect = base_face.translate(Vec2::new(0.0, press_dy));

        let painter = ui.painter();
        // Bayangan bawah 16-bit 100% di dalam outer_rect.
        let shadow_rect = Rect::from_min_max(
            Pos2::new(base_face.left() + 1.0, base_face.bottom() - 1.0),
            outer_rect.max,
        );
        painter.rect_filled(shadow_rect, 0.0, color::BORDER_DARK);

        painter.rect_filled(face_rect, 0.0, fill);
        paint_pixel_bevel(painter, face_rect, is_pressed);
        paint_click_glint(ui.ctx(), painter, face_rect.shrink(2.0), glint_id, now, f);
        painter.rect_stroke(
            face_rect,
            0.0,
            Stroke::new(2.0, stroke_color),
            StrokeKind::Inside,
        );

        let text_pos = Pos2::new(
            (face_rect.center().x - galley.size().x * 0.5).max(face_rect.left() + pad_x),
            face_rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);
    }

    resp
}

/// Chip sentuh piksel 16-bit (`>= 48 dp` tinggi) yang menghitung lebarnya terhadap
/// `row_max_w` (lebar baris penuh), bukan sisa lebar parsial `horizontal_wrapped`,
/// dan memakai `allocate_space` + `ui.interact(rect, chip_id, ...)` langsung di
/// dalam `horizontal_wrapped` agar egui membungkus ke baris baru secara deterministik
/// tanpa pernah tergencet atau meluber keluar layar `320 dp`.
#[allow(clippy::too_many_arguments)]
fn render_wrapped_pixel_chip(
    ui: &mut Ui,
    id_salt: impl Hash + std::fmt::Debug,
    icon: Option<UiIcon>,
    symbol_prefix: Option<(&str, Color32)>,
    label: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
    row_max_w: f32,
) -> egui::Response {
    let pad_x = 10.0_f32;
    let pad_y = 8.0_f32;
    let icon_size = if icon.is_some() { 14.0 } else { 0.0 };
    let icon_gap = if icon.is_some() && (!label.is_empty() || symbol_prefix.is_some()) {
        6.0
    } else {
        0.0
    };

    let max_chip_w = row_max_w.max(theme::TOUCH_MIN);
    let max_text_w = (max_chip_w - pad_x * 2.0 - icon_size - icon_gap).max(32.0);
    let text_font = active_ui_font_id(14.0, 18.5);
    let sym_font = FontId::new(
        match theme::current_reading_font() {
            ReadingFont::Comfortable => 14.5,
            ReadingFont::Retro => 15.5,
        },
        FontFamily::Monospace,
    );

    let mut job = LayoutJob {
        wrap: egui::text::TextWrapping {
            max_width: max_text_w,
            ..Default::default()
        },
        ..Default::default()
    };
    if let Some((sym_text, sym_color)) = symbol_prefix {
        job.append(
            theme::sanitize_display_text(sym_text).as_ref(),
            0.0,
            TextFormat {
                font_id: sym_font,
                color: sym_color,
                ..Default::default()
            },
        );
        if !label.is_empty() {
            job.append(
                " ",
                0.0,
                TextFormat {
                    font_id: text_font.clone(),
                    color: fg,
                    ..Default::default()
                },
            );
        }
    }
    if !label.is_empty() {
        job.append(
            theme::sanitize_display_text(label).as_ref(),
            0.0,
            TextFormat {
                font_id: text_font,
                color: fg,
                ..Default::default()
            },
        );
    }

    let galley = ui.painter().layout_job(job);
    let content_w = icon_size + icon_gap + galley.size().x;
    let content_h = galley.size().y.max(icon_size);

    let desired_w = (pad_x * 2.0 + content_w)
        .max(theme::TOUCH_MIN)
        .min(max_chip_w);
    let desired_h = (pad_y * 2.0 + content_h).max(theme::TOUCH_MIN);

    let (_, rect) = ui.allocate_space(Vec2::new(desired_w, desired_h));
    let chip_id = ui.scope_id().with(id_salt);
    let resp = ui.interact(rect, chip_id, egui::Sense::click());

    let f = motion::frame_ctx(ui.ctx());
    let now = current_motion_time(ui.ctx(), f);
    let glint_id = resp.id.with("chip_glint");
    if resp.clicked() && !f.quality.is_minimal() {
        ui.ctx().data_mut(|d| d.insert_temp(glint_id, now));
    }

    if ui.is_rect_visible(rect) {
        let is_pressed = resp.is_pointer_button_down_on();
        let fill = if is_pressed {
            pressed_fill(bg)
        } else if resp.hovered() {
            brighten_fill(bg, 16)
        } else {
            bg
        };
        let stroke_color = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            border
        };

        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        paint_pixel_bevel(painter, rect, is_pressed);
        paint_click_glint(ui.ctx(), painter, rect.shrink(2.0), glint_id, now, f);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, stroke_color),
            StrokeKind::Inside,
        );

        let start_x = (rect.center().x - content_w * 0.5).max(rect.left() + pad_x);
        let mut text_x = start_x;
        if let Some(icon_kind) = icon {
            let icon_rect = Rect::from_center_size(
                Pos2::new(start_x + icon_size * 0.5, rect.center().y),
                Vec2::splat(icon_size),
            );
            sprites::draw_ui_icon(painter, icon_rect, icon_kind, fg);
            text_x = icon_rect.right() + icon_gap;
        }
        let text_pos = Pos2::new(text_x, rect.center().y - galley.size().y * 0.5);
        painter.galley(text_pos, galley, fg);
    }

    resp
}

fn paint_pixel_bevel(painter: &egui::Painter, rect: Rect, pressed: bool) {
    let inner = rect.shrink(2.0);
    if inner.width() < 4.0 || inner.height() < 4.0 {
        return;
    }
    let (top_left, bot_right) = if pressed {
        (
            Color32::from_black_alpha(48),
            Color32::from_white_alpha(24),
        )
    } else {
        (
            Color32::from_white_alpha(28),
            Color32::from_black_alpha(48),
        )
    };
    let b = 2.0_f32;
    painter.rect_filled(
        Rect::from_min_max(inner.left_top(), Pos2::new(inner.right(), inner.top() + b)),
        0.0,
        top_left,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(inner.left(), inner.top() + b),
            Pos2::new(inner.left() + b, inner.bottom() - b),
        ),
        0.0,
        top_left,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(inner.left(), inner.bottom() - b),
            inner.right_bottom(),
        ),
        0.0,
        bot_right,
    );
    painter.rect_filled(
        Rect::from_min_max(
            Pos2::new(inner.right() - b, inner.top() + b),
            Pos2::new(inner.right(), inner.bottom() - b),
        ),
        0.0,
        bot_right,
    );
}

fn paint_click_glint(
    ctx: &egui::Context,
    painter: &egui::Painter,
    inner: Rect,
    glint_id: egui::Id,
    now: f64,
    f: motion::FrameMotionCtx,
) {
    if f.quality.is_minimal() || inner.width() < 8.0 || inner.height() < 8.0 {
        return;
    }
    let stored = ctx.data(|d| d.get_temp::<f64>(glint_id));
    let Some(start) = stored else {
        return;
    };
    let elapsed = now - start;
    if !(0.0..GLINT_SECS).contains(&elapsed) {
        ctx.data_mut(|d| d.remove_temp::<f64>(glint_id));
        return;
    }

    motion::request_active_frame(ctx);
    let gt = (elapsed / GLINT_SECS) as f32;
    let sweep = motion::ease_out_cubic(gt);
    let fade = (1.0 - gt).clamp(0.0, 1.0);
    let band_w = (inner.width() * 0.22).clamp(8.0, 20.0).round();
    let sx = motion::pixel_snap(inner.left() - band_w + (inner.width() + band_w * 2.0) * sweep);
    let white_a = (104.0 * fade).round().clamp(0.0, 255.0) as u8;
    let gp = painter.with_clip_rect(painter.clip_rect().intersect(inner));
    gp.rect_filled(
        Rect::from_min_max(
            Pos2::new(sx, inner.top()),
            Pos2::new(sx + band_w, inner.bottom()),
        ),
        0.0,
        with_alpha(color::CREAM, white_a),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_data::pedagogy::{all_symbols, symbol_by_id};

    const FORMULA_GD: &str = "θ_baru = θ − η · ∇L";
    const FORMULA_ATTN: &str = "Attention(Q, K, V) = softmax(Q·Kᵀ ÷ √d_k) · V";

    fn make_raw_input(width: f32, height: f32, time: f64, events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, height))),
            time: Some(time),
            events,
            ..Default::default()
        }
    }

    fn collect_texts_and_assert_no_overflow(
        out: &egui::FullOutput,
        max_width: f32,
        context_label: &str,
    ) -> Vec<(String, Rect)> {
        let mut texts = Vec::new();
        for clipped in &out.shapes {
            if let egui::Shape::Text(text) = &clipped.shape {
                let r = text.visual_bounding_rect();
                assert!(
                    r.max.x <= max_width + 1.0,
                    "[{context_label}] teks meluber horizontal (max_x={:.1} > {:.1}): {:?}",
                    r.max.x,
                    max_width,
                    text.galley.text()
                );
                assert!(
                    r.min.x >= -1.0,
                    "[{context_label}] teks meluber kiri (min_x={:.1}): {:?}",
                    r.min.x,
                    text.galley.text()
                );
                texts.push((text.galley.text().to_string(), r));
            }
        }
        texts
    }

    fn run_click<R>(
        ctx: &egui::Context,
        width: f32,
        height: f32,
        pos: Pos2,
        t_base: f64,
        mut draw: impl FnMut(&mut Ui) -> R,
    ) -> (R, egui::FullOutput) {
        let press_events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let mut out_down = ctx.run_ui(make_raw_input(width, height, t_base, press_events), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = draw(ui);
            });
        });
        out_down.textures_delta.clear();

        let release_events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let mut result = None;
        let mut out_up = ctx.run_ui(
            make_raw_input(width, height, t_base + 0.05, release_events),
            |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    result = Some(draw(ui));
                });
            },
        );
        out_up.textures_delta.clear();
        (result.expect("CentralPanel selalu dijalankan"), out_up)
    }

    #[test]
    fn learning_mode_short_hint_matches_exact_spec_and_has_no_raw_emoji() {
        assert_eq!(
            learning_mode_short_hint(LearningMode::Beginner),
            "Mode Pemula: bahasa sederhana dulu, analogi harian, legenda simbol terbuka & contoh pelan."
        );
        assert_eq!(
            learning_mode_short_hint(LearningMode::Standard),
            "Mode Standar: alur seimbang v2.1 + chip Dekoder Simbol siap ketuk kapan saja."
        );
        assert_eq!(
            learning_mode_short_hint(LearningMode::Expert),
            "Mode Ringkas Expert: intisari padat, nuansa produksi & lompat cepat langsung ke latihan."
        );
        for mode in LearningMode::ALL {
            let hint = learning_mode_short_hint(mode);
            assert!(!hint.is_empty());
            assert!(
                !hint.chars().any(|ch| {
                    let cp = ch as u32;
                    (0x1F300..=0x1FAFF).contains(&cp) || (0x2600..=0x27BF).contains(&cp)
                }),
                "hint tidak boleh mengandung emoji mentah: {hint}"
            );
        }
    }

    #[test]
    fn learning_mode_bar_fits_320_and_360_dp_and_switches_modes_on_click() {
        for width in [320.0_f32, 360.0_f32] {
            let ctx = egui::Context::default();
            theme::install_theme_with_font(&ctx, ReadingFont::Comfortable);

            let mut max_right = 0.0_f32;
            let mut bar_height = 0.0_f32;
            let mut out = ctx.run_ui(make_raw_input(width, 640.0, 1.0, vec![]), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let top = ui.cursor().top();
                    let picked = show_learning_mode_bar(ui, LearningMode::Standard, "mode_test");
                    assert_eq!(picked, None);
                    bar_height = ui.cursor().top() - top;
                    max_right = ui.min_rect().right();
                });
            });
            out.textures_delta.clear();

            assert!(
                bar_height >= theme::TOUCH_MIN,
                "tinggi mode bar wajib >= TOUCH_MIN (48.0), didapat {bar_height}"
            );
            assert!(
                max_right <= width + 0.5,
                "mode bar meluber di lebar {width}: max_right={max_right}"
            );
            let texts = collect_texts_and_assert_no_overflow(
                &out,
                width,
                &format!("mode_bar_{width}"),
            );
            let pemula_rect = texts
                .iter()
                .find(|(t, _)| t == "Pemula")
                .map(|(_, r)| *r)
                .expect("label Pemula harus tergambar");
            let standar_rect = texts
                .iter()
                .find(|(t, _)| t == "Standar")
                .map(|(_, r)| *r)
                .expect("label Standar harus tergambar");
            let ringkas_rect = texts
                .iter()
                .find(|(t, _)| t == "Ringkas")
                .map(|(_, r)| *r)
                .expect("label Ringkas harus tergambar");
            assert!(pemula_rect.max.x < standar_rect.min.x);
            assert!(standar_rect.max.x < ringkas_rect.min.x);

            // Klik "Pemula" saat aktif Standard -> Some(LearningMode::Beginner).
            let (picked_beginner, _) =
                run_click(&ctx, width, 640.0, pemula_rect.center(), 1.2, |ui| {
                    show_learning_mode_bar(ui, LearningMode::Standard, "mode_test")
                });
            assert_eq!(picked_beginner, Some(LearningMode::Beginner));

            // Klik "Standar" saat sudah aktif Standard -> None.
            let (picked_same, _) =
                run_click(&ctx, width, 640.0, standar_rect.center(), 1.4, |ui| {
                    show_learning_mode_bar(ui, LearningMode::Standard, "mode_test")
                });
            assert_eq!(picked_same, None);

            // Klik "Ringkas" saat aktif Standard -> Some(LearningMode::Expert).
            let (picked_expert, _) =
                run_click(&ctx, width, 640.0, ringkas_rect.center(), 1.6, |ui| {
                    show_learning_mode_bar(ui, LearningMode::Standard, "mode_test")
                });
            assert_eq!(picked_expert, Some(LearningMode::Expert));
        }
    }

    #[test]
    fn symbol_chip_bar_empty_for_plain_prose() {
        let ctx = egui::Context::default();
        theme::install_theme_with_font(&ctx, ReadingFont::Comfortable);

        let mut active: Option<String> = None;
        let mut out_val = SymbolChipBarOutput::default();
        let mut height_used = 0.0_f32;
        let mut full = ctx.run_ui(make_raw_input(320.0, 640.0, 1.0, vec![]), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let top_y = ui.cursor().top();
                out_val = show_symbol_chip_bar(
                    ui,
                    "plain_prose",
                    &["Pilih pintu lantai lalu kalahkan monster ruangan."],
                    &mut active,
                    LearningMode::Beginner,
                    true,
                );
                height_used = ui.cursor().top() - top_y;
            });
        });
        full.textures_delta.clear();

        assert_eq!(out_val, SymbolChipBarOutput::default());
        assert!(
            height_used <= 0.1,
            "teks tanpa simbol tidak boleh menggambar UI apa pun (height_used={height_used})"
        );
    }

    #[test]
    fn symbol_chip_bar_renders_all_three_modes_without_overflow_at_320_and_360_dp() {
        let formulas = [FORMULA_GD, FORMULA_ATTN];

        for width in [320.0_f32, 360.0_f32] {
            let ctx = egui::Context::default();
            theme::install_theme_with_font(&ctx, ReadingFont::Comfortable);
            let mut t = 1.0_f64;

            for mode in LearningMode::ALL {
                t += 0.1;
                let mut active: Option<String> = Some("nabla".to_string());
                let mut max_right = 0.0_f32;
                let salt = format!("all_modes_{width}_{}", mode.label_id());

                let mut full = ctx.run_ui(make_raw_input(width, 1600.0, t, vec![]), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let _ = show_symbol_chip_bar(
                            ui,
                            &salt,
                            &formulas,
                            &mut active,
                            mode,
                            true,
                        );
                        max_right = ui.min_rect().right();
                    });
                });
                full.textures_delta.clear();

                assert!(
                    max_right <= width + 0.5,
                    "overflow min_rect di width={width} mode={mode:?}: max_right={max_right}"
                );
                let texts = collect_texts_and_assert_no_overflow(
                    &full,
                    width,
                    &format!("chip_bar_{width}_{mode:?}"),
                );
                let joined: String = texts
                    .iter()
                    .map(|(text, _)| text.as_str())
                    .collect::<Vec<_>>()
                    .join(" | ");

                match mode {
                    LearningMode::Beginner => {
                        assert!(
                            joined.contains("DEKODER SIMBOL (KETUK UNTUK DETAIL)"),
                            "header Pemula hilang: {joined}"
                        );
                        assert!(
                            joined.contains("simbol lain"),
                            "ringkasan +N simbol lain harus muncul saat > 4 simbol terdeteksi: {joined}"
                        );
                        assert!(
                            joined.contains("ARTI SEDERHANA"),
                            "kartu detail simbol aktif harus tampil di mode Pemula: {joined}"
                        );
                    }
                    LearningMode::Standard => {
                        assert!(
                            joined.contains("DEKODER SIMBOL (KETUK ARTI)"),
                            "header Standar hilang: {joined}"
                        );
                        assert!(
                            joined.contains("ARTI SEDERHANA"),
                            "kartu detail simbol aktif harus tampil di mode Standar: {joined}"
                        );
                    }
                    LearningMode::Expert => {
                        assert!(
                            joined.contains("Dekoder Simbol (9)"),
                            "tombol lipat Expert dengan jumlah simbol (9) harus tampil: {joined}"
                        );
                        assert!(
                            !joined.contains("ARTI SEDERHANA"),
                            "mode Expert bawaan harus terlipat agar padat: {joined}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn symbol_chip_bar_toggles_selection_across_standard_beginner_and_expert() {
        let ctx = egui::Context::default();
        theme::install_theme_with_font(&ctx, ReadingFont::Comfortable);

        // 1. Standard mode: klik chip membuka kartu, klik chip lain mengganti, klik sama menutup.
        let mut active: Option<String> = None;
        let texts_in = [FORMULA_GD];
        let mut full = ctx.run_ui(make_raw_input(360.0, 1200.0, 1.0, vec![]), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = show_symbol_chip_bar(
                    ui,
                    "toggle_std",
                    &texts_in,
                    &mut active,
                    LearningMode::Standard,
                    true,
                );
            });
        });
        full.textures_delta.clear();
        let painted = collect_texts_and_assert_no_overflow(&full, 360.0, "std_init");
        let nabla_rect = painted
            .iter()
            .find(|(t, _)| t.contains("∇"))
            .map(|(_, r)| *r)
            .expect("chip nabla harus tampil");
        let theta_rect = painted
            .iter()
            .find(|(t, _)| t.contains("θ"))
            .map(|(_, r)| *r)
            .expect("chip theta harus tampil");

        // Klik nabla -> terpilih.
        let (out1, full1) =
            run_click(&ctx, 360.0, 1200.0, nabla_rect.center(), 1.2, |ui| {
                show_symbol_chip_bar(
                    ui,
                    "toggle_std",
                    &texts_in,
                    &mut active,
                    LearningMode::Standard,
                    true,
                )
            });
        assert!(out1.toggled_symbol);
        assert_eq!(active.as_deref(), Some("nabla"));
        let p1 = collect_texts_and_assert_no_overflow(&full1, 360.0, "std_open_nabla");
        assert!(p1.iter().any(|(t, _)| t.contains("Gradien (Nabla)")));

        // Klik theta -> berpindah ke theta.
        let (out2, full2) =
            run_click(&ctx, 360.0, 1200.0, theta_rect.center(), 1.4, |ui| {
                show_symbol_chip_bar(
                    ui,
                    "toggle_std",
                    &texts_in,
                    &mut active,
                    LearningMode::Standard,
                    true,
                )
            });
        assert!(out2.toggled_symbol);
        assert_eq!(active.as_deref(), Some("theta"));
        let p2 = collect_texts_and_assert_no_overflow(&full2, 360.0, "std_switch_theta");
        assert!(p2.iter().any(|(t, _)| t.contains("Theta")));

        // Klik theta lagi -> menutup kartu.
        let (out3, full3) =
            run_click(&ctx, 360.0, 1200.0, theta_rect.center(), 1.6, |ui| {
                show_symbol_chip_bar(
                    ui,
                    "toggle_std",
                    &texts_in,
                    &mut active,
                    LearningMode::Standard,
                    true,
                )
            });
        assert!(out3.toggled_symbol);
        assert_eq!(active, None);
        let p3 = collect_texts_and_assert_no_overflow(&full3, 360.0, "std_close_theta");
        assert!(!p3.iter().any(|(t, _)| t.contains("ARTI SEDERHANA")));

        // 2. Beginner mode: legenda 3 simbol tampil tanpa "+N simbol lain", ketuk chip buka kartu.
        let mut beg_active: Option<String> = None;
        let mut full_b0 = ctx.run_ui(make_raw_input(320.0, 1200.0, 1.8, vec![]), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = show_symbol_chip_bar(
                    ui,
                    "toggle_beg",
                    &texts_in,
                    &mut beg_active,
                    LearningMode::Beginner,
                    true,
                );
            });
        });
        full_b0.textures_delta.clear();
        let pb0 = collect_texts_and_assert_no_overflow(&full_b0, 320.0, "beg_init");
        assert!(!pb0.iter().any(|(t, _)| t.contains("simbol lain")));
        let beg_eta_rect = pb0
            .iter()
            .rev()
            .find(|(t, _)| t.contains("η") && !t.contains('='))
            .map(|(_, r)| *r)
            .expect("chip eta di mode Pemula harus tampil");

        let (out_b1, full_b1) =
            run_click(&ctx, 320.0, 1200.0, beg_eta_rect.center(), 2.0, |ui| {
                show_symbol_chip_bar(
                    ui,
                    "toggle_beg",
                    &texts_in,
                    &mut beg_active,
                    LearningMode::Beginner,
                    true,
                )
            });
        assert!(out_b1.toggled_symbol);
        assert_eq!(beg_active.as_deref(), Some("eta"));
        let pb1 = collect_texts_and_assert_no_overflow(&full_b1, 320.0, "beg_open_eta");
        assert!(pb1.iter().any(|(t, _)| t.contains("Learning Rate")));

        // 3. Expert mode: klik toggle chip membuka daftar chip, klik chip buka kartu (allow_topic_jump=false),
        //    klik toggle chip lagi menutup kembali!
        let mut exp_active: Option<String> = None;
        let mut full_e0 = ctx.run_ui(make_raw_input(320.0, 1200.0, 2.2, vec![]), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = show_symbol_chip_bar(
                    ui,
                    "toggle_exp",
                    &[FORMULA_ATTN],
                    &mut exp_active,
                    LearningMode::Expert,
                    false,
                );
            });
        });
        full_e0.textures_delta.clear();
        let pe0 = collect_texts_and_assert_no_overflow(&full_e0, 320.0, "exp_closed");
        let toggle_rect = pe0
            .iter()
            .find(|(t, _)| t.contains("Dekoder Simbol (6)"))
            .map(|(_, r)| *r)
            .expect("tombol lipat Expert harus tampil");
        assert!(!pe0.iter().any(|(t, _)| t.contains("softmax")));

        // Klik buka Expert -> chip softmax & Q, K, V tampil tanpa overflow di 320 dp!
        let (oute1, full_e1) =
            run_click(&ctx, 320.0, 1200.0, toggle_rect.center(), 2.4, |ui| {
                show_symbol_chip_bar(
                    ui,
                    "toggle_exp",
                    &[FORMULA_ATTN],
                    &mut exp_active,
                    LearningMode::Expert,
                    false,
                )
            });
        assert!(oute1.toggled_symbol);
        let pe1 = collect_texts_and_assert_no_overflow(&full_e1, 320.0, "exp_opened");
        let softmax_rect = pe1
            .iter()
            .find(|(t, _)| t.contains("softmax"))
            .map(|(_, r)| *r)
            .expect("chip softmax harus muncul setelah Expert dibuka");

        // Klik chip softmax di mode Expert dengan allow_topic_jump = false -> detail tampil tanpa tombol Pelajari T*.
        let (oute2, full_e2) =
            run_click(&ctx, 320.0, 1200.0, softmax_rect.center(), 2.6, |ui| {
                show_symbol_chip_bar(
                    ui,
                    "toggle_exp",
                    &[FORMULA_ATTN],
                    &mut exp_active,
                    LearningMode::Expert,
                    false,
                )
            });
        assert!(oute2.toggled_symbol);
        assert_eq!(exp_active.as_deref(), Some("softmax"));
        let pe2 = collect_texts_and_assert_no_overflow(&full_e2, 320.0, "exp_detail_no_jump");
        assert!(pe2.iter().any(|(t, _)| t.contains("Fungsi Softmax")));
        assert!(
            !pe2.iter().any(|(t, _)| t.contains("Pelajari T")),
            "allow_topic_jump=false wajib menyembunyikan tombol Pelajari T*"
        );

        // Klik tombol lipat Expert lagi -> terlipat kembali!
        let (oute3, full_e3) =
            run_click(&ctx, 320.0, 1200.0, toggle_rect.center(), 2.8, |ui| {
                show_symbol_chip_bar(
                    ui,
                    "toggle_exp",
                    &[FORMULA_ATTN],
                    &mut exp_active,
                    LearningMode::Expert,
                    false,
                )
            });
        assert!(oute3.toggled_symbol);
        let pe3 = collect_texts_and_assert_no_overflow(&full_e3, 320.0, "exp_recollapsed");
        assert!(
            !pe3.iter().any(|(t, _)| t.contains("Fungsi Softmax")),
            "setelah dilipat ulang, kartu detail Expert harus tersembunyi"
        );
    }

    #[test]
    fn symbol_detail_card_respects_allow_topic_jump_and_never_overflows_for_all_symbols() {
        let ctx = egui::Context::default();
        theme::install_theme_with_font(&ctx, ReadingFont::Comfortable);

        let nabla = symbol_by_id("nabla").expect("simbol nabla harus ada");

        // 1. allow_topic_jump = true -> tombol "Pelajari T5" muncul & klik mengembalikan Some(5).
        let mut full_yes = ctx.run_ui(make_raw_input(320.0, 1200.0, 1.0, vec![]), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let clicked = show_symbol_detail_card(ui, nabla, true);
                assert_eq!(clicked, None);
            });
        });
        full_yes.textures_delta.clear();
        let texts_yes = collect_texts_and_assert_no_overflow(&full_yes, 320.0, "detail_jump_true");
        let jump_rect = texts_yes
            .iter()
            .find(|(t, _)| t == "Pelajari T5")
            .map(|(_, r)| *r)
            .expect("tombol Pelajari T5 wajib tampil saat allow_topic_jump=true");
        assert!(texts_yes.iter().any(|(t, _)| t.contains("Dibaca:")));
        assert!(texts_yes.iter().any(|(t, _)| t.contains("ARTI SEDERHANA")));
        assert!(texts_yes.iter().any(|(t, _)| t.contains("ANALOGI")));
        assert!(texts_yes.iter().any(|(t, _)| t.contains("CONTOH MINI")));

        let (clicked_tid, _) =
            run_click(&ctx, 320.0, 1200.0, jump_rect.center(), 1.2, |ui| {
                show_symbol_detail_card(ui, nabla, true)
            });
        assert_eq!(clicked_tid, Some(5));

        // 2. allow_topic_jump = false -> tidak ada tombol "Pelajari T*" dan selalu None.
        let mut full_no = ctx.run_ui(make_raw_input(320.0, 1200.0, 1.4, vec![]), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let clicked = show_symbol_detail_card(ui, nabla, false);
                assert_eq!(clicked, None);
            });
        });
        full_no.textures_delta.clear();
        let texts_no = collect_texts_and_assert_no_overflow(&full_no, 320.0, "detail_jump_false");
        assert!(
            !texts_no.iter().any(|(t, _)| t.contains("Pelajari T")),
            "tombol Pelajari T* harus tersembunyi saat allow_topic_jump=false"
        );

        // 3. Uji seluruh 52 simbol di symbols.json pada lebar tersempit 320 dp (0 overflow!).
        let mut t = 2.0_f64;
        for sym in all_symbols() {
            t += 0.05;
            let mut max_right = 0.0_f32;
            let mut full = ctx.run_ui(make_raw_input(320.0, 1600.0, t, vec![]), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let _ = show_symbol_detail_card(ui, sym, true);
                    max_right = ui.min_rect().right();
                });
            });
            full.textures_delta.clear();
            assert!(
                max_right <= 320.5,
                "kartu simbol '{}' meluber di 320 dp (max_right={max_right})",
                sym.id
            );
            let _ = collect_texts_and_assert_no_overflow(
                &full,
                320.0,
                &format!("all_52_320dp_{}", sym.id),
            );
        }
    }

    #[test]
    fn mode_bar_and_symbol_chip_bar_fit_inside_nested_pixel_box_at_320_dp() {
        let ctx = egui::Context::default();
        theme::install_theme_with_font(&ctx, ReadingFont::Comfortable);

        let mut active: Option<String> = Some("qkv_attention".to_string());
        let mut max_right = 0.0_f32;
        let mut full = ctx.run_ui(make_raw_input(320.0, 1600.0, 1.0, vec![]), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                theme::pixel_box(ui, PixelBox::Normal, |ui| {
                    let _ = show_learning_mode_bar(ui, LearningMode::Beginner, "nested_320");
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            learning_mode_short_hint(LearningMode::Beginner),
                            16.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(6.0);
                    let _ = show_symbol_chip_bar(
                        ui,
                        "nested_320_sym",
                        &[FORMULA_GD, FORMULA_ATTN],
                        &mut active,
                        LearningMode::Beginner,
                        true,
                    );
                });
                max_right = ui.min_rect().right();
            });
        });
        full.textures_delta.clear();

        assert!(
            max_right <= 320.5,
            "nested PixelBox di 320 dp meluber: max_right={max_right}"
        );
        let texts = collect_texts_and_assert_no_overflow(&full, 320.0, "nested_pixel_box_320dp");
        for label in ["Pemula", "Standar", "Ringkas"] {
            let rect = texts
                .iter()
                .find(|(t, _)| t == label)
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("label '{label}' hilang di nested 320 dp"));
            assert!(
                rect.height() <= 24.0,
                "label segmen '{label}' tidak boleh terpotong ke 2 baris di nested 320 dp (height={:.1})",
                rect.height()
            );
        }
    }
}
