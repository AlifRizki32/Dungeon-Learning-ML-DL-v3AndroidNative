//! Layar judul (`TitleScreen.tsx` v2).
//!
//! Banner progres tersimpan di atas (jika sudah pernah mulai), logo crest +
//! judul "DUNGEON BELAJAR ML & DL", input nama aman UTF-8 (maks 28 karakter,
//! bawaan "Petualang Tensor"), 4 avatar dari `AVATARS`, tombol mulai ≥ 48 dp,
//! dan catatan roadmap 66–88 minggu dalam `ScrollArea` ramah 360 dp.
//! Tidak ada menu AI Mentor (dilarang di v3.0).

use dungeon_core::{
    formulas::get_level_progress,
    reducer::Action,
    spellbook::get_avatar_perk,
};
use dungeon_data::roadmap::Avatar;
use egui::{Align, Color32, FontFamily, FontId, Layout, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    app::{App, Screen},
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Batas maksimum karakter nama petualang (paritas v2).
const MAX_PLAYER_NAME_CHARS: usize = 28;
const DEFAULT_PLAYER_NAME: &str = "Petualang Tensor";
/// Merah koral kontras tinggi di atas latar merah gelap `#291324`.
const RESET_WARNING_FG: Color32 = Color32::from_rgb(255, 110, 120);

/// Ringkasan satu baris Perk RPG aktif dari kelas avatar (v2.1.0).
fn format_avatar_perk_summary(avatar_id: &str) -> String {
    let perk = get_avatar_perk(avatar_id);
    let detail = match perk.avatar_id {
        "alchemist" => "1× Intip Rumus gratis per Boss",
        "knight" => "+50% XP Ulasan Harian",
        "ranger" => "+1 Petunjuk otomatis per Ruangan",
        "tinker" => "+1 Ramuan Memori per Boss",
        _ => perk.perk_description,
    };
    format!("Perk: {} — {}", perk.perk_name, detail)
}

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

#[inline]
fn avatar_name_font() -> FontId {
    match theme::current_reading_font() {
        ReadingFont::Comfortable => FontId::new(13.0, FontFamily::Name(theme::FONT_READABLE.into())),
        ReadingFont::Retro => FontId::new(16.5, FontFamily::Name(theme::FONT_VT.into())),
    }
}

pub fn show_title(app: &mut App, ui: &mut Ui) {
    let safe_top = app.safe_top_dp().max(theme::SAFE_TOP);
    let safe_bottom = app.safe_bottom_dp().max(theme::SAFE_BOTTOM);

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let avail = ui.available_width();
            let max_w = theme::CONTENT_MAX_WIDTH.min((avail - 20.0).max(280.0).min(avail));
            let gutter = ((avail - max_w) * 0.5).clamp(10.0, 120.0).round() as i8;

            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(gutter, 0))
                .show(ui, |ui| {
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.add_space(safe_top + 2.0);

                        // Jika progres tersimpan sudah ada, tampilkan banner
                        // "Lanjutkan Petualangan" di bagian paling atas agar langsung
                        // terlihat di layar 360 dp tanpa perlu menggulir.
                        if app.state.has_started {
                            saved_progress_banner(app, ui);
                            ui.add_space(10.0);
                        }

                        // Kartu hero crest & judul terpusat bergaya v2 (`v2_01_title.png`).
                        ui.vertical_centered(|ui| {
                            let crest_size = if app.state.has_started { 56.0 } else { 52.0 };
                            let (rect, _) = ui.allocate_exact_size(
                                Vec2::splat(crest_size),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(rect, 0.0, color::PANEL);
                            ui.painter().rect_stroke(
                                rect,
                                0.0,
                                Stroke::new(3.0, color::GOLD),
                                StrokeKind::Inside,
                            );
                            sprites::draw(
                                ui.painter(),
                                rect.shrink(9.0),
                                &sprites::SWORD,
                                color::CREAM,
                            );

                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(theme::pixel_text(
                                    "PETUALANGAN RPG ML & DL",
                                    8.5,
                                    color::GREEN,
                                ))
                                .wrap(),
                            );
                            ui.add_space(2.0);
                            ui.label(theme::pixel_text("DUNGEON", 21.0, color::GREEN));
                            ui.label(theme::pixel_text("BELAJAR", 14.0, color::CREAM));
                            ui.label(theme::pixel_text("ML & DL", 18.0, color::GOLD));
                            ui.add_space(3.0);
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    "28 topik inti + 6 DLC GenAI, 6 lantai inti + Sayap Ekspansi.",
                                    17.5,
                                    color::MUTED,
                                ))
                                .wrap(),
                            );
                        });
                        ui.add_space(6.0);

                        if !app.state.has_started {
                            new_adventure_form(app, ui);
                            ui.add_space(10.0);
                        }

                        ui.vertical_centered(|ui| {
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    "Peta roadmap inti: 66–88 minggu efektif (2–4 jam/minggu) + Sayap GenAI opsional.",
                                    17.5,
                                    color::MUTED,
                                ))
                                .wrap(),
                            );
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    "100% offline — tanpa akun, tanpa server.",
                                    17.5,
                                    color::MUTED,
                                ))
                                .wrap(),
                            );
                        });
                        ui.add_space(safe_bottom + 20.0);
                    });
                });
        });
}

