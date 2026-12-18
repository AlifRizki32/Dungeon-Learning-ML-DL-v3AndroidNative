//! Penampil scroll materi (`ScrollView.tsx` v2, 1023 baris).
//!
//! Rumus mantra, paragraf scroll, contoh pengerjaan, kesalahan umum,
//! referensi, dan 4 mini-lab interaktif v2: neuron, softmax, quant,
//! latency. Seluruh perhitungan mini-lab mendelegasikan langsung ke
//! `dungeon_core::spellbook::compute_*_mini_lab` (termasuk aturan v2
//! `1 KB = 1000 B` untuk quant).

use dungeon_core::spellbook::{
    compute_latency_mini_lab, compute_neuron_mini_lab, compute_quant_mini_lab,
    compute_softmax_mini_lab, get_topic_content, QuantDataType,
};
use egui::{Context, Ui};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

/// Nilai slider mini-lab (bertahan selama aplikasi jalan).
pub struct ScrollUi {
    // Neuron: z = w1·x1 + w2·x2 + b.
    pub x1: f64,
    pub x2: f64,
    pub w1: f64,
    pub w2: f64,
    pub b: f64,
    // Softmax: 3 skor.
    pub s1: f64,
    pub s2: f64,
    pub s3: f64,
    // Quant: jumlah parameter (juta), dtype, arena aktivasi, kapasitas.
    pub quant_params_m: f64,
    pub quant_int8: bool,
    pub quant_arena_kb: f64,
    pub quant_flash_kb: f64,
    pub quant_ram_kb: f64,
    // Latency: 4 tahap pipa (ms) + batas total.
    pub lat_akuisisi: f64,
    pub lat_pra: f64,
    pub lat_inferensi: f64,
    pub lat_kirim: f64,
    pub lat_limit: f64,
}

impl Default for ScrollUi {
    fn default() -> Self {
        Self {
            x1: 1.0,
            x2: 0.5,
            w1: 0.8,
            w2: -0.6,
            b: 0.1,
            s1: 1.0,
            s2: 2.0,
            s3: 0.5,
            quant_params_m: 1.0,
            quant_int8: false,
            quant_arena_kb: 50.0,
            quant_flash_kb: 1024.0,
            quant_ram_kb: 512.0,
            lat_akuisisi: 20.0,
            lat_pra: 15.0,
            lat_inferensi: 40.0,
            lat_kirim: 25.0,
            lat_limit: 100.0,
        }
    }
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
    sprites::icon_pixel_label(
        ui,
        UiIcon::Scroll,
        &format!("MANTRA: {}", tc.topic.spell.name),
        10.5,
        color::GOLD,
    );
    ui.add_space(4.0);
    if !tc.topic.spell.formulas.is_empty() {
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(egui::Stroke::new(2.0, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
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
    ui.add_space(4.0);
    if !tc.topic.references.is_empty() {
        sprites::icon_pixel_label(ui, UiIcon::Sparkle, "REFERENSI", 10.0, color::GOLD);
        for r in &tc.topic.references {
            let text = match &r.url {
                Some(url) => format!("• {} ({url})", r.label),
                None => format!("• {}", r.label),
            };
            ui.add(egui::Label::new(theme::vt_text(&text, 18.0, color::CYAN)).wrap());
        }
        ui.add_space(4.0);
    }
    // Mini-lab interaktif (bila ada di topik ini).
    if let Some(kind) = tc.topic.mini_lab.as_deref() {
        show_mini_lab_inline(kind, &mut app.scroll, ui);
    }
}

/// Render mini-lab interaktif secara inline (dipakai bersama oleh `scroll.rs`
/// dan halaman Rumus di `lesson.rs`). Mendukung: `neuron`, `softmax`,
/// `quant`, dan `latency`.
pub fn show_mini_lab_inline(kind: &str, scroll: &mut ScrollUi, ui: &mut Ui) {
    match kind.trim().to_ascii_lowercase().as_str() {
        "neuron" => show_lab_neuron(scroll, ui),
        "softmax" => show_lab_softmax(scroll, ui),
        "quant" => show_lab_quant(scroll, ui),
        "latency" => show_lab_latency(scroll, ui),
        _ => {}
    }
}

fn lab_header(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    sprites::icon_pixel_label(ui, UiIcon::Flask, title, 10.5, color::GOLD);
    ui.add(
        egui::Label::new(theme::vt_text(
            "Eksperimen bebas (Tanpa XP · Tidak menghalangi progres)",
            17.5,
            color::MUTED,
        ))
        .wrap(),
    );
}

/// Slider piksel ringkas ramah sentuh seluler: label + nilai aktif pada satu baris
/// diikuti `theme::pixel_slider` agar formula & output mini-lab tetap terlihat
/// di layar potret 360×780 tanpa tertimbun kontrol tebal.
fn touch_slider(
    ui: &mut Ui,
    label: &str,
    val: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    value_text: &str,
) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.horizontal(|ui| {
            ui.label(theme::vt_text(label, 18.0, color::CREAM));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(theme::mono_text(value_text, 13.5, color::GOLD));
            });
        });
        theme::pixel_slider(ui, val, range, Some(step));
    });
    ui.add_space(2.0);
}

