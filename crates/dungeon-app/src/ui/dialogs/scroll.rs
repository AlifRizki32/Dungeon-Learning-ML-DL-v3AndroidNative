//! Penampil scroll materi (`ScrollView.tsx` v2.1.0 + lapisan pedagogi 3-mode v3.2).
//!
//! Mendukung 3 mode belajar adaptif (`Pemula` / `Standar` / `Ringkas`):
//! - **Pemula**: *Kenapa Ini Penting?*, *Analogi Sehari-hari*, *Prasyarat Sebelumnya*,
//!   rumus formal + terjemahan 1-per-1 bahasa sehari-hari, Dekoder Simbol terbuka,
//!   paragraf scroll, *Contoh Pengerjaan (Langkah Pelan)*, kesalahan umum, referensi
//!   (`Pemula` didahulukan), serta mini-lab inline.
//! - **Standar**: tata letak v2.1.0 klasik diperkaya Dekoder Simbol siap ketuk dan
//!   chip prasyarat ringkas.
//! - **Ringkas (Expert)**: *Expert Cheat Sheet*, *Nuansa Produksi & Edge Case*,
//!   rumus formal ringkas + Dekoder Simbol lipat, contoh & kesalahan umum ringkas,
//!   referensi (`Lanjutan` didahulukan), serta mini-lab inline.
//!
//! Seluruh **12 slider mini-lab** (`slider_labs::show_slider_lab_free_explore`)
//! dan **7 interactive sandbox** (`interactive_engines::show_sandbox_free_explore`)
//! tersedia dalam mode eksplorasi bebas (dipakai bersama oleh `scroll.rs` dan `lesson.rs`).

use std::collections::BTreeMap;

use dungeon_core::{
    labs_engine::{
        normalize_lab_id, param_map_from_value, SandboxKind, SandboxState, SliderLabKind,
        SliderLabState,
    },
    lesson_engine::{get_lesson_chunks_for_topic, is_chunk_complete},
    pedagogy::{sorted_references_for_mode, topic_pedagogy_for_id},
    spellbook::get_topic_content,
    state::LearningMode,
};
use dungeon_data::{
    content::{ContentReference, ReferenceLevel},
    pedagogy::TopicPedagogy,
};
use egui::{
    text::LayoutJob, Context, FontFamily, FontId, Pos2, Rect, Stroke, StrokeKind, TextFormat, Ui,
    Vec2,
};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        dialogs::{interactive_engines, slider_labs},
        motion,
        sprites::{self, UiIcon},
        symbol_decoder,
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// State eksplorasi bebas untuk seluruh 12 slider lab + 7 predict sandbox
/// (bertahan selama aplikasi berjalan, dibagi bersama antara `scroll.rs` dan `lesson.rs`),
/// serta state aktif Dekoder Simbol scroll.
#[derive(Default)]
pub struct ScrollUi {
    pub slider_states: BTreeMap<String, SliderLabState>,
    pub sandbox_states: BTreeMap<String, SandboxState>,
    /// ID simbol yang sedang dibuka kartu detailnya pada Dekoder Simbol scroll.
    pub active_symbol_id: Option<String>,
    /// ID topik terakhir yang ditampilkan (membersihkan `active_symbol_id` saat pindah topik).
    pub last_topic_id: String,
}

/// Gambar dialog scroll. Mengembalikan `true` bila dialog masih terbuka.
pub fn show_scroll(app: &mut App, ctx: &Context, topic_id: &str) -> bool {
    let mut open = true;
    let topic_name = dungeon_data::roadmap::topic_by_id(topic_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| topic_id.to_string());
    let mut close_after = false;
    let safe_top = app.safe_top_dp();
    let safe_bottom = app.safe_bottom_dp();

    let mut modal_state = (app, &mut close_after);
    theme::show_mobile_modal_with_footer_ctx(
        ctx,
        "modal_scroll",
        &topic_name,
        safe_top,
        safe_bottom,
        &mut open,
        &mut modal_state,
        |ui, (app, _)| {
            show_scroll_body(app, ui, topic_id);
        },
        |ui, (app, close_after)| {
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Check,
                "Tutup Scroll",
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                **close_after = true;
            }
        },
    );

    if close_after {
        open = false;
    }
    open
}

