//! Pemain chunk pelajaran (`LessonChunkPlayer.tsx` v2.1.0).
//!
//! Halaman berurutan: tujuan → istilah → adegan → tebakan (diacak) → [visual] →
//! langkah (interaktif dengan sorotan visual) → rumus (+ mini-lab inline bila
//! ada) → latihan (seluruh 9 format v2.1.0 + petunjuk + ungkap setelah 2× salah) →
//! kesalahan umum → [tugas nyata + ringkasan] → selesai (+ tombol Chunk Berikutnya
//! + referensi gratis terverifikasi berlencana `Pemula`/`Lanjutan`).
//!
//! Mendukung:
//! - `LessonUi::open` & `LessonUi::open_with_rng` (mengacak Choice/Order/Match/Guess
//!   serta menginisialisasi 5 mesin latihan interaktif baru).
//! - Sorotan istilah glosarium inline (`tokenize_text_with_glossary_terms`) ramah sentuh
//!   dan disanitasi penuh terhadap glyph Floor 7 DLC.
//! - Painter grafis `egui::Painter` untuk seluruh 6 jenis `LessonVisual`
//!   (`Bars`, `DotGrid`, `LinePlot`, `MatrixGrid`, `CodeBlock` + lencana bahasa,
//!   `InteractiveLab`).
//! - Mini-lab interaktif tertanam langsung di halaman Rumus via
//!   `scroll::show_mini_lab_inline` (seluruh 12 slider lab + 7 predict sandbox).
//! - Navigasi antar-chunk (stepper atas + tombol "Chunk Berikutnya") untuk
//!   seluruh 166 chunk (128 Lantai 1–5 + 20 quest Menara Master Lantai 6 +
//!   18 Ekspansi Lantai 7 DLC `d29..d34`).

use std::collections::BTreeMap;

use dungeon_core::{
    labs_engine::SandboxKind,
    lesson_engine::{
        evaluate_fill_number, evaluate_match_attempt, evaluate_order_attempt, format_bar_value,
        format_matrix_cell, get_lesson_chunk_by_id, is_chunk_complete, prepare_match_right_options,
        shuffle_choice_options, shuffle_order_items, tokenize_text_with_glossary_terms,
        GlossarySegmentKind, MatchEvaluation, OrderEvaluation, PreparedMatchRightOption,
        ShuffledChoiceOption, ShuffledOrderItem,
    },
    pedagogy::{chunk_step_note, merge_chunk_terms, sorted_references_for_mode},
    reducer::Action,
    rng::XorShift64,
    spellbook::{get_topic_content, get_tower_quest_by_id},
    state::LearningMode,
};
use dungeon_data::{
    content::ContentReference,
    lessons::{
        BarsItem, DotGridGroup, LessonChunk, LessonPracticeActivity, LessonTerm, LessonVisual,
        LineDef, MatrixDef,
    },
    pedagogy::chunk_pedagogy,
};
use egui::{
    text::LayoutJob, Align2, Color32, Context, FontFamily, FontId, Pos2, Rect, Shape, Stroke,
    StrokeKind, TextFormat, Ui, Vec2,
};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        dialogs::{
            interactive_engines::{self, EngineOutcome, InteractiveEngineUi},
            scroll,
            slider_labs::{self, SliderLabOutcome, SliderLabUi},
        },
        motion::{self, BurstKind, EdgeFlashKind},
        sprites::{self, SpriteMotion, UiIcon},
        symbol_decoder,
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
        /// Indeks opsi salah yang pernah dipilih agar ditandai merah saat percobaan ulang.
        wrong_picks: Vec<usize>,
        selected: Option<usize>,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
    },
    Fill {
        input: String,
        result: Option<bool>,
        invalid_hint: bool,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
    },
    Order {
        shuffled: Vec<ShuffledOrderItem>,
        /// Indeks ke dalam `shuffled` sesuai urutan ketukan pemain.
        picked: Vec<usize>,
        result: Option<OrderEvaluation>,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
    },
    Match {
        rights: Vec<PreparedMatchRightOption>,
        picks: BTreeMap<usize, String>,
        active_left: Option<usize>,
        result: Option<MatchEvaluation>,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
    },
}

pub struct LessonUi {
    pub chunk_id: String,
    pub page: usize,
    pub guess_selected: Option<usize>,
    guess_options: Vec<ShuffledChoiceOption>,
    practice: BTreeMap<String, PracticeState>,
    /// State UI per-aktivitas untuk `LessonPracticeActivity::SliderChallenge` (dikunci indeks latihan).
    slider_labs: BTreeMap<usize, SliderLabUi>,
    /// State UI per-aktivitas untuk `PredictSandbox`, `SpotTheBug`, `PipelineBuilder`, `ScenarioBranch`.
    interactive_engines: BTreeMap<usize, InteractiveEngineUi>,
    pub summary_text: String,
    pub completed: bool,
    /// Indeks langkah aktif pada halaman Langkah (menyorot elemen visual terkait).
    active_step: usize,
    /// Istilah glosarium yang sedang dibuka definisinya lewat ketukan layar sentuh.
    active_glossary: Option<LessonTerm>,
    /// ID simbol yang sedang dibuka kartu detailnya pada Dekoder Simbol (di-reset saat ganti halaman).
    pub active_symbol_id: Option<String>,
    /// Pada mode Expert, menandai apakah pengguna membuka penjelasan penuh (`0..=3`) alih-alih Ringkasan Cepat.
    pub expert_show_full: bool,
    /// Menandai apakah `summary_text` sudah pernah diinisialisasi dari state tersimpan
    /// agar penghapusan teks oleh pengguna tidak mental balik di frame berikutnya.
    summary_loaded: bool,
    /// Halaman terakhir yang dirender (untuk menggulir balik ke atas saat berpindah halaman).
    last_rendered_page: usize,
    /// Hitungan mundur frame gulir-ke-atas.
    scroll_to_top_frames: u8,
    /// Stempel waktu perpindahan halaman terakhir (`None` pada frame awal agar tenang).
    pub page_changed_at: Option<f64>,
}

impl LessonUi {
    /// Buka chunk pelajaran dengan seed deterministik dari `chunk_id`
    /// (tetap mengacak seluruh latihan agar tidak pernah muncul dalam urutan solusi).
    pub fn open(chunk_id: &str) -> Self {
        let mut rng = XorShift64::new(seed_from_chunk_id(chunk_id));
        Self::open_with_rng(chunk_id, &mut rng)
    }

    /// Buka chunk pelajaran dan acak seluruh latihan (`Guess`, `Choice`,
    /// `Order`, `Match`) serta inisialisasi 5 mesin latihan interaktif baru
    /// (`SliderChallenge`, `PredictSandbox`, `SpotTheBug`, `PipelineBuilder`,
    /// `ScenarioBranch`).
    pub fn open_with_rng(chunk_id: &str, rng: &mut XorShift64) -> Self {
        let mut guess_options = Vec::new();
        let mut practice = BTreeMap::new();
        let mut slider_labs = BTreeMap::new();
        let mut interactive_engines = BTreeMap::new();

        if let Some(chunk) = get_lesson_chunk_by_id(chunk_id) {
            guess_options =
                shuffle_choice_options(&chunk.guess.options, chunk.guess.correct_index, rng);
            for (act_idx, activity) in chunk.practice.iter().enumerate() {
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
                                wrong_picks: Vec::new(),
                                selected: None,
                                wrong_tries: 0,
                                solved: false,
                                revealed: false,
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
                                wrong_tries: 0,
                                solved: false,
                                revealed: false,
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
                                wrong_tries: 0,
                                solved: false,
                                revealed: false,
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
                                wrong_tries: 0,
                                solved: false,
                                revealed: false,
                            },
                        );
                    }
                    LessonPracticeActivity::SliderChallenge { .. } => {
                        slider_labs.insert(act_idx, SliderLabUi::from_activity(activity));
                    }
                    LessonPracticeActivity::PredictSandbox { .. }
                    | LessonPracticeActivity::SpotTheBug { .. }
                    | LessonPracticeActivity::PipelineBuilder { .. }
                    | LessonPracticeActivity::ScenarioBranch { .. } => {
                        if let Some(eng) = InteractiveEngineUi::from_activity(activity) {
                            interactive_engines.insert(act_idx, eng);
                        }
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
            slider_labs,
            interactive_engines,
            summary_text: String::new(),
            completed: false,
            active_step: 0,
            active_glossary: None,
            active_symbol_id: None,
            expert_show_full: false,
            summary_loaded: false,
            last_rendered_page: 0,
            scroll_to_top_frames: 2,
            page_changed_at: None,
        }
    }

    /// Apakah halaman aktif menampilkan kartu Ringkasan Cepat (Fast-Track) mode Expert.
    #[inline]
    fn is_expert_fast_track(&self, mode: LearningMode) -> bool {
        mode == LearningMode::Expert && !self.expert_show_full && self.page <= 3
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

    /// Indeks halaman Latihan untuk lompatan cepat dari halaman Selesai / Fast-Track Expert.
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

/// Sumber induk satu chunk (topik Lantai 1–5/7 DLC atau quest Menara Lantai 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChunkParent {
    Topic { floor_id: u32, topic_id: u32 },
    Quest { quest_id: &'static str },
}

/// Informasi chunk bersaudara (dalam topik atau quest yang sama).
struct SiblingChunks {
    parent: ChunkParent,
    context_label: String,
    chunks: Vec<&'static LessonChunk>,
    current_index: usize,
}

fn find_sibling_chunks(chunk_id: &str) -> Option<SiblingChunks> {
    for file in dungeon_data::lessons::all_lesson_files_with_dlc() {
        for t in &file.topics {
            if let Some(pos) = t.chunks.iter().position(|c| c.chunk_id == chunk_id) {
                let context_label = if file.floor == 7 {
                    format!("DLC Topik {}", t.topic_id)
                } else {
                    format!("Topik {}", t.topic_id)
                };
                return Some(SiblingChunks {
                    parent: ChunkParent::Topic {
                        floor_id: file.floor,
                        topic_id: t.topic_id,
                    },
                    context_label,
                    chunks: t.chunks.iter().collect(),
                    current_index: pos,
                });
            }
        }
        for q in &file.quests {
            if let Some(pos) = q.chunks.iter().position(|c| c.chunk_id == chunk_id) {
                return Some(SiblingChunks {
                    parent: ChunkParent::Quest {
                        quest_id: q.quest_id.as_str(),
                    },
                    context_label: format!("Quest {}", q.quest_id.to_uppercase()),
                    chunks: q.chunks.iter().collect(),
                    current_index: pos,
                });
            }
        }
    }
    None
}

/// Referensi belajar gratis terverifikasi (`Pemula`/`Lanjutan`) milik topik/quest induk chunk.
fn find_chunk_references(chunk_id: &str) -> &'static [ContentReference] {
    let Some(siblings) = find_sibling_chunks(chunk_id) else {
        return &[];
    };
    match siblings.parent {
        ChunkParent::Topic { topic_id, .. } => {
            let tid = format!("topic-{topic_id}");
            get_topic_content(&tid)
                .map(|tc| tc.topic.references.as_slice())
                .unwrap_or(&[])
        }
        ChunkParent::Quest { quest_id } => get_tower_quest_by_id(quest_id)
            .map(|q| q.references.as_slice())
            .unwrap_or(&[]),
    }
}