/// Warna & teks bar kapasitas (hijau saat muat, merah tegas saat melebihi batas).
fn capacity_bar_style(used: f64, limit: f64, fits: bool, overflow_prefix: &str) -> (f32, egui::Color32, String) {
    let pct = if limit > 0.0 {
        (used / limit) * 100.0
    } else {
        100.0
    };
    let ratio = (pct / 100.0).clamp(0.0, 1.0) as f32;
    let fill = if fits { color::GREEN } else { color::RED };
    let label = if fits {
        format!("{pct:.0}%")
    } else {
        format!("{overflow_prefix} {pct:.0}%")
    };
    (ratio, fill, label)
}

fn show_lab_neuron(scroll: &mut ScrollUi, ui: &mut Ui) {
    lab_header(ui, "MINI-LAB: NEURON");
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        let mut sliders = [
            ("Input x1", &mut scroll.x1),
            ("Input x2", &mut scroll.x2),
            ("Bobot w1", &mut scroll.w1),
            ("Bobot w2", &mut scroll.w2),
            ("Bias b", &mut scroll.b),
        ];
        for (label, val) in &mut sliders {
            let formatted = format!("{:.1}", **val);
            touch_slider(ui, label, val, -2.0..=2.0, 0.1, &formatted);
        }
        let res = compute_neuron_mini_lab(scroll.x1, scroll.x2, scroll.w1, scroll.w2, scroll.b);
        ui.add_space(4.0);
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(egui::Stroke::new(1.5, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::Label::new(theme::mono_text(
                        &format!("z = w1·x1 + w2·x2 + b = {:.3}", res.z),
                        13.5,
                        color::GOLD,
                    ))
                    .wrap(),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(theme::mono_text(
                        &format!("ReLU(z) = {:.3}", res.relu),
                        13.5,
                        color::GREEN,
                    ));
                    ui.label(theme::mono_text("·", 13.5, color::MUTED));
                    ui.label(theme::mono_text(
                        &format!("sig(z) = {:.3}", res.sigmoid),
                        13.5,
                        color::CYAN,
                    ));
                });
                ui.add_space(4.0);
                theme::colored_bar(
                    ui,
                    res.sigmoid as f32,
                    color::CYAN,
                    &format!("sigmoid {:.0}%", res.sigmoid * 100.0),
                );
            });
    });
}

fn show_lab_softmax(scroll: &mut ScrollUi, ui: &mut Ui) {
    lab_header(ui, "MINI-LAB: SOFTMAX");
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        let mut scores = [
            ("Skor s1", &mut scroll.s1),
            ("Skor s2", &mut scroll.s2),
            ("Skor s3", &mut scroll.s3),
        ];
        for (label, val) in &mut scores {
            let formatted = format!("{:.1}", **val);
            touch_slider(ui, label, val, -5.0..=5.0, 0.5, &formatted);
        }
        let res = compute_softmax_mini_lab(scroll.s1, scroll.s2, scroll.s3);
        ui.add_space(4.0);
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(egui::Stroke::new(1.5, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::Label::new(theme::mono_text(
                        "softmax(s_i) = e^s_i / Σ e^s_j",
                        13.5,
                        color::GOLD,
                    ))
                    .wrap(),
                );
                ui.add_space(3.0);
                let bar_colors = [color::CYAN, color::GOLD, color::GREEN];
                for (i, p) in res.probabilities.iter().enumerate() {
                    ui.label(theme::mono_text(
                        &format!("p{} = {:.3} ({:.1}%)", i + 1, p, p * 100.0),
                        13.0,
                        color::CREAM,
                    ));
                    theme::colored_bar(
                        ui,
                        *p as f32,
                        bar_colors[i % bar_colors.len()],
                        &format!("{:.1}%", p * 100.0),
                    );
                    ui.add_space(2.0);
                }
                sprites::icon_label(
                    ui,
                    UiIcon::Check,
                    &format!("Jumlah bobot = {:.3}", res.sum),
                    18.5,
                    color::GREEN,
                );
            });
    });
}

