//! Karakter & Statistik (`DashboardPage.tsx` v2.1.0).
//!
//! Kartu identitas, grid statistik 2 kolom ramah potret 360dp, 3 Misi Harian
//! (Daily Micro-Quests +15 XP), minggu inti yang ditaklukkan (66–88w terpisah
//! dari DLC), Jurnal Ringkasan Pribadi + ekspor Markdown (.md), topik terlemah
//! ("Latih Ulang"), progres Lantai 1–5, Menara Master (L6), dan Sayap GenAI &
//! Agen (L7 Opsional).

use dungeon_core::{
    formulas::{
        calculate_weeks_conquered, get_display_streak_with_shield, get_level_progress,
        is_floor_unlocked, is_floor_unlocked_with_dlc,
    },
    lesson_engine::get_daily_quest_snapshots,
    reducer::Action,
    spellbook::{
        collect_journal_entries, get_active_relic_effects, get_weakest_topics, tower_relics,
    },
};
use egui::{Color32, Ui};

use crate::{
    app::{App, Screen},
    audio::SfxKind,
    ui::{
        motion,
        screens::tower::{count_core_bosses_defeated, count_core_rooms_completed},
        sprites::{self, SpriteMotion, UiIcon},
        theme::{self, color, PixelBox},
    },
};

const DANGER_TEXT: Color32 = Color32::from_rgb(255, 118, 128);
const JOURNAL_PREVIEW_LIMIT: usize = 3;
const JOURNAL_PREVIEW_MAX_CHARS: usize = 140;

fn total_relics_with_dlc() -> usize {
    dungeon_data::roadmap::all_relics_with_dlc().len() + tower_relics().len()
}

fn total_badges_with_dlc() -> usize {
    dungeon_data::roadmap::all_badges_with_dlc().len()
}

/// Potong pratinjau teks secara aman per karakter UTF-8.
fn truncate_preview(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max_chars.saturating_sub(3)).collect();
        out.push_str("...");
        out
    }
}

