//! Modul UI asli Rust (`egui 0.37` + `egui::Painter`) untuk 4 mesin latihan
//! interaktif v2.1.0:
//!
//! 1. **`PredictSandbox`** — seluruh 7 kanvas interaktif:
//!    - `MatrixMult` (matriks `A × B = C` interaktif + sorotan dot-product + input `?`)
//!    - `RegressionMse` (plot sebar 2D + garis `ŷ = mx + c` + kotak error kuadrat merah + MSE)
//!    - `ThresholdRocPr` (2 tab: Klasifikasi 50:50 vs 1:99 + matriks konfusi + kurva ROC & PR 21 titik; Outlier Regresi + MAE/RMSE/R²)
//!    - `SvmMargin` (8 titik kelas `+1`/`-1`, klik titik untuk tandai SV, hyperplane + koridor margin hijau)
//!    - `BackpropFlow` (graf komputasi 3 simpul `u = x·w → ŷ = u+b → L = (ŷ-y)²` + panah maju cyan & gradien mundur merah)
//!    - `AttentionWeb` (10 kata Indonesia terbungkus + busur Bézier kuadratik + Kepala #1/#2 + saklar `÷√d_k`)
//!    - `CausalMask` (kisi `N×N` `Q\K` ketuk-untuk-tutup `−∞→0` vs `OK` vs `BOCOR!`)
//! 2. **`SpotTheBug`** — baris kode bernomor yang dibungkus lunak (`↪`) bebas gulir horizontal,
//!    klik baris salah menandai merah + `UiIcon::Bug`, klik baris bug mencoret merah & menampilkan perbaikan hijau.
//! 3. **`PipelineBuilder`** — lintasan pipa terakit (`↑`, `↓`, `✕`), peringatan Data Leakage langsung,
//!    kolam blok teracak deterministik, serta diagnostik kesalahan spesifik.
//! 4. **`ScenarioBranch`** — krisis multi-babak dengan pengukur langsung `Kredibilitas (0–100)` & `Waktu Tersisa`,
//!    lencana delta, umpan balik langsung per babak, ulangi skenario, dan solusi optimal.
//!
//! Seluruh tata letak dirancang mobile-first (320–360 dp): nol overflow horizontal,
//! nol `ScrollArea::horizontal` bersarang, nol `egui::Slider`, nol emoji tak-tergambar,
//! dan nol `.unwrap()`/`.expect()` di kode produksi.

use dungeon_core::labs_engine::{
    self, AttentionHead, AttentionWebState, BackpropFlowState, BackpropStage, CausalMaskState,
    DEFAULT_SCENARIO_CREDIBILITY, DEFAULT_SCENARIO_TIME, MatrixMultState, ParamMap,
    RegressionMetricChoice, RegressionMseState, SVM_POINTS_8, SandboxKind, SandboxState,
    ScenarioOptionSpec, ScenarioTurnSpec, SvmMarginState, ThresholdRocPrState, ThresholdTab,
};
use dungeon_data::lessons::{
    LessonPracticeActivity, PredictSandboxMode, ScenarioBranchTurn,
};
use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

use crate::ui::motion::{self, BurstKind, EdgeFlashKind};
use crate::ui::sprites::{self, UiIcon};
use crate::ui::theme::{self, PixelBox, color};

#[inline]
fn current_motion_time(ctx: &egui::Context, f: motion::FrameMotionCtx) -> f64 {
    if f.now > 0.0 {
        f.now
    } else {
        ctx.input(|i| i.time)
    }
}

// ============================================================================
// PUBLIC API
// ============================================================================

/// Hasil satu frame interaksi pada mesin latihan interaktif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineOutcome {
    Pending,
    Passed,
    FailedAttempt,
    Revealed,
}

/// State UI persisten untuk 4 jenis aktivitas interaktif (`PredictSandbox`,
/// `SpotTheBug`, `PipelineBuilder`, `ScenarioBranch`).
#[derive(Debug, Clone)]
pub enum InteractiveEngineUi {
    PredictSandbox {
        state: SandboxState,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
        feedback: Option<String>,
    },
    SpotTheBug {
        wrong_lines: Vec<usize>,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
        feedback: Option<String>,
    },
    PipelineBuilder {
        pool_order: Vec<usize>,
        selected_order: Vec<usize>,
        wrong_positions: Vec<usize>,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
        feedback: Option<String>,
    },
    ScenarioBranch {
        turn_index: usize,
        chosen_options: Vec<usize>,
        turn_feedback: Option<(String, i32, i32)>,
        wrong_tries: u32,
        solved: bool,
        revealed: bool,
        finished_failed: bool,
        feedback: Option<String>,
    },
}

impl InteractiveEngineUi {
    /// Returns `Some(...)` for `PredictSandbox`, `SpotTheBug`, `PipelineBuilder`, `ScenarioBranch`;
    /// `None` for other activity kinds.
    pub fn from_activity(activity: &LessonPracticeActivity) -> Option<Self> {
        match activity {
            LessonPracticeActivity::PredictSandbox {
                mode,
                mission,
                config,
                ..
            } => {
                let kind = mode_to_sandbox_kind(*mode);
                let cfg = labs_engine::param_map_from_value(config.as_ref());
                let state = SandboxState::from_activity(kind, cfg, mission);
                Some(Self::PredictSandbox {
                    state,
                    wrong_tries: 0,
                    solved: false,
                    revealed: false,
                    feedback: None,
                })
            }
            LessonPracticeActivity::SpotTheBug { .. } => Some(Self::SpotTheBug {
                wrong_lines: Vec::new(),
                wrong_tries: 0,
                solved: false,
                revealed: false,
                feedback: None,
            }),
            LessonPracticeActivity::PipelineBuilder {
                id,
                blocks,
                correct_order,
                ..
            } => {
                let pool_order =
                    labs_engine::shuffle_pipeline_indices(id, blocks.len(), correct_order);
                Some(Self::PipelineBuilder {
                    pool_order,
                    selected_order: Vec::new(),
                    wrong_positions: Vec::new(),
                    wrong_tries: 0,
                    solved: false,
                    revealed: false,
                    feedback: None,
                })
            }
            LessonPracticeActivity::ScenarioBranch { .. } => Some(Self::ScenarioBranch {
                turn_index: 0,
                chosen_options: Vec::new(),
                turn_feedback: None,
                wrong_tries: 0,
                solved: false,
                revealed: false,
                finished_failed: false,
                feedback: None,
            }),
            _ => None,
        }
    }

    /// Benar bila pengguna telah lulus atau membuka jawaban (di mode pelajaran).
    pub fn is_completed(&self) -> bool {
        match self {
            Self::PredictSandbox {
                solved, revealed, ..
            }
            | Self::SpotTheBug {
                solved, revealed, ..
            }
            | Self::PipelineBuilder {
                solved, revealed, ..
            }
            | Self::ScenarioBranch {
                solved, revealed, ..
            } => *solved || *revealed,
        }
    }
}

/// Renders graded interactive engine (for LessonModal & BossModal; in boss mode
/// hides reveal button and returns `Passed`/`FailedAttempt` directly).
pub fn show_interactive_engine(
    ui: &mut Ui,
    engine_ui: &mut InteractiveEngineUi,
    activity: &LessonPracticeActivity,
    is_boss: bool,
) -> EngineOutcome {
    match (engine_ui, activity) {
        (
            InteractiveEngineUi::PredictSandbox {
                state,
                wrong_tries,
                solved,
                revealed,
                feedback,
            },
            LessonPracticeActivity::PredictSandbox {
                id,
                mode,
                mission,
                config,
                hint,
                why,
                ..
            },
        ) => show_predict_sandbox_graded(
            ui,
            id,
            activity.prompt_text(),
            *mode,
            mission,
            labs_engine::param_map_from_value(config.as_ref()),
            hint.as_deref(),
            why,
            is_boss,
            state,
            wrong_tries,
            solved,
            revealed,
            feedback,
        ),
        (
            InteractiveEngineUi::SpotTheBug {
                wrong_lines,
                wrong_tries,
                solved,
                revealed,
                feedback,
            },
            LessonPracticeActivity::SpotTheBug {
                id,
                code_lines,
                bug_line_index,
                fixed_line,
                language,
                hint,
                why,
                ..
            },
        ) => show_spot_the_bug_graded(
            ui,
            id,
            activity.prompt_text(),
            code_lines,
            *bug_line_index,
            fixed_line,
            language.as_deref(),
            hint.as_deref(),
            why,
            is_boss,
            wrong_lines,
            wrong_tries,
            solved,
            revealed,
            feedback,
        ),
        (
            InteractiveEngineUi::PipelineBuilder {
                pool_order,
                selected_order,
                wrong_positions,
                wrong_tries,
                solved,
                revealed,
                feedback,
            },
            LessonPracticeActivity::PipelineBuilder {
                id,
                blocks,
                correct_order,
                diagnostics,
                hint,
                why,
                ..
            },
        ) => show_pipeline_builder_graded(
            ui,
            id,
            activity.prompt_text(),
            blocks,
            correct_order,
            diagnostics,
            hint.as_deref(),
            why,
            is_boss,
            pool_order,
            selected_order,
            wrong_positions,
            wrong_tries,
            solved,
            revealed,
            feedback,
        ),
        (
            InteractiveEngineUi::ScenarioBranch {
                turn_index,
                chosen_options,
                turn_feedback,
                wrong_tries,
                solved,
                revealed,
                finished_failed,
                feedback,
            },
            LessonPracticeActivity::ScenarioBranch {
                id,
                initial_credibility,
                initial_time,
                turns,
                hint,
                why,
                ..
            },
        ) => show_scenario_branch_graded(
            ui,
            id,
            activity.prompt_text(),
            initial_credibility.unwrap_or(DEFAULT_SCENARIO_CREDIBILITY),
            initial_time.unwrap_or(DEFAULT_SCENARIO_TIME),
            turns,
            hint.as_deref(),
            why,
            is_boss,
            turn_index,
            chosen_options,
            turn_feedback,
            wrong_tries,
            solved,
            revealed,
            finished_failed,
            feedback,
        ),
        _ => EngineOutcome::Pending,
    }
}

/// Renders any of the 7 `predictSandbox` canvases in free-explore mode
/// (for ScrollModal / MiniLabRenderer).
pub fn show_sandbox_free_explore(ui: &mut Ui, state: &mut SandboxState) {
    let title = sandbox_title(state.kind());
    sprites::icon_pixel_label(ui, UiIcon::Flask, title, 10.0, color::CYAN);
    ui.add_space(4.0);
    render_sandbox_canvas(ui, state, None, "free_explore", true, false);
}

// ============================================================================
// SHARED HELPERS & PIXEL PAINTING PRIMITIVES
// ============================================================================

const fn mode_to_sandbox_kind(mode: PredictSandboxMode) -> SandboxKind {
    match mode {
        PredictSandboxMode::MatrixMult => SandboxKind::MatrixMult,
        PredictSandboxMode::RegressionMse => SandboxKind::RegressionMse,
        PredictSandboxMode::ThresholdRocPr => SandboxKind::ThresholdRocPr,
        PredictSandboxMode::SvmMargin => SandboxKind::SvmMargin,
        PredictSandboxMode::BackpropFlow => SandboxKind::BackpropFlow,
        PredictSandboxMode::AttentionWeb => SandboxKind::AttentionWeb,
        PredictSandboxMode::CausalMask => SandboxKind::CausalMask,
    }
}

const fn sandbox_title(kind: SandboxKind) -> &'static str {
    match kind {
        SandboxKind::MatrixMult => "SANDBOX: PERKALIAN MATRIKS",
        SandboxKind::RegressionMse => "SANDBOX: REGRESI & KOTAK MSE",
        SandboxKind::ThresholdRocPr => "SANDBOX: THRESHOLD, ROC & PR",
        SandboxKind::SvmMargin => "SANDBOX: MARGIN SVM",
        SandboxKind::BackpropFlow => "SANDBOX: ALIRAN BACKPROP",
        SandboxKind::AttentionWeb => "SANDBOX: JARING ATTENTION",
        SandboxKind::CausalMask => "SANDBOX: TOPENG KAUSAL",
    }
}

fn format_clean_f64(v: f64) -> String {
    let clean = if v.abs() < 1e-9 { 0.0 } else { v };
    if (clean - clean.round()).abs() < 1e-6 && clean.abs() < 1e9 {
        format!("{}", clean.round() as i64)
    } else {
        format!("{clean:.2}")
    }
}

/// Bersihkan prefiks `⚠` dari pesan peringatan core agar UI selalu memakai
/// ikon piksel `UiIcon` bebas kotak tahu (`□`).
fn strip_warning_prefix(text: &str) -> &str {
    text.trim_start_matches(['\u{26A0}', '\u{FE0F}', ' '])
}

/// Alokasi kanvas berlatar gelap `ABYSS` berbingkai `BORDER_LIGHT` selebar `available_width`.
fn allocate_canvas(ui: &mut Ui, height: f32, sense: Sense) -> (Rect, Response) {
    let w = ui.available_width().max(160.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, height), sense);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, color::ABYSS);
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, color::BORDER_LIGHT),
            StrokeKind::Inside,
        );
    }
    (rect, resp)
}

/// Gambar garis putus-putus antar dua titik dengan aman (nol pembagian nol).
fn draw_dashed_segment(
    painter: &Painter,
    from: Pos2,
    to: Pos2,
    dash: f32,
    gap: f32,
    stroke: Stroke,
) {
    let delta = to - from;
    let len = delta.length();
    if len <= 0.5 || dash <= 0.0 {
        return;
    }
    let dir = delta / len;
    let step = (dash + gap.max(0.5)).max(1.0);
    let mut dist = 0.0_f32;
    while dist < len {
        let seg_end = (dist + dash).min(len);
        painter.line_segment([from + dir * dist, from + dir * seg_end], stroke);
        dist += step;
    }
}

/// Gambar panah lurus (solid atau putus-putus) beserta kepala segitiga terisi.
fn draw_arrow(
    painter: &Painter,
    from: Pos2,
    to: Pos2,
    stroke: Stroke,
    head_size: f32,
    dashed: bool,
) {
    let delta = to - from;
    let len = delta.length();
    if len <= 1.0 {
        return;
    }
    let dir = delta / len;
    let perp = Vec2::new(-dir.y, dir.x);
    let shaft_end = to - dir * (head_size * 0.7);
    if dashed {
        draw_dashed_segment(painter, from, shaft_end, 5.0, 3.0, stroke);
    } else {
        painter.line_segment([from, shaft_end], stroke);
    }
    let base = to - dir * head_size;
    let left = base + perp * (head_size * 0.52);
    let right = base - perp * (head_size * 0.52);
    painter.add(Shape::convex_polygon(
        vec![to, left, right],
        stroke.color,
        Stroke::NONE,
    ));
}

/// Gambar kurva Bézier kuadratik terpotong rapi dalam `steps` segmen.
fn draw_quadratic_bezier(
    painter: &Painter,
    p0: Pos2,
    ctrl: Pos2,
    p2: Pos2,
    steps: usize,
    stroke: Stroke,
) {
    let count = steps.max(4);
    let mut pts = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let t = i as f32 / count as f32;
        let inv = 1.0 - t;
        let x = inv * inv * p0.x + 2.0 * inv * t * ctrl.x + t * t * p2.x;
        let y = inv * inv * p0.y + 2.0 * inv * t * ctrl.y + t * t * p2.y;
        pts.push(Pos2::new(x, y));
    }
    painter.add(Shape::line(pts, stroke));
}

/// Render deretan kartu KPI kompak dalam 1 baris terbagi rata tanpa overflow.
fn show_kpi_strip(ui: &mut Ui, items: &[(&str, String, Color32)]) {
    if items.is_empty() {
        return;
    }
    let cols = items.len();
    let gap = 6.0_f32;
    let avail_w = ui.available_width().max(160.0);
    let card_w = ((avail_w - gap * (cols.saturating_sub(1) as f32)) / cols as f32).max(40.0);

    let label_font = FontId::new(10.5, FontFamily::Monospace);
    let value_font = FontId::new(13.0, FontFamily::Monospace);
    let max_text_w = (card_w - 10.0).max(24.0);

    let galleys: Vec<_> = items
        .iter()
        .map(|(label, value, accent)| {
            let lg = ui.painter().layout(
                theme::sanitize_display_text(label).into_owned(),
                label_font.clone(),
                color::MUTED,
                max_text_w,
            );
            let vg = ui.painter().layout(
                theme::sanitize_display_text(value).into_owned(),
                value_font.clone(),
                *accent,
                max_text_w,
            );
            (lg, vg, *accent)
        })
        .collect();

    let card_h = galleys
        .iter()
        .map(|(lg, vg, _)| lg.size().y + vg.size().y + 14.0)
        .fold(40.0_f32, f32::max);

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for (lg, vg, accent) in galleys {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::hover());
            if ui.is_rect_visible(rect) {
                let p = ui.painter();
                p.rect_filled(rect, 0.0, color::ABYSS);
                p.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(2.0, color::BORDER_LIGHT),
                    StrokeKind::Inside,
                );
                let clipped = p.with_clip_rect(ui.clip_rect().intersect(rect.shrink(3.0)));
                let total_h = lg.size().y + 2.0 + vg.size().y;
                let top_y = rect.center().y - total_h * 0.5;
                let l_pos = Pos2::new(rect.center().x - lg.size().x * 0.5, top_y);
                let v_pos = Pos2::new(
                    rect.center().x - vg.size().x * 0.5,
                    top_y + lg.size().y + 2.0,
                );
                clipped.galley(l_pos, lg, color::MUTED);
                clipped.galley(v_pos, vg, accent);
            }
        }
    });
}

