//! Native Rust `egui 0.37` + `egui::Painter` UI untuk seluruh **12 `sliderChallenge`
//! interactive labs** v2.1.0 (baik mode tantangan berpenilaian di Lesson/Boss maupun
//! mode eksplorasi bebas di Scroll & halaman Rumus Lesson):
//!
//! 1. `Neuron` — diagram jaringan 2-input (`x1, x2 -> Σ+b -> ReLU/σ`), ketebalan ∝ `|w|`.
//! 2. `Softmax` — grafik 3 batang probabilitas horizontal + sorotan emas kelas teratas + `Σ = 100%`.
//! 3. `Quant` — perisai kristal 8×8 (`QUANT_SPRITE_RGB`), 4 chip bit (`32b/16b/8b/4b`), Flash/RAM bar.
//! 4. `Latency` — batang pipa bertumpuk 4 segmen + garis batas waktu merah putus-putus.
//! 5. `ExpLog` — dua kurva ringkas (`e^x` cyan & `−ln(p)` merah + pengukur penalti vertikal).
//! 6. `Svd` — heatmap 8×8 Asli vs Rekonstruksi Rank-`k` (`svd_intensity_to_rgb`) + KPI energi/hemat.
//! 7. `Gradient` — parabola `L(w)=(w−w*)²` + jejak turun putus-putus + bola + 3 tombol aksi.
//! 8. `Overfit` — kurva Train vs Val 10 epoch + garis Early-Stop + 5 batang penyusutan bobot L1/L2.
//! 9. `Lora` — 3 chip (`Full 16b / LoRA / QLoRA 4b`), rank `r`, batang VRAM 3 segmen + batas GPU.
//! 10. `RlGrid` — grid Slime 4×4 + panah kebijakan (`↑↓←→`) + sparkline 20 episode + penghitung.
//! 11. `Diffusion` — kanvas pedang piksel 8×8 live denoising (`t=50→0`) + CFG + lencana status.
//! 12. `LlmSampling` — Temperature & Top-p + 5 batang probabilitas token (`"Dipangkas"` saat terpotong).
//!
//! Seluruh perhitungan mendelegasikan 100% ke `dungeon_core::labs_engine` tanpa
//! duplikasi rumus, bebas emoji Unicode hilang, ramah potret 320–360 dp, dan bebas
//! `.unwrap()` / `.expect()` pada kode produksi.

use dungeon_core::labs_engine::{
    compute_diffusion, compute_exp_log, compute_gradient, compute_latency, compute_llm_sampling,
    compute_lora, compute_neuron, compute_overfit, compute_quant, compute_rl_grid, compute_softmax,
    compute_svd, js_round, make_target_text, normalize_lab_id, reset_gradient, round_fixed,
    step_gradient, DiffusionState, ExpLogState, GradientState, LatencyState, LlmSamplingState,
    LoraMode, LoraState, NeuronState, OverfitState, ParamMap, QuantBits, QuantState, RegType,
    RlCellPolicy, RlGridState, SliderLabKind, SliderLabState, SoftmaxState, SvdState,
    QUANT_SPRITE_RGB,
};
use dungeon_data::lessons::LessonPracticeActivity;
use egui::{
    Align, Align2, Color32, FontFamily, FontId, Layout, Painter, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::ui::{
    motion::{self, BurstKind, EdgeFlashKind},
    sprites::{self, UiIcon},
    theme::{self, color, PixelBox, TOUCH_MIN},
};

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

/// Hasil interaksi satu frame pada `show_slider_lab_challenge`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderLabOutcome {
    /// Belum ada aksi kirim/ungkap pada frame ini.
    Pending,
    /// Pengaturan pengguna memenuhi kriteria lulus.
    Passed,
    /// Pengguna menekan kirim namun pengaturan belum memenuhi target.
    FailedAttempt,
    /// Pengguna menekan "Lihat Jawaban" (hanya mode pelajaran setelah ≥ 2 salah).
    Revealed,
}

/// State UI stateful untuk satu aktivitas `sliderChallenge` (Lesson / Boss / Free Explore).
#[derive(Debug, Clone)]
pub struct SliderLabUi {
    pub state: SliderLabState,
    pub wrong_tries: u32,
    pub solved: bool,
    pub revealed: bool,
    pub last_message: Option<String>,
}

impl SliderLabUi {
    /// Inisialisasi `SliderLabUi` dari aktivitas `LessonPracticeActivity::SliderChallenge`.
    pub fn from_activity(activity: &LessonPracticeActivity) -> Self {
        let state = match activity {
            LessonPracticeActivity::SliderChallenge {
                prompt,
                question,
                lab_id,
                params,
                target_label,
                ..
            } => {
                let target_text = make_target_text(target_label, prompt, question.as_deref());
                SliderLabState::from_activity(lab_id, Some(params), &target_text)
            }
            _ => SliderLabState::from_activity(SliderLabKind::Neuron.as_str(), None, ""),
        };
        Self {
            state,
            wrong_tries: 0,
            solved: false,
            revealed: false,
            last_message: None,
        }
    }

    /// Inisialisasi `SliderLabUi` untuk mode eksplorasi bebas pada salah satu dari 12 lab.
    pub fn for_free_explore(kind: SliderLabKind) -> Self {
        Self {
            state: SliderLabState::from_activity(kind.as_str(), None, ""),
            wrong_tries: 0,
            solved: false,
            revealed: false,
            last_message: None,
        }
    }
}

/// Render tantangan `sliderChallenge` berpenilaian di dalam `LessonModal` atau `BossModal`.
///
/// - Mode pelajaran (`is_boss = false`): menampilkan petunjuk saat `wrong_tries >= 1`
///   dan tombol "Lihat Jawaban" saat `wrong_tries >= 2` (menerapkan solusi optimal
///   lalu mengembalikan `SliderLabOutcome::Revealed`).
/// - Mode bos (`is_boss = true`): menyembunyikan tombol ungkap jawaban dan langsung
///   mengembalikan `Passed` / `FailedAttempt` saat tombol kirim ditekan.
pub fn show_slider_lab_challenge(
    ui: &mut Ui,
    lab_ui: &mut SliderLabUi,
    activity: &LessonPracticeActivity,
    is_boss: bool,
) -> SliderLabOutcome {
    let LessonPracticeActivity::SliderChallenge {
        id,
        prompt,
        question,
        lab_id,
        params,
        target_label,
        hint,
        why,
    } = activity
    else {
        ui.add(
            egui::Label::new(theme::vt_text(
                "Aktivitas bukan format sliderChallenge.",
                18.0,
                color::RED,
            ))
            .wrap(),
        );
        return SliderLabOutcome::Pending;
    };

    let target_text = make_target_text(target_label, prompt, question.as_deref());
    let expected_kind = normalize_lab_id(lab_id);
    if lab_ui.state.kind() != expected_kind {
        lab_ui.state = SliderLabState::from_activity(lab_id, Some(params), &target_text);
        lab_ui.wrong_tries = 0;
        lab_ui.solved = false;
        lab_ui.revealed = false;
        lab_ui.last_message = None;
    }

    let mut outcome = SliderLabOutcome::Pending;

    ui.push_id(("slider_lab_challenge", id.as_str(), is_boss), |ui| {
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            // Header + nama lab
            sprites::icon_pixel_label(
                ui,
                UiIcon::Flask,
                &format!("LAB: {}", lab_display_title(lab_ui.state.kind())),
                10.0,
                color::GOLD,
            );
            ui.add_space(4.0);

            // Soal / prompt utama
            let main_prompt = activity.prompt_text();
            if !main_prompt.is_empty() {
                ui.add(egui::Label::new(theme::vt_text(main_prompt, 19.5, color::CREAM)).wrap());
            }
            if let Some(q) = question.as_deref() {
                if !q.is_empty() && q != main_prompt {
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(theme::vt_text(q, 18.5, color::MUTED)).wrap());
                }
            }

            // Target kotak cyan
            if !target_label.is_empty() {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(color::CYAN_BOX_BG)
                    .stroke(Stroke::new(1.5, color::CYAN))
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        sprites::icon_label_with_colors(
                            ui,
                            UiIcon::Quest,
                            color::CYAN,
                            &format!("Target: {target_label}"),
                            18.0,
                            color::CYAN,
                        );
                    });
            }

            ui.add_space(8.0);

            // Kanvas visual + kontrol slider/chip
            render_lab_body(ui, &mut lab_ui.state, Some(params), &target_text);

            ui.add_space(8.0);

            // Tombol aksi kirim / lihat jawaban
            #[cfg(test)]
            tests::reset_recorded_button_rects();

            if !lab_ui.solved && !lab_ui.revealed {
                let submit_label = if is_boss {
                    "Serang dengan Pengaturan Ini!"
                } else {
                    "Uji Pengaturan Lab"
                };
                let submit_resp = theme::pixel_icon_button_full_width(
                    ui,
                    if is_boss {
                        UiIcon::Sword
                    } else {
                        UiIcon::Check
                    },
                    submit_label,
                    color::GREEN_DARK,
                    color::CREAM,
                );
                #[cfg(test)]
                tests::record_submit_rect(submit_resp.rect);

                let btn_rect = submit_resp.rect;
                if submit_resp.clicked() {
                    let eval = lab_ui.state.evaluate_mut(Some(params), &target_text);
                    lab_ui.last_message = Some(eval.feedback);
                    if eval.passed {
                        lab_ui.solved = true;
                        outcome = SliderLabOutcome::Passed;
                        motion::queue_burst(
                            ui.ctx(),
                            BurstKind::CorrectSpark,
                            Some(btn_rect.center()),
                        );
                        motion::queue_popup(
                            ui.ctx(),
                            "LAB TERCAPAI!",
                            color::GREEN,
                            Some(btn_rect.center()),
                        );
                    } else {
                        lab_ui.wrong_tries = lab_ui.wrong_tries.saturating_add(1);
                        outcome = SliderLabOutcome::FailedAttempt;
                        motion::queue_shake(
                            ui.ctx(),
                            4.0,
                            0.22,
                            Some(EdgeFlashKind::HitRed),
                        );
                    }
                }

                if !is_boss && lab_ui.wrong_tries >= 2 {
                    ui.add_space(6.0);
                    let reveal_resp = theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Eye,
                        "Lihat Jawaban",
                        color::GOLD_DARK,
                        color::CREAM,
                    );
                    #[cfg(test)]
                    tests::record_reveal_rect(reveal_resp.rect);

                    if reveal_resp.clicked() {
                        let sol =
                            SliderLabState::reveal_for(lab_ui.state.kind(), Some(params), &target_text);
                        let eval = sol.evaluate(Some(params), &target_text);
                        lab_ui.state = sol;
                        lab_ui.revealed = true;
                        lab_ui.last_message =
                            Some(format!("Solusi optimal diterapkan: {}", eval.feedback));
                        outcome = SliderLabOutcome::Revealed;
                    }
                }
            }

            // Umpan balik percobaan terakhir
            if let Some(msg) = lab_ui.last_message.as_deref() {
                ui.add_space(6.0);
                let (box_var, icon, accent) = if lab_ui.solved {
                    (PixelBox::Green, UiIcon::Check, color::GREEN)
                } else if lab_ui.revealed {
                    (PixelBox::Gold, UiIcon::Eye, color::GOLD)
                } else {
                    (PixelBox::Red, UiIcon::Cross, color::RED)
                };
                theme::pixel_box(ui, box_var, |ui| {
                    sprites::icon_label_with_colors(ui, icon, accent, msg, 18.5, color::CREAM);
                });
            }

            // Petunjuk otomatis saat percobaan salah >= 1 (dan belum selesai)
            if lab_ui.wrong_tries >= 1 && !lab_ui.solved && !lab_ui.revealed {
                if let Some(hint_text) = hint.as_deref() {
                    if !hint_text.is_empty() {
                        ui.add_space(6.0);
                        theme::pixel_box(ui, PixelBox::Gold, |ui| {
                            sprites::icon_pixel_label(
                                ui,
                                UiIcon::Sparkle,
                                "PETUNJUK",
                                9.5,
                                color::GOLD,
                            );
                            ui.add_space(2.0);
                            ui.add(
                                egui::Label::new(theme::vt_text(hint_text, 18.0, color::CREAM))
                                    .wrap(),
                            );
                        });
                    }
                }
            }

            // Penjelasan konsep (`why`) saat berhasil atau diungkap
            if (lab_ui.solved || lab_ui.revealed) && !why.is_empty() {
                ui.add_space(6.0);
                theme::pixel_box(ui, PixelBox::Cyan, |ui| {
                    sprites::icon_pixel_label(
                        ui,
                        UiIcon::Book,
                        "INTISARI KONSEP",
                        9.5,
                        color::CYAN,
                    );
                    ui.add_space(2.0);
                    ui.add(egui::Label::new(theme::vt_text(why, 18.0, color::CREAM)).wrap());
                });
            }
        });
    });

    outcome
}

/// Render salah satu dari 12 slider lab dalam mode eksplorasi bebas
/// (dipakai oleh `ScrollModal` dan halaman Rumus `LessonModal`).
pub fn show_slider_lab_free_explore(ui: &mut Ui, state: &mut SliderLabState) {
    let kind = state.kind();
    ui.push_id(("slider_lab_free", kind.as_str()), |ui| {
        ui.add_space(4.0);
        sprites::icon_pixel_label(
            ui,
            UiIcon::Flask,
            &format!("MINI-LAB: {}", lab_display_title(kind)),
            10.0,
            color::GOLD,
        );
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
            render_lab_body(ui, state, None, "");
        });
    });
}

// ============================================================================
// DISPATCH & SHARED VISUAL HELPERS
// ============================================================================

const fn lab_display_title(kind: SliderLabKind) -> &'static str {
    match kind {
        SliderLabKind::Neuron => "NEURON & AKTIVASI",
        SliderLabKind::Softmax => "SOFTMAX PROBABILITAS",
        SliderLabKind::Quant => "KUANTISASI & MEMORI",
        SliderLabKind::Latency => "PIPA LATENSI EDGE",
        SliderLabKind::ExpLog => "EKSPONEN & -LN(P)",
        SliderLabKind::Svd => "KOMPRESI SVD 8×8",
        SliderLabKind::Gradient => "GRADIENT DESCENT",
        SliderLabKind::Overfit => "OVERFITTING & REG.",
        SliderLabKind::Lora => "LORA / QLORA VRAM",
        SliderLabKind::RlGrid => "RL SLIME GRID 4×4",
        SliderLabKind::Diffusion => "DIFUSI DENOISING",
        SliderLabKind::LlmSampling => "LLM SAMPLING",
    }
}

fn render_lab_body(
    ui: &mut Ui,
    state: &mut SliderLabState,
    params: Option<&ParamMap>,
    target_text: &str,
) {
    match state {
        SliderLabState::Neuron(s) => render_neuron(ui, s),
        SliderLabState::Softmax(s) => render_softmax(ui, s),
        SliderLabState::Quant(s) => render_quant(ui, s, params),
        SliderLabState::Latency(s) => render_latency(ui, s, params),
        SliderLabState::ExpLog(s) => render_exp_log(ui, s),
        SliderLabState::Svd(s) => render_svd(ui, s),
        SliderLabState::Gradient(s) => render_gradient(ui, s, params),
        SliderLabState::Overfit(s) => render_overfit(ui, s),
        SliderLabState::Lora(s) => render_lora(ui, s, params),
        SliderLabState::RlGrid(s) => render_rl_grid(ui, s),
        SliderLabState::Diffusion(s) => render_diffusion(ui, s),
        SliderLabState::LlmSampling(s) => render_llm_sampling(ui, s, params, target_text),
    }
}

/// Bingkai gelap piksel untuk kanvas `Painter` di dalam kartu lab.
fn lab_canvas_frame<R>(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(color::ABYSS)
        .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            let w = ui.available_width().max(100.0);
            ui.set_min_width(w);
            ui.set_max_width(w);
            add_contents(ui)
        })
        .inner
}

/// Baris penggeser piksel ramah sentuh dengan label kiri membungkus & nilai kanan monospace.
/// Mengembalikan `true` bila nilai berubah pada frame ini.
fn slider_row(
    ui: &mut Ui,
    label: &str,
    value_text: &str,
    val: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    decimals: usize,
) -> bool {
    let mut changed = false;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        let avail_w = ui.available_width().max(120.0);
        ui.allocate_ui_with_layout(
            Vec2::new(avail_w, 0.0),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.label(theme::mono_text(value_text, 13.0, color::GOLD));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(theme::vt_text(label, 17.5, color::CREAM)).wrap());
                });
            },
        );
        let resp = theme::pixel_slider(ui, val, range, Some(step));
        if resp.changed() {
            *val = round_fixed(*val, decimals);
            changed = true;
        }
    });
    ui.add_space(2.0);
    changed
}