pub fn show_dashboard(app: &mut App, ui: &mut Ui) {
    let f = motion::frame_ctx(ui.ctx());
    sprites::icon_pixel_label(ui, UiIcon::Crown, "KARAKTER & STATISTIK", 15.0, color::GREEN);
    ui.add_space(8.0);

    let today = app.cached_today_key().to_string();
    let level = get_level_progress(app.state.xp);
    let relic_effects = get_active_relic_effects(&app.state.relics);
    let streak = get_display_streak_with_shield(
        app.state.streak,
        app.state.last_active_date.as_deref(),
        &today,
        app.state.streak_shield.last_used_week.as_deref(),
        relic_effects.streak_shield_enabled,
    );
    let weeks = calculate_weeks_conquered(&app.state.completed_rooms);
    let total_minutes: f64 = app
        .state
        .study_sessions
        .iter()
        .map(|s| s.duration_minutes)
        .sum();
    let core_rooms_done = count_core_rooms_completed(&app.state.completed_rooms);
    let bosses_defeated = count_core_bosses_defeated(&app.state.defeated_bosses);
    let total_relics = total_relics_with_dlc();
    let total_badges = total_badges_with_dlc();

    // Kartu identitas.
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, color::PANEL_DARK);
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(2.0, color::GOLD),
                egui::StrokeKind::Inside,
            );
            sprites::draw_avatar_animated(
                ui.painter(),
                rect.shrink(5.0),
                &app.state.avatar_id,
                SpriteMotion::IdleBob { phase: 0.0 },
                f,
            );
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(theme::pixel_text(&app.state.player_name, 13.0, color::CREAM))
                        .wrap(),
                );
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!("Level {} — {}", level.level, level.title),
                        20.0,
                        color::GOLD,
                    ))
                    .wrap(),
                );
                sprites::icon_label_with_colors(
                    ui,
                    UiIcon::Fire,
                    color::ORANGE,
                    &format!("Streak: {streak} hari · Total XP: {}", app.state.xp),
                    19.0,
                    color::GREEN,
                );
            });
        });
        ui.add_space(8.0);
        theme::colored_bar_with_id(
            ui,
            "dashboard_xp_bar",
            level.progress_percent as f32 / 100.0,
            color::GREEN,
            &format!(
                "{}/{} XP ({}%)",
                level.xp_in_current_level,
                level.xp_needed_for_next_level,
                level.progress_percent
            ),
        );
    });
    ui.add_space(8.0);

    // 3 Daily Micro-Quests Card (PixelBox::Cyan, UiIcon::Quest).
    show_daily_quests_card(app, ui, &today, f);
    ui.add_space(8.0);

    // Kartu statistik (grid 2 kolom responsif dengan padding lega & font anti-terpotong di 320–360dp).
    let stats: [(&str, String, UiIcon, Color32); 6] = [
        (
            "RUANGAN INTI",
            format!("{core_rooms_done}/28"),
            UiIcon::Sword,
            color::GREEN,
        ),
        (
            "BOS INTI",
            format!("{bosses_defeated}/5 Bos Inti"),
            UiIcon::Crown,
            color::RED,
        ),
        (
            "MENARA",
            format!("{}/7", app.state.completed_tower_quests.len()),
            UiIcon::GradCap,
            color::GOLD,
        ),
        (
            "RELIK",
            format!("{}/{total_relics} Relik", app.state.relics.len()),
            UiIcon::Trophy,
            color::GOLD,
        ),
        (
            "LENCANA",
            format!("{}/{total_badges}", app.state.badges.len()),
            UiIcon::Shield,
            color::CYAN,
        ),
        (
            "JAM BELAJAR",
            format!("{:.1} jam", total_minutes / 60.0),
            UiIcon::Campfire,
            color::ORANGE,
        ),
    ];

    for (row_idx, pair) in stats.chunks(2).enumerate() {
        if row_idx > 0 {
            ui.add_space(4.0);
        }
        ui.columns(2, |cols| {
            for (col_idx, (label, value, icon, accent)) in pair.iter().enumerate() {
                theme::pixel_box(&mut cols[col_idx], PixelBox::Normal, |ui| {
                    ui.add_space(2.0);
                    ui.horizontal_top(|ui| {
                        sprites::paint_ui_icon(ui, *icon, 14.0, *accent);
                        ui.add(
                            egui::Label::new(theme::pixel_text(label, 8.5, color::GOLD)).wrap(),
                        );
                    });
                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Label::new(theme::pixel_text(value, 10.5, color::CREAM)).wrap(),
                        );
                    });
                    ui.add_space(6.0);
                });
            }
        });
    }
    ui.add_space(8.0);

    // Minggu yang ditaklukkan (ketat 28 topik inti: 66–88 minggu efektif, terpisah dari DLC L7).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Scroll, "MINGGU DITAKLUKKAN", 11.0, color::GOLD);
        ui.add_space(4.0);
        theme::colored_bar_with_id(
            ui,
            "dashboard_weeks_bar",
            weeks.percent_conquered as f32 / 100.0,
            color::GREEN,
            &format!("{}% Roadmap Inti (66–88 mgg)", weeks.percent_conquered),
        );
        ui.add_space(6.0);
        ui.label(theme::vt_text(
            &format!(
                "Efektif: {}–{} dari {}–{} minggu roadmap inti (mentah: {}–{} dari {}–{}).",
                weeks.effective_conquered_min,
                weeks.effective_conquered_max,
                weeks.effective_total_min,
                weeks.effective_total_max,
                weeks.conquered_min,
                weeks.conquered_max,
                weeks.raw_total_min,
                weeks.raw_total_max
            ),
            19.5,
            color::CREAM,
        ));
        ui.label(theme::vt_text(
            "Khusus 28 topik inti (Lantai 1–5); Sayap GenAI (L7 Opsional) dihitung terpisah di bawah.",
            17.5,
            color::MUTED,
        ));
    });
    ui.add_space(8.0);

    // Jurnal Ringkasan Pribadi + Ekspor Markdown (.md).
    show_journal_export_card(app, ui);
    ui.add_space(8.0);

    // Topik terlemah (skor kuis terendah — tombol Latih Ulang >= 48dp).
    let weakest = get_weakest_topics(&app.state.quiz_best_scores, 5);
    if !weakest.is_empty() {
        theme::pixel_box(ui, PixelBox::Red, |ui| {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Muscle,
                "TOPIK TERLEMAH — LATIH ULANG",
                10.5,
                DANGER_TEXT,
            );
            ui.add_space(6.0);
            for (idx, w) in weakest.iter().enumerate() {
                if idx > 0 {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                ui.label(theme::vt_text(
                    &format!(
                        "No.{} — {} (skor terbaik {}%)",
                        w.number, w.name, w.best_score_percent
                    ),
                    19.5,
                    color::CREAM,
                ));
                ui.add_space(4.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Sword,
                    "Latih Ulang",
                    color::DUNGEON,
                    color::GOLD,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.open_battle(&w.topic_id);
                }
            }
        });
        ui.add_space(8.0);
    }

    // Progres per lantai inti (Lantai 1–5).
    for floor in dungeon_data::roadmap::floors() {
        if floor.id == 6 {
            continue;
        }
        let done = floor
            .topics
            .iter()
            .filter(|t| app.state.completed_rooms.iter().any(|r| r == &t.id))
            .count();
        let total = floor.topics.len();
        let boss_done = app
            .state
            .defeated_bosses
            .iter()
            .any(|b| b == &floor.boss.id);
        let unlocked = is_floor_unlocked(floor.id, &app.state.defeated_bosses);
        let theme_color = sprites::parse_hex(&floor.theme_color);

        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            ui.horizontal_top(|ui| {
                sprites::show(ui, &sprites::DOOR, theme_color, 36.0);
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(theme::pixel_text(&floor.short_title, 11.0, theme_color))
                            .wrap(),
                    );
                    ui.label(theme::vt_text(
                        &format!("Ruangan: {done}/{total}"),
                        19.5,
                        color::CREAM,
                    ));
                    sprites::icon_label(
                        ui,
                        if boss_done {
                            UiIcon::Check
                        } else {
                            UiIcon::Crown
                        },
                        if boss_done {
                            "Boss: dikalahkan"
                        } else {
                            "Boss: belum dikalahkan"
                        },
                        19.0,
                        if boss_done { color::GREEN } else { color::MUTED },
                    );
                });
            });
            ui.add_space(6.0);
            theme::colored_bar_with_id(
                ui,
                ("dashboard_floor_bar", floor.id),
                done as f32 / total.max(1) as f32,
                theme_color,
                &format!("{done}/{total}"),
            );
            ui.add_space(6.0);
            if unlocked {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Play,
                    "Buka Peta Lantai Ini",
                    color::DUNGEON,
                    color::CYAN,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.apply(Action::SelectFloor { floor_id: floor.id });
                    app.screen = Screen::Dungeon;
                }
            } else {
                sprites::icon_label(
                    ui,
                    UiIcon::Lock,
                    "Terkunci — kalahkan boss lantai sebelumnya.",
                    18.5,
                    color::MUTED,
                );
            }
        });
        ui.add_space(6.0);
    }

    // Progres Lantai 6 — Menara Master.
    let tower_done = app.state.completed_tower_quests.len();
    let tower_unlocked = is_floor_unlocked(6, &app.state.defeated_bosses);
    theme::pixel_box(
        ui,
        if tower_unlocked {
            PixelBox::Gold
        } else {
            PixelBox::Normal
        },
        |ui| {
            sprites::icon_pixel_label(
                ui,
                if tower_unlocked {
                    UiIcon::Crown
                } else {
                    UiIcon::Lock
                },
                "LANTAI 6 — MENARA MASTER",
                11.0,
                if tower_unlocked {
                    color::GOLD
                } else {
                    color::MUTED
                },
            );
            ui.add_space(4.0);
            if !tower_unlocked {
                sprites::icon_label(
                    ui,
                    UiIcon::Lock,
                    &format!("Terkunci ({bosses_defeated}/5 Bos Inti)"),
                    19.5,
                    color::GOLD,
                );
                ui.label(theme::vt_text(
                    "Kalahkan seluruh 5 Boss inti (Lantai 1–5) untuk membuka quest Menara Master.",
                    18.5,
                    color::MUTED,
                ));
                ui.add_space(6.0);
                theme::colored_bar_with_id(
                    ui,
                    "dashboard_tower_locked_bar",
                    bosses_defeated as f32 / 5.0,
                    color::GOLD,
                    &format!("{bosses_defeated}/5 Bos Inti"),
                );
                ui.add_space(6.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Lock,
                    &format!("Pratinjau Menara ({bosses_defeated}/5 Bos Inti)"),
                    color::DUNGEON,
                    color::MUTED,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.screen = Screen::Tower;
                }
            } else {
                ui.label(theme::vt_text(
                    &format!("Quest Road to Master: {tower_done}/7"),
                    19.5,
                    color::CREAM,
                ));
                ui.add_space(6.0);
                theme::colored_bar_with_id(
                    ui,
                    "dashboard_tower_bar",
                    tower_done as f32 / 7.0,
                    color::GOLD,
                    &format!("{tower_done}/7"),
                );
                ui.add_space(6.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::GradCap,
                    "Buka Menara Master",
                    color::DUNGEON,
                    color::GOLD,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.screen = Screen::Tower;
                }
            }
        },
    );
    ui.add_space(8.0);

    // Progres Lantai 7 — Sayap GenAI & Agen (Ekspansi Opsional, terpisah dari 66–88w inti).
    show_floor7_dlc_progress_card(app, ui);
}

