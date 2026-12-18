//! Pemain chunk pelajaran (`LessonChunkPlayer.tsx` v2, 2289 baris).
//!
//! Halaman berurutan: tujuan → istilah → adegan → tebakan (diacak) → [visual] →
//! langkah (interaktif dengan sorotan visual) → rumus (+ mini-lab inline bila
//! ada) → latihan (choice/fillNumber/order/match teracak) → kesalahan umum →
//! [tugas nyata + ringkasan] → selesai (+ tombol Chunk Berikutnya).
//!
//! Mendukung:
//! - `LessonUi::open` & `LessonUi::open_with_rng` (mengacak Choice/Order/Match/Guess).
//! - Sorotan istilah glosarium inline (`tokenize_text_with_glossary_terms`) ramah sentuh.
//! - Painter grafis `egui::Painter` untuk semua 5 jenis `LessonVisual`
//!   (`Bars`, `DotGrid`, `LinePlot`, `MatrixGrid`, `CodeBlock`).
//! - Mini-lab interaktif tertanam langsung di halaman Rumus via
//!   `scroll::show_mini_lab_inline`.
//! - Navigasi antar-chunk (stepper atas + tombol "Chunk Berikutnya") untuk
//!   seluruh 128 chunk (109 topik + 19 quest Menara Master).

use std::collections::BTreeMap;

use dungeon_core::{
    lesson_engine::{
        evaluate_fill_number, evaluate_match_attempt, evaluate_order_attempt, format_bar_value,
        format_matrix_cell, get_lesson_chunk_by_id, is_chunk_complete, prepare_match_right_options,
        shuffle_choice_options, shuffle_order_items, tokenize_text_with_glossary_terms,
        GlossarySegmentKind, MatchEvaluation, OrderEvaluation, PreparedMatchRightOption,
        ShuffledChoiceOption, ShuffledOrderItem,
    },
    reducer::Action,
    rng::XorShift64,
};
use dungeon_data::lessons::{
    BarsItem, DotGridGroup, LessonChunk, LessonPracticeActivity, LessonTerm, LessonVisual, LineDef,
    MatrixDef,
};
use egui::{
    text::LayoutJob, Align2, Color32, Context, FontFamily, FontId, Pos2, Rect, Shape, Stroke,
    StrokeKind, TextFormat, Ui, Vec2,
};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        dialogs::scroll,
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Palet warna kontras tinggi (ramah buta warna bila dipadu penanda bentuk)
/// untuk grafik batang & dotGrid di atas latar `#0d0a1a`.
const VISUAL_PALETTE: [Color32; 6] = [
    color::CYAN,
    color::GOLD,
    color::GREEN,
    color::ORANGE,
    color::PURPLE,
    color::RED,
];

#[derive(Clone)]
enum PracticeState {
    Choice {
        shuffled: Vec<ShuffledChoiceOption>,
        selected: Option<usize>,
    },
    Fill {
        input: String,
        result: Option<bool>,
        invalid_hint: bool,
    },
    Order {
        shuffled: Vec<ShuffledOrderItem>,
        /// Indeks ke dalam `shuffled` sesuai urutan ketukan pemain.
        picked: Vec<usize>,
        result: Option<OrderEvaluation>,
    },
    Match {
        rights: Vec<PreparedMatchRightOption>,
        picks: BTreeMap<usize, String>,
        active_left: Option<usize>,
        result: Option<MatchEvaluation>,
    },
}

pub struct LessonUi {
    pub chunk_id: String,
    pub page: usize,
    pub guess_selected: Option<usize>,
    guess_options: Vec<ShuffledChoiceOption>,
    practice: BTreeMap<String, PracticeState>,
    pub summary_text: String,
    pub completed: bool,
    /// Indeks langkah aktif pada halaman Langkah (menyorot elemen visual terkait).
    active_step: usize,
    /// Istilah glosarium yang sedang dibuka definisinya lewat ketukan layar sentuh.
    active_glossary: Option<LessonTerm>,
}

impl LessonUi {
    /// Buka chunk pelajaran dengan seed deterministik dari `chunk_id`
    /// (tetap mengacak seluruh latihan agar tidak pernah muncul dalam urutan solusi).
    pub fn open(chunk_id: &str) -> Self {
        let mut rng = XorShift64::new(seed_from_chunk_id(chunk_id));
        Self::open_with_rng(chunk_id, &mut rng)
    }

    /// Buka chunk pelajaran dan acak seluruh latihan (`Guess`, `Choice`,
    /// `Order`, `Match`) menggunakan RNG aplikasi.
    pub fn open_with_rng(chunk_id: &str, rng: &mut XorShift64) -> Self {
        let mut guess_options = Vec::new();
        let mut practice = BTreeMap::new();

        if let Some(chunk) = get_lesson_chunk_by_id(chunk_id) {
            guess_options =
                shuffle_choice_options(&chunk.guess.options, chunk.guess.correct_index, rng);
            for activity in &chunk.practice {
                match activity {
                    LessonPracticeActivity::Choice {
                        id,
                        options,
                        correct_index,
                        ..
                    } => {
                        practice.insert(
                            id.clone(),
                            PracticeState::Choice {
                                shuffled: shuffle_choice_options(options, *correct_index, rng),
                                selected: None,
                            },
                        );
                    }
                    LessonPracticeActivity::FillNumber { id, .. } => {
                        practice.insert(
                            id.clone(),
                            PracticeState::Fill {
                                input: String::new(),
                                result: None,
                                invalid_hint: false,
                            },
                        );
                    }
                    LessonPracticeActivity::Order { id, items, .. } => {
                        practice.insert(
                            id.clone(),
                            PracticeState::Order {
                                shuffled: shuffle_order_items(items, rng),
                                picked: Vec::new(),
                                result: None,
                            },
                        );
                    }
                    LessonPracticeActivity::Match { id, pairs, .. } => {
                        practice.insert(
                            id.clone(),
                            PracticeState::Match {
                                rights: prepare_match_right_options(pairs, rng),
                                picks: BTreeMap::new(),
                                active_left: if pairs.is_empty() { None } else { Some(0) },
                                result: None,
                            },
                        );
                    }
                    LessonPracticeActivity::Unknown => {}
                }
            }
        }

        Self {
            chunk_id: chunk_id.to_string(),
            page: 0,
            guess_selected: None,
            guess_options,
            practice,
            summary_text: String::new(),
            completed: false,
            active_step: 0,
            active_glossary: None,
        }
    }

    /// Jumlah halaman untuk chunk ini (visual & tugas nyata opsional).
    fn page_count(chunk: &LessonChunk) -> usize {
        // 0: tujuan, 1: istilah, 2: adegan, 3: tebakan, [4: visual],
        // langkah, rumus (+ mini-lab), latihan, kesalahan umum,
        // [tugas nyata + ringkasan], selesai.
        let mut n = 9;
        if chunk.visual.is_some() {
            n += 1;
        }
        if chunk.real_task.is_some() {
            n += 1;
        }
        n
    }

    /// Indeks halaman Latihan untuk lompatan cepat dari halaman Selesai.
    fn practice_page_index(chunk: &LessonChunk) -> usize {
        if chunk.visual.is_some() {
            7
        } else {
            6
        }
    }
}

fn seed_from_chunk_id(chunk_id: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in chunk_id.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    if hash == 0 {
        0x9E3779B97F4A7C15
    } else {
        hash
    }
}

/// Informasi chunk bersaudara (dalam topik atau quest yang sama).
struct SiblingChunks {
    context_label: String,
    chunks: Vec<&'static LessonChunk>,
    current_index: usize,
}

fn find_sibling_chunks(chunk_id: &str) -> Option<SiblingChunks> {
    for file in dungeon_data::lessons::all_lesson_files() {
        for t in &file.topics {
            if let Some(pos) = t.chunks.iter().position(|c| c.chunk_id == chunk_id) {
                return Some(SiblingChunks {
                    context_label: format!("Topik {}", t.topic_id),
                    chunks: t.chunks.iter().collect(),
                    current_index: pos,
                });
            }
        }
        for q in &file.quests {
            if let Some(pos) = q.chunks.iter().position(|c| c.chunk_id == chunk_id) {
                return Some(SiblingChunks {
                    context_label: format!("Quest {}", q.quest_id.to_uppercase()),
                    chunks: q.chunks.iter().collect(),
                    current_index: pos,
                });
            }
        }
    }
    None
}

/// Simpan ringkasan yang sedang diketik sebelum berpindah chunk / menutup dialog.
fn flush_summary_if_needed(app: &mut App, lesson: &LessonUi) {
    let trimmed = lesson.summary_text.trim();
    if trimmed.is_empty() {
        return;
    }
    let already_saved = app
        .state
        .summaries
        .get(&lesson.chunk_id)
        .map(|s| s.as_str())
        .unwrap_or("");
    if already_saved != trimmed {
        app.apply(Action::SetChunkSummary {
            chunk_id: lesson.chunk_id.clone(),
            summary: trimmed.to_string(),
        });
    }
}

/// Gambar dialog pelajaran. Mengembalikan `true` bila dialog masih terbuka.
pub fn show_lesson(app: &mut App, ctx: &Context, lesson: &mut LessonUi) -> bool {
    let mut open = true;
    let chunk = get_lesson_chunk_by_id(&lesson.chunk_id);
    let title = chunk
        .map(|c| c.title.clone())
        .unwrap_or_else(|| "Pelajaran".to_string());
    let mut close_after = false;
    let mut switch_to_chunk: Option<String> = None;

    let vp_rect = ctx.viewport_rect();
    let vp_max_w = (vp_rect.width() - 16.0).clamp(260.0, 420.0);
    let scroll_max_h = (vp_rect.height() * 0.60).clamp(200.0, 520.0);

    egui::Window::new(theme::pixel_text(&title, 11.5, color::CREAM))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .max_width(vp_max_w)
        .open(&mut open)
        .show(ctx, |ui| {
            let max_w = app.dialog_max_width(ui).min(vp_max_w);
            ui.set_max_width(max_w);

            // Bilah stepper chunk ringkas di bagian atas modal ("Chunk X/N").
            show_chunk_stepper_bar(app, ui, lesson, &mut switch_to_chunk);
            ui.add_space(4.0);

            egui::ScrollArea::vertical()
                .id_salt(("lesson_body_scroll", lesson.chunk_id.as_str(), lesson.page))
                .auto_shrink([false, false])
                .max_height(scroll_max_h)
                .show(ui, |ui| {
                    show_lesson_body(app, ui, lesson, &mut switch_to_chunk);
                });

            ui.add_space(6.0);
            show_lesson_nav(app, ui, lesson, &mut close_after);
        });

    if let Some(next_id) = switch_to_chunk {
        flush_summary_if_needed(app, lesson);
        *lesson = LessonUi::open_with_rng(&next_id, &mut app.rng);
        app.play_sfx(SfxKind::Click);
    }

    if close_after {
        open = false;
    }
    if !open {
        flush_summary_if_needed(app, lesson);
    }
    open
}