/// Satu kotak KPI ringkas untuk baris metrik 2 atau 3 kolom.
struct KpiItem<'a> {
    label: &'a str,
    value: String,
    accent: Color32,
}

fn kpi_row(ui: &mut Ui, items: &[KpiItem<'_>]) {
    if items.is_empty() {
        return;
    }
    let avail_w = ui.available_width().max(120.0);
    let gap = 6.0_f32;
    let n = items.len() as f32;
    let col_w = ((avail_w - gap * (n - 1.0)) / n).max(56.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for item in items {
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 0.0),
                Layout::top_down(Align::Center),
                |ui| {
                    egui::Frame::new()
                        .fill(color::DUNGEON)
                        .stroke(Stroke::new(1.5, dim_alpha(item.accent, 175)))
                        .inner_margin(egui::Margin::symmetric(4, 6))
                        .show(ui, |ui| {
                            let inner_w = (col_w - 8.0).max(40.0);
                            ui.set_min_width(inner_w);
                            ui.set_max_width(inner_w);
                            ui.vertical_centered(|ui| {
                                ui.add(
                                    egui::Label::new(theme::vt_text(
                                        item.label,
                                        15.0,
                                        color::MUTED,
                                    ))
                                    .wrap(),
                                );
                                ui.add(
                                    egui::Label::new(theme::mono_text(
                                        &item.value,
                                        13.0,
                                        item.accent,
                                    ))
                                    .wrap(),
                                );
                            });
                        });
                },
            );
        }
    });
}

/// Tombol chip/aksi sejajar lebar penuh dalam satu baris (tinggi ≥ `TOUCH_MIN = 48 dp`)
/// yang tidak pernah meluber di 320–360 dp.
fn equal_button_row(
    ui: &mut Ui,
    buttons: &[(&str, Color32, Color32, Color32)],
) -> Option<usize> {
    if buttons.is_empty() {
        return None;
    }
    let avail_w = ui.available_width().max(120.0);
    let gap = 4.0_f32;
    let n = buttons.len();
    let per_w = (avail_w - gap * (n.saturating_sub(1) as f32)) / (n as f32);

    // Jika setiap tombol >= 48 dp, gambar 1 baris rata; bila terlalu sempit, bungkus otomatis.
    let mut clicked = None;
    if per_w >= TOUCH_MIN {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (idx, &(label, bg, fg, border)) in buttons.iter().enumerate() {
                if paint_compact_pixel_button(ui, Vec2::new(per_w, TOUCH_MIN), label, bg, fg, border)
                    .clicked()
                {
                    clicked = Some(idx);
                }
            }
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            let min_w = TOUCH_MIN.min(avail_w);
            for (idx, &(label, bg, fg, border)) in buttons.iter().enumerate() {
                if paint_compact_pixel_button(ui, Vec2::new(min_w, TOUCH_MIN), label, bg, fg, border)
                    .clicked()
                {
                    clicked = Some(idx);
                }
            }
        });
    }
    clicked
}

/// Tombol piksel 16-bit berukuran eksplisit (≥ 48 dp) dengan teks terpusat & tersanitasi.
fn paint_compact_pixel_button(
    ui: &mut Ui,
    size: Vec2,
    label: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
) -> egui::Response {
    let w = size.x.max(TOUCH_MIN).min(ui.available_width().max(TOUCH_MIN));
    let h = size.y.max(TOUCH_MIN);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let fill = if resp.is_pointer_button_down_on() {
            scale_rgb(bg, 0.78)
        } else if resp.hovered() {
            add_rgb(bg, 16)
        } else {
            bg
        };
        let stroke_col = if resp.hovered() || resp.has_focus() {
            color::GOLD
        } else {
            border
        };

        painter.rect_filled(rect, 0.0, fill);
        let inner = rect.shrink(2.0);
        if inner.width() >= 4.0 && inner.height() >= 4.0 {
            painter.rect_filled(
                Rect::from_min_max(inner.left_top(), Pos2::new(inner.right(), inner.top() + 2.0)),
                0.0,
                Color32::from_white_alpha(28),
            );
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(inner.left(), inner.bottom() - 2.0),
                    inner.right_bottom(),
                ),
                0.0,
                Color32::from_black_alpha(44),
            );
        }
        painter.rect_stroke(rect, 0.0, Stroke::new(2.0, stroke_col), StrokeKind::Inside);

        let clean = theme::sanitize_display_text(label);
        let font = FontId::new(13.0, FontFamily::Name(theme::FONT_READABLE.into()));
        let max_text_w = (rect.width() - 8.0).max(20.0);
        let galley = painter.layout(clean.into_owned(), font, fg, max_text_w);
        let pos = Pos2::new(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        );
        painter
            .with_clip_rect(ui.clip_rect().intersect(rect.shrink(2.0)))
            .galley(pos, galley, fg);
    }
    resp
}

/// Menggambar garis putus-putus dengan `Painter::line_segment` murni.
fn paint_dashed_line(
    painter: &Painter,
    a: Pos2,
    b: Pos2,
    stroke: Stroke,
    dash_len: f32,
    gap_len: f32,
) {
    let delta = b - a;
    let total = delta.length();
    if total < 0.5 || dash_len <= 0.0 {
        return;
    }
    let dir = delta / total;
    let step = dash_len + gap_len.max(0.5);
    let mut dist = 0.0_f32;
    while dist < total {
        let end = (dist + dash_len).min(total);
        painter.line_segment([a + dir * dist, a + dir * end], stroke);
        dist += step;
    }
}

/// Menggambar sprite RGB 8×8 tajam piksel-per-piksel di dalam `rect`.
fn paint_pixel_grid_8x8(painter: &Painter, rect: Rect, grid: &[[[u8; 3]; 8]; 8]) {
    let side = rect.width().min(rect.height());
    let sq = Rect::from_center_size(rect.center(), Vec2::splat(side));
    painter.rect_filled(sq, 0.0, color::BORDER_DARK);
    let inner = sq.shrink(2.0);
    let cell = inner.width() / 8.0;
    for (r, row) in grid.iter().enumerate() {
        for (c, &[cr, cg, cb]) in row.iter().enumerate() {
            let x0 = inner.left() + c as f32 * cell;
            let y0 = inner.top() + r as f32 * cell;
            let x1 = inner.left() + (c + 1) as f32 * cell;
            let y1 = inner.top() + (r + 1) as f32 * cell;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1)),
                0.0,
                Color32::from_rgb(cr, cg, cb),
            );
        }
    }
    painter.rect_stroke(sq, 0.0, Stroke::new(2.0, color::BORDER_LIGHT), StrokeKind::Inside);
}

/// Helper teks Painter ter-sanitasi agar 100% bebas kotak tahu.
fn paint_text(painter: &Painter, pos: Pos2, anchor: Align2, text: &str, font: FontId, col: Color32) {
    let clean = theme::sanitize_display_text(text);
    painter.text(pos, anchor, clean.as_ref(), font, col);
}

/// Lencana warna-swatch ringkas untuk legenda grafik (mengukur lebar tiap item agar
/// membungkus rapi di 320–360 dp tanpa pernah meluber horizontal).
fn paint_legend_items(ui: &mut Ui, items: &[(&str, Color32)]) {
    if items.is_empty() {
        return;
    }
    let avail_w = ui.available_width().max(80.0);
    let font = FontId::new(11.0, FontFamily::Monospace);
    let swatch_sz = 9.0_f32;
    let swatch_gap = 4.0_f32;
    let item_gap = 10.0_f32;
    let row_h = 16.0_f32;

    // Ukur seluruh galley terlebih dahulu untuk menentukan jumlah baris tepat.
    let mut measured: Vec<(std::sync::Arc<egui::Galley>, Color32, f32)> =
        Vec::with_capacity(items.len());
    for &(label, col) in items {
        let clean = theme::sanitize_display_text(label);
        let galley = ui
            .painter()
            .layout_no_wrap(clean.into_owned(), font.clone(), color::MUTED);
        let item_w = swatch_sz + swatch_gap + galley.size().x;
        measured.push((galley, col, item_w));
    }

    let mut positions: Vec<(f32, f32)> = Vec::with_capacity(measured.len());
    let mut cx = 0.0_f32;
    let mut cy = 0.0_f32;
    for &(_, _, item_w) in &measured {
        if cx > 0.0 && cx + item_w > avail_w {
            cx = 0.0;
            cy += row_h;
        }
        positions.push((cx, cy));
        cx += item_w + item_gap;
    }
    let total_h = cy + row_h;

    let (rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, total_h), Sense::hover());
    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    for ((galley, col, _), (ox, oy)) in measured.into_iter().zip(positions) {
        let base_x = rect.left() + ox;
        let row_cy = rect.top() + oy + row_h * 0.5;
        let sw = Rect::from_center_size(
            Pos2::new(base_x + swatch_sz * 0.5, row_cy),
            Vec2::splat(swatch_sz),
        );
        p.rect_filled(sw, 0.0, col);
        p.rect_stroke(
            sw,
            0.0,
            Stroke::new(1.0, color::BORDER_DARK),
            StrokeKind::Inside,
        );
        let text_pos = Pos2::new(
            base_x + swatch_sz + swatch_gap,
            row_cy - galley.size().y * 0.5,
        );
        p.galley(text_pos, galley, color::MUTED);
    }
}

#[inline]
fn dim_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

#[inline]
fn add_rgb(c: Color32, delta: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r().saturating_add(delta),
        c.g().saturating_add(delta),
        c.b().saturating_add(delta),
        c.a(),
    )
}

#[inline]
fn scale_rgb(c: Color32, factor: f32) -> Color32 {
    let f = |v: u8| -> u8 { ((f32::from(v)) * factor).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(f(c.r()), f(c.g()), f(c.b()), c.a())
}

fn format_compact_num(v: f64) -> String {
    let clean = if v.abs() < 1e-9 { 0.0 } else { v };
    if (clean - clean.round()).abs() < 1e-6 {
        format!("{:.0}", clean)
    } else {
        format!("{clean:.1}")
    }
}

// ============================================================================
// LAB 1: NEURON (2-input network Painter + 3 KPI + 5 sliders)
// ============================================================================

fn render_neuron(ui: &mut Ui, state: &mut NeuronState) {
    let m = compute_neuron(state);

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);
        let h = 138.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        // Posisi 4 simpul utama: x1, x2 -> Σ+b -> ReLU/σ
        let x_left = rect.left() + (w * 0.14).clamp(24.0, 44.0);
        let x_mid = rect.left() + w * 0.50;
        let x_right = rect.right() - (w * 0.15).clamp(26.0, 46.0);
        let y_top = rect.top() + h * 0.28;
        let y_bot = rect.top() + h * 0.72;
        let y_mid = rect.center().y;

        let p_x1 = Pos2::new(x_left, y_top);
        let p_x2 = Pos2::new(x_left, y_bot);
        let p_sum = Pos2::new(x_mid, y_mid);
        let p_act = Pos2::new(x_right, y_mid);

        let r_in = 18.0_f32;
        let r_mid = 23.0_f32;
        let r_out = 21.0_f32;

        // Sisi berbobot: tebal ∝ |w|, cyan/hijau untuk w >= 0, merah untuk w < 0
        let draw_weight_edge = |from: Pos2, to: Pos2, weight: f64, tag: &str, label_dy: f32| {
            let thickness = (1.5 + (weight.abs() as f32) * 1.9).clamp(1.5, 7.2);
            let col = if weight > 0.0 {
                color::GREEN
            } else if weight < 0.0 {
                color::RED
            } else {
                color::CYAN
            };
            p.line_segment([from, to], Stroke::new(thickness, col));

            let mid = Pos2::new((from.x + to.x) * 0.5, (from.y + to.y) * 0.5 + label_dy);
            let pill = Rect::from_center_size(mid, Vec2::new(56.0, 16.0));
            p.rect_filled(pill, 0.0, color::ABYSS);
            p.rect_stroke(pill, 0.0, Stroke::new(1.0, col), StrokeKind::Inside);
            paint_text(
                &p,
                mid,
                Align2::CENTER_CENTER,
                &format!("{tag}={weight:+.1}"),
                FontId::new(10.5, FontFamily::Monospace),
                col,
            );
        };

        draw_weight_edge(p_x1, p_sum, state.w1, "w1", -11.0);
        draw_weight_edge(p_x2, p_sum, state.w2, "w2", 11.0);

        // Sisi output Σ+b -> ReLU/σ
        let out_col = if m.relu > 0.0 {
            color::GREEN
        } else {
            color::MUTED
        };
        let out_thick = (2.0 + m.sigmoid as f32 * 3.5).clamp(2.0, 5.5);
        p.line_segment([p_sum, p_act], Stroke::new(out_thick, out_col));
        let z_pill_center = Pos2::new((p_sum.x + p_act.x) * 0.5, y_mid - 14.0);
        let z_pill = Rect::from_center_size(z_pill_center, Vec2::new(50.0, 15.0));
        p.rect_filled(z_pill, 0.0, color::ABYSS);
        paint_text(
            &p,
            z_pill_center,
            Align2::CENTER_CENTER,
            &format!("z={:.1}", m.z),
            FontId::new(10.5, FontFamily::Monospace),
            color::GOLD,
        );

        // Simpul Input x1 & x2
        let mono_sm = FontId::new(10.5, FontFamily::Monospace);
        let mono_xs = FontId::new(9.5, FontFamily::Monospace);
        for (pos, name, val) in [(p_x1, "x1", state.x1), (p_x2, "x2", state.x2)] {
            p.circle_filled(pos, r_in, color::PANEL_INNER);
            p.circle_stroke(pos, r_in, Stroke::new(2.0, color::CYAN), );
            paint_text(&p, pos + Vec2::new(0.0, -5.0), Align2::CENTER_CENTER, name, mono_xs.clone(), color::CYAN);
            paint_text(
                &p,
                pos + Vec2::new(0.0, 6.0),
                Align2::CENTER_CENTER,
                &format!("{val:.1}"),
                mono_sm.clone(),
                color::CREAM,
            );
        }

        // Simpul Σ+b
        p.circle_filled(p_sum, r_mid, color::GOLD_BOX_BG);
        p.circle_stroke(p_sum, r_mid, Stroke::new(2.2, color::GOLD));
        paint_text(
            &p,
            p_sum + Vec2::new(0.0, -5.0),
            Align2::CENTER_CENTER,
            "Σ+b",
            FontId::new(11.5, FontFamily::Monospace),
            color::GOLD,
        );
        paint_text(
            &p,
            p_sum + Vec2::new(0.0, 8.0),
            Align2::CENTER_CENTER,
            &format!("b={:+.1}", state.b),
            mono_xs.clone(),
            color::CREAM,
        );

        // Simpul ReLU/σ
        let act_bg = if m.relu > 0.0 {
            color::GREEN_BOX_BG
        } else {
            color::DUNGEON
        };
        p.circle_filled(p_act, r_out, act_bg);
        p.circle_stroke(p_act, r_out, Stroke::new(2.2, out_col));
        paint_text(
            &p,
            p_act + Vec2::new(0.0, -6.0),
            Align2::CENTER_CENTER,
            "ReLU",
            mono_xs.clone(),
            out_col,
        );
        paint_text(
            &p,
            p_act + Vec2::new(0.0, 6.0),
            Align2::CENTER_CENTER,
            &format!("{:.1}", m.relu),
            mono_sm,
            color::CREAM,
        );
        paint_text(
            &p,
            Pos2::new(p_act.x, p_act.y + r_out + 10.0),
            Align2::CENTER_CENTER,
            &format!("σ={:.2}", m.sigmoid),
            mono_xs,
            color::CYAN,
        );
    });

    ui.add_space(6.0);
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Skor z",
                value: format!("{:.2}", m.z),
                accent: color::GOLD,
            },
            KpiItem {
                label: "ReLU(z)",
                value: format!("{:.2}", m.relu),
                accent: if m.relu > 0.0 { color::GREEN } else { color::RED },
            },
            KpiItem {
                label: "σ(z)",
                value: format!("{:.2}", m.sigmoid),
                accent: color::CYAN,
            },
        ],
    );

    ui.add_space(6.0);
    let x1_txt = format!("{:.1}", state.x1);
    slider_row(ui, "Input x1", &x1_txt, &mut state.x1, -3.0..=3.0, 0.5, 1);
    let x2_txt = format!("{:.1}", state.x2);
    slider_row(ui, "Input x2", &x2_txt, &mut state.x2, -3.0..=3.0, 0.5, 1);
    let w1_txt = format!("{:+.1}", state.w1);
    slider_row(ui, "Bobot w1", &w1_txt, &mut state.w1, -3.0..=3.0, 0.5, 1);
    let w2_txt = format!("{:+.1}", state.w2);
    slider_row(ui, "Bobot w2", &w2_txt, &mut state.w2, -3.0..=3.0, 0.5, 1);
    let b_txt = format!("{:+.1}", state.b);
    slider_row(ui, "Bias b", &b_txt, &mut state.b, -3.0..=3.0, 0.5, 1);
}