fn show_scroll_body(app: &mut App, ui: &mut Ui, topic_id: &str) {
    let Some(tc) = get_topic_content(topic_id) else {
        sprites::icon_label(
            ui,
            UiIcon::Cross,
            "Konten topik tidak ditemukan.",
            21.0,
            color::RED,
        );
        return;
    };

    if app.scroll.last_topic_id != topic_id {
        app.scroll.active_symbol_id = None;
        app.scroll.last_topic_id = topic_id.to_string();
    }

    let is_dlc = tc.floor_id == 7;
    let f = motion::frame_ctx(ui.ctx());

    if is_dlc {
        theme::pixel_box(ui, PixelBox::Purple, |ui| {
            let banner_w = ui.available_width().max(48.0);
            let motes_rect =
                egui::Rect::from_min_size(ui.cursor().min, egui::vec2(banner_w, 36.0));
            if ui.is_rect_visible(motes_rect) {
                motion::paint_arcane_motes(ui.painter(), motes_rect, color::PURPLE_LIGHT, f);
            }
            sprites::icon_pixel_label(
                ui,
                UiIcon::Dlc,
                "SAYAP GENAI · L7 DLC",
                8.5,
                color::PURPLE_LIGHT,
            );
            ui.add_space(3.0);
            sprites::icon_pixel_label(
                ui,
                UiIcon::Scroll,
                &format!("MANTRA: {}", tc.topic.spell.name),
                10.5,
                color::GOLD,
            );
        });
    } else {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Scroll,
            &format!("MANTRA: {}", tc.topic.spell.name),
            10.5,
            color::GOLD,
        );
    }

    // Bilah progres penguasaan chunk pelajaran topik ini (beranimasi stabil lewat id_salt).
    let chunks = get_lesson_chunks_for_topic(topic_id);
    if !chunks.is_empty() {
        let done = chunks
            .iter()
            .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
            .count();
        let total = chunks.len();
        let frac = done as f32 / total as f32;
        let bar_color = if done == total {
            color::GREEN
        } else if is_dlc {
            color::PURPLE_LIGHT
        } else {
            color::CYAN
        };
        ui.add_space(4.0);
        theme::colored_bar_with_id(
            ui,
            ("scroll_topic_progress", topic_id),
            frac,
            bar_color,
            &format!("MATERI {done}/{total} CHUNK"),
        );
    }

    // Pemilih 3-mode belajar (Pemula / Standar / Ringkas) tepat di bawah bilah progres topik.
    ui.add_space(6.0);
    if let Some(next_mode) =
        symbol_decoder::show_learning_mode_bar(ui, app.state.learning_mode, "scroll_mode")
    {
        app.set_learning_mode(next_mode);
    }
    ui.add_space(3.0);
    ui.add(
        egui::Label::new(theme::vt_text(
            symbol_decoder::learning_mode_short_hint(app.state.learning_mode),
            16.5,
            color::MUTED,
        ))
        .wrap(),
    );
    ui.add_space(6.0);

    let mode = app.state.learning_mode;
    let ped = topic_pedagogy_for_id(topic_id);
    let mut jump_topic: Option<u32> = None;
    let formula_texts: Vec<&str> = tc.topic.spell.formulas.iter().map(String::as_str).collect();
    let formula_decoder_salt = format!("scroll_formula_{topic_id}");

    match mode {
        LearningMode::Beginner => {
            // 1. Kenapa Ini Penting + Analogi Sehari-hari
            if let Some(p) = ped {
                theme::pixel_box(ui, PixelBox::Cyan, |ui| {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Sparkle,
                        "KENAPA INI PENTING?",
                        9.5,
                        color::CYAN,
                    );
                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(&p.why_it_matters, 19.0, color::CREAM))
                            .wrap(),
                    );
                    ui.add_space(6.0);
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Book,
                        "ANALOGI SEHARI-HARI",
                        9.5,
                        color::GOLD,
                    );
                    ui.add_space(3.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(&p.everyday_analogy, 19.0, color::CREAM))
                            .wrap(),
                    );
                });
                ui.add_space(6.0);
            }

            // 2. Prasyarat Sebelumnya (tombol lompat topik terbungkus rapi)
            if let Some(p) = ped.filter(|p| !p.prerequisites.is_empty()) {
                theme::pixel_box(ui, PixelBox::Normal, |ui| {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Scroll,
                        "PRASYARAT SEBELUMNYA",
                        9.5,
                        color::CYAN,
                    );
                    ui.add_space(4.0);
                    if let Some(tid) = render_prerequisite_chips(
                        ui,
                        topic_id,
                        &p.prerequisites,
                        true,
                        "beg_prereq",
                    ) {
                        jump_topic = Some(tid);
                    }
                });
                ui.add_space(6.0);
            }

            // 3. Kotak rumus formal + terjemahan 1-per-1 bahasa sehari-hari + Dekoder Simbol
            show_scroll_formulas_block(
                ui,
                &tc.topic.spell.formulas,
                ped,
                true,
                is_dlc,
                f,
            );
            if !formula_texts.is_empty() {
                let sym_out = symbol_decoder::show_symbol_chip_bar(
                    ui,
                    &formula_decoder_salt,
                    &formula_texts,
                    &mut app.scroll.active_symbol_id,
                    LearningMode::Beginner,
                    true,
                );
                if sym_out.toggled_symbol {
                    app.play_sfx(SfxKind::Click);
                }
                if let Some(tid) = sym_out.clicked_topic_id {
                    jump_topic = Some(tid);
                }
                ui.add_space(6.0);
            }

            // 4. Paragraf scroll
            for para in &tc.topic.scroll.paragraphs {
                ui.add(egui::Label::new(theme::vt_text(para, 20.5, color::CREAM)).wrap());
                ui.add_space(4.0);
            }

            // 5. Contoh Pengerjaan (Langkah Pelan)
            theme::pixel_box(ui, PixelBox::Normal, |ui| {
                sprites::icon_pixel_label(
                    ui,
                    UiIcon::Book,
                    "CONTOH PENGERJAAN (LANGKAH PELAN)",
                    9.5,
                    color::CYAN,
                );
                ui.add_space(4.0);
                if let Some(steps) = ped
                    .filter(|p| !p.worked_steps.is_empty())
                    .map(|p| p.worked_steps.as_slice())
                {
                    render_worked_steps_list(ui, steps);
                } else {
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &tc.topic.scroll.worked_example,
                            19.5,
                            color::CREAM,
                        ))
                        .wrap(),
                    );
                }
            });
            ui.add_space(4.0);

            // 6. Kesalahan Umum + Referensi (Pemula didahulukan) + Mini-Lab
            show_common_mistake_box(ui, &tc.topic.scroll.common_mistake);
            show_scroll_references(ui, &tc.topic.references, LearningMode::Beginner);
        }
        LearningMode::Standard => {
            // 1. Kotak rumus formal + Dekoder Simbol
            show_scroll_formulas_block(
                ui,
                &tc.topic.spell.formulas,
                None,
                false,
                is_dlc,
                f,
            );
            if !formula_texts.is_empty() {
                let sym_out = symbol_decoder::show_symbol_chip_bar(
                    ui,
                    &formula_decoder_salt,
                    &formula_texts,
                    &mut app.scroll.active_symbol_id,
                    LearningMode::Standard,
                    true,
                );
                if sym_out.toggled_symbol {
                    app.play_sfx(SfxKind::Click);
                }
                if let Some(tid) = sym_out.clicked_topic_id {
                    jump_topic = Some(tid);
                }
                ui.add_space(6.0);
            }

            // 2. Baris chip prasyarat ringkas
            if let Some(p) = ped.filter(|p| !p.prerequisites.is_empty()) {
                sprites::icon_pixel_label(ui, UiIcon::Scroll, "PRASYARAT", 8.5, color::MUTED);
                ui.add_space(3.0);
                if let Some(tid) = render_prerequisite_chips(
                    ui,
                    topic_id,
                    &p.prerequisites,
                    false,
                    "std_prereq",
                ) {
                    jump_topic = Some(tid);
                }
                ui.add_space(6.0);
            }

            // 3. Paragraf klasik + Contoh Pengerjaan + Kesalahan Umum + Referensi
            for para in &tc.topic.scroll.paragraphs {
                ui.add(egui::Label::new(theme::vt_text(para, 20.5, color::CREAM)).wrap());
                ui.add_space(4.0);
            }
            theme::pixel_box(ui, PixelBox::Normal, |ui| {
                sprites::icon_pixel_label(ui, UiIcon::Book, "CONTOH PENGERJAAN", 10.0, color::CYAN);
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &tc.topic.scroll.worked_example,
                        19.5,
                        color::CREAM,
                    ))
                    .wrap(),
                );
            });
            ui.add_space(4.0);
            show_common_mistake_box(ui, &tc.topic.scroll.common_mistake);
            show_scroll_references(ui, &tc.topic.references, LearningMode::Standard);
        }
        LearningMode::Expert => {
            // 1. Expert Cheat Sheet + Nuansa Produksi & Edge Case
            if let Some(p) = ped {
                theme::pixel_box(ui, PixelBox::Gold, |ui| {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Crown,
                        "EXPERT CHEAT SHEET",
                        9.5,
                        color::GOLD,
                    );
                    ui.add_space(3.0);
                    for (idx, item) in p.expert_summary.iter().enumerate() {
                        if idx > 0 {
                            ui.add_space(3.0);
                        }
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("• {item}"),
                                18.5,
                                color::CREAM,
                            ))
                            .wrap(),
                        );
                    }
                    if !p.production_nuances.is_empty() {
                        ui.add_space(7.0);
                        sprites::icon_pixel_label(
                            ui,
                            UiIcon::Sparkle,
                            "NUANSA PRODUKSI & EDGE CASE",
                            9.0,
                            color::CYAN,
                        );
                        ui.add_space(3.0);
                        for (idx, item) in p.production_nuances.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(3.0);
                            }
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    &format!("• {item}"),
                                    18.0,
                                    color::CREAM,
                                ))
                                .wrap(),
                            );
                        }
                    }
                });
                ui.add_space(6.0);
            }

            // 2. Kotak rumus formal ringkas + Dekoder Simbol lipat (Expert)
            show_scroll_formulas_block(
                ui,
                &tc.topic.spell.formulas,
                None,
                false,
                is_dlc,
                f,
            );
            if !formula_texts.is_empty() {
                let sym_out = symbol_decoder::show_symbol_chip_bar(
                    ui,
                    &formula_decoder_salt,
                    &formula_texts,
                    &mut app.scroll.active_symbol_id,
                    LearningMode::Expert,
                    true,
                );
                if sym_out.toggled_symbol {
                    app.play_sfx(SfxKind::Click);
                }
                if let Some(tid) = sym_out.clicked_topic_id {
                    jump_topic = Some(tid);
                }
                ui.add_space(6.0);
            }

            // 3. Contoh Pengerjaan ringkas + Kesalahan Umum + Referensi (Lanjutan didahulukan!)
            theme::pixel_box(ui, PixelBox::Normal, |ui| {
                sprites::icon_pixel_label(ui, UiIcon::Book, "CONTOH PENGERJAAN", 9.5, color::CYAN);
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &tc.topic.scroll.worked_example,
                        18.5,
                        color::CREAM,
                    ))
                    .wrap(),
                );
            });
            ui.add_space(4.0);
            show_common_mistake_box(ui, &tc.topic.scroll.common_mistake);
            show_scroll_references(ui, &tc.topic.references, LearningMode::Expert);
        }
    }

    // Mini-lab interaktif (mendukung seluruh 12 slider lab + 7 predict sandbox).
    if let Some(kind) = tc.topic.mini_lab.as_deref() {
        show_mini_lab_inline(kind, &mut app.scroll, ui);
    }

    if let Some(tid) = jump_topic {
        app.open_scroll_for_topic_num(tid);
    }
}