/// Label + nilai kanan sejajar di atas `theme::pixel_slider` (terbatas ketat ke `available_width`).
fn show_slider_header(ui: &mut Ui, label: &str, value_str: &str, value_color: Color32) {
    let avail_w = ui.available_width().max(140.0);
    let val_font = FontId::new(13.5, FontFamily::Monospace);
    let val_galley = ui.painter().layout_no_wrap(
        theme::sanitize_display_text(value_str).into_owned(),
        val_font,
        value_color,
    );
    let val_w = val_galley.size().x;
    let label_max_w = (avail_w - val_w - 10.0).max(60.0);
    let label_font = FontId::new(14.0, FontFamily::Proportional);
    let label_galley = ui.painter().layout(
        theme::sanitize_display_text(label).into_owned(),
        label_font,
        color::CREAM,
        label_max_w,
    );
    let row_h = label_galley.size().y.max(val_galley.size().y).max(18.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, row_h), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
        let l_pos = Pos2::new(rect.left(), rect.center().y - label_galley.size().y * 0.5);
        let v_pos = Pos2::new(
            (rect.right() - val_w).max(rect.left()),
            rect.center().y - val_galley.size().y * 0.5,
        );
        p.galley(l_pos, label_galley, color::CREAM);
        p.galley(v_pos, val_galley, value_color);
    }
}

/// Tombol chip penuh selebar `width` dengan tinggi minimum `height` (≥ 44–48 dp).
fn sized_toggle_button(
    ui: &mut Ui,
    label: &str,
    active: bool,
    active_bg: Color32,
    active_fg: Color32,
    width: f32,
    height: f32,
) -> Response {
    let (bg, fg, border) = if active {
        (active_bg, active_fg, color::CREAM)
    } else {
        (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if resp.is_pointer_button_down_on() {
            color::PANEL_DARK
        } else if resp.hovered() && !active {
            color::PANEL_LIGHT
        } else {
            bg
        };
        p.rect_filled(rect, 0.0, fill);
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0, if resp.hovered() { color::GOLD } else { border }),
            StrokeKind::Inside,
        );
        let max_text_w = (rect.width() - 10.0).max(24.0);
        let font = FontId::new(13.0, FontFamily::Proportional);
        let galley = p.layout(
            theme::sanitize_display_text(label).into_owned(),
            font,
            fg,
            max_text_w,
        );
        let pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        p.with_clip_rect(ui.clip_rect().intersect(rect.shrink(2.0)))
            .galley(pos, galley, fg);
    }
    resp
}

/// Baris dua tombol pilihan sejajar sama lebar (tinggi ≥ `TOUCH_MIN`), nol overflow.
fn two_equal_chips(
    ui: &mut Ui,
    left_label: &str,
    left_active: bool,
    right_label: &str,
    right_active: bool,
) -> (bool, bool) {
    let gap = 6.0_f32;
    let avail_w = ui.available_width().max(160.0);
    let each_w = ((avail_w - gap) * 0.5).max(74.0);
    let mut left_clicked = false;
    let mut right_clicked = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        if sized_toggle_button(
            ui,
            left_label,
            left_active,
            color::CYAN,
            color::ABYSS,
            each_w,
            theme::TOUCH_MIN,
        )
        .clicked()
        {
            left_clicked = true;
        }
        if sized_toggle_button(
            ui,
            right_label,
            right_active,
            color::CYAN,
            color::ABYSS,
            each_w,
            theme::TOUCH_MIN,
        )
        .clicked()
        {
            right_clicked = true;
        }
    });
    (left_clicked, right_clicked)
}

/// Kotak petunjuk opsional yang muncul setelah percobaan salah ≥ 1.
fn show_hint_box(ui: &mut Ui, hint: Option<&str>) {
    let Some(h) = hint.map(str::trim).filter(|s| !s.is_empty()) else {
        return;
    };
    ui.add_space(6.0);
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        sprites::icon_label_with_colors(
            ui,
            UiIcon::Sparkle,
            color::GOLD,
            &format!("Petunjuk: {h}"),
            18.5,
            color::CREAM,
        );
    });
}

/// Kotak umpan balik kegagalan (merah).
fn show_fail_feedback_box(ui: &mut Ui, msg: &str) {
    ui.add_space(6.0);
    theme::pixel_box(ui, PixelBox::Red, |ui| {
        sprites::icon_label_with_colors(
            ui,
            UiIcon::Cross,
            color::RED,
            strip_warning_prefix(msg),
            18.5,
            color::CREAM,
        );
    });
}

/// Kotak hasil akhir (lulus / jawaban dibuka) beserta penjelasan `why`.
fn show_completed_box(ui: &mut Ui, solved: bool, feedback: Option<&str>, why: &str) {
    ui.add_space(6.0);
    let variant = if solved {
        PixelBox::Green
    } else {
        PixelBox::Gold
    };
    let (icon, title, accent) = if solved {
        (UiIcon::Check, "Berhasil!", color::GREEN)
    } else {
        (UiIcon::Eye, "Jawaban Ditampilkan", color::GOLD)
    };
    theme::pixel_box(ui, variant, |ui| {
        sprites::icon_label(ui, icon, title, 19.5, accent);
        if let Some(fb) = feedback.filter(|s| !s.trim().is_empty()) {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(theme::vt_text(strip_warning_prefix(fb), 18.5, color::CREAM))
                    .wrap(),
            );
        }
        if !why.trim().is_empty() {
            ui.add_space(4.0);
            ui.add(egui::Label::new(theme::vt_text(why, 18.5, color::MUTED)).wrap());
        }
    });
}

/// Pecah baris kode panjang menjadi beberapa segmen visual (maks `max_chars`
/// karakter) dengan penanda lanjutan `↪ ` agar nol gulir horizontal.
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
                ' ' | ',' | '(' | '[' | '{' | '=' | '+' | '-' | '*' | '/' | ':' | '.'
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

// ============================================================================
// ENGINE 1: PREDICT SANDBOX (ALL 7 CANVASES)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn show_predict_sandbox_graded(
    ui: &mut Ui,
    id: &str,
    prompt: &str,
    mode: PredictSandboxMode,
    mission: &str,
    cfg: Option<&ParamMap>,
    hint: Option<&str>,
    why: &str,
    is_boss: bool,
    state: &mut SandboxState,
    wrong_tries: &mut u32,
    solved: &mut bool,
    revealed: &mut bool,
    feedback: &mut Option<String>,
) -> EngineOutcome {
    let locked = *solved || *revealed;
    let mut outcome = EngineOutcome::Pending;

    if !prompt.trim().is_empty() {
        ui.add(egui::Label::new(theme::vt_text(prompt, 20.0, color::CREAM)).wrap());
        ui.add_space(4.0);
    }

    if !mission.trim().is_empty() {
        theme::pixel_box(ui, PixelBox::Cyan, |ui| {
            sprites::icon_label_with_colors(
                ui,
                UiIcon::Quest,
                color::CYAN,
                &format!("Misi: {mission}"),
                18.5,
                color::CREAM,
            );
        });
        ui.add_space(6.0);
    }

    render_sandbox_canvas(ui, state, cfg, id, false, locked);

    if !locked {
        ui.add_space(8.0);
        let check_resp = theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Check,
            "Periksa Jawaban",
            color::GREEN_DARK,
            color::CREAM,
        );
        if check_resp.clicked() {
            let origin = Some(check_resp.rect.center());
            let eval = state.evaluate(cfg);
            *feedback = Some(eval.feedback);
            if eval.passed {
                *solved = true;
                motion::queue_burst(ui.ctx(), BurstKind::CorrectSpark, origin);
                motion::queue_popup(ui.ctx(), "TEPAT!", color::GREEN, origin);
                outcome = EngineOutcome::Passed;
            } else {
                *wrong_tries += 1;
                motion::queue_shake(ui.ctx(), 4.0, 0.22, Some(EdgeFlashKind::HitRed));
                outcome = EngineOutcome::FailedAttempt;
            }
        }

        if !*solved {
            if let Some(fb) = feedback.as_deref() {
                show_fail_feedback_box(ui, fb);
            }
            if *wrong_tries >= 1 {
                show_hint_box(ui, hint);
            }
            if !is_boss && *wrong_tries >= 2 {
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
                    let kind = mode_to_sandbox_kind(mode);
                    *state = SandboxState::reveal_for(kind, cfg, mission);
                    *revealed = true;
                    *feedback = Some("Solusi optimal diterapkan pada kanvas di atas.".to_string());
                    outcome = EngineOutcome::Revealed;
                }
            }
        }
    } else {
        show_completed_box(ui, *solved, feedback.as_deref(), why);
    }

    outcome
}

fn render_sandbox_canvas(
    ui: &mut Ui,
    state: &mut SandboxState,
    cfg: Option<&ParamMap>,
    id_salt: &str,
    free_explore: bool,
    locked: bool,
) {
    match state {
        SandboxState::MatrixMult(s) => {
            render_matrix_mult_canvas(ui, s, id_salt, free_explore, locked)
        }
        SandboxState::RegressionMse(s) => {
            render_regression_mse_canvas(ui, s, cfg, free_explore, locked)
        }
        SandboxState::ThresholdRocPr(s) => {
            render_threshold_roc_pr_canvas(ui, s, free_explore, locked)
        }
        SandboxState::SvmMargin(s) => render_svm_margin_canvas(ui, s, locked),
        SandboxState::BackpropFlow(s) => render_backprop_flow_canvas(ui, s, locked),
        SandboxState::AttentionWeb(s) => render_attention_web_canvas(ui, s, locked),
        SandboxState::CausalMask(s) => render_causal_mask_canvas(ui, s, locked),
    }
}

// ----------------------------------------------------------------------------
// SANDBOX 1: MATRIX MULTIPLICATION (`A × B = C`)
// ----------------------------------------------------------------------------

fn render_matrix_mult_canvas(
    ui: &mut Ui,
    state: &mut MatrixMultState,
    id_salt: &str,
    free_explore: bool,
    locked: bool,
) {
    let hide_target = !free_explore && !locked;
    let metrics = labs_engine::compute_matrix_mult(state, hide_target);

    ui.add(
        egui::Label::new(theme::vt_text(
            "Ketuk sel hasil C[r,c] untuk menyorot baris A dan kolom B:",
            17.5,
            color::MUTED,
        ))
        .wrap(),
    );
    ui.add_space(4.0);

    let a_rows = state.matrix_a.len();
    let a_cols = state.matrix_a.first().map_or(0, Vec::len);
    let b_rows = state.matrix_b.len();
    let b_cols = state.matrix_b.first().map_or(0, Vec::len);
    let c_rows = metrics.matrix_c.len();
    let c_cols = metrics.matrix_c.first().map_or(0, Vec::len);

    let avail_w = ui.available_width().max(180.0);
    let ab_cell = 34.0_f32;
    let c_cell = 44.0_f32;
    let cell_gap = 3.0_f32;
    let mat_w = |cols: usize, cell: f32| -> f32 {
        (cols as f32) * cell + (cols.saturating_sub(1) as f32) * cell_gap + 10.0
    };
    let single_row_w = mat_w(a_cols, ab_cell)
        + 18.0
        + mat_w(b_cols, ab_cell)
        + 18.0
        + mat_w(c_cols, c_cell)
        + 36.0;
    let stack_c_below = single_row_w > avail_w;

    let paint_readonly_matrix = |ui: &mut Ui,
                                 title: &str,
                                 rows: &[Vec<f64>],
                                 cell_sz: f32,
                                 hl_row: Option<usize>,
                                 hl_col: Option<usize>,
                                 hl_bg: Color32,
                                 hl_border: Color32| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(theme::pixel_text(title, 9.0, color::MUTED));
            let r_cnt = rows.len().max(1);
            let c_cnt = rows.first().map_or(1, Vec::len).max(1);
            let box_w = mat_w(c_cnt, cell_sz);
            let box_h =
                (r_cnt as f32) * cell_sz + (r_cnt.saturating_sub(1) as f32) * cell_gap + 8.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover());
            if ui.is_rect_visible(rect) {
                let p = ui.painter();
                draw_matrix_brackets(p, rect, color::BORDER_LIGHT);
                for (r, row) in rows.iter().enumerate() {
                    for (c, &val) in row.iter().enumerate() {
                        let is_hl = hl_row == Some(r) || hl_col == Some(c);
                        let min = Pos2::new(
                            rect.left() + 5.0 + (c as f32) * (cell_sz + cell_gap),
                            rect.top() + 4.0 + (r as f32) * (cell_sz + cell_gap),
                        );
                        let cell_rect = Rect::from_min_size(min, Vec2::splat(cell_sz));
                        p.rect_filled(
                            cell_rect,
                            0.0,
                            if is_hl { hl_bg } else { color::DUNGEON },
                        );
                        p.rect_stroke(
                            cell_rect,
                            0.0,
                            Stroke::new(
                                if is_hl { 2.0 } else { 1.0 },
                                if is_hl { hl_border } else { color::BORDER_LIGHT },
                            ),
                            StrokeKind::Inside,
                        );
                        p.text(
                            cell_rect.center(),
                            Align2::CENTER_CENTER,
                            format_clean_f64(val),
                            FontId::new(13.0, FontFamily::Monospace),
                            if is_hl { hl_border } else { color::CREAM },
                        );
                    }
                }
            }
        });
    };

    let mut clicked_cell: Option<(usize, usize)> = None;
    let c_cell_actual = if stack_c_below {
        48.0_f32.min(((avail_w - 40.0) / c_cols.max(1) as f32).max(40.0))
    } else {
        c_cell
    };

    let render_c_matrix = |ui: &mut Ui, clicked: &mut Option<(usize, usize)>| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.label(theme::pixel_text("C (ketuk)", 9.0, color::GOLD));
            let box_w = mat_w(c_cols.max(1), c_cell_actual);
            let box_h = (c_rows.max(1) as f32) * c_cell_actual
                + (c_rows.saturating_sub(1) as f32) * cell_gap
                + 8.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover());
            if ui.is_rect_visible(rect) {
                draw_matrix_brackets(ui.painter(), rect, color::GOLD);
            }
            for r in 0..c_rows {
                for c in 0..c_cols {
                    let min = Pos2::new(
                        rect.left() + 5.0 + (c as f32) * (c_cell_actual + cell_gap),
                        rect.top() + 4.0 + (r as f32) * (c_cell_actual + cell_gap),
                    );
                    let cell_rect = Rect::from_min_size(min, Vec2::splat(c_cell_actual));
                    let resp = ui.interact(
                        cell_rect,
                        ui.make_persistent_id((id_salt, "mat_c_cell", r, c)),
                        Sense::click(),
                    );
                    if resp.clicked() {
                        *clicked = Some((r, c));
                    }
                    if ui.is_rect_visible(cell_rect) {
                        let is_active = state.active_cell == (r, c);
                        let is_target = r == state.target_row && c == state.target_col;
                        let val = metrics
                            .matrix_c
                            .get(r)
                            .and_then(|row| row.get(c))
                            .copied()
                            .unwrap_or(0.0);
                        let label = if hide_target && is_target {
                            "?".to_string()
                        } else {
                            format_clean_f64(val)
                        };
                        let bg = if is_active {
                            color::GOLD_BOX_BG
                        } else if is_target && locked {
                            color::GREEN_BOX_BG
                        } else {
                            color::PANEL_INNER
                        };
                        let border = if is_active || resp.hovered() {
                            color::GOLD
                        } else if is_target {
                            if locked { color::GREEN } else { color::GOLD }
                        } else {
                            color::BORDER_LIGHT
                        };
                        let fg = if hide_target && is_target {
                            color::GOLD
                        } else if is_target && locked {
                            color::GREEN
                        } else {
                            color::CREAM
                        };
                        let p = ui.painter();
                        p.rect_filled(cell_rect, 0.0, bg);
                        p.rect_stroke(
                            cell_rect,
                            0.0,
                            Stroke::new(if is_active { 2.5 } else { 1.5 }, border),
                            StrokeKind::Inside,
                        );
                        p.text(
                            cell_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::new(14.0, FontFamily::Monospace),
                            fg,
                        );
                    }
                }
            }
        });
    };

    let ab_cell_fit = if stack_c_below {
        let max_ab = ((avail_w - 42.0) / (a_cols + b_cols).max(1) as f32).clamp(28.0, 42.0);
        max_ab.min(ab_cell + 4.0)
    } else {
        ab_cell
    };

    let _ = (a_rows, b_rows);
    egui::Frame::new()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width((avail_w - 20.0).max(140.0));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                paint_readonly_matrix(
                    ui,
                    "A",
                    &state.matrix_a,
                    ab_cell_fit,
                    Some(state.active_cell.0),
                    None,
                    color::CYAN_BOX_BG,
                    color::CYAN,
                );
                ui.label(theme::mono_text("×", 16.0, color::GOLD));
                paint_readonly_matrix(
                    ui,
                    "B",
                    &state.matrix_b,
                    ab_cell_fit,
                    None,
                    Some(state.active_cell.1),
                    color::PURPLE_BOX_BG,
                    color::PURPLE_LIGHT,
                );
                if !stack_c_below {
                    ui.label(theme::mono_text("=", 16.0, color::GOLD));
                    render_c_matrix(ui, &mut clicked_cell);
                }
            });
            if stack_c_below {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(theme::mono_text("=", 16.0, color::GOLD));
                    render_c_matrix(ui, &mut clicked_cell);
                });
            }
        });

    if let Some(cell) = clicked_cell {
        state.active_cell = cell;
    }

    // Recompute breakdown immediately if active_cell changed this frame.
    let updated = labs_engine::compute_matrix_mult(state, hide_target);
    ui.add_space(6.0);
    egui::Frame::new()
        .fill(color::CYAN_BOX_BG)
        .stroke(Stroke::new(2.0, color::CYAN))
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width((avail_w - 20.0).max(140.0));
            ui.add(
                egui::Label::new(theme::mono_text(&updated.breakdown_full, 13.0, color::CREAM))
                    .wrap(),
            );
        });

    if !free_explore {
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "Masukkan nilai untuk sel C[{},{}] (?):",
                    state.target_row + 1,
                    state.target_col + 1
                ),
                18.5,
                color::GOLD,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
        let edit_w = avail_w.clamp(140.0, 260.0);
        ui.add_enabled(
            !locked,
            egui::TextEdit::singleline(&mut state.guess)
                .id_salt(("sandbox_matrix_mult_guess", id_salt))
                .desired_width(edit_w)
                .min_size(Vec2::new(edit_w, theme::TOUCH_MIN))
                .hint_text("Ketik angka, mis. 5"),
        );
    }
}