// ============================================================================
// LAB 2: SOFTMAX (3-bar horizontal Painter chart + gold top + Σ=100% + 3 sliders)
// ============================================================================

fn render_softmax(ui: &mut Ui, state: &mut SoftmaxState) {
    let m = compute_softmax(state);
    let mut top_idx = 0usize;
    for i in 1..3 {
        if m.probabilities[i] > m.probabilities[top_idx] {
            top_idx = i;
        }
    }

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);
        let h = 114.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let label_w = 52.0_f32;
        let pct_w = 46.0_f32;
        let bar_left = rect.left() + label_w;
        let bar_right = (rect.right() - pct_w).max(bar_left + 40.0);
        let bar_span = bar_right - bar_left;

        // Garis bantu 25%, 50%, 75%
        for frac in [0.25_f32, 0.5, 0.75] {
            let gx = bar_left + bar_span * frac;
            p.line_segment(
                [Pos2::new(gx, rect.top() + 4.0), Pos2::new(gx, rect.bottom() - 22.0)],
                Stroke::new(1.0, color::PANEL_INNER),
            );
        }

        let scores = [state.s1, state.s2, state.s3];
        let names = ["Kls 1", "Kls 2", "Kls 3"];
        let base_cols = [color::CYAN, color::PURPLE_LIGHT, color::GREEN];
        let row_h = 28.0_f32;
        let mono_sm = FontId::new(11.5, FontFamily::Monospace);

        for i in 0..3 {
            let is_top = i == top_idx;
            let y_top = rect.top() + 4.0 + i as f32 * row_h;
            let track = Rect::from_min_max(
                Pos2::new(bar_left, y_top + 2.0),
                Pos2::new(bar_right, y_top + 22.0),
            );
            let bar_col = if is_top { color::GOLD } else { base_cols[i] };

            let left_txt = if is_top {
                format!("★{}", names[i])
            } else {
                names[i].to_string()
            };
            paint_text(
                &p,
                Pos2::new(rect.left() + 2.0, track.center().y),
                Align2::LEFT_CENTER,
                &left_txt,
                mono_sm.clone(),
                if is_top { color::GOLD } else { color::CREAM },
            );

            p.rect_filled(track, 0.0, color::DUNGEON);
            let prob = m.probabilities[i].clamp(0.0, 1.0) as f32;
            let fill_w = (track.width() * prob).max(if prob > 0.0 { 3.0 } else { 0.0 });
            if fill_w >= 2.0 {
                let fill_rect = Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
                p.rect_filled(fill_rect, 0.0, bar_col);
                p.rect_filled(
                    Rect::from_min_size(fill_rect.min, Vec2::new(fill_rect.width(), 3.0)),
                    0.0,
                    add_rgb(bar_col, 34),
                );
            }
            p.rect_stroke(
                track,
                0.0,
                Stroke::new(
                    if is_top { 2.0 } else { 1.0 },
                    if is_top { color::GOLD } else { color::BORDER_LIGHT },
                ),
                StrokeKind::Inside,
            );

            // Skor mentah di dalam ujung kiri batang bila cukup ruang
            if track.width() >= 70.0 {
                paint_text(
                    &p,
                    Pos2::new(track.left() + 5.0, track.center().y),
                    Align2::LEFT_CENTER,
                    &format!("s={:.1}", scores[i]),
                    FontId::new(10.0, FontFamily::Monospace),
                    color::CREAM,
                );
            }

            paint_text(
                &p,
                Pos2::new(rect.right() - 2.0, track.center().y),
                Align2::RIGHT_CENTER,
                &format!("{:.0}%", m.probabilities[i] * 100.0),
                mono_sm.clone(),
                if is_top { color::GOLD } else { color::CREAM },
            );
        }

        // Lencana Σ = 100% di kaki kanvas
        let badge_rect = Rect::from_min_max(
            Pos2::new(rect.left(), rect.bottom() - 20.0),
            Pos2::new(rect.right(), rect.bottom()),
        );
        p.rect_filled(badge_rect, 0.0, color::GREEN_BOX_BG);
        p.rect_stroke(badge_rect, 0.0, Stroke::new(1.0, color::GREEN), StrokeKind::Inside);
        paint_text(
            &p,
            badge_rect.center(),
            Align2::CENTER_CENTER,
            &format!("Σ = {:.0}%  (Total = {:.2})", m.sum * 100.0, m.sum),
            FontId::new(11.0, FontFamily::Monospace),
            color::GREEN,
        );
    });

    ui.add_space(6.0);
    let s1_txt = format!("{:.1}", state.s1);
    slider_row(ui, "Skor Kelas 1 (s1)", &s1_txt, &mut state.s1, -3.0..=5.0, 0.5, 1);
    let s2_txt = format!("{:.1}", state.s2);
    slider_row(ui, "Skor Kelas 2 (s2)", &s2_txt, &mut state.s2, -3.0..=5.0, 0.5, 1);
    let s3_txt = format!("{:.1}", state.s3);
    slider_row(ui, "Skor Kelas 3 (s3)", &s3_txt, &mut state.s3, -3.0..=5.0, 0.5, 1);
}

// ============================================================================
// LAB 3: QUANT (8x8 QUANT_SPRITE_RGB + 4 bit chips + sliders + Flash/RAM bars)
// ============================================================================

fn render_quant(ui: &mut Ui, state: &mut QuantState, params: Option<&ParamMap>) {
    let m = compute_quant(state, params);

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);
        let sprite_side = ((w - 28.0) * 0.5).clamp(64.0, 104.0);
        let canvas_h = sprite_side + 22.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, canvas_h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let gap = 16.0_f32;
        let pair_w = sprite_side * 2.0 + gap;
        let start_x = rect.center().x - pair_w * 0.5;
        let left_sq = Rect::from_min_size(Pos2::new(start_x, rect.top()), Vec2::splat(sprite_side));
        let right_sq = Rect::from_min_size(
            Pos2::new(start_x + sprite_side + gap, rect.top()),
            Vec2::splat(sprite_side),
        );

        paint_pixel_grid_8x8(&p, left_sq, &QUANT_SPRITE_RGB);
        paint_pixel_grid_8x8(&p, right_sq, &m.sprite_rgb);

        // Panah kecil di tengah antara sprite asli dan terkuantisasi
        paint_text(
            &p,
            Pos2::new(left_sq.right() + gap * 0.5, left_sq.center().y),
            Align2::CENTER_CENTER,
            "→",
            FontId::new(14.0, FontFamily::Monospace),
            color::GOLD,
        );

        let cap_font = FontId::new(10.5, FontFamily::Monospace);
        paint_text(
            &p,
            Pos2::new(left_sq.center().x, left_sq.bottom() + 11.0),
            Align2::CENTER_CENTER,
            "Asli 32-bit",
            cap_font.clone(),
            color::MUTED,
        );
        paint_text(
            &p,
            Pos2::new(right_sq.center().x, right_sq.bottom() + 11.0),
            Align2::CENTER_CENTER,
            &format!("{}b ({} B/p)", state.bits.as_u8(), format_compact_num(m.bytes_per_param)),
            cap_font,
            if m.fits_flash { color::GREEN } else { color::GOLD },
        );
    });

    ui.add_space(6.0);
    ui.add(egui::Label::new(theme::vt_text("Presisi Bit Bobot:", 17.5, color::CREAM)).wrap());
    ui.add_space(2.0);

    let bit_buttons: Vec<(&str, Color32, Color32, Color32)> = QuantBits::ALL_DESC
        .iter()
        .map(|&bits| {
            let label = match bits {
                QuantBits::B32 => "32b",
                QuantBits::B16 => "16b",
                QuantBits::B8 => "8b",
                QuantBits::B4 => "4b",
            };
            let active = state.bits == bits;
            if active {
                (label, color::GREEN, color::ABYSS, color::CREAM)
            } else {
                (label, color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
            }
        })
        .collect();
    if let Some(idx) = equal_button_row(ui, &bit_buttons) {
        if let Some(&chosen) = QuantBits::ALL_DESC.get(idx) {
            state.bits = chosen;
        }
    }

    ui.add_space(6.0);
    let params_txt = format!("{:.0}K", state.parameter_count / 1000.0);
    slider_row(
        ui,
        "Jumlah Parameter",
        &params_txt,
        &mut state.parameter_count,
        20_000.0..=200_000.0,
        10_000.0,
        0,
    );
    let arena_txt = format!("{:.0} KB", state.arena_kb);
    slider_row(
        ui,
        "Arena Aktivasi RAM",
        &arena_txt,
        &mut state.arena_kb,
        16.0..=180.0,
        8.0,
        0,
    );

    // Hitung ulang setelah slider/chip diubah agar bar langsung sinkron
    let m = compute_quant(state, params);
    ui.add_space(4.0);

    let flash_ratio = (m.size_kb / m.flash_limit_kb.max(1.0)).clamp(0.0, 1.0) as f32;
    let flash_col = if m.fits_flash { color::GREEN } else { color::RED };
    let flash_raw_pct = (m.size_kb / m.flash_limit_kb.max(1.0)) * 100.0;
    let flash_bar_lbl = if m.fits_flash {
        format!("{:.0}%", flash_raw_pct)
    } else {
        format!("PENUH {:.0}%", flash_raw_pct)
    };
    sprites::icon_label(
        ui,
        if m.fits_flash { UiIcon::Check } else { UiIcon::Cross },
        &format!(
            "FLASH: {} / {} KB (1 KB = 1000 B)",
            format_compact_num(m.size_kb),
            format_compact_num(m.flash_limit_kb)
        ),
        17.5,
        flash_col,
    );
    theme::colored_bar(ui, flash_ratio, flash_col, &flash_bar_lbl);

    ui.add_space(4.0);
    let ram_ratio = (state.arena_kb / m.ram_limit_kb.max(1.0)).clamp(0.0, 1.0) as f32;
    let ram_col = if m.fits_ram { color::GREEN } else { color::RED };
    let ram_raw_pct = (state.arena_kb / m.ram_limit_kb.max(1.0)) * 100.0;
    let ram_bar_lbl = if m.fits_ram {
        format!("{:.0}%", ram_raw_pct)
    } else {
        format!("PENUH {:.0}%", ram_raw_pct)
    };
    sprites::icon_label(
        ui,
        if m.fits_ram { UiIcon::Check } else { UiIcon::Cross },
        &format!(
            "RAM ARENA: {:.0} / {:.0} KB",
            state.arena_kb, m.ram_limit_kb
        ),
        17.5,
        ram_col,
    );
    theme::colored_bar(ui, ram_ratio, ram_col, &ram_bar_lbl);
}

// ============================================================================
// LAB 4: LATENCY (4-segment stacked horizontal Painter bar + dashed red limit)
// ============================================================================

fn render_latency(ui: &mut Ui, state: &mut LatencyState, params: Option<&ParamMap>) {
    let m = compute_latency(state, params);

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);
        let h = 84.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let bar_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 2.0, rect.top() + 24.0),
            Pos2::new(rect.right() - 2.0, rect.top() + 56.0),
        );
        p.rect_filled(bar_rect, 0.0, color::DUNGEON);

        let scale = m.scale_max_ms.max(1.0);
        let segments = [
            ("Aku", state.akuisisi_ms, color::CYAN),
            ("Pra", state.prapemrosesan_ms, color::PURPLE_LIGHT),
            ("Inf", state.inferensi_ms, color::GOLD),
            ("Krm", state.pengiriman_ms, color::ORANGE),
        ];

        let mut cursor_x = bar_rect.left();
        for &(_, ms, col) in &segments {
            let seg_w = ((ms / scale) as f32 * bar_rect.width()).max(0.0);
            if seg_w >= 1.0 {
                let seg_r = Rect::from_min_max(
                    Pos2::new(cursor_x, bar_rect.top() + 1.0),
                    Pos2::new((cursor_x + seg_w).min(bar_rect.right()), bar_rect.bottom() - 1.0),
                );
                p.rect_filled(seg_r, 0.0, col);
                p.rect_filled(
                    Rect::from_min_size(seg_r.min, Vec2::new(seg_r.width(), 3.0)),
                    0.0,
                    add_rgb(col, 32),
                );
                if seg_r.width() >= 24.0 {
                    paint_text(
                        &p,
                        seg_r.center(),
                        Align2::CENTER_CENTER,
                        &format!("{:.0}", ms),
                        FontId::new(10.5, FontFamily::Monospace),
                        color::ABYSS,
                    );
                }
                cursor_x = seg_r.right();
            }
        }

        p.rect_stroke(
            bar_rect,
            0.0,
            Stroke::new(
                1.5,
                if m.within_budget {
                    color::GREEN
                } else {
                    color::RED
                },
            ),
            StrokeKind::Inside,
        );

        // Garis batas waktu merah putus-putus
        let limit_x = bar_rect.left()
            + ((m.limit_ms / scale).clamp(0.02, 0.98) as f32) * bar_rect.width();
        paint_dashed_line(
            &p,
            Pos2::new(limit_x, rect.top() + 16.0),
            Pos2::new(limit_x, bar_rect.bottom() + 8.0),
            Stroke::new(2.0, color::RED),
            5.0,
            3.0,
        );
        let tag_x = limit_x.clamp(rect.left() + 44.0, rect.right() - 44.0);
        paint_text(
            &p,
            Pos2::new(tag_x, rect.top() + 8.0),
            Align2::CENTER_CENTER,
            &format!("Batas {:.0} ms", m.limit_ms),
            FontId::new(10.5, FontFamily::Monospace),
            color::RED,
        );

        // Status total di bawah batang
        let status_col = if m.within_budget {
            color::GREEN
        } else {
            color::RED
        };
        let status_txt = if m.within_budget {
            format!(
                "Total {:.0} ms ≤ {:.0} ms (Sisa {:.0} ms)",
                m.total_ms, m.limit_ms, m.delta_ms
            )
        } else {
            format!(
                "Total {:.0} ms > {:.0} ms (Lewat +{:.0} ms)",
                m.total_ms, m.limit_ms, m.delta_ms
            )
        };
        paint_text(
            &p,
            Pos2::new(rect.center().x, rect.bottom() - 8.0),
            Align2::CENTER_CENTER,
            &status_txt,
            FontId::new(11.0, FontFamily::Monospace),
            status_col,
        );

        ui.add_space(4.0);
        paint_legend_items(
            ui,
            &[
                ("Akuisisi", color::CYAN),
                ("Praproses", color::PURPLE_LIGHT),
                ("Inferensi", color::GOLD),
                ("Kirim", color::ORANGE),
            ],
        );
    });

    ui.add_space(6.0);
    let aku_txt = format!("{:.0} ms", state.akuisisi_ms);
    slider_row(ui, "Akuisisi", &aku_txt, &mut state.akuisisi_ms, 5.0..=120.0, 5.0, 0);
    let pra_txt = format!("{:.0} ms", state.prapemrosesan_ms);
    slider_row(
        ui,
        "Praproses",
        &pra_txt,
        &mut state.prapemrosesan_ms,
        5.0..=120.0,
        5.0,
        0,
    );
    let inf_txt = format!("{:.0} ms", state.inferensi_ms);
    slider_row(ui, "Inferensi", &inf_txt, &mut state.inferensi_ms, 5.0..=120.0, 5.0, 0);
    let krm_txt = format!("{:.0} ms", state.pengiriman_ms);
    slider_row(ui, "Kirim", &krm_txt, &mut state.pengiriman_ms, 5.0..=120.0, 5.0, 0);
}