/// Resolusi ID mini-lab chunk (mendukung `miniLab` maupun alias `miniLabId`).
fn chunk_mini_lab(chunk: &LessonChunk) -> Option<&str> {
    chunk
        .mini_lab
        .as_deref()
        .or(chunk.mini_lab_id.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// Simpan ringkasan yang sedang diketik (atau dikosongkan) sebelum berpindah chunk / menutup dialog.
fn flush_summary_if_needed(app: &mut App, lesson: &LessonUi) {
    if !lesson.summary_loaded {
        return;
    }
    let trimmed = lesson.summary_text.trim();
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

#[inline]
fn current_motion_time(ctx: &Context, f: motion::FrameMotionCtx) -> f64 {
    if f.now > 0.0 {
        f.now
    } else {
        ctx.input(|i| i.time)
    }
}

fn mark_page_changed(ctx: &Context, lesson: &mut LessonUi) {
    let f = motion::frame_ctx(ctx);
    if f.quality.is_minimal() {
        lesson.page_changed_at = None;
    } else {
        lesson.page_changed_at = Some(current_motion_time(ctx, f));
    }
}

fn trigger_practice_correct(app: &mut App) {
    app.motion.trigger_burst(BurstKind::CorrectSpark, None);
    app.motion.record_combo_hit(None);
    app.motion.trigger_popup("TEPAT!", color::GREEN, None);
}

fn trigger_practice_fail(app: &mut App) {
    app.motion.reset_combo();
    app.motion.trigger_burst(BurstKind::WrongSmoke, None);
    app.motion
        .trigger_shake(4.5, 0.24, Some(EdgeFlashKind::HitRed));
}

fn trigger_chunk_completed_vfx(app: &mut App) {
    app.motion.trigger_confetti_shower();
    app.motion
        .trigger_popup("CHUNK TUNTAS!", color::GOLD, None);
}

/// Gambar dialog pelajaran. Mengembalikan `true` bila dialog masih terbuka.
pub fn show_lesson(app: &mut App, ctx: &Context, lesson: &mut LessonUi) -> bool {
    let mut open = true;
    let chunk = get_lesson_chunk_by_id(&lesson.chunk_id);
    let total_pages = chunk.map(LessonUi::page_count).unwrap_or(0);
    let title = chunk
        .map(|c| c.title.clone())
        .unwrap_or_else(|| "Pelajaran".to_string());
    let mut close_after = false;
    let mut switch_to_chunk: Option<String> = None;
    let mut jump_to_topic: Option<u32> = None;
    let safe_top = app.safe_top_dp();
    let safe_bottom = app.safe_bottom_dp();

    if lesson.page != lesson.last_rendered_page {
        lesson.last_rendered_page = lesson.page;
        lesson.scroll_to_top_frames = 2;
        lesson.active_symbol_id = None;
        lesson.active_glossary = None;
    }

    let mut modal_state = (
        app,
        lesson,
        &mut close_after,
        &mut switch_to_chunk,
        &mut jump_to_topic,
    );
    theme::show_mobile_modal_with_footer_ctx(
        ctx,
        "modal_lesson",
        &title,
        safe_top,
        safe_bottom,
        &mut open,
        &mut modal_state,
        |ui, (app, lesson, _close_after, switch_to_chunk, jump_to_topic)| {
            let top_anchor = ui
                .allocate_exact_size(Vec2::new(1.0, 0.0), egui::Sense::hover())
                .1;
            if lesson.scroll_to_top_frames > 0 {
                top_anchor.scroll_to_me(Some(egui::Align::TOP));
                lesson.scroll_to_top_frames -= 1;
            }

            // Bilah stepper chunk penuh-lebar di bagian atas isi ("CHUNK X/N").
            show_chunk_stepper_bar(app, ui, lesson, switch_to_chunk);

            // Bilah progres halaman bergaya Duolingo dengan kilau piksel halus.
            if total_pages > 0 {
                let cur_step = (lesson.page + 1).min(total_pages);
                let frac = (cur_step as f32 / total_pages as f32).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round() as u32;
                ui.add_space(5.0);
                theme::colored_bar_with_id(
                    ui,
                    ("lesson_prog", &lesson.chunk_id),
                    frac,
                    color::GREEN,
                    &format!("HAL. {cur_step}/{total_pages} ({pct}%)"),
                );
            }

            // Pemilih 3-mode belajar (Pemula / Standar / Ringkas) 1-ketuk tepat di bawah header/progres.
            ui.add_space(6.0);
            if let Some(next_mode) =
                symbol_decoder::show_learning_mode_bar(ui, app.state.learning_mode, "lesson_mode")
            {
                app.set_learning_mode(next_mode);
                lesson.expert_show_full = false;
                if next_mode == LearningMode::Expert && lesson.page <= 3 {
                    lesson.page = 0;
                    lesson.active_symbol_id = None;
                    lesson.active_glossary = None;
                }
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

            // Transisi geser halus 0,15 dtk (+8 dp -> 0 dp) saat melangkah Balik/Lanjut.
            const PAGE_GLIDE_SECS: f64 = 0.15;
            let f = motion::frame_ctx(ui.ctx());
            let now = current_motion_time(ui.ctx(), f);
            let page_slide_y = if f.quality.is_minimal() {
                lesson.page_changed_at = None;
                0.0_f32
            } else if let Some(started) = lesson.page_changed_at {
                let elapsed = (now - started).max(0.0);
                if elapsed >= PAGE_GLIDE_SECS {
                    lesson.page_changed_at = None;
                    0.0_f32
                } else {
                    motion::request_active_frame(ui.ctx());
                    let eased = motion::ease_out_cubic((elapsed / PAGE_GLIDE_SECS) as f32);
                    motion::pixel_snap((1.0 - eased) * 8.0).clamp(0.0, 8.0)
                }
            } else {
                0.0_f32
            };
            if page_slide_y > 0.0 {
                ui.add_space(page_slide_y);
            }

            show_lesson_body(app, ui, lesson, switch_to_chunk, jump_to_topic);
        },
        |ui, (app, lesson, close_after, switch_to_chunk, _jump_to_topic)| {
            show_lesson_nav(app, ui, lesson, close_after, switch_to_chunk);
        },
    );
    let (app, lesson, _, _, _) = modal_state;

    if let Some(tid) = jump_to_topic {
        flush_summary_if_needed(app, lesson);
        app.open_scroll_for_topic_num(tid);
        return false;
    }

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
    let is_dlc = matches!(siblings.parent, ChunkParent::Topic { floor_id: 7, .. });
    let stepper_box = if is_dlc {
        PixelBox::Purple
    } else {
        PixelBox::Normal
    };

    theme::pixel_box(ui, stepper_box, |ui| {
        let avail_w = ui.available_width();
        let has_prev = idx > 0;
        let has_next = idx + 1 < total;
        let btn_w = theme::TOUCH_MIN;
        let side_used = (if has_prev { btn_w + 8.0 } else { 0.0 })
            + (if has_next { btn_w + 8.0 } else { 0.0 });
        let mid_w = (avail_w - side_used).max(110.0);

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if has_prev {
                if let Some(prev) = siblings.chunks.get(idx - 1) {
                    if theme::pixel_icon_only_button(
                        ui,
                        UiIcon::Back,
                        &format!("Chunk sebelumnya: {}", prev.title),
                        color::DUNGEON,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        *switch_to_chunk = Some(prev.chunk_id.clone());
                    }
                }
            }
            ui.allocate_ui_with_layout(
                Vec2::new(mid_w, theme::TOUCH_MIN),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_width(mid_w);
                    ui.set_max_width(mid_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        if cur_done {
                            sprites::paint_ui_icon(ui, UiIcon::Check, 14.0, color::GREEN);
                        } else if is_dlc {
                            sprites::paint_ui_icon(ui, UiIcon::Dlc, 14.0, color::PURPLE_LIGHT);
                        } else {
                            sprites::paint_ui_icon(ui, UiIcon::Book, 14.0, color::GOLD);
                        }
                        ui.add(
                            egui::Label::new(theme::pixel_text(
                                &format!("CHUNK {}/{}", idx + 1, total),
                                10.0,
                                if is_dlc {
                                    color::PURPLE_LIGHT
                                } else {
                                    color::GOLD
                                },
                            ))
                            .wrap(),
                        );
                    });
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!(
                                "{} · {}/{} selesai",
                                siblings.context_label, done_count, total
                            ),
                            17.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                },
            );
            if has_next {
                if let Some(next) = siblings.chunks.get(idx + 1) {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::pixel_icon_only_button(
                            ui,
                            UiIcon::Play,
                            &format!("Chunk berikutnya: {}", next.title),
                            color::DUNGEON,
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
    jump_to_topic: &mut Option<u32>,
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

    let mode = app.state.learning_mode;
    let merged_terms = merge_chunk_terms(chunk);
    let has_visual = chunk.visual.is_some();
    let has_real = chunk.real_task.is_some();
    let page = lesson.page;
    let mut matched_terms: Vec<LessonTerm> = Vec::new();

    // Mode Expert (Ringkas — Fast-Track Refresher): ganti urutan intro 0..=3 dengan 1 kartu Ringkasan Cepat!
    if lesson.is_expert_fast_track(mode) {
        show_expert_fast_track(
            app,
            ui,
            lesson,
            chunk,
            &merged_terms,
            &mut matched_terms,
            jump_to_topic,
        );
        show_page_glossary_bar(app, ui, &matched_terms, &mut lesson.active_glossary);
        return;
    }

    match page {
        0 => {
            sprites::icon_pixel_label(ui, UiIcon::Sparkle, "TUJUAN BELAJAR", 10.5, color::GOLD);
            ui.add_space(4.0);
            theme::pixel_box(ui, PixelBox::Gold, |ui| {
                render_glossary_text(
                    ui,
                    &chunk.goal,
                    &merged_terms,
                    &mut matched_terms,
                    20.5,
                    color::CREAM,
                );
            });
            if mode == LearningMode::Beginner {
                if let Some(cp) = chunk_pedagogy(&chunk.chunk_id) {
                    if !cp.intuition_bridge.trim().is_empty() {
                        ui.add_space(6.0);
                        theme::pixel_box(ui, PixelBox::Cyan, |ui| {
                            sprites::icon_pixel_label(
                                ui,
                                UiIcon::Sparkle,
                                "JEMBATAN INTUISI (TANPA RUMUS)",
                                9.5,
                                color::CYAN,
                            );
                            ui.add_space(3.0);
                            render_glossary_text(
                                ui,
                                &cp.intuition_bridge,
                                &merged_terms,
                                &mut matched_terms,
                                19.5,
                                color::CREAM,
                            );
                        });
                    }
                }
            }
            if let Some(ml) = chunk_mini_lab(chunk) {
                ui.add_space(6.0);
                theme::pixel_box(ui, PixelBox::Cyan, |ui| {
                    sprites::icon_label(
                        ui,
                        UiIcon::Flask,
                        &format!("Dilengkapi Mini-Lab interaktif ({ml}) di halaman Rumus!"),
                        18.5,
                        color::GOLD,
                    );
                });
            }
        }
        1 => {
            sprites::icon_pixel_label(ui, UiIcon::Book, "ISTILAH KUNCI", 10.5, color::GOLD);
            ui.add_space(4.0);
            if merged_terms.is_empty() {
                ui.add(
                    egui::Label::new(theme::vt_text(
                        "Tidak ada istilah baru pada chunk ini.",
                        19.5,
                        color::MUTED,
                    ))
                    .wrap(),
                );
            } else {
                for term in &merged_terms {
                    theme::pixel_box(ui, PixelBox::Normal, |ui| {
                        ui.add(
                            egui::Label::new(theme::pixel_text(&term.term, 10.5, color::CYAN))
                                .wrap(),
                        );
                        ui.add_space(2.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(&term.plain, 19.5, color::CREAM))
                                .wrap(),
                        );
                    });
                    ui.add_space(4.0);
                }
            }
        }
        2 => {
            sprites::icon_pixel_label(ui, UiIcon::Scroll, "ADEGAN", 10.5, color::GOLD);
            ui.add_space(4.0);
            let f = motion::frame_ctx(ui.ctx());
            let avatar_id = app.state.avatar_id.clone();
            for (line_idx, line) in chunk.scene.iter().enumerate() {
                let is_mentor = line.who.eq_ignore_ascii_case("rune");
                let (box_style, name_col) = if is_mentor {
                    (PixelBox::Gold, color::GOLD)
                } else {
                    (PixelBox::Normal, color::CYAN)
                };
                theme::pixel_box(ui, box_style, |ui| {
                    let avail_w = ui.available_width().max(140.0);
                    let portrait_sz = 36.0_f32;
                    let gap = 8.0_f32;
                    let text_w = (avail_w - portrait_sz - gap).max(100.0);

                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        let (p_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(portrait_sz), egui::Sense::hover());
                        if ui.is_rect_visible(p_rect) {
                            let painter = ui.painter();
                            painter.rect_filled(
                                p_rect,
                                0.0,
                                if is_mentor {
                                    color::PANEL_DARK
                                } else {
                                    color::DUNGEON
                                },
                            );
                            painter.rect_stroke(
                                p_rect,
                                0.0,
                                Stroke::new(2.0, name_col),
                                StrokeKind::Inside,
                            );
                            let sprite_rect = p_rect.shrink(3.0);
                            let bob = SpriteMotion::IdleBob {
                                phase: (line_idx as f32) * 1.15,
                            };
                            if is_mentor {
                                sprites::draw_animated(
                                    painter,
                                    sprite_rect,
                                    &sprites::AVATAR,
                                    color::GOLD,
                                    bob,
                                    f,
                                );
                            } else {
                                sprites::draw_avatar_animated(
                                    painter,
                                    sprite_rect,
                                    &avatar_id,
                                    bob,
                                    f,
                                );
                            }
                        }

                        ui.allocate_ui_with_layout(
                            Vec2::new(text_w, 0.0),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_min_width(text_w);
                                ui.set_max_width(text_w);
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                ui.add(
                                    egui::Label::new(theme::pixel_text(&line.who, 10.0, name_col))
                                        .wrap(),
                                );
                                ui.add_space(2.0);
                                render_glossary_text(
                                    ui,
                                    &line.text,
                                    &merged_terms,
                                    &mut matched_terms,
                                    20.0,
                                    color::CREAM,
                                );
                            },
                        );
                    });
                });
                ui.add_space(4.0);
            }
        }
        3 => show_guess(app, ui, lesson, chunk, &merged_terms, &mut matched_terms),
        _ => {
            let mut p = page - 4;
            if has_visual {
                if p == 0 {
                    if let Some(visual) = &chunk.visual {
                        sprites::icon_pixel_label(ui, UiIcon::Eye, "VISUAL", 10.5, color::GOLD);
                        ui.add_space(4.0);
                        show_visual_with_highlights(ui, visual, &[], &mut app.scroll);
                    }
                    return;
                }
                p -= 1;
            }
            match p {
                0 => show_steps_page(
                    app,
                    ui,
                    lesson,
                    chunk,
                    &merged_terms,
                    &mut matched_terms,
                    jump_to_topic,
                ),
                1 => show_formula_page(
                    app,
                    ui,
                    lesson,
                    chunk,
                    &merged_terms,
                    &mut matched_terms,
                    jump_to_topic,
                ),
                2 => show_practice(app, ui, lesson, chunk, &merged_terms, &mut matched_terms),
                3 => {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Cross,
                        "KESALAHAN UMUM",
                        10.5,
                        color::RED,
                    );
                    ui.add_space(4.0);
                    theme::pixel_box(ui, PixelBox::Red, |ui| {
                        render_glossary_text(
                            ui,
                            &chunk.common_mistake,
                            &merged_terms,
                            &mut matched_terms,
                            20.0,
                            color::CREAM,
                        );
                    });
                }
                _ => {
                    let mut q = p - 4;
                    if has_real {
                        if q == 0 {
                            show_real_task(
                                app,
                                ui,
                                lesson,
                                chunk,
                                &merged_terms,
                                &mut matched_terms,
                            );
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

fn show_expert_fast_track(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
    jump_to_topic: &mut Option<u32>,
) {
    let cp = chunk_pedagogy(&chunk.chunk_id);

    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Crown,
            "RINGKASAN CEPAT (MODE EXPERT)",
            9.5,
            color::GOLD,
        );
        ui.add_space(4.0);

        // 1. Poin intisari (`quickRecap` atau fallback `[chunk.goal, chunk.formula.read_aloud]`).
        if let Some(recap) = cp.filter(|p| !p.quick_recap.is_empty()).map(|p| &p.quick_recap) {
            for (idx, bullet) in recap.iter().enumerate() {
                if idx > 0 {
                    ui.add_space(3.0);
                }
                render_glossary_text(
                    ui,
                    &format!("• {bullet}"),
                    terms,
                    matched_terms,
                    18.5,
                    color::CREAM,
                );
            }
        } else {
            let mut idx = 0usize;
            for fallback in [&chunk.goal, &chunk.formula.read_aloud] {
                if !fallback.trim().is_empty() {
                    if idx > 0 {
                        ui.add_space(3.0);
                    }
                    render_glossary_text(
                        ui,
                        &format!("• {fallback}"),
                        terms,
                        matched_terms,
                        18.5,
                        color::CREAM,
                    );
                    idx += 1;
                }
            }
        }

        // 2. Kotak rumus formal ringkas + Dekoder Simbol lipat (Expert).
        if !chunk.formula.lines.is_empty() {
            ui.add_space(6.0);
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(Stroke::new(1.5, color::GOLD))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for line in &chunk.formula.lines {
                        ui.add(
                            egui::Label::new(theme::mono_text(line, 13.5, color::CREAM)).wrap(),
                        );
                    }
                });
            ui.add_space(5.0);
            let mut formula_texts: Vec<&str> =
                chunk.formula.lines.iter().map(String::as_str).collect();
            if !chunk.formula.read_aloud.trim().is_empty() {
                formula_texts.push(&chunk.formula.read_aloud);
            }
            let sym_out = symbol_decoder::show_symbol_chip_bar(
                ui,
                &format!("lesson_expert_fast_{}", chunk.chunk_id),
                &formula_texts,
                &mut lesson.active_symbol_id,
                LearningMode::Expert,
                true,
            );
            if sym_out.toggled_symbol {
                app.play_sfx(SfxKind::Click);
            }
            if let Some(tid) = sym_out.clicked_topic_id {
                *jump_to_topic = Some(tid);
            }
        }

        // 3. Pengingat 1-baris merah Kesalahan Umum.
        if !chunk.common_mistake.trim().is_empty() {
            ui.add_space(6.0);
            egui::Frame::default()
                .fill(color::RED_BOX_BG)
                .stroke(Stroke::new(1.5, color::RED))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Cross,
                        "KESALAHAN UMUM",
                        8.5,
                        color::RED,
                    );
                    ui.add_space(2.0);
                    render_glossary_text(
                        ui,
                        &chunk.common_mistake,
                        terms,
                        matched_terms,
                        18.0,
                        color::CREAM,
                    );
                });
        }

        // 4. CTA utama hijau: lompat langsung ke halaman Latihan.
        ui.add_space(8.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Play,
            "Langsung ke Latihan (Uji Cepat)",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            lesson.page = LessonUi::practice_page_index(chunk);
            lesson.active_glossary = None;
            lesson.active_symbol_id = None;
            lesson.scroll_to_top_frames = 2;
            mark_page_changed(ui.ctx(), lesson);
            app.play_sfx(SfxKind::Click);
        }

        // 5. Tombol sekunder: buka penjelasan lengkap (0..=3, visual, langkah, rumus).
        ui.add_space(4.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Book,
            "Buka Penjelasan Lengkap",
            color::DUNGEON,
            color::CYAN,
        )
        .clicked()
        {
            lesson.expert_show_full = true;
            lesson.active_symbol_id = None;
            lesson.scroll_to_top_frames = 2;
            mark_page_changed(ui.ctx(), lesson);
            app.play_sfx(SfxKind::Click);
        }
    });
}

fn render_step_note_tip(ui: &mut Ui, note: &str) {
    let font_id = active_glossary_font_id(18.0);
    let mut job = LayoutJob::default();
    job.append(
        "Kenapa begitu? ",
        0.0,
        TextFormat {
            font_id: font_id.clone(),
            color: color::CYAN,
            ..Default::default()
        },
    );
    job.append(
        theme::sanitize_display_text(note).as_ref(),
        0.0,
        TextFormat {
            font_id,
            color: color::CREAM,
            ..Default::default()
        },
    );
    ui.add(egui::Label::new(job).wrap());
}

fn show_steps_page(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
    jump_to_topic: &mut Option<u32>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Book, "LANGKAH DEMI LANGKAH", 10.5, color::GOLD);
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
        show_visual_with_highlights(ui, visual, active_hl, &mut app.scroll);
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Ketuk langkah di bawah untuk menyorot bagian visualnya:",
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
    }

    let mode = app.state.learning_mode;
    let total_steps = chunk.steps.len();
    for (i, step) in chunk.steps.iter().enumerate() {
        let is_active = chunk.visual.is_some() && i == lesson.active_step;
        let box_style = if is_active {
            PixelBox::Gold
        } else {
            PixelBox::Normal
        };
        theme::pixel_box(ui, box_style, |ui| {
            let step_label = format!("LANGKAH {}/{}", i + 1, total_steps);
            let step_col = if is_active { color::GOLD } else { color::CYAN };
            let has_hl_btn = chunk.visual.is_some() && !step.highlight.is_empty();
            if has_hl_btn {
                let btn_label = if is_active {
                    "Disorot"
                } else {
                    "Sorot Visual"
                };
                let label_w = ui
                    .painter()
                    .layout_no_wrap(
                        step_label.clone(),
                        FontId::new(9.5, FontFamily::Name(theme::FONT_PIXEL.into())),
                        step_col,
                    )
                    .size()
                    .x;
                let btn_font = match theme::current_reading_font() {
                    ReadingFont::Comfortable => {
                        FontId::new(15.5, FontFamily::Name(theme::FONT_READABLE.into()))
                    }
                    ReadingFont::Retro => FontId::new(20.0, FontFamily::Name(theme::FONT_VT.into())),
                };
                let btn_text_w = ui
                    .painter()
                    .layout_no_wrap(btn_label.to_owned(), btn_font, color::CREAM)
                    .size()
                    .x;
                // Lebar chip: 2×12 padding + 16 ikon + 8 gap + teks + 4 buffer.
                let chip_est_w = (48.0 + btn_text_w + 4.0).max(theme::TOUCH_MIN);

                if label_w + 8.0 + chip_est_w <= ui.available_width() {
                    ui.horizontal(|ui| {
                        ui.label(theme::pixel_text(&step_label, 9.5, step_col));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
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
                    });
                } else {
                    ui.label(theme::pixel_text(&step_label, 9.5, step_col));
                    ui.add_space(4.0);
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
                }
            } else {
                ui.label(theme::pixel_text(&step_label, 9.5, step_col));
            }
            ui.add_space(3.0);
            render_glossary_text(
                ui,
                &step.text,
                terms,
                matched_terms,
                19.5,
                color::CREAM,
            );
            if mode == LearningMode::Beginner {
                if let Some(note) = chunk_step_note(&chunk.chunk_id, i) {
                    ui.add_space(5.0);
                    egui::Frame::default()
                        .fill(color::CYAN_BOX_BG)
                        .stroke(Stroke::new(1.5, color::CYAN))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            render_step_note_tip(ui, note);
                        });
                }
            }
        });
        ui.add_space(4.0);
    }

    // Dekoder Simbol memindai seluruh teks langkah (boleh lompat ke scroll topik terkait).
    let step_texts: Vec<&str> = chunk.steps.iter().map(|s| s.text.as_str()).collect();
    let sym_out = symbol_decoder::show_symbol_chip_bar(
        ui,
        &format!("lesson_steps_{}", chunk.chunk_id),
        &step_texts,
        &mut lesson.active_symbol_id,
        mode,
        true,
    );
    if sym_out.toggled_symbol {
        app.play_sfx(SfxKind::Click);
    }
    if let Some(tid) = sym_out.clicked_topic_id {
        *jump_to_topic = Some(tid);
    }
}