fn draw_matrix_brackets(painter: &Painter, rect: Rect, col: Color32) {
    let s = Stroke::new(2.0, col);
    let arm = 5.0_f32;
    // Kurung siku kiri `[`
    painter.line_segment([rect.left_top(), rect.left_bottom()], s);
    painter.line_segment([rect.left_top(), rect.left_top() + Vec2::new(arm, 0.0)], s);
    painter.line_segment(
        [rect.left_bottom(), rect.left_bottom() + Vec2::new(arm, 0.0)],
        s,
    );
    // Kurung siku kanan `]`
    painter.line_segment([rect.right_top(), rect.right_bottom()], s);
    painter.line_segment(
        [rect.right_top(), rect.right_top() - Vec2::new(arm, 0.0)],
        s,
    );
    painter.line_segment(
        [
            rect.right_bottom(),
            rect.right_bottom() - Vec2::new(arm, 0.0),
        ],
        s,
    );
}

// ----------------------------------------------------------------------------
// SANDBOX 2: REGRESSION MSE (2D Scatter + Fitted Line + Red Error Squares)
// ----------------------------------------------------------------------------

fn render_regression_mse_canvas(
    ui: &mut Ui,
    state: &mut RegressionMseState,
    cfg: Option<&ParamMap>,
    free_explore: bool,
    locked: bool,
) {
    let metrics = labs_engine::compute_regression_mse(state, cfg);
    let mse_ok = metrics.mse <= metrics.max_mse;
    let mse_color = if mse_ok { color::GREEN } else { color::RED };

    let mut kpis = vec![
        (
            "Garis",
            format!("ŷ={:.1}x+{:.1}", state.slope_m, state.intercept_c),
            color::CYAN,
        ),
        ("MSE", format!("{:.3}", metrics.mse), mse_color),
    ];
    if !free_explore {
        kpis.push((
            "Target",
            format!("≤ {}", format_clean_f64(metrics.max_mse)),
            color::GOLD,
        ));
    }
    show_kpi_strip(ui, &kpis);
    ui.add_space(6.0);

    let (canvas_rect, _) = allocate_canvas(ui, 190.0, Sense::hover());
    if ui.is_rect_visible(canvas_rect) {
        let p = ui.painter();
        let plot_rect = Rect::from_min_max(
            Pos2::new(canvas_rect.left() + 30.0, canvas_rect.top() + 12.0),
            Pos2::new(canvas_rect.right() - 12.0, canvas_rect.bottom() - 22.0),
        );

        let max_pt_x = state
            .points
            .iter()
            .map(|&(x, _)| x)
            .fold(4.5_f64, f64::max);
        let max_pt_y = state
            .points
            .iter()
            .map(|&(_, y)| y)
            .fold(10.5_f64, f64::max);
        let x_max = (max_pt_x + 0.6).max(5.0);
        let y_max = (max_pt_y + 1.5).max(12.0);

        let to_screen = |x: f64, y: f64| -> Pos2 {
            let tx = (x / x_max) as f32;
            let ty = (y / y_max) as f32;
            Pos2::new(
                plot_rect.left() + tx * plot_rect.width(),
                plot_rect.bottom() - ty * plot_rect.height(),
            )
        };

        // Kisi halus + sumbu X/Y
        let grid_col = Color32::from_rgba_unmultiplied(0x5c, 0x4e, 0x99, 64);
        for step in 0..=4 {
            let gy = y_max * (step as f64) / 4.0;
            let sy = to_screen(0.0, gy).y;
            p.line_segment(
                [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.right(), sy)],
                Stroke::new(1.0, grid_col),
            );
            p.text(
                Pos2::new(plot_rect.left() - 4.0, sy),
                Align2::RIGHT_CENTER,
                format!("{}", gy.round() as i64),
                FontId::new(10.0, FontFamily::Monospace),
                color::MUTED,
            );
        }
        for step in 0..=5 {
            let gx = step as f64;
            if gx <= x_max {
                let sx = to_screen(gx, 0.0).x;
                p.line_segment(
                    [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.bottom())],
                    Stroke::new(1.0, grid_col),
                );
                p.text(
                    Pos2::new(sx, plot_rect.bottom() + 4.0),
                    Align2::CENTER_TOP,
                    format!("{step}"),
                    FontId::new(10.0, FontFamily::Monospace),
                    color::MUTED,
                );
            }
        }
        p.line_segment(
            [plot_rect.left_bottom(), plot_rect.right_bottom()],
            Stroke::new(1.5, color::BORDER_LIGHT),
        );
        p.line_segment(
            [plot_rect.left_top(), plot_rect.left_bottom()],
            Stroke::new(1.5, color::BORDER_LIGHT),
        );

        let clipped = p.with_clip_rect(ui.clip_rect().intersect(plot_rect));

        // Kotak error kuadrat translusen merah
        for sq in &metrics.error_squares {
            let pt_s = to_screen(sq.x, sq.y);
            let pred_s = to_screen(sq.x, sq.pred_y);
            let top_y = pt_s.y.min(pred_s.y);
            let bot_y = pt_s.y.max(pred_s.y);
            let side = (bot_y - top_y).min(64.0);
            if side >= 1.5 {
                let left_x = if pt_s.x + side <= plot_rect.right() {
                    pt_s.x
                } else {
                    (pt_s.x - side).max(plot_rect.left())
                };
                let sq_rect = Rect::from_min_max(
                    Pos2::new(left_x, top_y),
                    Pos2::new(left_x + side, bot_y),
                );
                clipped.rect_filled(
                    sq_rect,
                    0.0,
                    Color32::from_rgba_unmultiplied(0xe8, 0x3b, 0x47, 68),
                );
                clipped.rect_stroke(
                    sq_rect,
                    0.0,
                    Stroke::new(1.2, color::RED),
                    StrokeKind::Inside,
                );
            }
            clipped.line_segment([pt_s, pred_s], Stroke::new(1.6, color::RED));
        }

        // Garis prediksi cyan `ŷ = mx + c`
        let line_a = to_screen(0.0, state.intercept_c);
        let line_b = to_screen(x_max, state.slope_m * x_max + state.intercept_c);
        clipped.line_segment([line_a, line_b], Stroke::new(2.5, color::CYAN));

        // Titik data (lingkaran emas)
        for &(x, y) in &state.points {
            let pos = to_screen(x, y);
            clipped.circle_filled(pos, 5.0, color::GOLD);
            clipped.circle_stroke(pos, 5.0, Stroke::new(1.5, color::CREAM));
        }
    }

    ui.add_space(6.0);
    ui.add_enabled_ui(!locked, |ui| {
        show_slider_header(
            ui,
            "Kemiringan (m)",
            &format!("{:.1}", state.slope_m),
            color::CYAN,
        );
        theme::pixel_slider(ui, &mut state.slope_m, -0.5..=4.0, Some(0.1));
        ui.add_space(4.0);
        show_slider_header(
            ui,
            "Intersep (c)",
            &format!("{:.1}", state.intercept_c),
            color::GOLD,
        );
        theme::pixel_slider(ui, &mut state.intercept_c, -2.0..=6.0, Some(0.1));
    });
}

// ----------------------------------------------------------------------------
// SANDBOX 3: THRESHOLD / ROC / PR + OUTLIER MAE / RMSE / R²
// ----------------------------------------------------------------------------

fn render_threshold_roc_pr_canvas(
    ui: &mut Ui,
    state: &mut ThresholdRocPrState,
    free_explore: bool,
    locked: bool,
) {
    ui.add_enabled_ui(!locked, |ui| {
        let (cls_clicked, reg_clicked) = two_equal_chips(
            ui,
            "Klasifikasi",
            state.tab == ThresholdTab::Classification,
            "Outlier Regresi",
            state.tab == ThresholdTab::Regression,
        );
        if cls_clicked {
            state.tab = ThresholdTab::Classification;
        }
        if reg_clicked {
            state.tab = ThresholdTab::Regression;
        }
    });
    ui.add_space(6.0);

    let metrics = labs_engine::compute_threshold_roc_pr(state);

    match state.tab {
        ThresholdTab::Classification => {
            ui.add_enabled_ui(!locked, |ui| {
                let (bal_clicked, imb_clicked) = two_equal_chips(
                    ui,
                    "Seimbang 50:50",
                    !state.imbalanced_mode,
                    "Timpang 1:99",
                    state.imbalanced_mode,
                );
                if bal_clicked {
                    state.imbalanced_mode = false;
                }
                if imb_clicked {
                    state.imbalanced_mode = true;
                }
                ui.add_space(6.0);
                show_slider_header(
                    ui,
                    "Ambang Batas (τ)",
                    &format!("{:.2}", state.threshold),
                    color::GOLD,
                );
                theme::pixel_slider(ui, &mut state.threshold, 0.05..=0.95, Some(0.05));
            });

            // Recompute after slider/toggle change so confusion & curves stay frame-exact.
            let m = labs_engine::compute_threshold_roc_pr(state);
            let conf = m.confusion;

            ui.add_space(6.0);
            // Matriks Konfusi 2×2
            let gap = 6.0_f32;
            let avail_w = ui.available_width().max(160.0);
            let cell_w = ((avail_w - gap) * 0.5).max(74.0);
            let paint_cm_cell = |ui: &mut Ui,
                                 code: &str,
                                 sub: &str,
                                 count: u32,
                                 bg: Color32,
                                 accent: Color32| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(cell_w, 46.0), Sense::hover());
                if ui.is_rect_visible(rect) {
                    let p = ui.painter();
                    p.rect_filled(rect, 0.0, bg);
                    p.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(2.0, accent),
                        StrokeKind::Inside,
                    );
                    let clipped = p.with_clip_rect(ui.clip_rect().intersect(rect.shrink(3.0)));
                    clipped.text(
                        Pos2::new(rect.left() + 8.0, rect.top() + 14.0),
                        Align2::LEFT_CENTER,
                        code,
                        FontId::new(12.5, FontFamily::Monospace),
                        accent,
                    );
                    clipped.text(
                        Pos2::new(rect.right() - 8.0, rect.top() + 14.0),
                        Align2::RIGHT_CENTER,
                        count.to_string(),
                        FontId::new(15.0, FontFamily::Monospace),
                        color::CREAM,
                    );
                    clipped.text(
                        Pos2::new(rect.left() + 8.0, rect.bottom() - 12.0),
                        Align2::LEFT_CENTER,
                        sub,
                        FontId::new(10.0, FontFamily::Monospace),
                        color::MUTED,
                    );
                }
            };
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                paint_cm_cell(
                    ui,
                    "TP",
                    "Benar Positif",
                    conf.tp,
                    color::GREEN_BOX_BG,
                    color::GREEN,
                );
                paint_cm_cell(
                    ui,
                    "FP",
                    "Alarm Palsu",
                    conf.fp,
                    color::RED_BOX_BG,
                    color::RED,
                );
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                paint_cm_cell(
                    ui,
                    "FN",
                    "Positif Lolos",
                    conf.fn_count,
                    color::GOLD_BOX_BG,
                    color::GOLD,
                );
                paint_cm_cell(
                    ui,
                    "TN",
                    "Benar Negatif",
                    conf.tn,
                    color::CYAN_BOX_BG,
                    color::CYAN,
                );
            });

            ui.add_space(6.0);
            show_kpi_strip(
                ui,
                &[
                    (
                        "Acc",
                        format!("{}%", labs_engine::js_round(conf.acc * 100.0) as i64),
                        color::CREAM,
                    ),
                    (
                        "Prec",
                        format!("{}%", labs_engine::js_round(conf.prec * 100.0) as i64),
                        color::PURPLE_LIGHT,
                    ),
                    (
                        "Rec",
                        format!("{}%", labs_engine::js_round(conf.rec * 100.0) as i64),
                        color::CYAN,
                    ),
                    ("F1", format!("{:.2}", conf.f1), color::GOLD),
                ],
            );

            ui.add_space(6.0);
            // Kurva ROC & PR berdampingan (21 titik + titik emas aktif)
            let plot_w = ((avail_w - gap) * 0.5).max(80.0);
            let plot_h = 132.0_f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                paint_unit_curve_card(
                    ui,
                    plot_w,
                    plot_h,
                    "ROC",
                    "FPR",
                    "TPR",
                    color::CYAN,
                    &m.roc_curve,
                    (conf.fpr, conf.rec),
                    true,
                    None,
                );
                paint_unit_curve_card(
                    ui,
                    plot_w,
                    plot_h,
                    "PR",
                    "Rec",
                    "Prec",
                    color::PURPLE_LIGHT,
                    &m.pr_curve,
                    (conf.rec, conf.prec),
                    false,
                    Some(if state.imbalanced_mode { 0.01 } else { 0.5 }),
                );
            });
        }
        ThresholdTab::Regression => {
            ui.add_enabled_ui(!locked, |ui| {
                show_slider_header(
                    ui,
                    "Titik Outlier #5 (y)",
                    &format!("{:.0}", state.outlier_y),
                    if state.outlier_y >= 20.0 {
                        color::RED
                    } else {
                        color::GOLD
                    },
                );
                theme::pixel_slider(ui, &mut state.outlier_y, 8.0..=30.0, Some(2.0));
            });

            let out = labs_engine::compute_outlier_metrics(state.outlier_y);
            ui.add_space(6.0);
            let (canvas_rect, _) = allocate_canvas(ui, 162.0, Sense::hover());
            if ui.is_rect_visible(canvas_rect) {
                let p = ui.painter();
                let plot = Rect::from_min_max(
                    Pos2::new(canvas_rect.left() + 30.0, canvas_rect.top() + 12.0),
                    Pos2::new(canvas_rect.right() - 12.0, canvas_rect.bottom() - 20.0),
                );
                let to_s = |x: f64, y: f64| -> Pos2 {
                    Pos2::new(
                        plot.left() + (x / 6.0) as f32 * plot.width(),
                        plot.bottom() - (y / 32.0) as f32 * plot.height(),
                    )
                };
                let grid_col = Color32::from_rgba_unmultiplied(0x5c, 0x4e, 0x99, 64);
                for tick in [0.0, 10.0, 20.0, 30.0] {
                    let sy = to_s(0.0, tick).y;
                    p.line_segment(
                        [Pos2::new(plot.left(), sy), Pos2::new(plot.right(), sy)],
                        Stroke::new(1.0, grid_col),
                    );
                    p.text(
                        Pos2::new(plot.left() - 4.0, sy),
                        Align2::RIGHT_CENTER,
                        format!("{}", tick as i64),
                        FontId::new(10.0, FontFamily::Monospace),
                        color::MUTED,
                    );
                }
                p.line_segment(
                    [plot.left_bottom(), plot.right_bottom()],
                    Stroke::new(1.5, color::BORDER_LIGHT),
                );
                p.line_segment(
                    [plot.left_top(), plot.left_bottom()],
                    Stroke::new(1.5, color::BORDER_LIGHT),
                );
                let clipped = p.with_clip_rect(ui.clip_rect().intersect(plot));
                // Garis referensi `ŷ = 2x`
                clipped.line_segment([to_s(0.5, 1.0), to_s(5.5, 11.0)], Stroke::new(2.2, color::CYAN));

                // Batang error vertikal & titik
                for (i, &(x, y)) in out.points.iter().enumerate() {
                    let pred_y = 2.0 * x;
                    let pt = to_s(x, y);
                    let pr = to_s(x, pred_y);
                    if (y - pred_y).abs() > 0.1 {
                        clipped.line_segment([pr, pt], Stroke::new(2.2, color::RED));
                    }
                    let dot_col = if i == 4 && y >= 14.0 {
                        color::RED
                    } else {
                        color::GOLD
                    };
                    clipped.circle_filled(pt, 5.0, dot_col);
                    clipped.circle_stroke(pt, 5.0, Stroke::new(1.5, color::CREAM));
                }
                let err5 = state.outlier_y - 10.0;
                if err5.abs() > 0.5 {
                    let label_pos = to_s(4.6, (state.outlier_y + 10.0) * 0.5);
                    clipped.text(
                        label_pos,
                        Align2::RIGHT_CENTER,
                        format!("err={err5:+.0}"),
                        FontId::new(10.5, FontFamily::Monospace),
                        color::RED,
                    );
                }
            }

            ui.add_space(6.0);
            let _ = metrics;
            show_kpi_strip(
                ui,
                &[
                    ("MAE", format!("{:.2}", out.mae), color::CYAN),
                    (
                        "RMSE",
                        format!("{:.2}", out.rmse),
                        if out.rmse > out.mae * 1.25 {
                            color::RED
                        } else {
                            color::GOLD
                        },
                    ),
                    ("R²", format!("{:.2}", out.r2), color::PURPLE_LIGHT),
                ],
            );

            if !free_explore {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        "Metrik mana yang PALING sensitif terhadap outlier?",
                        18.0,
                        color::GOLD,
                    ))
                    .wrap(),
                );
                ui.add_space(4.0);
                ui.add_enabled_ui(!locked, |ui| {
                    let (mae_clicked, rmse_clicked) = two_equal_chips(
                        ui,
                        "MAE",
                        state.reg_choice == Some(RegressionMetricChoice::Mae),
                        "RMSE",
                        state.reg_choice == Some(RegressionMetricChoice::Rmse),
                    );
                    if mae_clicked {
                        state.reg_choice = Some(RegressionMetricChoice::Mae);
                    }
                    if rmse_clicked {
                        state.reg_choice = Some(RegressionMetricChoice::Rmse);
                    }
                });
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_unit_curve_card(
    ui: &mut Ui,
    width: f32,
    height: f32,
    title: &str,
    x_label: &str,
    y_label: &str,
    curve_color: Color32,
    points: &[(f64, f64)],
    live_dot: (f64, f64),
    diagonal_baseline: bool,
    horiz_baseline: Option<f64>,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    p.rect_filled(rect, 0.0, color::ABYSS);
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(2.0, color::BORDER_LIGHT),
        StrokeKind::Inside,
    );

    p.text(
        Pos2::new(rect.left() + 6.0, rect.top() + 4.0),
        Align2::LEFT_TOP,
        title,
        FontId::new(10.5, FontFamily::Monospace),
        curve_color,
    );

    let plot = Rect::from_min_max(
        Pos2::new(rect.left() + 32.0, rect.top() + 20.0),
        Pos2::new(rect.right() - 8.0, rect.bottom() - 18.0),
    );
    if plot.width() < 12.0 || plot.height() < 12.0 {
        return;
    }
    let to_s = |x: f64, y: f64| -> Pos2 {
        Pos2::new(
            plot.left() + (x.clamp(0.0, 1.0) as f32) * plot.width(),
            plot.bottom() - (y.clamp(0.0, 1.0) as f32) * plot.height(),
        )
    };

    p.line_segment(
        [plot.left_bottom(), plot.right_bottom()],
        Stroke::new(1.2, color::BORDER_LIGHT),
    );
    p.line_segment(
        [plot.left_top(), plot.left_bottom()],
        Stroke::new(1.2, color::BORDER_LIGHT),
    );
    p.text(
        Pos2::new(plot.center().x, rect.bottom() - 3.0),
        Align2::CENTER_BOTTOM,
        x_label,
        FontId::new(9.5, FontFamily::Monospace),
        color::MUTED,
    );
    p.text(
        Pos2::new(plot.left() - 4.5, plot.center().y),
        Align2::RIGHT_CENTER,
        y_label,
        FontId::new(9.0, FontFamily::Monospace),
        color::MUTED,
    );

    let clipped = p.with_clip_rect(ui.clip_rect().intersect(plot.expand(5.0)));
    if diagonal_baseline {
        draw_dashed_segment(
            &clipped,
            to_s(0.0, 0.0),
            to_s(1.0, 1.0),
            4.0,
            3.0,
            Stroke::new(1.0, color::BORDER_LIGHT),
        );
    }
    if let Some(base_y) = horiz_baseline {
        draw_dashed_segment(
            &clipped,
            to_s(0.0, base_y),
            to_s(1.0, base_y),
            4.0,
            3.0,
            Stroke::new(1.0, color::BORDER_LIGHT),
        );
    }
    if points.len() >= 2 {
        let poly: Vec<Pos2> = points.iter().map(|&(x, y)| to_s(x, y)).collect();
        clipped.add(Shape::line(poly, Stroke::new(2.0, curve_color)));
    }
    let dot = to_s(live_dot.0, live_dot.1);
    clipped.circle_filled(dot, 4.5, color::GOLD);
    clipped.circle_stroke(dot, 4.5, Stroke::new(1.5, color::CREAM));
}