fn show_scroll_formulas_block(
    ui: &mut Ui,
    formulas: &[String],
    ped: Option<&TopicPedagogy>,
    show_translations: bool,
    is_dlc: bool,
    f: motion::FrameMotionCtx,
) {
    if formulas.is_empty() {
        return;
    }
    let formula_border = if is_dlc {
        color::PURPLE_LIGHT
    } else {
        color::BORDER_LIGHT
    };
    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, formula_border))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if is_dlc {
                let est_h = ((formulas.len() as f32) * 18.0).clamp(24.0, 72.0);
                let motes_rect = egui::Rect::from_min_size(
                    ui.cursor().min,
                    egui::vec2(ui.available_width().max(48.0), est_h),
                );
                if ui.is_rect_visible(motes_rect) {
                    motion::paint_arcane_motes(ui.painter(), motes_rect, color::PURPLE_LIGHT, f);
                }
            }
            for (i, formula) in formulas.iter().enumerate() {
                if i > 0 && show_translations {
                    ui.add_space(6.0);
                }
                ui.add(
                    egui::Label::new(theme::mono_text(
                        &format!("• {formula}"),
                        13.5,
                        color::CREAM,
                    ))
                    .wrap(),
                );
                if show_translations {
                    if let Some(translation) = ped.and_then(|p| p.formula_translations.get(i)) {
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("-> {translation}"),
                                18.0,
                                color::CYAN,
                            ))
                            .wrap(),
                        );
                    }
                }
            }
        });
    ui.add_space(6.0);
}

