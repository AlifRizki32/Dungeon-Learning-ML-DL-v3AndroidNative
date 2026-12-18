//! Pengaturan (`SettingsPage.tsx` v2.1.0, paritas penuh v3.1).
//!
//! Profil petualang (nama, avatar & perk kelas), mode font baca persisten,
//! scanline CRT persisten, kurangi gerakan, mode performa visual (`Auto`/`Low`/`High`),
//! pratinjau bebas DLC Lantai 7 (*Sayap GenAI & Agen*), audio chiptune beserta
//! pratinjau 7 trek (M5), skala interval review, ekspor/impor save JSON (M4),
//! dan reset progres 2 langkah.

use dungeon_core::{
    reducer::Action,
    spellbook::get_avatar_perk,
    state::{LearningMode, PerformanceMode, ReadingFontMode},
};
use egui::{Color32, Ui};

use crate::{
    app::App,
    audio::{MusicTrack, SfxKind},
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

const MAX_PLAYER_NAME_CHARS: usize = 28;
const DANGER_TEXT: Color32 = Color32::from_rgb(255, 118, 128);

#[derive(Default)]
pub struct SettingsUi {
    pub confirm_reset: bool,
    pub editing_profile: bool,
    pub profile_name_draft: String,
    pub profile_avatar_draft: String,
    pub show_paste_import: bool,
    pub import_text: String,
}

/// Potong teks secara aman berdasarkan jumlah karakter UTF-8 (bukan byte).
fn clamp_chars_utf8(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        input.to_string()
    } else {
        input.chars().take(max_chars).collect()
    }
}

pub fn show_settings(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Menu, "PENGATURAN", 16.0, color::GREEN);
    ui.add_space(8.0);

    // 1. Profil (edit nama & avatar dengan batas 28 karakter UTF-8 aman + perk kelas).
    show_profile_section(app, ui);
    ui.add_space(8.0);

    // 2. Mode Kedalaman Materi (Pemula / Standar [Bawaan] / Ringkas [Expert]).
    show_learning_mode_section(app, ui);
    ui.add_space(8.0);

    // 3. Font baca persisten, CRT persisten, Kurangi Gerakan, dan Mode Performa Visual.
    show_display_section(app, ui);
    ui.add_space(8.0);

    // 4. Pratinjau Bebas DLC Lantai 7 (Sayap GenAI & Agen — opsional).
    show_dlc_preview_section(app, ui);
    ui.add_space(8.0);

    // 4. Audio chiptune (M5: SFX + BGM + pratinjau 7 trek).
    show_audio_section(app, ui);
    ui.add_space(8.0);

    // 5. Skala interval review.
    show_review_settings_section(app, ui);
    ui.add_space(8.0);

    // 6. Manajemen save (M4: SAF ekspor/impor, salin/tempel JSON, reset 2 langkah).
    show_save_management_section(app, ui);
    ui.add_space(8.0);

    // 7. Tentang.
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Shield, "TENTANG", 11.0, color::GOLD);
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Dungeon Learning ML & DL — v3.1 (Rust native Android). 100% offline dengan 34 topik, 166 chunk, dan 530 latihan.",
                19.0,
                color::CREAM,
            ))
            .wrap(),
        );
        ui.add(
            egui::Label::new(theme::vt_text(
                "Tema & konten paritas penuh v2.1.0. Paket: dungeonlearning.app.",
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
    });
}