// ----------------------------------------------------------------------------
// SANDBOX 4: SVM MARGIN (8 Points, Clickable SV Ring, Green Margin Highway)
// ----------------------------------------------------------------------------

fn render_svm_margin_canvas(ui: &mut Ui, state: &mut SvmMarginState, locked: bool) {
    let metrics = labs_engine::compute_svm_margin(state);

    show_kpi_strip(
        ui,
        &[
            (
                "Margin",
                format!("{:.2}", metrics.margin_width),
                if metrics.misclassified == 0 && metrics.margin_width >= 1.9 {
                    color::GREEN
                } else {
                    color::GOLD
                },
            ),
            (
                "Salah",
                metrics.misclassified.to_string(),
                if metrics.misclassified == 0 {
                    color::GREEN
                } else {
                    color::RED
                },
            ),
            (
                "SV Tanda",
                format!("{}/4", state.marked_svs.len()),
                color::CYAN,
            ),
        ],
    );
    ui.add_space(6.0);

    let (canvas_rect, resp) = allocate_canvas(
        ui,
        205.0,
        if locked { Sense::hover() } else { Sense::click() },
    );
    let inner = canvas_rect.shrink(12.0);
    let side = inner.width().min(inner.height()).max(80.0);
    let plot_rect = Rect::from_center_size(inner.center(), Vec2::splat(side));
    let to_s = |x: f64, y: f64| -> Pos2 {
        Pos2::new(
            plot_rect.left() + (x / 6.0) as f32 * plot_rect.width(),
            plot_rect.bottom() - (y / 6.0) as f32 * plot_rect.height(),
        )
    };

    if !locked && resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let mut closest: Option<(&'static str, f32)> = None;
            for pt in &SVM_POINTS_8 {
                let d = to_s(pt.x, pt.y).distance(pos);
                if d <= 22.0 && closest.is_none_or(|(_, best)| d < best) {
                    closest = Some((pt.id, d));
                }
            }
            if let Some((pid, _)) = closest {
                state.toggle_support_vector(pid);
            }
        }
    }

    if ui.is_rect_visible(canvas_rect) {
        let p = ui.painter();
        let grid_col = Color32::from_rgba_unmultiplied(0x5c, 0x4e, 0x99, 55);
        for step in 0..=6 {
            let v = step as f64;
            let sx = to_s(v, 0.0).x;
            let sy = to_s(0.0, v).y;
            p.line_segment(
                [Pos2::new(sx, plot_rect.top()), Pos2::new(sx, plot_rect.bottom())],
                Stroke::new(1.0, grid_col),
            );
            p.line_segment(
                [Pos2::new(plot_rect.left(), sy), Pos2::new(plot_rect.right(), sy)],
                Stroke::new(1.0, grid_col),
            );
        }
        p.rect_stroke(
            plot_rect,
            0.0,
            Stroke::new(1.2, color::BORDER_LIGHT),
            StrokeKind::Inside,
        );

        let clipped = p.with_clip_rect(ui.clip_rect().intersect(plot_rect));
        let rad = state.angle_deg * std::f64::consts::PI / 180.0;
        let tx = rad.cos();
        let ty = rad.sin();
        let nx = metrics.nx;
        let ny = metrics.ny;
        let cx = 3.0 + state.shift * nx;
        let cy = 3.0 + state.shift * ny;
        let span = 9.0_f64;

        // Koridor jalan tol margin hijau translusen
        if metrics.misclassified == 0 && metrics.margin_width > 0.02 {
            let half = metrics.margin_width * 0.5;
            let pa = to_s(cx + half * nx - span * tx, cy + half * ny - span * ty);
            let pb = to_s(cx + half * nx + span * tx, cy + half * ny + span * ty);
            let ma = to_s(cx - half * nx - span * tx, cy - half * ny - span * ty);
            let mb = to_s(cx - half * nx + span * tx, cy - half * ny + span * ty);
            clipped.add(Shape::convex_polygon(
                vec![pa, pb, mb, ma],
                Color32::from_rgba_unmultiplied(0x38, 0xd8, 0x64, 46),
                Stroke::NONE,
            ));
            draw_dashed_segment(&clipped, pa, pb, 5.0, 4.0, Stroke::new(1.5, color::GREEN));
            draw_dashed_segment(&clipped, ma, mb, 5.0, 4.0, Stroke::new(1.5, color::GREEN));
        }

        // Garis hyperplane pemisah
        let hp_a = to_s(cx - span * tx, cy - span * ty);
        let hp_b = to_s(cx + span * tx, cy + span * ty);
        let hp_col = if metrics.misclassified == 0 {
            color::GOLD
        } else {
            color::RED
        };
        clipped.line_segment([hp_a, hp_b], Stroke::new(2.5, hp_col));

        // 8 titik data (`+1` lingkaran cyan, `-1` belah ketupat merah)
        for (i, pt) in SVM_POINTS_8.iter().enumerate() {
            let center = to_s(pt.x, pt.y);
            let is_marked = state.marked_svs.iter().any(|id| id == pt.id);
            let is_wrong = metrics
                .signed_distances
                .get(i)
                .copied()
                .is_some_and(|d| d <= 0.0);

            if is_marked {
                draw_dashed_ring(&clipped, center, 11.5, color::GOLD);
            }
            if is_wrong {
                clipped.circle_stroke(center, 10.0, Stroke::new(1.5, color::RED));
            }

            if pt.cls > 0 {
                clipped.circle_filled(center, 6.0, color::CYAN);
                clipped.circle_stroke(center, 6.0, Stroke::new(1.5, color::CREAM));
            } else {
                let r = 7.2_f32;
                let diamond = vec![
                    Pos2::new(center.x, center.y - r),
                    Pos2::new(center.x + r, center.y),
                    Pos2::new(center.x, center.y + r),
                    Pos2::new(center.x - r, center.y),
                ];
                clipped.add(Shape::convex_polygon(
                    diamond,
                    color::RED,
                    Stroke::new(1.5, color::CREAM),
                ));
            }
        }
    }

    ui.add_space(4.0);
    ui.add(
        egui::Label::new(theme::mono_text(
            "● Kelas +1   ◆ Kelas -1   (ketuk titik untuk cincin SV emas)",
            11.0,
            color::MUTED,
        ))
        .wrap(),
    );

    ui.add_space(6.0);
    ui.add_enabled_ui(!locked, |ui| {
        show_slider_header(
            ui,
            "Sudut Hyperplane (θ)",
            &format!("{:.0}°", state.angle_deg),
            color::CYAN,
        );
        theme::pixel_slider(ui, &mut state.angle_deg, -15.0..=85.0, Some(3.0));
        ui.add_space(4.0);
        show_slider_header(
            ui,
            "Pergeseran (b)",
            &format!("{:.1}", state.shift),
            color::GOLD,
        );
        theme::pixel_slider(ui, &mut state.shift, -1.8..=1.8, Some(0.1));
    });
}

fn draw_dashed_ring(painter: &Painter, center: Pos2, radius: f32, col: Color32) {
    let segs = 12usize;
    let stroke = Stroke::new(1.8, col);
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
        let a1 = ((i as f32 + 0.55) / segs as f32) * std::f32::consts::TAU;
        let p0 = Pos2::new(center.x + radius * a0.cos(), center.y + radius * a0.sin());
        let p1 = Pos2::new(center.x + radius * a1.cos(), center.y + radius * a1.sin());
        painter.line_segment([p0, p1], stroke);
    }
}

// ----------------------------------------------------------------------------
// SANDBOX 5: BACKPROP FLOW (3-Node Computation Graph)
// ----------------------------------------------------------------------------

