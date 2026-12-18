//! Penampil scroll materi (`ScrollView.tsx` v2.1.0).
//!
//! Rumus mantra, paragraf scroll, contoh pengerjaan, kesalahan umum,
//! referensi belajar gratis terverifikasi (dengan lencana `Pemula` / `Lanjutan`),
//! serta seluruh **12 slider mini-lab** (`slider_labs::show_slider_lab_free_explore`)
//! dan **7 interactive sandbox** (`interactive_engines::show_sandbox_free_explore`)
//! dalam mode eksplorasi bebas (dipakai bersama oleh `scroll.rs` dan `lesson.rs`).

use std::collections::BTreeMap;

use dungeon_core::{
    labs_engine::{
        normalize_lab_id, param_map_from_value, SandboxKind, SandboxState, SliderLabKind,
        SliderLabState,
    },
    lesson_engine::{get_lesson_chunks_for_topic, is_chunk_complete},
    spellbook::get_topic_content,
};
use dungeon_data::content::{ContentReference, ReferenceLevel};
use egui::{Context, Stroke, Ui};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        dialogs::{interactive_engines, slider_labs},
        motion,
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

/// State eksplorasi bebas untuk seluruh 12 slider lab + 7 predict sandbox
/// (bertahan selama aplikasi berjalan, dibagi bersama antara `scroll.rs` dan `lesson.rs`).
#[derive(Default)]
pub struct ScrollUi {
    pub slider_states: BTreeMap<String, SliderLabState>,
    pub sandbox_states: BTreeMap<String, SandboxState>,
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

    ui.add_space(4.0);
    if !tc.topic.spell.formulas.is_empty() {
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
                    let est_h = ((tc.topic.spell.formulas.len() as f32) * 18.0).clamp(24.0, 72.0);
                    let motes_rect = egui::Rect::from_min_size(
                        ui.cursor().min,
                        egui::vec2(ui.available_width().max(48.0), est_h),
                    );
                    if ui.is_rect_visible(motes_rect) {
                        motion::paint_arcane_motes(
                            ui.painter(),
                            motes_rect,
                            color::PURPLE_LIGHT,
                            f,
                        );
                    }
                }
                for formula in &tc.topic.spell.formulas {
                    ui.add(
                        egui::Label::new(theme::mono_text(
                            &format!("• {formula}"),
                            13.5,
                            color::CREAM,
                        ))
                        .wrap(),
                    );
                }
            });
        ui.add_space(6.0);
    }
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
    theme::pixel_box(ui, PixelBox::Red, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Cross, "KESALAHAN UMUM", 10.0, color::RED);
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                &tc.topic.scroll.common_mistake,
                19.5,
                color::CREAM,
            ))
            .wrap(),
        );
    });
    ui.add_space(6.0);
    if !tc.topic.references.is_empty() {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Sparkle,
            "REFERENSI GRATIS TERVERIFIKASI",
            10.0,
            color::GOLD,
        );
        ui.add_space(4.0);
        for r in &tc.topic.references {
            show_reference_item(ui, r);
            ui.add_space(4.0);
        }
        ui.add_space(2.0);
    }
    // Mini-lab interaktif (mendukung seluruh 12 slider lab + 7 predict sandbox).
    if let Some(kind) = tc.topic.mini_lab.as_deref() {
        show_mini_lab_inline(kind, &mut app.scroll, ui);
    }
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
}
