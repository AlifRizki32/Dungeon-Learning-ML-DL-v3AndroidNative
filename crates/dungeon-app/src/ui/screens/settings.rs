//! Pengaturan (`SettingsPage.tsx` v2, 503 baris).
//!
//! Profil petualang (nama & avatar), mode font baca (SPEC v1.3), audio chiptune
//! beserta pratinjau 7 trek (M5), scanline CRT & kurangi gerakan, skala interval
//! review, ekspor/impor save JSON (M4), dan reset progres 2 langkah.

use dungeon_core::reducer::Action;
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

    // 1. Profil (edit nama & avatar dengan batas 28 karakter UTF-8 aman).
    show_profile_section(app, ui);
    ui.add_space(8.0);

    // 2. Font baca (SPEC v1.3) & tampilan (CRT + Kurangi Gerakan).
    show_display_section(app, ui);
    ui.add_space(8.0);

    // 3. Audio chiptune (M5: SFX + BGM + pratinjau 7 trek).
    show_audio_section(app, ui);
    ui.add_space(8.0);

    // 4. Skala interval review.
    show_review_settings_section(app, ui);
    ui.add_space(8.0);

    // 5. Manajemen save (M4: SAF ekspor/impor, salin/tempel JSON, reset 2 langkah).
    show_save_management_section(app, ui);
    ui.add_space(8.0);

    // 6. Tentang.
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Shield, "TENTANG", 11.0, color::GOLD);
        ui.add_space(4.0);
        ui.label(theme::vt_text(
            "Dungeon Learning ML & DL — v3.0 (Rust native Android). 100% offline, tanpa AI Mentor.",
            19.0,
            color::CREAM,
        ));
        ui.label(theme::vt_text(
            "Tema & konten dari v2 (React/TypeScript). Paket: dungeonlearning.app.",
            18.0,
            color::MUTED,
        ));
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
                });
            });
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
            ui.label(theme::vt_text(
                "Nama Petualang (maks. 28 karakter):",
                19.5,
                color::CREAM,
            ));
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
                ui.label(theme::vt_text(
                    &format!("{} — {}", av.name, av.role),
                    19.0,
                    color::GOLD,
                ));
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
                    app.apply(Action::StartAdventure {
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

fn show_display_section(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Book, "FONT BACA & TAMPILAN", 11.0, color::GOLD);
        ui.add_space(6.0);
        ui.label(theme::vt_text("Mode Font Baca Materi & Kuis:", 19.5, color::CREAM));
        ui.add_space(4.0);
        ui.columns(2, |cols| {
            let is_comfortable = app.reading_font == ReadingFont::Comfortable;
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

            let is_retro = app.reading_font == ReadingFont::Retro;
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
        ui.label(theme::vt_text(
            "Judul piksel Press Start 2P tetap aktif; opsi ini hanya mengganti font baca.",
            18.0,
            color::MUTED,
        ));
        ui.add_space(6.0);

        // Toggle Scanline CRT (bawaan MATI demi hemat GPU).
        let crt_active = app.crt_enabled;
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
            app.crt_enabled = !app.crt_enabled;
            app.play_sfx(SfxKind::Click);
        }
        if app.crt_enabled && app.state.reduce_motion {
            ui.label(theme::vt_text(
                "Catatan: Scanline CRT ditahan otomatis saat Kurangi Gerakan aktif.",
                18.0,
                color::GOLD,
            ));
        }
        ui.add_space(6.0);

        // Toggle Kurangi Gerakan.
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
        ui.label(theme::vt_text(
            &format!(
                "Skala Interval Review: {:.1}x",
                app.state.settings.interval_scale
            ),
            19.5,
            color::CREAM,
        ));
        let mut scale = app.state.settings.interval_scale;
        if theme::pixel_slider(ui, &mut scale, 0.5..=2.0, Some(0.1)).changed() {
            app.apply(Action::SetIntervalScale { scale });
        }
        ui.add_space(2.0);
        ui.label(theme::vt_text(
            "Skala 0,5x = kartu kembali lebih cepat; 2,0x = lebih lambat.",
            18.0,
            color::MUTED,
        ));
    });
}

fn show_save_management_section(app: &mut App, ui: &mut Ui) {
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Scroll, "MANAJEMEN SAVE", 11.0, color::GOLD);
        ui.add_space(4.0);
        ui.label(theme::vt_text(
            "Progres tersimpan otomatis secara lokal (atomik + cadangan .bak). Kompatibel dengan file ekspor JSON v2 (maks. 1 MB).",
            18.5,
            color::MUTED,
        ));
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
            ui.label(theme::vt_text(
                "Tempel isi berkas ekspor JSON v2/v3 di bawah, lalu ketuk Pratinjau & Impor:",
                18.5,
                color::CREAM,
            ));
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
                ui.label(theme::vt_text(
                    "Yakin hapus SEMUA progres, relik, riwayat sesi, dan berkas save lokal? Tindakan ini tidak bisa dibatalkan.",
                    19.5,
                    DANGER_TEXT,
                ));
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
}