fn show_daily_quests_card(app: &App, ui: &mut Ui, today: &str, f: motion::FrameMotionCtx) {
    let quests = get_daily_quest_snapshots(&app.state, today);
    let claimed_count = quests.iter().filter(|q| q.claimed).count();

    theme::pixel_box(ui, PixelBox::Cyan, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Quest,
            &format!("MISI HARIAN ({claimed_count}/{})", quests.len()),
            11.0,
            color::CYAN,
        );
        ui.add_space(2.0);
        ui.label(theme::vt_text(
            "3 misi mikro harian — hadiah +15 XP otomatis diklaim begitu tuntas.",
            18.0,
            color::MUTED,
        ));
        ui.add_space(6.0);

        for (idx, q) in quests.iter().enumerate() {
            if idx > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            ui.horizontal_top(|ui| {
                sprites::paint_ui_icon(
                    ui,
                    if q.claimed {
                        UiIcon::Check
                    } else {
                        UiIcon::Quest
                    },
                    18.0,
                    if q.claimed { color::GREEN } else { color::CYAN },
                );
                ui.vertical(|ui| {
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            q.title,
                            19.5,
                            if q.claimed { color::GREEN } else { color::CREAM },
                        ))
                        .wrap(),
                    );
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(theme::vt_text(
                            &format!("Progres: {}/{}", q.progress, q.target),
                            18.0,
                            if q.completed {
                                color::GREEN
                            } else {
                                color::MUTED
                            },
                        ));
                        let badge_resp = egui::Frame::new()
                            .fill(color::GOLD_BOX_BG)
                            .stroke(egui::Stroke::new(1.5, color::GOLD))
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(theme::pixel_text(
                                    &format!("+{} XP", q.reward_xp),
                                    8.5,
                                    color::GOLD,
                                ));
                            });
                        let mut star_rect = badge_resp.response.rect;
                        if q.claimed {
                            let claimed_resp = ui.scope(|ui| {
                                sprites::icon_label(
                                    ui,
                                    UiIcon::Check,
                                    "Diklaim",
                                    17.5,
                                    color::GREEN,
                                );
                            });
                            star_rect = star_rect.union(claimed_resp.response.rect);
                        }
                        if q.claimed || q.completed {
                            motion::paint_celebration_stars(
                                ui.painter(),
                                star_rect.expand(2.0),
                                f,
                            );
                        }
                    });
                });
            });
            if q.target > 1 {
                ui.add_space(4.0);
                theme::colored_bar_with_id(
                    ui,
                    ("dashboard_daily_quest", idx),
                    q.progress as f32 / q.target as f32,
                    if q.claimed { color::GREEN } else { color::CYAN },
                    &format!("{}/{} kartu", q.progress, q.target),
                );
            }
        }
    });
}