// ============================================================================
// LAB 5: EXP & LOG (Dual curves: e^x cyan + -ln(p) red + vertical penalty gauge)
// ============================================================================

fn render_exp_log(ui: &mut Ui, state: &mut ExpLogState) {
    let m = compute_exp_log(state);

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);
        let h = 132.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let gap = 8.0_f32;
        let half_w = ((w - gap) * 0.5).max(76.0);
        let left_box = Rect::from_min_size(rect.min, Vec2::new(half_w, h));
        let right_box = Rect::from_min_size(Pos2::new(rect.left() + half_w + gap, rect.top()), Vec2::new(w - half_w - gap, h));

        let title_font = FontId::new(10.5, FontFamily::Monospace);
        let tick_font = FontId::new(9.5, FontFamily::Monospace);

        // --- KIRI: Kurva e^x (cyan) ---
        p.rect_filled(left_box, 0.0, color::DUNGEON);
        p.rect_stroke(left_box, 0.0, Stroke::new(1.0, color::BORDER_LIGHT), StrokeKind::Inside);
        paint_text(
            &p,
            Pos2::new(left_box.center().x, left_box.top() + 9.0),
            Align2::CENTER_CENTER,
            "Kurva e^x > 0",
            title_font.clone(),
            color::CYAN,
        );
        let exp_plot = Rect::from_min_max(
            Pos2::new(left_box.left() + 8.0, left_box.top() + 20.0),
            Pos2::new(left_box.right() - 8.0, left_box.bottom() - 18.0),
        );
        let map_exp = |x: f64, y: f64| -> Pos2 {
            let tx = ((x + 3.0) / 6.0).clamp(0.0, 1.0) as f32;
            let ty = (y / 21.0).clamp(0.0, 1.0) as f32;
            Pos2::new(
                exp_plot.left() + tx * exp_plot.width(),
                exp_plot.bottom() - ty * exp_plot.height(),
            )
        };
        // Sumbu x = 0 & garis dasar y = 0
        let x0_px = map_exp(0.0, 0.0).x;
        p.line_segment(
            [Pos2::new(x0_px, exp_plot.top()), Pos2::new(x0_px, exp_plot.bottom())],
            Stroke::new(1.0, color::PANEL_LIGHT),
        );
        p.line_segment(
            [exp_plot.left_bottom(), exp_plot.right_bottom()],
            Stroke::new(1.2, color::BORDER_LIGHT),
        );
        for seg in m.exp_curve.windows(2) {
            p.line_segment(
                [map_exp(seg[0].0, seg[0].1), map_exp(seg[1].0, seg[1].1)],
                Stroke::new(2.2, color::CYAN),
            );
        }
        let exp_dot = map_exp(state.exp_x, m.exp_val);
        p.circle_filled(exp_dot, 5.0, color::GOLD);
        p.circle_stroke(exp_dot, 5.0, Stroke::new(1.5, color::ABYSS));
        paint_text(
            &p,
            Pos2::new(left_box.center().x, left_box.bottom() - 8.0),
            Align2::CENTER_CENTER,
            &format!("e^({:.2})={:.2}", state.exp_x, m.exp_val),
            tick_font.clone(),
            color::CREAM,
        );

        // --- KANAN: Kurva -ln(p) (merah) + Pengukur penalti vertikal ---
        p.rect_filled(right_box, 0.0, color::DUNGEON);
        p.rect_stroke(right_box, 0.0, Stroke::new(1.0, color::BORDER_LIGHT), StrokeKind::Inside);
        paint_text(
            &p,
            Pos2::new(right_box.center().x, right_box.top() + 9.0),
            Align2::CENTER_CENTER,
            "Hukuman −ln(p)",
            title_font,
            color::RED,
        );
        let gauge_w = 10.0_f32;
        let log_plot = Rect::from_min_max(
            Pos2::new(right_box.left() + 8.0, right_box.top() + 20.0),
            Pos2::new((right_box.right() - gauge_w - 12.0).max(right_box.left() + 30.0), right_box.bottom() - 18.0),
        );
        let max_pen = 3.5_f64;
        let map_log = |pr: f64, y: f64| -> Pos2 {
            let tx = (pr / 1.0).clamp(0.0, 1.0) as f32;
            let ty = (y / max_pen).clamp(0.0, 1.0) as f32;
            Pos2::new(
                log_plot.left() + tx * log_plot.width(),
                log_plot.bottom() - ty * log_plot.height(),
            )
        };
        // Garis ambang ledakan y = 2.0
        let y2_px = map_log(0.5, 2.0).y;
        paint_dashed_line(
            &p,
            Pos2::new(log_plot.left(), y2_px),
            Pos2::new(log_plot.right(), y2_px),
            Stroke::new(1.2, color::GOLD),
            4.0,
            3.0,
        );
        p.line_segment(
            [log_plot.left_bottom(), log_plot.right_bottom()],
            Stroke::new(1.2, color::BORDER_LIGHT),
        );
        for seg in m.neg_log_curve.windows(2) {
            p.line_segment(
                [map_log(seg[0].0, seg[0].1), map_log(seg[1].0, seg[1].1)],
                Stroke::new(2.2, color::RED),
            );
        }
        let pen_col = if m.neg_log_p >= 2.0 {
            color::RED
        } else if m.neg_log_p <= 0.3 {
            color::GREEN
        } else {
            color::GOLD
        };
        let log_dot = map_log(state.log_p, m.neg_log_p);
        p.circle_filled(log_dot, 5.0, pen_col);
        p.circle_stroke(log_dot, 5.0, Stroke::new(1.5, color::ABYSS));

        // Pengukur vertikal ledakan penalti di sisi kanan plot
        let gauge_rect = Rect::from_min_max(
            Pos2::new(right_box.right() - gauge_w - 6.0, log_plot.top()),
            Pos2::new(right_box.right() - 6.0, log_plot.bottom()),
        );
        p.rect_filled(gauge_rect, 0.0, color::ABYSS);
        let fill_frac = (m.neg_log_p / max_pen).clamp(0.0, 1.0) as f32;
        let fill_h = gauge_rect.height() * fill_frac;
        if fill_h >= 1.0 {
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(gauge_rect.left() + 1.0, gauge_rect.bottom() - fill_h),
                    Pos2::new(gauge_rect.right() - 1.0, gauge_rect.bottom() - 1.0),
                ),
                0.0,
                pen_col,
            );
        }
        p.rect_stroke(gauge_rect, 0.0, Stroke::new(1.0, color::BORDER_LIGHT), StrokeKind::Inside);

        paint_text(
            &p,
            Pos2::new(right_box.center().x, right_box.bottom() - 8.0),
            Align2::CENTER_CENTER,
            &format!("−ln({:.2})={:.2}", state.log_p, m.neg_log_p),
            tick_font,
            pen_col,
        );
    });

    ui.add_space(6.0);
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Nilai e^x",
                value: format!("{:.2}", m.exp_val),
                accent: color::CYAN,
            },
            KpiItem {
                label: "Hukuman −ln(p)",
                value: format!("{:.2}", m.neg_log_p),
                accent: if m.neg_log_p >= 2.0 {
                    color::RED
                } else if m.neg_log_p <= 0.3 {
                    color::GREEN
                } else {
                    color::GOLD
                },
            },
        ],
    );

    ui.add_space(6.0);
    let x_txt = format!("{:.2}", state.exp_x);
    slider_row(ui, "Nilai x (untuk e^x)", &x_txt, &mut state.exp_x, -3.0..=3.0, 0.25, 2);
    let p_txt = format!("{:.2}", state.log_p);
    slider_row(
        ui,
        "Peluang benar p",
        &p_txt,
        &mut state.log_p,
        0.05..=0.99,
        0.02,
        2,
    );
}

// ============================================================================
// LAB 6: SVD (Side-by-side 8x8 Original vs Rank-k heatmaps + Energy/Savings KPIs)
// ============================================================================

fn render_svd(ui: &mut Ui, state: &mut SvdState) {
    let m = compute_svd(state);

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);
        let grid_side = ((w - 28.0) * 0.5).clamp(64.0, 108.0);
        let canvas_h = grid_side + 22.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, canvas_h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let gap = 16.0_f32;
        let pair_w = grid_side * 2.0 + gap;
        let start_x = rect.center().x - pair_w * 0.5;
        let orig_sq = Rect::from_min_size(Pos2::new(start_x, rect.top()), Vec2::splat(grid_side));
        let recon_sq = Rect::from_min_size(
            Pos2::new(start_x + grid_side + gap, rect.top()),
            Vec2::splat(grid_side),
        );

        paint_pixel_grid_8x8(&p, orig_sq, &m.original_rgb_grid);
        paint_pixel_grid_8x8(&p, recon_sq, &m.rgb_grid);

        paint_text(
            &p,
            Pos2::new(orig_sq.right() + gap * 0.5, orig_sq.center().y),
            Align2::CENTER_CENTER,
            "≈",
            FontId::new(15.0, FontFamily::Monospace),
            color::GOLD,
        );

        let cap_font = FontId::new(10.5, FontFamily::Monospace);
        paint_text(
            &p,
            Pos2::new(orig_sq.center().x, orig_sq.bottom() + 11.0),
            Align2::CENTER_CENTER,
            "Asli (64 angka)",
            cap_font.clone(),
            color::MUTED,
        );
        paint_text(
            &p,
            Pos2::new(recon_sq.center().x, recon_sq.bottom() + 11.0),
            Align2::CENTER_CENTER,
            &format!("Rank k={} ({})", m.rank, m.stored_nums),
            cap_font,
            color::CYAN,
        );
    });

    ui.add_space(6.0);
    let savings_txt = if m.savings_pct >= 0 {
        format!("{}%", m.savings_pct)
    } else {
        format!("{}% (boros)", m.savings_pct)
    };
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Energi Terjaga",
                value: format!("{}%", m.energy_pct),
                accent: if m.energy_pct >= 85 {
                    color::GREEN
                } else if m.energy_pct >= 70 {
                    color::GOLD
                } else {
                    color::RED
                },
            },
            KpiItem {
                label: "Hemat Simpan",
                value: savings_txt,
                accent: if m.savings_pct > 0 {
                    color::CYAN
                } else {
                    color::RED
                },
            },
        ],
    );

    ui.add_space(6.0);
    let mut rank_f = state.rank as f64;
    let rank_txt = format!("k = {}", state.rank);
    if slider_row(ui, "Pilih Rank k", &rank_txt, &mut rank_f, 1.0..=5.0, 1.0, 0) {
        state.rank = js_round(rank_f).clamp(1.0, 5.0) as usize;
    }

    let rank_chips: Vec<(&str, Color32, Color32, Color32)> = [
        (1usize, "k=1"),
        (2, "k=2"),
        (3, "k=3"),
        (4, "k=4"),
        (5, "k=5"),
    ]
    .iter()
    .map(|&(r, lbl)| {
        if state.rank == r {
            (lbl, color::GREEN, color::ABYSS, color::CREAM)
        } else {
            (lbl, color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
        }
    })
    .collect();
    if let Some(idx) = equal_button_row(ui, &rank_chips) {
        state.rank = (idx + 1).clamp(1, 5);
    }
}

// ============================================================================
// LAB 7: GRADIENT DESCENT (Parabola + dashed trail + ball + η + 3 action buttons)
// ============================================================================

fn render_gradient(ui: &mut Ui, state: &mut GradientState, params: Option<&ParamMap>) {
    let m = compute_gradient(state, params);

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);
        let h = 142.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let plot = Rect::from_min_max(
            Pos2::new(rect.left() + 10.0, rect.top() + 18.0),
            Pos2::new(rect.right() - 10.0, rect.bottom() - 20.0),
        );
        p.rect_filled(plot, 0.0, color::DUNGEON);

        let map_pt = |offset: f64, loss: f64| -> Pos2 {
            let tx = ((offset.clamp(-5.2, 5.2) + 5.2) / 10.4) as f32;
            let ty = (loss.clamp(0.0, 26.0) / 26.0) as f32;
            Pos2::new(
                plot.left() + tx * plot.width(),
                plot.bottom() - ty * plot.height(),
            )
        };

        // Garis bantu horizontal
        for lv in [6.0_f64, 12.0, 18.0] {
            let py = map_pt(0.0, lv).y;
            p.line_segment(
                [Pos2::new(plot.left(), py), Pos2::new(plot.right(), py)],
                Stroke::new(1.0, color::PANEL_INNER),
            );
        }

        // Sumbu dasar lembah w* (offset = 0)
        let valley_pos = map_pt(0.0, 0.0);
        paint_dashed_line(
            &p,
            Pos2::new(valley_pos.x, plot.top()),
            Pos2::new(valley_pos.x, plot.bottom()),
            Stroke::new(1.2, color::GREEN),
            4.0,
            3.0,
        );

        // Parabola L(w) = (w - w*)^2
        for seg in m.parabola_points.windows(2) {
            p.line_segment(
                [map_pt(seg[0].0, seg[0].1), map_pt(seg[1].0, seg[1].1)],
                Stroke::new(2.2, color::CYAN),
            );
        }

        // Bintang di dasar lembah
        p.circle_filled(valley_pos, 3.5, color::GREEN);

        // Jejak turun putus-putus
        let trail_pts: Vec<Pos2> = state
            .history
            .iter()
            .map(|&w_val| {
                let off = w_val - m.target_w;
                map_pt(off, off * off)
            })
            .collect();
        for pair in trail_pts.windows(2) {
            paint_dashed_line(
                &p,
                pair[0],
                pair[1],
                Stroke::new(1.6, color::GOLD),
                4.0,
                3.0,
            );
        }
        for &pt in trail_pts.iter().take(trail_pts.len().saturating_sub(1)) {
            p.circle_filled(pt, 2.8, dim_alpha(color::GOLD, 180));
        }

        // Bola aktif (hijau lembah / merah divergen / emas berjalan)
        let ball_col = if m.diverged {
            color::RED
        } else if m.reached_valley {
            color::GREEN
        } else {
            color::GOLD
        };
        let cur_off = m.current_w - m.target_w;
        let ball_pos = map_pt(cur_off, cur_off * cur_off);
        p.circle_filled(ball_pos, 6.5, ball_col);
        p.circle_stroke(ball_pos, 6.5, Stroke::new(1.8, color::ABYSS));
        p.circle_stroke(ball_pos, 9.5, Stroke::new(1.2, dim_alpha(ball_col, 160)));

        p.rect_stroke(plot, 0.0, Stroke::new(1.0, color::BORDER_LIGHT), StrokeKind::Inside);

        // Status atas & label dasar lembah
        let status_txt = if m.diverged {
            "DIVERGEN! Bola memantul keluar"
        } else if m.reached_valley {
            "TIBA DI DASAR LEMBAH!"
        } else {
            "L(w) = (w − w*)²"
        };
        paint_text(
            &p,
            Pos2::new(rect.center().x, rect.top() + 8.0),
            Align2::CENTER_CENTER,
            status_txt,
            FontId::new(10.5, FontFamily::Monospace),
            ball_col,
        );
        paint_text(
            &p,
            Pos2::new(valley_pos.x, rect.bottom() - 9.0),
            Align2::CENTER_CENTER,
            &format!("w* = {}", format_compact_num(m.target_w)),
            FontId::new(10.5, FontFamily::Monospace),
            color::GREEN,
        );
    });

    ui.add_space(6.0);
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Posisi w",
                value: format!("{:.2}", m.current_w),
                accent: color::CYAN,
            },
            KpiItem {
                label: "Loss L(w)",
                value: format!("{:.2}", m.loss),
                accent: if m.diverged {
                    color::RED
                } else if m.reached_valley {
                    color::GREEN
                } else {
                    color::GOLD
                },
            },
            KpiItem {
                label: "Langkah",
                value: format!("{}", m.step_count),
                accent: color::CREAM,
            },
        ],
    );

    ui.add_space(6.0);
    let lr_txt = format!("{:.2}", state.lr);
    slider_row(ui, "Learning Rate (η)", &lr_txt, &mut state.lr, 0.02..=1.20, 0.02, 2);

    ui.add_space(4.0);
    let actions = [
        ("1 Langkah", color::PANEL_INNER, color::CREAM, color::CYAN),
        ("Auto 10", color::GREEN_DARK, color::CREAM, color::CREAM),
        ("Reset", color::DUNGEON, color::GOLD, color::BORDER_LIGHT),
    ];
    if let Some(idx) = equal_button_row(ui, &actions) {
        match idx {
            0 => step_gradient(state, params, 1),
            1 => step_gradient(state, params, 10),
            _ => reset_gradient(state, params),
        }
    }
}