fn show_formula_page(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
    jump_to_topic: &mut Option<u32>,
) {
    let mode = app.state.learning_mode;
    sprites::icon_pixel_label(ui, UiIcon::Sparkle, "RUMUS & INTISARI", 10.5, color::GOLD);
    ui.add_space(4.0);
    if let Some(ft) = &chunk.formula_title {
        ui.add(egui::Label::new(theme::vt_text(ft, 19.5, color::GOLD)).wrap());
        ui.add_space(2.0);
    }

    if mode == LearningMode::Beginner {
        // Plain-First: bahasa sehari-hari DULU di atas kotak rumus formal!
        theme::pixel_box(ui, PixelBox::Green, |ui| {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Book,
                "ARTINYA DALAM BAHASA SEHARI-HARI",
                9.5,
                color::GREEN,
            );
            ui.add_space(3.0);
            render_glossary_text(
                ui,
                &chunk.formula.read_aloud,
                terms,
                matched_terms,
                19.5,
                color::CREAM,
            );
        });
        ui.add_space(6.0);
        ui.label(theme::pixel_text("NOTASI FORMAL:", 8.5, color::GOLD));
        ui.add_space(2.0);
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(Stroke::new(2.0, color::GOLD))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for line in &chunk.formula.lines {
                    ui.add(egui::Label::new(theme::mono_text(line, 14.0, color::CREAM)).wrap());
                }
            });
    } else {
        // Standar & Expert: urutan klasik v2.1.0 (rumus formal di atas, lalu DIBACA).
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(Stroke::new(2.0, color::GOLD))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for line in &chunk.formula.lines {
                    ui.add(egui::Label::new(theme::mono_text(line, 14.0, color::CREAM)).wrap());
                }
            });
        ui.add_space(6.0);
        ui.label(theme::pixel_text("DIBACA:", 9.5, color::CYAN));
        render_glossary_text(
            ui,
            &chunk.formula.read_aloud,
            terms,
            matched_terms,
            19.0,
            color::MUTED,
        );
    }

    // Dekoder Simbol memindai seluruh baris rumus + read_aloud (`allow_topic_jump: true`).
    let mut formula_texts: Vec<&str> = chunk.formula.lines.iter().map(String::as_str).collect();
    if !chunk.formula.read_aloud.trim().is_empty() {
        formula_texts.push(&chunk.formula.read_aloud);
    }
    ui.add_space(6.0);
    let sym_out = symbol_decoder::show_symbol_chip_bar(
        ui,
        &format!("lesson_formula_{}", chunk.chunk_id),
        &formula_texts,
        &mut lesson.active_symbol_id,
        mode,
        true,
    );
    if sym_out.toggled_symbol {
        app.play_sfx(SfxKind::Click);
    }
    if let Some(tid) = sym_out.clicked_topic_id {
        *jump_to_topic = Some(tid);
    }

    // Tanamkan mini-lab interaktif langsung di halaman Rumus bila chunk memilikinya
    // (mendukung `miniLab` & alias `miniLabId`, seluruh 12 slider lab + 7 predict sandbox)!
    if let Some(kind) = chunk_mini_lab(chunk) {
        ui.add_space(6.0);
        scroll::show_mini_lab_inline(kind, &mut app.scroll, ui);
    }
}

fn show_guess(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Sparkle, "TEBAKAN PEMBUKA", 11.0, color::GOLD);
    ui.add_space(4.0);
    render_glossary_text(
        ui,
        &chunk.guess.question,
        terms,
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
                        terms,
                        matched_terms,
                        19.5,
                        color::GOLD,
                    );
                },
            );
        }
    }

    // Dekoder Simbol tanpa lompat topik (`allow_topic_jump: false`) agar pemain bisa
    // memeriksa arti simbol pada soal tebakan tanpa meninggalkan pelajaran.
    let mut guess_texts: Vec<&str> = Vec::with_capacity(2 + lesson.guess_options.len());
    guess_texts.push(&chunk.guess.question);
    for opt in &lesson.guess_options {
        guess_texts.push(&opt.text);
    }
    if lesson.guess_selected.is_some() {
        guess_texts.push(&chunk.guess.reveal);
    }
    ui.add_space(4.0);
    let sym_out = symbol_decoder::show_symbol_chip_bar(
        ui,
        &format!("lesson_guess_{}", chunk.chunk_id),
        &guess_texts,
        &mut lesson.active_symbol_id,
        app.state.learning_mode,
        false,
    );
    if sym_out.toggled_symbol {
        app.play_sfx(SfxKind::Click);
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
        let safe_text = theme::sanitize_display_text(&seg.text);
        match seg.kind {
            GlossarySegmentKind::Text => {
                job.append(
                    safe_text.as_ref(),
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
                    safe_text.as_ref(),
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
    ui.add(egui::Label::new(job).wrap());
}

fn render_wrapped_glossary_chip(
    ui: &mut Ui,
    id_salt: (&str, &str),
    label: &str,
    active: bool,
    row_max_w: f32,
) -> egui::Response {
    let pad_x = 10.0_f32;
    let pad_y = 8.0_f32;
    let icon_size = 14.0_f32;
    let icon_gap = 6.0_f32;
    let max_chip_w = row_max_w.max(theme::TOUCH_MIN);
    let max_text_w = (max_chip_w - pad_x * 2.0 - icon_size - icon_gap).max(32.0);

    let (bg, fg, border) = if active {
        (color::GREEN, color::ABYSS, color::CREAM)
    } else {
        (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
    };
    let font_id = active_glossary_font_id(18.5);
    let clean = theme::sanitize_display_text(label).into_owned();
    let galley = ui.painter().layout(clean, font_id, fg, max_text_w);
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
        let fill = if resp.hovered() && !active {
            lighten_color(bg, 16)
        } else {
            bg
        };
        let stroke_col = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            border
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, stroke_col),
            StrokeKind::Inside,
        );

        let start_x = (rect.center().x - content_w * 0.5).max(rect.left() + pad_x);
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        sprites::draw_ui_icon(painter, icon_rect, UiIcon::Book, fg);
        let text_pos = Pos2::new(
            icon_rect.right() + icon_gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);
    }

    resp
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
    let row_max_w = ui.available_width().max(theme::TOUCH_MIN);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        for term in matched_terms {
            let is_open = active_glossary
                .as_ref()
                .map(|a| a.term == term.term)
                .unwrap_or(false);
            if render_wrapped_glossary_chip(
                ui,
                ("lesson_glossary_chip", term.term.as_str()),
                &term.term,
                is_open,
                row_max_w,
            )
            .clicked()
            {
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
                ui.add(egui::Label::new(theme::vt_text(&active.plain, 19.5, color::CREAM)).wrap());
            });
        }
    }
}

// ============================================================================
// PAINTER GRAFIS VISUAL PELAJARAN (`egui::Painter`)
// ============================================================================

fn show_visual_with_highlights(
    ui: &mut Ui,
    visual: &LessonVisual,
    highlights: &[String],
    scroll: &mut scroll::ScrollUi,
) {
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
        LessonVisual::CodeBlock { lines, language } => {
            paint_code_block_visual(ui, lines, language.as_deref(), highlights)
        }
        LessonVisual::InteractiveLab {
            lab_id,
            title,
            config,
        } => paint_interactive_lab_visual(ui, lab_id, title.as_deref(), config.as_ref(), scroll),
        LessonVisual::Unknown => {
            ui.label(theme::vt_text("Visual tidak dikenal.", 20.0, color::MUTED));
        }
    }
}

/// 6. Lab Interaktif (`InteractiveLab`): menampilkan judul opsional + lab eksplorasi bebas
///    melalui `scroll::show_mini_lab_inline_with_config` (mendukung seluruh 12 slider lab & 7 sandbox).
fn paint_interactive_lab_visual(
    ui: &mut Ui,
    lab_id: &str,
    title: Option<&str>,
    config: Option<&serde_json::Value>,
    scroll: &mut scroll::ScrollUi,
) {
    let recognized = SandboxKind::parse(lab_id).is_some()
        || scroll::try_resolve_slider_lab_kind(lab_id).is_some();
    if recognized {
        scroll::show_mini_lab_inline_with_config(lab_id, title, config, scroll, ui);
    } else {
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
                sprites::icon_pixel_label(ui, UiIcon::Flask, t, 10.0, color::GOLD);
                ui.add_space(3.0);
            }
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!("Lab interaktif ({lab_id}) belum tersedia."),
                    18.5,
                    color::MUTED,
                ))
                .wrap(),
            );
        });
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
            let track_w = ui.available_width().max(120.0);
            ui.set_min_width(track_w);
            for (idx, item) in items.iter().enumerate() {
                let is_hl = highlights.iter().any(|h| h == &item.id);
                let base_col = VISUAL_PALETTE[idx % VISUAL_PALETTE.len()];
                let bar_col = if any_hl && !is_hl {
                    dim_color(base_col, 95)
                } else {
                    base_col
                };

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &item.label,
                            18.5,
                            if is_hl { color::GOLD } else { color::CREAM },
                        ))
                        .wrap(),
                    );
                    ui.label(theme::mono_text(
                        &format!("[{}]", format_bar_value(item.value)),
                        13.0,
                        if is_hl { color::GOLD } else { base_col },
                    ));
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
            let avail_w = ui.available_width().max(140.0);
            ui.set_min_width(avail_w);
            let cell = (avail_w / cols as f32).clamp(4.0, 24.0);
            let grid_w = (cell * cols as f32).min(avail_w);
            let grid_h = cell * rows as f32;

            let (canvas, _) =
                ui.allocate_exact_size(Vec2::new(avail_w, grid_h + 6.0), egui::Sense::hover());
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
                            StrokeKind::Inside,
                        );
                    }
                }
            }

            ui.add_space(6.0);
            // Legenda warna + bentuk (bungkus otomatis agar tidak pernah meluber)
            for (gi, g) in groups.iter().enumerate() {
                let col = VISUAL_PALETTE[gi % VISUAL_PALETTE.len()];
                let is_hl = highlights.iter().any(|h| h == &g.id);
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (swatch, _) =
                        ui.allocate_exact_size(Vec2::splat(16.0), egui::Sense::hover());
                    paint_group_marker(
                        ui.painter(),
                        swatch.center(),
                        5.5,
                        gi,
                        col,
                        is_hl,
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("{} ({})", g.label, g.count),
                            18.0,
                            if is_hl { color::GOLD } else { color::CREAM },
                        ))
                        .wrap(),
                    );
                });
            }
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
            let canvas_w = ui.available_width().clamp(160.0, 380.0);
            ui.set_min_width(canvas_w);
            if let Some(l) = line {
                let sign = if l.c >= 0.0 { "+" } else { "-" };
                ui.add(
                    egui::Label::new(theme::mono_text(
                        &format!(
                            "Garis: y = {}x {} {}",
                            format_matrix_cell(l.m),
                            sign,
                            format_matrix_cell(l.c.abs())
                        ),
                        13.5,
                        if line_hl { color::GOLD } else { color::CYAN },
                    ))
                    .wrap(),
                );
                ui.add_space(2.0);
            }

            let canvas_h = 190.0;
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

/// Apakah matriks merupakan matriks angka murni tanpa header baris/kolom.
fn is_pure_matrix(m: &MatrixDef) -> bool {
    let has_row = m.row_labels.as_ref().map(|v| !v.is_empty()).unwrap_or(false);
    let has_col = m.col_labels.as_ref().map(|v| !v.is_empty()).unwrap_or(false);
    !has_row && !has_col
}

/// Hitung dimensi bersih satu matriks murni sebelum digambar agar baris bisa dibungkus
/// secara deterministik (karena `egui::Frame` di dalam `horizontal_wrapped` tidak tahu
/// lebar akhirnya sebelum selesai digambar).
struct PureMatrixMetrics {
    n_rows: usize,
    n_cols: usize,
    col_w: f32,
    cell_h: f32,
    grid_w: f32,
    total_h: f32,
    box_w: f32,
}

fn measure_pure_matrix(ui: &Ui, m: &MatrixDef, outer_avail_w: f32) -> Option<PureMatrixMetrics> {
    let n_rows = m.rows.len();
    let n_cols = m.rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if n_rows == 0 || n_cols == 0 {
        return None;
    }
    let max_val_chars = m
        .rows
        .iter()
        .flat_map(|r| r.iter())
        .map(|v| format_matrix_cell(*v).chars().count())
        .max()
        .unwrap_or(2);
    let bracket_pad = 8.0;
    let max_inner_w = (outer_avail_w - 22.0).max(96.0);
    let natural_col_w = (max_val_chars as f32 * 8.5 + 18.0).clamp(40.0, 64.0);
    let col_w = natural_col_w.min(((max_inner_w - bracket_pad * 2.0) / n_cols as f32).max(28.0));
    let cell_h = 28.0;
    let grid_w = (n_cols as f32 * col_w) + bracket_pad * 2.0;
    let total_h = (n_rows as f32 * cell_h) + 4.0;
    let title_w = ui
        .painter()
        .layout_no_wrap(
            format!("MATRIKS {}", m.id),
            FontId::new(9.5, FontFamily::Name(theme::FONT_PIXEL.into())),
            color::GOLD,
        )
        .size()
        .x;
    // Frame padding (2×8) + stroke (2×2) + kecil buffer 2 dp.
    let box_w = grid_w.max(title_w) + 22.0;
    Some(PureMatrixMetrics {
        n_rows,
        n_cols,
        col_w,
        cell_h,
        grid_w,
        total_h,
        box_w,
    })
}

/// 4. Grid Matriks (`MatrixGrid`): sel berbingkai tajam tanpa `ScrollArea::horizontal`
///    bersarang (menghilangkan perangkap gulir sentuh). Matriks angka murni 1–4 kolom
///    diringkas rapat sesuai jumlah kolomnya dan dibagi ke baris-baris yang dijamin muat
///    di dalam lebar layar 320–360 dp; matriks berlabel membungkus teks header dinamis.
fn paint_matrix_grid_visual(ui: &mut Ui, matrices: &[MatrixDef], highlights: &[String]) {
    let outer_avail_w = ui.available_width().max(160.0);
    let gap = 6.0_f32;
    let mut i = 0usize;
    while i < matrices.len() {
        if is_pure_matrix(&matrices[i]) {
            let start = i;
            while i < matrices.len() && is_pure_matrix(&matrices[i]) {
                i += 1;
            }
            // Bagi matriks murni ke dalam baris-baris deterministik yang pasti ≤ outer_avail_w.
            let mut rows: Vec<Vec<(&MatrixDef, PureMatrixMetrics)>> = Vec::new();
            let mut cur_row: Vec<(&MatrixDef, PureMatrixMetrics)> = Vec::new();
            let mut cur_w = 0.0_f32;
            for m in &matrices[start..i] {
                let Some(metrics) = measure_pure_matrix(ui, m, outer_avail_w) else {
                    continue;
                };
                let needed = if cur_row.is_empty() {
                    metrics.box_w
                } else {
                    gap + metrics.box_w
                };
                if !cur_row.is_empty() && cur_w + needed > outer_avail_w {
                    rows.push(std::mem::take(&mut cur_row));
                    cur_w = 0.0;
                }
                cur_w += if cur_row.is_empty() {
                    metrics.box_w
                } else {
                    gap + metrics.box_w
                };
                cur_row.push((m, metrics));
            }
            if !cur_row.is_empty() {
                rows.push(cur_row);
            }
            for row in rows {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (m, metrics) in row {
                        paint_single_pure_matrix(ui, m, &metrics, highlights);
                    }
                });
                ui.add_space(4.0);
            }
        } else {
            paint_single_labeled_matrix(ui, i, &matrices[i], highlights, outer_avail_w);
            ui.add_space(4.0);
            i += 1;
        }
    }
}

fn paint_single_pure_matrix(
    ui: &mut Ui,
    m: &MatrixDef,
    metrics: &PureMatrixMetrics,
    highlights: &[String],
) {
    let cell_font = FontId::new(13.0, FontFamily::Monospace);
    let bracket_pad = 8.0;
    let col_w = metrics.col_w;
    let cell_h = metrics.cell_h;
    let n_rows = metrics.n_rows;
    let n_cols = metrics.n_cols;

    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(theme::pixel_text(
                    &format!("MATRIKS {}", m.id),
                    9.5,
                    color::GOLD,
                ));
                ui.add_space(4.0);
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(metrics.grid_w, metrics.total_h),
                    egui::Sense::hover(),
                );
                let painter = ui.painter();
                let grid_left = rect.left() + bracket_pad;
                let grid_top = rect.top() + 2.0;

                for (ri, row) in m.rows.iter().enumerate() {
                    let y = grid_top + ri as f32 * cell_h;
                    for (ci, &val) in row.iter().enumerate() {
                        let cr = Rect::from_min_size(
                            Pos2::new(grid_left + ci as f32 * col_w, y),
                            Vec2::new(col_w, cell_h),
                        );
                        let is_hl = is_matrix_cell_highlighted(&m.id, ri, ci, highlights);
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

                // Kurung siku matriks
                let b_top = grid_top;
                let b_bot = grid_top + n_rows as f32 * cell_h;
                let lx = grid_left - 4.0;
                let rx = grid_left + n_cols as f32 * col_w + 4.0;
                let st = Stroke::new(2.0, color::GOLD);
                painter.line_segment([Pos2::new(lx, b_top), Pos2::new(lx, b_bot)], st);
                painter.line_segment([Pos2::new(lx, b_top), Pos2::new(lx + 5.0, b_top)], st);
                painter.line_segment([Pos2::new(lx, b_bot), Pos2::new(lx + 5.0, b_bot)], st);
                painter.line_segment([Pos2::new(rx, b_top), Pos2::new(rx, b_bot)], st);
                painter.line_segment([Pos2::new(rx, b_top), Pos2::new(rx - 5.0, b_top)], st);
                painter.line_segment([Pos2::new(rx, b_bot), Pos2::new(rx - 5.0, b_bot)], st);
            });
        });
}