fn render_backprop_flow_canvas(ui: &mut Ui, state: &mut BackpropFlowState, locked: bool) {
    let m = labs_engine::compute_backprop_flow(state);
    let loss_ok = m.loss <= 0.25 && state.stage != BackpropStage::Idle;

    show_kpi_strip(
        ui,
        &[
            ("x", format_clean_f64(state.x), color::CYAN),
            ("w", format!("{:.2}", state.w), color::GOLD),
            ("b", format_clean_f64(state.b), color::MUTED),
            ("Target y", format_clean_f64(state.y_target), color::GREEN),
        ],
    );
    ui.add_space(6.0);

    let (rect, _) = allocate_canvas(ui, 174.0, Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let pad_x = 8.0_f32;
        let gap = 16.0_f32;
        let node_w = ((rect.width() - pad_x * 2.0 - gap * 2.0) / 3.0).max(52.0);
        let node_h = 62.0_f32;
        let node_top = rect.top() + 26.0;

        let n1 = Rect::from_min_size(Pos2::new(rect.left() + pad_x, node_top), Vec2::new(node_w, node_h));
        let n2 = Rect::from_min_size(Pos2::new(n1.right() + gap, node_top), Vec2::new(node_w, node_h));
        let n3 = Rect::from_min_size(Pos2::new(n2.right() + gap, node_top), Vec2::new(node_w, node_h));

        let fwd_on = state.stage != BackpropStage::Idle;
        let bwd_on = state.stage == BackpropStage::Backward;

        // Label aliran maju di atas
        p.text(
            Pos2::new(rect.center().x, rect.top() + 12.0),
            Align2::CENTER_CENTER,
            "Aliran Maju (Forward) →",
            FontId::new(10.5, FontFamily::Monospace),
            if fwd_on { color::CYAN } else { color::MUTED },
        );

        let draw_node = |r: Rect, formula: &str, value: String, border: Color32, val_col: Color32| {
            p.rect_filled(r, 0.0, color::PANEL_INNER);
            p.rect_stroke(r, 0.0, Stroke::new(2.0, border), StrokeKind::Inside);
            p.text(
                Pos2::new(r.center().x, r.top() + 18.0),
                Align2::CENTER_CENTER,
                formula,
                FontId::new(10.5, FontFamily::Monospace),
                color::MUTED,
            );
            p.text(
                Pos2::new(r.center().x, r.bottom() - 20.0),
                Align2::CENTER_CENTER,
                value,
                FontId::new(13.5, FontFamily::Monospace),
                val_col,
            );
        };

        let n1_val = if fwd_on {
            format!("{:.2}", m.u)
        } else {
            "?".to_string()
        };
        let n2_val = if fwd_on {
            format!("{:.2}", m.y_hat)
        } else {
            "?".to_string()
        };
        let n3_val = if fwd_on {
            format!("{:.2}", m.loss)
        } else {
            "?".to_string()
        };

        draw_node(
            n1,
            "u=x·w",
            n1_val,
            if fwd_on { color::CYAN } else { color::BORDER_LIGHT },
            color::CREAM,
        );
        draw_node(
            n2,
            "ŷ=u+b",
            n2_val,
            if fwd_on { color::CYAN } else { color::BORDER_LIGHT },
            color::CREAM,
        );
        draw_node(
            n3,
            "L=(ŷ-y)²",
            n3_val,
            if !fwd_on {
                color::BORDER_LIGHT
            } else if loss_ok {
                color::GREEN
            } else {
                color::RED
            },
            if !fwd_on {
                color::MUTED
            } else if loss_ok {
                color::GREEN
            } else {
                color::RED
            },
        );

        // Panah maju cyan antar simpul
        let fwd_col = if fwd_on { color::CYAN } else { color::BORDER_LIGHT };
        draw_arrow(
            p,
            Pos2::new(n1.right() + 2.0, n1.center().y),
            Pos2::new(n2.left() - 2.0, n2.center().y),
            Stroke::new(2.2, fwd_col),
            6.5,
            false,
        );
        draw_arrow(
            p,
            Pos2::new(n2.right() + 2.0, n2.center().y),
            Pos2::new(n3.left() - 2.0, n3.center().y),
            Stroke::new(2.2, fwd_col),
            6.5,
            false,
        );

        // Panah gradien mundur merah putus-putus di bawah simpul
        let bwd_y = node_top + node_h + 24.0;
        let bwd_col = if bwd_on { color::RED } else { Color32::from_rgba_unmultiplied(0xe8, 0x3b, 0x47, 70) };
        draw_arrow(
            p,
            Pos2::new(n3.center().x, bwd_y),
            Pos2::new(n2.center().x + 6.0, bwd_y),
            Stroke::new(2.0, bwd_col),
            6.5,
            true,
        );
        draw_arrow(
            p,
            Pos2::new(n2.center().x - 6.0, bwd_y),
            Pos2::new(n1.center().x, bwd_y),
            Stroke::new(2.0, bwd_col),
            6.5,
            true,
        );

        if bwd_on {
            p.text(
                Pos2::new((n2.center().x + n3.center().x) * 0.5, bwd_y + 13.0),
                Align2::CENTER_CENTER,
                format!("∂L/∂ŷ={:.2}", m.dl_dy_hat),
                FontId::new(10.0, FontFamily::Monospace),
                color::RED,
            );
            p.text(
                Pos2::new((n1.center().x + n2.center().x) * 0.5, bwd_y + 13.0),
                Align2::CENTER_CENTER,
                format!("∂L/∂w={:.2}", m.dl_dw),
                FontId::new(10.0, FontFamily::Monospace),
                color::RED,
            );
        } else {
            p.text(
                Pos2::new(rect.center().x, bwd_y + 13.0),
                Align2::CENTER_CENTER,
                "← Aliran Gradien Mundur (Backward)",
                FontId::new(10.0, FontFamily::Monospace),
                color::MUTED,
            );
        }

        let status = match state.stage {
            BackpropStage::Idle => "Tahap: Siap — jalankan 1. Forward dulu".to_string(),
            BackpropStage::Forward => format!(
                "Forward selesai: Loss = {:.2} (target ≤ 0.25)",
                m.loss
            ),
            BackpropStage::Backward => format!(
                "Gradien siap: ∂L/∂w = {:.2} → w ← {:.2}",
                m.dl_dw,
                labs_engine::round_fixed(state.w - 0.1 * m.dl_dw, 2)
            ),
        };
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 10.0),
            Align2::CENTER_CENTER,
            status,
            FontId::new(10.5, FontFamily::Monospace),
            if loss_ok { color::GREEN } else { color::GOLD },
        );
    }

    ui.add_space(8.0);
    ui.add_enabled_ui(!locked, |ui| {
        let (fwd_clicked, bwd_clicked) = two_equal_chips(
            ui,
            "1. Forward",
            state.stage == BackpropStage::Forward,
            "2. Backward",
            state.stage == BackpropStage::Backward,
        );
        if fwd_clicked {
            state.stage = BackpropStage::Forward;
        }
        if bwd_clicked {
            state.stage = BackpropStage::Backward;
        }
        ui.add_space(6.0);
        let can_update = state.stage == BackpropStage::Backward;
        ui.add_enabled_ui(can_update, |ui| {
            let bg = if can_update {
                color::GREEN_DARK
            } else {
                color::DUNGEON
            };
            let fg = if can_update {
                color::CREAM
            } else {
                color::MUTED
            };
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Play,
                "3. Update w (η = 0.1)",
                bg,
                fg,
            )
            .clicked()
            {
                let _ = labs_engine::step_backprop_update(state);
            }
        });
    });
}

// ----------------------------------------------------------------------------
// SANDBOX 6: ATTENTION WEB (10-Word Wrapped Chips + Bézier Attention Arcs)
// ----------------------------------------------------------------------------

fn render_attention_web_canvas(ui: &mut Ui, state: &mut AttentionWebState, locked: bool) {
    ui.add_enabled_ui(!locked, |ui| {
        let (h1, h2) = two_equal_chips(
            ui,
            "Kepala #1 (Subjek)",
            state.head == AttentionHead::Subject,
            "Kepala #2 (Konteks)",
            state.head == AttentionHead::Context,
        );
        if h1 {
            state.head = AttentionHead::Subject;
        }
        if h2 {
            state.head = AttentionHead::Context;
        }
        ui.add_space(6.0);
        let (scale_label, scale_bg, scale_fg) = if state.without_scale {
            ("Tanpa ÷√d_k (Saturasi Ekstrem!)", color::RED_DARK, color::CREAM)
        } else {
            ("Dengan ÷√d_k (Skala Stabil)", color::GREEN_DARK, color::CREAM)
        };
        if theme::pixel_button_full_width(ui, scale_label, scale_bg, scale_fg).clicked() {
            state.toggle_scale();
        }
    });

    let metrics = labs_engine::compute_attention_web(state);
    let n = state.tokens.len();
    let sel = state.selected_word_idx.min(n.saturating_sub(1));

    ui.add_space(6.0);
    // Kanvas busur Bézier kuadratik
    let (canvas_rect, _) = allocate_canvas(ui, 108.0, Sense::hover());
    if ui.is_rect_visible(canvas_rect) && n > 0 {
        let p = ui.painter();
        let clipped = p.with_clip_rect(ui.clip_rect().intersect(canvas_rect.shrink(2.0)));

        let sel_word = state.tokens.get(sel).map(String::as_str).unwrap_or("");
        let top_word = state
            .tokens
            .get(metrics.top_token_idx)
            .map(String::as_str)
            .unwrap_or("");
        let top_pct = labs_engine::js_round(metrics.top_weight * 100.0) as i64;
        let header = format!(
            "\"{sel_word}\" → \"{top_word}\" ({top_pct}%){}",
            if state.without_scale {
                " [Saturasi]"
            } else {
                ""
            }
        );
        clipped.text(
            Pos2::new(canvas_rect.center().x, canvas_rect.top() + 12.0),
            Align2::CENTER_CENTER,
            theme::sanitize_display_text(&header).into_owned(),
            FontId::new(11.0, FontFamily::Monospace),
            if state.without_scale {
                color::RED
            } else {
                color::GOLD
            },
        );

        let base_y = canvas_rect.bottom() - 22.0;
        let pad_x = 14.0_f32;
        let usable_w = (canvas_rect.width() - pad_x * 2.0).max(40.0);
        let x_of = |idx: usize| -> f32 {
            if n <= 1 {
                canvas_rect.center().x
            } else {
                canvas_rect.left() + pad_x + (idx as f32 / (n - 1) as f32) * usable_w
            }
        };

        let sel_pos = Pos2::new(x_of(sel), base_y);
        let max_arc_h = (base_y - (canvas_rect.top() + 24.0)).max(24.0);
        let f = motion::frame_ctx(ui.ctx());
        let now = current_motion_time(ui.ctx(), f);
        let mut primary_arc: Option<(Pos2, Pos2, Pos2)> = None;

        // Gambar busur perhatian dari kata terpilih ke setiap kata lain
        for i in 0..n {
            if i == sel {
                continue;
            }
            let w = metrics.weights.get(i).copied().unwrap_or(0.0) as f32;
            if w < 0.015 {
                continue;
            }
            let target_pos = Pos2::new(x_of(i), base_y);
            let dist_frac = (i.abs_diff(sel) as f32 / (n.saturating_sub(1).max(1) as f32)).clamp(0.15, 1.0);
            let arc_h = (16.0 + dist_frac * (max_arc_h - 16.0)).min(max_arc_h);
            let ctrl = Pos2::new((sel_pos.x + target_pos.x) * 0.5, base_y - arc_h);
            let is_top = i == metrics.top_token_idx;
            if is_top {
                primary_arc = Some((sel_pos, ctrl, target_pos));
            }
            let alpha = ((w * 2.4).clamp(0.22, 1.0) * 255.0) as u8;
            let base_col = if is_top {
                if state.without_scale {
                    color::RED
                } else {
                    color::GOLD
                }
            } else {
                color::CYAN
            };
            let arc_col = Color32::from_rgba_unmultiplied(
                base_col.r(),
                base_col.g(),
                base_col.b(),
                alpha,
            );
            let width = (1.0 + w * 6.5).clamp(1.0, 5.5);
            draw_quadratic_bezier(&clipped, sel_pos, ctrl, target_pos, 18, Stroke::new(width, arc_col));
        }

        // Pulsa cahaya piksel meluncur mulus di sepanjang busur perhatian utama (Query -> Target).
        if let Some((p0, ctrl, p2)) = primary_arc {
            if !f.quality.is_minimal() {
                motion::request_ambient_frame(ui.ctx());
                let eval_quad = |t: f32| -> Pos2 {
                    let k = t.clamp(0.0, 1.0);
                    let inv = 1.0 - k;
                    Pos2::new(
                        inv * inv * p0.x + 2.0 * inv * k * ctrl.x + k * k * p2.x,
                        inv * inv * p0.y + 2.0 * inv * k * ctrl.y + k * k * p2.y,
                    )
                };
                let t_head = ((now * 0.78) % 1.0) as f32;
                let glow_base = if state.without_scale {
                    color::RED
                } else {
                    color::GOLD
                };
                // Ekor komet piksel 3 titik
                for &(lag, sz, alpha) in &[(0.09_f32, 3.0_f32, 95_u8), (0.045, 4.0, 165_u8)] {
                    let tt = t_head - lag;
                    if tt > 0.0 {
                        let pt = eval_quad(tt);
                        clipped.rect_filled(
                            Rect::from_center_size(
                                Pos2::new(motion::pixel_snap(pt.x), motion::pixel_snap(pt.y)),
                                Vec2::splat(sz),
                            ),
                            0.0,
                            Color32::from_rgba_unmultiplied(
                                glow_base.r(),
                                glow_base.g(),
                                glow_base.b(),
                                alpha,
                            ),
                        );
                    }
                }
                // Kepala pulsa berpendar emas-krem tajam
                let head = eval_quad(t_head);
                let hx = motion::pixel_snap(head.x);
                let hy = motion::pixel_snap(head.y);
                clipped.rect_filled(
                    Rect::from_center_size(Pos2::new(hx, hy), Vec2::splat(9.0)),
                    0.0,
                    Color32::from_rgba_unmultiplied(
                        glow_base.r(),
                        glow_base.g(),
                        glow_base.b(),
                        88,
                    ),
                );
                clipped.rect_filled(
                    Rect::from_center_size(Pos2::new(hx, hy), Vec2::splat(5.0)),
                    0.0,
                    glow_base,
                );
                clipped.rect_filled(
                    Rect::from_center_size(Pos2::new(hx, hy), Vec2::splat(2.5)),
                    0.0,
                    color::CREAM,
                );
            }
        }

        // Titik anchor dan indeks kata sepanjang dasar kanvas
        for i in 0..n {
            let pos = Pos2::new(x_of(i), base_y);
            let w = metrics.weights.get(i).copied().unwrap_or(0.0) as f32;
            let dot_col = if i == sel {
                color::GOLD
            } else if i == metrics.top_token_idx {
                color::GREEN
            } else {
                color::CYAN
            };
            let r = if i == sel { 4.5 } else { 2.5 + w * 3.0 };
            clipped.circle_filled(pos, r, dot_col);
            clipped.text(
                Pos2::new(pos.x, canvas_rect.bottom() - 9.0),
                Align2::CENTER_CENTER,
                format!("{}", i + 1),
                FontId::new(9.5, FontFamily::Monospace),
                if i == sel { color::GOLD } else { color::MUTED },
            );
        }
    }

    ui.add_space(6.0);
    ui.add(
        egui::Label::new(theme::vt_text(
            "Ketuk kata pada kalimat untuk memindahkan sorotan Attention:",
            17.5,
            color::MUTED,
        ))
        .wrap(),
    );
    ui.add_space(4.0);

    // Chip kata terbungkus (10 kata Indonesia + persentase bobot & kilau)
    let avail_w = ui.available_width().max(160.0);
    let mut next_selected = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        for (idx, tok) in state.tokens.iter().enumerate() {
            let w = metrics.weights.get(idx).copied().unwrap_or(0.0);
            let pct = labs_engine::js_round(w * 100.0) as i64;
            let is_sel = idx == sel;
            let is_top = idx == metrics.top_token_idx && idx != sel;
            let label = format!("{tok} {pct}%");

            let font = FontId::new(12.5, FontFamily::Proportional);
            let text_w = ui
                .painter()
                .layout_no_wrap(
                    theme::sanitize_display_text(&label).into_owned(),
                    font.clone(),
                    color::CREAM,
                )
                .size()
                .x;
            let chip_w = (text_w + 16.0).clamp(54.0, avail_w);
            let chip_h = 44.0_f32;

            let (rect, resp) = ui.allocate_exact_size(
                Vec2::new(chip_w, chip_h),
                if locked { Sense::hover() } else { Sense::click() },
            );
            if !locked && resp.clicked() {
                next_selected = Some(idx);
            }
            if ui.is_rect_visible(rect) {
                let glow = (w as f32 * 2.2).clamp(0.0, 1.0);
                let fill = if is_sel {
                    color::GOLD_BOX_BG
                } else if state.without_scale && is_top {
                    color::RED_BOX_BG
                } else {
                    lerp_color(color::DUNGEON, color::CYAN_BOX_BG, glow)
                };
                let border = if is_sel || resp.hovered() {
                    color::GOLD
                } else if is_top {
                    if state.without_scale {
                        color::RED
                    } else {
                        color::GREEN
                    }
                } else if glow > 0.25 {
                    color::CYAN
                } else {
                    color::BORDER_LIGHT
                };
                let p = ui.painter();
                p.rect_filled(rect, 0.0, fill);
                p.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(if is_sel || is_top { 2.5 } else { 1.5 }, border),
                    StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(rect.center().x, rect.center().y - 7.0),
                    Align2::CENTER_CENTER,
                    theme::sanitize_display_text(tok).into_owned(),
                    FontId::new(12.5, FontFamily::Proportional),
                    if is_sel { color::GOLD } else { color::CREAM },
                );
                p.text(
                    Pos2::new(rect.center().x, rect.center().y + 9.0),
                    Align2::CENTER_CENTER,
                    format!("{pct}%"),
                    FontId::new(10.5, FontFamily::Monospace),
                    if is_top {
                        if state.without_scale {
                            color::RED
                        } else {
                            color::GREEN
                        }
                    } else if is_sel {
                        color::GOLD
                    } else {
                        color::CYAN
                    },
                );
            }
        }
    });

    if let Some(idx) = next_selected {
        state.selected_word_idx = idx;
    }
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| -> u8 { ((x as f32) * (1.0 - t) + (y as f32) * t).round() as u8 };
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

// ----------------------------------------------------------------------------
// SANDBOX 7: CAUSAL MASK (`N×N` Tappable `Q\K` Grid)
// ----------------------------------------------------------------------------