fn show_chunk_stepper_bar(
    app: &mut App,
    ui: &mut Ui,
    lesson: &LessonUi,
    switch_to_chunk: &mut Option<String>,
) {
    let Some(siblings) = find_sibling_chunks(&lesson.chunk_id) else {
        return;
    };
    let total = siblings.chunks.len();
    let idx = siblings.current_index;
    let done_count = siblings
        .chunks
        .iter()
        .filter(|c| is_chunk_complete(c, &app.state.lesson_progress))
        .count();
    let cur_done = siblings
        .chunks
        .get(idx)
        .map(|c| is_chunk_complete(c, &app.state.lesson_progress))
        .unwrap_or(false);

    egui::Frame::default()
        .fill(color::DUNGEON)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if idx > 0 {
                    if let Some(prev) = siblings.chunks.get(idx - 1) {
                        if theme::pixel_icon_only_button(
                            ui,
                            UiIcon::Back,
                            &format!("Chunk sebelumnya: {}", prev.title),
                            color::PANEL,
                            color::CREAM,
                        )
                        .clicked()
                        {
                            *switch_to_chunk = Some(prev.chunk_id.clone());
                        }
                    }
                }
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        if cur_done {
                            sprites::paint_ui_icon(ui, UiIcon::Check, 14.0, color::GREEN);
                        } else {
                            sprites::paint_ui_icon(ui, UiIcon::Book, 14.0, color::GOLD);
                        }
                        ui.label(theme::pixel_text(
                            &format!("CHUNK {}/{}", idx + 1, total),
                            10.0,
                            color::GOLD,
                        ));
                    });
                    ui.label(theme::vt_text(
                        &format!(
                            "{} · {}/{} selesai",
                            siblings.context_label, done_count, total
                        ),
                        17.5,
                        color::MUTED,
                    ));
                });
                if idx + 1 < total {
                    if let Some(next) = siblings.chunks.get(idx + 1) {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::pixel_icon_only_button(
                                ui,
                                UiIcon::Play,
                                &format!("Chunk berikutnya: {}", next.title),
                                color::PANEL,
                                color::GOLD,
                            )
                            .clicked()
                            {
                                *switch_to_chunk = Some(next.chunk_id.clone());
                            }
                        });
                    }
                }
            });
        });
}

fn show_lesson_body(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    switch_to_chunk: &mut Option<String>,
) {
    let Some(chunk) = get_lesson_chunk_by_id(&lesson.chunk_id) else {
        sprites::icon_label(
            ui,
            UiIcon::Cross,
            "Chunk pelajaran tidak ditemukan.",
            21.0,
            color::RED,
        );
        return;
    };

    let has_visual = chunk.visual.is_some();
    let has_real = chunk.real_task.is_some();
    let page = lesson.page;
    let mut matched_terms: Vec<LessonTerm> = Vec::new();

    match page {
        0 => {
            sprites::icon_pixel_label(ui, UiIcon::Sparkle, "TUJUAN BELAJAR", 11.0, color::GOLD);
            ui.add_space(4.0);
            render_glossary_text(
                ui,
                &chunk.goal,
                &chunk.terms,
                &mut matched_terms,
                21.0,
                color::CREAM,
            );
            if let Some(ml) = &chunk.mini_lab {
                ui.add_space(6.0);
                theme::pixel_box(ui, PixelBox::Gold, |ui| {
                    sprites::icon_label(
                        ui,
                        UiIcon::Flask,
                        &format!(
                            "Dilengkapi Mini-Lab interaktif ({ml}) di halaman Rumus!"
                        ),
                        19.0,
                        color::GOLD,
                    );
                });
            }
        }
        1 => {
            sprites::icon_pixel_label(ui, UiIcon::Book, "ISTILAH KUNCI", 11.0, color::GOLD);
            ui.add_space(4.0);
            if chunk.terms.is_empty() {
                ui.label(theme::vt_text(
                    "Tidak ada istilah baru pada chunk ini.",
                    20.0,
                    color::MUTED,
                ));
            } else {
                for term in &chunk.terms {
                    theme::pixel_box(ui, PixelBox::Normal, |ui| {
                        ui.label(theme::pixel_text(&term.term, 10.5, color::CYAN));
                        ui.add_space(2.0);
                        ui.label(theme::vt_text(&term.plain, 20.0, color::CREAM));
                    });
                    ui.add_space(4.0);
                }
            }
        }
        2 => {
            sprites::icon_pixel_label(ui, UiIcon::Scroll, "ADEGAN", 11.0, color::GOLD);
            ui.add_space(4.0);
            for line in &chunk.scene {
                theme::pixel_box(ui, PixelBox::Normal, |ui| {
                    ui.label(theme::pixel_text(&line.who, 10.0, color::GOLD));
                    ui.add_space(2.0);
                    render_glossary_text(
                        ui,
                        &line.text,
                        &chunk.terms,
                        &mut matched_terms,
                        20.5,
                        color::CREAM,
                    );
                });
                ui.add_space(4.0);
            }
        }
        3 => show_guess(app, ui, lesson, chunk, &mut matched_terms),
        _ => {
            let mut p = page - 4;
            if has_visual {
                if p == 0 {
                    if let Some(visual) = &chunk.visual {
                        sprites::icon_pixel_label(ui, UiIcon::Eye, "VISUAL", 11.0, color::GOLD);
                        ui.add_space(4.0);
                        show_visual_with_highlights(ui, visual, &[]);
                    }
                    return;
                }
                p -= 1;
            }
            match p {
                0 => show_steps_page(app, ui, lesson, chunk, &mut matched_terms),
                1 => show_formula_page(app, ui, chunk, &mut matched_terms),
                2 => show_practice(app, ui, lesson, chunk, &mut matched_terms),
                3 => {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Cross,
                        "KESALAHAN UMUM",
                        11.0,
                        color::RED,
                    );
                    ui.add_space(4.0);
                    theme::pixel_box(ui, PixelBox::Red, |ui| {
                        render_glossary_text(
                            ui,
                            &chunk.common_mistake,
                            &chunk.terms,
                            &mut matched_terms,
                            20.5,
                            color::CREAM,
                        );
                    });
                }
                _ => {
                    let mut q = p - 4;
                    if has_real {
                        if q == 0 {
                            show_real_task(app, ui, lesson, chunk, &mut matched_terms);
                            show_page_glossary_bar(
                                app,
                                ui,
                                &matched_terms,
                                &mut lesson.active_glossary,
                            );
                            return;
                        }
                        q -= 1;
                    }
                    if q == 0 {
                        show_finish(app, ui, lesson, chunk, switch_to_chunk);
                    }
                }
            }
        }
    }

    show_page_glossary_bar(app, ui, &matched_terms, &mut lesson.active_glossary);
}

fn show_steps_page(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Book, "LANGKAH DEMI LANGKAH", 11.0, color::GOLD);
    ui.add_space(4.0);

    if chunk.steps.is_empty() {
        ui.label(theme::vt_text("Belum ada langkah.", 20.0, color::MUTED));
        return;
    }

    let max_idx = chunk.steps.len().saturating_sub(1);
    if lesson.active_step > max_idx {
        lesson.active_step = max_idx;
    }

    // Bila chunk memiliki visual, tampilkan visual interaktif dengan sorotan
    // sesuai langkah yang sedang dipilih pemain!
    if let Some(visual) = &chunk.visual {
        let active_hl = &chunk.steps[lesson.active_step].highlight;
        show_visual_with_highlights(ui, visual, active_hl);
        ui.add_space(6.0);
        ui.label(theme::vt_text(
            "Ketuk langkah di bawah untuk menyorot bagian visualnya:",
            18.5,
            color::MUTED,
        ));
        ui.add_space(4.0);
    }

    for (i, step) in chunk.steps.iter().enumerate() {
        let is_active = chunk.visual.is_some() && i == lesson.active_step;
        let box_style = if is_active {
            PixelBox::Gold
        } else {
            PixelBox::Normal
        };
        theme::pixel_box(ui, box_style, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::pixel_text(
                    &format!("LANGKAH {}", i + 1),
                    9.5,
                    if is_active { color::GOLD } else { color::CYAN },
                ));
                if chunk.visual.is_some() && !step.highlight.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let btn_label = if is_active {
                            "Disorot"
                        } else {
                            "Sorot Visual"
                        };
                        if theme::pixel_icon_chip(
                            ui,
                            if is_active { UiIcon::Check } else { UiIcon::Eye },
                            btn_label,
                            is_active,
                        )
                        .clicked()
                        {
                            lesson.active_step = i;
                            app.play_sfx(SfxKind::Click);
                        }
                    });
                }
            });
            ui.add_space(2.0);
            render_glossary_text(
                ui,
                &step.text,
                &chunk.terms,
                matched_terms,
                20.0,
                color::CREAM,
            );
        });
        ui.add_space(4.0);
    }
}

fn show_formula_page(
    app: &mut App,
    ui: &mut Ui,
    chunk: &LessonChunk,
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Sparkle, "RUMUS & INTISARI", 11.0, color::GOLD);
    ui.add_space(4.0);
    if let Some(ft) = &chunk.formula_title {
        ui.label(theme::vt_text(ft, 20.0, color::GOLD));
        ui.add_space(2.0);
    }
    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::GOLD))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_min_width((ui.available_width() - 4.0).max(120.0));
            for line in &chunk.formula.lines {
                ui.label(theme::mono_text(line, 15.0, color::CREAM));
            }
        });
    ui.add_space(6.0);
    ui.label(theme::pixel_text("DIBACA:", 9.5, color::CYAN));
    render_glossary_text(
        ui,
        &chunk.formula.read_aloud,
        &chunk.terms,
        matched_terms,
        19.5,
        color::MUTED,
    );

    // Tanamkan mini-lab interaktif langsung di halaman Rumus bila chunk memilikinya!
    if let Some(kind) = chunk.mini_lab.as_deref() {
        ui.add_space(8.0);
        scroll::show_mini_lab_inline(kind, &mut app.scroll, ui);
    }
}