// ============================================================================
// LAB 8: OVERFIT (10-epoch Train vs Val + Early-Stop + 5 L1/L2 weight bars)
// ============================================================================

fn render_overfit(ui: &mut Ui, state: &mut OverfitState) {
    let m = compute_overfit(state);

    lab_canvas_frame(ui, |ui| {
        let w = ui.available_width().max(160.0);

        // --- Grafik 1: Kurva Train vs Val (10 epoch) ---
        let h_curve = 124.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h_curve), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let plot = Rect::from_min_max(
            Pos2::new(rect.left() + 26.0, rect.top() + 14.0),
            Pos2::new(rect.right() - 8.0, rect.bottom() - 18.0),
        );
        p.rect_filled(plot, 0.0, color::DUNGEON);

        let max_y = 1.4_f64;
        let map_ep = |ep: usize, loss: f64| -> Pos2 {
            let tx = (ep as f32) / 9.0;
            let ty = (loss / max_y).clamp(0.0, 1.0) as f32;
            Pos2::new(
                plot.left() + tx * plot.width(),
                plot.bottom() - ty * plot.height(),
            )
        };

        let tick_font = FontId::new(9.5, FontFamily::Monospace);
        for &yv in &[0.0_f64, 0.7, 1.4] {
            let py = map_ep(0, yv).y;
            p.line_segment(
                [Pos2::new(plot.left(), py), Pos2::new(plot.right(), py)],
                Stroke::new(1.0, color::PANEL_INNER),
            );
            paint_text(
                &p,
                Pos2::new(plot.left() - 4.0, py),
                Align2::RIGHT_CENTER,
                &format!("{yv:.1}"),
                tick_font.clone(),
                color::MUTED,
            );
        }

        // Garis Early-Stop di epoch 5 (indeks 5)
        let es_x = map_ep(m.optimal_epoch_idx, 0.0).x;
        let es_col = if state.early_stop_on {
            color::GREEN
        } else {
            color::MUTED
        };
        paint_dashed_line(
            &p,
            Pos2::new(es_x, plot.top()),
            Pos2::new(es_x, plot.bottom()),
            Stroke::new(if state.early_stop_on { 2.0 } else { 1.2 }, es_col),
            4.0,
            3.0,
        );
        paint_text(
            &p,
            Pos2::new(es_x, rect.top() + 7.0),
            Align2::CENTER_CENTER,
            "Early Stop (Ep 5)",
            tick_font.clone(),
            es_col,
        );

        let val_col = if m.gap > 0.15 || m.val_loss > 0.38 {
            color::RED
        } else {
            color::GOLD
        };

        for ep in 0..9 {
            p.line_segment(
                [
                    map_ep(ep, m.train_curve[ep]),
                    map_ep(ep + 1, m.train_curve[ep + 1]),
                ],
                Stroke::new(2.2, color::CYAN),
            );
            p.line_segment(
                [
                    map_ep(ep, m.val_curve[ep]),
                    map_ep(ep + 1, m.val_curve[ep + 1]),
                ],
                Stroke::new(2.2, val_col),
            );
        }
        for ep in 0..10 {
            p.circle_filled(map_ep(ep, m.train_curve[ep]), 2.6, color::CYAN);
            p.circle_filled(map_ep(ep, m.val_curve[ep]), 2.6, val_col);
        }

        p.rect_stroke(plot, 0.0, Stroke::new(1.0, color::BORDER_LIGHT), StrokeKind::Inside);
        paint_text(
            &p,
            Pos2::new(plot.left(), rect.bottom() - 8.0),
            Align2::LEFT_CENTER,
            "Ep 1",
            tick_font.clone(),
            color::MUTED,
        );
        paint_text(
            &p,
            Pos2::new(plot.right(), rect.bottom() - 8.0),
            Align2::RIGHT_CENTER,
            "Ep 10",
            tick_font,
            color::MUTED,
        );

        ui.add_space(4.0);
        paint_legend_items(ui, &[("Train Loss", color::CYAN), ("Val Loss", val_col)]);

        // --- Grafik 2: 5 Batang Penyusutan Bobot (L1 / L2) ---
        ui.add_space(6.0);
        let h_wt = 64.0_f32;
        let (wrect, _) = ui.allocate_exact_size(Vec2::new(w, h_wt), Sense::hover());
        let wp = ui.painter().with_clip_rect(ui.clip_rect().intersect(wrect));
        wp.rect_filled(wrect, 0.0, color::DUNGEON);
        wp.rect_stroke(wrect, 0.0, Stroke::new(1.0, color::BORDER_LIGHT), StrokeKind::Inside);

        paint_text(
            &wp,
            Pos2::new(wrect.left() + 6.0, wrect.top() + 8.0),
            Align2::LEFT_CENTER,
            match state.reg_type {
                RegType::None => "Bobot w1..w5 (Tanpa Penalti)",
                RegType::L1 => "Bobot w1..w5 (L1 -> Sparsity / Nol)",
                RegType::L2 => "Bobot w1..w5 (L2 -> Menyusut Halus)",
            },
            FontId::new(9.5, FontFamily::Monospace),
            color::MUTED,
        );

        const BASE_W: [f64; 5] = [1.0, 0.72, 0.45, 0.24, 0.12];
        let bar_col = match state.reg_type {
            RegType::None => color::GOLD,
            RegType::L1 => color::PURPLE_LIGHT,
            RegType::L2 => color::CYAN,
        };
        let area_top = wrect.top() + 18.0;
        let area_bot = wrect.bottom() - 14.0;
        let area_h = (area_bot - area_top).max(12.0);
        let slot_w = (wrect.width() - 12.0) / 5.0;

        for (i, &w_val) in m.weights.iter().enumerate() {
            let cx = wrect.left() + 6.0 + (i as f32 + 0.5) * slot_w;
            let bw = (slot_w * 0.56).clamp(14.0, 34.0);
            let ghost_h = (BASE_W[i] as f32) * area_h;
            let ghost_rect = Rect::from_min_max(
                Pos2::new(cx - bw * 0.5, area_bot - ghost_h),
                Pos2::new(cx + bw * 0.5, area_bot),
            );
            wp.rect_stroke(
                ghost_rect,
                0.0,
                Stroke::new(1.0, color::PANEL_LIGHT),
                StrokeKind::Inside,
            );

            let val_h = (w_val.clamp(0.0, 1.0) as f32) * area_h;
            if val_h >= 1.0 {
                let fill_r = Rect::from_min_max(
                    Pos2::new(cx - bw * 0.5, area_bot - val_h),
                    Pos2::new(cx + bw * 0.5, area_bot),
                );
                wp.rect_filled(fill_r, 0.0, bar_col);
            }
            paint_text(
                &wp,
                Pos2::new(cx, wrect.bottom() - 6.0),
                Align2::CENTER_CENTER,
                &format!("{w_val:.2}"),
                FontId::new(9.0, FontFamily::Monospace),
                if w_val <= 0.001 { color::MUTED } else { color::CREAM },
            );
        }
    });

    ui.add_space(6.0);
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Train Loss",
                value: format!("{:.2}", m.train_loss),
                accent: color::CYAN,
            },
            KpiItem {
                label: "Val Loss",
                value: format!("{:.2}", m.val_loss),
                accent: if m.val_loss <= 0.35 {
                    color::GREEN
                } else if m.val_loss <= 0.5 {
                    color::GOLD
                } else {
                    color::RED
                },
            },
            KpiItem {
                label: "Celah (Gap)",
                value: format!("{:.2}", m.gap),
                accent: if m.gap <= 0.15 {
                    color::GREEN
                } else {
                    color::RED
                },
            },
        ],
    );

    ui.add_space(6.0);
    let mut deg_f = f64::from(state.poly_deg);
    let deg_txt = format!("Derajat {}", state.poly_deg);
    if slider_row(
        ui,
        "Kompleksitas Polinomial",
        &deg_txt,
        &mut deg_f,
        1.0..=9.0,
        1.0,
        0,
    ) {
        state.poly_deg = js_round(deg_f).clamp(1.0, 9.0) as u32;
    }

    ui.add(egui::Label::new(theme::vt_text("Regularisasi Bobot:", 17.0, color::CREAM)).wrap());
    ui.add_space(2.0);
    let reg_modes = [
        (RegType::None, "Tanpa"),
        (RegType::L1, "L1"),
        (RegType::L2, "L2"),
    ];
    let reg_buttons: Vec<(&str, Color32, Color32, Color32)> = reg_modes
        .iter()
        .map(|&(rt, lbl)| {
            if state.reg_type == rt {
                (lbl, color::GREEN, color::ABYSS, color::CREAM)
            } else {
                (lbl, color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
            }
        })
        .collect();
    if let Some(idx) = equal_button_row(ui, &reg_buttons) {
        if let Some(&(rt, _)) = reg_modes.get(idx) {
            state.set_reg_type(rt);
        }
    }

    if state.reg_type != RegType::None {
        ui.add_space(4.0);
        let lam_txt = format!("λ = {:.1}", state.reg_lambda);
        slider_row(
            ui,
            "Kekuatan Penalti (λ)",
            &lam_txt,
            &mut state.reg_lambda,
            0.0..=1.0,
            0.1,
            1,
        );
    }

    ui.add_space(4.0);
    let drop_lbl = if state.dropout_on {
        "Dropout: ON"
    } else {
        "Dropout: OFF"
    };
    let es_lbl = if state.early_stop_on {
        "Early Stop: ON"
    } else {
        "Early Stop: OFF"
    };
    let toggles = [
        (
            drop_lbl,
            if state.dropout_on {
                color::GREEN
            } else {
                color::DUNGEON
            },
            if state.dropout_on {
                color::ABYSS
            } else {
                color::CREAM
            },
            if state.dropout_on {
                color::CREAM
            } else {
                color::BORDER_LIGHT
            },
        ),
        (
            es_lbl,
            if state.early_stop_on {
                color::GREEN
            } else {
                color::DUNGEON
            },
            if state.early_stop_on {
                color::ABYSS
            } else {
                color::CREAM
            },
            if state.early_stop_on {
                color::CREAM
            } else {
                color::BORDER_LIGHT
            },
        ),
    ];
    if let Some(idx) = equal_button_row(ui, &toggles) {
        if idx == 0 {
            state.dropout_on = !state.dropout_on;
        } else {
            state.early_stop_on = !state.early_stop_on;
        }
    }
}

// ============================================================================
// LAB 9: LORA (3 mode chips + rank r slider + 3-seg stacked VRAM bar + limit)
// ============================================================================

fn render_lora(ui: &mut Ui, state: &mut LoraState, params: Option<&ParamMap>) {
    let modes = [
        (LoraMode::Full, "Full 16b"),
        (LoraMode::Lora, "LoRA"),
        (LoraMode::Qlora, "QLoRA 4b"),
    ];
    let mode_buttons: Vec<(&str, Color32, Color32, Color32)> = modes
        .iter()
        .map(|&(md, lbl)| {
            if state.mode == md {
                (lbl, color::GREEN, color::ABYSS, color::CREAM)
            } else {
                (lbl, color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
            }
        })
        .collect();
    if let Some(idx) = equal_button_row(ui, &mode_buttons) {
        if let Some(&(md, _)) = modes.get(idx) {
            state.mode = md;
        }
    }

    if state.mode != LoraMode::Full {
        ui.add_space(6.0);
        let mut rank_f = f64::from(state.rank);
        let rank_txt = format!("r = {}", state.rank);
        if slider_row(ui, "Rank Adapter LoRA (r)", &rank_txt, &mut rank_f, 2.0..=64.0, 2.0, 0) {
            state.rank = js_round(rank_f).clamp(2.0, 64.0) as u32;
        }
    }

    let m = compute_lora(state, params);
    ui.add_space(6.0);

    lab_canvas_frame(ui, |ui| {
        let f = motion::frame_ctx(ui.ctx());
        let now = current_motion_time(ui.ctx(), f);
        let w = ui.available_width().max(160.0);
        let h = 86.0_f32;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let pulse = if f.quality.is_minimal() {
            0.5_f32
        } else {
            if ui.is_rect_visible(rect) {
                motion::request_ambient_frame(ui.ctx());
            }
            let freq = if m.fits { 3.2_f32 } else { 5.4_f32 };
            ((now as f32) * freq).sin() * 0.5 + 0.5
        };

        let bar_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 2.0, rect.top() + 22.0),
            Pos2::new(rect.right() - 2.0, rect.top() + 54.0),
        );
        p.rect_filled(bar_rect, 0.0, color::DUNGEON);

        let scale_max = m.total_gb.max(m.vram_limit_gb * 1.45).max(12.0);
        let opt_col = if state.mode == LoraMode::Full {
            color::RED
        } else {
            color::ORANGE
        };
        let segs = [
            (m.base_gb, color::CYAN),
            (m.opt_grad_gb, opt_col),
            (m.adapter_gb, color::GREEN),
        ];

        let mut cursor_x = bar_rect.left();
        for &(gb, col) in &segs {
            let seg_w = ((gb / scale_max) as f32 * bar_rect.width()).max(0.0);
            if seg_w >= 1.5 {
                let seg_r = Rect::from_min_max(
                    Pos2::new(cursor_x, bar_rect.top() + 1.0),
                    Pos2::new((cursor_x + seg_w).min(bar_rect.right()), bar_rect.bottom() - 1.0),
                );
                p.rect_filled(seg_r, 0.0, col);
                p.rect_filled(
                    Rect::from_min_size(seg_r.min, Vec2::new(seg_r.width(), 3.0)),
                    0.0,
                    add_rgb(col, 32),
                );
                if seg_r.width() >= 28.0 {
                    paint_text(
                        &p,
                        seg_r.center(),
                        Align2::CENTER_CENTER,
                        &format!("{gb:.1}"),
                        FontId::new(10.0, FontFamily::Monospace),
                        color::ABYSS,
                    );
                }
                cursor_x = seg_r.right();
            }
        }

        let bar_border_col = if m.fits {
            if f.quality.is_minimal() {
                color::GREEN
            } else {
                add_rgb(color::GREEN, (pulse * 42.0).round() as u8)
            }
        } else if f.quality.is_minimal() {
            color::RED
        } else {
            add_rgb(color::RED, (pulse * 48.0).round() as u8)
        };
        p.rect_stroke(
            bar_rect,
            0.0,
            Stroke::new(if f.quality.is_minimal() { 1.5 } else { 2.0 }, bar_border_col),
            StrokeKind::Inside,
        );
        if !f.quality.is_minimal() {
            let glow_col = if m.fits { color::GREEN } else { color::RED };
            let halo_a = (45.0 + pulse * 105.0).round().clamp(0.0, 255.0) as u8;
            p.rect_stroke(
                bar_rect.expand(1.0),
                0.0,
                Stroke::new(1.0, dim_alpha(glow_col, halo_a)),
                StrokeKind::Inside,
            );
        }

        // Garis batas GPU VRAM putus-putus
        let lim_x = bar_rect.left()
            + ((m.vram_limit_gb / scale_max).clamp(0.05, 0.96) as f32) * bar_rect.width();
        paint_dashed_line(
            &p,
            Pos2::new(lim_x, rect.top() + 14.0),
            Pos2::new(lim_x, bar_rect.bottom() + 7.0),
            Stroke::new(2.0, color::GOLD),
            5.0,
            3.0,
        );
        let lim_tag_x = lim_x.clamp(rect.left() + 44.0, rect.right() - 44.0);
        paint_text(
            &p,
            Pos2::new(lim_tag_x, rect.top() + 7.0),
            Align2::CENTER_CENTER,
            &format!("GPU {} GB", format_compact_num(m.vram_limit_gb)),
            FontId::new(10.5, FontFamily::Monospace),
            color::GOLD,
        );

        let verdict_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 2.0, rect.bottom() - 20.0),
            Pos2::new(rect.right() - 2.0, rect.bottom() - 1.0),
        );
        let (verdict, v_col) = if m.fits {
            (
                format!(
                    "MUAT! {:.2} GB ≤ {} GB (Model 7B)",
                    m.total_gb,
                    format_compact_num(m.vram_limit_gb)
                ),
                color::GREEN,
            )
        } else {
            (
                format!(
                    "OOM! {:.2} GB > {} GB (Model 7B)",
                    m.total_gb,
                    format_compact_num(m.vram_limit_gb)
                ),
                color::RED,
            )
        };
        let v_bg_a = if f.quality.is_minimal() {
            28_u8
        } else if m.fits {
            (16.0 + pulse * 26.0).round().clamp(0.0, 255.0) as u8
        } else {
            (22.0 + pulse * 44.0).round().clamp(0.0, 255.0) as u8
        };
        let v_border_a = if f.quality.is_minimal() {
            165_u8
        } else {
            (125.0 + pulse * 130.0).round().clamp(0.0, 255.0) as u8
        };
        p.rect_filled(verdict_rect, 0.0, dim_alpha(v_col, v_bg_a));
        p.rect_stroke(
            verdict_rect,
            0.0,
            Stroke::new(1.5, dim_alpha(v_col, v_border_a)),
            StrokeKind::Inside,
        );
        paint_text(
            &p,
            verdict_rect.center(),
            Align2::CENTER_CENTER,
            &verdict,
            FontId::new(10.5, FontFamily::Monospace),
            v_col,
        );

        ui.add_space(4.0);
        let base_lbl = format!("Base {:.1}G", m.base_gb);
        let opt_lbl = format!("Opt+Grad {:.1}G", m.opt_grad_gb);
        let adp_lbl = format!("Adapter {:.2}G", m.adapter_gb);
        paint_legend_items(
            ui,
            &[
                (&base_lbl, color::CYAN),
                (&opt_lbl, opt_col),
                (&adp_lbl, color::GREEN),
            ],
        );
    });

    ui.add_space(6.0);
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Total VRAM",
                value: format!("{:.2} GB", m.total_gb),
                accent: if m.fits { color::GREEN } else { color::RED },
            },
            KpiItem {
                label: "Parameter Dilatih",
                value: format!("{:.2}%", m.trainable_pct),
                accent: if m.trainable_pct < 5.0 {
                    color::GREEN
                } else {
                    color::GOLD
                },
            },
        ],
    );
}

