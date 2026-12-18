//! Layar judul (`TitleScreen.tsx` v2).
//!
//! Banner progres tersimpan di atas (jika sudah pernah mulai), logo crest +
//! judul "DUNGEON BELAJAR ML & DL", input nama aman UTF-8 (maks 28 karakter,
//! bawaan "Petualang Tensor"), 4 avatar dari `AVATARS`, tombol mulai ≥ 48 dp,
//! dan catatan roadmap 66–88 minggu dalam `ScrollArea` ramah 360 dp.
//! Tidak ada menu AI Mentor (dilarang di v3.0).

use dungeon_core::{formulas::get_level_progress, reducer::Action};
use egui::Ui;

use crate::{
    app::{App, Screen},
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

/// Batas maksimum karakter nama petualang (paritas v2).
const MAX_PLAYER_NAME_CHARS: usize = 28;
const DEFAULT_PLAYER_NAME: &str = "Petualang Tensor";

/// Potong nama secara aman berdasarkan jumlah karakter Unicode (bukan byte)
/// agar masukan emoji atau karakter multi-byte tidak pernah panic.
fn clamp_player_name(name: &mut String) {
    if name.chars().count() > MAX_PLAYER_NAME_CHARS {
        *name = name.chars().take(MAX_PLAYER_NAME_CHARS).collect();
    }
}

/// Rapikan nama sebelum dikirim ke `Action::StartAdventure`.
fn sanitize_player_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        DEFAULT_PLAYER_NAME.to_string()
    } else {
        trimmed.chars().take(MAX_PLAYER_NAME_CHARS).collect()
    }
}

pub fn show_title(app: &mut App, ui: &mut Ui) {
    let safe_top = app.safe_top_dp().max(theme::SAFE_TOP);
    let safe_bottom = app.safe_bottom_dp().max(theme::SAFE_BOTTOM);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail = ui.available_width();
            let max_w = theme::CONTENT_MAX_WIDTH.min((avail - 16.0).max(260.0).min(avail));

            ui.vertical_centered(|ui| {
                ui.set_max_width(max_w);
                ui.add_space(safe_top + 12.0);

                // Jika progres tersimpan sudah ada, tampilkan banner
                // "Lanjutkan Petualangan" di bagian paling atas agar langsung
                // terlihat di layar 360 dp tanpa perlu menggulir.
                if app.state.has_started {
                    saved_progress_banner(app, ui);
                    ui.add_space(12.0);
                }

                // Logo crest: pedang piksel di atas panel emas.
                let crest_size = if app.state.has_started { 68.0 } else { 88.0 };
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(crest_size, crest_size), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, color::PANEL);
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(3.0, color::GOLD),
                    egui::StrokeKind::Outside,
                );
                sprites::draw(ui.painter(), rect.shrink(12.0), &sprites::SWORD, color::CREAM);

                ui.add_space(12.0);
                ui.label(theme::pixel_text("DUNGEON", 28.0, color::GREEN));
                ui.label(theme::pixel_text("BELAJAR", 18.0, color::CREAM));
                ui.label(theme::pixel_text("ML & DL", 22.0, color::GOLD));
                ui.add_space(8.0);
                ui.label(theme::vt_text(
                    "RPG belajar Machine Learning & Deep Learning — 28 topik, 6 lantai, 5 boss.",
                    20.0,
                    color::MUTED,
                ));
                ui.add_space(14.0);

                if !app.state.has_started {
                    new_adventure_form(app, ui);
                }

                ui.add_space(14.0);
                ui.label(theme::vt_text(
                    "Peta roadmap: 66–88 minggu efektif (2–4 jam/minggu).",
                    19.0,
                    color::MUTED,
                ));
                ui.label(theme::vt_text(
                    "100% offline — tanpa akun, tanpa server.",
                    19.0,
                    color::MUTED,
                ));
                ui.add_space(safe_bottom + 24.0);
            });
        });
}

/// Banner progres tersimpan di puncak layar judul dengan tombol lanjut ≥ 48 dp
/// dan konfirmasi 2 langkah sebelum menghapus progres lama.
fn saved_progress_banner(app: &mut App, ui: &mut Ui) {
    let level = get_level_progress(app.state.xp);
    let rooms_done = app.state.completed_rooms.len();
    let confirm_id = ui.make_persistent_id("title_confirm_reset");
    let mut confirming_reset = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(confirm_id))
        .unwrap_or(false);

    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        ui.set_min_width(ui.available_width());
        sprites::icon_pixel_label(ui, UiIcon::Sparkle, "PETUALANGAN TERSIMPAN", 11.0, color::GOLD);
        ui.add_space(6.0);

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, color::PANEL_DARK);
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(2.0, color::GOLD),
                egui::StrokeKind::Outside,
            );
            sprites::draw_avatar(ui.painter(), rect.shrink(6.0), &app.state.avatar_id);

            ui.vertical(|ui| {
                ui.label(theme::pixel_text(&app.state.player_name, 12.0, color::CREAM));
                ui.label(theme::vt_text(
                    &format!("Lv.{} ({}) · {} XP", level.level, level.title, app.state.xp),
                    20.0,
                    color::GOLD,
                ));
                ui.label(theme::vt_text(
                    &format!("{rooms_done}/28 ruangan selesai"),
                    19.0,
                    color::GREEN,
                ));
            });
        });

        ui.add_space(10.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Play,
            "Lanjutkan Petualangan",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            app.apply(Action::ContinueAdventure);
            app.screen = Screen::Dungeon;
            ui.ctx().data_mut(|d| d.insert_temp(confirm_id, false));
        }

        ui.add_space(6.0);
        if confirming_reset {
            ui.label(theme::vt_text(
                "Hapus semua progres tersimpan dan mulai dari awal?",
                19.0,
                color::RED,
            ));
            ui.add_space(4.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Trash,
                "Ya, Hapus Progres & Mulai Baru",
                color::RED_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.reset_all_progress();
                app.title_name = app.state.player_name.clone();
                app.title_avatar = app.state.avatar_id.clone();
                app.grimoire = Default::default();
                app.review = Default::default();
                confirming_reset = false;
                ui.ctx()
                    .data_mut(|d| d.insert_temp(confirm_id, confirming_reset));
            }
            ui.add_space(4.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Back,
                "Batal",
                color::DUNGEON,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                confirming_reset = false;
                ui.ctx()
                    .data_mut(|d| d.insert_temp(confirm_id, confirming_reset));
            }
        } else if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Trash,
            "Petualangan Baru (hapus progres lama)",
            color::DUNGEON,
            color::RED,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            confirming_reset = true;
            ui.ctx()
                .data_mut(|d| d.insert_temp(confirm_id, confirming_reset));
        }
    });
}