fn show_guess(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Sparkle, "TEBAKAN PEMBUKA", 11.0, color::GOLD);
    ui.add_space(4.0);
    render_glossary_text(
        ui,
        &chunk.guess.question,
        &chunk.terms,
        matched_terms,
        21.0,
        color::CREAM,
    );
    ui.add_space(6.0);

    let selected = lesson.guess_selected;
    for (i, opt) in lesson.guess_options.iter().enumerate() {
        let chosen = selected == Some(i);
        let bg = if selected.is_some() {
            if chosen {
                if opt.is_correct {
                    color::GREEN_DARK
                } else {
                    color::RED_DARK
                }
            } else if opt.is_correct {
                color::GREEN_BOX_BG
            } else {
                color::DUNGEON
            }
        } else {
            color::DUNGEON
        };
        let label = format!("{}. {}", (b'A' + i as u8) as char, opt.text);
        if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
            && selected.is_none()
        {
            lesson.guess_selected = Some(i);
            app.play_sfx(if opt.is_correct {
                SfxKind::Attack
            } else {
                SfxKind::PlayerHit
            });
        }
        ui.add_space(4.0);
    }

    if let Some(i) = lesson.guess_selected {
        if let Some(opt) = lesson.guess_options.get(i) {
            ui.add_space(4.0);
            theme::pixel_box(
                ui,
                if opt.is_correct {
                    PixelBox::Green
                } else {
                    PixelBox::Red
                },
                |ui| {
                    sprites::icon_label(
                        ui,
                        if opt.is_correct {
                            UiIcon::Check
                        } else {
                            UiIcon::Cross
                        },
                        if opt.is_correct {
                            "Benar!"
                        } else {
                            "Belum tepat."
                        },
                        20.5,
                        if opt.is_correct {
                            color::GREEN
                        } else {
                            color::RED
                        },
                    );
                    ui.add_space(2.0);
                    render_glossary_text(
                        ui,
                        &chunk.guess.reveal,
                        &chunk.terms,
                        matched_terms,
                        19.5,
                        color::GOLD,
                    );
                },
            );
        }
    }
}

// ============================================================================
// SOROTAN GLOSARIUM INLINE (RAMAH LAYAR SENTUH)
// ============================================================================

fn active_glossary_font_id(vt_size: f32) -> FontId {
    match theme::current_reading_font() {
        ReadingFont::Comfortable => FontId::new(
            ((vt_size * 0.78) * 2.0).round() / 2.0,
            FontFamily::Name(theme::FONT_READABLE.into()),
        ),
        ReadingFont::Retro => FontId::new(vt_size, FontFamily::Name(theme::FONT_VT.into())),
    }
}

fn render_glossary_text(
    ui: &mut Ui,
    text: &str,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
    size: f32,
    base_color: Color32,
) {
    let segments = tokenize_text_with_glossary_terms(text, terms);
    let font_id = active_glossary_font_id(size);
    let mut job = LayoutJob::default();
    for seg in segments {
        match seg.kind {
            GlossarySegmentKind::Text => {
                job.append(
                    &seg.text,
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: base_color,
                        ..Default::default()
                    },
                );
            }
            GlossarySegmentKind::Term => {
                job.append(
                    &seg.text,
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        color: color::CYAN,
                        underline: Stroke::new(1.0, color::CYAN),
                        background: Color32::from_rgba_unmultiplied(0x3a, 0xc5, 0xeb, 26),
                        ..Default::default()
                    },
                );
                if let Some(entry) = seg.term_entry {
                    if !matched_terms.iter().any(|t| t.term == entry.term) {
                        matched_terms.push(entry);
                    }
                }
            }
        }
    }
    ui.label(job);
}

fn show_page_glossary_bar(
    app: &mut App,
    ui: &mut Ui,
    matched_terms: &[LessonTerm],
    active_glossary: &mut Option<LessonTerm>,
) {
    if matched_terms.is_empty() {
        return;
    }
    ui.add_space(8.0);
    sprites::icon_pixel_label(
        ui,
        UiIcon::Book,
        "GLOSARIUM (KETUK ISTILAH)",
        9.5,
        color::CYAN,
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for term in matched_terms {
            let is_open = active_glossary
                .as_ref()
                .map(|a| a.term == term.term)
                .unwrap_or(false);
            if theme::pixel_icon_chip(ui, UiIcon::Book, &term.term, is_open).clicked() {
                if is_open {
                    *active_glossary = None;
                } else {
                    *active_glossary = Some(term.clone());
                }
                app.play_sfx(SfxKind::Click);
            }
        }
    });
    if let Some(active) = active_glossary.clone() {
        if matched_terms.iter().any(|t| t.term == active.term) {
            ui.add_space(4.0);
            theme::pixel_box(ui, PixelBox::Normal, |ui| {
                sprites::icon_pixel_label(ui, UiIcon::Sparkle, &active.term, 10.0, color::CYAN);
                ui.add_space(2.0);
                ui.label(theme::vt_text(&active.plain, 19.5, color::CREAM));
            });
        }
    }
}

// ============================================================================
// PAINTER GRAFIS VISUAL PELAJARAN (`egui::Painter`)
// ============================================================================

fn show_visual_with_highlights(ui: &mut Ui, visual: &LessonVisual, highlights: &[String]) {
    match visual {
        LessonVisual::Bars { items } => paint_bars_visual(ui, items, highlights),
        LessonVisual::DotGrid {
            total,
            columns,
            groups,
        } => paint_dot_grid_visual(ui, *total, *columns, groups, highlights),
        LessonVisual::LinePlot { points, line } => {
            paint_line_plot_visual(ui, points, line.as_ref(), highlights)
        }
        LessonVisual::MatrixGrid { matrices } => paint_matrix_grid_visual(ui, matrices, highlights),
        LessonVisual::CodeBlock { lines } => paint_code_block_visual(ui, lines, highlights),
        LessonVisual::Unknown => {
            ui.label(theme::vt_text("Visual tidak dikenal.", 20.0, color::MUTED));
        }
    }
}

fn dim_color(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

fn lighten_color(c: Color32, delta: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r().saturating_add(delta),
        c.g().saturating_add(delta),
        c.b().saturating_add(delta),
        c.a(),
    )
}

/// 1. Diagram Batang (`Bars`): batang piksel berwarna, garis grid, label nilai `id-ID`.
fn paint_bars_visual(ui: &mut Ui, items: &[BarsItem], highlights: &[String]) {
    if items.is_empty() {
        return;
    }
    let max_val = items
        .iter()
        .map(|i| i.value.abs())
        .fold(0.0f64, f64::max)
        .max(1e-9);
    let any_hl = !highlights.is_empty();

    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            let track_w = (ui.available_width() - 4.0).max(160.0);
            for (idx, item) in items.iter().enumerate() {
                let is_hl = highlights.iter().any(|h| h == &item.id);
                let base_col = VISUAL_PALETTE[idx % VISUAL_PALETTE.len()];
                let bar_col = if any_hl && !is_hl {
                    dim_color(base_col, 95)
                } else {
                    base_col
                };

                ui.horizontal(|ui| {
                    ui.label(theme::vt_text(
                        &item.label,
                        19.0,
                        if is_hl { color::GOLD } else { color::CREAM },
                    ));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::mono_text(
                            &format_bar_value(item.value),
                            13.5,
                            if is_hl { color::GOLD } else { base_col },
                        ));
                    });
                });

                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(track_w, 22.0), egui::Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(rect, 0.0, color::DUNGEON);
                // Garis bantu 25%, 50%, 75%
                for frac in [0.25f32, 0.5, 0.75] {
                    let gx = rect.left() + rect.width() * frac;
                    painter.line_segment(
                        [Pos2::new(gx, rect.top()), Pos2::new(gx, rect.bottom())],
                        Stroke::new(1.0, color::PANEL_INNER),
                    );
                }
                let ratio = (item.value.abs() / max_val).clamp(0.0, 1.0) as f32;
                let fill_w = if item.value.abs() > 0.0 {
                    (rect.width() * ratio).max(6.0).min(rect.width())
                } else {
                    0.0
                };
                if fill_w > 0.0 {
                    let bar_rect = Rect::from_min_size(
                        rect.min + Vec2::new(1.0, 1.0),
                        Vec2::new((fill_w - 2.0).max(2.0), (rect.height() - 2.0).max(2.0)),
                    );
                    painter.rect_filled(bar_rect, 0.0, bar_col);
                    // Sorot piksel atas 4 px
                    let top_stripe = Rect::from_min_size(
                        bar_rect.min,
                        Vec2::new(bar_rect.width(), (bar_rect.height() * 0.25).min(4.0)),
                    );
                    painter.rect_filled(top_stripe, 0.0, lighten_color(bar_col, 35));
                }
                let stroke = if is_hl {
                    Stroke::new(2.0, color::GOLD)
                } else {
                    Stroke::new(1.0, color::BORDER_LIGHT)
                };
                painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
                ui.add_space(6.0);
            }
        });
}

/// Gambar penanda kelompok ramah buta warna (warna + bentuk berbeda).
fn paint_group_marker(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    group_idx: usize,
    fill: Color32,
    highlighted: bool,
) {
    match group_idx % 4 {
        0 => {
            painter.circle_filled(center, radius, fill);
        }
        1 => {
            painter.circle_filled(center, radius, fill);
            if radius >= 4.0 {
                painter.circle_stroke(center, radius * 0.52, Stroke::new(1.3, color::ABYSS));
            }
        }
        2 => {
            let pts = vec![
                Pos2::new(center.x, center.y - radius),
                Pos2::new(center.x + radius, center.y),
                Pos2::new(center.x, center.y + radius),
                Pos2::new(center.x - radius, center.y),
            ];
            painter.add(Shape::convex_polygon(pts, fill, Stroke::NONE));
        }
        _ => {
            let side = radius * 1.65;
            let sq = Rect::from_center_size(center, Vec2::splat(side));
            painter.rect_filled(sq, 0.0, fill);
            if radius >= 4.0 {
                painter.circle_filled(center, radius * 0.32, color::ABYSS);
            }
        }
    }
    if highlighted {
        painter.circle_stroke(center, radius + 1.5, Stroke::new(1.5, color::GOLD));
    }
}