/// Banner progres tersimpan di puncak layar judul dengan tombol lanjut ≥ 48 dp
/// dan konfirmasi 2 langkah sebelum menghapus progres lama.
fn saved_progress_banner(app: &mut App, ui: &mut Ui) {
    let level = get_level_progress(app.state.xp);
    let core_rooms_done = dungeon_data::roadmap::all_topics()
        .iter()
        .filter(|t| app.state.completed_rooms.iter().any(|r| r == &t.id))
        .count();
    let dlc_rooms_done = dungeon_data::roadmap::dlc_floor()
        .topics
        .iter()
        .filter(|t| app.state.completed_rooms.iter().any(|r| r == &t.id))
        .count();
    let rooms_label = if dlc_rooms_done > 0 {
        format!("{core_rooms_done}/28 inti · {dlc_rooms_done}/6 DLC selesai")
    } else {
        format!("{core_rooms_done}/28 ruangan inti selesai")
    };
    let perk_summary = format_avatar_perk_summary(&app.state.avatar_id);
    let confirm_id = ui.make_persistent_id("title_confirm_reset");
    let mut confirming_reset = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(confirm_id))
        .unwrap_or(false);

    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        ui.set_min_width(ui.available_width());
        sprites::icon_pixel_label(ui, UiIcon::Sparkle, "PETUALANGAN TERSIMPAN", 10.5, color::GOLD);
        ui.add_space(8.0);

        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, color::PANEL_DARK);
            ui.painter().rect_stroke(
                rect,
                0.0,
                Stroke::new(2.0, color::GOLD),
                StrokeKind::Inside,
            );
            sprites::draw_avatar(ui.painter(), rect.shrink(6.0), &app.state.avatar_id);

            ui.vertical(|ui| {
                ui.set_max_width(ui.available_width());
                ui.add(
                    egui::Label::new(theme::pixel_text(&app.state.player_name, 11.5, color::CREAM))
                        .wrap(),
                );
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!("Lv.{} ({}) · {} XP", level.level, level.title, app.state.xp),
                        19.0,
                        color::GOLD,
                    ))
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(theme::vt_text(&rooms_label, 18.0, color::GREEN)).wrap(),
                );
                ui.add(
                    egui::Label::new(theme::vt_text(&perk_summary, 17.0, color::CYAN)).wrap(),
                );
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

        ui.add_space(8.0);
        if confirming_reset {
            egui::Frame::default()
                .fill(color::RED_BOX_BG)
                .stroke(Stroke::new(1.5, color::RED))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Hapus semua progres tersimpan dan mulai dari awal?",
                            19.0,
                            RESET_WARNING_FG,
                        ))
                        .wrap(),
                    );
                    ui.add_space(8.0);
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
                    ui.add_space(6.0);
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
                });
        } else if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Trash,
            "Petualangan Baru (hapus progres lama)",
            color::RED_BOX_BG,
            RESET_WARNING_FG,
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