// ============================================================================
// LAB 10: RL GRID (4x4 Slime Gridworld + arrows + 20-ep sparkline + ε,γ + button)
// ============================================================================

fn render_rl_grid(ui: &mut Ui, state: &mut RlGridState) {
    let sim = compute_rl_grid(state);

    lab_canvas_frame(ui, |ui| {
        let f = motion::frame_ctx(ui.ctx());
        let now = current_motion_time(ui.ctx(), f);
        let w = ui.available_width().max(160.0);
        let grid_side = w.clamp(148.0, 204.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, grid_side), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        if !f.quality.is_minimal() && ui.is_rect_visible(rect) {
            motion::request_ambient_frame(ui.ctx());
        }

        let sq = Rect::from_center_size(rect.center(), Vec2::splat(grid_side));
        let cell = grid_side / 4.0;
        let arrow_font = FontId::new((cell * 0.42).clamp(13.0, 20.0), FontFamily::Monospace);
        let tag_font = FontId::new(9.5, FontFamily::Monospace);

        for r in 0..4 {
            for c in 0..4 {
                let cr = Rect::from_min_size(
                    Pos2::new(sq.left() + c as f32 * cell, sq.top() + r as f32 * cell),
                    Vec2::splat(cell),
                )
                .shrink(1.5);
                let policy = sim.best_actions[r][c];
                let q_val = sim.state_values[r][c];

                match policy {
                    RlCellPolicy::Treasure => {
                        p.rect_filled(cr, 0.0, color::GOLD_BOX_BG);
                        let (star_dy, border_col) = if f.quality.is_minimal() {
                            (0.0_f32, color::GOLD)
                        } else {
                            let pulse = ((now as f32) * 4.2).sin() * 0.5 + 0.5;
                            let glow_a = (14.0 + pulse * 28.0).round().clamp(0.0, 255.0) as u8;
                            p.rect_filled(cr.shrink(2.0), 0.0, dim_alpha(color::GOLD, glow_a));

                            // Cincin sorotan piksel emas berkedip di dalam sel bintang ★ +10.
                            let ring_r = cr.shrink(3.0);
                            if ring_r.width() >= 8.0 && ring_r.height() >= 8.0 {
                                let ring_a =
                                    (105.0 + pulse * 150.0).round().clamp(0.0, 255.0) as u8;
                                let ring_col = if pulse > 0.6 {
                                    dim_alpha(color::CREAM, ring_a)
                                } else {
                                    dim_alpha(color::GOLD, ring_a)
                                };
                                p.rect_stroke(
                                    ring_r,
                                    0.0,
                                    Stroke::new(1.5, ring_col),
                                    StrokeKind::Inside,
                                );
                                if pulse > 0.55 {
                                    let sparkle_col = dim_alpha(color::CREAM, ring_a);
                                    for corner in [
                                        Pos2::new(ring_r.left() + 2.0, ring_r.top() + 2.0),
                                        Pos2::new(ring_r.right() - 2.0, ring_r.top() + 2.0),
                                        Pos2::new(ring_r.left() + 2.0, ring_r.bottom() - 2.0),
                                        Pos2::new(ring_r.right() - 2.0, ring_r.bottom() - 2.0),
                                    ] {
                                        p.rect_filled(
                                            Rect::from_center_size(corner, Vec2::splat(2.0)),
                                            0.0,
                                            sparkle_col,
                                        );
                                    }
                                }
                            }
                            (
                                motion::pixel_snap(-pulse * 1.5),
                                add_rgb(color::GOLD, (pulse * 32.0).round() as u8),
                            )
                        };
                        p.rect_stroke(cr, 0.0, Stroke::new(2.0, border_col), StrokeKind::Inside);
                        paint_text(
                            &p,
                            cr.center() + Vec2::new(0.0, -5.0 + star_dy),
                            Align2::CENTER_CENTER,
                            "★",
                            arrow_font.clone(),
                            color::GOLD,
                        );
                        paint_text(
                            &p,
                            Pos2::new(cr.center().x, cr.bottom() - 7.0),
                            Align2::CENTER_CENTER,
                            "+10",
                            tag_font.clone(),
                            color::GOLD,
                        );
                    }
                    RlCellPolicy::Bait => {
                        p.rect_filled(cr, 0.0, Color32::from_rgb(0x28, 0x1e, 0x10));
                        p.rect_stroke(cr, 0.0, Stroke::new(1.5, color::ORANGE), StrokeKind::Inside);
                        // Koin piksel emas (tanpa emoji Unicode)
                        let coin_c = cr.center() + Vec2::new(0.0, -5.0);
                        p.circle_filled(coin_c, (cell * 0.17).clamp(5.0, 8.0), color::GOLD);
                        p.circle_stroke(
                            coin_c,
                            (cell * 0.17).clamp(5.0, 8.0),
                            Stroke::new(1.5, color::ORANGE),
                        );
                        paint_text(
                            &p,
                            Pos2::new(cr.center().x, cr.bottom() - 7.0),
                            Align2::CENTER_CENTER,
                            "+1.5",
                            tag_font.clone(),
                            color::ORANGE,
                        );
                    }
                    RlCellPolicy::Lava => {
                        p.rect_filled(cr, 0.0, color::RED_BOX_BG);
                        let (flame_dx, flame_dy, flame_col, lava_border) = if f.quality.is_minimal()
                        {
                            (0.0_f32, 0.0_f32, color::RED, color::RED)
                        } else {
                            let phase = (r * 4 + c) as f64 * 0.73;
                            let step = ((now * 8.0 + phase).floor().max(0.0) as u32) % 4;
                            let glow_a = match step {
                                0 => 24_u8,
                                1 => 38_u8,
                                2 => 54_u8,
                                _ => 30_u8,
                            };
                            // Pendar lava piksel hangat & bara di dalam sel -10.
                            let inner_lava = cr.shrink(2.0);
                            p.rect_filled(inner_lava, 0.0, dim_alpha(color::ORANGE, glow_a));
                            let base_strip_h = (inner_lava.height() * 0.28).clamp(4.0, 10.0);
                            p.rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(inner_lava.left(), inner_lava.bottom() - base_strip_h),
                                    inner_lava.right_bottom(),
                                ),
                                0.0,
                                dim_alpha(color::RED, glow_a.saturating_add(28)),
                            );

                            // 2 percikan bara piksel naik di sudut atas sel lava.
                            for e in 0..2u32 {
                                let frac =
                                    ((now * (0.85 + f64::from(e) * 0.35) + phase + f64::from(e) * 0.5)
                                        % 1.0) as f32;
                                let ex = motion::pixel_snap(
                                    cr.center().x + if e == 0 { -5.0 } else { 5.0 },
                                );
                                let ey = motion::pixel_snap(
                                    cr.center().y - 2.0 - frac * (cell * 0.30).max(6.0),
                                );
                                let ea = ((1.0 - frac) * 210.0).round().clamp(0.0, 255.0) as u8;
                                p.rect_filled(
                                    Rect::from_center_size(Pos2::new(ex, ey), Vec2::splat(2.0)),
                                    0.0,
                                    dim_alpha(if e == 0 { color::GOLD } else { color::ORANGE }, ea),
                                );
                            }

                            let dx = match step {
                                1 => 1.0,
                                3 => -1.0,
                                _ => 0.0,
                            };
                            let dy = if step == 2 { -1.5 } else { 0.0 };
                            let fcol = if step == 2 { color::ORANGE } else { color::RED };
                            let bcol = if step == 2 { color::ORANGE } else { color::RED };
                            (motion::pixel_snap(dx), motion::pixel_snap(dy), fcol, bcol)
                        };
                        p.rect_stroke(cr, 0.0, Stroke::new(1.5, lava_border), StrokeKind::Inside);
                        let icon_s = (cell * 0.36).clamp(11.0, 16.0);
                        let icon_r = Rect::from_center_size(
                            cr.center() + Vec2::new(flame_dx, -5.0 + flame_dy),
                            Vec2::splat(icon_s),
                        );
                        sprites::draw_ui_icon(&p, icon_r, UiIcon::Fire, flame_col);
                        paint_text(
                            &p,
                            Pos2::new(cr.center().x, cr.bottom() - 7.0),
                            Align2::CENTER_CENTER,
                            "-10",
                            tag_font.clone(),
                            color::RED,
                        );
                    }
                    RlCellPolicy::Up
                    | RlCellPolicy::Down
                    | RlCellPolicy::Left
                    | RlCellPolicy::Right => {
                        let heat = ((q_val.max(0.0)) / 10.0).clamp(0.0, 1.0) as f32;
                        let bg = Color32::from_rgb(
                            (22.0 - heat * 5.0).round() as u8,
                            (17.0 + heat * 36.0).round() as u8,
                            (43.0 - heat * 7.0).round() as u8,
                        );
                        p.rect_filled(cr, 0.0, bg);
                        let border_c = if r == 0 && c == 0 {
                            color::CYAN
                        } else {
                            color::BORDER_LIGHT
                        };
                        p.rect_stroke(cr, 0.0, Stroke::new(1.5, border_c), StrokeKind::Inside);

                        if r == 0 && c == 0 {
                            paint_text(
                                &p,
                                Pos2::new(cr.left() + 4.0, cr.top() + 7.0),
                                Align2::LEFT_CENTER,
                                "S",
                                tag_font.clone(),
                                color::CYAN,
                            );
                        }
                        paint_text(
                            &p,
                            cr.center(),
                            Align2::CENTER_CENTER,
                            policy.safe_symbol(),
                            arrow_font.clone(),
                            if heat > 0.35 {
                                color::GREEN
                            } else {
                                color::CREAM
                            },
                        );
                    }
                }
            }
        }

        // Sparkline 20 episode reward
        ui.add_space(6.0);
        let h_spark = 74.0_f32;
        let (srect, _) = ui.allocate_exact_size(Vec2::new(w, h_spark), Sense::hover());
        let sp = ui.painter().with_clip_rect(ui.clip_rect().intersect(srect));
        sp.rect_filled(srect, 0.0, color::DUNGEON);
        sp.rect_stroke(srect, 0.0, Stroke::new(1.0, color::BORDER_LIGHT), StrokeKind::Inside);

        paint_text(
            &sp,
            Pos2::new(srect.left() + 6.0, srect.top() + 8.0),
            Align2::LEFT_CENTER,
            &format!("Reward 20 Ep · Rata 5 akhir: {:+.1}", sim.avg_last5_reward),
            FontId::new(9.5, FontFamily::Monospace),
            color::CYAN,
        );

        let plot = Rect::from_min_max(
            Pos2::new(srect.left() + 8.0, srect.top() + 18.0),
            Pos2::new(srect.right() - 8.0, srect.bottom() - 8.0),
        );
        let zero_y = plot.center().y;
        paint_dashed_line(
            &sp,
            Pos2::new(plot.left(), zero_y),
            Pos2::new(plot.right(), zero_y),
            Stroke::new(1.0, color::BORDER_LIGHT),
            3.0,
            3.0,
        );

        let ep_count = sim.episode_rewards.len().max(2);
        let map_ep_pt = |idx: usize, reward: f64| -> Pos2 {
            let tx = idx as f32 / (ep_count - 1) as f32;
            let ty = ((reward.clamp(-12.0, 12.0) + 12.0) / 24.0) as f32;
            Pos2::new(
                plot.left() + tx * plot.width(),
                plot.bottom() - ty * plot.height(),
            )
        };
        let pts: Vec<Pos2> = sim
            .episode_rewards
            .iter()
            .enumerate()
            .map(|(i, &r)| map_ep_pt(i, r))
            .collect();
        for seg in pts.windows(2) {
            sp.line_segment([seg[0], seg[1]], Stroke::new(1.8, color::CYAN));
        }
        for (pt, &rew) in pts.iter().zip(sim.episode_rewards.iter()) {
            let dot_c = if rew >= 5.0 {
                color::GREEN
            } else if rew > 0.0 {
                color::GOLD
            } else {
                color::RED
            };
            sp.circle_filled(*pt, 2.8, dot_c);
        }
    });

    ui.add_space(6.0);
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Menang ★",
                value: format!("{}% ({})", sim.win_rate_pct, sim.wins),
                accent: if sim.win_rate_pct >= 60 {
                    color::GREEN
                } else {
                    color::GOLD
                },
            },
            KpiItem {
                label: "Umpan",
                value: format!("{}×", sim.bait_hits),
                accent: color::ORANGE,
            },
            KpiItem {
                label: "Lava",
                value: format!("{}×", sim.lava_hits),
                accent: if sim.lava_hits > 0 {
                    color::RED
                } else {
                    color::MUTED
                },
            },
        ],
    );

    ui.add_space(6.0);
    let mut eps = state.epsilon;
    let eps_txt = format!("{eps:.2}");
    if slider_row(ui, "Eksplorasi (ε)", &eps_txt, &mut eps, 0.0..=1.0, 0.05, 2)
        && (eps - state.epsilon).abs() > 1e-9
    {
        state.set_epsilon(eps);
    }

    let mut gamma = state.gamma;
    let gam_txt = format!("{gamma:.2}");
    if slider_row(ui, "Faktor Diskon (γ)", &gam_txt, &mut gamma, 0.10..=0.99, 0.05, 2)
        && (gamma - state.gamma).abs() > 1e-9
    {
        state.set_gamma(gamma);
    }

    ui.add_space(4.0);
    if theme::pixel_icon_button_full_width(
        ui,
        UiIcon::Play,
        "Jalankan 20 Episode",
        color::PANEL_INNER,
        color::GOLD,
    )
    .clicked()
    {
        state.run_episodes(20);
    }
}

// ============================================================================
// LAB 11: DIFFUSION (8x8 live denoised sword canvas + t=50->0 & CFG + badge)
// ============================================================================