/// 2. Grid Titik 2D (`DotGrid`): mendukung `subsetOf`, warna + bentuk ramah
///    buta warna, grid rapat (hingga 2000 titik), sorotan, dan legenda.
fn paint_dot_grid_visual(
    ui: &mut Ui,
    total: u32,
    columns: u32,
    groups: &[DotGridGroup],
    highlights: &[String],
) {
    let total_n = total as usize;
    if total_n == 0 {
        return;
    }
    let cols = columns.max(1) as usize;
    let rows = total_n.div_ceil(cols);

    // Petakan setiap titik -> (indeks kelompok utama, indeks sub-kelompok opsional).
    let mut dots: Vec<(usize, Option<usize>)> = vec![(0, None); total_n];
    let mut parent_ranges: BTreeMap<&str, (usize, usize, usize)> = BTreeMap::new(); // (start, end, next_subset_cursor)
    let mut cursor = 0usize;

    for (gi, g) in groups.iter().enumerate() {
        if g.subset_of.is_none() {
            let count = g.count as usize;
            let start = cursor.min(total_n);
            let end = (start + count).min(total_n);
            for slot in &mut dots[start..end] {
                slot.0 = gi;
            }
            parent_ranges.insert(g.id.as_str(), (start, end, start));
            cursor = end;
        }
    }
    for (gi, g) in groups.iter().enumerate() {
        if let Some(parent_id) = g.subset_of.as_deref() {
            if let Some((_, end, sub_cur)) = parent_ranges.get_mut(parent_id) {
                let take = (g.count as usize).min(end.saturating_sub(*sub_cur));
                let sub_start = *sub_cur;
                let sub_end = sub_start + take;
                for slot in &mut dots[sub_start..sub_end] {
                    slot.1 = Some(gi);
                }
                *sub_cur = sub_end;
            }
        }
    }

    let any_hl = !highlights.is_empty();

    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let avail_w = (ui.available_width() - 8.0).max(160.0);
            let cell = (avail_w / cols as f32).clamp(4.0, 24.0);
            let grid_w = cell * cols as f32;
            let grid_h = cell * rows as f32;

            let (canvas, _) = ui.allocate_exact_size(
                Vec2::new(avail_w.max(grid_w), grid_h + 6.0),
                egui::Sense::hover(),
            );
            let origin_x = canvas.left() + ((canvas.width() - grid_w) * 0.5).max(0.0);
            let origin_y = canvas.top() + 3.0;
            let painter = ui.painter();

            for (idx, &(primary_gi, subset_gi)) in dots.iter().enumerate() {
                let r = idx / cols;
                let c = idx % cols;
                let cx = origin_x + (c as f32 + 0.5) * cell;
                let cy = origin_y + (r as f32 + 0.5) * cell;

                let display_gi = subset_gi.unwrap_or(primary_gi);
                let base_col = VISUAL_PALETTE[display_gi % VISUAL_PALETTE.len()];

                let primary_hl = groups
                    .get(primary_gi)
                    .map(|g| highlights.iter().any(|h| h == &g.id))
                    .unwrap_or(false);
                let subset_hl = subset_gi
                    .and_then(|sgi| groups.get(sgi))
                    .map(|g| highlights.iter().any(|h| h == &g.id))
                    .unwrap_or(false);
                let is_hl = primary_hl || subset_hl;

                let col = if any_hl && !is_hl {
                    dim_color(base_col, 55)
                } else {
                    base_col
                };

                if cell >= 10.0 {
                    let radius = (cell * 0.36).clamp(3.0, 8.5);
                    paint_group_marker(
                        painter,
                        Pos2::new(cx, cy),
                        radius,
                        display_gi,
                        col,
                        any_hl && is_hl,
                    );
                } else {
                    // Grid rapat (32×32 atau 50×40): kotak piksel tajam & ringan.
                    let pad = if cell >= 6.0 { 1.0 } else { 0.6 };
                    let side = (cell - pad).max(2.0);
                    let rect = Rect::from_center_size(Pos2::new(cx, cy), Vec2::splat(side));
                    painter.rect_filled(rect, 0.0, col);
                    if any_hl && is_hl && cell >= 5.0 {
                        painter.rect_stroke(
                            rect,
                            0.0,
                            Stroke::new(1.0, color::GOLD),
                            StrokeKind::Outside,
                        );
                    }
                }
            }

            ui.add_space(6.0);
            // Legenda warna + bentuk
            ui.horizontal_wrapped(|ui| {
                for (gi, g) in groups.iter().enumerate() {
                    let col = VISUAL_PALETTE[gi % VISUAL_PALETTE.len()];
                    let is_hl = highlights.iter().any(|h| h == &g.id);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (swatch, _) =
                            ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                        paint_group_marker(
                            ui.painter(),
                            swatch.center(),
                            6.0,
                            gi,
                            col,
                            is_hl,
                        );
                        ui.label(theme::vt_text(
                            &format!("{} ({})", g.label, g.count),
                            18.0,
                            if is_hl { color::GOLD } else { color::CREAM },
                        ));
                    });
                }
            });
        });
}

fn is_line_point_highlighted(x: f64, highlights: &[String]) -> bool {
    for h in highlights {
        if let Some(rest) = h.strip_prefix('x') {
            if let Ok(target) = rest.parse::<f64>() {
                if (x - target).abs() < 1e-6 {
                    return true;
                }
            }
        }
    }
    false
}

/// 3. Grafik Garis & Titik 2D (`LinePlot`): sumbu X/Y, label skala, titik,
///    dan garis linear opsional `y = m*x + c` dengan `egui::Painter`.
fn paint_line_plot_visual(
    ui: &mut Ui,
    points: &[(f64, f64)],
    line: Option<&LineDef>,
    highlights: &[String],
) {
    if points.is_empty() && line.is_none() {
        return;
    }

    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;

    for &(x, y) in points {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    }
    if !min_x.is_finite() {
        min_x = 0.0;
        max_x = 5.0;
        min_y = 0.0;
        max_y = 5.0;
    }
    if let Some(l) = line {
        let y0 = l.m * min_x + l.c;
        let y1 = l.m * max_x + l.c;
        min_y = min_y.min(y0).min(y1);
        max_y = max_y.max(y0).max(y1);
    }
    let dx = (max_x - min_x).abs();
    let dy = (max_y - min_y).abs();
    let pad_x = if dx < 1e-9 { 1.0 } else { dx * 0.12 };
    let pad_y = if dy < 1e-9 { 1.0 } else { dy * 0.15 };
    let x0 = min_x - pad_x;
    let x1 = max_x + pad_x;
    let y0 = min_y - pad_y;
    let y1 = max_y + pad_y;

    let line_hl = highlights.iter().any(|h| h == "line");

    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            if let Some(l) = line {
                let sign = if l.c >= 0.0 { "+" } else { "-" };
                ui.label(theme::mono_text(
                    &format!(
                        "Garis: y = {}x {} {}",
                        format_matrix_cell(l.m),
                        sign,
                        format_matrix_cell(l.c.abs())
                    ),
                    13.5,
                    if line_hl { color::GOLD } else { color::CYAN },
                ));
                ui.add_space(2.0);
            }

            let canvas_w = (ui.available_width() - 4.0).max(200.0);
            let canvas_h = 200.0;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(canvas_w, canvas_h), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, color::ABYSS);

            let plot = Rect::from_min_max(
                Pos2::new(rect.left() + 44.0, rect.top() + 12.0),
                Pos2::new(rect.right() - 14.0, rect.bottom() - 26.0),
            );
            painter.rect_filled(plot, 0.0, color::DUNGEON);

            let map_x = |x: f64| -> f32 {
                plot.left() + ((x - x0) / (x1 - x0)) as f32 * plot.width()
            };
            let map_y = |y: f64| -> f32 {
                plot.bottom() - ((y - y0) / (y1 - y0)) as f32 * plot.height()
            };

            let tick_font = FontId::new(11.0, FontFamily::Monospace);

            // Grid 4×4 + label skala sumbu X & Y
            for step in 0..=4 {
                let frac = step as f64 / 4.0;
                let xv = x0 + (x1 - x0) * frac;
                let yv = y0 + (y1 - y0) * frac;
                let px = map_x(xv);
                let py = map_y(yv);
                painter.line_segment(
                    [Pos2::new(px, plot.top()), Pos2::new(px, plot.bottom())],
                    Stroke::new(1.0, color::PANEL_INNER),
                );
                painter.line_segment(
                    [Pos2::new(plot.left(), py), Pos2::new(plot.right(), py)],
                    Stroke::new(1.0, color::PANEL_INNER),
                );
                if step % 2 == 0 {
                    painter.text(
                        Pos2::new(px, plot.bottom() + 12.0),
                        Align2::CENTER_CENTER,
                        format_matrix_cell(xv),
                        tick_font.clone(),
                        color::MUTED,
                    );
                    painter.text(
                        Pos2::new(plot.left() - 6.0, py),
                        Align2::RIGHT_CENTER,
                        format_matrix_cell(yv),
                        tick_font.clone(),
                        color::MUTED,
                    );
                }
            }

            // Garis sumbu x = 0 dan y = 0 bila berada di dalam rentang
            if x0 <= 0.0 && 0.0 <= x1 {
                let zx = map_x(0.0);
                painter.line_segment(
                    [Pos2::new(zx, plot.top()), Pos2::new(zx, plot.bottom())],
                    Stroke::new(1.5, color::BORDER_LIGHT),
                );
            }
            if y0 <= 0.0 && 0.0 <= y1 {
                let zy = map_y(0.0);
                painter.line_segment(
                    [Pos2::new(plot.left(), zy), Pos2::new(plot.right(), zy)],
                    Stroke::new(1.5, color::BORDER_LIGHT),
                );
            }

            // Bingkai sumbu luar
            painter.line_segment(
                [plot.left_bottom(), plot.right_bottom()],
                Stroke::new(1.8, color::CREAM),
            );
            painter.line_segment(
                [plot.left_top(), plot.left_bottom()],
                Stroke::new(1.8, color::CREAM),
            );

            let clipped = painter.with_clip_rect(plot);

            // Garis fitted `y = mx + c` atau kurva penghubung titik
            if let Some(l) = line {
                let p_start = Pos2::new(map_x(x0), map_y(l.m * x0 + l.c));
                let p_end = Pos2::new(map_x(x1), map_y(l.m * x1 + l.c));
                let stroke_w = if line_hl { 3.2 } else { 2.2 };
                clipped.line_segment([p_start, p_end], Stroke::new(stroke_w, color::GOLD));
            } else if points.len() >= 2 {
                let mut sorted: Vec<(f64, f64)> = points.to_vec();
                sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
                for pair in sorted.windows(2) {
                    let a = Pos2::new(map_x(pair[0].0), map_y(pair[0].1));
                    let b = Pos2::new(map_x(pair[1].0), map_y(pair[1].1));
                    clipped.line_segment([a, b], Stroke::new(2.0, color::CYAN));
                }
            }

            // Titik data
            for &(px, py) in points {
                let pos = Pos2::new(map_x(px), map_y(py));
                let is_hl = is_line_point_highlighted(px, highlights);
                let radius = if is_hl { 6.0 } else { 4.2 };
                let fill = if is_hl { color::GOLD } else { color::GREEN };
                clipped.circle_filled(pos, radius, fill);
                clipped.circle_stroke(pos, radius, Stroke::new(1.5, color::ABYSS));
                if is_hl {
                    clipped.circle_stroke(pos, radius + 3.0, Stroke::new(1.5, color::GOLD));
                    let tag = format!("({}, {})", format_matrix_cell(px), format_matrix_cell(py));
                    let label_y = if pos.y - 14.0 > plot.top() + 8.0 {
                        pos.y - 14.0
                    } else {
                        pos.y + 14.0
                    };
                    painter.text(
                        Pos2::new(
                            pos.x.clamp(plot.left() + 30.0, plot.right() - 30.0),
                            label_y,
                        ),
                        Align2::CENTER_CENTER,
                        tag,
                        tick_font.clone(),
                        color::GOLD,
                    );
                }
            }
        });
}