fn show_journal_export_card(app: &mut App, ui: &mut Ui) {
    let entries = collect_journal_entries(&app.state);

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::ExportMd,
            &format!("JURNAL RINGKASAN PRIBADI ({})", entries.len()),
            10.5,
            color::CYAN,
        );
        ui.add_space(4.0);

        if entries.is_empty() {
            ui.label(theme::vt_text(
                "Belum ada ringkasan pribadi tersimpan. Tulis catatan di Tahap 7 setiap chunk pelajaran agar bisa diekspor ke Markdown (.md).",
                18.5,
                color::MUTED,
            ));
        } else {
            ui.label(theme::vt_text(
                &format!(
                    "{} ringkasan chunk pribadi tersimpan. Pratinjau catatan terbaru:",
                    entries.len()
                ),
                19.0,
                color::CREAM,
            ));
            ui.add_space(4.0);

            for (idx, entry) in entries.iter().rev().take(JOURNAL_PREVIEW_LIMIT).enumerate() {
                if idx > 0 {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
                ui.add(
                    egui::Label::new(theme::vt_text(&entry.source_label, 17.5, color::GOLD)).wrap(),
                );
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!("{} ({})", entry.chunk_title, entry.chunk_id),
                        18.5,
                        color::CYAN,
                    ))
                    .wrap(),
                );
                let excerpt = truncate_preview(&entry.summary_text, JOURNAL_PREVIEW_MAX_CHARS);
                ui.add(egui::Label::new(theme::vt_text(&excerpt, 18.0, color::CREAM)).wrap());
            }
        }

        ui.add_space(8.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::ExportMd,
            "Ekspor Jurnal (.md)",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.trigger_saf_export_markdown();
        }
        ui.add_space(6.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Scroll,
            "Salin Markdown",
            color::DUNGEON,
            color::CYAN,
        )
        .clicked()
        {
            let md = app.export_journal_markdown_string();
            app.copy_text_to_clipboard(ui.ctx(), &md, "Jurnal Markdown disalin!");
        }
    });
}