fn show_lab_quant(scroll: &mut ScrollUi, ui: &mut Ui) {
    lab_header(ui, "MINI-LAB: KUANTISASI");
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        let params_text = format!("{:.1} juta", scroll.quant_params_m);
        touch_slider(
            ui,
            "Jumlah parameter",
            &mut scroll.quant_params_m,
            0.1..=10.0,
            0.1,
            &params_text,
        );

        ui.label(theme::vt_text("Tipe bobot (dtype):", 18.0, color::CREAM));
        ui.horizontal_wrapped(|ui| {
            let f32_on = !scroll.quant_int8;
            if theme::pixel_icon_chip(
                ui,
                if f32_on { UiIcon::Check } else { UiIcon::Flask },
                "float32 (4 B)",
                f32_on,
            )
            .clicked()
            {
                scroll.quant_int8 = false;
            }
            if theme::pixel_icon_chip(
                ui,
                if scroll.quant_int8 {
                    UiIcon::Check
                } else {
                    UiIcon::Flask
                },
                "int8 (1 B)",
                scroll.quant_int8,
            )
            .clicked()
            {
                scroll.quant_int8 = true;
            }
        });
        ui.add_space(4.0);

        let arena_text = format!("{:.0} KB", scroll.quant_arena_kb);
        touch_slider(
            ui,
            "Arena aktivasi RAM",
            &mut scroll.quant_arena_kb,
            0.0..=200.0,
            5.0,
            &arena_text,
        );
        let flash_text = format!("{:.0} KB", scroll.quant_flash_kb);
        touch_slider(
            ui,
            "Kapasitas Flash",
            &mut scroll.quant_flash_kb,
            128.0..=4096.0,
            128.0,
            &flash_text,
        );
        let ram_text = format!("{:.0} KB", scroll.quant_ram_kb);
        touch_slider(
            ui,
            "Kapasitas RAM",
            &mut scroll.quant_ram_kb,
            64.0..=1024.0,
            64.0,
            &ram_text,
        );

        let dtype = if scroll.quant_int8 {
            QuantDataType::Int8
        } else {
            QuantDataType::Float32
        };
        let parameter_count = scroll.quant_params_m * 1_000_000.0;
        let res = compute_quant_mini_lab(
            parameter_count,
            dtype,
            scroll.quant_flash_kb,
            scroll.quant_ram_kb,
            scroll.quant_arena_kb,
        );

        ui.add_space(4.0);
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(egui::Stroke::new(1.5, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::Label::new(theme::mono_text(
                        &format!(
                            "Ukuran model: {:.0} KB ({} B/param, 1 KB = 1000 B)",
                            res.model_size_kb, res.bytes_per_parameter
                        ),
                        13.0,
                        color::CYAN,
                    ))
                    .wrap(),
                );
                ui.add_space(4.0);

                let (flash_ratio, flash_bar_col, flash_bar_label) = capacity_bar_style(
                    res.model_size_kb,
                    scroll.quant_flash_kb,
                    res.fits_in_flash,
                    "PENUH",
                );
                sprites::icon_label(
                    ui,
                    if res.fits_in_flash {
                        UiIcon::Check
                    } else {
                        UiIcon::Cross
                    },
                    &format!(
                        "FLASH: {:.0} / {:.0} KB — {}",
                        res.model_size_kb, scroll.quant_flash_kb, res.flash_status
                    ),
                    18.5,
                    if res.fits_in_flash {
                        color::GREEN
                    } else {
                        color::RED
                    },
                );
                theme::colored_bar(ui, flash_ratio, flash_bar_col, &flash_bar_label);
                ui.add_space(4.0);

                let (ram_ratio, ram_bar_col, ram_bar_label) = capacity_bar_style(
                    scroll.quant_arena_kb,
                    scroll.quant_ram_kb,
                    res.fits_in_ram,
                    "PENUH",
                );
                sprites::icon_label(
                    ui,
                    if res.fits_in_ram {
                        UiIcon::Check
                    } else {
                        UiIcon::Cross
                    },
                    &format!(
                        "RAM: {:.0} / {:.0} KB — {}",
                        scroll.quant_arena_kb, scroll.quant_ram_kb, res.ram_status
                    ),
                    18.5,
                    if res.fits_in_ram {
                        color::GREEN
                    } else {
                        color::RED
                    },
                );
                theme::colored_bar(ui, ram_ratio, ram_bar_col, &ram_bar_label);
            });
    });
}