fn is_matrix_cell_highlighted(
    matrix_id: &str,
    row0: usize,
    col0: usize,
    highlights: &[String],
) -> bool {
    let r1 = row0 + 1;
    let c1 = col0 + 1;
    for h in highlights {
        let Some((id, spec)) = h.split_once(':') else {
            continue;
        };
        if id != matrix_id {
            continue;
        }
        if let Some(rest) = spec.strip_prefix('r') {
            if let Some((r_str, c_str)) = rest.split_once('c') {
                if r_str.parse::<usize>().ok() == Some(r1)
                    && c_str.parse::<usize>().ok() == Some(c1)
                {
                    return true;
                }
            } else if rest.parse::<usize>().ok() == Some(r1) {
                return true;
            }
        } else if let Some(c_str) = spec.strip_prefix('c') {
            if c_str.parse::<usize>().ok() == Some(c1) {
                return true;
            }
        }
    }
    false
}

/// 4. Grid Matriks (`MatrixGrid`): sel berbingkai tajam dengan header baris/kolom
///    opsional, kurung matriks, dan sorotan sel/baris/kolom aktif.
fn paint_matrix_grid_visual(ui: &mut Ui, matrices: &[MatrixDef], highlights: &[String]) {
    for (mi, m) in matrices.iter().enumerate() {
        let n_rows = m.rows.len();
        let n_cols = m.rows.iter().map(|r| r.len()).max().unwrap_or(0);
        if n_rows == 0 || n_cols == 0 {
            continue;
        }
        let has_row_labels = m.row_labels.as_ref().map(|v| !v.is_empty()).unwrap_or(false);
        let has_col_labels = m.col_labels.as_ref().map(|v| !v.is_empty()).unwrap_or(false);

        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.label(theme::pixel_text(
                    &format!("MATRIKS {}", m.id),
                    10.0,
                    color::GOLD,
                ));
                ui.add_space(4.0);

                egui::ScrollArea::horizontal()
                    .id_salt(("matrix_grid_h", m.id.as_str(), mi))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let cell_font = FontId::new(13.5, FontFamily::Monospace);
                        let header_font = FontId::new(12.0, FontFamily::Proportional);

                        let row_hdr_w = if has_row_labels {
                            let max_chars = m
                                .row_labels
                                .as_ref()
                                .map(|v| v.iter().map(|s| s.chars().count()).max().unwrap_or(0))
                                .unwrap_or(0);
                            (max_chars as f32 * 7.2 + 16.0).clamp(72.0, 140.0)
                        } else {
                            0.0
                        };

                        let col_w = if has_col_labels {
                            let max_col_chars = m
                                .col_labels
                                .as_ref()
                                .map(|v| v.iter().map(|s| s.chars().count()).max().unwrap_or(0))
                                .unwrap_or(0);
                            (max_col_chars as f32 * 6.8 + 16.0).clamp(64.0, 128.0)
                        } else {
                            let max_val_chars = m
                                .rows
                                .iter()
                                .flat_map(|r| r.iter())
                                .map(|v| format_matrix_cell(*v).chars().count())
                                .max()
                                .unwrap_or(2);
                            (max_val_chars as f32 * 9.0 + 20.0).clamp(48.0, 88.0)
                        };

                        let hdr_h = if has_col_labels { 30.0 } else { 0.0 };
                        let cell_h = 30.0;
                        let bracket_pad = if !has_row_labels && !has_col_labels {
                            8.0
                        } else {
                            0.0
                        };
                        let total_w = row_hdr_w + (n_cols as f32 * col_w) + bracket_pad * 2.0;
                        let total_h = hdr_h + (n_rows as f32 * cell_h) + 4.0;

                        let (rect, _) = ui.allocate_exact_size(
                            Vec2::new(total_w, total_h),
                            egui::Sense::hover(),
                        );
                        let painter = ui.painter();
                        let grid_left = rect.left() + row_hdr_w + bracket_pad;
                        let grid_top = rect.top() + hdr_h + 2.0;

                        // Header kolom (bila ada)
                        if let Some(col_labels) = &m.col_labels {
                            for (ci, label) in col_labels.iter().take(n_cols).enumerate() {
                                let hr = Rect::from_min_size(
                                    Pos2::new(grid_left + ci as f32 * col_w, rect.top() + 2.0),
                                    Vec2::new(col_w, hdr_h),
                                );
                                painter.rect_filled(hr, 0.0, color::DUNGEON);
                                painter.rect_stroke(
                                    hr,
                                    0.0,
                                    Stroke::new(1.0, color::BORDER_LIGHT),
                                    StrokeKind::Inside,
                                );
                                painter.text(
                                    hr.center(),
                                    Align2::CENTER_CENTER,
                                    label,
                                    header_font.clone(),
                                    color::CYAN,
                                );
                            }
                        }

                        // Baris data + header baris (bila ada)
                        for (ri, row) in m.rows.iter().enumerate() {
                            let y = grid_top + ri as f32 * cell_h;
                            if let Some(row_labels) = &m.row_labels {
                                let label = row_labels.get(ri).map(|s| s.as_str()).unwrap_or("");
                                let rr = Rect::from_min_size(
                                    Pos2::new(rect.left(), y),
                                    Vec2::new(row_hdr_w, cell_h),
                                );
                                painter.rect_filled(rr, 0.0, color::DUNGEON);
                                painter.rect_stroke(
                                    rr,
                                    0.0,
                                    Stroke::new(1.0, color::BORDER_LIGHT),
                                    StrokeKind::Inside,
                                );
                                painter.text(
                                    Pos2::new(rr.left() + 6.0, rr.center().y),
                                    Align2::LEFT_CENTER,
                                    label,
                                    header_font.clone(),
                                    color::CYAN,
                                );
                            }
                            for (ci, &val) in row.iter().enumerate() {
                                let cr = Rect::from_min_size(
                                    Pos2::new(grid_left + ci as f32 * col_w, y),
                                    Vec2::new(col_w, cell_h),
                                );
                                let is_hl =
                                    is_matrix_cell_highlighted(&m.id, ri, ci, highlights);
                                let fill = if is_hl {
                                    color::GOLD_BOX_BG
                                } else {
                                    color::PANEL_DARK
                                };
                                let stroke = if is_hl {
                                    Stroke::new(2.0, color::GOLD)
                                } else {
                                    Stroke::new(1.0, color::BORDER_LIGHT)
                                };
                                painter.rect_filled(cr, 0.0, fill);
                                painter.rect_stroke(cr, 0.0, stroke, StrokeKind::Inside);
                                painter.text(
                                    cr.center(),
                                    Align2::CENTER_CENTER,
                                    format_matrix_cell(val),
                                    cell_font.clone(),
                                    if is_hl { color::GOLD } else { color::CREAM },
                                );
                            }
                        }

                        // Kurung siku matriks untuk matriks murni tanpa header tabel
                        if bracket_pad > 0.0 {
                            let b_top = grid_top;
                            let b_bot = grid_top + n_rows as f32 * cell_h;
                            let lx = grid_left - 4.0;
                            let rx = grid_left + n_cols as f32 * col_w + 4.0;
                            let st = Stroke::new(2.0, color::GOLD);
                            painter.line_segment([Pos2::new(lx, b_top), Pos2::new(lx, b_bot)], st);
                            painter.line_segment(
                                [Pos2::new(lx, b_top), Pos2::new(lx + 5.0, b_top)],
                                st,
                            );
                            painter.line_segment(
                                [Pos2::new(lx, b_bot), Pos2::new(lx + 5.0, b_bot)],
                                st,
                            );
                            painter.line_segment([Pos2::new(rx, b_top), Pos2::new(rx, b_bot)], st);
                            painter.line_segment(
                                [Pos2::new(rx, b_top), Pos2::new(rx - 5.0, b_top)],
                                st,
                            );
                            painter.line_segment(
                                [Pos2::new(rx, b_bot), Pos2::new(rx - 5.0, b_bot)],
                                st,
                            );
                        }
                    });
            });
        ui.add_space(4.0);
    }
}