fn show_floor7_dlc_progress_card(app: &mut App, ui: &mut Ui) {
    let dlc = dungeon_data::roadmap::dlc_floor();
    let dlc_done = dlc
        .topics
        .iter()
        .filter(|t| app.state.completed_rooms.iter().any(|r| r == &t.id))
        .count();
    let dlc_total = dlc.topics.len();
    let dlc_boss_done = app.state.defeated_bosses.iter().any(|b| b == &dlc.boss.id);
    let dlc_unlocked =
        is_floor_unlocked_with_dlc(7, &app.state.defeated_bosses, app.state.unlocked_dlc_preview);
    let boss3_done = app.state.defeated_bosses.iter().any(|b| b == "boss-3");

    theme::pixel_box(ui, PixelBox::Purple, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Dlc,
            "SAYAP GENAI & AGEN (OPSIONAL)",
            11.0,
            color::PURPLE_LIGHT,
        );
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            sprites::show(ui, &sprites::ILLUSIONIST, color::PURPLE_LIGHT, 38.0);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!(
                            "Lantai 7 DLC: {dlc_done}/{dlc_total} topik ({}–{} mgg opsional)",
                            dlc.weeks.min, dlc.weeks.max
                        ),
                        19.5,
                        color::CREAM,
                    ))
                    .wrap(),
                );
                sprites::icon_label(
                    ui,
                    if dlc_boss_done {
                        UiIcon::Check
                    } else {
                        UiIcon::Crown
                    },
                    &if dlc_boss_done {
                        format!("Boss 7 ({}): dikalahkan", dlc.boss.name)
                    } else {
                        format!("Boss 7 ({}): belum dikalahkan", dlc.boss.name)
                    },
                    18.5,
                    if dlc_boss_done {
                        color::GREEN
                    } else {
                        color::MUTED
                    },
                );
                if app.state.unlocked_dlc_preview && !boss3_done {
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Mode Pratinjau Bebas DLC aktif (Pengaturan).",
                            17.5,
                            color::CYAN,
                        ))
                        .wrap(),
                    );
                }
            });
        });
        ui.add_space(4.0);
        ui.label(theme::vt_text(
            "Opsional terpisah: tidak mengubah estimasi 66–88 minggu inti dan tidak memblokir Lantai 4 maupun Menara Master.",
            17.5,
            color::MUTED,
        ));
        ui.add_space(6.0);
        theme::colored_bar_with_id(
            ui,
            "dashboard_dlc_bar",
            dlc_done as f32 / dlc_total.max(1) as f32,
            color::PURPLE_LIGHT,
            &format!("{dlc_done}/{dlc_total} topik DLC"),
        );
        ui.add_space(6.0);
        if dlc_unlocked {
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Dlc,
                "Buka Sayap GenAI & Agen (L7)",
                color::DUNGEON,
                color::PURPLE_LIGHT,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.apply(Action::SelectFloor { floor_id: 7 });
                app.screen = Screen::Dungeon;
            }
        } else {
            sprites::icon_label(
                ui,
                UiIcon::Lock,
                "Terkunci — kalahkan Boss Lantai 3 atau aktifkan Pratinjau Bebas DLC di Pengaturan.",
                18.5,
                color::MUTED,
            );
            ui.add_space(6.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Menu,
                "Atur Pratinjau DLC di Pengaturan",
                color::DUNGEON,
                color::PURPLE_LIGHT,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.screen = Screen::Settings;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_core::state::GameState;

    #[test]
    fn dashboard_totals_and_daily_quests_reflect_v21_parity() {
        assert_eq!(total_relics_with_dlc(), 21);
        assert_eq!(total_badges_with_dlc(), 6);

        let state = GameState::default();
        let quests = get_daily_quest_snapshots(&state, "2026-12-18");
        assert_eq!(quests.len(), 3);
        assert!(quests.iter().all(|q| q.reward_xp == 15 && !q.claimed));

        // Menyelesaikan topik DLC (topic-29..34) tidak menggelembungkan roadmap inti 66–88 minggu.
        let dlc_rooms: Vec<String> = (29..=34).map(|n| format!("topic-{n}")).collect();
        let weeks = calculate_weeks_conquered(&dlc_rooms);
        assert_eq!(weeks.percent_conquered, 0);
        assert_eq!(weeks.effective_total_min, 66);
        assert_eq!(weeks.effective_total_max, 88);
    }

    #[test]
    fn journal_preview_truncation_is_utf8_safe() {
        let short = "Ringkasan singkat.";
        assert_eq!(truncate_preview(short, 40), short);

        let long_utf8 = "Rumus α·x + β ≤ γ dengan simbol matematika ".repeat(6);
        let cut = truncate_preview(&long_utf8, 30);
        assert!(cut.ends_with("..."));
        assert!(cut.chars().count() <= 30);
    }

    #[test]
    fn headless_dashboard_motion_and_claimed_quest_stars_render_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_dashboard_motion_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = Screen::Dashboard;
        let today = app.cached_today_key().to_string();
        app.state.daily_quests.date = today;
        app.state.daily_quests.review_count = 5;
        app.state.daily_quests.battle_done = true;
        app.state.daily_quests.claimed_ids = vec![
            dungeon_core::state::DailyQuestId::Review,
            dungeon_core::state::DailyQuestId::Battle,
        ];

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        for reduce_motion in [false, true] {
            app.state.reduce_motion = reduce_motion;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, 640.0),
                )),
                time: Some(1.4),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= 361.0,
                        "Dashboard text overflow (max_x={:.1}): '{}'",
                        r.max.x,
                        text.galley.text()
                    );
                }
            }
            out.textures_delta.clear();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