fn paint_single_labeled_matrix(
    ui: &mut Ui,
    mi: usize,
    m: &MatrixDef,
    highlights: &[String],
    outer_avail_w: f32,
) {
    let n_rows = m.rows.len();
    let n_cols = m.rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if n_rows == 0 || n_cols == 0 {
        return;
    }
    let has_row_labels = m.row_labels.as_ref().map(|v| !v.is_empty()).unwrap_or(false);
    let has_col_labels = m.col_labels.as_ref().map(|v| !v.is_empty()).unwrap_or(false);

    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let inner_w = (outer_avail_w - 20.0).max(160.0);
            ui.set_min_width(inner_w);

            let row_hdr_w = if has_row_labels {
                (inner_w * 0.30).clamp(66.0, 96.0)
            } else {
                0.0
            };
            let data_avail = (inner_w - row_hdr_w).max(110.0);
            const MIN_COL_W: f32 = 52.0;
            let visible_cols = ((data_avail / MIN_COL_W).floor() as usize).clamp(1, n_cols);
            let needs_pan = visible_cols < n_cols;

            let pan_id = ui.scope_id().with(("matrix_col_pan", m.id.as_str(), mi));
            let mut col_offset = if needs_pan {
                ui.ctx()
                    .data(|d| d.get_temp::<usize>(pan_id))
                    .unwrap_or(0)
                    .min(n_cols.saturating_sub(visible_cols))
            } else {
                0
            };

            ui.horizontal_wrapped(|ui| {
                ui.label(theme::pixel_text(
                    &format!("MATRIKS {}", m.id),
                    9.5,
                    color::GOLD,
                ));
                if needs_pan {
                    let end_col = (col_offset + visible_cols).min(n_cols);
                    ui.label(theme::vt_text(
                        &format!("Kolom {}–{}/{}", col_offset + 1, end_col, n_cols),
                        16.5,
                        color::MUTED,
                    ));
                    if col_offset > 0
                        && theme::pixel_icon_chip(ui, UiIcon::Back, "Kiri", false).clicked()
                    {
                        col_offset = col_offset.saturating_sub(1);
                    }
                    if col_offset + visible_cols < n_cols
                        && theme::pixel_icon_chip(ui, UiIcon::Play, "Kanan", false).clicked()
                    {
                        col_offset = (col_offset + 1).min(n_cols - visible_cols);
                    }
                    ui.ctx().data_mut(|d| d.insert_temp(pan_id, col_offset));
                }
            });
            ui.add_space(4.0);

            let cell_font = FontId::new(13.0, FontFamily::Monospace);
            let header_font = FontId::new(11.0, FontFamily::Proportional);
            let col_w = (data_avail / visible_cols as f32).min(120.0);
            let vis_range = col_offset..(col_offset + visible_cols).min(n_cols);

            // Ukur tinggi header kolom terbungkus agar label panjang (mis. m6c1) tidak pernah terpotong.
            let col_galleys: Vec<std::sync::Arc<egui::Galley>> = if let Some(labels) = &m.col_labels
            {
                vis_range
                    .clone()
                    .map(|ci| {
                        let txt = labels.get(ci).map(|s| s.as_str()).unwrap_or("");
                        let safe = theme::sanitize_display_text(txt).into_owned();
                        ui.painter().layout(
                            safe,
                            header_font.clone(),
                            color::CYAN,
                            (col_w - 8.0).max(28.0),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let hdr_h = if has_col_labels {
                col_galleys
                    .iter()
                    .map(|g| g.size().y)
                    .fold(18.0_f32, f32::max)
                    + 10.0
            } else {
                0.0
            };

            let row_galleys: Vec<Option<std::sync::Arc<egui::Galley>>> = (0..n_rows)
                .map(|ri| {
                    m.row_labels.as_ref().map(|labels| {
                        let txt = labels.get(ri).map(|s| s.as_str()).unwrap_or("");
                        let safe = theme::sanitize_display_text(txt).into_owned();
                        ui.painter().layout(
                            safe,
                            header_font.clone(),
                            color::CYAN,
                            (row_hdr_w - 10.0).max(36.0),
                        )
                    })
                })
                .collect();
            let row_heights: Vec<f32> = row_galleys
                .iter()
                .map(|g| g.as_ref().map(|gl| gl.size().y + 10.0).unwrap_or(28.0).max(28.0))
                .collect();

            let total_w = row_hdr_w + (vis_range.len() as f32 * col_w);
            let total_h = hdr_h + row_heights.iter().sum::<f32>() + 4.0;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(total_w, total_h), egui::Sense::hover());
            let painter = ui.painter();
            let grid_left = rect.left() + row_hdr_w;
            let grid_top = rect.top() + hdr_h + 2.0;

            // Header kolom
            if has_col_labels {
                for (vis_idx, galley) in col_galleys.into_iter().enumerate() {
                    let hr = Rect::from_min_size(
                        Pos2::new(grid_left + vis_idx as f32 * col_w, rect.top() + 2.0),
                        Vec2::new(col_w, hdr_h),
                    );
                    painter.rect_filled(hr, 0.0, color::DUNGEON);
                    painter.rect_stroke(
                        hr,
                        0.0,
                        Stroke::new(1.0, color::BORDER_LIGHT),
                        StrokeKind::Inside,
                    );
                    let pos = Pos2::new(
                        (hr.center().x - galley.size().x * 0.5).max(hr.left() + 4.0),
                        hr.center().y - galley.size().y * 0.5,
                    );
                    painter.galley(pos, galley, color::CYAN);
                }
            }

            // Baris data + header baris
            let mut y = grid_top;
            for (ri, row) in m.rows.iter().enumerate() {
                let rh = row_heights[ri];
                if let Some(galley) = &row_galleys[ri] {
                    let rr = Rect::from_min_size(Pos2::new(rect.left(), y), Vec2::new(row_hdr_w, rh));
                    painter.rect_filled(rr, 0.0, color::DUNGEON);
                    painter.rect_stroke(
                        rr,
                        0.0,
                        Stroke::new(1.0, color::BORDER_LIGHT),
                        StrokeKind::Inside,
                    );
                    let pos = Pos2::new(rr.left() + 5.0, rr.center().y - galley.size().y * 0.5);
                    painter.galley(pos, galley.clone(), color::CYAN);
                }
                for (vis_idx, ci) in vis_range.clone().enumerate() {
                    let val = row.get(ci).copied().unwrap_or(0.0);
                    let cr = Rect::from_min_size(
                        Pos2::new(grid_left + vis_idx as f32 * col_w, y),
                        Vec2::new(col_w, rh),
                    );
                    let is_hl = is_matrix_cell_highlighted(&m.id, ri, ci, highlights);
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
                y += rh;
            }
        });
}

fn is_code_line_highlighted(line_num_1based: usize, highlights: &[String]) -> bool {
    highlights.iter().any(|h| {
        h.strip_prefix('l')
            .and_then(|n| n.parse::<usize>().ok())
            == Some(line_num_1based)
    })
}

/// Pecah baris kode panjang menjadi beberapa segmen visual (maks `max_chars`
/// karakter) agar blok kode membungkus rapi tanpa `ScrollArea::horizontal` bersarang.
fn wrap_code_line(line: &str, max_chars: usize) -> Vec<String> {
    let cap = max_chars.max(16);
    if line.chars().count() <= cap {
        return vec![line.to_string()];
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut start = 0usize;
    while start < chars.len() {
        let is_cont = !out.is_empty();
        // Sisakan 2 karakter di baris lanjutan untuk prefiks "↪ ".
        let budget = if is_cont {
            cap.saturating_sub(2).max(12)
        } else {
            cap
        };
        if chars.len() - start <= budget {
            let seg: String = chars[start..].iter().collect();
            out.push(seg);
            break;
        }
        let min_break = start + (budget / 2);
        let max_end = start + budget;
        let mut break_at = None;
        for i in (min_break..max_end).rev() {
            if matches!(
                chars[i],
                ' ' | ',' | '(' | '[' | '{' | '=' | '+' | '-' | '*' | '/' | ':'
            ) {
                break_at = Some(i + 1);
                break;
            }
        }
        let end = break_at.unwrap_or(max_end);
        let seg: String = chars[start..end].iter().collect();
        out.push(seg);
        start = end;
        while start < chars.len() && chars[start] == ' ' {
            start += 1;
        }
    }
    out
}

/// 5. Blok Kode (`CodeBlock`): latar `#0d0a1a`, `DejaVuSansMono` (`theme::mono_text`),
///    bilah header lencana bahasa opsional (`PYTHON`, `BASH`, `YAML`, `MARKDOWN`, dst.),
///    nomor baris, pembungkusan baris otomatis dengan penanda lanjutan `↪`, dan
///    sorotan baris fokus (`l1`, `l2`, ...) — bebas perangkap gulir horizontal!
fn paint_code_block_visual(
    ui: &mut Ui,
    lines: &[String],
    language: Option<&str>,
    highlights: &[String],
) {
    egui::Frame::default()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let full_w = ui.available_width().max(160.0);
            ui.set_min_width(full_w);

            if let Some(lang) = language.map(str::trim).filter(|s| !s.is_empty()) {
                let badge = lang.to_uppercase();
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
                    egui::Frame::default()
                        .fill(color::CYAN_BOX_BG)
                        .stroke(Stroke::new(1.5, color::CYAN))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(theme::pixel_text(&badge, 8.0, color::CYAN));
                        });
                    ui.label(theme::mono_text(
                        &format!("{} baris", lines.len()),
                        11.0,
                        color::MUTED,
                    ));
                });
                ui.add_space(4.0);
                let (sep_rect, _) =
                    ui.allocate_exact_size(Vec2::new(full_w, 1.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(sep_rect, 0.0, color::BORDER_LIGHT);
                ui.add_space(4.0);
            }

            let code_font_size = 12.5;
            let sample_w = ui
                .painter()
                .layout_no_wrap(
                    "0000000000".to_owned(),
                    FontId::new(code_font_size, FontFamily::Monospace),
                    color::CREAM,
                )
                .size()
                .x;
            let char_w = (sample_w / 10.0).max(6.5);
            // Ruang kolom: gutter nomor baris (~24 dp) + jarak (6 dp) + margin frame baris (8 dp).
            let code_avail_w = (full_w - 40.0).max(120.0);
            let max_chars = ((code_avail_w / char_w).floor() as usize).clamp(24, 60);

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
                let wrapped = if line.is_empty() {
                    vec![" ".to_string()]
                } else {
                    wrap_code_line(line, max_chars)
                };

                let resp = egui::Frame::default()
                    .fill(row_bg)
                    .inner_margin(egui::Margin::symmetric(4, 2))
                    .show(ui, |ui| {
                        ui.set_min_width((full_w - 8.0).max(120.0));
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for (sub_idx, seg) in wrapped.iter().enumerate() {
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let gutter = if sub_idx == 0 {
                                    format!("{line_num:>2}")
                                } else {
                                    "  ".to_string()
                                };
                                ui.label(theme::mono_text(
                                    &gutter,
                                    12.0,
                                    if is_hl {
                                        color::GOLD
                                    } else {
                                        color::BORDER_LIGHT
                                    },
                                ));
                                let display = if sub_idx == 0 {
                                    seg.clone()
                                } else {
                                    format!("↪ {seg}")
                                };
                                ui.add(
                                    egui::Label::new(theme::mono_text(
                                        &display,
                                        code_font_size,
                                        code_color,
                                    ))
                                    .wrap(),
                                );
                            });
                        }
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
}

// ============================================================================
// LATIHAN — SELURUH 9 FORMAT v2.1.0 (TERACAK + PETUNJUK + UNGKAP 2× SALAH)
// ============================================================================

fn show_practice_hint_box(
    ui: &mut Ui,
    hint: Option<&str>,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
) {
    let Some(h) = hint.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    ui.add_space(6.0);
    theme::pixel_box(ui, PixelBox::Cyan, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Sparkle, "PETUNJUK", 9.5, color::GOLD);
        ui.add_space(2.0);
        render_glossary_text(ui, h, terms, matched_terms, 18.5, color::CREAM);
    });
}