fn show_common_mistake_box(ui: &mut Ui, common_mistake: &str) {
    theme::pixel_box(ui, PixelBox::Red, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Cross, "KESALAHAN UMUM", 10.0, color::RED);
        ui.add_space(2.0);
        ui.add(egui::Label::new(theme::vt_text(common_mistake, 19.5, color::CREAM)).wrap());
    });
    ui.add_space(6.0);
}

fn show_scroll_references(ui: &mut Ui, refs: &[ContentReference], mode: LearningMode) {
    if refs.is_empty() {
        return;
    }
    let ordered = sorted_references_for_mode(refs, mode);
    sprites::icon_pixel_label(
        ui,
        UiIcon::Sparkle,
        "REFERENSI GRATIS TERVERIFIKASI",
        10.0,
        color::GOLD,
    );
    ui.add_space(4.0);
    for r in ordered {
        show_reference_item(ui, r);
        ui.add_space(4.0);
    }
    ui.add_space(2.0);
}

fn render_worked_steps_list(ui: &mut Ui, steps: &[String]) {
    let font_id = match theme::current_reading_font() {
        ReadingFont::Comfortable => {
            FontId::new(15.0, FontFamily::Name(theme::FONT_READABLE.into()))
        }
        ReadingFont::Retro => FontId::new(19.0, FontFamily::Name(theme::FONT_VT.into())),
    };

    for (idx, step) in steps.iter().enumerate() {
        if idx > 0 {
            ui.add_space(4.0);
        }
        let trimmed = step.trim();
        let mut job = LayoutJob::default();
        if let Some(rest) = trimmed.strip_prefix("Hasil:") {
            job.append(
                "Hasil:",
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color: color::GREEN,
                    ..Default::default()
                },
            );
            job.append(
                theme::sanitize_display_text(rest).as_ref(),
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color: color::CREAM,
                    ..Default::default()
                },
            );
        } else if let Some((prefix, rest)) = trimmed.split_once(':') {
            if prefix.starts_with("Langkah ") {
                job.append(
                    &format!("{prefix}:"),
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: color::CYAN,
                        ..Default::default()
                    },
                );
                job.append(
                    theme::sanitize_display_text(rest).as_ref(),
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: color::CREAM,
                        ..Default::default()
                    },
                );
            } else {
                job.append(
                    &format!("{}. ", idx + 1),
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: color::CYAN,
                        ..Default::default()
                    },
                );
                job.append(
                    theme::sanitize_display_text(trimmed).as_ref(),
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: color::CREAM,
                        ..Default::default()
                    },
                );
            }
        } else {
            job.append(
                &format!("{}. ", idx + 1),
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color: color::CYAN,
                    ..Default::default()
                },
            );
            job.append(
                theme::sanitize_display_text(trimmed).as_ref(),
                0.0,
                TextFormat {
                    font_id: font_id.clone(),
                    color: color::CREAM,
                    ..Default::default()
                },
            );
        }
        ui.add(egui::Label::new(job).wrap());
    }
}

/// Judul topik ringkas yang aman pada batas kata UTF-8 untuk tombol prasyarat `320–360 dp`.
fn short_topic_title(topic_num: u32) -> String {
    let Some(topic) = dungeon_data::roadmap::topic_by_number(topic_num) else {
        return format!("Topik {topic_num}");
    };
    let raw = topic.name.trim();
    let candidate = raw
        .split(": ")
        .next()
        .unwrap_or(raw)
        .split(", ")
        .next()
        .unwrap_or(raw)
        .trim();
    truncate_words_utf8(candidate, 24)
}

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
    while matches!(out.chars().last(), Some(',' | ';' | ':' | '(' | '-' | '—' | '&')) {
        out.pop();
    }
    out = out.trim_end().to_string();
    out.push('…');
    out
}