/// Gambar satu kartu kelas avatar pada grid 2×2 (lebar penuh kolom, tinggi seragam ≥ 48 dp).
fn render_avatar_card(ui: &mut Ui, avatar: &Avatar, selected: bool) -> egui::Response {
    let w = ui.available_width().max(theme::TOUCH_MIN);
    let card_h = 68.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, card_h), egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter().with_clip_rect(rect);
        let accent = sprites::parse_hex(&avatar.color);
        let base_bg = if selected {
            color::GOLD_BOX_BG
        } else {
            color::PANEL_DARK
        };
        let fill = if resp.is_pointer_button_down_on() {
            color::PANEL_INNER
        } else if resp.hovered() {
            Color32::from_rgb(
                base_bg.r().saturating_add(12),
                base_bg.g().saturating_add(12),
                base_bg.b().saturating_add(16),
            )
        } else {
            base_bg
        };
        let (stroke_w, stroke_color) = if selected {
            (2.5, color::GOLD)
        } else if resp.hovered() {
            (2.0, color::GOLD)
        } else {
            (1.5, color::BORDER_LIGHT)
        };

        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(
            rect,
            0.0,
            Stroke::new(stroke_w, stroke_color),
            StrokeKind::Inside,
        );

        let sprite_box = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.top() + 22.0),
            Vec2::splat(32.0),
        );
        painter.rect_filled(sprite_box, 0.0, color::ABYSS);
        painter.rect_stroke(
            sprite_box,
            0.0,
            Stroke::new(1.5, if selected { color::GOLD } else { accent }),
            StrokeKind::Inside,
        );
        sprites::draw_avatar(&painter, sprite_box.shrink(4.0), &avatar.id);

        if selected {
            let check_rect = Rect::from_min_size(
                Pos2::new(rect.right() - 16.0, rect.top() + 4.0),
                Vec2::splat(11.0),
            );
            sprites::draw_ui_icon(&painter, check_rect, UiIcon::Check, color::GOLD);
        }

        let name_color = if selected { color::GOLD } else { color::CREAM };
        let max_text_w = (rect.width() - 10.0).max(40.0);
        let galley = painter.layout(
            avatar.name.clone(),
            avatar_name_font(),
            name_color,
            max_text_w,
        );
        let text_x = (rect.center().x - galley.size().x * 0.5).max(rect.left() + 5.0);
        let text_y = rect.top() + 43.0;
        painter.galley(Pos2::new(text_x, text_y), galley, name_color);
    }

    resp
}