fn show_profile_section(app: &mut App, ui: &mut Ui) {
    let avatars = &dungeon_data::roadmap::roadmap().avatars;
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Crown, "PROFIL PETUALANG", 11.0, color::GOLD);
        ui.add_space(6.0);

        if !app.settings.editing_profile {
            let avatar_label = avatars
                .iter()
                .find(|a| a.id == app.state.avatar_id)
                .map(|a| format!("{} — {}", a.name, a.role))
                .unwrap_or_else(|| app.state.avatar_id.clone());
            let perk = get_avatar_perk(&app.state.avatar_id);

            ui.horizontal_top(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(56.0, 56.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 0.0, color::PANEL_DARK);
                ui.painter().rect_stroke(
                    rect,
                    0.0,
                    egui::Stroke::new(2.0, color::GOLD),
                    egui::StrokeKind::Inside,
                );
                sprites::draw_avatar(ui.painter(), rect.shrink(6.0), &app.state.avatar_id);
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(theme::vt_text(&app.state.player_name, 22.0, color::CREAM))
                            .wrap(),
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(&avatar_label, 18.5, color::MUTED)).wrap(),
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("Perk: {}", perk.perk_name),
                            18.0,
                            color::CYAN,
                        ))
                        .wrap(),
                    );
                });
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(perk.perk_description, 17.5, color::MUTED)).wrap(),
            );
            ui.add_space(8.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Sparkle,
                "Ubah Nama & Avatar",
                color::DUNGEON,
                color::CYAN,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.settings.profile_name_draft =
                    clamp_chars_utf8(&app.state.player_name, MAX_PLAYER_NAME_CHARS);
                app.settings.profile_avatar_draft = app.state.avatar_id.clone();
                app.settings.editing_profile = true;
            }
        } else {
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Nama Petualang (maks. 28 karakter):",
                    19.5,
                    color::CREAM,
                ))
                .wrap(),
            );
            let edit_w = ui.available_width().max(theme::TOUCH_MIN);
            let resp = ui.add(
                egui::TextEdit::singleline(&mut app.settings.profile_name_draft)
                    .id_salt("settings_profile_name")
                    .font(egui::TextStyle::Body)
                    .desired_width(edit_w)
                    .min_size(egui::vec2(edit_w, theme::TOUCH_MIN))
                    .hint_text("Petualang Tensor"),
            );
            if resp.changed() {
                app.settings.profile_name_draft =
                    clamp_chars_utf8(&app.settings.profile_name_draft, MAX_PLAYER_NAME_CHARS);
            }
            let char_count = app.settings.profile_name_draft.chars().count();
            ui.label(theme::vt_text(
                &format!("{char_count}/{MAX_PLAYER_NAME_CHARS} karakter"),
                17.5,
                color::MUTED,
            ));

            ui.add_space(6.0);
            ui.label(theme::vt_text("Pilih Avatar:", 19.5, color::CREAM));
            ui.horizontal_wrapped(|ui| {
                for av in avatars {
                    let selected = app.settings.profile_avatar_draft == av.id;
                    let (rect, tile_resp) =
                        ui.allocate_exact_size(egui::vec2(60.0, 60.0), egui::Sense::click());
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
                        egui::StrokeKind::Inside,
                    );
                    sprites::draw_avatar(ui.painter(), rect.shrink(8.0), &av.id);
                    if tile_resp.clicked() {
                        app.play_sfx(SfxKind::Click);
                        app.settings.profile_avatar_draft = av.id.clone();
                    }
                }
            });
            if let Some(av) = avatars
                .iter()
                .find(|a| a.id == app.settings.profile_avatar_draft)
            {
                let draft_perk = get_avatar_perk(&av.id);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!("{} — {}", av.name, av.role),
                        19.0,
                        color::GOLD,
                    ))
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!("Perk {}: {}", draft_perk.perk_name, draft_perk.perk_description),
                        17.5,
                        color::CYAN,
                    ))
                    .wrap(),
                );
            }
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                if theme::pixel_icon_button_full_width(
                    &mut cols[0],
                    UiIcon::Check,
                    "Simpan Profil",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    let trimmed = app.settings.profile_name_draft.trim();
                    let clean_name = if trimmed.is_empty() {
                        "Petualang Tensor".to_string()
                    } else {
                        clamp_chars_utf8(trimmed, MAX_PLAYER_NAME_CHARS)
                    };
                    let avatar_id = if app.settings.profile_avatar_draft.trim().is_empty() {
                        app.state.avatar_id.clone()
                    } else {
                        app.settings.profile_avatar_draft.clone()
                    };
                    app.apply(Action::UpdateProfile {
                        name: clean_name,
                        avatar_id,
                    });
                    app.play_sfx(SfxKind::Click);
                    app.settings.editing_profile = false;
                    app.toast = Some("Profil petualang diperbarui.".to_string());
                }
                if theme::pixel_icon_button_full_width(
                    &mut cols[1],
                    UiIcon::Cross,
                    "Batal",
                    color::DUNGEON,
                    color::CREAM,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.settings.editing_profile = false;
                }
            });
        }
    });
}

#[inline]
fn learning_mode_accent(mode: LearningMode) -> Color32 {
    match mode {
        LearningMode::Beginner => color::GREEN,
        LearningMode::Standard => color::CYAN,
        LearningMode::Expert => color::GOLD,
    }
}

#[inline]
fn learning_mode_colors(mode: LearningMode, active: bool) -> (Color32, Color32) {
    if active {
        (learning_mode_accent(mode), color::ABYSS)
    } else {
        (color::DUNGEON, color::CREAM)
    }
}