fn render_causal_mask_canvas(ui: &mut Ui, state: &mut CausalMaskState, locked: bool) {
    let metrics = labs_engine::compute_causal_mask(state);
    let n = state.tokens.len();

    let status_text = if metrics.is_valid {
        "Topeng Kausal sempurna! (0 bocor, 0 salah tutup)".to_string()
    } else {
        format!(
            "Bocor masa depan: {}   |   Salah tutup lalu: {}",
            metrics.missing_upper, metrics.bad_lower
        )
    };
    show_kpi_strip(
        ui,
        &[(
            "Status Topeng",
            status_text,
            if metrics.is_valid {
                color::GREEN
            } else {
                color::RED
            },
        )],
    );
    ui.add_space(6.0);

    if n == 0 {
        return;
    }

    let avail_w = ui.available_width().max(180.0);
    let gap = 4.0_f32;
    let hdr_w = (avail_w * 0.19).clamp(42.0, 60.0);
    let grid_w = (avail_w - hdr_w - gap * (n as f32)).max(120.0);
    let cell_w = (grid_w / n as f32).max(40.0);
    let cell_h = 46.0_f32;

    // Baris header kolom `Q\K`
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        let (corner, _) = ui.allocate_exact_size(Vec2::new(hdr_w, 24.0), Sense::hover());
        if ui.is_rect_visible(corner) {
            ui.painter().text(
                corner.center(),
                Align2::CENTER_CENTER,
                "Q\\K",
                FontId::new(11.0, FontFamily::Monospace),
                color::GOLD,
            );
        }
        for tok in &state.tokens {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(cell_w, 24.0), Sense::hover());
            if ui.is_rect_visible(rect) {
                ui.painter()
                    .with_clip_rect(ui.clip_rect().intersect(rect))
                    .text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        theme::sanitize_display_text(tok).into_owned(),
                        FontId::new(11.5, FontFamily::Monospace),
                        color::CYAN,
                    );
            }
        }
    });
    ui.add_space(gap);

    let f = motion::frame_ctx(ui.ctx());
    let now = current_motion_time(ui.ctx(), f);
    let mut has_visible_leak = false;

    let mut toggled: Option<(usize, usize)> = None;
    for r in 0..n {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let row_tok = state.tokens.get(r).map(String::as_str).unwrap_or("");
            let (hdr_rect, _) = ui.allocate_exact_size(Vec2::new(hdr_w, cell_h), Sense::hover());
            if ui.is_rect_visible(hdr_rect) {
                ui.painter()
                    .with_clip_rect(ui.clip_rect().intersect(hdr_rect))
                    .text(
                        hdr_rect.center(),
                        Align2::CENTER_CENTER,
                        theme::sanitize_display_text(row_tok).into_owned(),
                        FontId::new(11.5, FontFamily::Monospace),
                        color::GOLD,
                    );
            }

            for c in 0..n {
                let masked = state.is_masked(r, c);
                let is_upper = c > r;
                let is_leak = !masked && is_upper;
                let (bg, border, fg, label) = match (masked, is_upper) {
                    (true, true) => (color::PURPLE_BOX_BG, color::GREEN, color::GREEN, "−∞→0"),
                    (true, false) => (color::RED_BOX_BG, color::RED, color::RED, "−∞!"),
                    (false, true) => (color::RED_BOX_BG, color::RED, color::RED, "BOCOR!"),
                    (false, false) => (color::GREEN_BOX_BG, color::CYAN, color::CYAN, "OK"),
                };
                let (cell_rect, resp) = ui.allocate_exact_size(
                    Vec2::new(cell_w, cell_h),
                    if locked { Sense::hover() } else { Sense::click() },
                );
                if !locked && resp.clicked() {
                    toggled = Some((r, c));
                }
                if ui.is_rect_visible(cell_rect) {
                    let p = ui.painter();
                    p.rect_filled(cell_rect, 0.0, bg);
                    let mut final_border = border;
                    if is_leak && !f.quality.is_minimal() {
                        has_visible_leak = true;
                        let phase = (r * n + c) as f32 * 0.65;
                        let pulse = ((now as f32) * 4.8 + phase).sin() * 0.5 + 0.5;
                        let wash_a = (18.0 + pulse * 46.0).round().clamp(0.0, 255.0) as u8;
                        p.rect_filled(
                            cell_rect.shrink(2.0),
                            0.0,
                            Color32::from_rgba_unmultiplied(0xe8, 0x3b, 0x47, wash_a),
                        );
                        let accent_a = (120.0 + pulse * 135.0).round().clamp(0.0, 255.0) as u8;
                        final_border = Color32::from_rgba_unmultiplied(0xff, 0x52, 0x5f, accent_a);
                        // Garis aksen kilat merah di tepi atas sel "BOCOR!"
                        let inner = cell_rect.shrink(2.0);
                        if inner.width() >= 6.0 && inner.height() >= 6.0 {
                            p.rect_filled(
                                Rect::from_min_max(
                                    inner.left_top(),
                                    Pos2::new(inner.right(), (inner.top() + 2.0).min(inner.bottom())),
                                ),
                                0.0,
                                final_border,
                            );
                        }
                    }
                    p.rect_stroke(
                        cell_rect,
                        0.0,
                        Stroke::new(
                            if resp.hovered() && !locked { 2.5 } else { 2.0 },
                            if resp.hovered() && !locked {
                                color::GOLD
                            } else {
                                final_border
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    p.with_clip_rect(ui.clip_rect().intersect(cell_rect.shrink(2.0)))
                        .text(
                            cell_rect.center(),
                            Align2::CENTER_CENTER,
                            label,
                            FontId::new(11.0, FontFamily::Monospace),
                            fg,
                        );
                }
            }
        });
        ui.add_space(gap);
    }

    if has_visible_leak && !f.quality.is_minimal() {
        motion::request_ambient_frame(ui.ctx());
    }

    if let Some((r, c)) = toggled {
        state.toggle_cell(r, c);
    }

    ui.add(
        egui::Label::new(theme::vt_text(
            "Ketuk sel segitiga kanan-atas (kolom > baris) untuk menutup token masa depan menjadi −∞→0.",
            17.0,
            color::MUTED,
        ))
        .wrap(),
    );
}

// ============================================================================
// ENGINE 2: SPOT THE BUG
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn show_spot_the_bug_graded(
    ui: &mut Ui,
    id: &str,
    prompt: &str,
    code_lines: &[String],
    bug_line_index: usize,
    fixed_line: &str,
    language: Option<&str>,
    hint: Option<&str>,
    why: &str,
    is_boss: bool,
    wrong_lines: &mut Vec<usize>,
    wrong_tries: &mut u32,
    solved: &mut bool,
    revealed: &mut bool,
    feedback: &mut Option<String>,
) -> EngineOutcome {
    let locked = *solved || *revealed;
    let mut outcome = EngineOutcome::Pending;

    if !prompt.trim().is_empty() {
        ui.add(egui::Label::new(theme::vt_text(prompt, 20.0, color::CREAM)).wrap());
        ui.add_space(6.0);
    }

    ui.horizontal_wrapped(|ui| {
        sprites::icon_pixel_label(ui, UiIcon::Bug, "KETUK 1 BARIS BUG", 9.5, color::GOLD);
        if let Some(lang) = language.map(str::trim).filter(|s| !s.is_empty()) {
            ui.label(theme::mono_text(
                &format!("[{}]", lang.to_uppercase()),
                11.0,
                color::CYAN,
            ));
        }
    });
    ui.add_space(4.0);

    let mut clicked_line: Option<(usize, Pos2)> = None;

    egui::Frame::new()
        .fill(color::ABYSS)
        .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(6))
        .show(ui, |ui| {
            let full_w = ui.available_width().max(160.0);
            ui.set_min_width(full_w);

            let code_font_size = 12.5_f32;
            let sample_w = ui
                .painter()
                .layout_no_wrap(
                    "0000000000".to_owned(),
                    FontId::new(code_font_size, FontFamily::Monospace),
                    color::CREAM,
                )
                .size()
                .x;
            let char_w = (sample_w / 10.0).max(6.8);
            // Ruang untuk nomor baris (24dp) + ikon status (18dp) + padding (18dp)
            let code_avail_w = (full_w - 60.0).max(110.0);
            let max_chars = ((code_avail_w / char_w).floor() as usize).clamp(22, 44);

            for (idx, line) in code_lines.iter().enumerate() {
                let line_num = idx + 1;
                let is_bug = idx == bug_line_index;
                let is_wrong = wrong_lines.contains(&idx);
                let show_bug_hit = locked && is_bug;

                let wrapped = if line.is_empty() {
                    vec![" ".to_string()]
                } else {
                    wrap_code_line(line, max_chars)
                };

                let row_bg = if show_bug_hit || is_wrong {
                    color::RED_BOX_BG
                } else {
                    color::DUNGEON
                };
                let row_border = if show_bug_hit || is_wrong {
                    color::RED
                } else {
                    color::PANEL_LIGHT
                };

                let frame_resp = egui::Frame::new()
                    .fill(row_bg)
                    .stroke(Stroke::new(1.5, row_border))
                    .inner_margin(egui::Margin::symmetric(6, 7))
                    .show(ui, |ui| {
                        let inner_w = (full_w - 16.0).max(130.0);
                        ui.set_min_width(inner_w);
                        ui.set_min_height(30.0);
                        ui.spacing_mut().item_spacing.y = 2.0;

                        let trimmed = line.trim_start();
                        let base_col = if show_bug_hit {
                            color::RED
                        } else if is_wrong || trimmed.starts_with('#') {
                            color::MUTED
                        } else {
                            color::CYAN
                        };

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
                                    11.5,
                                    if show_bug_hit || is_wrong {
                                        color::RED
                                    } else {
                                        color::BORDER_LIGHT
                                    },
                                ));
                                if sub_idx == 0 && is_wrong && !show_bug_hit {
                                    sprites::paint_ui_icon(ui, UiIcon::Bug, 13.0, color::RED);
                                } else if sub_idx == 0 && show_bug_hit {
                                    sprites::paint_ui_icon(ui, UiIcon::Cross, 13.0, color::RED);
                                }
                                let display = if sub_idx == 0 {
                                    seg.clone()
                                } else {
                                    format!("↪ {seg}")
                                };
                                let mut rt = theme::mono_text(&display, code_font_size, base_col);
                                if show_bug_hit {
                                    rt = rt.strikethrough();
                                }
                                ui.add(egui::Label::new(rt).wrap());
                            });
                        }

                        if is_wrong && !show_bug_hit {
                            ui.label(theme::mono_text("Bukan baris ini", 10.5, color::RED));
                        }
                    });

                let row_rect = frame_resp.response.rect;
                if !locked {
                    let click_resp = ui.interact(
                        row_rect,
                        ui.make_persistent_id((id, "spot_bug_line", idx)),
                        Sense::click(),
                    );
                    if click_resp.hovered() && ui.is_rect_visible(row_rect) {
                        ui.painter().rect_stroke(
                            row_rect,
                            0.0,
                            Stroke::new(2.0, color::GOLD),
                            StrokeKind::Inside,
                        );
                    }
                    if click_resp.clicked() {
                        clicked_line = Some((idx, row_rect.center()));
                    }
                }

                // Tampilkan baris perbaikan hijau tepat di bawah baris bug saat selesai/dibuka
                if show_bug_hit {
                    ui.add_space(3.0);
                    let fix_wrapped = wrap_code_line(fixed_line, max_chars);
                    egui::Frame::new()
                        .fill(color::GREEN_BOX_BG)
                        .stroke(Stroke::new(2.0, color::GREEN))
                        .inner_margin(egui::Margin::symmetric(6, 6))
                        .show(ui, |ui| {
                            let inner_w = (full_w - 16.0).max(130.0);
                            ui.set_min_width(inner_w);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            for (sub_idx, seg) in fix_wrapped.iter().enumerate() {
                                ui.horizontal_top(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    if sub_idx == 0 {
                                        sprites::paint_ui_icon(ui, UiIcon::Check, 13.0, color::GREEN);
                                    } else {
                                        ui.add_space(13.0);
                                    }
                                    let display = if sub_idx == 0 {
                                        seg.clone()
                                    } else {
                                        format!("↪ {seg}")
                                    };
                                    ui.add(
                                        egui::Label::new(theme::mono_text(
                                            &display,
                                            code_font_size,
                                            color::GREEN,
                                        ))
                                        .wrap(),
                                    );
                                });
                            }
                        });
                }
                ui.add_space(4.0);
            }
        });

    if let Some((idx, origin)) = clicked_line {
        if labs_engine::evaluate_spot_the_bug(idx, bug_line_index) {
            *solved = true;
            *feedback = Some(format!(
                "Tepat! Bug ditemukan pada baris {} dan berhasil diperbaiki.",
                idx + 1
            ));
            motion::queue_burst(ui.ctx(), BurstKind::CorrectSpark, Some(origin));
            motion::queue_popup(ui.ctx(), "BUG DIPERBAIKI!", color::GREEN, Some(origin));
            outcome = EngineOutcome::Passed;
        } else {
            if !wrong_lines.contains(&idx) {
                wrong_lines.push(idx);
            }
            *wrong_tries += 1;
            *feedback = Some(format!(
                "Baris {} bukan biang bug-nya. Periksa logika tiap baris dengan teliti!",
                idx + 1
            ));
            motion::queue_shake(ui.ctx(), 4.0, 0.20, Some(EdgeFlashKind::HitRed));
            outcome = EngineOutcome::FailedAttempt;
        }
    }

    if !*solved && !*revealed {
        if let Some(fb) = feedback.as_deref() {
            show_fail_feedback_box(ui, fb);
        }
        if *wrong_tries >= 1 {
            show_hint_box(ui, hint);
        }
        if !is_boss && *wrong_tries >= 2 {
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
                *revealed = true;
                *feedback = Some(format!(
                    "Baris bermasalah adalah baris {}.",
                    bug_line_index + 1
                ));
                outcome = EngineOutcome::Revealed;
            }
        }
    } else {
        show_completed_box(ui, *solved, feedback.as_deref(), why);
    }

    outcome
}