/// Formulir petualangan baru: nama + pilih avatar + mulai.
fn new_adventure_form(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(theme::pixel_text("NAMA PETUALANG", 11.0, color::GOLD));
        ui.add_space(4.0);

        let mut name = app.title_name.clone();
        let resp = ui.add(
            egui::TextEdit::singleline(&mut name)
                .font(egui::TextStyle::Body)
                .char_limit(MAX_PLAYER_NAME_CHARS)
                .desired_width(ui.available_width())
                .min_size(egui::vec2(ui.available_width(), theme::TOUCH_MIN))
                .margin(egui::Margin::symmetric(10, 12))
                .hint_text(DEFAULT_PLAYER_NAME),
        );
        if resp.changed() {
            clamp_player_name(&mut name);
            app.title_name = name;
        }
        ui.label(theme::vt_text(
            &format!(
                "{}/{} karakter",
                app.title_name.chars().count(),
                MAX_PLAYER_NAME_CHARS
            ),
            17.0,
            color::MUTED,
        ));

        ui.add_space(8.0);
        ui.label(theme::pixel_text("PILIH AVATAR", 11.0, color::GOLD));
        ui.add_space(6.0);
        let avatars = &dungeon_data::roadmap::roadmap().avatars;
        ui.horizontal_wrapped(|ui| {
            for av in avatars {
                let selected = app.title_avatar == av.id;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::click());
                let bg = if selected {
                    color::GOLD_BOX_BG
                } else {
                    color::PANEL_INNER
                };
                ui.painter().rect_filled(rect, 0.0, bg);
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(
                        2.0,
                        if selected {
                            color::GOLD
                        } else {
                            color::BORDER_LIGHT
                        },
                    ),
                    egui::StrokeKind::Outside,
                );
                sprites::draw_avatar(ui.painter(), rect.shrink(8.0), &av.id);
                if resp.clicked() {
                    app.play_sfx(SfxKind::Click);
                    app.title_avatar = av.id.clone();
                }
            }
        });
        ui.add_space(4.0);

        // Nama + peran avatar terpilih.
        if let Some(av) = avatars.iter().find(|a| a.id == app.title_avatar) {
            ui.label(theme::vt_text(
                &format!("{} — {}", av.name, av.role),
                20.0,
                color::GOLD,
            ));
        }

        ui.add_space(10.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Play,
            "MULAI PETUALANGAN",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            let clean_name = sanitize_player_name(&app.title_name);
            app.title_name = clean_name.clone();
            app.apply(Action::StartAdventure {
                name: clean_name,
                avatar_id: app.title_avatar.clone(),
            });
            app.screen = Screen::Dungeon;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_player_name_handles_multibyte_utf8_and_emoji_without_panic() {
        // 27 byte ASCII + emoji 4-byte di indeks byte 27..31 (sebelumnya panic pada truncate(28)).
        let mut crossing = format!("{}🔥extra", "a".repeat(27));
        clamp_player_name(&mut crossing);
        assert_eq!(crossing.chars().count(), 28);
        assert!(crossing.ends_with('🔥'));

        // 40 emoji berturut-turut (160 byte) -> aman dipotong ke 28 emoji.
        let mut emojis = "🐉".repeat(40);
        clamp_player_name(&mut emojis);
        assert_eq!(emojis.chars().count(), 28);

        // String pendek tidak diubah.
        let mut short = "Alif ✨ Tensor".to_string();
        clamp_player_name(&mut short);
        assert_eq!(short, "Alif ✨ Tensor");
    }

    #[test]
    fn sanitize_player_name_trims_and_falls_back_to_default() {
        assert_eq!(sanitize_player_name("   "), DEFAULT_PLAYER_NAME);
        assert_eq!(sanitize_player_name("  Alya  "), "Alya");
        let long_emoji = format!("  {}  ", "é".repeat(35));
        assert_eq!(sanitize_player_name(&long_emoji).chars().count(), 28);
    }
}