/// Baris chip prasyarat terbungkus yang terukur terhadap `row_max_w` (bukan sisa baris
/// parsial `horizontal_wrapped`) agar selalu `>= 48 dp` dan bebas overflow di `320–360 dp`.
fn render_prerequisite_chips(
    ui: &mut Ui,
    current_topic_id: &str,
    prerequisites: &[u32],
    beginner_prefix: bool,
    salt_tag: &str,
) -> Option<u32> {
    let row_max_w = ui.available_width().max(theme::TOUCH_MIN);
    let mut picked: Option<u32> = None;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for &prereq_id in prerequisites {
            let short_title = short_topic_title(prereq_id);
            let label = if beginner_prefix {
                format!("Buka T{prereq_id}: {short_title}")
            } else {
                format!("T{prereq_id}: {short_title}")
            };
            if render_wrapped_prereq_chip(
                ui,
                (salt_tag, current_topic_id, prereq_id),
                &label,
                row_max_w,
            )
            .clicked()
            {
                picked = Some(prereq_id);
            }
        }
    });

    picked
}

fn render_wrapped_prereq_chip(
    ui: &mut Ui,
    id_salt: (&str, &str, u32),
    label: &str,
    row_max_w: f32,
) -> egui::Response {
    let pad_x = 10.0_f32;
    let pad_y = 8.0_f32;
    let icon_size = 14.0_f32;
    let icon_gap = 6.0_f32;
    let max_chip_w = row_max_w.max(theme::TOUCH_MIN);
    let max_text_w = (max_chip_w - pad_x * 2.0 - icon_size - icon_gap).max(32.0);

    let font_id = match theme::current_reading_font() {
        ReadingFont::Comfortable => {
            FontId::new(13.5, FontFamily::Name(theme::FONT_READABLE.into()))
        }
        ReadingFont::Retro => FontId::new(18.0, FontFamily::Name(theme::FONT_VT.into())),
    };
    let clean = theme::sanitize_display_text(label).into_owned();
    let galley = ui.painter().layout(clean, font_id, color::CYAN, max_text_w);
    let content_w = icon_size + icon_gap + galley.size().x;
    let content_h = galley.size().y.max(icon_size);

    let desired_w = (pad_x * 2.0 + content_w)
        .max(theme::TOUCH_MIN)
        .min(max_chip_w);
    let desired_h = (pad_y * 2.0 + content_h).max(theme::TOUCH_MIN);

    let (_, rect) = ui.allocate_space(Vec2::new(desired_w, desired_h));
    let chip_id = ui.scope_id().with(id_salt);
    let resp = ui.interact(rect, chip_id, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let is_pressed = resp.is_pointer_button_down_on();
        let fill = if is_pressed {
            color::PANEL_DARK
        } else if resp.hovered() {
            color::PANEL_LIGHT
        } else {
            color::PANEL_INNER
        };
        let border = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            color::CYAN
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, border),
            StrokeKind::Inside,
        );

        let start_x = (rect.center().x - content_w * 0.5).max(rect.left() + pad_x);
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        sprites::draw_ui_icon(painter, icon_rect, UiIcon::Scroll, color::CYAN);
        let text_pos = Pos2::new(
            icon_rect.right() + icon_gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, color::CYAN);
    }

    resp
}

/// Tampilkan satu entri referensi belajar gratis dengan lencana tingkat
/// (`Pemula` hijau / `Lanjutan` emas) yang bebas overflow pada layar 320–360 dp.
/// Dipakai bersama oleh `scroll.rs` dan `lesson.rs`.
pub fn show_reference_item(ui: &mut Ui, r: &ContentReference) {
    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if let Some(level) = r.level {
                let (badge_label, bg, fg) = match level {
                    ReferenceLevel::Pemula => ("PEMULA", color::GREEN_BOX_BG, color::GREEN),
                    ReferenceLevel::Lanjutan => ("LANJUTAN", color::GOLD_BOX_BG, color::GOLD),
                };
                egui::Frame::default()
                    .fill(bg)
                    .stroke(Stroke::new(1.5, fg))
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(theme::pixel_text(badge_label, 8.0, fg));
                    });
                ui.add_space(3.0);
            }
            ui.add(egui::Label::new(theme::vt_text(&r.label, 18.5, color::CREAM)).wrap());
            if let Some(url) = r.url.as_deref() {
                let trimmed = url.trim();
                if !trimmed.is_empty() {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(theme::mono_text(trimmed, 11.5, color::CYAN)).wrap());
                }
            }
        });
}

/// Memeriksa apakah string `raw` mengenali salah satu dari 12 `SliderLabKind`
/// (mengikuti aturan alias `dungeon_core::labs_engine::normalize_lab_id`,
/// namun mengembalikan `None` untuk string kosong / tak dikenal).
pub fn try_resolve_slider_lab_kind(raw: &str) -> Option<SliderLabKind> {
    let clean: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .collect();
    if clean.is_empty() {
        return None;
    }
    let known = clean.contains("neuron")
        || clean.contains("relu")
        || clean.contains("sigmoid")
        || clean.contains("softmax")
        || clean.contains("quant")
        || clean.contains("latency")
        || clean.contains("latensi")
        || clean.contains("explog")
        || clean.contains("log")
        || clean.contains("exp")
        || clean.contains("svd")
        || clean.contains("rank")
        || clean.contains("grad")
        || clean.contains("overfit")
        || clean.contains("reg")
        || clean.contains("earlystop")
        || clean.contains("lora")
        || clean.contains("qlora")
        || clean.contains("vram")
        || clean.contains("rl")
        || clean.contains("slime")
        || clean.contains("grid")
        || clean.contains("diffus")
        || clean.contains("denois")
        || clean.contains("sampl")
        || clean.contains("temp")
        || clean.contains("llm");
    if known {
        Some(normalize_lab_id(raw))
    } else {
        None
    }
}