fn render_diffusion(ui: &mut Ui, state: &mut DiffusionState) {
    let m = compute_diffusion(state);

    let (badge_txt, badge_bg, badge_col) = if state.timestep > 15 {
        ("KABUT NOISE TEBAL", color::RED_BOX_BG, color::RED)
    } else if state.timestep > 5 {
        ("DENOISING BERJALAN", color::GOLD_BOX_BG, color::GOLD)
    } else if state.cfg_scale < 5.0 {
        ("CFG LEMAH (PUDAR)", color::GOLD_BOX_BG, color::GOLD)
    } else if state.cfg_scale > 10.0 {
        ("CFG TERBAKAR!", color::RED_BOX_BG, color::RED)
    } else {
        ("PEDANG TAJAM & SEIMBANG", color::GREEN_BOX_BG, color::GREEN)
    };

    let is_sharp_balanced = badge_txt == "PEDANG TAJAM & SEIMBANG";
    let show_glint = state.timestep == 0 || is_sharp_balanced;

    lab_canvas_frame(ui, |ui| {
        let f = motion::frame_ctx(ui.ctx());
        let now = current_motion_time(ui.ctx(), f);
        let w = ui.available_width().max(160.0);
        let side = w.clamp(108.0, 148.0);
        let total_h = side + 30.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, total_h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let sq = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + side * 0.5),
            Vec2::splat(side),
        );
        paint_pixel_grid_8x8(&p, sq, &m.rgb_grid);

        // Sapuan kilau piksel diagonal krem/cyan melintasi kanvas pedang 8×8 saat denoised!
        if show_glint && !f.quality.is_minimal() && ui.is_rect_visible(rect) {
            motion::request_ambient_frame(ui.ctx());
            let sword_inner = sq.shrink(2.0);
            let gp = p.with_clip_rect(ui.clip_rect().intersect(sword_inner));
            let cell = sword_inner.width() / 8.0;
            let cycle = (now % 2.1) as f32;
            if cycle < 0.78 {
                let sweep = motion::ease_out_cubic(cycle / 0.78);
                let diag_pos = -2.0 + sweep * 18.5;
                for r in 0..8usize {
                    for c in 0..8usize {
                        let dist = ((r + c) as f32 - diag_pos).abs();
                        if dist < 1.35 {
                            let strength = (1.0 - dist / 1.35).clamp(0.0, 1.0);
                            let glint_col = if dist < 0.52 {
                                dim_alpha(color::CREAM, (strength * 195.0).round() as u8)
                            } else {
                                dim_alpha(color::CYAN, (strength * 145.0).round() as u8)
                            };
                            let px_r = Rect::from_min_size(
                                Pos2::new(
                                    sword_inner.left() + c as f32 * cell,
                                    sword_inner.top() + r as f32 * cell,
                                ),
                                Vec2::splat(cell),
                            );
                            gp.rect_filled(px_r, 0.0, glint_col);
                        }
                    }
                }
            }
            if is_sharp_balanced {
                let pulse = ((now as f32) * 3.8).sin() * 0.5 + 0.5;
                let border_a = (130.0 + pulse * 125.0).round().clamp(0.0, 255.0) as u8;
                p.rect_stroke(
                    sq,
                    0.0,
                    Stroke::new(2.0, dim_alpha(color::CYAN, border_a)),
                    StrokeKind::Inside,
                );
            }
        }

        // Lencana status tajam di bawah kanvas
        let badge_rect = Rect::from_min_max(
            Pos2::new(rect.left(), rect.bottom() - 22.0),
            Pos2::new(rect.right(), rect.bottom()),
        );
        p.rect_filled(badge_rect, 0.0, badge_bg);
        p.rect_stroke(badge_rect, 0.0, Stroke::new(1.5, badge_col), StrokeKind::Inside);
        paint_text(
            &p,
            badge_rect.center(),
            Align2::CENTER_CENTER,
            badge_txt,
            FontId::new(10.5, FontFamily::Monospace),
            badge_col,
        );
    });

    ui.add_space(6.0);
    kpi_row(
        ui,
        &[
            KpiItem {
                label: "Bersih",
                value: format!("{}% (t={})", m.clean_pct, state.timestep),
                accent: if state.timestep <= 5 {
                    color::GREEN
                } else {
                    color::CYAN
                },
            },
            KpiItem {
                label: "CFG Scale",
                value: format!("{:.1} (×{:.2})", state.cfg_scale, m.cfg_factor),
                accent: if (5.0..=10.0).contains(&state.cfg_scale) {
                    color::GREEN
                } else {
                    color::GOLD
                },
            },
        ],
    );

    ui.add_space(6.0);
    let mut t_f = f64::from(state.timestep);
    let t_txt = format!("t = {} (50 → 0)", state.timestep);
    if slider_row(ui, "Timestep Denoising", &t_txt, &mut t_f, 0.0..=50.0, 5.0, 0) {
        state.timestep = js_round(t_f).clamp(0.0, 50.0) as u32;
    }

    let cfg_txt = format!("{:.1}", state.cfg_scale);
    slider_row(
        ui,
        "CFG Guidance Scale",
        &cfg_txt,
        &mut state.cfg_scale,
        1.0..=15.0,
        0.5,
        1,
    );
}

// ============================================================================
// LAB 12: LLM SAMPLING (Temperature + Top-p + 5 token bars dimming "Dipangkas")
// ============================================================================

fn render_llm_sampling(
    ui: &mut Ui,
    state: &mut LlmSamplingState,
    params: Option<&ParamMap>,
    target_text: &str,
) {
    let m = compute_llm_sampling(state, params, target_text);

    // Pratinjau prompt + mode
    egui::Frame::new()
        .fill(color::DUNGEON)
        .stroke(Stroke::new(
            1.5,
            if m.is_creative {
                color::PURPLE_LIGHT
            } else {
                color::CYAN
            },
        ))
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let mode_txt = if m.is_creative {
                format!("MODE KREATIF · {}/5 token aktif", m.active_count)
            } else {
                format!("MODE FAKTA · {}/5 token aktif", m.active_count)
            };
            ui.add(
                egui::Label::new(theme::pixel_text(
                    &mode_txt,
                    9.0,
                    if m.is_creative {
                        color::PURPLE_LIGHT
                    } else {
                        color::CYAN
                    },
                ))
                .wrap(),
            );
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(theme::mono_text(m.prompt_preview, 12.0, color::CREAM)).wrap(),
            );
        });

    ui.add_space(6.0);

    // 5 batang probabilitas token via Painter (token terpotong redup + "Dipangkas")
    lab_canvas_frame(ui, |ui| {
        let f = motion::frame_ctx(ui.ctx());
        let init_id = ui.scope_id().with("llm_sampling_bars_init");
        let already_init = ui.ctx().data(|d| d.get_temp::<bool>(init_id)).unwrap_or(false);
        let anim_secs = if f.quality.is_minimal() || !already_init {
            0.0_f32
        } else {
            0.18_f32
        };
        if !already_init {
            ui.ctx().data_mut(|d| d.insert_temp(init_id, true));
        }

        let w = ui.available_width().max(160.0);
        let row_h = 34.0_f32;
        let total_h = row_h * (m.tokens.len() as f32) + 4.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, total_h), Sense::hover());
        let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));

        let mono_sm = FontId::new(11.0, FontFamily::Monospace);
        let mono_xs = FontId::new(10.0, FontFamily::Monospace);

        for (i, tok) in m.tokens.iter().enumerate() {
            let y0 = rect.top() + 2.0 + i as f32 * row_h;
            let bar_r = Rect::from_min_max(
                Pos2::new(rect.left(), y0 + 14.0),
                Pos2::new(rect.right(), y0 + 30.0),
            );

            // Header baris: kata token + logit kiri, persentase atau "Dipangkas" kanan
            let word_col = if !tok.included {
                color::MUTED
            } else if i == 0 {
                color::GOLD
            } else {
                color::CREAM
            };
            paint_text(
                &p,
                Pos2::new(rect.left() + 2.0, y0 + 7.0),
                Align2::LEFT_CENTER,
                &format!("{} (z={:+.1})", tok.word, tok.logit),
                mono_sm.clone(),
                word_col,
            );

            let right_lbl = if tok.included {
                format!("{:.1}%", tok.prob * 100.0)
            } else {
                "Dipangkas".to_string()
            };
            paint_text(
                &p,
                Pos2::new(rect.right() - 2.0, y0 + 7.0),
                Align2::RIGHT_CENTER,
                &right_lbl,
                mono_xs.clone(),
                if tok.included {
                    if i == 0 {
                        color::GOLD
                    } else {
                        color::CYAN
                    }
                } else {
                    color::RED
                },
            );

            // Interpolasi lebar batang probabilitas yang halus (instan di frame awal & Minimal).
            let target_prob = if tok.included {
                tok.prob.clamp(0.0, 1.0) as f32
            } else {
                0.0_f32
            };
            let disp_prob = ui
                .ctx()
                .animate_value_with_time(
                    ui.scope_id().with(("llm_tok_prob", i)),
                    target_prob,
                    anim_secs,
                )
                .clamp(0.0, 1.0);
            let disp_raw = ui
                .ctx()
                .animate_value_with_time(
                    ui.scope_id().with(("llm_tok_raw", i)),
                    tok.raw_prob.clamp(0.0, 1.0) as f32,
                    anim_secs,
                )
                .clamp(0.0, 1.0);

            // Batang probabilitas
            p.rect_filled(bar_r, 0.0, color::DUNGEON);
            if tok.included {
                let fill_col = if i == 0 { color::GOLD } else { color::CYAN };
                let fw = (bar_r.width() * disp_prob)
                    .max(if tok.prob > 0.0 { 3.0 } else { 0.0 })
                    .min(bar_r.width());
                if fw >= 2.0 {
                    let fr = Rect::from_min_size(bar_r.min, Vec2::new(fw, bar_r.height()));
                    p.rect_filled(fr, 0.0, fill_col);
                    p.rect_filled(
                        Rect::from_min_size(fr.min, Vec2::new(fr.width(), 3.0)),
                        0.0,
                        add_rgb(fill_col, 34),
                    );
                    if !f.quality.is_minimal() && (disp_prob - target_prob).abs() > 0.005 {
                        let edge_w = 3.0_f32.min(fr.width());
                        p.rect_filled(
                            Rect::from_min_max(
                                Pos2::new(fr.right() - edge_w, fr.top()),
                                fr.right_bottom(),
                            ),
                            0.0,
                            dim_alpha(color::CREAM, 195),
                        );
                    }
                }
                p.rect_stroke(
                    bar_r,
                    0.0,
                    Stroke::new(1.0, if i == 0 { color::GOLD } else { color::BORDER_LIGHT }),
                    StrokeKind::Inside,
                );
            } else {
                // Batang redup dengan bayangan raw_prob + stempel "Dipangkas"
                let ghost_w = (bar_r.width() * disp_raw).clamp(0.0, bar_r.width());
                if ghost_w >= 2.0 {
                    p.rect_filled(
                        Rect::from_min_size(bar_r.min, Vec2::new(ghost_w, bar_r.height())),
                        0.0,
                        dim_alpha(color::BORDER_LIGHT, 55),
                    );
                }
                p.rect_stroke(
                    bar_r,
                    0.0,
                    Stroke::new(1.0, dim_alpha(color::RED, 110)),
                    StrokeKind::Inside,
                );
                paint_text(
                    &p,
                    bar_r.center(),
                    Align2::CENTER_CENTER,
                    "Dipangkas",
                    mono_xs.clone(),
                    dim_alpha(color::MUTED, 190),
                );
            }
        }
    });

    ui.add_space(6.0);
    let temp_txt = format!("T = {:.1}", state.temperature);
    slider_row(
        ui,
        "Temperature (T)",
        &temp_txt,
        &mut state.temperature,
        0.1..=2.0,
        0.1,
        1,
    );
    let top_p_txt = format!("p = {:.2}", state.top_p);
    slider_row(
        ui,
        "Nucleus Top-p",
        &top_p_txt,
        &mut state.top_p,
        0.20..=1.00,
        0.05,
        2,
    );
}