fn show_practice(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Sword, "LATIHAN", 11.0, color::GOLD);
    let f = motion::frame_ctx(ui.ctx());
    let combo = app.motion.combo_count();
    if combo >= 2 {
        ui.add_space(4.0);
        let now = current_motion_time(ui.ctx(), f);
        let pop_scale = app.motion.combo_pop_scale(now);
        ui.vertical_centered(|ui| {
            motion::paint_combo_pill(ui, combo, pop_scale, f);
        });
        ui.add_space(2.0);
    }
    ui.add(
        egui::Label::new(theme::vt_text(
            "Selesaikan semua latihan (benar atau lihat jawaban setelah 2× salah) agar chunk tuntas.",
            19.0,
            color::MUTED,
        ))
        .wrap(),
    );
    let all_ids: Vec<String> = chunk.practice.iter().map(|a| a.id().to_string()).collect();

    for (act_idx, activity) in chunk.practice.iter().enumerate() {
        ui.add_space(8.0);
        let act_done_saved = app
            .state
            .lesson_progress
            .get(&lesson.chunk_id)
            .map(|p| {
                p.done || p.attempted_activities.iter().any(|a| a == activity.id())
            })
            .unwrap_or(false);

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
            ui.label(theme::pixel_text(
                &format!("LATIHAN {}/{}", act_idx + 1, chunk.practice.len()),
                9.5,
                color::CYAN,
            ));
            if act_done_saved {
                egui::Frame::default()
                    .fill(color::GREEN_BOX_BG)
                    .stroke(Stroke::new(1.5, color::GREEN))
                    .inner_margin(egui::Margin::symmetric(6, 2))
                    .show(ui, |ui| {
                        ui.label(theme::pixel_text("SELESAI", 8.0, color::GREEN));
                    });
            }
        });
        ui.add_space(3.0);

        ui.push_id(("lesson_practice_act", lesson.chunk_id.as_str(), act_idx), |ui| {
            match activity {
                LessonPracticeActivity::Choice {
                    id,
                    question,
                    options,
                    correct_index,
                    hint,
                    why,
                } => {
                    render_glossary_text(
                        ui,
                        question,
                        terms,
                        matched_terms,
                        20.5,
                        color::CREAM,
                    );
                    ui.add_space(4.0);
                    if !lesson.practice.contains_key(id) {
                        let shuffled =
                            shuffle_choice_options(options, *correct_index, &mut app.rng);
                        lesson.practice.insert(
                            id.clone(),
                            PracticeState::Choice {
                                shuffled,
                                wrong_picks: Vec::new(),
                                selected: None,
                                wrong_tries: 0,
                                solved: false,
                                revealed: false,
                            },
                        );
                    }
                    let (
                        shuffled,
                        mut wrong_picks,
                        mut selected,
                        mut wrong_tries,
                        mut solved,
                        mut revealed,
                    ) = match lesson.practice.get(id) {
                        Some(PracticeState::Choice {
                            shuffled,
                            wrong_picks,
                            selected,
                            wrong_tries,
                            solved,
                            revealed,
                        }) => (
                            shuffled.clone(),
                            wrong_picks.clone(),
                            *selected,
                            *wrong_tries,
                            *solved,
                            *revealed,
                        ),
                        _ => (Vec::new(), Vec::new(), None, 0, false, false),
                    };

                    let locked = solved || revealed;
                    for (i, opt) in shuffled.iter().enumerate() {
                        let is_wrong_pick = wrong_picks.contains(&i);
                        let is_selected = selected == Some(i);
                        let bg = if locked {
                            if opt.is_correct {
                                if is_selected && solved {
                                    color::GREEN_DARK
                                } else {
                                    color::GREEN_BOX_BG
                                }
                            } else if is_wrong_pick {
                                color::RED_DARK
                            } else {
                                color::DUNGEON
                            }
                        } else if is_wrong_pick {
                            color::RED_DARK
                        } else {
                            color::DUNGEON
                        };
                        let label = format!("{}. {}", (b'A' + i as u8) as char, opt.text);
                        if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
                            && !locked
                            && !is_wrong_pick
                        {
                            selected = Some(i);
                            if opt.is_correct {
                                solved = true;
                                record_attempt(app, &lesson.chunk_id, id, true, false, &all_ids);
                                app.play_sfx(SfxKind::Attack);
                                trigger_practice_correct(app);
                            } else {
                                wrong_picks.push(i);
                                wrong_tries = wrong_tries.saturating_add(1);
                                app.play_sfx(SfxKind::PlayerHit);
                                trigger_practice_fail(app);
                            }
                        }
                        ui.add_space(4.0);
                    }

                    if !solved && !revealed && wrong_tries >= 1 {
                        theme::pixel_box(ui, PixelBox::Red, |ui| {
                            sprites::icon_label(
                                ui,
                                UiIcon::Cross,
                                "Belum tepat — coba pilihan lain!",
                                19.5,
                                color::RED,
                            );
                        });
                        show_practice_hint_box(ui, hint.as_deref(), terms, matched_terms);
                        if wrong_tries >= 2 {
                            ui.add_space(6.0);
                            if theme::pixel_icon_button_full_width(
                                ui,
                                UiIcon::Eye,
                                "Lihat Jawaban",
                                color::GOLD_DARK,
                                color::CREAM,
                            )
                            .clicked()
                            {
                                revealed = true;
                                selected = shuffled.iter().position(|o| o.is_correct);
                                record_attempt(app, &lesson.chunk_id, id, false, true, &all_ids);
                                app.play_sfx(SfxKind::Click);
                            }
                        }
                    }

                    lesson.practice.insert(
                        id.clone(),
                        PracticeState::Choice {
                            shuffled,
                            wrong_picks,
                            selected,
                            wrong_tries,
                            solved,
                            revealed,
                        },
                    );

                    if solved || revealed {
                        ui.add_space(4.0);
                        theme::pixel_box(
                            ui,
                            if solved {
                                PixelBox::Green
                            } else {
                                PixelBox::Gold
                            },
                            |ui| {
                                sprites::icon_label(
                                    ui,
                                    if solved { UiIcon::Check } else { UiIcon::Eye },
                                    if solved {
                                        "Benar!"
                                    } else {
                                        "Jawaban diungkap:"
                                    },
                                    20.0,
                                    if solved { color::GREEN } else { color::GOLD },
                                );
                                render_glossary_text(
                                    ui,
                                    why,
                                    terms,
                                    matched_terms,
                                    19.0,
                                    color::CREAM,
                                );
                            },
                        );
                    }
                }
                LessonPracticeActivity::FillNumber {
                    id,
                    question,
                    answer,
                    tolerance,
                    unit,
                    hint,
                    why,
                } => {
                    render_glossary_text(
                        ui,
                        question,
                        terms,
                        matched_terms,
                        20.5,
                        color::CREAM,
                    );
                    ui.add_space(4.0);
                    let (
                        mut input,
                        mut result,
                        mut invalid_hint,
                        mut wrong_tries,
                        mut solved,
                        mut revealed,
                    ) = match lesson.practice.get(id) {
                        Some(PracticeState::Fill {
                            input,
                            result,
                            invalid_hint,
                            wrong_tries,
                            solved,
                            revealed,
                        }) => (
                            input.clone(),
                            *result,
                            *invalid_hint,
                            *wrong_tries,
                            *solved,
                            *revealed,
                        ),
                        _ => (String::new(), None, false, 0, false, false),
                    };

                    if !solved && !revealed {
                        ui.horizontal_wrapped(|ui| {
                            let edit_w = if unit.is_empty() {
                                ui.available_width().clamp(140.0, 260.0)
                            } else {
                                (ui.available_width() - 90.0).clamp(110.0, 210.0)
                            };
                            ui.add_sized(
                                Vec2::new(edit_w, theme::TOUCH_MIN),
                                egui::TextEdit::singleline(&mut input)
                                    .id_salt(format!(
                                        "lesson_fill_{}_{}",
                                        lesson.chunk_id, act_idx
                                    ))
                                    .hint_text("Jawaban angka"),
                            );
                            if !unit.is_empty() {
                                ui.add(
                                    egui::Label::new(theme::vt_text(unit, 19.0, color::MUTED))
                                        .wrap(),
                                );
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
                                invalid_hint = false;
                                result = Some(eval.is_correct);
                                if eval.is_correct {
                                    solved = true;
                                    record_attempt(
                                        app,
                                        &lesson.chunk_id,
                                        id,
                                        true,
                                        false,
                                        &all_ids,
                                    );
                                    app.play_sfx(SfxKind::Attack);
                                    trigger_practice_correct(app);
                                } else {
                                    wrong_tries = wrong_tries.saturating_add(1);
                                    app.play_sfx(SfxKind::PlayerHit);
                                    trigger_practice_fail(app);
                                }
                            } else {
                                invalid_hint = true;
                                app.play_sfx(SfxKind::Fizzle);
                            }
                        }

                        if invalid_hint {
                            ui.add_space(4.0);
                            sprites::icon_label(
                                ui,
                                UiIcon::Cross,
                                "Masukkan angka yang valid (contoh: 12,5 atau 120.000).",
                                19.0,
                                color::GOLD,
                            );
                        }

                        if !solved && wrong_tries >= 1 {
                            ui.add_space(4.0);
                            theme::pixel_box(ui, PixelBox::Red, |ui| {
                                sprites::icon_label(
                                    ui,
                                    UiIcon::Cross,
                                    "Belum tepat — coba periksa kembali perhitunganmu!",
                                    19.5,
                                    color::RED,
                                );
                            });
                            show_practice_hint_box(
                                ui,
                                hint.as_deref(),
                                terms,
                                matched_terms,
                            );
                            if wrong_tries >= 2 {
                                ui.add_space(6.0);
                                if theme::pixel_icon_button_full_width(
                                    ui,
                                    UiIcon::Eye,
                                    "Lihat Jawaban",
                                    color::GOLD_DARK,
                                    color::CREAM,
                                )
                                .clicked()
                                {
                                    revealed = true;
                                    input = format_bar_value(*answer);
                                    result = Some(false);
                                    invalid_hint = false;
                                    record_attempt(
                                        app,
                                        &lesson.chunk_id,
                                        id,
                                        false,
                                        true,
                                        &all_ids,
                                    );
                                    app.play_sfx(SfxKind::Click);
                                }
                            }
                        }
                    }

                    lesson.practice.insert(
                        id.clone(),
                        PracticeState::Fill {
                            input,
                            result,
                            invalid_hint,
                            wrong_tries,
                            solved,
                            revealed,
                        },
                    );

                    if solved || revealed {
                        ui.add_space(4.0);
                        let ans_str = format_bar_value(*answer);
                        let suffix = if unit.is_empty() {
                            String::new()
                        } else {
                            format!(" {unit}")
                        };
                        let msg = if solved {
                            format!("Benar! Jawaban: {ans_str}{suffix}")
                        } else {
                            format!("Jawaban diungkap: {ans_str}{suffix}")
                        };
                        theme::pixel_box(
                            ui,
                            if solved {
                                PixelBox::Green
                            } else {
                                PixelBox::Gold
                            },
                            |ui| {
                                sprites::icon_label(
                                    ui,
                                    if solved { UiIcon::Check } else { UiIcon::Eye },
                                    &msg,
                                    20.0,
                                    if solved { color::GREEN } else { color::GOLD },
                                );
                                render_glossary_text(
                                    ui,
                                    why,
                                    terms,
                                    matched_terms,
                                    19.0,
                                    color::CREAM,
                                );
                            },
                        );
                    }
                }
                LessonPracticeActivity::Order {
                    id,
                    question,
                    items,
                    hint,
                    why,
                } => {
                    render_glossary_text(
                        ui,
                        question,
                        terms,
                        matched_terms,
                        20.5,
                        color::CREAM,
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Ketuk item sesuai urutan yang benar:",
                            18.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    if !lesson.practice.contains_key(id) {
                        lesson.practice.insert(
                            id.clone(),
                            PracticeState::Order {
                                shuffled: shuffle_order_items(items, &mut app.rng),
                                picked: Vec::new(),
                                result: None,
                                wrong_tries: 0,
                                solved: false,
                                revealed: false,
                            },
                        );
                    }
                    let (
                        shuffled,
                        mut picked,
                        mut result,
                        mut wrong_tries,
                        mut solved,
                        mut revealed,
                    ) = match lesson.practice.get(id) {
                        Some(PracticeState::Order {
                            shuffled,
                            picked,
                            result,
                            wrong_tries,
                            solved,
                            revealed,
                        }) => (
                            shuffled.clone(),
                            picked.clone(),
                            result.clone(),
                            *wrong_tries,
                            *solved,
                            *revealed,
                        ),
                        _ => (Vec::new(), Vec::new(), None, 0, false, false),
                    };

                    let locked = solved || revealed;

                    if !picked.is_empty() {
                        theme::pixel_box(ui, PixelBox::Normal, |ui| {
                            ui.label(theme::pixel_text(
                                if revealed {
                                    "URUTAN BENAR:"
                                } else {
                                    "URUTANMU:"
                                },
                                9.5,
                                color::GOLD,
                            ));
                            for (pos, &s_idx) in picked.iter().enumerate() {
                                if let Some(it) = shuffled.get(s_idx) {
                                    let wrong_here = result
                                        .as_ref()
                                        .map(|ev| ev.wrong_positions.contains(&pos))
                                        .unwrap_or(false);
                                    let col = if result.is_some() || locked {
                                        if wrong_here {
                                            color::RED
                                        } else {
                                            color::GREEN
                                        }
                                    } else {
                                        color::CREAM
                                    };
                                    ui.add(
                                        egui::Label::new(theme::vt_text(
                                            &format!("{}. {}", pos + 1, it.text),
                                            19.5,
                                            col,
                                        ))
                                        .wrap(),
                                    );
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }

                    if !locked {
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
                            if eval.is_correct {
                                solved = true;
                                record_attempt(
                                    app,
                                    &lesson.chunk_id,
                                    id,
                                    true,
                                    false,
                                    &all_ids,
                                );
                                app.play_sfx(SfxKind::Attack);
                                trigger_practice_correct(app);
                            } else {
                                wrong_tries = wrong_tries.saturating_add(1);
                                app.play_sfx(SfxKind::PlayerHit);
                                trigger_practice_fail(app);
                            }
                            result = Some(eval);
                        }

                        if !solved && wrong_tries >= 1 {
                            if let Some(ev) = &result {
                                if !ev.is_correct {
                                    ui.add_space(4.0);
                                    theme::pixel_box(ui, PixelBox::Red, |ui| {
                                        sprites::icon_label(
                                            ui,
                                            UiIcon::Cross,
                                            "Urutan belum tepat — perbaiki posisi merah lalu coba lagi.",
                                            19.5,
                                            color::RED,
                                        );
                                    });
                                }
                            }
                            show_practice_hint_box(
                                ui,
                                hint.as_deref(),
                                terms,
                                matched_terms,
                            );
                            if wrong_tries >= 2 {
                                ui.add_space(6.0);
                                if theme::pixel_icon_button_full_width(
                                    ui,
                                    UiIcon::Eye,
                                    "Lihat Jawaban",
                                    color::GOLD_DARK,
                                    color::CREAM,
                                )
                                .clicked()
                                {
                                    let mut sol_picked = Vec::with_capacity(items.len());
                                    for orig_idx in 0..items.len() {
                                        if let Some(s_idx) = shuffled
                                            .iter()
                                            .position(|it| it.correct_index == orig_idx)
                                        {
                                            sol_picked.push(s_idx);
                                        }
                                    }
                                    picked = sol_picked;
                                    let built: Vec<String> = picked
                                        .iter()
                                        .filter_map(|&idx| {
                                            shuffled.get(idx).map(|s| s.text.clone())
                                        })
                                        .collect();
                                    result = Some(evaluate_order_attempt(&built, items));
                                    revealed = true;
                                    record_attempt(
                                        app,
                                        &lesson.chunk_id,
                                        id,
                                        false,
                                        true,
                                        &all_ids,
                                    );
                                    app.play_sfx(SfxKind::Click);
                                }
                            }
                        }
                    }

                    lesson.practice.insert(
                        id.clone(),
                        PracticeState::Order {
                            shuffled,
                            picked,
                            result,
                            wrong_tries,
                            solved,
                            revealed,
                        },
                    );

                    if solved || revealed {
                        ui.add_space(4.0);
                        theme::pixel_box(
                            ui,
                            if solved {
                                PixelBox::Green
                            } else {
                                PixelBox::Gold
                            },
                            |ui| {
                                sprites::icon_label(
                                    ui,
                                    if solved { UiIcon::Check } else { UiIcon::Eye },
                                    if solved {
                                        "Urutan benar!"
                                    } else {
                                        "Urutan benar diungkap:"
                                    },
                                    20.0,
                                    if solved { color::GREEN } else { color::GOLD },
                                );
                                render_glossary_text(
                                    ui,
                                    why,
                                    terms,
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
                    hint,
                    why,
                } => {
                    render_glossary_text(
                        ui,
                        question,
                        terms,
                        matched_terms,
                        20.5,
                        color::CREAM,
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Ketuk item kiri lalu pilih pasangannya di bawah:",
                            18.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                    ui.add_space(4.0);
                    if !lesson.practice.contains_key(id) {
                        lesson.practice.insert(
                            id.clone(),
                            PracticeState::Match {
                                rights: prepare_match_right_options(pairs, &mut app.rng),
                                picks: BTreeMap::new(),
                                active_left: if pairs.is_empty() { None } else { Some(0) },
                                result: None,
                                wrong_tries: 0,
                                solved: false,
                                revealed: false,
                            },
                        );
                    }
                    let (
                        rights,
                        mut picks,
                        mut active_left,
                        mut result,
                        mut wrong_tries,
                        mut solved,
                        mut revealed,
                    ) = match lesson.practice.get(id) {
                        Some(PracticeState::Match {
                            rights,
                            picks,
                            active_left,
                            result,
                            wrong_tries,
                            solved,
                            revealed,
                        }) => (
                            rights.clone(),
                            picks.clone(),
                            *active_left,
                            result.clone(),
                            *wrong_tries,
                            *solved,
                            *revealed,
                        ),
                        _ => (Vec::new(), BTreeMap::new(), None, None, 0, false, false),
                    };

                    let locked = solved || revealed;

                    // Daftar item kiri (ramah sentuh ≥ 48 dp, membungkus teks panjang).
                    for (li, pair) in pairs.iter().enumerate() {
                        let is_active = !locked && active_left == Some(li);
                        let chosen_right = picks.get(&li).cloned();
                        let wrong_here = result
                            .as_ref()
                            .map(|ev| ev.wrong_left_indices.contains(&li))
                            .unwrap_or(false);
                        let bg = if locked {
                            color::GREEN_DARK
                        } else if result.is_some() {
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
                        if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
                            && !locked
                        {
                            active_left = Some(li);
                            app.play_sfx(SfxKind::Click);
                        }
                        ui.add_space(4.0);
                    }

                    if !locked {
                        // Panel pilihan kanan (dalam urutan TERACAK dari `prepare_match_right_options`).
                        if let Some(li) = active_left {
                            if let Some(pair) = pairs.get(li) {
                                theme::pixel_box(ui, PixelBox::Gold, |ui| {
                                    ui.add(
                                        egui::Label::new(theme::pixel_text(
                                            &format!("PILIH PASANGAN UNTUK \"{}\":", pair.left),
                                            9.5,
                                            color::GOLD,
                                        ))
                                        .wrap(),
                                    );
                                    ui.add_space(4.0);
                                    for r in &rights {
                                        let selected_for_this = picks
                                            .get(&li)
                                            .map(|s| s == &r.text)
                                            .unwrap_or(false);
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
                                        if theme::pixel_button_full_width(
                                            ui,
                                            &r.text,
                                            bg,
                                            color::CREAM,
                                        )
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
                            if eval.is_correct {
                                solved = true;
                                active_left = None;
                                record_attempt(
                                    app,
                                    &lesson.chunk_id,
                                    id,
                                    true,
                                    false,
                                    &all_ids,
                                );
                                app.play_sfx(SfxKind::Attack);
                                trigger_practice_correct(app);
                            } else {
                                wrong_tries = wrong_tries.saturating_add(1);
                                app.play_sfx(SfxKind::PlayerHit);
                                trigger_practice_fail(app);
                            }
                            result = Some(eval);
                        }

                        if !solved && wrong_tries >= 1 {
                            if let Some(ev) = &result {
                                if !ev.is_correct {
                                    ui.add_space(4.0);
                                    theme::pixel_box(ui, PixelBox::Red, |ui| {
                                        sprites::icon_label(
                                            ui,
                                            UiIcon::Cross,
                                            "Ada pasangan yang belum tepat — ketuk yang merah untuk mengganti.",
                                            19.5,
                                            color::RED,
                                        );
                                    });
                                }
                            }
                            show_practice_hint_box(
                                ui,
                                hint.as_deref(),
                                terms,
                                matched_terms,
                            );
                            if wrong_tries >= 2 {
                                ui.add_space(6.0);
                                if theme::pixel_icon_button_full_width(
                                    ui,
                                    UiIcon::Eye,
                                    "Lihat Jawaban",
                                    color::GOLD_DARK,
                                    color::CREAM,
                                )
                                .clicked()
                                {
                                    picks.clear();
                                    for (li, pair) in pairs.iter().enumerate() {
                                        picks.insert(li, pair.right.clone());
                                    }
                                    active_left = None;
                                    result = Some(evaluate_match_attempt(&picks, pairs));
                                    revealed = true;
                                    record_attempt(
                                        app,
                                        &lesson.chunk_id,
                                        id,
                                        false,
                                        true,
                                        &all_ids,
                                    );
                                    app.play_sfx(SfxKind::Click);
                                }
                            }
                        }
                    }

                    lesson.practice.insert(
                        id.clone(),
                        PracticeState::Match {
                            rights,
                            picks,
                            active_left,
                            result,
                            wrong_tries,
                            solved,
                            revealed,
                        },
                    );

                    if solved || revealed {
                        ui.add_space(4.0);
                        theme::pixel_box(
                            ui,
                            if solved {
                                PixelBox::Green
                            } else {
                                PixelBox::Gold
                            },
                            |ui| {
                                sprites::icon_label(
                                    ui,
                                    if solved { UiIcon::Check } else { UiIcon::Eye },
                                    if solved {
                                        "Semua pasangan benar!"
                                    } else {
                                        "Pasangan benar diungkap:"
                                    },
                                    20.0,
                                    if solved { color::GREEN } else { color::GOLD },
                                );
                                render_glossary_text(
                                    ui,
                                    why,
                                    terms,
                                    matched_terms,
                                    19.0,
                                    color::CREAM,
                                );
                            },
                        );
                    }
                }
                LessonPracticeActivity::SliderChallenge { id, .. } => {
                    let lab_ui = lesson
                        .slider_labs
                        .entry(act_idx)
                        .or_insert_with(|| SliderLabUi::from_activity(activity));
                    match slider_labs::show_slider_lab_challenge(ui, lab_ui, activity, false) {
                        SliderLabOutcome::Pending => {}
                        SliderLabOutcome::Passed => {
                            record_attempt(app, &lesson.chunk_id, id, true, false, &all_ids);
                            app.play_sfx(SfxKind::Attack);
                            trigger_practice_correct(app);
                        }
                        SliderLabOutcome::FailedAttempt => {
                            app.play_sfx(SfxKind::PlayerHit);
                            trigger_practice_fail(app);
                        }
                        SliderLabOutcome::Revealed => {
                            record_attempt(app, &lesson.chunk_id, id, false, true, &all_ids);
                            app.play_sfx(SfxKind::Click);
                        }
                    }
                }
                LessonPracticeActivity::PredictSandbox { id, .. }
                | LessonPracticeActivity::SpotTheBug { id, .. }
                | LessonPracticeActivity::PipelineBuilder { id, .. }
                | LessonPracticeActivity::ScenarioBranch { id, .. } => {
                    if let std::collections::btree_map::Entry::Vacant(slot) =
                        lesson.interactive_engines.entry(act_idx)
                    {
                        if let Some(eng) = InteractiveEngineUi::from_activity(activity) {
                            slot.insert(eng);
                        }
                    }
                    if let Some(eng_ui) = lesson.interactive_engines.get_mut(&act_idx) {
                        match interactive_engines::show_interactive_engine(
                            ui, eng_ui, activity, false,
                        ) {
                            EngineOutcome::Pending => {}
                            EngineOutcome::Passed => {
                                record_attempt(app, &lesson.chunk_id, id, true, false, &all_ids);
                                app.play_sfx(SfxKind::Attack);
                                trigger_practice_correct(app);
                            }
                            EngineOutcome::FailedAttempt => {
                                app.play_sfx(SfxKind::PlayerHit);
                                trigger_practice_fail(app);
                            }
                            EngineOutcome::Revealed => {
                                record_attempt(app, &lesson.chunk_id, id, false, true, &all_ids);
                                app.play_sfx(SfxKind::Click);
                            }
                        }
                    }
                }
                LessonPracticeActivity::Unknown => {
                    ui.label(theme::vt_text("Latihan tidak dikenal.", 20.0, color::MUTED));
                }
            }
        });
    }

    // Dekoder Simbol tanpa lompat topik (`allow_topic_jump: false`) memindai seluruh
    // pertanyaan/prompt latihan agar pemula bisa memeriksa arti simbol tanpa keluar latihan.
    let mut practice_texts: Vec<&str> = Vec::new();
    for activity in &chunk.practice {
        let pt = activity.prompt_text();
        if !pt.is_empty() {
            practice_texts.push(pt);
        }
        match activity {
            LessonPracticeActivity::Choice { options, .. } => {
                for opt in options {
                    practice_texts.push(opt.as_str());
                }
            }
            LessonPracticeActivity::FillNumber { unit, .. } => {
                if !unit.is_empty() {
                    practice_texts.push(unit.as_str());
                }
            }
            LessonPracticeActivity::Order { items, .. } => {
                for it in items {
                    practice_texts.push(it.as_str());
                }
            }
            LessonPracticeActivity::Match { pairs, .. } => {
                for p in pairs {
                    practice_texts.push(p.left.as_str());
                    practice_texts.push(p.right.as_str());
                }
            }
            LessonPracticeActivity::SliderChallenge { target_label, .. } => {
                if !target_label.is_empty() {
                    practice_texts.push(target_label.as_str());
                }
            }
            LessonPracticeActivity::PredictSandbox { mission, .. } => {
                if !mission.is_empty() {
                    practice_texts.push(mission.as_str());
                }
            }
            LessonPracticeActivity::SpotTheBug { code_lines, .. } => {
                for line in code_lines {
                    practice_texts.push(line.as_str());
                }
            }
            LessonPracticeActivity::PipelineBuilder { blocks, .. } => {
                for b in blocks {
                    practice_texts.push(b.as_str());
                }
            }
            LessonPracticeActivity::ScenarioBranch { .. } | LessonPracticeActivity::Unknown => {}
        }
    }
    if !practice_texts.is_empty() {
        ui.add_space(6.0);
        let sym_out = symbol_decoder::show_symbol_chip_bar(
            ui,
            &format!("lesson_practice_{}", chunk.chunk_id),
            &practice_texts,
            &mut lesson.active_symbol_id,
            app.state.learning_mode,
            false,
        );
        if sym_out.toggled_symbol {
            app.play_sfx(SfxKind::Click);
        }
    }
}

fn record_attempt(
    app: &mut App,
    chunk_id: &str,
    activity_id: &str,
    is_correct: bool,
    revealed_after_two_tries: bool,
    all_ids: &[String],
) {
    app.apply(Action::RecordChunkPracticeAttempt {
        chunk_id: chunk_id.to_string(),
        activity_id: activity_id.to_string(),
        is_correct,
        revealed_after_two_tries,
        total_practice_ids: Some(all_ids.to_vec()),
    });
}

fn show_real_task(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    chunk: &LessonChunk,
    terms: &[LessonTerm],
    matched_terms: &mut Vec<LessonTerm>,
) {
    sprites::icon_pixel_label(ui, UiIcon::Sword, "TUGAS NYATA", 10.5, color::GOLD);
    ui.add_space(4.0);
    if let Some(task) = &chunk.real_task {
        render_glossary_text(ui, task, terms, matched_terms, 20.0, color::CREAM);
    }
    if let Some(eh) = chunk
        .evidence_hint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        ui.add_space(4.0);
        theme::pixel_box(ui, PixelBox::Cyan, |ui| {
            sprites::icon_pixel_label(ui, UiIcon::Sparkle, "PETUNJUK BUKTI", 9.0, color::CYAN);
            ui.add_space(2.0);
            ui.add(egui::Label::new(theme::vt_text(eh, 18.5, color::CREAM)).wrap());
        });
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
    sprites::icon_pixel_label(ui, UiIcon::Scroll, "RINGKASAN PRIBADI", 10.5, color::GOLD);
    ui.add(egui::Label::new(theme::vt_text(&chunk.summary_prompt, 19.0, color::MUTED)).wrap());

    // Muat ringkasan tersimpan SEKALI saja saat chunk dibuka agar penghapusan
    // oleh pengguna tetap kosong dan tidak mental balik di frame berikutnya.
    if !lesson.summary_loaded {
        lesson.summary_loaded = true;
        if let Some(saved) = app.state.summaries.get(&lesson.chunk_id) {
            lesson.summary_text = saved.clone();
        }
    }
    let resp = ui.add(
        egui::TextEdit::multiline(&mut lesson.summary_text)
            .id_salt(format!("lesson_summary_{}", lesson.chunk_id))
            .desired_width(ui.available_width())
            .desired_rows(3)
            .hint_text("Tulis ringkasanmu dengan kata-katamu sendiri..."),
    );
    if resp.lost_focus() {
        flush_summary_if_needed(app, lesson);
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

    sprites::icon_pixel_label(ui, UiIcon::Trophy, "SELESAI", 10.5, color::GOLD);
    ui.add_space(4.0);

    if lesson.completed || already_done_saved {
        let f = motion::frame_ctx(ui.ctx());
        let avatar_id = app.state.avatar_id.clone();
        theme::pixel_box(ui, PixelBox::Green, |ui| {
            let badge_w = ui.available_width().max(140.0);
            let (hero_banner, _) =
                ui.allocate_exact_size(Vec2::new(badge_w, 66.0), egui::Sense::hover());
            if ui.is_rect_visible(hero_banner) {
                let painter = ui.painter();
                painter.rect_filled(hero_banner, 0.0, color::PANEL_DARK);
                painter.rect_stroke(
                    hero_banner,
                    0.0,
                    Stroke::new(2.0, color::GOLD),
                    StrokeKind::Inside,
                );
                motion::paint_celebration_stars(painter, hero_banner, f);
                let avatar_rect = Rect::from_center_size(
                    Pos2::new(hero_banner.center().x, hero_banner.center().y + 2.0),
                    Vec2::splat(46.0),
                );
                sprites::draw_avatar_animated(
                    painter,
                    avatar_rect,
                    &avatar_id,
                    SpriteMotion::CelebrateHop { phase: 0.0 },
                    f,
                );
            }
            ui.add_space(6.0);
            sprites::icon_label(
                ui,
                UiIcon::Check,
                "Chunk selesai! Kartu review sudah dijadwalkan ke Ulasan Harian.",
                20.0,
                color::GREEN,
            );
        });
    } else if ready_to_complete {
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            sprites::icon_label(
                ui,
                UiIcon::Sparkle,
                "Semua latihan sudah tuntas — chunk siap diselesaikan.",
                19.5,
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
                trigger_chunk_completed_vfx(app);
                lesson.completed = true;
            }
        });
    } else {
        let completed_count = app
            .state
            .lesson_progress
            .get(&lesson.chunk_id)
            .map(|p| {
                chunk
                    .practice
                    .iter()
                    .filter(|act| p.attempted_activities.iter().any(|a| a == act.id()))
                    .count()
            })
            .unwrap_or(0);
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            sprites::icon_label(
                ui,
                UiIcon::Book,
                &format!(
                    "Belum semua latihan selesai ({}/{}). Kembali ke halaman Latihan untuk menyelesaikan chunk.",
                    completed_count,
                    chunk.practice.len()
                ),
                19.0,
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
                lesson.active_glossary = None;
                lesson.active_symbol_id = None;
                lesson.scroll_to_top_frames = 2;
                mark_page_changed(ui.ctx(), lesson);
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
                18.5,
                color::GOLD,
            );
        }
    }

    // Referensi belajar gratis terverifikasi (diurutkan sesuai LearningMode).
    let refs = find_chunk_references(&lesson.chunk_id);
    if !refs.is_empty() {
        let sorted_refs = sorted_references_for_mode(refs, app.state.learning_mode);
        ui.add_space(10.0);
        sprites::icon_pixel_label(
            ui,
            UiIcon::Sparkle,
            "REFERENSI GRATIS TERVERIFIKASI",
            10.0,
            color::GOLD,
        );
        ui.add_space(4.0);
        for r in sorted_refs {
            scroll::show_reference_item(ui, r);
            ui.add_space(4.0);
        }
    }
}

/// Tombol footer piksel berlebar tetap (`width × 48 dp`) agar bar navigasi
/// `[Balik]  Hal. X/Y  [Lanjut]` tidak pernah meluber di 320–360 dp maupun mode Retro.
fn compact_footer_button(
    ui: &mut Ui,
    width: f32,
    icon: UiIcon,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> egui::Response {
    let desired = Vec2::new(width.max(theme::TOUCH_MIN), theme::TOUCH_MIN);
    let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.is_pointer_button_down_on() {
            Color32::from_rgba_unmultiplied(
                bg.r().saturating_sub(24),
                bg.g().saturating_sub(24),
                bg.b().saturating_sub(24),
                bg.a(),
            )
        } else if resp.hovered() {
            lighten_color(bg, 16)
        } else {
            bg
        };
        let border = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            color::CREAM
        };
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(rect, 0.0, Stroke::new(2.0, border), StrokeKind::Inside);

        let icon_size = 14.0;
        let gap = 5.0;
        let font_id = match theme::current_reading_font() {
            ReadingFont::Comfortable => {
                FontId::new(14.0, FontFamily::Name(theme::FONT_READABLE.into()))
            }
            ReadingFont::Retro => FontId::new(18.0, FontFamily::Name(theme::FONT_VT.into())),
        };
        let max_text_w = (rect.width() - 12.0 - icon_size - gap).max(24.0);
        let safe_label = theme::sanitize_display_text(label).into_owned();
        let galley = painter.layout(safe_label, font_id, fg, max_text_w);
        let content_w = icon_size + gap + galley.size().x;
        let start_x = (rect.center().x - content_w * 0.5).max(rect.left() + 6.0);
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_size * 0.5, rect.center().y),
            Vec2::splat(icon_size),
        );
        sprites::draw_ui_icon(painter, icon_rect, icon, fg);
        let text_pos = Pos2::new(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley, fg);
    }
    resp
}

/// Navigasi halaman lengket di footer modal: `[Balik]  Hal. X/Y  [Lanjut/Selesai/Tutup]`,
/// serta tombol `[Chunk Berikutnya]` saat berada di halaman Selesai.
fn show_lesson_nav(
    app: &mut App,
    ui: &mut Ui,
    lesson: &mut LessonUi,
    close: &mut bool,
    switch_to_chunk: &mut Option<String>,
) {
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
    let on_last_page = lesson.page + 1 >= total;
    let fast_track = lesson.is_expert_fast_track(app.state.learning_mode);
    let already_done = lesson.completed
        || app
            .state
            .lesson_progress
            .get(&lesson.chunk_id)
            .map(|p| p.done)
            .unwrap_or(false);
    let ready_to_complete = is_chunk_complete(chunk, &app.state.lesson_progress);

    // Pada halaman Selesai yang sudah tuntas, sematkan pintasan "Chunk Berikutnya" di footer.
    if on_last_page && already_done {
        if let Some(siblings) = find_sibling_chunks(&lesson.chunk_id) {
            if let Some(next_chunk) = siblings.chunks.get(siblings.current_index + 1) {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Play,
                    "Chunk Berikutnya",
                    color::GOLD_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    *switch_to_chunk = Some(next_chunk.chunk_id.clone());
                }
                ui.add_space(6.0);
            }
        }
    }

    let avail_w = ui.available_width().max(220.0);
    let gap = 6.0;
    let side_w = (avail_w * 0.34).clamp(84.0, 114.0);
    let mid_w = (avail_w - side_w * 2.0 - gap * 2.0).max(48.0);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // Kiri: [Balik] atau placeholder sejajar (tersembunyi pada halaman Fast-Track Expert).
        if lesson.page > 0 && !fast_track {
            if compact_footer_button(
                ui,
                side_w,
                UiIcon::Back,
                "Balik",
                color::DUNGEON,
                color::CREAM,
            )
            .clicked()
            {
                lesson.page -= 1;
                if app.state.learning_mode == LearningMode::Expert
                    && !lesson.expert_show_full
                    && lesson.page <= 3
                {
                    lesson.page = 0;
                }
                lesson.active_glossary = None;
                lesson.active_symbol_id = None;
                lesson.scroll_to_top_frames = 2;
                mark_page_changed(ui.ctx(), lesson);
                app.play_sfx(SfxKind::Click);
            }
        } else {
            ui.allocate_exact_size(Vec2::new(side_w, theme::TOUCH_MIN), egui::Sense::hover());
        }

        // Tengah: indikator halaman Hal. X/Y
        let (mid_rect, _) =
            ui.allocate_exact_size(Vec2::new(mid_w, theme::TOUCH_MIN), egui::Sense::hover());
        let page_text = if fast_track {
            if mid_w >= 68.0 {
                "Uji Cepat".to_string()
            } else {
                "Cepat".to_string()
            }
        } else if mid_w >= 68.0 {
            format!("Hal. {}/{}", lesson.page + 1, total)
        } else {
            format!("{}/{}", lesson.page + 1, total)
        };
        let mid_font = match theme::current_reading_font() {
            ReadingFont::Comfortable => {
                FontId::new(13.0, FontFamily::Name(theme::FONT_READABLE.into()))
            }
            ReadingFont::Retro => FontId::new(17.0, FontFamily::Name(theme::FONT_VT.into())),
        };
        ui.painter().text(
            mid_rect.center(),
            Align2::CENTER_CENTER,
            page_text,
            mid_font,
            color::MUTED,
        );

        // Kanan: [Lanjut] / [Selesai] / [Tutup]
        if !on_last_page {
            if compact_footer_button(
                ui,
                side_w,
                UiIcon::Play,
                "Lanjut",
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                if fast_track {
                    lesson.page = LessonUi::practice_page_index(chunk);
                } else {
                    lesson.page += 1;
                }
                lesson.active_glossary = None;
                lesson.active_symbol_id = None;
                lesson.scroll_to_top_frames = 2;
                mark_page_changed(ui.ctx(), lesson);
                app.play_sfx(SfxKind::Click);
            }
        } else if !already_done && ready_to_complete {
            if compact_footer_button(
                ui,
                side_w,
                UiIcon::Check,
                "Selesai",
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
                trigger_chunk_completed_vfx(app);
                lesson.completed = true;
            }
        } else if compact_footer_button(
            ui,
            side_w,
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrap_code_line_handles_long_pandas_lines_without_overflow() {
        let long = "df = pd.DataFrame({'kota': ['Jakarta', 'Jakarta', 'Bandung', 'Bandung'], 'harga': [10, 20, 5, 15]})";
        let wrapped = wrap_code_line(long, 36);
        assert!(wrapped.len() >= 3, "99-char line must wrap cleanly into multiple lines");
        for (idx, seg) in wrapped.iter().enumerate() {
            let max_allowed = if idx == 0 { 36 } else { 34 };
            assert!(
                seg.chars().count() <= max_allowed,
                "segment {idx} exceeded cap ({max_allowed}): {seg:?}"
            );
        }
        assert_eq!(wrap_code_line("import numpy as np", 36), vec!["import numpy as np"]);
    }

    #[test]
    fn clearing_summary_does_not_snap_back_on_next_frame() {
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
        app.apply(Action::SetChunkSummary {
            chunk_id: "t21c1".to_string(),
            summary: "Ringkasan lama".to_string(),
        });

        let chunk = get_lesson_chunk_by_id("t21c1").expect("t21c1 exists");
        let real_task_page = LessonUi::page_count(chunk) - 2;
        let mut lesson = LessonUi::open_with_rng("t21c1", &mut app.rng);
        lesson.page = real_task_page;

        // Frame 1: loads saved summary once.
        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_lesson(&mut app, ui.ctx(), &mut lesson));
        });
        out.textures_delta.clear();
        assert_eq!(lesson.summary_text, "Ringkasan lama");
        assert!(lesson.summary_loaded);

        // User clears summary text.
        lesson.summary_text.clear();

        // Frame 2: must stay empty and NOT snap back to "Ringkasan lama".
        let mut out = ctx.run_ui(input, |ui| {
            assert!(show_lesson(&mut app, ui.ctx(), &mut lesson));
        });
        out.textures_delta.clear();
        assert!(
            lesson.summary_text.is_empty(),
            "cleared summary must stay cleared instead of snapping back"
        );
    }

    #[test]
    fn open_with_rng_shuffles_all_166_chunks_and_siblings_resolve() {
        let mut rng = XorShift64::new(0x1234_5678_9abc_def0);
        let mut chunk_count = 0usize;
        let mut slider_count = 0usize;
        let mut engine_count = 0usize;

        for file in dungeon_data::lessons::all_lesson_files_with_dlc() {
            for t in &file.topics {
                for (expected_idx, c) in t.chunks.iter().enumerate() {
                    chunk_count += 1;
                    let sib = find_sibling_chunks(&c.chunk_id)
                        .expect("topic chunk must resolve siblings");
                    assert_eq!(sib.current_index, expected_idx);
                    assert_eq!(sib.chunks.len(), t.chunks.len());
                    assert!(
                        !find_chunk_references(&c.chunk_id).is_empty(),
                        "topic chunk {} must expose verified references",
                        c.chunk_id
                    );

                    let ui = LessonUi::open_with_rng(&c.chunk_id, &mut rng);
                    assert_eq!(ui.guess_options.len(), c.guess.options.len());
                    assert_eq!(ui.guess_options.iter().filter(|o| o.is_correct).count(), 1);
                    for (act_idx, act) in c.practice.iter().enumerate() {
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
                            LessonPracticeActivity::SliderChallenge { .. } => {
                                slider_count += 1;
                                assert!(
                                    ui.slider_labs.contains_key(&act_idx),
                                    "missing SliderLabUi state for {}[{act_idx}]",
                                    c.chunk_id
                                );
                            }
                            LessonPracticeActivity::PredictSandbox { .. }
                            | LessonPracticeActivity::SpotTheBug { .. }
                            | LessonPracticeActivity::PipelineBuilder { .. }
                            | LessonPracticeActivity::ScenarioBranch { .. } => {
                                engine_count += 1;
                                assert!(
                                    ui.interactive_engines.contains_key(&act_idx),
                                    "missing InteractiveEngineUi state for {}[{act_idx}]",
                                    c.chunk_id
                                );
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
                    assert!(
                        !find_chunk_references(&c.chunk_id).is_empty(),
                        "quest chunk {} must expose verified references",
                        c.chunk_id
                    );
                    let ui = LessonUi::open_with_rng(&c.chunk_id, &mut rng);
                    assert_eq!(ui.guess_options.len(), c.guess.options.len());
                    for (act_idx, act) in c.practice.iter().enumerate() {
                        match act {
                            LessonPracticeActivity::SliderChallenge { .. } => {
                                slider_count += 1;
                                assert!(ui.slider_labs.contains_key(&act_idx));
                            }
                            LessonPracticeActivity::PredictSandbox { .. }
                            | LessonPracticeActivity::SpotTheBug { .. }
                            | LessonPracticeActivity::PipelineBuilder { .. }
                            | LessonPracticeActivity::ScenarioBranch { .. } => {
                                engine_count += 1;
                                assert!(ui.interactive_engines.contains_key(&act_idx));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        assert_eq!(chunk_count, 166);
        assert_eq!(slider_count, 15);
        assert_eq!(engine_count, 8 + 41 + 39 + 30);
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
        app.set_safe_insets(32.0, 24.0);

        // Sampel yang mencakup seluruh 6 visual (termasuk dotGrid 2000 titik & subsetOf,
        // codeBlock + language badge), seluruh mini-lab tertanam (inti + Floor 7 DLC),
        // seluruh 9 format latihan, realTask Lantai 5 & 7, dan quest Menara Lantai 6.
        let sample_chunks = [
            "t1c1",  // dotGrid kecil
            "t2c3",  // dotGrid + subsetOf
            "t2c4",  // dotGrid rapat 2000 titik + subsetOf
            "t1c2",  // bars
            "t7c3",  // bars rasio ekstrem (5 vs 100.000)
            "t1c3",  // linePlot + fitted line + Match
            "t8c3",  // linePlot tanpa line (kurva sigmoid)
            "t4c1",  // matrixGrid tanpa header (1-col & 1x1)
            "m6c1",  // matrixGrid dengan row/colLabels panjang (Lantai 6)
            "t6c1",  // codeBlock + focus lines + language badge
            "t6c2",  // codeBlock 99-char pandas line
            "t12c1", // miniLab: neuron
            "t16c1", // miniLab: softmax
            "t19c5", // miniLab: quant
            "t20c2", // miniLab: latency
            "t21c1", // Floor 5 + realTask
            "m1c2",  // Floor 6 + Match panjang
            "d30c2", // Floor 7 DLC + miniLab llmSampling + SliderChallenge
            "d33c1", // Floor 7 DLC + miniLab lora + SliderChallenge
            "d34c2", // Floor 7 DLC + miniLab rlGrid + SliderChallenge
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
                assert_no_horizontal_text_overflow(&out.shapes, 360.0, &format!("{cid} p{p}"));
            }
        }
    }

    #[test]
    fn floor7_dlc_and_all_five_new_practice_formats_render_cleanly_at_320dp_and_360dp() {
        let ctx = Context::default();
        theme::install_theme(&ctx);

        // Chunks mencakup seluruh 5 format latihan baru + Floor 7 DLC + CodeBlock language badge:
        // - d30c2: SliderChallenge (llmSampling) + miniLab llmSampling
        // - d33c1: SliderChallenge (lora) + miniLab lora
        // - d34c2: SliderChallenge (rlGrid) + miniLab rlGrid
        // - t4c2:  PredictSandbox (matrix-mult)
        // - t8c1:  PredictSandbox (regression-mse)
        // - t9c2b: PredictSandbox (threshold-roc-pr)
        // - d31c1: SpotTheBug
        // - d31c3: ScenarioBranch + SpotTheBug + CodeBlock (python)
        // - d32c1: PipelineBuilder + CodeBlock (text)
        let chunks = [
            "d30c2", "d33c1", "d34c2", "t4c2", "t8c1", "t9c2b", "d31c1", "d31c3", "d32c1",
        ];

        for width in [320.0_f32, 360.0_f32] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 780.0))),
                ..Default::default()
            };
            let mut app = App::new();
            app.set_safe_insets(32.0, 24.0);

            for cid in chunks {
                let chunk = get_lesson_chunk_by_id(cid).expect("chunk exists");
                let total_pages = LessonUi::page_count(chunk);
                let mut lesson = LessonUi::open_with_rng(cid, &mut app.rng);
                for p in 0..total_pages {
                    lesson.page = p;
                    let mut out = ctx.run_ui(input.clone(), |ui| {
                        assert!(show_lesson(&mut app, ui.ctx(), &mut lesson));
                    });
                    out.textures_delta.clear();
                    assert_no_horizontal_text_overflow(
                        &out.shapes,
                        width,
                        &format!("v31 {cid} p{p}"),
                    );
                }
            }

            // Uji pula LessonVisual::InteractiveLab (slider lab, sandbox, dan fallback tak dikenal).
            let mut scroll_ui = scroll::ScrollUi::default();
            let ilab_cases = [
                LessonVisual::InteractiveLab {
                    lab_id: "lora".to_string(),
                    title: Some("Eksplorasi Memori LoRA & QLoRA".to_string()),
                    config: None,
                },
                LessonVisual::InteractiveLab {
                    lab_id: "regression-mse".to_string(),
                    title: Some("Eksplorasi Kotak Galat MSE".to_string()),
                    config: None,
                },
                LessonVisual::InteractiveLab {
                    lab_id: "unknown_lab_future".to_string(),
                    title: Some("Lab Masa Depan".to_string()),
                    config: None,
                },
            ];
            for (idx, vis) in ilab_cases.iter().enumerate() {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        show_visual_with_highlights(ui, vis, &[], &mut scroll_ui);
                    });
                });
                out.textures_delta.clear();
                assert_no_horizontal_text_overflow(
                    &out.shapes,
                    width,
                    &format!("interactive_lab_{idx}"),
                );
            }
        }
    }

    #[test]
    fn practice_completion_tracking_covers_floor7_dlc_and_five_new_formats_with_anti_bypass() {
        // Uji kombinasi seluruh 5 format baru + klasik di chunk nyata:
        // - d30c2: SliderChallenge + FillNumber + Choice
        // - d31c3: ScenarioBranch + SpotTheBug + Choice
        // - d32c1: PipelineBuilder + Choice + Match
        // - t8c1:  PredictSandbox + FillNumber + Choice
        for cid in ["d30c2", "d31c3", "d32c1", "t8c1"] {
            let mut app = App::new();
            let chunk = get_lesson_chunk_by_id(cid).expect("chunk exists");
            let all_ids: Vec<String> = chunk.practice.iter().map(|a| a.id().to_string()).collect();
            assert!(!all_ids.is_empty());

            // 1. Anti-bypass: CompleteLessonChunk ditolak sebelum latihan tuntas.
            app.apply(Action::CompleteLessonChunk {
                chunk_id: cid.to_string(),
                review_items: chunk.review_items.clone(),
            });
            assert!(
                !is_chunk_complete(chunk, &app.state.lesson_progress),
                "{cid} must not complete before practice"
            );

            // 2. Anti-spam: percobaan salah (false, false) TIDAK menuntaskan aktivitas.
            record_attempt(&mut app, cid, &all_ids[0], false, false, &all_ids);
            assert!(
                !is_chunk_complete(chunk, &app.state.lesson_progress),
                "{cid} wrong attempt must not mark activity done"
            );

            // 3. Aktivitas pertama lewat reveal setelah 2× salah (false, true), sisanya lulus (true, false).
            for (idx, aid) in all_ids.iter().enumerate() {
                let (is_correct, revealed) = if idx == 0 {
                    (false, true)
                } else {
                    (true, false)
                };
                record_attempt(&mut app, cid, aid, is_correct, revealed, &all_ids);
            }

            assert!(
                is_chunk_complete(chunk, &app.state.lesson_progress),
                "{cid} must be complete after all activities passed or revealed"
            );

            // 4. CompleteLessonChunk berhasil & menjadwalkan seluruh kartu review.
            app.apply(Action::CompleteLessonChunk {
                chunk_id: cid.to_string(),
                review_items: chunk.review_items.clone(),
            });
            assert!(app
                .state
                .lesson_progress
                .get(cid)
                .is_some_and(|p| p.done));
            for item in &chunk.review_items {
                assert!(
                    app.state.review_queue.contains_key(&item.id),
                    "review item {} of {cid} must be enqueued",
                    item.id
                );
            }
        }
    }

    #[test]
    fn classic_practice_hints_and_reveal_states_render_cleanly_at_320dp() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(320.0, 780.0))),
            ..Default::default()
        };
        let mut app = App::new();
        app.set_safe_insets(32.0, 24.0);

        // d29c1: FillNumber + Choice + Match; d30c1: Order + FillNumber + Choice (keduanya Floor 7 DLC).
        for cid in ["d29c1", "d30c1"] {
            let chunk = get_lesson_chunk_by_id(cid).expect("dlc chunk exists");
            let mut lesson = LessonUi::open_with_rng(cid, &mut app.rng);
            lesson.page = LessonUi::practice_page_index(chunk);

            // Simulasikan 2× salah pada seluruh latihan klasik agar kotak PETUNJUK & tombol "Lihat Jawaban" tampil.
            for state in lesson.practice.values_mut() {
                match state {
                    PracticeState::Choice { wrong_tries, .. }
                    | PracticeState::Fill { wrong_tries, .. }
                    | PracticeState::Order { wrong_tries, .. }
                    | PracticeState::Match { wrong_tries, .. } => {
                        *wrong_tries = 2;
                    }
                }
            }
            let mut out = ctx.run_ui(input.clone(), |ui| {
                assert!(show_lesson(&mut app, ui.ctx(), &mut lesson));
            });
            out.textures_delta.clear();
            assert_no_horizontal_text_overflow(&out.shapes, 320.0, &format!("{cid} hint+reveal"));

            // Simulasikan status diungkap (revealed) agar kotak emas & penjelasan `why` ikut diverifikasi.
            for state in lesson.practice.values_mut() {
                match state {
                    PracticeState::Choice { revealed, .. }
                    | PracticeState::Fill { revealed, .. }
                    | PracticeState::Order { revealed, .. }
                    | PracticeState::Match { revealed, .. } => {
                        *revealed = true;
                    }
                }
            }
            let mut out = ctx.run_ui(input.clone(), |ui| {
                assert!(show_lesson(&mut app, ui.ctx(), &mut lesson));
            });
            out.textures_delta.clear();
            assert_no_horizontal_text_overflow(&out.shapes, 320.0, &format!("{cid} revealed"));
        }
    }

    fn collect_text_overflows(
        shape: &Shape,
        clip: Rect,
        screen_w: f32,
        out: &mut Vec<String>,
    ) {
        match shape {
            Shape::Vec(v) => {
                for s in v {
                    collect_text_overflows(s, clip, screen_w, out);
                }
            }
            Shape::Text(ts) => {
                let r = ts.visual_bounding_rect();
                if r.width() > 0.5 && (r.left() < -1.0 || r.right() > screen_w + 1.0) {
                    out.push(format!(
                        "{:?} rect=[{:.1}..{:.1}] clip=[{:.1}..{:.1}]",
                        ts.galley.text(),
                        r.left(),
                        r.right(),
                        clip.left(),
                        clip.right()
                    ));
                }
            }
            _ => {}
        }
    }

    fn assert_no_horizontal_text_overflow(
        shapes: &[egui::epaint::ClippedShape],
        screen_w: f32,
        label: &str,
    ) {
        let mut errs = Vec::new();
        for cs in shapes {
            collect_text_overflows(&cs.shape, cs.clip_rect, screen_w, &mut errs);
        }
        assert!(
            errs.is_empty(),
            "{label} had horizontal text overflow at {screen_w}dp:\n{}",
            errs.join("\n")
        );
    }

    #[test]
    fn all_four_dialogs_have_zero_horizontal_overflow_at_320dp_and_360dp_in_retro_and_comfortable() {
        use crate::ui::dialogs::{battle, boss};

        for mode in [ReadingFont::Comfortable, ReadingFont::Retro] {
            for (w, h) in [(320.0_f32, 640.0_f32), (360.0_f32, 780.0_f32)] {
                let ctx = Context::default();
                theme::install_theme_with_font(&ctx, mode);
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                    ..Default::default()
                };
                let mut app = App::new();
                app.set_safe_insets(32.0, 24.0);

                // 1. Battle (Scroll + Quiz + Feedback + Pending Faint)
                let mut b = battle::BattleUi::open(&mut app, "topic-1");
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    assert!(battle::show_battle(&mut app, ui.ctx(), &mut b));
                });
                out.textures_delta.clear();
                assert_no_horizontal_text_overflow(&out.shapes, w, &format!("battle scroll {mode:?} {w}"));

                b.scroll_checked = true;
                b.selected = Some(0);
                b.hearts = 0;
                // Run 2 frames to settle footer sizing
                for _ in 0..2 {
                    let mut out = ctx.run_ui(input.clone(), |ui| {
                        assert!(battle::show_battle(&mut app, ui.ctx(), &mut b));
                    });
                    out.textures_delta.clear();
                    assert_no_horizontal_text_overflow(&out.shapes, w, &format!("battle {mode:?} {w}"));
                }

                // 2. Boss Lantai 2 ("Golem Hutan Keputusan")
                let mut bo = boss::BossUi::open(&mut app, 2);
                for _ in 0..2 {
                    let mut out = ctx.run_ui(input.clone(), |ui| {
                        assert!(boss::show_boss(&mut app, ui.ctx(), &mut bo));
                    });
                    out.textures_delta.clear();
                    assert_no_horizontal_text_overflow(&out.shapes, w, &format!("boss L2 {mode:?} {w}"));
                }

                // 3. Scroll + Quant Mini-Lab
                for _ in 0..2 {
                    let mut out = ctx.run_ui(input.clone(), |ui| {
                        assert!(scroll::show_scroll(&mut app, ui.ctx(), "topic-19"));
                    });
                    out.textures_delta.clear();
                    assert_no_horizontal_text_overflow(&out.shapes, w, &format!("scroll quant {mode:?} {w}"));
                }

                // 4. Lesson tricky chunks (matrix 1-col, matrix labeled, 99-char code, neuron lab, Floor 7 DLC)
                for cid in ["t4c1", "m6c1", "t6c2", "t12c1", "t21c1", "d30c2", "d31c3"] {
                    let chunk = get_lesson_chunk_by_id(cid).expect("chunk exists");
                    let mut l = LessonUi::open_with_rng(cid, &mut app.rng);
                    for p in 0..LessonUi::page_count(chunk) {
                        l.page = p;
                        let mut out = ctx.run_ui(input.clone(), |ui| {
                            assert!(show_lesson(&mut app, ui.ctx(), &mut l));
                        });
                        out.textures_delta.clear();
                        assert_no_horizontal_text_overflow(
                            &out.shapes,
                            w,
                            &format!("lesson {cid} p{p} {mode:?} {w}"),
                        );
                    }
                }
            }
        }
        // Kembalikan default Comfortable agar tidak memengaruhi test paralel lain.
        let reset_ctx = Context::default();
        theme::install_theme_with_font(&reset_ctx, ReadingFont::Comfortable);
    }

    #[test]
    fn lesson_motion_progress_dialogue_combo_completion_and_minimal_mode() {
        use dungeon_core::state::PerformanceMode;

        let ctx = Context::default();
        theme::install_theme(&ctx);

        let mut app = App::new();
        app.set_safe_insets(32.0, 24.0);
        let chunk = get_lesson_chunk_by_id("t1c1").expect("t1c1 exists");
        let mut lesson = LessonUi::open_with_rng("t1c1", &mut app.rng);
        assert!(
            lesson.page_changed_at.is_none(),
            "first frame must start cleanly settled"
        );

        let run_frame = |ctx: &Context, app: &mut App, lesson: &mut LessonUi, t: f64, w: f32, h: f32| {
            let input = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                app.motion.begin_frame(
                    ui.ctx(),
                    1,
                    app.state.reduce_motion,
                    app.state.performance_mode,
                );
                assert!(show_lesson(app, ui.ctx(), lesson));
                app.motion.drain_queued(ui.ctx());
                motion::flush_schedule(ui.ctx());
            });
            out.textures_delta.clear();
            out
        };

        // 1. Page 2 ADEGAN (Rune + Player Avatar portraits) at 360x780 & 360x640, Balanced
        lesson.page = 2;
        for (w, h) in [(360.0_f32, 780.0_f32), (360.0_f32, 640.0_f32)] {
            let out = run_frame(&ctx, &mut app, &mut lesson, 1.0, w, h);
            assert_no_horizontal_text_overflow(&out.shapes, w, "lesson dialogue balanced");
        }

        // 2. Page glide transition: mark_page_changed -> glides for 0.15s -> settles to None
        mark_page_changed(&ctx, &mut lesson);
        assert!(lesson.page_changed_at.is_some());
        let out_mid = run_frame(&ctx, &mut app, &mut lesson, 1.05, 360.0, 780.0);
        assert_no_horizontal_text_overflow(&out_mid.shapes, 360.0, "lesson page glide mid");
        assert!(lesson.page_changed_at.is_some());
        let _out_done = run_frame(&ctx, &mut app, &mut lesson, 1.30, 360.0, 780.0);
        assert!(
            lesson.page_changed_at.is_none(),
            "page glide must settle cleanly after 0.15s"
        );

        // 3. Practice combo pill & VFX triggers (correct x2 -> combo 2 -> fail -> combo 0)
        lesson.page = LessonUi::practice_page_index(chunk);
        trigger_practice_correct(&mut app);
        trigger_practice_correct(&mut app);
        assert_eq!(app.motion.combo_count(), 2);
        assert!(app.motion.particle_count() > 0);
        assert!(app.motion.popup_count() > 0);
        for (w, h) in [(320.0_f32, 640.0_f32), (360.0_f32, 780.0_f32)] {
            let out = run_frame(&ctx, &mut app, &mut lesson, 1.40, w, h);
            assert_no_horizontal_text_overflow(&out.shapes, w, "lesson practice combo pill");
        }
        trigger_practice_fail(&mut app);
        assert_eq!(app.motion.combo_count(), 0);
        assert!(app.motion.has_active_effects());

        // 4. Chunk completion celebration (confetti + popup + stars + Hero CelebrateHop)
        lesson.page = LessonUi::page_count(chunk) - 1;
        lesson.completed = true;
        trigger_chunk_completed_vfx(&mut app);
        assert!(app.motion.particle_count() > 0);
        for (w, h) in [(320.0_f32, 640.0_f32), (360.0_f32, 780.0_f32)] {
            let out = run_frame(&ctx, &mut app, &mut lesson, 1.50, w, h);
            assert_no_horizontal_text_overflow(&out.shapes, w, "lesson completion badge");
        }

        // 5. Minimal mode: zero active glide & zero idle ambient repaint once scroll_to_top settles
        app.state.reduce_motion = true;
        app.state.performance_mode = PerformanceMode::Low;
        lesson.page = 2;
        let out_min1 = run_frame(&ctx, &mut app, &mut lesson, 2.0, 360.0, 780.0);
        assert_no_horizontal_text_overflow(&out_min1.shapes, 360.0, "lesson minimal dialogue");
        mark_page_changed(&ctx, &mut lesson);
        assert!(
            lesson.page_changed_at.is_none(),
            "Minimal mode must not start page glide"
        );
        // Selesaikan 2 frame scroll_to_top_frames + penyesuaian tinggi footer modal.
        let _ = run_frame(&ctx, &mut app, &mut lesson, 2.1, 360.0, 780.0);
        let _ = run_frame(&ctx, &mut app, &mut lesson, 2.2, 360.0, 780.0);
        let out_min_idle = run_frame(&ctx, &mut app, &mut lesson, 2.3, 360.0, 780.0);
        if let Some(vp) = out_min_idle.viewport_output.get(&egui::ViewportId::ROOT) {
            assert_eq!(
                vp.repaint_delay,
                std::time::Duration::MAX,
                "Minimal mode must not schedule idle ambient repaints"
            );
        }
    }

    fn collect_lesson_text_entries(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, Rect)> {
        fn walk(shape: &Shape, out: &mut Vec<(String, Rect)>) {
            match shape {
                Shape::Vec(v) => {
                    for s in v {
                        walk(s, out);
                    }
                }
                Shape::Text(ts) => {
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

    fn click_lesson_at(
        ctx: &Context,
        app: &mut App,
        lesson: &mut LessonUi,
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
            let _ = show_lesson(app, ui.ctx(), lesson);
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
            let _ = show_lesson(app, ui.ctx(), lesson);
        });
        out2.textures_delta.clear();
    }

    fn run_lesson_settled(
        ctx: &Context,
        app: &mut App,
        lesson: &mut LessonUi,
        input: &egui::RawInput,
    ) -> egui::FullOutput {
        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_lesson(app, ui.ctx(), lesson));
        });
        out.textures_delta.clear();
        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_lesson(app, ui.ctx(), lesson));
        });
        out.textures_delta.clear();
        out
    }

    #[test]
    fn lesson_three_learning_modes_zero_overflow_at_360x780_and_360x640() {
        let ctx = Context::default();
        theme::install_theme(&ctx);

        // Mencakup chunk dengan pedagogi + simbol kaya (F1/F3/F7 DLC) serta chunk tanpa pedagogi (F5/F6 fallback).
        let sample_chunks = ["t1c1", "t5c2", "t16c1", "d30c2", "d33c1", "t21c1", "m1c1"];

        for mode in LearningMode::ALL {
            for (w, h) in [(360.0_f32, 780.0_f32), (360.0_f32, 640.0_f32), (320.0_f32, 640.0_f32)] {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                    ..Default::default()
                };
                let mut app = App::new();
                app.set_safe_insets(32.0, 24.0);
                app.set_learning_mode(mode);

                for cid in sample_chunks {
                    let chunk = get_lesson_chunk_by_id(cid).expect("chunk exists");
                    let total_pages = LessonUi::page_count(chunk);
                    let mut lesson = LessonUi::open_with_rng(cid, &mut app.rng);
                    assert!(lesson.active_symbol_id.is_none());
                    assert!(!lesson.expert_show_full);

                    for p in 0..total_pages {
                        lesson.page = p;
                        let out = run_lesson_settled(&ctx, &mut app, &mut lesson, &input);
                        assert!(
                            !collect_lesson_text_entries(&out.shapes).is_empty(),
                            "lesson {cid} {mode:?} p{p} must paint text shapes"
                        );
                        assert_no_horizontal_text_overflow(
                            &out.shapes,
                            w,
                            &format!("lesson {cid} {mode:?} p{p} {w}x{h}"),
                        );
                    }
                }

                // Pastikan kartu detail simbol terbuka di halaman Rumus bebas overflow & bersih saat ganti halaman.
                let chunk = get_lesson_chunk_by_id("t5c2").expect("t5c2 exists");
                let formula_page = LessonUi::practice_page_index(chunk) - 1;
                let mut lesson = LessonUi::open_with_rng("t5c2", &mut app.rng);
                lesson.page = formula_page;
                lesson.last_rendered_page = formula_page;
                lesson.active_symbol_id = Some("nabla".to_string());
                let out_open = run_lesson_settled(&ctx, &mut app, &mut lesson, &input);
                assert_no_horizontal_text_overflow(
                    &out_open.shapes,
                    w,
                    &format!("lesson t5c2 sym-open {mode:?} {w}x{h}"),
                );
                assert_eq!(lesson.active_symbol_id.as_deref(), Some("nabla"));

                // Pindah halaman harus mereset active_symbol_id menjadi None.
                lesson.page = formula_page + 1;
                let _out_next = run_lesson_settled(&ctx, &mut app, &mut lesson, &input);
                assert!(
                    lesson.active_symbol_id.is_none(),
                    "changing lesson page must reset active_symbol_id"
                );
            }
        }
    }

    #[test]
    fn lesson_beginner_renders_intuition_step_tips_plain_first_formula_merged_terms_and_practice_decoder() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let screen = Vec2::new(360.0, 3200.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
            ..Default::default()
        };

        let mut app = App::new();
        app.set_safe_insets(24.0, 16.0);
        app.set_learning_mode(LearningMode::Beginner);

        // 1. t1c1: Page 0 Jembatan Intuisi, Page 1 merged_terms, Page Langkah "Kenapa begitu?"
        let c1 = get_lesson_chunk_by_id("t1c1").expect("t1c1 exists");
        let mut l1 = LessonUi::open_with_rng("t1c1", &mut app.rng);

        // Page 0: TUJUAN + JEMBATAN INTUISI (TANPA RUMUS)
        l1.page = 0;
        let out0 = run_lesson_settled(&ctx, &mut app, &mut l1, &input);
        let text0: String = collect_lesson_text_entries(&out0.shapes)
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text0.contains("JEMBATAN INTUISI (TANPA RUMUS)"),
            "Beginner page 0 must render intuition bridge header"
        );

        // Page 1: ISTILAH KUNCI menampilkan istilah asli + extraTerms dari merge_chunk_terms
        l1.page = 1;
        let out1 = run_lesson_settled(&ctx, &mut app, &mut l1, &input);
        let text1: String = collect_lesson_text_entries(&out1.shapes)
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
            .join("\n");
        let merged = merge_chunk_terms(c1);
        assert!(merged.len() > c1.terms.len());
        for term in &merged {
            assert!(
                text1.contains(&term.term),
                "Page 1 must display merged term {:?}",
                term.term
            );
        }

        // Page LANGKAH: catatan "Kenapa begitu?" tampil untuk stepIndex yang punya stepNotes
        let steps_page = LessonUi::practice_page_index(c1) - 2;
        l1.page = steps_page;
        let out_steps = run_lesson_settled(&ctx, &mut app, &mut l1, &input);
        let text_steps: String = collect_lesson_text_entries(&out_steps.shapes)
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text_steps.contains("Kenapa begitu?"),
            "Beginner Steps page must show step note tip"
        );

        // 2. t5c3 (Topik 5 — Kalkulus): Plain-First Rumus & urutan referensi Beginner vs Expert
        let c5 = get_lesson_chunk_by_id("t5c3").expect("t5c3 exists");
        let formula_page = LessonUi::practice_page_index(c5) - 1;
        let mut l5 = LessonUi::open_with_rng("t5c3", &mut app.rng);
        l5.page = formula_page;
        let out_f = run_lesson_settled(&ctx, &mut app, &mut l5, &input);
        assert_no_horizontal_text_overflow(&out_f.shapes, 360.0, "lesson t5c3 formula beginner");

        let entries_f = collect_lesson_text_entries(&out_f.shapes);
        let y_plain = entries_f
            .iter()
            .find(|(t, _)| t.contains("ARTINYA DALAM BAHASA SEHARI-HARI"))
            .map(|(_, r)| r.top())
            .expect("Beginner formula page must show plain-first header");
        let y_formal = entries_f
            .iter()
            .find(|(t, _)| t.contains("θ_baru"))
            .map(|(_, r)| r.top())
            .expect("Beginner formula page must show formal monospace formula");
        assert!(
            y_plain < y_formal,
            "Beginner Plain-First box must render ABOVE formal formula box ({y_plain} vs {y_formal})"
        );
        let text_f: String = entries_f
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text_f.contains("DEKODER SIMBOL"),
            "Beginner formula page must show Symbol Decoder"
        );

        // 3. d30c2: Tebakan (page 3) punya simbol `temperature_t`, namun allow_topic_jump == false!
        let mut ld = LessonUi::open_with_rng("d30c2", &mut app.rng);
        ld.page = 3;
        ld.last_rendered_page = 3;
        ld.active_symbol_id = Some("temperature_t".to_string());
        let out_g = run_lesson_settled(&ctx, &mut app, &mut ld, &input);
        let text_g: String = collect_lesson_text_entries(&out_g.shapes)
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text_g.contains("DEKODER SIMBOL"),
            "Guess page with symbols must show Symbol Decoder"
        );
        assert!(
            !text_g.contains("Pelajari T"),
            "Guess page Symbol Decoder must NOT show topic-jump buttons"
        );

        // 4. Selesai page pada t5c3: referensi Pemula dulu di Beginner, Lanjutan dulu di Expert.
        let finish_page = LessonUi::page_count(c5) - 1;
        l5.page = finish_page;
        let out_fin_beg = run_lesson_settled(&ctx, &mut app, &mut l5, &input);
        let fin_beg = collect_lesson_text_entries(&out_fin_beg.shapes);
        let beg_pemula_y = fin_beg
            .iter()
            .filter(|(t, _)| t == "PEMULA")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        let beg_lanjutan_y = fin_beg
            .iter()
            .filter(|(t, _)| t == "LANJUTAN")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        assert!(beg_pemula_y.is_finite() && beg_lanjutan_y.is_finite());
        assert!(beg_pemula_y < beg_lanjutan_y);

        app.set_learning_mode(LearningMode::Expert);
        let out_fin_exp = run_lesson_settled(&ctx, &mut app, &mut l5, &input);
        let fin_exp = collect_lesson_text_entries(&out_fin_exp.shapes);
        let exp_lanjutan_y = fin_exp
            .iter()
            .filter(|(t, _)| t == "LANJUTAN")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        let exp_pemula_y = fin_exp
            .iter()
            .filter(|(t, _)| t == "PEMULA")
            .map(|(_, r)| r.top())
            .fold(f32::INFINITY, f32::min);
        assert!(exp_lanjutan_y.is_finite() && exp_pemula_y.is_finite());
        assert!(exp_lanjutan_y < exp_pemula_y);
    }

    #[test]
    fn lesson_expert_fast_track_jumps_to_practice_via_cta_and_footer_and_expands_full() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let screen = Vec2::new(360.0, 2400.0);
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
            ..Default::default()
        };

        let mut app = App::new();
        app.set_safe_insets(24.0, 16.0);
        app.set_learning_mode(LearningMode::Expert);

        let chunk = get_lesson_chunk_by_id("t5c2").expect("t5c2 exists");
        let expected_practice_page = LessonUi::practice_page_index(chunk);
        let mut lesson = LessonUi::open_with_rng("t5c2", &mut app.rng);

        // Frame awal Expert Fast-Track (page 0)
        let out = run_lesson_settled(&ctx, &mut app, &mut lesson, &input);
        assert_no_horizontal_text_overflow(&out.shapes, 360.0, "expert fast-track t5c2");

        let entries = collect_lesson_text_entries(&out.shapes);
        let all_text: String = entries
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all_text.contains("RINGKASAN CEPAT (MODE EXPERT)"));
        assert!(all_text.contains("Langsung ke Latihan (Uji Cepat)"));
        assert!(all_text.contains("Buka Penjelasan Lengkap"));
        assert!(all_text.contains("Dekoder Simbol ("));

        // 1. Klik CTA utama "Langsung ke Latihan (Uji Cepat)" -> lompat ke practice_page_index!
        let cta_pos = entries
            .iter()
            .find(|(t, _)| t.contains("Langsung ke Latihan (Uji Cepat)"))
            .map(|(_, r)| r.center())
            .expect("Fast-Track CTA rect must exist");
        click_lesson_at(&ctx, &mut app, &mut lesson, cta_pos, screen);
        assert_eq!(
            lesson.page, expected_practice_page,
            "Fast-Track CTA must jump straight to practice_page_index"
        );

        // 2. Kembali ke page 0 & klik tombol footer "Lanjut" -> juga lompat ke practice_page_index!
        lesson.page = 0;
        let out_ft = run_lesson_settled(&ctx, &mut app, &mut lesson, &input);
        let footer_next_pos = collect_lesson_text_entries(&out_ft.shapes)
            .into_iter()
            .find(|(t, _)| t == "Lanjut")
            .map(|(_, r)| r.center())
            .expect("Footer Lanjut button rect must exist");
        click_lesson_at(&ctx, &mut app, &mut lesson, footer_next_pos, screen);
        assert_eq!(
            lesson.page, expected_practice_page,
            "Sticky footer Lanjut on Fast-Track must jump straight to practice_page_index"
        );

        // 3. Kembali ke page 0 & klik "Buka Penjelasan Lengkap" -> expert_show_full = true -> tampilkan TUJUAN BELAJAR!
        lesson.page = 0;
        let out_ft2 = run_lesson_settled(&ctx, &mut app, &mut lesson, &input);
        let expand_pos = collect_lesson_text_entries(&out_ft2.shapes)
            .into_iter()
            .find(|(t, _)| t.contains("Buka Penjelasan Lengkap"))
            .map(|(_, r)| r.center())
            .expect("Expand full button rect must exist");
        click_lesson_at(&ctx, &mut app, &mut lesson, expand_pos, screen);
        assert!(lesson.expert_show_full);

        let out_full = run_lesson_settled(&ctx, &mut app, &mut lesson, &input);
        let full_entries = collect_lesson_text_entries(&out_full.shapes);
        let full_text: String = full_entries
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            full_text.contains("TUJUAN BELAJAR"),
            "After clicking Buka Penjelasan Lengkap, page 0 must show full TUJUAN BELAJAR"
        );

        // 4. Klik tombol mode "Pemula" -> ubah mode & reset expert_show_full menjadi false!
        let pemula_pos = full_entries
            .iter()
            .find(|(t, _)| t == "Pemula")
            .map(|(_, r)| r.center())
            .expect("Pemula mode button rect must exist");
        click_lesson_at(&ctx, &mut app, &mut lesson, pemula_pos, screen);
        assert_eq!(app.state.learning_mode, LearningMode::Beginner);
        assert!(!lesson.expert_show_full);

        // 5. Chunk tanpa entri pedagogy (t21c1) pada mode Expert tetap aman via fallback [goal, read_aloud].
        app.set_learning_mode(LearningMode::Expert);
        let mut l21 = LessonUi::open_with_rng("t21c1", &mut app.rng);
        let out_21 = run_lesson_settled(&ctx, &mut app, &mut l21, &input);
        assert_no_horizontal_text_overflow(&out_21.shapes, 360.0, "expert fast-track fallback t21c1");
        let text_21: String = collect_lesson_text_entries(&out_21.shapes)
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text_21.contains("RINGKASAN CEPAT (MODE EXPERT)"));
    }
}