fn show_learning_mode_section(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Cyan, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::GradCap,
            "MODE KEDALAMAN MATERI",
            11.0,
            color::CYAN,
        );
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Atur gaya penyampaian Scroll, Pelajaran Chunk, dan Dekoder Simbol kapan saja tanpa mengubah progres XP atau kuis.",
                18.5,
                color::CREAM,
            ))
            .wrap(),
        );
        ui.add_space(6.0);

        let gap = 4.0_f32;
        let col_w = ((ui.available_width() - gap * 2.0) / 3.0)
            .floor()
            .max(theme::TOUCH_MIN);
        let mut chosen_mode: Option<LearningMode> = None;
        egui::Grid::new("settings_learning_mode_grid")
            .num_columns(3)
            .spacing([gap, 4.0])
            .min_col_width(col_w)
            .max_col_width(col_w)
            .show(ui, |ui| {
                for mode in LearningMode::ALL {
                    ui.push_id(("settings_learning_mode", mode as u8), |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(col_w, theme::TOUCH_MIN),
                            egui::Layout::top_down(egui::Align::Min),
                            |ui| {
                                ui.set_width(col_w);
                                ui.set_max_width(col_w);
                                let active = app.state.learning_mode == mode;
                                let (bg, fg) = learning_mode_colors(mode, active);
                                if theme::pixel_button_full_width(ui, mode.label_id(), bg, fg)
                                    .clicked()
                                {
                                    chosen_mode = Some(mode);
                                }
                            },
                        );
                    });
                }
                ui.end_row();
            });
        if let Some(mode) = chosen_mode {
            let changed = app.state.learning_mode != mode;
            app.set_learning_mode(mode);
            if changed {
                app.show_toast(format!("Mode belajar diubah ke {}.", mode.full_label_id()));
            }
        }

        ui.add_space(6.0);
        let descriptions = [
            (
                LearningMode::Beginner,
                "Pemula",
                "Bahasa sederhana dulu, analogi harian, legenda arti simbol terbuka & contoh pelan.",
            ),
            (
                LearningMode::Standard,
                "Standar [Bawaan]",
                "Alur seimbang v2.1 dengan chip Dekoder Simbol siap ketuk kapan saja.",
            ),
            (
                LearningMode::Expert,
                "Ringkas [Expert]",
                "Intisari padat, nuansa produksi & lompat cepat langsung ke latihan.",
            ),
        ];

        egui::Frame::default()
            .fill(color::PANEL_DARK)
            .stroke(egui::Stroke::new(1.5, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for (idx, (mode, title, desc)) in descriptions.into_iter().enumerate() {
                    if idx > 0 {
                        ui.add_space(4.0);
                    }
                    let active = app.state.learning_mode == mode;
                    let title_color = if active {
                        learning_mode_accent(mode)
                    } else {
                        color::CREAM
                    };
                    let body_color = if active { color::CREAM } else { color::MUTED };
                    let heading = if active {
                        format!("{title} [Aktif]")
                    } else {
                        title.to_string()
                    };
                    ui.add(egui::Label::new(theme::vt_text(&heading, 18.5, title_color)).wrap());
                    ui.add(egui::Label::new(theme::vt_text(desc, 17.5, body_color)).wrap());
                }
            });
    });
}