fn is_code_line_highlighted(line_num_1based: usize, highlights: &[String]) -> bool {
    highlights.iter().any(|h| {
        h.strip_prefix('l')
            .and_then(|n| n.parse::<usize>().ok())
            == Some(line_num_1based)
    })
}

/// 5. Blok Kode (`CodeBlock`): latar `#0d0a1a`, `DejaVuSansMono` (`theme::mono_text`),
///    nomor baris, dan sorotan baris fokus (`l1`, `l2`, ...).
fn paint_code_block_visual(ui: &mut Ui, lines: &[String], highlights: &[String]) {
    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt(("code_block_h", lines.len(), lines.first().map(|s| s.as_str()).unwrap_or("")))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    let min_w = (ui.available_width() - 4.0).max(200.0);
                    ui.set_min_width(min_w);
                    for (idx, line) in lines.iter().enumerate() {
                        let line_num = idx + 1;
                        let is_hl = is_code_line_highlighted(line_num, highlights);
                        let trimmed = line.trim_start();
                        let code_color = if trimmed.starts_with('#') {
                            color::MUTED
                        } else if is_hl {
                            color::GOLD
                        } else {
                            color::CYAN
                        };

                        let row_bg = if is_hl {
                            Color32::from_rgba_unmultiplied(0xf5, 0xb9, 0x35, 34)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let resp = egui::Frame::default()
                            .fill(row_bg)
                            .inner_margin(egui::Margin::symmetric(4, 2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    ui.label(theme::mono_text(
                                        &format!("{line_num:>2}"),
                                        13.0,
                                        if is_hl { color::GOLD } else { color::BORDER_LIGHT },
                                    ));
                                    ui.label(theme::mono_text(
                                        if line.is_empty() { " " } else { line },
                                        13.5,
                                        code_color,
                                    ));
                                });
                            });
                        if is_hl {
                            let r = resp.response.rect;
                            ui.painter().rect_filled(
                                Rect::from_min_size(r.left_top(), Vec2::new(3.0, r.height())),
                                0.0,
                                color::GOLD,
                            );
                        }
                    }
                });
        });
}

// ============================================================================
// LATIHAN (CHOICE / FILL NUMBER / ORDER / MATCH — SELURUHNYA TERACAK)
// ============================================================================