// ============================================================================
// ENGINE 3: PIPELINE BUILDER
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn show_pipeline_builder_graded(
    ui: &mut Ui,
    _id: &str,
    prompt: &str,
    blocks: &[String],
    correct_order: &[usize],
    diagnostics: &std::collections::BTreeMap<String, String>,
    hint: Option<&str>,
    why: &str,
    is_boss: bool,
    pool_order: &[usize],
    selected_order: &mut Vec<usize>,
    wrong_positions: &mut Vec<usize>,
    wrong_tries: &mut u32,
    solved: &mut bool,
    revealed: &mut bool,
    feedback: &mut Option<String>,
) -> EngineOutcome {
    let locked = *solved || *revealed;
    let mut outcome = EngineOutcome::Pending;

    if !prompt.trim().is_empty() {
        ui.add(egui::Label::new(theme::vt_text(prompt, 20.0, color::CREAM)).wrap());
        ui.add_space(6.0);
    }

    // Peringatan Data Leakage / Urutan Terbalik secara langsung saat merakit
    if !locked {
        if let Some(live_warn) = labs_engine::detect_pipeline_live_warning(blocks, selected_order) {
            let f = motion::frame_ctx(ui.ctx());
            let now = current_motion_time(ui.ctx(), f);
            let banner_resp = ui.scope(|ui| {
                theme::pixel_box(ui, PixelBox::Red, |ui| {
                    sprites::icon_label_with_colors(
                        ui,
                        UiIcon::Fire,
                        color::RED,
                        strip_warning_prefix(&live_warn),
                        18.0,
                        color::CREAM,
                    );
                });
            });
            if !f.quality.is_minimal() && ui.is_rect_visible(banner_resp.response.rect) {
                motion::request_ambient_frame(ui.ctx());
                let pulse = ((now as f32) * 5.6).sin() * 0.5 + 0.5;
                let outer = banner_resp.response.rect;
                let box_rect = Rect::from_min_max(
                    outer.min,
                    Pos2::new(
                        (outer.max.x - 3.0).max(outer.min.x),
                        (outer.max.y - 4.0).max(outer.min.y),
                    ),
                );
                let painter = ui.painter();
                let outer_a = (115.0 + pulse * 140.0).round().clamp(0.0, 255.0) as u8;
                painter.rect_stroke(
                    box_rect,
                    0.0,
                    Stroke::new(3.0, Color32::from_rgba_unmultiplied(0xff, 0x4c, 0x5b, outer_a)),
                    StrokeKind::Inside,
                );
                let inner_alert = box_rect.shrink(3.0);
                if inner_alert.width() >= 8.0 && inner_alert.height() >= 8.0 {
                    let inner_a = (48.0 + pulse * 112.0).round().clamp(0.0, 255.0) as u8;
                    painter.rect_stroke(
                        inner_alert,
                        0.0,
                        Stroke::new(
                            2.0,
                            Color32::from_rgba_unmultiplied(0xff, 0x9e, 0xa6, inner_a),
                        ),
                        StrokeKind::Inside,
                    );
                }
            }
            ui.add_space(6.0);
        }
    }

    // 1. Lintasan Pipa Terakit
    ui.label(theme::pixel_text(
        &format!("PIPA TERAKIT ({}/{})", selected_order.len(), blocks.len()),
        9.5,
        color::CYAN,
    ));
    ui.add_space(4.0);

    let mut swap_up: Option<usize> = None;
    let mut swap_down: Option<usize> = None;
    let mut remove_pos: Option<usize> = None;
    let avail_w = ui.available_width().max(160.0);

    if selected_order.is_empty() {
        egui::Frame::new()
            .fill(color::ABYSS)
            .stroke(Stroke::new(2.0, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width((avail_w - 22.0).max(130.0));
                ui.add(
                    egui::Label::new(theme::vt_text(
                        "Belum ada langkah. Ketuk blok di bawah untuk menyusun urutan pipa.",
                        18.0,
                        color::MUTED,
                    ))
                    .wrap(),
                );
            });
    } else {
        for (pos, &block_idx) in selected_order.iter().enumerate() {
            let block_text = blocks.get(block_idx).map(String::as_str).unwrap_or("");
            let is_wrong = wrong_positions.contains(&pos);
            let (bg, border, num_col) = if locked {
                (color::GREEN_BOX_BG, color::GREEN, color::GREEN)
            } else if is_wrong {
                (color::RED_BOX_BG, color::RED, color::RED)
            } else {
                (color::PANEL_INNER, color::CYAN, color::GOLD)
            };

            egui::Frame::new()
                .fill(bg)
                .stroke(Stroke::new(2.0, border))
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_min_width((avail_w - 20.0).max(130.0));
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.label(theme::pixel_text(&format!("#{}", pos + 1), 10.0, num_col));
                        ui.add(
                            egui::Label::new(theme::vt_text(block_text, 18.5, color::CREAM)).wrap(),
                        );
                    });

                    if !locked {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let btn_w = 56.0_f32;
                            let btn_h = 40.0_f32;
                            ui.add_enabled_ui(pos > 0, |ui| {
                                if sized_toggle_button(
                                    ui,
                                    "↑",
                                    false,
                                    color::CYAN,
                                    color::ABYSS,
                                    btn_w,
                                    btn_h,
                                )
                                .clicked()
                                {
                                    swap_up = Some(pos);
                                }
                            });
                            ui.add_enabled_ui(pos + 1 < selected_order.len(), |ui| {
                                if sized_toggle_button(
                                    ui,
                                    "↓",
                                    false,
                                    color::CYAN,
                                    color::ABYSS,
                                    btn_w,
                                    btn_h,
                                )
                                .clicked()
                                {
                                    swap_down = Some(pos);
                                }
                            });
                            if sized_toggle_button(
                                ui,
                                "✕",
                                true,
                                color::RED_DARK,
                                color::CREAM,
                                btn_w,
                                btn_h,
                            )
                            .clicked()
                            {
                                remove_pos = Some(pos);
                            }
                        });
                    }
                });
            ui.add_space(4.0);
        }
    }

    if let Some(pos) = swap_up {
        if pos > 0 && pos < selected_order.len() {
            selected_order.swap(pos, pos - 1);
            wrong_positions.clear();
            *feedback = None;
        }
    } else if let Some(pos) = swap_down {
        if pos + 1 < selected_order.len() {
            selected_order.swap(pos, pos + 1);
            wrong_positions.clear();
            *feedback = None;
        }
    } else if let Some(pos) = remove_pos {
        if pos < selected_order.len() {
            selected_order.remove(pos);
            wrong_positions.clear();
            *feedback = None;
        }
    }

    // 2. Kolam Blok Tersisa (teracak deterministik)
    if !locked {
        let remaining: Vec<usize> = pool_order
            .iter()
            .copied()
            .filter(|idx| !selected_order.contains(idx))
            .collect();
        if !remaining.is_empty() {
            ui.add_space(6.0);
            ui.label(theme::pixel_text("BLOK TERSEDIA (KETUK)", 9.5, color::GOLD));
            ui.add_space(4.0);
            for block_idx in remaining {
                if let Some(text) = blocks.get(block_idx) {
                    if theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Plus,
                        text,
                        color::DUNGEON,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        selected_order.push(block_idx);
                        wrong_positions.clear();
                        *feedback = None;
                    }
                    ui.add_space(4.0);
                }
            }
        }

        // 3. Tombol Aksi: Reset Pipa & Uji Pipa!
        ui.add_space(6.0);
        let gap = 6.0_f32;
        let half_w = ((avail_w - gap) * 0.5).max(74.0);
        let can_reset = !selected_order.is_empty();
        let can_submit = selected_order.len() == blocks.len() && !blocks.is_empty();

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.add_enabled_ui(can_reset, |ui| {
                if sized_toggle_button(
                    ui,
                    "Reset Pipa",
                    false,
                    color::DUNGEON,
                    color::CREAM,
                    half_w,
                    theme::TOUCH_MIN,
                )
                .clicked()
                {
                    selected_order.clear();
                    wrong_positions.clear();
                    *feedback = None;
                }
            });
            ui.add_enabled_ui(can_submit, |ui| {
                if sized_toggle_button(
                    ui,
                    "Uji Pipa!",
                    can_submit,
                    color::GREEN_DARK,
                    color::CREAM,
                    half_w,
                    theme::TOUCH_MIN,
                )
                .clicked()
                {
                    let eval = labs_engine::evaluate_pipeline_builder(
                        blocks,
                        selected_order,
                        correct_order,
                        diagnostics,
                    );
                    if eval.is_correct {
                        *solved = true;
                        wrong_positions.clear();
                        *feedback =
                            Some("Urutan pipa tepat, bersih, dan bebas kebocoran data!".to_string());
                        outcome = EngineOutcome::Passed;
                    } else {
                        *wrong_tries += 1;
                        *wrong_positions = eval.wrong_positions;
                        *feedback = Some(eval.diagnostic_message.unwrap_or_else(|| {
                            "Urutan pipa belum tepat. Periksa langkah yang disorot merah!"
                                .to_string()
                        }));
                        outcome = EngineOutcome::FailedAttempt;
                    }
                }
            });
        });

        if !*solved {
            if let Some(fb) = feedback.as_deref() {
                show_fail_feedback_box(ui, fb);
            }
            if *wrong_tries >= 1 {
                show_hint_box(ui, hint);
            }
            if !is_boss && *wrong_tries >= 2 {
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
                    *selected_order = correct_order.to_vec();
                    wrong_positions.clear();
                    *revealed = true;
                    *feedback = Some("Urutan pipa optimal telah disusun di atas.".to_string());
                    outcome = EngineOutcome::Revealed;
                }
            }
        }
    } else {
        show_completed_box(ui, *solved, feedback.as_deref(), why);
    }

    outcome
}

// ============================================================================
// ENGINE 4: SCENARIO BRANCH (CRISIS MANAGEMENT)
// ============================================================================

fn to_scenario_turn_specs(turns: &[ScenarioBranchTurn]) -> Vec<ScenarioTurnSpec> {
    turns
        .iter()
        .map(|t| ScenarioTurnSpec {
            situation: t.situation.clone(),
            options: t
                .options
                .iter()
                .map(|o| ScenarioOptionSpec {
                    label: o.label.clone(),
                    credibility_delta: o.credibility_delta,
                    time_delta: o.time_delta,
                    feedback: o.feedback.clone(),
                    is_optimal: o.is_optimal.unwrap_or(false),
                })
                .collect(),
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn show_scenario_branch_graded(
    ui: &mut Ui,
    id: &str,
    prompt: &str,
    initial_credibility: i32,
    initial_time: i32,
    turns: &[ScenarioBranchTurn],
    hint: Option<&str>,
    why: &str,
    is_boss: bool,
    turn_index: &mut usize,
    chosen_options: &mut Vec<usize>,
    turn_feedback: &mut Option<(String, i32, i32)>,
    wrong_tries: &mut u32,
    solved: &mut bool,
    revealed: &mut bool,
    finished_failed: &mut bool,
    feedback: &mut Option<String>,
) -> EngineOutcome {
    let mut outcome = EngineOutcome::Pending;

    if !prompt.trim().is_empty() {
        ui.add(egui::Label::new(theme::vt_text(prompt, 20.0, color::CREAM)).wrap());
        ui.add_space(6.0);
    }

    let turn_specs = to_scenario_turn_specs(turns);
    let eval = labs_engine::evaluate_scenario_branch(
        initial_credibility,
        initial_time,
        &turn_specs,
        chosen_options,
    );

    // Pengukur langsung Kredibilitas & Waktu Tersisa (meluncur halus per pilihan)
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        let cred_frac = (eval.credibility as f32 / 100.0).clamp(0.0, 1.0);
        let cred_col = if eval.credibility >= 70 {
            color::GREEN
        } else if eval.credibility >= 50 {
            color::CYAN
        } else {
            color::RED
        };
        ui.label(theme::mono_text(
            "Kredibilitas (target ≥ 50)",
            11.5,
            color::MUTED,
        ));
        theme::colored_bar_with_id(
            ui,
            ("scenario_cred", id),
            cred_frac,
            cred_col,
            &format!("{}/100", eval.credibility),
        );

        ui.add_space(6.0);
        let time_denom = initial_time.max(1) as f32;
        let time_frac = (eval.time_remaining as f32 / time_denom).clamp(0.0, 1.0);
        ui.label(theme::mono_text(
            "Waktu Tersisa (target > 0)",
            11.5,
            color::MUTED,
        ));
        theme::colored_bar_with_id(
            ui,
            ("scenario_time", id),
            time_frac,
            color::GOLD,
            &format!("{} unit", eval.time_remaining),
        );
    });
    ui.add_space(6.0);

    if turns.is_empty() {
        return EngineOutcome::Pending;
    }

    if *solved || *revealed {
        show_completed_box(ui, *solved, feedback.as_deref(), why);
        ui.add_space(6.0);
        theme::pixel_box(ui, PixelBox::Cyan, |ui| {
            ui.label(theme::pixel_text("REKAP KEPUTUSAN", 9.5, color::CYAN));
            ui.add_space(4.0);
            for (i, turn) in turns.iter().enumerate() {
                if let Some(&opt_idx) = chosen_options.get(i) {
                    if let Some(opt) = turn.options.get(opt_idx) {
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("Babak {}: {}", i + 1, opt.label),
                                18.0,
                                color::CREAM,
                            ))
                            .wrap(),
                        );
                        ui.add_space(2.0);
                    }
                }
            }
        });
        return EngineOutcome::Pending;
    }

    if *finished_failed {
        if let Some(fb) = feedback.as_deref() {
            show_fail_feedback_box(ui, fb);
        }
        if *wrong_tries >= 1 {
            show_hint_box(ui, hint);
        }
        ui.add_space(6.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Refresh,
            "Ulangi Skenario",
            color::CYAN,
            color::ABYSS,
        )
        .clicked()
        {
            *turn_index = 0;
            chosen_options.clear();
            *turn_feedback = None;
            *finished_failed = false;
            *feedback = None;
        }
        if !is_boss && *wrong_tries >= 2 {
            ui.add_space(6.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Eye,
                "Lihat Jawaban Optimal",
                color::GOLD_DARK,
                color::CREAM,
            )
            .clicked()
            {
                *chosen_options = labs_engine::optimal_scenario_choices(&turn_specs);
                *turn_index = turns.len().saturating_sub(1);
                *turn_feedback = None;
                *finished_failed = false;
                *revealed = true;
                *feedback = Some(
                    "Jalur keputusan paling aman & optimal telah diterapkan.".to_string(),
                );
                outcome = EngineOutcome::Revealed;
            }
        }
        return outcome;
    }

    // Babak aktif saat ini
    let cur_idx = (*turn_index).min(turns.len().saturating_sub(1));
    if let Some(turn) = turns.get(cur_idx) {
        theme::pixel_box(ui, PixelBox::Cyan, |ui| {
            ui.label(theme::pixel_text(
                &format!("BABAK {}/{}", cur_idx + 1, turns.len()),
                10.0,
                color::GOLD,
            ));
            ui.add_space(4.0);
            ui.add(egui::Label::new(theme::vt_text(&turn.situation, 19.0, color::CREAM)).wrap());
        });
        ui.add_space(6.0);

        if let Some((fb_text, cred_delta, time_delta)) = turn_feedback.clone() {
            let box_var = if cred_delta >= 0 {
                PixelBox::Green
            } else {
                PixelBox::Red
            };
            theme::pixel_box(ui, box_var, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let c_col = if cred_delta > 0 {
                        color::GREEN
                    } else if cred_delta < 0 {
                        color::RED
                    } else {
                        color::MUTED
                    };
                    let t_col = if time_delta >= 0 {
                        color::GREEN
                    } else {
                        color::GOLD
                    };
                    ui.label(theme::mono_text(
                        &format!("[{cred_delta:+} Kred]"),
                        12.5,
                        c_col,
                    ));
                    ui.label(theme::mono_text(
                        &format!("[{time_delta:+} Waktu]"),
                        12.5,
                        t_col,
                    ));
                });
                ui.add_space(4.0);
                ui.add(egui::Label::new(theme::vt_text(&fb_text, 18.5, color::CREAM)).wrap());
            });
            ui.add_space(6.0);

            let is_last = cur_idx + 1 >= turns.len();
            let cta = if is_last {
                "Lihat Hasil Krisis ->"
            } else {
                "Lanjut Babak ->"
            };
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Play,
                cta,
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                *turn_feedback = None;
                if !is_last {
                    *turn_index = cur_idx + 1;
                } else {
                    let final_eval = labs_engine::evaluate_scenario_branch(
                        initial_credibility,
                        initial_time,
                        &turn_specs,
                        chosen_options,
                    );
                    if final_eval.passed {
                        *solved = true;
                        *feedback = Some(format!(
                            "Krisis berhasil diatasi! Kredibilitas {}/100, waktu tersisa {} ({}/{} keputusan optimal).",
                            final_eval.credibility,
                            final_eval.time_remaining,
                            final_eval.optimal_count,
                            turns.len()
                        ));
                        outcome = EngineOutcome::Passed;
                    } else {
                        *finished_failed = true;
                        *wrong_tries += 1;
                        *feedback = Some(if final_eval.time_remaining <= 0 {
                            format!(
                                "Waktu habis (sisa 0)! Kredibilitas akhir {}/100. Ulangi skenario dengan strategi lebih efisien.",
                                final_eval.credibility
                            )
                        } else {
                            format!(
                                "Kredibilitas turun ke {}/100 (target ≥ 50). Ulangi skenario dan pilih keputusan lebih aman!",
                                final_eval.credibility
                            )
                        });
                        outcome = EngineOutcome::FailedAttempt;
                    }
                }
            }
        } else {
            for (opt_idx, opt) in turn.options.iter().enumerate() {
                let letter = (b'A' + (opt_idx.min(25) as u8)) as char;
                let label = format!("{letter}. {}", opt.label);
                let opt_resp =
                    theme::pixel_button_full_width(ui, &label, color::DUNGEON, color::CREAM);
                if opt_resp.clicked() {
                    chosen_options.push(opt_idx);
                    *turn_feedback = Some((
                        opt.feedback.clone(),
                        opt.credibility_delta,
                        opt.time_delta,
                    ));
                    let origin = Some(opt_resp.rect.center());
                    if opt.credibility_delta > 0 {
                        motion::queue_burst(ui.ctx(), BurstKind::GoldCoins, origin);
                        motion::queue_popup(
                            ui.ctx(),
                            format!("+{} KRED!", opt.credibility_delta),
                            color::GREEN,
                            origin,
                        );
                    } else if opt.credibility_delta < 0 {
                        motion::queue_shake(ui.ctx(), 4.0, 0.22, Some(EdgeFlashKind::HitRed));
                    }
                }
                ui.add_space(4.0);
            }
        }
    }

    if *wrong_tries >= 1 && !*solved && !*revealed {
        show_hint_box(ui, hint);
    }

    outcome
}