fn show_display_section(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Book, "FONT BACA & TAMPILAN", 11.0, color::GOLD);
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Mode Font Baca Materi & Kuis:",
                19.5,
                color::CREAM,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
        ui.columns(2, |cols| {
            let is_comfortable = app.state.reading_font == ReadingFontMode::Comfortable;
            let (bg, fg) = if is_comfortable {
                (color::GREEN, color::ABYSS)
            } else {
                (color::DUNGEON, color::CREAM)
            };
            if theme::pixel_icon_button_full_width(
                &mut cols[0],
                UiIcon::Book,
                "Nyaman (Jakarta)",
                bg,
                fg,
            )
            .clicked()
            {
                app.set_reading_font(cols[0].ctx(), ReadingFont::Comfortable);
                app.play_sfx(SfxKind::Click);
            }

            let is_retro = app.state.reading_font == ReadingFontMode::Pixel;
            let (bg, fg) = if is_retro {
                (color::GREEN, color::ABYSS)
            } else {
                (color::DUNGEON, color::CREAM)
            };
            if theme::pixel_icon_button_full_width(
                &mut cols[1],
                UiIcon::Scroll,
                "Retro (VT323)",
                bg,
                fg,
            )
            .clicked()
            {
                app.set_reading_font(cols[1].ctx(), ReadingFont::Retro);
                app.play_sfx(SfxKind::Click);
            }
        });
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Judul piksel Press Start 2P tetap aktif; opsi ini hanya mengganti font baca paragraf materi dan soal kuis.",
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
        ui.add_space(6.0);

        // Toggle Scanline CRT persisten (bawaan MATI demi keterbacaan & hemat GPU).
        let crt_active = app.state.crt_scanlines;
        if theme::pixel_icon_button_full_width(
            ui,
            if crt_active {
                UiIcon::Check
            } else {
                UiIcon::Eye
            },
            if crt_active {
                "Scanline CRT: AKTIF"
            } else {
                "Scanline CRT: MATI (Hemat GPU)"
            },
            if crt_active {
                color::GREEN_DARK
            } else {
                color::DUNGEON
            },
            color::CREAM,
        )
        .clicked()
        {
            app.set_crt_scanlines(!app.state.crt_scanlines);
            app.play_sfx(SfxKind::Click);
        }
        if app.state.crt_scanlines && app.state.reduce_motion {
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Catatan: Scanline CRT ditahan otomatis saat Kurangi Gerakan aktif.",
                    18.0,
                    color::GOLD,
                ))
                .wrap(),
            );
        }
        ui.add_space(6.0);

        // Toggle Kurangi Gerakan (Reduce Motion).
        let rm_active = app.state.reduce_motion;
        if theme::pixel_icon_button_full_width(
            ui,
            if rm_active {
                UiIcon::Check
            } else {
                UiIcon::Sparkle
            },
            if rm_active {
                "Kurangi Gerakan: AKTIF"
            } else {
                "Kurangi Gerakan: MATI"
            },
            if rm_active {
                color::GREEN_DARK
            } else {
                color::DUNGEON
            },
            color::CREAM,
        )
        .clicked()
        {
            app.apply(Action::ToggleReduceMotion);
            app.play_sfx(SfxKind::Click);
        }
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Saat aktif, seluruh animasi ambien, getaran layar, dan partikel dimatikan otomatis (0% CPU saat diam).",
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Mode Performa Visual & Animasi (Auto / Low / High) — 3 chip sejajar >= 48 dp.
        ui.add(
            egui::Label::new(theme::vt_text(
                "Mode Performa Visual & Animasi (Baterai & Portal 3D):",
                19.5,
                color::CREAM,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
        let perf_modes = [
            (PerformanceMode::Auto, "Auto"),
            (PerformanceMode::Low, "Low"),
            (PerformanceMode::High, "High"),
        ];
        ui.columns(3, |cols| {
            for (idx, (mode, label)) in perf_modes.into_iter().enumerate() {
                let active = app.state.performance_mode == mode;
                let (bg, fg) = if active {
                    (color::GREEN, color::ABYSS)
                } else {
                    (color::DUNGEON, color::CREAM)
                };
                if theme::pixel_button_full_width(&mut cols[idx], label, bg, fg).clicked() {
                    app.apply(Action::SetPerformanceMode(mode));
                    app.play_sfx(SfxKind::Click);
                }
            }
        });
        ui.add_space(4.0);
        let perf_hint = match app.state.performance_mode {
            PerformanceMode::Auto => {
                "Auto: Animasi piksel 16-bit seimbang (efek interaktif 60 FPS + obor/sprite ambien hemat baterai 16 FPS)."
            }
            PerformanceMode::Low => {
                "Low: Hemat baterai / minim gerak (matikan animasi ambien & partikel, tetap 0% CPU saat diam)."
            }
            PerformanceMode::High => {
                "High: Animasi penuh 60 FPS dengan partikel konfeti, obor & kilau piksel maksimal."
            }
        };
        ui.add(egui::Label::new(theme::vt_text(perf_hint, 18.0, color::MUTED)).wrap());

        if app.state.reduce_motion && app.state.performance_mode != PerformanceMode::Low {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Catatan: Kurangi Gerakan sedang aktif — profil animasi diturunkan otomatis ke mode minimal.",
                    18.0,
                    color::GOLD,
                ))
                .wrap(),
            );
        }

        ui.add_space(8.0);
        let motion_minimized =
            app.state.reduce_motion || app.state.performance_mode == PerformanceMode::Low;
        let (test_bg, test_fg) = if motion_minimized {
            (color::DUNGEON, color::MUTED)
        } else {
            (color::PURPLE_BOX_BG, color::GOLD)
        };
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Sparkle,
            "Tes Efek Animasi",
            test_bg,
            test_fg,
        )
        .clicked()
        {
            if motion_minimized {
                app.play_sfx(SfxKind::Click);
                app.show_toast(
                    "Animasi sedang diminimalkan (Kurangi Gerakan / Mode Low aktif). Ubah ke Auto atau High untuk melihat efek piksel.",
                );
            } else {
                app.motion.trigger_confetti_shower();
                app.motion
                    .trigger_popup("EFEK PIKSEL AKTIF!", color::GOLD, None);
                app.audio.play_sfx(SfxKind::Victory);
            }
        }
    });
}

fn show_dlc_preview_section(app: &mut App, ui: &mut Ui) {
    let preview_active = app.state.unlocked_dlc_preview;
    let boss3_defeated = app.state.defeated_bosses.iter().any(|b| b == "boss-3");

    theme::pixel_box(ui, PixelBox::Purple, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Dlc,
            "PRATINJAU DLC LANTAI 7",
            11.0,
            color::PURPLE_LIGHT,
        );
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Buka Lantai 7 — Sayap GenAI & Agen (6 topik ekspansi + Boss 7) lebih awal tanpa perlu mengalahkan Boss Lantai 3 terlebih dulu.",
                19.0,
                color::CREAM,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Mode ini opsional ketat: tidak pernah mengubah kunci Lantai 4 maupun Menara Master (Lantai 6), serta tidak mengubah target progres kurikulum inti.",
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
        ui.add_space(6.0);

        let (status_text, status_color) = if boss3_defeated {
            (
                "Status: Boss Lantai 3 sudah dikalahkan — Sayap GenAI (Lantai 7) terbuka secara alami.",
                color::GREEN,
            )
        } else if preview_active {
            (
                "Status: Pratinjau aktif — Sayap GenAI (Lantai 7) siap diakses dari Peta Dungeon.",
                color::PURPLE_LIGHT,
            )
        } else {
            (
                "Status: Terkunci sampai Boss Lantai 3 dikalahkan (atau aktifkan pratinjau di bawah).",
                color::MUTED,
            )
        };
        ui.add(egui::Label::new(theme::vt_text(status_text, 18.0, status_color)).wrap());
        ui.add_space(6.0);

        if theme::pixel_icon_button_full_width(
            ui,
            if preview_active {
                UiIcon::Check
            } else {
                UiIcon::Dlc
            },
            if preview_active {
                "Pratinjau Sayap GenAI: AKTIF"
            } else {
                "Pratinjau Sayap GenAI: MATI"
            },
            if preview_active {
                color::PURPLE
            } else {
                color::DUNGEON
            },
            color::CREAM,
        )
        .clicked()
        {
            app.apply(Action::SetUnlockedDlcPreview(
                !app.state.unlocked_dlc_preview,
            ));
            app.play_sfx(SfxKind::Click);
        }
    });
}