fn show_practice(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Sword, "LATIHAN", 11.0, color::GOLD);
    ui.label(theme::vt_text(
        "Coba semua latihan — chunk selesai bila semuanya pernah dicoba.",
        19.0,
        color::MUTED,
    ));
    let all_ids: Vec<String> = chunk.practice.iter().map(|a| a.id().to_string()).collect();

    for (act_idx, activity) in chunk.practice.iter().enumerate() {
        ui.add_space(6.0);
        ui.label(theme::pixel_text(
            &format!("LATIHAN {}/{}", act_idx + 1, chunk.practice.len()),
            9.5,
            color::CYAN,
        ));
        match activity {
            LessonPracticeActivity::Choice {
                id,
                question,
                options,
                correct_index,
                why,
            } => {
                render_glossary_text(ui, question, &chunk.terms, matched_terms, 20.5, color::CREAM);
                ui.add_space(4.0);
                // Pastikan entri state sudah tersedia (teracak via open_with_rng).
                if !lesson.practice.contains_key(id) {
                    let shuffled = shuffle_choice_options(options, *correct_index, &mut app.rng);
                    lesson.practice.insert(
                        id.clone(),
                        PracticeState::Choice {
                            shuffled,
                            selected: None,
                        },
                    );
                }
                let (shuffled, selected) = match lesson.practice.get(id) {
                    Some(PracticeState::Choice { shuffled, selected }) => {
                        (shuffled.clone(), *selected)
                    }
                    _ => (Vec::new(), None),
                };

                for (i, opt) in shuffled.iter().enumerate() {
                    let chosen = selected == Some(i);
                    let bg = if selected.is_some() {
                        if chosen {
                            if opt.is_correct {
                                color::GREEN_DARK
                            } else {
                                color::RED_DARK
                            }
                        } else if opt.is_correct {
                            color::GREEN_BOX_BG
                        } else {
                            color::DUNGEON
                        }
                    } else {
                        color::DUNGEON
                    };
                    let label = format!("{}. {}", (b'A' + i as u8) as char, opt.text);
                    if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
                        && selected.is_none()
                    {
                        record_attempt(app, &lesson.chunk_id, id, &all_ids);
                        app.play_sfx(if opt.is_correct {
                            SfxKind::Attack
                        } else {
                            SfxKind::PlayerHit
                        });
                        lesson.practice.insert(
                            id.clone(),
                            PracticeState::Choice {
                                shuffled: shuffled.clone(),
                                selected: Some(i),
                            },
                        );
                    }
                    ui.add_space(4.0);
                }
                if let Some(PracticeState::Choice {
                    shuffled,
                    selected: Some(i),
                }) = lesson.practice.get(id)
                {
                    if let Some(opt) = shuffled.get(*i) {
                        theme::pixel_box(
                            ui,
                            if opt.is_correct {
                                PixelBox::Green
                            } else {
                                PixelBox::Red
                            },
                            |ui| {
                                sprites::icon_label(
                                    ui,
                                    if opt.is_correct {
                                        UiIcon::Check
                                    } else {
                                        UiIcon::Cross
                                    },
                                    if opt.is_correct { "Benar!" } else { "Salah." },
                                    20.0,
                                    if opt.is_correct {
                                        color::GREEN
                                    } else {
                                        color::RED
                                    },
                                );
                                render_glossary_text(
                                    ui,
                                    why,
                                    &chunk.terms,
                                    matched_terms,
                                    19.0,
                                    color::CREAM,
                                );
                            },
                        );
                    }
                }
            }
            LessonPracticeActivity::FillNumber {
                id,
                question,
                answer,
                tolerance,
                unit,
                why,
            } => {
                render_glossary_text(ui, question, &chunk.terms, matched_terms, 20.5, color::CREAM);
                ui.add_space(4.0);
                let (mut input, mut result, mut invalid_hint) = match lesson.practice.get(id) {
                    Some(PracticeState::Fill {
                        input,
                        result,
                        invalid_hint,
                    }) => (input.clone(), *result, *invalid_hint),
                    _ => (String::new(), None, false),
                };

                ui.horizontal(|ui| {
                    let edit_w = (ui.available_width() - 90.0).clamp(110.0, 220.0);
                    ui.add_sized(
                        Vec2::new(edit_w, theme::TOUCH_MIN),
                        egui::TextEdit::singleline(&mut input).hint_text("Jawaban angka"),
                    );
                    if !unit.is_empty() {
                        ui.label(theme::vt_text(unit, 19.5, color::MUTED));
                    }
                });
                ui.add_space(4.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Check,
                    "Periksa Jawaban",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    let eval = evaluate_fill_number(&input, *answer, *tolerance);
                    if eval.valid {
                        record_attempt(app, &lesson.chunk_id, id, &all_ids);
                        result = Some(eval.is_correct);
                        invalid_hint = false;
                        app.play_sfx(if eval.is_correct {
                            SfxKind::Attack
                        } else {
                            SfxKind::PlayerHit
                        });
                    } else {
                        invalid_hint = true;
                        app.play_sfx(SfxKind::Fizzle);
                    }
                }

                lesson.practice.insert(
                    id.clone(),
                    PracticeState::Fill {
                        input,
                        result,
                        invalid_hint,
                    },
                );

                if invalid_hint {
                    sprites::icon_label(
                        ui,
                        UiIcon::Cross,
                        "Masukkan angka yang valid (contoh: 12,5 atau 120.000).",
                        19.0,
                        color::GOLD,
                    );
                }
                if let Some(ok) = result {
                    ui.add_space(4.0);
                    let ans_str = format_bar_value(*answer);
                    let suffix = if unit.is_empty() {
                        String::new()
                    } else {
                        format!(" {unit}")
                    };
                    let msg = if ok {
                        format!("Benar! Jawaban: {ans_str}{suffix}")
                    } else {
                        format!("Belum tepat. Jawaban: {ans_str}{suffix}")
                    };
                    theme::pixel_box(ui, if ok { PixelBox::Green } else { PixelBox::Red }, |ui| {
                        sprites::icon_label(
                            ui,
                            if ok { UiIcon::Check } else { UiIcon::Cross },
                            &msg,
                            20.0,
                            if ok { color::GREEN } else { color::RED },
                        );
                        render_glossary_text(
                            ui,
                            why,
                            &chunk.terms,
                            matched_terms,
                            19.0,
                            color::CREAM,
                        );
                    });
                }
            }
            LessonPracticeActivity::Order {
                id,
                question,
                items,
                why,
            } => {
                render_glossary_text(ui, question, &chunk.terms, matched_terms, 20.5, color::CREAM);
                ui.label(theme::vt_text(
                    "Ketuk item sesuai urutan yang benar:",
                    18.5,
                    color::MUTED,
                ));
                ui.add_space(4.0);
                if !lesson.practice.contains_key(id) {
                    lesson.practice.insert(
                        id.clone(),
                        PracticeState::Order {
                            shuffled: shuffle_order_items(items, &mut app.rng),
                            picked: Vec::new(),
                            result: None,
                        },
                    );
                }
                let (shuffled, mut picked, mut result) = match lesson.practice.get(id) {
                    Some(PracticeState::Order {
                        shuffled,
                        picked,
                        result,
                    }) => (shuffled.clone(), picked.clone(), result.clone()),
                    _ => (Vec::new(), Vec::new(), None),
                };

                if !picked.is_empty() {
                    theme::pixel_box(ui, PixelBox::Normal, |ui| {
                        ui.label(theme::pixel_text("URUTANMU:", 9.5, color::GOLD));
                        for (pos, &s_idx) in picked.iter().enumerate() {
                            if let Some(it) = shuffled.get(s_idx) {
                                let wrong_here = result
                                    .as_ref()
                                    .map(|ev| ev.wrong_positions.contains(&pos))
                                    .unwrap_or(false);
                                let col = if result.is_some() {
                                    if wrong_here {
                                        color::RED
                                    } else {
                                        color::GREEN
                                    }
                                } else {
                                    color::CREAM
                                };
                                ui.label(theme::vt_text(
                                    &format!("{}. {}", pos + 1, it.text),
                                    19.5,
                                    col,
                                ));
                            }
                        }
                    });
                    ui.add_space(4.0);
                }

                // Tampilkan item yang belum dipilih (dalam urutan TERACAK!).
                for (s_idx, item) in shuffled.iter().enumerate() {
                    if picked.contains(&s_idx) {
                        continue;
                    }
                    if theme::pixel_button_full_width(
                        ui,
                        &item.text,
                        color::DUNGEON,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        picked.push(s_idx);
                        result = None;
                        app.play_sfx(SfxKind::Click);
                    }
                    ui.add_space(4.0);
                }

                if !picked.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        if theme::pixel_icon_button(
                            ui,
                            UiIcon::Back,
                            "Hapus Terakhir",
                            color::DUNGEON,
                            color::RED,
                        )
                        .clicked()
                        {
                            picked.pop();
                            result = None;
                            app.play_sfx(SfxKind::Click);
                        }
                        if theme::pixel_icon_button(
                            ui,
                            UiIcon::Refresh,
                            "Reset",
                            color::DUNGEON,
                            color::MUTED,
                        )
                        .clicked()
                        {
                            picked.clear();
                            result = None;
                            app.play_sfx(SfxKind::Click);
                        }
                    });
                    ui.add_space(4.0);
                }

                if picked.len() == items.len()
                    && theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Check,
                        "Periksa Urutan",
                        color::GREEN_DARK,
                        color::CREAM,
                    )
                    .clicked()
                {
                    let built: Vec<String> = picked
                        .iter()
                        .filter_map(|&idx| shuffled.get(idx).map(|s| s.text.clone()))
                        .collect();
                    let eval = evaluate_order_attempt(&built, items);
                    record_attempt(app, &lesson.chunk_id, id, &all_ids);
                    app.play_sfx(if eval.is_correct {
                        SfxKind::Attack
                    } else {
                        SfxKind::PlayerHit
                    });
                    result = Some(eval);
                }

                lesson.practice.insert(
                    id.clone(),
                    PracticeState::Order {
                        shuffled,
                        picked,
                        result: result.clone(),
                    },
                );

                if let Some(ev) = result {
                    ui.add_space(4.0);
                    theme::pixel_box(
                        ui,
                        if ev.is_correct {
                            PixelBox::Green
                        } else {
                            PixelBox::Red
                        },
                        |ui| {
                            sprites::icon_label(
                                ui,
                                if ev.is_correct {
                                    UiIcon::Check
                                } else {
                                    UiIcon::Cross
                                },
                                if ev.is_correct {
                                    "Urutan benar!"
                                } else {
                                    "Urutan belum tepat — perbaiki posisi merah lalu coba lagi."
                                },
                                20.0,
                                if ev.is_correct {
                                    color::GREEN
                                } else {
                                    color::RED
                                },
                            );
                            render_glossary_text(
                                ui,
                                why,
                                &chunk.terms,
                                matched_terms,
                                19.0,
                                color::CREAM,
                            );
                        },
                    );
                }
            }
            LessonPracticeActivity::Match {
                id,
                question,
                pairs,
                why,
            } => {
                render_glossary_text(ui, question, &chunk.terms, matched_terms, 20.5, color::CREAM);
                ui.label(theme::vt_text(
                    "Ketuk item kiri lalu pilih pasangannya di bawah:",
                    18.5,
                    color::MUTED,
                ));
                ui.add_space(4.0);
                if !lesson.practice.contains_key(id) {
                    lesson.practice.insert(
                        id.clone(),
                        PracticeState::Match {
                            rights: prepare_match_right_options(pairs, &mut app.rng),
                            picks: BTreeMap::new(),
                            active_left: if pairs.is_empty() { None } else { Some(0) },
                            result: None,
                        },
                    );
                }
                let (rights, mut picks, mut active_left, mut result) = match lesson.practice.get(id)
                {
                    Some(PracticeState::Match {
                        rights,
                        picks,
                        active_left,
                        result,
                    }) => (rights.clone(), picks.clone(), *active_left, result.clone()),
                    _ => (Vec::new(), BTreeMap::new(), None, None),
                };

                // Daftar item kiri (ramah sentuh ≥ 48 dp, membungkus teks panjang).
                for (li, pair) in pairs.iter().enumerate() {
                    let is_active = active_left == Some(li);
                    let chosen_right = picks.get(&li).cloned();
                    let wrong_here = result
                        .as_ref()
                        .map(|ev| ev.wrong_left_indices.contains(&li))
                        .unwrap_or(false);
                    let bg = if result.is_some() {
                        if wrong_here {
                            color::RED_DARK
                        } else {
                            color::GREEN_DARK
                        }
                    } else if is_active {
                        color::GOLD_DARK
                    } else if chosen_right.is_some() {
                        color::PANEL_LIGHT
                    } else {
                        color::DUNGEON
                    };
                    let right_preview = chosen_right
                        .as_deref()
                        .unwrap_or("[Ketuk untuk memilih pasangan]");
                    let label = format!("{}. {}  →  {}", li + 1, pair.left, right_preview);
                    if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked() {
                        active_left = Some(li);
                        app.play_sfx(SfxKind::Click);
                    }
                    ui.add_space(4.0);
                }

                // Panel pilihan kanan (dalam urutan TERACAK dari `prepare_match_right_options`).
                if let Some(li) = active_left {
                    if let Some(pair) = pairs.get(li) {
                        theme::pixel_box(ui, PixelBox::Gold, |ui| {
                            ui.label(theme::pixel_text(
                                &format!("PILIH PASANGAN UNTUK \"{}\":", pair.left),
                                9.5,
                                color::GOLD,
                            ));
                            ui.add_space(4.0);
                            for r in &rights {
                                let selected_for_this =
                                    picks.get(&li).map(|s| s == &r.text).unwrap_or(false);
                                let used_elsewhere = picks
                                    .iter()
                                    .any(|(&k, v)| k != li && v == &r.text);
                                let bg = if selected_for_this {
                                    color::GREEN_DARK
                                } else if used_elsewhere {
                                    color::PANEL_DARK
                                } else {
                                    color::DUNGEON
                                };
                                if theme::pixel_button_full_width(ui, &r.text, bg, color::CREAM)
                                    .clicked()
                                {
                                    picks.insert(li, r.text.clone());
                                    result = None;
                                    // Lanjut otomatis ke item kiri berikutnya yang belum dipasangkan.
                                    active_left = (0..pairs.len())
                                        .find(|idx| !picks.contains_key(idx))
                                        .or(Some(li));
                                    app.play_sfx(SfxKind::Click);
                                }
                                ui.add_space(3.0);
                            }
                        });
                        ui.add_space(4.0);
                    }
                }

                if picks.len() == pairs.len()
                    && theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Check,
                        "Periksa Pasangan",
                        color::GREEN_DARK,
                        color::CREAM,
                    )
                    .clicked()
                {
                    let eval = evaluate_match_attempt(&picks, pairs);
                    record_attempt(app, &lesson.chunk_id, id, &all_ids);
                    app.play_sfx(if eval.is_correct {
                        SfxKind::Attack
                    } else {
                        SfxKind::PlayerHit
                    });
                    result = Some(eval);
                }

                lesson.practice.insert(
                    id.clone(),
                    PracticeState::Match {
                        rights,
                        picks,
                        active_left,
                        result: result.clone(),
                    },
                );

                if let Some(ev) = result {
                    ui.add_space(4.0);
                    theme::pixel_box(
                        ui,
                        if ev.is_correct {
                            PixelBox::Green
                        } else {
                            PixelBox::Red
                        },
                        |ui| {
                            sprites::icon_label(
                                ui,
                                if ev.is_correct {
                                    UiIcon::Check
                                } else {
                                    UiIcon::Cross
                                },
                                if ev.is_correct {
                                    "Semua pasangan benar!"
                                } else {
                                    "Ada pasangan yang belum tepat — ketuk yang merah untuk mengganti."
                                },
                                20.0,
                                if ev.is_correct {
                                    color::GREEN
                                } else {
                                    color::RED
                                },
                            );
                            render_glossary_text(
                                ui,
                                why,
                                &chunk.terms,
                                matched_terms,
                                19.0,
                                color::CREAM,
                            );
                        },
                    );
                }
            }
            LessonPracticeActivity::Unknown => {
                ui.label(theme::vt_text("Latihan tidak dikenal.", 20.0, color::MUTED));
            }
        }
    }
}

fn record_attempt(app: &mut App, chunk_id: &str, activity_id: &str, all_ids: &[String]) {
    app.apply(Action::RecordChunkPracticeAttempt {
        chunk_id: chunk_id.to_string(),
        activity_id: activity_id.to_string(),
        total_practice_ids: Some(all_ids.to_vec()),
    });
}

fn show_real_task(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Sword, "TUGAS NYATA", 11.0, color::GOLD);
    ui.add_space(4.0);
    if let Some(task) = &chunk.real_task {
        render_glossary_text(ui, task, &chunk.terms, matched_terms, 20.5, color::CREAM);
    }
    ui.add_space(6.0);
    let done = app
        .state
        .task_done
        .get(&lesson.chunk_id)
        .copied()
        .unwrap_or(false);
    let (icon, bg, fg, label) = if done {
        (
            UiIcon::Check,
            color::GREEN_BOX_BG,
            color::GREEN,
            "Tugas nyata sudah saya kerjakan",
        )
    } else {
        (
            UiIcon::Book,
            color::DUNGEON,
            color::CREAM,
            "Tandai tugas nyata sudah dikerjakan",
        )
    };
    if theme::pixel_icon_button_full_width(ui, icon, label, bg, fg).clicked() {
        app.apply(Action::ToggleChunkRealTaskDone {
            chunk_id: lesson.chunk_id.clone(),
            done: Some(!done),
        });
        app.play_sfx(SfxKind::Click);
    }

    ui.add_space(8.0);
    sprites::icon_pixel_label(ui, UiIcon::Scroll, "RINGKASAN PRIBADI", 11.0, color::GOLD);
    ui.label(theme::vt_text(&chunk.summary_prompt, 19.5, color::MUTED));
    let saved = app
        .state
        .summaries
        .get(&lesson.chunk_id)
        .cloned()
        .unwrap_or_default();
    if lesson.summary_text.is_empty() && !saved.is_empty() {
        lesson.summary_text = saved;
    }
    let resp = ui.add(
        egui::TextEdit::multiline(&mut lesson.summary_text)
            .desired_width(ui.available_width())
            .desired_rows(3)
            .hint_text("Tulis ringkasanmu dengan kata-katamu sendiri..."),
    );
    if resp.lost_focus() && !lesson.summary_text.trim().is_empty() {
        app.apply(Action::SetChunkSummary {
            chunk_id: lesson.chunk_id.clone(),
            summary: lesson.summary_text.trim().to_string(),
        });
    }
}