/// Render mini-lab interaktif secara inline (dipakai bersama oleh `scroll.rs`
/// dan halaman Rumus di `lesson.rs`). Mendukung SELURUH **12 `SliderLabKind`**
/// dan **7 `SandboxKind`** dalam mode eksplorasi bebas.
pub fn show_mini_lab_inline(kind: &str, scroll: &mut ScrollUi, ui: &mut Ui) {
    show_mini_lab_inline_with_config(kind, None, None, scroll, ui);
}

/// Render mini-lab atau `LessonVisual::InteractiveLab` dengan judul/konfigurasi
/// opsional untuk seluruh 12 slider lab + 7 predict sandbox.
pub fn show_mini_lab_inline_with_config(
    kind: &str,
    title: Option<&str>,
    config: Option<&serde_json::Value>,
    scroll: &mut ScrollUi,
    ui: &mut Ui,
) {
    let custom_title = title.map(str::trim).filter(|s| !s.is_empty());
    let cfg_map = param_map_from_value(config);

    // 1. Cek 7 Predict Sandbox terlebih dahulu (agar nama seperti `regression-mse`
    //    tidak tertangkap oleh alias `reg` pada slider lab `overfit`).
    if let Some(sb_kind) = SandboxKind::parse(kind) {
        let key = if config.is_some() || custom_title.is_some() {
            format!("cfg:{}:{}", sb_kind.as_str(), custom_title.unwrap_or(""))
        } else {
            sb_kind.as_str().to_string()
        };
        let state = scroll
            .sandbox_states
            .entry(key)
            .or_insert_with(|| {
                SandboxState::from_activity(sb_kind, cfg_map, custom_title.unwrap_or(""))
            });
        ui.push_id(("inline_sandbox", sb_kind.as_str(), custom_title.unwrap_or("")), |ui| {
            ui.add_space(4.0);
            if let Some(t) = custom_title {
                sprites::icon_pixel_label(ui, UiIcon::Flask, t, 10.0, color::GOLD);
            }
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Eksperimen bebas (Tanpa XP · Tidak menghalangi progres)",
                    17.0,
                    color::MUTED,
                ))
                .wrap(),
            );
            ui.add_space(4.0);
            theme::pixel_box(ui, PixelBox::Normal, |ui| {
                interactive_engines::show_sandbox_free_explore(ui, state);
            });
        });
        return;
    }

    // 2. Cek seluruh 12 Slider Lab (canonical id & alias v2.1.0).
    if let Some(sl_kind) = try_resolve_slider_lab_kind(kind) {
        let key = if config.is_some() || custom_title.is_some() {
            format!("cfg:{}:{}", sl_kind.as_str(), custom_title.unwrap_or(""))
        } else {
            sl_kind.as_str().to_string()
        };
        let state = scroll
            .slider_states
            .entry(key)
            .or_insert_with(|| {
                SliderLabState::from_activity(sl_kind.as_str(), cfg_map, custom_title.unwrap_or(""))
            });
        if let Some(t) = custom_title {
            ui.add_space(4.0);
            sprites::icon_pixel_label(ui, UiIcon::Sparkle, t, 9.5, color::CYAN);
        }
        slider_labs::show_slider_lab_free_explore(ui, state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_no_horizontal_overflow(
        shapes: &[egui::epaint::ClippedShape],
        screen_w: f32,
        label: &str,
    ) {
        fn walk(shape: &egui::Shape, screen_w: f32, errs: &mut Vec<String>) {
            match shape {
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, screen_w, errs);
                    }
                }
                egui::Shape::Text(ts) => {
                    let r = ts.visual_bounding_rect();
                    if r.width() > 0.5 && (r.left() < -1.0 || r.right() > screen_w + 1.0) {
                        errs.push(format!(
                            "{:?} rect=[{:.1}..{:.1}]",
                            ts.galley.text(),
                            r.left(),
                            r.right()
                        ));
                    }
                }
                _ => {}
            }
        }
        let mut errs = Vec::new();
        for cs in shapes {
            walk(&cs.shape, screen_w, &mut errs);
        }
        assert!(
            errs.is_empty(),
            "{label} had horizontal overflow at {screen_w}dp:\n{}",
            errs.join("\n")
        );
    }

    #[test]
    fn resolves_all_12_slider_labs_and_7_sandboxes_without_collision() {
        for kind in SliderLabKind::ALL {
            assert!(
                SandboxKind::parse(kind.as_str()).is_none(),
                "slider lab {} must not collide with SandboxKind",
                kind.as_str()
            );
            assert_eq!(try_resolve_slider_lab_kind(kind.as_str()), Some(kind));
        }
        for kind in SandboxKind::ALL {
            assert_eq!(SandboxKind::parse(kind.as_str()), Some(kind));
        }
        assert!(try_resolve_slider_lab_kind("").is_none());
        assert!(try_resolve_slider_lab_kind("unknown_xyz_lab").is_none());
    }

    #[test]
    fn scroll_and_all_19_inline_labs_render_cleanly_at_320dp_and_360dp() {
        let ctx = Context::default();
        theme::install_theme(&ctx);

        for width in [320.0_f32, 360.0_f32] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 780.0),
                )),
                ..Default::default()
            };
            let mut app = App::new();
            app.set_safe_insets(32.0, 24.0);

            // Topik lintas lantai inti (1–5) + Lantai 7 DLC (termasuk semua mini-lab & referensi Pemula/Lanjutan).
            for topic_id in [
                "topic-1", "topic-12", "topic-16", "topic-19", "topic-20", "topic-29", "topic-30",
                "topic-32", "topic-33", "topic-34",
            ] {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    assert!(show_scroll(&mut app, ui.ctx(), topic_id));
                });
                out.textures_delta.clear();
                assert_no_horizontal_overflow(&out.shapes, width, &format!("scroll {topic_id}"));
            }

            // Seluruh 12 slider lab + 7 predict sandbox via show_mini_lab_inline.
            let mut scroll_ui = ScrollUi::default();
            for kind in SliderLabKind::ALL {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        show_mini_lab_inline(kind.as_str(), &mut scroll_ui, ui);
                    });
                });
                out.textures_delta.clear();
                assert_no_horizontal_overflow(
                    &out.shapes,
                    width,
                    &format!("slider_free {}", kind.as_str()),
                );
            }
            for kind in SandboxKind::ALL {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        show_mini_lab_inline(kind.as_str(), &mut scroll_ui, ui);
                    });
                });
                out.textures_delta.clear();
                assert_no_horizontal_overflow(
                    &out.shapes,
                    width,
                    &format!("sandbox_free {}", kind.as_str()),
                );
            }
            assert_eq!(scroll_ui.slider_states.len(), 12);
            assert_eq!(scroll_ui.sandbox_states.len(), 7);
        }
    }

    #[test]
    fn scroll_floor7_arcane_motes_and_progress_bar_respect_minimal_and_360dp() {
        use dungeon_core::state::PerformanceMode;

        let ctx = Context::default();
        theme::install_theme(&ctx);
        let mut app = App::new();
        app.set_safe_insets(28.0, 20.0);

        for (reduce_motion, label) in [(false, "balanced"), (true, "minimal")] {
            for height in [780.0_f32, 640.0_f32] {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(360.0, height),
                    )),
                    time: Some(1.5),
                    ..Default::default()
                };
                for topic_id in ["topic-1", "topic-29", "topic-34"] {
                    let mut out = ctx.run_ui(input.clone(), |ui| {
                        let _ = app.motion.begin_frame(
                            ui.ctx(),
                            1,
                            reduce_motion,
                            PerformanceMode::Auto,
                        );
                        assert!(show_scroll(&mut app, ui.ctx(), topic_id));
                    });
                    out.textures_delta.clear();
                    assert_no_horizontal_overflow(
                        &out.shapes,
                        360.0,
                        &format!("scroll {topic_id} {label} 360x{height}"),
                    );
                }
            }
        }
    }

    fn collect_text_entries(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                egui::Shape::Text(ts) => {
                    out.push((ts.galley.text().to_string(), ts.visual_bounding_rect()));
                }
                _ => {}
            }
        }
        let mut out = Vec::new();
        for cs in shapes {
            walk(&cs.shape, &mut out);
        }
        out
    }

    fn simulate_click_at(
        ctx: &Context,
        app: &mut App,
        topic_id: &str,
        pos: Pos2,
        screen: Vec2,
    ) {
        let down = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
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
        let mut out1 = ctx.run_ui(down, |ui| {
            let _ = show_scroll(app, ui.ctx(), topic_id);
        });
        out1.textures_delta.clear();

        let up = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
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
        let mut out2 = ctx.run_ui(up, |ui| {
            let _ = show_scroll(app, ui.ctx(), topic_id);
        });
        out2.textures_delta.clear();
    }

    fn run_scroll_settled(
        ctx: &Context,
        app: &mut App,
        topic_id: &str,
        input: &egui::RawInput,
    ) -> egui::FullOutput {
        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_scroll(app, ui.ctx(), topic_id));
        });
        out.textures_delta.clear();
        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_scroll(app, ui.ctx(), topic_id));
        });
        out.textures_delta.clear();
        out
    }

    #[test]
    fn scroll_three_learning_modes_zero_overflow_at_360x780_and_360x640() {
        let ctx = Context::default();
        theme::install_theme(&ctx);

        let topics = [
            "topic-1", "topic-5", "topic-12", "topic-16", "topic-19", "topic-30", "topic-33",
            "topic-34",
        ];

        for mode in LearningMode::ALL {
            for (w, h) in [(360.0_f32, 780.0_f32), (360.0_f32, 640.0_f32), (320.0_f32, 640.0_f32)] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                    ..Default::default()
                };
                let mut app = App::new();
                app.set_safe_insets(32.0, 24.0);
                app.set_learning_mode(mode);

                for topic_id in topics {
                    let out = run_scroll_settled(&ctx, &mut app, topic_id, &input);
                    assert!(
                        !collect_text_entries(&out.shapes).is_empty(),
                        "scroll {topic_id} {mode:?} must paint text shapes"
                    );
                    assert_no_horizontal_overflow(
                        &out.shapes,
                        w,
                        &format!("scroll {topic_id} {mode:?} {w}x{h}"),
                    );
                }

                // Uji juga dengan kartu detail simbol terbuka pada topic-16 (`qkv_attention`).
                app.scroll.last_topic_id = "topic-16".to_string();
                app.scroll.active_symbol_id = Some("qkv_attention".to_string());
                let out = run_scroll_settled(&ctx, &mut app, "topic-16", &input);
                assert_no_horizontal_overflow(
                    &out.shapes,
                    w,
                    &format!("scroll topic-16 sym-open {mode:?} {w}x{h}"),
                );
            }
        }
    }

    #[test]
    fn scroll_beginner_renders_plain_translations_worked_steps_and_prereq_jump_resets_symbol() {
        use crate::app::Dialog;

        let ctx = Context::default();
        theme::install_theme(&ctx);
        let screen = Vec2::new(360.0, 3600.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
            ..Default::default()
        };

        let mut app = App::new();
        app.set_safe_insets(24.0, 16.0);
        app.set_learning_mode(LearningMode::Beginner);
        app.dialog = Some(Dialog::Scroll {
            topic_id: "topic-16".to_string(),
        });

        let out = run_scroll_settled(&ctx, &mut app, "topic-16", &input);
        assert_no_horizontal_overflow(&out.shapes, 360.0, "scroll beginner topic-16 tall");

        let entries = collect_text_entries(&out.shapes);
        let all_text: String = entries
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n");

        assert!(all_text.contains("KENAPA INI PENTING?"), "missing why_it_matters header");
        assert!(all_text.contains("ANALOGI SEHARI-HARI"), "missing everyday_analogy header");
        assert!(all_text.contains("PRASYARAT SEBELUMNYA"), "missing prerequisites header");
        assert!(all_text.contains("Buka T4:"), "missing prerequisite button Buka T4");
        assert!(all_text.contains("-> "), "missing beginner formula translation");
        assert!(
            all_text.contains("CONTOH PENGERJAAN (LANGKAH PELAN)"),
            "missing worked_steps header"
        );
        assert!(all_text.contains("Langkah 1:"), "missing numbered worked_steps");
        assert!(all_text.contains("DEKODER SIMBOL"), "missing beginner symbol decoder");

        // Pastikan tombol prasyarat "Buka T4:" melompat ke scroll topic-4.
        let prereq_pos = entries
            .iter()
            .find(|(t, _)| t.contains("Buka T4:"))
            .map(|(_, r)| r.center())
            .expect("Buka T4 button rect must exist");
        // Set active_symbol_id sebelum pindah topik agar bisa memastikan reset otomatis.
        app.scroll.active_symbol_id = Some("softmax".to_string());
        simulate_click_at(&ctx, &mut app, "topic-16", prereq_pos, screen);
        assert_eq!(
            app.dialog,
            Some(Dialog::Scroll {
                topic_id: "topic-4".to_string()
            }),
            "clicking Buka T4 must jump to topic-4 scroll"
        );

        // Render topic-4: last_topic_id diperbarui dan active_symbol_id dibersihkan.
        let _out_next = run_scroll_settled(&ctx, &mut app, "topic-4", &input);
        assert_eq!(app.scroll.last_topic_id, "topic-4");
        assert!(
            app.scroll.active_symbol_id.is_none(),
            "switching scroll topic must clear active_symbol_id"
        );
    }

    #[test]
    fn scroll_expert_renders_cheat_sheet_nuances_and_sorts_references_lanjutan_first() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let screen = Vec2::new(360.0, 3600.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
            ..Default::default()
        };

        // Topik 5 (Kalkulus) memiliki 2 referensi Pemula & 2 referensi Lanjutan + simbol ∇/η/θ.
        let mut app = App::new();
        app.set_safe_insets(24.0, 16.0);

        // 1. Mode Beginner: PEMULA muncul sebelum LANJUTAN.
        app.set_learning_mode(LearningMode::Beginner);
        let out_beg = run_scroll_settled(&ctx, &mut app, "topic-5", &input);
        let entries_beg = collect_text_entries(&out_beg.shapes);
        let beg_first_pemula = entries_beg
            .iter()
            .filter(|(t, _)| t == "PEMULA")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        let beg_first_lanjutan = entries_beg
            .iter()
            .filter(|(t, _)| t == "LANJUTAN")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        assert!(
            beg_first_pemula.is_finite() && beg_first_lanjutan.is_finite(),
            "both PEMULA and LANJUTAN badges must render"
        );
        assert!(
            beg_first_pemula < beg_first_lanjutan,
            "Beginner mode must place PEMULA refs before LANJUTAN ({beg_first_pemula} vs {beg_first_lanjutan})"
        );

        // 2. Mode Expert: Expert Cheat Sheet + Nuansa Produksi + Dekoder lipat + LANJUTAN sebelum PEMULA!
        app.set_learning_mode(LearningMode::Expert);
        let out_exp = run_scroll_settled(&ctx, &mut app, "topic-5", &input);
        assert_no_horizontal_overflow(&out_exp.shapes, 360.0, "scroll expert topic-5 tall");

        let entries_exp = collect_text_entries(&out_exp.shapes);
        let all_exp: String = entries_exp
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all_exp.contains("EXPERT CHEAT SHEET"), "missing Expert Cheat Sheet");
        assert!(
            all_exp.contains("NUANSA PRODUKSI & EDGE CASE"),
            "missing Production Nuances"
        );
        assert!(
            all_exp.contains("Dekoder Simbol ("),
            "Expert mode must show collapsible Symbol Decoder toggle"
        );
        assert!(
            !all_exp.contains("ANALOGI SEHARI-HARI"),
            "Expert mode must not show Beginner analogy box"
        );

        let exp_first_lanjutan = entries_exp
            .iter()
            .filter(|(t, _)| t == "LANJUTAN")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        let exp_first_pemula = entries_exp
            .iter()
            .filter(|(t, _)| t == "PEMULA")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        assert!(
            exp_first_lanjutan.is_finite() && exp_first_pemula.is_finite(),
            "both LANJUTAN and PEMULA badges must render in Expert mode"
        );
        assert!(
            exp_first_lanjutan < exp_first_pemula,
            "Expert mode must place LANJUTAN refs before PEMULA ({exp_first_lanjutan} vs {exp_first_pemula})"
        );
    }
}