fn show_audio_section(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Music, "AUDIO CHIPTUNE", 11.0, color::GOLD);
        ui.add_space(6.0);

        // SFX toggle + Tes SFX (2 kolom sejajar lebar penuh).
        ui.columns(2, |cols| {
            let sfx_on = app.state.sound_enabled;
            if theme::pixel_icon_button_full_width(
                &mut cols[0],
                if sfx_on {
                    UiIcon::SoundOn
                } else {
                    UiIcon::SoundOff
                },
                if sfx_on {
                    "SFX: AKTIF"
                } else {
                    "SFX: MATI"
                },
                if sfx_on {
                    color::GREEN_DARK
                } else {
                    color::DUNGEON
                },
                color::CREAM,
            )
            .clicked()
            {
                app.apply(Action::ToggleSound);
                if app.state.sound_enabled {
                    app.play_sfx(SfxKind::Click);
                }
            }

            if theme::pixel_icon_button_full_width(
                &mut cols[1],
                UiIcon::Sparkle,
                "Tes SFX",
                color::GOLD_DARK,
                color::CREAM,
            )
            .clicked()
            {
                if app.state.sound_enabled {
                    app.play_sfx(SfxKind::Victory);
                } else {
                    app.toast =
                        Some("Aktifkan SFX dulu untuk mendengar tes efek suara.".to_string());
                }
            }
        });

        ui.add_space(6.0);
        let sfx_pct = (app.state.sfx_volume * 100.0).round() as i32;
        ui.label(theme::vt_text(
            &format!("Volume Efek Suara: {sfx_pct}%"),
            19.0,
            color::CREAM,
        ));
        let mut sfx = app.state.sfx_volume;
        if theme::pixel_slider(ui, &mut sfx, 0.0..=1.0, Some(0.05)).changed() {
            app.apply(Action::SetSfxVolume { volume: sfx });
        }

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);

        // Musik toggle + volume.
        let music_on = app.state.music_enabled;
        if theme::pixel_icon_button_full_width(
            ui,
            if music_on {
                UiIcon::Music
            } else {
                UiIcon::SoundOff
            },
            if music_on {
                "Musik Latar (BGM): AKTIF"
            } else {
                "Musik Latar (BGM): MATI"
            },
            if music_on {
                color::GREEN_DARK
            } else {
                color::DUNGEON
            },
            color::CREAM,
        )
        .clicked()
        {
            app.apply(Action::ToggleMusic);
            app.play_sfx(SfxKind::Click);
        }

        ui.add_space(6.0);
        let music_pct = (app.state.music_volume * 100.0).round() as i32;
        ui.label(theme::vt_text(
            &format!("Volume Musik: {music_pct}%"),
            19.0,
            color::CREAM,
        ));
        let mut mvol = app.state.music_volume;
        if theme::pixel_slider(ui, &mut mvol, 0.0..=1.0, Some(0.05)).changed() {
            app.apply(Action::SetMusicVolume { volume: mvol });
        }

        ui.add_space(6.0);
        sprites::icon_pixel_label(
            ui,
            UiIcon::Music,
            "PRATINJAU 7 TREK BGM",
            10.0,
            color::CYAN,
        );
        ui.add_space(4.0);

        let previewing = app.audio.previewing_track();
        if let Some(active_track) = previewing {
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Stop,
                &format!("Hentikan Pratinjau ({})", active_track.title()),
                color::RED_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.audio.stop_preview();
            }
            ui.add_space(4.0);
        }

        for (idx, track) in MusicTrack::ALL.iter().copied().enumerate() {
            if idx > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            let is_playing = previewing == Some(track);
            ui.horizontal_top(|ui| {
                let btn_resp = if is_playing {
                    theme::pixel_icon_button(
                        ui,
                        UiIcon::Stop,
                        "Stop",
                        color::RED_DARK,
                        color::CREAM,
                    )
                } else {
                    theme::pixel_icon_button(
                        ui,
                        UiIcon::Play,
                        "Putar",
                        color::DUNGEON,
                        color::CYAN,
                    )
                };
                if btn_resp.clicked() {
                    if is_playing {
                        app.audio.stop_preview();
                    } else {
                        app.audio.preview_track(track);
                    }
                }
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &format!("{} ({} BPM)", track.title(), track.bpm()),
                            19.5,
                            if is_playing {
                                color::GREEN
                            } else {
                                color::CREAM
                            },
                        ))
                        .wrap(),
                    );
                    ui.add(
                        egui::Label::new(theme::vt_text(track.subtitle(), 17.5, color::MUTED))
                            .wrap(),
                    );
                });
            });
        }
    });
}