fn show_lab_latency(scroll: &mut ScrollUi, ui: &mut Ui) {
    lab_header(ui, "MINI-LAB: ANGGARAN LATENSI");
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        let mut stages = [
            ("Akuisisi", &mut scroll.lat_akuisisi),
            ("Pra-pemrosesan", &mut scroll.lat_pra),
            ("Inferensi", &mut scroll.lat_inferensi),
            ("Pengiriman", &mut scroll.lat_kirim),
        ];
        for (label, val) in &mut stages {
            let formatted = format!("{:.0} ms", **val);
            touch_slider(ui, label, val, 0.0..=200.0, 5.0, &formatted);
        }
        let limit_text = format!("{:.0} ms", scroll.lat_limit);
        touch_slider(
            ui,
            "Batas total",
            &mut scroll.lat_limit,
            50.0..=500.0,
            10.0,
            &limit_text,
        );

        let res = compute_latency_mini_lab(
            scroll.lat_akuisisi,
            scroll.lat_pra,
            scroll.lat_inferensi,
            scroll.lat_kirim,
            scroll.lat_limit,
        );
        let (ratio, bar_col, bar_label) =
            capacity_bar_style(res.total_ms, res.limit_ms, res.within_budget, "LEWAT");
        ui.add_space(4.0);
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(egui::Stroke::new(1.5, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                sprites::icon_label(
                    ui,
                    if res.within_budget {
                        UiIcon::Check
                    } else {
                        UiIcon::Cross
                    },
                    &format!(
                        "Total: {:.0} ms / batas {:.0} ms ({})",
                        res.total_ms, res.limit_ms, res.status_text
                    ),
                    19.0,
                    if res.within_budget {
                        color::GREEN
                    } else {
                        color::RED
                    },
                );
                theme::colored_bar(ui, ratio, bar_col, &bar_label);
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quant_lab_uses_decimal_kb_parity_with_core() {
        let s = ScrollUi::default();
        // 1.0M params * 4 bytes (float32) / 1000.0 = 4000.0 KB (v2 spec 1 KB = 1000 B)
        let res = compute_quant_mini_lab(
            s.quant_params_m * 1_000_000.0,
            QuantDataType::Float32,
            s.quant_flash_kb,
            s.quant_ram_kb,
            s.quant_arena_kb,
        );
        assert!((res.model_size_kb - 4000.0).abs() < 1e-6);
        assert!(!res.fits_in_flash);
        assert!(res.fits_in_ram);
        let (flash_ratio, flash_col, flash_lbl) =
            capacity_bar_style(res.model_size_kb, s.quant_flash_kb, res.fits_in_flash, "PENUH");
        assert!((flash_ratio - 1.0).abs() < 1e-6);
        assert_eq!(flash_col, color::RED, "overflowing flash must use RED bar");
        assert!(flash_lbl.contains("PENUH"));
        let (_, ram_col, _) =
            capacity_bar_style(s.quant_arena_kb, s.quant_ram_kb, res.fits_in_ram, "PENUH");
        assert_eq!(ram_col, color::GREEN, "fitting RAM must use GREEN bar");
    }

    #[test]
    fn scroll_and_all_four_mini_labs_render_cleanly_at_360dp() {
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
        for topic_id in ["topic-1", "topic-12", "topic-16", "topic-19", "topic-20"] {
            let mut out = ctx.run_ui(input.clone(), |ui| {
                assert!(show_scroll(&mut app, ui.ctx(), topic_id));
            });
            out.textures_delta.clear();
        }
        let mut scroll_ui = ScrollUi::default();
        let mut out = ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                for kind in ["neuron", "softmax", "quant", "latency"] {
                    show_mini_lab_inline(kind, &mut scroll_ui, ui);
                }
            });
        });
        out.textures_delta.clear();
    }
}