/// Formulir petualangan baru: nama + pilih avatar (grid 2×2) + perk aktif + mulai.
fn new_adventure_form(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(
            egui::Label::new(theme::pixel_text("1. NAMA PETUALANG", 10.0, color::GOLD)).wrap(),
        );
        ui.add_space(3.0);

        let mut name = app.title_name.clone();
        let resp = ui.add(
            egui::TextEdit::singleline(&mut name)
                .id_salt("title_player_name")
                .font(egui::TextStyle::Body)
                .char_limit(MAX_PLAYER_NAME_CHARS)
                .desired_width(ui.available_width())
                .min_size(egui::vec2(ui.available_width(), theme::TOUCH_MIN))
                .margin(egui::Margin::symmetric(10, 10))
                .hint_text(DEFAULT_PLAYER_NAME),
        );
        if resp.changed() {
            clamp_player_name(&mut name);
            app.title_name = name;
        }
        ui.add_space(1.0);
        ui.label(theme::vt_text(
            &format!(
                "{}/{} karakter",
                app.title_name.chars().count(),
                MAX_PLAYER_NAME_CHARS
            ),
            16.0,
            color::MUTED,
        ));

        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::pixel_text("2. PILIH KELAS AVATAR", 10.0, color::GOLD)).wrap(),
        );
        ui.add_space(3.0);

        let avatars = &dungeon_data::roadmap::roadmap().avatars;
        let mut chosen_avatar: Option<String> = None;
        let rows: Vec<&[Avatar]> = avatars.chunks(2).collect();
        for (row_idx, pair) in rows.iter().enumerate() {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.columns(2, |cols| {
                for (col_idx, av) in pair.iter().enumerate() {
                    let selected = app.title_avatar == av.id;
                    if render_avatar_card(&mut cols[col_idx], av, selected).clicked() {
                        chosen_avatar = Some(av.id.clone());
                    }
                }
            });
            if row_idx + 1 < rows.len() {
                ui.add_space(5.0);
            }
        }
        if let Some(av_id) = chosen_avatar {
            app.play_sfx(SfxKind::Click);
            app.title_avatar = av_id;
        }

        ui.add_space(5.0);
        // Ringkasan nama + peran + Perk RPG aktif avatar terpilih dalam kotak gelap.
        if let Some(av) = avatars.iter().find(|a| a.id == app.title_avatar) {
            let perk_summary = format_avatar_perk_summary(&av.id);
            egui::Frame::default()
                .fill(color::PANEL_DARK)
                .stroke(Stroke::new(1.5, color::GOLD_DARK))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("{} — {}", av.name, av.role),
                            17.0,
                            color::GOLD,
                        ))
                        .wrap(),
                    );
                    ui.add_space(2.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        sprites::paint_ui_icon(ui, UiIcon::Sparkle, 13.0, color::CYAN);
                        ui.add(
                            egui::Label::new(theme::vt_text(&perk_summary, 16.5, color::CYAN))
                                .wrap(),
                        );
                    });
                });
        }

        ui.add_space(6.0);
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

    #[test]
    fn avatar_perk_summaries_cover_all_four_classes_and_legacy_aliases() {
        assert_eq!(
            format_avatar_perk_summary("alchemist"),
            "Perk: Mata Grimoire — 1× Intip Rumus gratis per Boss"
        );
        assert_eq!(
            format_avatar_perk_summary("knight"),
            "Perk: Disiplin Ulasan — +50% XP Ulasan Harian"
        );
        assert_eq!(
            format_avatar_perk_summary("ranger"),
            "Perk: Radar Petunjuk — +1 Petunjuk otomatis per Ruangan"
        );
        assert_eq!(
            format_avatar_perk_summary("tinker"),
            "Perk: Kapasitor Cadangan — +1 Ramuan Memori per Boss"
        );
        assert_eq!(
            format_avatar_perk_summary("data-knight"),
            format_avatar_perk_summary("knight")
        );
    }

    #[test]
    fn fresh_title_primary_cta_fits_above_fold_at_360x780() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "dungeon_title_cta_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(tmp_dir.clone()));
        app.state.has_started = false;
        app.set_safe_insets(32.0, 24.0);

        let ctx = egui::Context::default();
        theme::install_theme_with_font(&ctx, ReadingFont::Comfortable);
        let raw_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 780.0))),
            ..Default::default()
        };

        for av in &dungeon_data::roadmap::roadmap().avatars {
            app.title_avatar = av.id.clone();
            let expected_perk = get_avatar_perk(&av.id).perk_name;
            let mut cta_rect = None;
            let mut saw_perk = false;
            for _ in 0..2 {
                let mut out = ctx.run_ui(raw_input.clone(), |ui| {
                    egui::CentralPanel::default()
                        .frame(egui::Frame::default().fill(color::ABYSS))
                        .show(ui, |ui| {
                            show_title(&mut app, ui);
                        });
                });
                for clipped in &out.shapes {
                    if let egui::Shape::Text(text) = &clipped.shape {
                        let content = text.galley.text();
                        if content.contains("MULAI PETUALANGAN") {
                            cta_rect = Some(text.visual_bounding_rect());
                        }
                        if content.contains(expected_perk) {
                            saw_perk = true;
                        }
                    }
                }
                out.textures_delta.clear();
            }

            assert!(
                saw_perk,
                "Active RPG perk '{expected_perk}' must be visible for avatar '{}'",
                av.id
            );
            let text_rect = cta_rect.expect("MULAI PETUALANGAN CTA label must be painted");
            // Tombol 48 dp memiliki ~16 dp bantalan bawah + bayangan di bawah teks; pastikan
            // seluruh tombol (text_rect.max.y + 18 dp) tetap di atas gesture bar (780 - 24 = 756 dp).
            assert!(
                text_rect.max.y + 18.0 <= 756.0,
                "CTA button bottom ({:.1}) exceeds safe fold 756.0 for avatar '{}' (text_rect={:?})",
                text_rect.max.y + 18.0,
                av.id,
                text_rect
            );
        }
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