fn show_review_settings_section(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Refresh, "ULASAN HARIAN", 11.0, color::GOLD);
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "Skala Interval Review: {:.1}x",
                    app.state.settings.interval_scale
                ),
                19.5,
                color::CREAM,
            ))
            .wrap(),
        );
        let mut scale = app.state.settings.interval_scale;
        if theme::pixel_slider(ui, &mut scale, 0.5..=2.0, Some(0.1)).changed() {
            app.apply(Action::SetIntervalScale { scale });
        }
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Skala 0,5x = kartu kembali lebih cepat; 2,0x = lebih lambat.",
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
    });
}

fn show_save_management_section(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Scroll, "MANAJEMEN SAVE", 11.0, color::GOLD);
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Progres tersimpan otomatis secara lokal (atomik + cadangan .bak). Kompatibel dengan file ekspor JSON v2 (maks. 1 MB).",
                18.5,
                color::MUTED,
            ))
            .wrap(),
        );
        ui.add_space(6.0);

        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Scroll,
            "Ekspor File Save (.json)",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.trigger_saf_export();
        }
        ui.add_space(6.0);

        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Book,
            "Salin JSON Save",
            color::DUNGEON,
            color::CYAN,
        )
        .clicked()
        {
            match app.export_json_string() {
                Ok(json) => {
                    app.copy_text_to_clipboard(ui.ctx(), &json, "Save JSON disalin!");
                }
                Err(err) => {
                    app.play_sfx(SfxKind::Fizzle);
                    app.toast = Some(format!("Gagal mengekspor save: {err}"));
                }
            }
        }
        ui.add_space(6.0);

        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Refresh,
            "Impor File Save (.json)",
            color::GOLD_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.trigger_saf_import();
        }
        ui.add_space(6.0);

        // Expandable kotak tempel JSON Save (dari v2).
        if theme::pixel_icon_button_full_width(
            ui,
            if app.settings.show_paste_import {
                UiIcon::Cross
            } else {
                UiIcon::Plus
            },
            if app.settings.show_paste_import {
                "Tutup Tempel JSON Save"
            } else {
                "Tempel JSON Save (dari v2)"
            },
            color::DUNGEON,
            color::GOLD,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            app.settings.show_paste_import = !app.settings.show_paste_import;
        }

        if app.settings.show_paste_import {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Tempel isi berkas ekspor JSON v2/v3 di bawah, lalu ketuk Pratinjau & Impor:",
                    18.5,
                    color::CREAM,
                ))
                .wrap(),
            );
            ui.add_space(4.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Scroll,
                "Tempel dari Clipboard",
                color::DUNGEON,
                color::CYAN,
            )
            .clicked()
            {
                match app.read_text_from_clipboard() {
                    Some(text) if !text.trim().is_empty() => {
                        app.play_sfx(SfxKind::Click);
                        app.settings.import_text = text;
                        app.toast = Some("Teks JSON ditempel dari clipboard.".to_string());
                    }
                    _ => {
                        app.play_sfx(SfxKind::Fizzle);
                        app.toast = Some("Clipboard kosong atau tidak berisi teks.".to_string());
                    }
                }
            }
            ui.add_space(6.0);
            let edit_w = ui.available_width().max(theme::TOUCH_MIN);
            ui.add(
                egui::TextEdit::multiline(&mut app.settings.import_text)
                    .id_salt("settings_import_json")
                    .font(egui::TextStyle::Monospace)
                    .desired_width(edit_w)
                    .desired_rows(5)
                    .hint_text("{\"key\":\"dungeon-ml-dl:v1\", ...}"),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if theme::pixel_icon_button(
                    ui,
                    UiIcon::Check,
                    "Pratinjau & Impor",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    let raw = app.settings.import_text.trim().to_string();
                    if raw.is_empty() {
                        app.play_sfx(SfxKind::Fizzle);
                        app.toast = Some("Tempel teks JSON save terlebih dahulu.".to_string());
                    } else {
                        app.prepare_import_from_text(&raw);
                    }
                }
                if theme::pixel_icon_button(
                    ui,
                    UiIcon::Trash,
                    "Bersihkan",
                    color::DUNGEON,
                    color::CREAM,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.settings.import_text.clear();
                }
            });
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(6.0);

        // Reset progres (konfirmasi eksplisit 2 langkah).
        if !app.settings.confirm_reset {
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Trash,
                "Reset Progres",
                color::RED_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.settings.confirm_reset = true;
            }
        } else {
            theme::pixel_box(ui, PixelBox::Red, |ui| {
                ui.add(
                    egui::Label::new(theme::vt_text(
                        "Yakin hapus SEMUA progres, relik, riwayat sesi, dan berkas save lokal? Tindakan ini tidak bisa dibatalkan.",
                        19.5,
                        DANGER_TEXT,
                    ))
                    .wrap(),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if theme::pixel_icon_button(
                        ui,
                        UiIcon::Trash,
                        "Ya, Hapus Semua",
                        color::RED_DARK,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        app.settings.confirm_reset = false;
                        app.settings.editing_profile = false;
                        app.settings.show_paste_import = false;
                        app.settings.import_text.clear();
                        app.reset_all_progress();
                    }
                    if theme::pixel_icon_button(
                        ui,
                        UiIcon::Cross,
                        "Batal",
                        color::DUNGEON,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        app.play_sfx(SfxKind::Click);
                        app.settings.confirm_reset = false;
                    }
                });
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_core::formulas::is_floor_unlocked_with_dlc;

    fn make_test_app(tag: &str) -> (App, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_settings_test_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        (app, dir)
    }

    fn render_settings_at_width(app: &mut App, width: f32) -> f32 {
        let ctx = egui::Context::default();
        theme::install_theme_with_font(&ctx, app.reading_font);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 780.0),
            )),
            ..Default::default()
        };
        let mut max_right = 0.0_f32;
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("settings_test_scroll", width as i32))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        show_settings(app, ui);
                        max_right = ui.min_rect().right();
                    });
            });
        });
        out.textures_delta.clear();
        max_right
    }

    #[test]
    fn profile_name_clamp_is_utf8_char_safe() {
        let ascii = "123456789012345678901234567890";
        assert_eq!(clamp_chars_utf8(ascii, 28).chars().count(), 28);

        let multibyte = "é".repeat(35);
        let clamped = clamp_chars_utf8(&multibyte, 28);
        assert_eq!(clamped.chars().count(), 28);

        let emoji_mix = "Alya\u{1F680}Tensor".repeat(5);
        let clamped_mix = clamp_chars_utf8(&emoji_mix, 28);
        assert_eq!(clamped_mix.chars().count(), 28);
    }

    #[test]
    fn settings_contains_zero_mentor_ai_references() {
        let src = include_str!("settings.rs").to_ascii_lowercase();
        let forbidden = concat!("mentor", " ai");
        assert!(
            !src.contains(forbidden),
            "settings.rs must never mention forbidden AI companion per SPEC.md §2"
        );
    }

    #[test]
    fn settings_renders_all_states_at_320dp_and_360dp_without_overflow() {
        let (mut app, dir) = make_test_app("layout");

        for width in [320.0_f32, 360.0_f32] {
            // 1. Default view
            app.settings = SettingsUi::default();
            let r = render_settings_at_width(&mut app, width);
            assert!(r <= width + 0.5, "default settings overflowed {width}dp: {r}");

            // 2. Editing profile + CRT + Reduce Motion + DLC Preview + Low Perf + Retro font
            app.settings.editing_profile = true;
            app.settings.profile_name_draft = "Penjelajah Tensor Hebat".to_string();
            app.settings.profile_avatar_draft = "ranger".to_string();
            app.set_crt_scanlines(true);
            app.state.reduce_motion = true;
            app.apply(Action::SetPerformanceMode(PerformanceMode::Low));
            app.apply(Action::SetUnlockedDlcPreview(true));
            app.state.reading_font = ReadingFontMode::Pixel;
            app.reading_font = ReadingFont::Retro;
            let r = render_settings_at_width(&mut app, width);
            assert!(
                r <= width + 0.5,
                "edit+active settings overflowed {width}dp: {r}"
            );

            // 3. Paste import + Confirm reset + High Perf + Boss-3 defeated
            app.settings.editing_profile = false;
            app.settings.show_paste_import = true;
            app.settings.confirm_reset = true;
            app.apply(Action::SetPerformanceMode(PerformanceMode::High));
            app.state.defeated_bosses = vec!["boss-3".to_string()];
            let r = render_settings_at_width(&mut app, width);
            assert!(
                r <= width + 0.5,
                "paste+reset settings overflowed {width}dp: {r}"
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_persists_font_crt_perf_dlc_preview_and_profile_update() {
        let (mut app, dir) = make_test_app("actions");
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        // Reading font persists via app.set_reading_font
        app.set_reading_font(&ctx, ReadingFont::Retro);
        assert_eq!(app.state.reading_font, ReadingFontMode::Pixel);
        assert_eq!(app.reading_font, ReadingFont::Retro);
        app.set_reading_font(&ctx, ReadingFont::Comfortable);
        assert_eq!(app.state.reading_font, ReadingFontMode::Comfortable);
        assert_eq!(app.reading_font, ReadingFont::Comfortable);

        // CRT scanlines persist via app.set_crt_scanlines
        assert!(!app.state.crt_scanlines);
        app.set_crt_scanlines(true);
        assert!(app.state.crt_scanlines);
        assert!(app.crt_enabled);
        app.set_crt_scanlines(false);
        assert!(!app.state.crt_scanlines);
        assert!(!app.crt_enabled);

        // Performance mode cycles cleanly
        assert_eq!(app.state.performance_mode, PerformanceMode::Auto);
        app.apply(Action::SetPerformanceMode(PerformanceMode::Low));
        assert_eq!(app.state.performance_mode, PerformanceMode::Low);
        app.apply(Action::SetPerformanceMode(PerformanceMode::High));
        assert_eq!(app.state.performance_mode, PerformanceMode::High);

        // DLC preview opens Floor 7 early WITHOUT unlocking Floor 4 or Floor 6
        assert!(!app.state.unlocked_dlc_preview);
        assert!(!is_floor_unlocked_with_dlc(
            7,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview
        ));
        app.apply(Action::SetUnlockedDlcPreview(true));
        assert!(app.state.unlocked_dlc_preview);
        assert!(is_floor_unlocked_with_dlc(
            7,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview
        ));
        assert!(!is_floor_unlocked_with_dlc(
            4,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview
        ));
        assert!(!is_floor_unlocked_with_dlc(
            6,
            &app.state.defeated_bosses,
            app.state.unlocked_dlc_preview
        ));

        // UpdateProfile updates name & avatar without touching progress/XP
        app.state.xp = 420;
        app.apply(Action::UpdateProfile {
            name: "Alif Ksatria".to_string(),
            avatar_id: "knight".to_string(),
        });
        assert_eq!(app.state.player_name, "Alif Ksatria");
        assert_eq!(app.state.avatar_id, "knight");
        assert_eq!(app.state.xp, 420);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_motion_modes_render_cleanly_at_compact_heights_and_widths() {
        let (mut app, dir) = make_test_app("motion_modes");

        for (mode, reduce_motion) in [
            (PerformanceMode::Auto, false),
            (PerformanceMode::Low, false),
            (PerformanceMode::High, false),
            (PerformanceMode::Auto, true),
            (PerformanceMode::High, true),
        ] {
            app.apply(Action::SetPerformanceMode(mode));
            app.state.reduce_motion = reduce_motion;

            let expected = crate::ui::motion::MotionQuality::resolve(reduce_motion, mode);
            if reduce_motion || mode == PerformanceMode::Low {
                assert!(expected.is_minimal());
            } else {
                assert!(!expected.is_minimal());
            }

            for (w, h) in [(320.0_f32, 640.0_f32), (360.0, 640.0), (360.0, 780.0)] {
                let ctx = egui::Context::default();
                theme::install_theme_with_font(&ctx, app.reading_font);
                let raw = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(w, h),
                    )),
                    ..Default::default()
                };
                let mut max_right = 0.0_f32;
                let mut out = ctx.run_ui(raw, |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("settings_motion_test", w as i32, h as i32))
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                show_settings(&mut app, ui);
                                max_right = ui.min_rect().right();
                            });
                    });
                });
                out.textures_delta.clear();
                assert!(
                    max_right <= w + 0.5,
                    "settings motion card overflowed {w}x{h} (mode={mode:?}, rm={reduce_motion}): {max_right}"
                );
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn settings_learning_mode_card_persists_and_renders_without_overflow() {
        let (mut app, dir) = make_test_app("learning_mode");
        assert_eq!(app.state.learning_mode, LearningMode::Standard);

        for mode in LearningMode::ALL {
            app.set_learning_mode(mode);
            assert_eq!(app.state.learning_mode, mode);

            for font in [ReadingFont::Comfortable, ReadingFont::Retro] {
                app.reading_font = font;
                for width in [320.0_f32, 360.0_f32] {
                    let ctx = egui::Context::default();
                    theme::install_theme_with_font(&ctx, font);
                    let raw = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(width, 780.0),
                        )),
                        ..Default::default()
                    };
                    let mut max_right = 0.0_f32;
                    let mut saw_header = false;
                    let mut saw_pemula = false;
                    let mut saw_standar = false;
                    let mut saw_ringkas = false;
                    let mut out = ctx.run_ui(raw, |ui| {
                        egui::CentralPanel::default().show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt(("settings_lm_test", mode as u8, width as i32))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    show_learning_mode_section(&mut app, ui);
                                    max_right = ui.min_rect().right();
                                });
                        });
                    });
                    for clipped in &out.shapes {
                        if let egui::Shape::Text(text) = &clipped.shape {
                            let content = text.galley.text();
                            if content.contains("MODE KEDALAMAN MATERI") {
                                saw_header = true;
                            }
                            if content == "Pemula" {
                                saw_pemula = true;
                            }
                            if content == "Standar" {
                                saw_standar = true;
                            }
                            if content == "Ringkas" {
                                saw_ringkas = true;
                            }
                        }
                    }
                    out.textures_delta.clear();
                    assert!(saw_header, "MODE KEDALAMAN MATERI header must render");
                    assert!(
                        saw_pemula && saw_standar && saw_ringkas,
                        "All 3 mode buttons must render at {width}dp (font={font:?})"
                    );
                    assert!(
                        max_right <= width + 0.5,
                        "LearningMode card overflowed {width}dp (mode={mode:?}, font={font:?}): {max_right}"
                    );
                }
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}