// ============================================================================
// UNIT TESTS (Headless 360x780 & 320x640, zero panic, zero overflow, 100% glyphs)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_data::{content, lessons};

    fn make_raw_input(w: f32, h: f32) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
            ..Default::default()
        }
    }

    fn collect_all_real_slider_challenges() -> Vec<LessonPracticeActivity> {
        let mut out = Vec::new();
        for file in lessons::all_lesson_files_with_dlc() {
            for topic in &file.topics {
                for chunk in &topic.chunks {
                    for act in &chunk.practice {
                        if matches!(act, LessonPracticeActivity::SliderChallenge { .. }) {
                            out.push(act.clone());
                        }
                    }
                }
            }
            for quest in &file.quests {
                for chunk in &quest.chunks {
                    for act in &chunk.practice {
                        if matches!(act, LessonPracticeActivity::SliderChallenge { .. }) {
                            out.push(act.clone());
                        }
                    }
                }
            }
        }
        for file in content::all_floor_contents_with_dlc() {
            for phase in &file.boss.phases {
                for var in &phase.variants {
                    if let Some(act) = &var.interactive_challenge {
                        if matches!(act.as_ref(), LessonPracticeActivity::SliderChallenge { .. }) {
                            out.push((**act).clone());
                        }
                    }
                }
            }
        }
        out
    }

    #[test]
    fn all_12_slider_labs_render_free_explore_at_360x780_and_320x640_without_overflow() {
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        for (vw, vh) in [(360.0_f32, 780.0_f32), (320.0_f32, 640.0_f32)] {
            for &kind in &SliderLabKind::ALL {
                let mut ui_state = SliderLabUi::for_free_explore(kind);
                let mut max_right = 0.0_f32;
                let mut out = ctx.run_ui(make_raw_input(vw, vh), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("test_free_scroll", kind.as_str(), vw as i32))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                show_slider_lab_free_explore(ui, &mut ui_state.state);
                                max_right = ui.min_rect().right();
                            });
                    });
                });
                out.textures_delta.clear();
                assert!(
                    max_right <= vw + 0.5,
                    "free-explore lab {:?} overflowed {}dp viewport: max_right={}",
                    kind,
                    vw,
                    max_right
                );
            }
        }
    }

    #[test]
    fn all_12_slider_labs_and_real_corpus_render_graded_at_360x780_without_overflow() {
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        let activities = collect_all_real_slider_challenges();
        assert!(
            activities.len() >= 25,
            "expected at least 25 real sliderChallenge activities, got {}",
            activities.len()
        );

        let mut covered_kinds = std::collections::BTreeSet::new();
        for act in &activities {
            let mut lab_ui = SliderLabUi::from_activity(act);
            covered_kinds.insert(lab_ui.state.kind().as_str());

            for is_boss in [false, true] {
                let mut max_right = 0.0_f32;
                let mut out = ctx.run_ui(make_raw_input(360.0, 780.0), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("test_graded", act.id(), is_boss))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                let res = show_slider_lab_challenge(ui, &mut lab_ui, act, is_boss);
                                assert_eq!(res, SliderLabOutcome::Pending);
                                max_right = ui.min_rect().right();
                            });
                    });
                });
                out.textures_delta.clear();
                assert!(
                    max_right <= 360.5,
                    "graded lab {} ({:?}, boss={}) overflowed 360dp: max_right={}",
                    act.id(),
                    lab_ui.state.kind(),
                    is_boss,
                    max_right
                );
            }
        }

        // Pastikan seluruh 12 jenis slider lab tercakup pada korpus nyata.
        for &kind in &SliderLabKind::ALL {
            assert!(
                covered_kinds.contains(kind.as_str()),
                "slider lab kind {:?} not exercised in corpus test",
                kind
            );
        }
    }

    #[test]
    fn all_12_slider_labs_render_inside_mobile_modal_at_360x780_without_overflow() {
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        for &kind in &SliderLabKind::ALL {
            let mut lab_ui = SliderLabUi::for_free_explore(kind);
            let mut open = true;
            let mut max_right = 0.0_f32;
            for _ in 0..2 {
                let mut out = ctx.run_ui(make_raw_input(360.0, 780.0), |ui| {
                    theme::show_mobile_modal(
                        ui.ctx(),
                        &format!("modal_slider_{}", kind.as_str()),
                        "UJI MINI-LAB",
                        28.0,
                        20.0,
                        &mut open,
                        |ui| {
                            show_slider_lab_free_explore(ui, &mut lab_ui.state);
                            max_right = ui.min_rect().right();
                        },
                    );
                });
                out.textures_delta.clear();
            }
            assert!(
                max_right <= 354.0,
                "mobile modal free-explore lab {:?} overflowed modal right edge: max_right={}",
                kind,
                max_right
            );
        }
    }

    #[test]
    fn all_12_slider_labs_support_reveal_and_pass_evaluation() {
        let activities = collect_all_real_slider_challenges();
        for act in &activities {
            let LessonPracticeActivity::SliderChallenge {
                prompt,
                question,
                params,
                target_label,
                ..
            } = act
            else {
                continue;
            };
            let target_text = make_target_text(target_label, prompt, question.as_deref());
            let mut lab_ui = SliderLabUi::from_activity(act);
            let sol = SliderLabState::reveal_for(lab_ui.state.kind(), Some(params), &target_text);
            lab_ui.state = sol;
            let eval = lab_ui.state.evaluate_mut(Some(params), &target_text);
            assert!(
                eval.passed,
                "revealed solution for {} ({:?}) must pass: {}",
                act.id(),
                lab_ui.state.kind(),
                eval.feedback
            );
        }
    }

    #[test]
    fn slider_lab_states_with_hint_reveal_and_overfit_lambda_render_cleanly_at_360x780() {
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        // Uji keadaan wrong_tries=2 (menampilkan hint + tombol Lihat Jawaban) dan solved/revealed.
        let act = LessonPracticeActivity::SliderChallenge {
            id: "test_overfit_full".to_string(),
            prompt: "Atur kompleksitas polinomial, regularisasi L1/L2, Dropout, dan Early Stop."
                .to_string(),
            question: Some("Perkecil celah validasi di bawah 0.15!".to_string()),
            lab_id: "overfit".to_string(),
            params: ParamMap::new(),
            target_label: "Val Loss <= 0.35 dan Gap <= 0.15".to_string(),
            hint: Some("Aktifkan L2 dan turunkan derajat polinomial ke 3.".to_string()),
            why: "Regularisasi dan early stopping mencegah model menghafal noise data latih."
                .to_string(),
        };

        let mut lab_ui = SliderLabUi::from_activity(&act);
        if let SliderLabState::Overfit(ref mut s) = lab_ui.state {
            s.set_reg_type(RegType::L1);
            s.dropout_on = true;
            s.early_stop_on = true;
        }
        lab_ui.wrong_tries = 2;
        lab_ui.last_message = Some("Masih sedikit overfit, coba perkuat λ!".to_string());

        let mut max_right = 0.0_f32;
        let mut out = ctx.run_ui(make_raw_input(360.0, 780.0), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("test_overfit_hint_reveal")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let outcome = show_slider_lab_challenge(ui, &mut lab_ui, &act, false);
                        assert_eq!(outcome, SliderLabOutcome::Pending);
                        max_right = ui.min_rect().right();
                    });
            });
        });
        out.textures_delta.clear();
        assert!(max_right <= 360.5, "hint+reveal state overflowed: {max_right}");

        // Render pula dalam keadaan solved = true (menampilkan intisari konsep).
        lab_ui.solved = true;
        let mut out2 = ctx.run_ui(make_raw_input(360.0, 780.0), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("test_overfit_solved")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let outcome = show_slider_lab_challenge(ui, &mut lab_ui, &act, false);
                        assert_eq!(outcome, SliderLabOutcome::Pending);
                        max_right = ui.min_rect().right();
                    });
            });
        });
        out2.textures_delta.clear();
        assert!(max_right <= 360.5, "solved state overflowed: {max_right}");
    }

    thread_local! {
        static RECORDED_SUBMIT_RECT: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
        static RECORDED_REVEAL_RECT: std::cell::Cell<Option<Rect>> = const { std::cell::Cell::new(None) };
    }

    pub(super) fn reset_recorded_button_rects() {
        RECORDED_SUBMIT_RECT.with(|c| c.set(None));
        RECORDED_REVEAL_RECT.with(|c| c.set(None));
    }

    pub(super) fn record_submit_rect(rect: Rect) {
        RECORDED_SUBMIT_RECT.with(|c| c.set(Some(rect)));
    }

    pub(super) fn record_reveal_rect(rect: Rect) {
        RECORDED_REVEAL_RECT.with(|c| c.set(Some(rect)));
    }

    #[test]
    fn all_slider_lab_ui_glyphs_are_covered_by_bundled_fonts() {
        let ctx = egui::Context::default();
        let symbols = "Σσβηλεγ↑↓←→★≤≥−·×²≈";
        for mode in [theme::ReadingFont::Retro, theme::ReadingFont::Comfortable] {
            theme::install_theme_with_font(&ctx, mode);
            let mut out = ctx.run_ui(make_raw_input(360.0, 780.0), |ui| {
                ui.ctx().fonts_mut(|fonts| {
                    for family in [
                        FontFamily::Name(theme::FONT_PIXEL.into()),
                        FontFamily::Name(theme::FONT_VT.into()),
                        FontFamily::Name(theme::FONT_READABLE.into()),
                        FontFamily::Proportional,
                        FontFamily::Monospace,
                    ] {
                        let font_id = FontId::new(14.0, family.clone());
                        for ch in symbols.chars() {
                            assert!(
                                fonts.has_glyph(&font_id, ch),
                                "missing glyph {:?} (U+{:04X}) in {:?} ({:?})",
                                ch,
                                ch as u32,
                                family,
                                mode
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
    fn graded_challenge_click_transitions_and_48dp_touch_targets() {
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        // Gunakan lab SVD (kompak) agar tombol Submit & Lihat Jawaban pasti terlihat tanpa gulir.
        let act = LessonPracticeActivity::SliderChallenge {
            id: "test_svd_click".to_string(),
            prompt: "Kompresi matriks 8x8.".to_string(),
            question: None,
            lab_id: "svd".to_string(),
            params: ParamMap::new(),
            target_label: "Energi >= 85% dengan rank <= 3".to_string(),
            hint: Some("Coba rank k = 3.".to_string()),
            why: "Rank 3 menjaga 86% energi dengan hemat memori.".to_string(),
        };

        let click_at = |pos: Pos2| -> Vec<egui::RawInput> {
            let mut down = make_raw_input(360.0, 1200.0);
            down.events.push(egui::Event::PointerMoved(pos));
            down.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            let mut up = make_raw_input(360.0, 1200.0);
            up.events.push(egui::Event::PointerMoved(pos));
            up.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
            vec![down, up]
        };

        // 1. Mode pelajaran: 2x salah -> tombol Lihat Jawaban muncul -> klik -> Revealed!
        let mut lesson_ui = SliderLabUi::from_activity(&act);
        let mut out = ctx.run_ui(make_raw_input(360.0, 1200.0), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let res = show_slider_lab_challenge(ui, &mut lesson_ui, &act, false);
                assert_eq!(res, SliderLabOutcome::Pending);
            });
        });
        out.textures_delta.clear();

        let submit_rect = RECORDED_SUBMIT_RECT
            .with(std::cell::Cell::get)
            .expect("submit button rect must be recorded");
        assert!(
            submit_rect.height() >= TOUCH_MIN,
            "submit button height must be >= 48dp, got {}",
            submit_rect.height()
        );
        assert!(
            RECORDED_REVEAL_RECT.with(std::cell::Cell::get).is_none(),
            "reveal button must stay hidden before 2 wrong tries"
        );
        let submit_pos = submit_rect.center();

        for expected_tries in [1u32, 2u32] {
            let mut last_outcome = SliderLabOutcome::Pending;
            for input in click_at(submit_pos) {
                let mut out = ctx.run_ui(input, |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        let o = show_slider_lab_challenge(ui, &mut lesson_ui, &act, false);
                        if o != SliderLabOutcome::Pending {
                            last_outcome = o;
                        }
                    });
                });
                out.textures_delta.clear();
            }
            assert_eq!(last_outcome, SliderLabOutcome::FailedAttempt);
            assert_eq!(lesson_ui.wrong_tries, expected_tries);
            assert!(lesson_ui.last_message.is_some());
        }

        // Frame penyegaran agar tombol "Lihat Jawaban" terekam tepat pada wrong_tries == 2.
        let mut out_ref = ctx.run_ui(make_raw_input(360.0, 1200.0), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let res = show_slider_lab_challenge(ui, &mut lesson_ui, &act, false);
                assert_eq!(res, SliderLabOutcome::Pending);
            });
        });
        out_ref.textures_delta.clear();

        let reveal_rect = RECORDED_REVEAL_RECT
            .with(std::cell::Cell::get)
            .expect("reveal button must appear at wrong_tries >= 2 in lesson mode");
        assert!(
            reveal_rect.height() >= TOUCH_MIN,
            "reveal button height must be >= 48dp, got {}",
            reveal_rect.height()
        );
        let reveal_pos = reveal_rect.center();

        let mut reveal_outcome = SliderLabOutcome::Pending;
        for input in click_at(reveal_pos) {
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let o = show_slider_lab_challenge(ui, &mut lesson_ui, &act, false);
                    if o != SliderLabOutcome::Pending {
                        reveal_outcome = o;
                    }
                });
            });
            out.textures_delta.clear();
        }
        assert_eq!(reveal_outcome, SliderLabOutcome::Revealed);
        assert!(lesson_ui.revealed);
        assert_eq!(lesson_ui.state, SliderLabState::Svd(SvdState { rank: 3 }));

        // 2. Mode bos: tidak ada Reveal meski wrong_tries >= 2, dan pengaturan tepat langsung mengembalikan Passed.
        let mut boss_ui = SliderLabUi::from_activity(&act);
        boss_ui.wrong_tries = 3;
        boss_ui.state = SliderLabState::Svd(SvdState { rank: 3 });

        let mut out_boss_init = ctx.run_ui(make_raw_input(360.0, 1200.0), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let res = show_slider_lab_challenge(ui, &mut boss_ui, &act, true);
                assert_eq!(res, SliderLabOutcome::Pending);
            });
        });
        out_boss_init.textures_delta.clear();
        assert!(
            RECORDED_REVEAL_RECT.with(std::cell::Cell::get).is_none(),
            "reveal button must NEVER appear in boss mode"
        );
        let boss_submit_pos = RECORDED_SUBMIT_RECT
            .with(std::cell::Cell::get)
            .expect("boss submit button rect must be recorded")
            .center();

        let mut pass_outcome = SliderLabOutcome::Pending;
        for input in click_at(boss_submit_pos) {
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let o = show_slider_lab_challenge(ui, &mut boss_ui, &act, true);
                    if o != SliderLabOutcome::Pending {
                        pass_outcome = o;
                    }
                });
            });
            out.textures_delta.clear();
        }
        assert_eq!(pass_outcome, SliderLabOutcome::Passed);
        assert!(boss_ui.solved);
        assert!(!boss_ui.revealed);

        // 3. Pastikan `paint_compact_pixel_button` selalu >= TOUCH_MIN (48 dp).
        let mut btn_h = 0.0_f32;
        let mut out = ctx.run_ui(make_raw_input(360.0, 780.0), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let r = paint_compact_pixel_button(
                    ui,
                    Vec2::new(64.0, TOUCH_MIN),
                    "8b",
                    color::GREEN,
                    color::ABYSS,
                    color::CREAM,
                );
                btn_h = r.rect.height();
            });
        });
        out.textures_delta.clear();
        assert!(btn_h >= TOUCH_MIN, "compact chip height must be >= 48dp, got {btn_h}");
    }

    #[test]
    fn slider_labs_motion_ambient_minimal_and_submit_vfx() {
        use dungeon_core::state::PerformanceMode;

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let mut engine = motion::MotionEngine::new();

        // 1. Balanced ambient visuals (RlGrid, Diffusion denoised, Lora OOM & Fit, LlmSampling)
        let mut rl_state = SliderLabState::from_activity("rlGrid", None, "");
        let mut diff_state = SliderLabState::Diffusion(DiffusionState {
            timestep: 0,
            cfg_scale: 7.5,
        });
        let mut lora_oom = SliderLabState::Lora(LoraState {
            mode: LoraMode::Full,
            rank: 8,
        });
        let mut lora_fit = SliderLabState::Lora(LoraState {
            mode: LoraMode::Qlora,
            rank: 8,
        });
        let mut llm_state = SliderLabState::LlmSampling(LlmSamplingState {
            temperature: 0.3,
            top_p: 0.75,
        });

        let mut run_free = |state: &mut SliderLabState, t: f64, minimal: bool| -> egui::FullOutput {
            let mut raw = make_raw_input(360.0, 780.0);
            raw.time = Some(t);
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
                    show_slider_lab_free_explore(ui, state);
                    max_right = ui.min_rect().right();
                });
                engine.drain_queued(ui.ctx());
                motion::flush_schedule(ui.ctx());
            });
            out.textures_delta.clear();
            assert!(max_right <= 360.5, "lab {:?} overflowed: {max_right}", state.kind());
            out
        };

        // Balanced mode: denoised Diffusion, RlGrid, Lora OOM & Fit schedule ambient repaints cleanly.
        let out_rl = run_free(&mut rl_state, 1.0, false);
        let out_diff = run_free(&mut diff_state, 1.2, false);
        let out_oom = run_free(&mut lora_oom, 1.4, false);
        let out_fit = run_free(&mut lora_fit, 1.6, false);
        for (name, out) in [
            ("rlGrid", out_rl),
            ("diffusion", out_diff),
            ("lora_oom", out_oom),
            ("lora_fit", out_fit),
        ] {
            let delay = out
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(std::time::Duration::MAX);
            assert!(
                delay < std::time::Duration::from_secs(1),
                "{name} must schedule ambient repaint in Balanced mode, got {delay:?}"
            );
        }

        // LlmSampling animates smoothly after first frame when temperature changes
        let _ = run_free(&mut llm_state, 1.8, false);
        if let SliderLabState::LlmSampling(ref mut s) = llm_state {
            s.temperature = 1.6;
            s.top_p = 0.95;
        }
        let _ = run_free(&mut llm_state, 1.85, false);

        // Minimal mode: ZERO idle/ambient repaints across all 4 labs
        for (name, state) in [
            ("rlGrid", &mut rl_state),
            ("diffusion", &mut diff_state),
            ("lora_oom", &mut lora_oom),
            ("lora_fit", &mut lora_fit),
            ("llmSampling", &mut llm_state),
        ] {
            let _ = run_free(state, 3.0, true);
            let out_min = run_free(state, 3.1, true);
            let delay = out_min
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay)
                .unwrap_or(std::time::Duration::MAX);
            assert_eq!(
                delay,
                std::time::Duration::MAX,
                "{name} must schedule zero ambient repaints in Minimal mode"
            );
        }

        // 2. Submit button click queues HitRed shake on fail and CorrectSpark + LAB TERCAPAI! on pass
        let act = LessonPracticeActivity::SliderChallenge {
            id: "test_svd_vfx".to_string(),
            prompt: "Kompresi matriks 8x8.".to_string(),
            question: None,
            lab_id: "svd".to_string(),
            params: ParamMap::new(),
            target_label: "Energi >= 85% dengan rank <= 3".to_string(),
            hint: None,
            why: "Rank 3 optimal.".to_string(),
        };
        let mut lab_ui = SliderLabUi::from_activity(&act);
        let mut raw_init = make_raw_input(360.0, 1200.0);
        raw_init.time = Some(4.0);
        let mut out = ctx.run_ui(raw_init, |ui| {
            engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = show_slider_lab_challenge(ui, &mut lab_ui, &act, false);
            });
            engine.drain_queued(ui.ctx());
            motion::flush_schedule(ui.ctx());
        });
        out.textures_delta.clear();
        let submit_pos = RECORDED_SUBMIT_RECT
            .with(std::cell::Cell::get)
            .expect("submit rect recorded")
            .center();

        let click = |ctx: &egui::Context, engine: &mut motion::MotionEngine, lab_ui: &mut SliderLabUi, t: f64| {
            for (pressed, dt) in [(true, 0.0), (false, 0.02)] {
                let mut raw = make_raw_input(360.0, 1200.0);
                raw.time = Some(t + dt);
                raw.events.push(egui::Event::PointerMoved(submit_pos));
                raw.events.push(egui::Event::PointerButton {
                    pos: submit_pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
                let mut o = ctx.run_ui(raw, |ui| {
                    engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
                    egui::CentralPanel::default().show(ui, |ui| {
                        let _ = show_slider_lab_challenge(ui, lab_ui, &act, false);
                    });
                    engine.drain_queued(ui.ctx());
                    motion::flush_schedule(ui.ctx());
                });
                o.textures_delta.clear();
            }
        };

        // Fail attempt -> queues shake
        click(&ctx, &mut engine, &mut lab_ui, 4.1);
        assert!(engine.has_active_effects(), "failed lab submit must trigger shake");

        // Pass attempt -> queues CorrectSpark burst + LAB TERCAPAI! popup
        engine.clear();
        lab_ui.state = SliderLabState::Svd(SvdState { rank: 3 });
        click(&ctx, &mut engine, &mut lab_ui, 4.5);
        assert!(engine.particle_count() > 0, "passed lab submit must spawn CorrectSpark particles");
        assert!(engine.popup_count() > 0, "passed lab submit must spawn LAB TERCAPAI! popup");
    }
}
