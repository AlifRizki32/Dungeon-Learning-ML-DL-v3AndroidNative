//! Karakter & Statistik (`DashboardPage.tsx` v2, 670 baris).
//!
//! Kartu identitas, grid statistik 2 kolom ramah potret 360dp, minggu yang
//! ditaklukkan, topik terlemah ("Latih Ulang"), dan progres per lantai.

use dungeon_core::{
    formulas::{
        calculate_weeks_conquered, get_display_streak, get_level_progress, is_floor_unlocked,
    },
    reducer::Action,
    spellbook::{get_weakest_topics, tower_relics},
};
use egui::{Color32, Ui};

use crate::{
    app::{App, Screen},
    audio::SfxKind,
    ui::{
        screens::tower::count_core_bosses_defeated,
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

const DANGER_TEXT: Color32 = Color32::from_rgb(255, 118, 128);

pub fn show_dashboard(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Crown, "KARAKTER & STATISTIK", 15.0, color::GREEN);
    ui.add_space(8.0);

    let level = get_level_progress(app.state.xp);
    let streak = get_display_streak(
        app.state.streak,
        app.state.last_active_date.as_deref(),
        app.cached_today_key(),
    );
    let weeks = calculate_weeks_conquered(&app.state.completed_rooms);
    let total_minutes: f64 = app
        .state
        .study_sessions
        .iter()
        .map(|s| s.duration_minutes)
        .sum();
    let total_relics = dungeon_data::roadmap::all_relics().len() + tower_relics().len();
    let total_badges = dungeon_data::roadmap::all_badges().len();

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
            sprites::draw_avatar(ui.painter(), rect.shrink(6.0), &app.state.avatar_id);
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
        theme::colored_bar(
            ui,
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

    // Kartu statistik (grid 2 kolom responsif dengan padding lega & font 12pt anti-terpotong di 360dp).
    let stats: [(&str, String, UiIcon, Color32); 6] = [
        (
            "RUANGAN",
            format!("{}/28", app.state.completed_rooms.len()),
            UiIcon::Sword,
            color::GREEN,
        ),
        (
            "BOSS",
            format!("{}/5", count_core_bosses_defeated(&app.state.defeated_bosses)),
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
            format!("{}/{total_relics}", app.state.relics.len()),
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
                            egui::Label::new(theme::pixel_text(value, 12.0, color::CREAM)).wrap(),
                        );
                    });
                    ui.add_space(6.0);
                });
            }
        });
    }
    ui.add_space(8.0);

    // Minggu yang ditaklukkan.
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Scroll, "MINGGU DITAKLUKKAN", 11.0, color::GOLD);
        ui.add_space(4.0);
        ui.label(theme::vt_text(
            &format!(
                "Efektif: {}–{} dari {}–{} minggu roadmap (mentah: {}–{} dari {}–{}).",
                weeks.effective_conquered_min,
                weeks.effective_conquered_max,
                weeks.effective_total_min,
                weeks.effective_total_max,
                weeks.conquered_min,
                weeks.conquered_max,
                weeks.raw_total_min,
                weeks.raw_total_max
            ),
            20.0,
            color::CREAM,
        ));
    });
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

    // Progres per lantai (Lantai 1–5).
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
            theme::colored_bar(
                ui,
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
    let bosses_defeated = count_core_bosses_defeated(&app.state.defeated_bosses);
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
                    &format!("Terkunci ({bosses_defeated}/5 Boss)"),
                    19.5,
                    color::GOLD,
                );
                ui.label(theme::vt_text(
                    "Kalahkan seluruh 5 Boss inti (Lantai 1–5) untuk membuka quest Menara Master.",
                    18.5,
                    color::MUTED,
                ));
                ui.add_space(6.0);
                theme::colored_bar(
                    ui,
                    bosses_defeated as f32 / 5.0,
                    color::GOLD,
                    &format!("{bosses_defeated}/5 Boss"),
                );
                ui.add_space(6.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Lock,
                    &format!("Pratinjau Menara ({bosses_defeated}/5 Boss)"),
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
                theme::colored_bar(
                    ui,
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
}