// ============================================================================
// HEADLESS UNIT TESTS (360×780 & 320×780 ZERO-OVERFLOW + FULL CORPUS)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn run_headless_width(width: f32, mut draw: impl FnMut(&mut Ui)) -> f32 {
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 780.0))),
            ..Default::default()
        };
        let mut max_right = 0.0_f32;
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("test_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        theme::pixel_box(ui, PixelBox::Normal, |ui| {
                            draw(ui);
                        });
                        max_right = ui.min_rect().right();
                    });
            });
        });
        out.textures_delta.clear();
        max_right
    }

    #[test]
    fn from_activity_returns_none_for_non_handled_variants() {
        let choice = LessonPracticeActivity::Choice {
            id: "c1".into(),
            question: "Q?".into(),
            options: vec!["A".into(), "B".into()],
            correct_index: 0,
            hint: None,
            why: "W".into(),
        };
        assert!(InteractiveEngineUi::from_activity(&choice).is_none());

        let slider = LessonPracticeActivity::SliderChallenge {
            id: "s1".into(),
            prompt: "P".into(),
            question: None,
            lab_id: "neuron".into(),
            params: serde_json::Map::new(),
            target_label: "T".into(),
            hint: None,
            why: "W".into(),
        };
        assert!(InteractiveEngineUi::from_activity(&slider).is_none());
        assert!(InteractiveEngineUi::from_activity(&LessonPracticeActivity::Unknown).is_none());
    }

    #[test]
    fn all_7_sandboxes_render_free_explore_at_360dp_and_320dp_without_overflow() {
        for width in [360.0_f32, 320.0_f32] {
            for kind in SandboxKind::ALL {
                let mut state = SandboxState::from_activity(kind, None, "");
                let max_r = run_headless_width(width, |ui| {
                    show_sandbox_free_explore(ui, &mut state);
                });
                assert!(
                    max_r <= width + 0.5,
                    "free-explore {kind:?} overflowed {width}dp viewport: max_right={max_r}"
                );
            }
        }
    }

    #[test]
    fn all_7_sandboxes_special_substates_render_cleanly_at_360dp() {
        // ThresholdRocPr Regression tab + imbalanced mode
        let mut reg_tab = SandboxState::ThresholdRocPr(ThresholdRocPrState {
            tab: ThresholdTab::Regression,
            imbalanced_mode: true,
            threshold: 0.45,
            outlier_y: 26.0,
            reg_choice: Some(RegressionMetricChoice::Rmse),
        });
        assert!(run_headless_width(360.0, |ui| show_sandbox_free_explore(ui, &mut reg_tab)) <= 360.5);

        let mut imb_tab = SandboxState::ThresholdRocPr(ThresholdRocPrState {
            tab: ThresholdTab::Classification,
            imbalanced_mode: true,
            threshold: 0.55,
            outlier_y: 8.0,
            reg_choice: None,
        });
        assert!(run_headless_width(360.0, |ui| show_sandbox_free_explore(ui, &mut imb_tab)) <= 360.5);

        // BackpropFlow Backward stage
        let mut bp = SandboxState::BackpropFlow(labs_engine::reveal_backprop_flow_solution(None));
        assert!(run_headless_width(360.0, |ui| show_sandbox_free_explore(ui, &mut bp)) <= 360.5);

        // AttentionWeb without_scale + Context head
        let mut attn_s = AttentionWebState::from_config(None);
        attn_s.head = AttentionHead::Context;
        attn_s.toggle_scale();
        let mut attn = SandboxState::AttentionWeb(attn_s);
        assert!(run_headless_width(360.0, |ui| show_sandbox_free_explore(ui, &mut attn)) <= 360.5);

        // SvmMargin revealed with 4 marked SVs + green highway
        let mut svm = SandboxState::SvmMargin(labs_engine::reveal_svm_margin_solution());
        assert!(run_headless_width(360.0, |ui| show_sandbox_free_explore(ui, &mut svm)) <= 360.5);

        // CausalMask revealed (valid mask)
        let mut cm = SandboxState::CausalMask(labs_engine::reveal_causal_mask_solution(None));
        assert!(run_headless_width(360.0, |ui| show_sandbox_free_explore(ui, &mut cm)) <= 360.5);
    }

    #[test]
    fn graded_engines_render_all_states_at_360dp_without_overflow() {
        // 1. SpotTheBug (initial, wrong line, solved, boss-mode no-reveal)
        let bug_act = LessonPracticeActivity::SpotTheBug {
            id: "bug-test".into(),
            prompt: "Temukan baris kode yang menyebabkan data leakage!".into(),
            question: None,
            code_lines: vec![
                "from sklearn.preprocessing import StandardScaler".into(),
                "X_scaled = StandardScaler().fit_transform(X_all_rows_including_test_split_very_long_identifier_line)".into(),
                "X_train, X_test = train_test_split(X_scaled, test_size=0.2)".into(),
            ],
            bug_line_index: 1,
            fixed_line: "X_train_s = scaler.fit_transform(X_train)  # fit hanya di data latih!".into(),
            language: Some("python".into()),
            hint: Some("Periksa baris sebelum split.".into()),
            why: "Fit scaler sebelum split membocorkan mean & std data uji.".into(),
        };
        let mut bug_ui = InteractiveEngineUi::from_activity(&bug_act).unwrap();
        assert!(!bug_ui.is_completed());
        assert!(
            run_headless_width(360.0, |ui| {
                let out = show_interactive_engine(ui, &mut bug_ui, &bug_act, false);
                assert_eq!(out, EngineOutcome::Pending);
            }) <= 360.5
        );
        if let InteractiveEngineUi::SpotTheBug {
            wrong_lines,
            wrong_tries,
            feedback,
            ..
        } = &mut bug_ui
        {
            wrong_lines.push(0);
            *wrong_tries = 2;
            *feedback = Some("Coba lagi!".into());
        }
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut bug_ui, &bug_act, false);
        }) <= 360.5);
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut bug_ui, &bug_act, true);
        }) <= 360.5);
        if let InteractiveEngineUi::SpotTheBug { solved, .. } = &mut bug_ui {
            *solved = true;
        }
        assert!(bug_ui.is_completed());
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut bug_ui, &bug_act, false);
        }) <= 360.5);

        // 2. PipelineBuilder (initial, leakage warning, failed, solved)
        let pipe_act = LessonPracticeActivity::PipelineBuilder {
            id: "pipe-test".into(),
            prompt: "Susun pipa ML bebas kebocoran data!".into(),
            question: None,
            blocks: vec![
                "Split Train / Test (80/20)".into(),
                "Fit StandardScaler pada X_train saja".into(),
                "Latih model klasifikasi pada X_train".into(),
                "Evaluasi final pada X_test".into(),
            ],
            correct_order: vec![0, 1, 2, 3],
            diagnostics: BTreeMap::new(),
            hint: Some("Split dulu sebelum scaling!".into()),
            why: "Memisahkan data uji lebih dulu mencegah data leakage.".into(),
        };
        let mut pipe_ui = InteractiveEngineUi::from_activity(&pipe_act).unwrap();
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut pipe_ui, &pipe_act, false);
        }) <= 360.5);
        if let InteractiveEngineUi::PipelineBuilder {
            selected_order,
            wrong_positions,
            wrong_tries,
            feedback,
            ..
        } = &mut pipe_ui
        {
            // Trigger live Data Leakage banner (Fit Scaler before Split)
            *selected_order = vec![1, 0, 3, 2];
            *wrong_positions = vec![0, 1, 2, 3];
            *wrong_tries = 2;
            *feedback = Some("Data leakage terdeteksi!".into());
        }
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut pipe_ui, &pipe_act, false);
        }) <= 360.5);

        // 3. ScenarioBranch (turn 0, turn feedback, failed, solved)
        let scen_act = LessonPracticeActivity::ScenarioBranch {
            id: "scen-test".into(),
            prompt: "Tangani krisis produksi model ML!".into(),
            question: None,
            initial_credibility: Some(60),
            initial_time: Some(10),
            turns: vec![ScenarioBranchTurn {
                situation: "Latensi API melonjak 5x setelah deploy model baru.".into(),
                options: vec![
                    dungeon_data::lessons::ScenarioBranchOption {
                        label: "Rollback cepat ke versi stabil lalu profil bottleneck".into(),
                        credibility_delta: 20,
                        time_delta: -2,
                        feedback: "Keputusan tepat, layanan pulih dalam hitungan menit!".into(),
                        is_optimal: Some(true),
                    },
                    dungeon_data::lessons::ScenarioBranchOption {
                        label: "Biarkan saja sampai besok pagi".into(),
                        credibility_delta: -30,
                        time_delta: -5,
                        feedback: "Pengguna meninggalkan aplikasi!".into(),
                        is_optimal: Some(false),
                    },
                ],
            }],
            hint: Some("Prioritaskan pemulihan layanan terlebih dahulu.".into()),
            why: "Rollback cepat menjaga SLA sambil memberi ruang investigasi.".into(),
        };
        let mut scen_ui = InteractiveEngineUi::from_activity(&scen_act).unwrap();
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut scen_ui, &scen_act, false);
        }) <= 360.5);
        if let InteractiveEngineUi::ScenarioBranch {
            chosen_options,
            turn_feedback,
            ..
        } = &mut scen_ui
        {
            chosen_options.push(0);
            *turn_feedback = Some(("Keputusan tepat!".into(), 20, -2));
        }
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut scen_ui, &scen_act, false);
        }) <= 360.5);
        if let InteractiveEngineUi::ScenarioBranch {
            turn_feedback,
            finished_failed,
            wrong_tries,
            feedback,
            ..
        } = &mut scen_ui
        {
            *turn_feedback = None;
            *finished_failed = true;
            *wrong_tries = 2;
            *feedback = Some("Kredibilitas kurang.".into());
        }
        assert!(run_headless_width(360.0, |ui| {
            let _ = show_interactive_engine(ui, &mut scen_ui, &scen_act, false);
        }) <= 360.5);
    }

    #[test]
    fn entire_real_v21_corpus_renders_at_360dp_zero_overflow() {
        let mut count_sandbox = 0usize;
        let mut count_bug = 0usize;
        let mut count_pipe = 0usize;
        let mut count_scen = 0usize;

        let mut test_act = |act: &LessonPracticeActivity| {
            let Some(mut ui_state) = InteractiveEngineUi::from_activity(act) else {
                return;
            };
            match &ui_state {
                InteractiveEngineUi::PredictSandbox { .. } => count_sandbox += 1,
                InteractiveEngineUi::SpotTheBug { .. } => count_bug += 1,
                InteractiveEngineUi::PipelineBuilder { .. } => count_pipe += 1,
                InteractiveEngineUi::ScenarioBranch { .. } => count_scen += 1,
            }
            let max_r = run_headless_width(360.0, |ui| {
                let out = show_interactive_engine(ui, &mut ui_state, act, false);
                assert_eq!(out, EngineOutcome::Pending);
            });
            assert!(
                max_r <= 360.5,
                "activity {} ({}) overflowed 360dp: max_right={max_r}",
                act.id(),
                act.kind()
            );
        };

        for file in dungeon_data::lessons::all_lesson_files_with_dlc() {
            for topic in &file.topics {
                for chunk in &topic.chunks {
                    for act in &chunk.practice {
                        test_act(act);
                    }
                }
            }
            for quest in &file.quests {
                for chunk in &quest.chunks {
                    for act in &chunk.practice {
                        test_act(act);
                    }
                }
            }
        }
        for content in dungeon_data::content::all_floor_contents_with_dlc() {
            for phase in &content.boss.phases {
                for variant in &phase.variants {
                    if let Some(act) = variant.interactive_challenge.as_deref() {
                        test_act(act);
                    }
                }
            }
        }

        assert_eq!(count_sandbox, 8, "expected all 8 real predictSandbox items");
        assert!(count_bug >= 41, "expected >=41 real spotTheBug items, got {count_bug}");
        assert!(count_pipe >= 39, "expected >=39 real pipelineBuilder items, got {count_pipe}");
        assert!(count_scen >= 30, "expected >=30 real scenarioBranch items, got {count_scen}");
    }

    #[test]
    fn all_special_glyphs_used_in_module_exist_in_bundled_fonts() {
        let ctx = egui::Context::default();
        let glyphs = "×÷·−≤≥≠°√∞ŷ∂θτη→←↑↓↪✓✕●◆—²";
        for mode in [theme::ReadingFont::Retro, theme::ReadingFont::Comfortable] {
            theme::install_theme_with_font(&ctx, mode);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.ctx().fonts_mut(|fonts| {
                    for family in [
                        FontFamily::Proportional,
                        FontFamily::Monospace,
                        FontFamily::Name(theme::FONT_PIXEL.into()),
                    ] {
                        let fid = FontId::new(14.0, family.clone());
                        for ch in glyphs.chars() {
                            assert!(
                                fonts.has_glyph(&fid, ch),
                                "missing glyph U+{:04X} ({ch}) in {mode:?} / {family:?}",
                                ch as u32
                            );
                        }
                    }
                });
            });
            out.textures_delta.clear();
        }
        theme::install_theme(&ctx);
    }

    #[test]
    fn interactive_engines_motion_ambient_minimal_and_queued_vfx() {
        use dungeon_core::state::PerformanceMode;

        fn run_scene(
            ctx: &egui::Context,
            engine: &mut motion::MotionEngine,
            t: f64,
            minimal: bool,
            mut draw: impl FnMut(&mut Ui),
        ) -> egui::FullOutput {
            let raw = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 780.0))),
                ..Default::default()
            };
            let mut max_right = 0.0_f32;
            let mut out = ctx.run_ui(raw, |ui| {
                engine.begin_frame(
                    ui.ctx(),
                    1,
                    minimal,
                    if minimal {
                        PerformanceMode::Low
                    } else {
                        PerformanceMode::Auto
                    },
                );
                egui::CentralPanel::default().show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("motion_test_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            theme::pixel_box(ui, PixelBox::Normal, |ui| {
                                draw(ui);
                            });
                            max_right = ui.min_rect().right();
                        });
                });
                engine.drain_queued(ui.ctx());
                motion::flush_schedule(ui.ctx());
            });
            out.textures_delta.clear();
            assert!(max_right <= 360.5, "engine overflowed 360dp: {max_right}");
            out
        }

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let mut engine = motion::MotionEngine::new();

        // 1. AttentionWeb schedules ambient frame in Balanced, zero in Minimal
        let mut attn = SandboxState::AttentionWeb(AttentionWebState::from_config(None));
        let out_attn_bal =
            run_scene(&ctx, &mut engine, 1.0, false, |ui| show_sandbox_free_explore(ui, &mut attn));
        let delay_attn_bal = out_attn_bal
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.repaint_delay)
            .unwrap_or(std::time::Duration::MAX);
        assert!(delay_attn_bal < std::time::Duration::from_secs(1));

        let _ = run_scene(&ctx, &mut engine, 1.2, true, |ui| {
            show_sandbox_free_explore(ui, &mut attn)
        });
        let out_attn_min = run_scene(&ctx, &mut engine, 1.3, true, |ui| {
            show_sandbox_free_explore(ui, &mut attn)
        });
        assert_eq!(
            out_attn_min
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(std::time::Duration::MAX),
            std::time::Duration::MAX
        );

        // 2. CausalMask: schedules ambient frame when BOCOR! leaks exist, stops when sealed!
        let mut cm_leak = SandboxState::CausalMask(CausalMaskState::from_config(None));
        let out_leak = run_scene(&ctx, &mut engine, 2.0, false, |ui| {
            show_sandbox_free_explore(ui, &mut cm_leak)
        });
        assert!(
            out_leak
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(std::time::Duration::MAX)
                < std::time::Duration::from_secs(1),
            "unmasked BOCOR! cells must pulse in Balanced mode"
        );
        let mut cm_sealed =
            SandboxState::CausalMask(labs_engine::reveal_causal_mask_solution(None));
        let _ = run_scene(&ctx, &mut engine, 2.2, false, |ui| {
            show_sandbox_free_explore(ui, &mut cm_sealed)
        });
        let out_sealed = run_scene(&ctx, &mut engine, 2.3, false, |ui| {
            show_sandbox_free_explore(ui, &mut cm_sealed)
        });
        assert_eq!(
            out_sealed
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(std::time::Duration::MAX),
            std::time::Duration::MAX,
            "sealed CausalMask with zero leaks must not schedule ambient repaints"
        );

        // 3. PipelineBuilder live leakage banner pulses in Balanced and stays silent in Minimal
        let pipe_act = LessonPracticeActivity::PipelineBuilder {
            id: "pipe-motion".into(),
            prompt: "Susun pipa ML bebas kebocoran data!".into(),
            question: None,
            blocks: vec![
                "Split Train / Test (80/20)".into(),
                "Fit StandardScaler pada X_train saja".into(),
                "Latih model klasifikasi pada X_train".into(),
                "Evaluasi final pada X_test".into(),
            ],
            correct_order: vec![0, 1, 2, 3],
            diagnostics: BTreeMap::new(),
            hint: None,
            why: "Split dulu.".into(),
        };
        let mut pipe_ui = InteractiveEngineUi::from_activity(&pipe_act).expect("pipeline ui");
        if let InteractiveEngineUi::PipelineBuilder { selected_order, .. } = &mut pipe_ui {
            *selected_order = vec![1, 0];
        }
        let out_pipe_bal = run_scene(&ctx, &mut engine, 3.0, false, |ui| {
            let _ = show_interactive_engine(ui, &mut pipe_ui, &pipe_act, false);
        });
        assert!(
            out_pipe_bal
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(std::time::Duration::MAX)
                < std::time::Duration::from_secs(1)
        );
        let _ = run_scene(&ctx, &mut engine, 3.2, true, |ui| {
            let _ = show_interactive_engine(ui, &mut pipe_ui, &pipe_act, false);
        });
        let out_pipe_min = run_scene(&ctx, &mut engine, 3.3, true, |ui| {
            let _ = show_interactive_engine(ui, &mut pipe_ui, &pipe_act, false);
        });
        assert_eq!(
            out_pipe_min
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(std::time::Duration::MAX),
            std::time::Duration::MAX
        );
    }
}