fn show_finish(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    switch_to_chunk: &mut Option<String>,
) {
    let already_done_saved = app
        .state
        .lesson_progress
        .get(&lesson.chunk_id)
        .map(|p| p.done)
        .unwrap_or(false);
    let ready_to_complete = is_chunk_complete(chunk, &app.state.lesson_progress);

    sprites::icon_pixel_label(ui, UiIcon::Trophy, "SELESAI", 11.0, color::GOLD);
    ui.add_space(4.0);

    if lesson.completed || already_done_saved {
        theme::pixel_box(ui, PixelBox::Green, |ui| {
            sprites::icon_label(
                ui,
                UiIcon::Check,
                "Chunk selesai! Kartu review sudah dijadwalkan ke Ulasan Harian.",
                20.5,
                color::GREEN,
            );
        });
    } else if ready_to_complete {
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            sprites::icon_label(
                ui,
                UiIcon::Sparkle,
                "Semua latihan sudah dicoba — chunk siap diselesaikan.",
                20.0,
                color::GOLD,
            );
            ui.add_space(6.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Check,
                "Selesaikan Chunk",
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.apply(Action::CompleteLessonChunk {
                    chunk_id: lesson.chunk_id.clone(),
                    review_items: chunk.review_items.clone(),
                });
                app.play_sfx(SfxKind::Victory);
                lesson.completed = true;
            }
        });
    } else {
        let attempted = app
            .state
            .lesson_progress
            .get(&lesson.chunk_id)
            .map(|p| p.attempted_activities.len())
            .unwrap_or(0);
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            sprites::icon_label(
                ui,
                UiIcon::Book,
                &format!(
                    "Belum semua latihan dicoba ({}/{}). Kembali ke halaman Latihan untuk menyelesaikan chunk.",
                    attempted,
                    chunk.practice.len()
                ),
                19.5,
                color::MUTED,
            );
            ui.add_space(6.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Back,
                "Ke Halaman Latihan",
                color::GOLD_DARK,
                color::CREAM,
            )
            .clicked()
            {
                lesson.page = LessonUi::practice_page_index(chunk);
                app.play_sfx(SfxKind::Click);
            }
        });
    }

    // Navigasi langsung ke Chunk Berikutnya dalam topik/quest yang sama!
    if let Some(siblings) = find_sibling_chunks(&lesson.chunk_id) {
        let total = siblings.chunks.len();
        if siblings.current_index + 1 < total {
            if let Some(next_chunk) = siblings.chunks.get(siblings.current_index + 1) {
                ui.add_space(8.0);
                let bg = if lesson.completed || already_done_saved {
                    color::GREEN_DARK
                } else {
                    color::GOLD_DARK
                };
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Play,
                    &format!(
                        "Chunk Berikutnya ({}/{}): {}",
                        siblings.current_index + 2,
                        total,
                        next_chunk.title
                    ),
                    bg,
                    color::CREAM,
                )
                .clicked()
                {
                    *switch_to_chunk = Some(next_chunk.chunk_id.clone());
                }
            }
        } else if lesson.completed || already_done_saved {
            ui.add_space(6.0);
            sprites::icon_label(
                ui,
                UiIcon::Trophy,
                &format!(
                    "Kamu telah mencapai chunk terakhir di {}!",
                    siblings.context_label
                ),
                19.0,
                color::GOLD,
            );
        }
    }
}

/// Navigasi halaman bawah: Balik / Hal. X/N / Lanjut / Tutup.
fn show_lesson_nav(app: &mut App, ui: &mut Ui, lesson: &mut LessonUi, close: &mut bool) {
    let Some(chunk) = get_lesson_chunk_by_id(&lesson.chunk_id) else {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Check,
            "Tutup",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            *close = true;
        }
        return;
    };
    let total = LessonUi::page_count(chunk);
    ui.horizontal(|ui| {
        if lesson.page > 0
            && theme::pixel_icon_button(ui, UiIcon::Back, "Balik", color::DUNGEON, color::CREAM)
                .clicked()
        {
            lesson.page -= 1;
            lesson.active_glossary = None;
            app.play_sfx(SfxKind::Click);
        }
        ui.label(theme::vt_text(
            &format!("Hal. {}/{}", lesson.page + 1, total),
            18.5,
            color::MUTED,
        ));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if lesson.page + 1 < total {
                if theme::pixel_icon_button(
                    ui,
                    UiIcon::Play,
                    "Lanjut",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    lesson.page += 1;
                    lesson.active_glossary = None;
                    app.play_sfx(SfxKind::Click);
                }
            } else if theme::pixel_icon_button(
                ui,
                UiIcon::Check,
                "Tutup",
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                *close = true;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_with_rng_shuffles_all_128_chunks_and_siblings_resolve() {
        let mut rng = XorShift64::new(0x1234_5678_9abc_def0);
        let mut chunk_count = 0usize;
        for file in dungeon_data::lessons::all_lesson_files() {
            for t in &file.topics {
                for (expected_idx, c) in t.chunks.iter().enumerate() {
                    chunk_count += 1;
                    let sib = find_sibling_chunks(&c.chunk_id)
                        .expect("topic chunk must resolve siblings");
                    assert_eq!(sib.current_index, expected_idx);
                    assert_eq!(sib.chunks.len(), t.chunks.len());

                    let ui = LessonUi::open_with_rng(&c.chunk_id, &mut rng);
                    assert_eq!(ui.guess_options.len(), c.guess.options.len());
                    assert_eq!(ui.guess_options.iter().filter(|o| o.is_correct).count(), 1);
                    for act in &c.practice {
                        match act {
                            LessonPracticeActivity::Order { id, items, .. } if items.len() >= 2 => {
                                let Some(PracticeState::Order { shuffled, .. }) =
                                    ui.practice.get(id)
                                else {
                                    panic!("missing Order state for {id}");
                                };
                                let same = shuffled
                                    .iter()
                                    .enumerate()
                                    .all(|(i, s)| s.correct_index == i);
                                assert!(!same, "Order {id} must never appear in solution order");
                            }
                            LessonPracticeActivity::Match { id, pairs, .. } if pairs.len() >= 2 => {
                                let Some(PracticeState::Match { rights, .. }) =
                                    ui.practice.get(id)
                                else {
                                    panic!("missing Match state for {id}");
                                };
                                let same = rights
                                    .iter()
                                    .enumerate()
                                    .all(|(i, r)| r.original_pair_index == i);
                                assert!(!same, "Match {id} must never appear in solution order");
                            }
                            _ => {}
                        }
                    }
                }
            }
            for q in &file.quests {
                for (expected_idx, c) in q.chunks.iter().enumerate() {
                    chunk_count += 1;
                    let sib = find_sibling_chunks(&c.chunk_id)
                        .expect("quest chunk must resolve siblings");
                    assert_eq!(sib.current_index, expected_idx);
                    assert_eq!(sib.chunks.len(), q.chunks.len());
                    let ui = LessonUi::open_with_rng(&c.chunk_id, &mut rng);
                    assert_eq!(ui.guess_options.len(), c.guess.options.len());
                }
            }
        }
        assert_eq!(chunk_count, 128);
    }

    #[test]
    fn highlight_matchers_handle_matrix_code_and_lineplot_tokens() {
        let hl = vec![
            "A:r1".to_string(),
            "B:c2".to_string(),
            "C:r2c3".to_string(),
            "l4".to_string(),
            "x-4".to_string(),
            "x2048".to_string(),
        ];
        assert!(is_matrix_cell_highlighted("A", 0, 2, &hl));
        assert!(!is_matrix_cell_highlighted("A", 1, 0, &hl));
        assert!(is_matrix_cell_highlighted("B", 3, 1, &hl));
        assert!(is_matrix_cell_highlighted("C", 1, 2, &hl));
        assert!(!is_matrix_cell_highlighted("C", 1, 1, &hl));

        assert!(is_code_line_highlighted(4, &hl));
        assert!(!is_code_line_highlighted(3, &hl));

        assert!(is_line_point_highlighted(-4.0, &hl));
        assert!(is_line_point_highlighted(2048.0, &hl));
        assert!(!is_line_point_highlighted(0.0, &hl));
    }

    #[test]
    fn headless_360dp_renders_all_visual_painters_mini_labs_and_pages() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 640.0),
            )),
            ..Default::default()
        };
        let mut app = App::new();

        // Sampel yang mencakup seluruh 5 visual (termasuk dotGrid 2000 titik & subsetOf),
        // 4 mini-lab tertanam, 4 tipe latihan, realTask Lantai 5, dan quest Menara Lantai 6.
        let sample_chunks = [
            "t1c1",  // dotGrid kecil
            "t2c3",  // dotGrid + subsetOf
            "t2c4",  // dotGrid rapat 2000 titik + subsetOf
            "t1c2",  // bars
            "t7c3",  // bars rasio ekstrem (5 vs 100.000)
            "t1c3",  // linePlot + fitted line + Match
            "t8c3",  // linePlot tanpa line (kurva sigmoid)
            "t4c1",  // matrixGrid tanpa header
            "m6c1",  // matrixGrid dengan row/colLabels (Lantai 6)
            "t6c1",  // codeBlock + focus lines
            "t12c1", // miniLab: neuron
            "t16c1", // miniLab: softmax
            "t19c5", // miniLab: quant
            "t20c2", // miniLab: latency
            "t21c1", // Floor 5 + realTask
            "m1c2",  // Floor 6 + Match panjang
        ];

        for cid in sample_chunks {
            let chunk = get_lesson_chunk_by_id(cid).expect("sample chunk exists");
            let total_pages = LessonUi::page_count(chunk);
            let mut lesson = LessonUi::open_with_rng(cid, &mut app.rng);
            for p in 0..total_pages {
                lesson.page = p;
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    assert!(show_lesson(&mut app, ui.ctx(), &mut lesson));
                });
                out.textures_delta.clear();
            }
        }
    }
}
