//! Camp Api Unggun (`CampPage.tsx` v2, 888 baris).
//!
//! Panggung api unggun (tahap menurut jam mingguan vs target),
//! target mingguan, form catat sesi belajar, pomodoro, daftar sesi,
//! proyeksi penyelesaian. Penyimpanan atomik lokal aktif otomatis (M4).

use std::time::{Duration, Instant};

use dungeon_core::{
    camp::{
        calculate_projected_completion, get_campfire_stage, get_last8_weeks_buckets,
        get_week_start_date_key, StudySession, StudySessionSource,
    },
    formulas::{get_display_streak_with_shield, is_streak_shield_available},
    reducer::Action,
    spellbook::{get_active_relic_effects, get_tower_quest_by_id},
};
use egui::{Color32, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        motion::{self, BurstKind},
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

const MIN_WEEKLY_TARGET_HOURS: f64 = 1.0;
const MAX_WEEKLY_TARGET_HOURS: f64 = 60.0;

pub struct CampUi {
    pub duration_text: String,
    pub topic_id: String,
    pub note_text: String,
    pub show_form: bool,
    pub topic_picker_open: bool,
    /// Pomodoro: sisa waktu + kapan terakhir dihitung.
    pub pomodoro_left: Option<Duration>,
    pub pomodoro_running: bool,
    pub pomodoro_last_tick: Option<Instant>,
    /// Sumber sesi yang akan dicatat di formulir (`Manual` atau `Pomodoro`).
    pub session_source: StudySessionSource,
}

impl Default for CampUi {
    fn default() -> Self {
        Self {
            duration_text: "25".to_string(),
            topic_id: String::new(),
            note_text: String::new(),
            show_form: false,
            topic_picker_open: false,
            pomodoro_left: None,
            pomodoro_running: false,
            pomodoro_last_tick: None,
            session_source: StudySessionSource::Manual,
        }
    }
}

/// Jumlah menit belajar untuk minggu aktif saat ini (cocok dengan predikat `reducer.rs`).
fn weekly_study_minutes(sessions: &[StudySession], today: &str) -> f64 {
    let week_start = get_week_start_date_key(today, today);
    sessions
        .iter()
        .filter(|s| get_week_start_date_key(&s.date, today) == week_start)
        .map(|s| s.duration_minutes)
        .sum()
}

pub fn show_camp(app: &mut App, ui: &mut Ui) {
    let f = motion::frame_ctx(ui.ctx());
    sprites::icon_pixel_label(ui, UiIcon::Campfire, "CAMP API UNGGUN", 16.0, color::GREEN);
    ui.label(theme::vt_text(
        "Tempat istirahat petualang — catat sesi belajarmu, jaga api tetap menyala.",
        20.0,
        color::MUTED,
    ));
    ui.add_space(8.0);

    let today = app.cached_today_key().to_string();
    let week_minutes = weekly_study_minutes(&app.state.study_sessions, &today);
    let week_hours = week_minutes / 60.0;
    let stage = get_campfire_stage(week_hours, app.state.weekly_target_hours);
    let progress_frac = (stage.percent as f32 / 100.0).clamp(0.0, 1.0);
    let campfire_intensity = progress_frac * 0.85 + 0.15;

    // Panggung api unggun 16-bit hidup.
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        ui.vertical_centered(|ui| {
            let (fire_rect, _) =
                ui.allocate_exact_size(Vec2::new(96.0, 72.0), egui::Sense::hover());
            if ui.is_rect_visible(fire_rect) {
                let fire_painter = ui.painter().with_clip_rect(fire_rect);
                let fire_center = Pos2::new(fire_rect.center().x, fire_rect.bottom() - 16.0);
                motion::paint_living_campfire(
                    &fire_painter,
                    fire_center,
                    1.0,
                    campfire_intensity,
                    f,
                );
            }
            ui.add_space(4.0);
            ui.label(theme::pixel_text(stage.name, 13.5, color::GOLD));
            ui.add_space(2.0);
            ui.label(theme::vt_text(stage.description, 19.5, color::CREAM));
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);
        ui.label(theme::vt_text(
            &format!(
                "Minggu ini: {:.1} jam / target {:.1} jam ({}%)",
                week_hours, app.state.weekly_target_hours, stage.percent
            ),
            19.5,
            color::GREEN,
        ));
        ui.add_space(4.0);
        theme::colored_bar_with_id(
            ui,
            "camp_weekly_progress",
            progress_frac,
            color::GREEN,
            &format!("{}%", stage.percent),
        );
    });
    ui.add_space(8.0);

    // Perisai Streak Mingguan (v2.1.0).
    let relic_effects = get_active_relic_effects(&app.state.relics);
    let display_streak = get_display_streak_with_shield(
        app.state.streak,
        app.state.last_active_date.as_deref(),
        &today,
        app.state.streak_shield.last_used_week.as_deref(),
        relic_effects.streak_shield_enabled,
    );
    let shield_ready = is_streak_shield_available(
        &today,
        app.state.streak_shield.last_used_week.as_deref(),
    );
    theme::pixel_box(ui, PixelBox::Cyan, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Shield, "PERISAI STREAK MINGGUAN", 11.0, color::CYAN);
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!("Streak aktif: {display_streak} hari"),
                20.0,
                color::GOLD,
            ))
            .wrap(),
        );
        ui.add_space(2.0);
        let (status_label, status_color) = if shield_ready {
            ("Status Perisai: Siap Dipakai", color::GREEN)
        } else {
            ("Status Perisai: Sudah Dipakai Minggu Ini", color::ORANGE)
        };
        ui.add(egui::Label::new(theme::vt_text(status_label, 19.0, status_color)).wrap());
        ui.add_space(2.0);
        let window_desc = if relic_effects.streak_shield_enabled {
            "Jendela perlindungan: 2 hari jeda (Relik Perisai aktif · 1×/minggu)."
        } else {
            "Jendela perlindungan: 1 hari jeda (Standar · 1×/minggu)."
        };
        ui.add(egui::Label::new(theme::vt_text(window_desc, 18.5, color::CREAM)).wrap());
    });
    ui.add_space(8.0);

    // Target mingguan (1–60 jam/minggu).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Fire, "TARGET MINGGUAN", 11.0, color::GOLD);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for hours in [3.0, 6.0, 9.0, 12.0, 20.0] {
                let active = (app.state.weekly_target_hours - hours).abs() < 0.01;
                if theme::pixel_chip(ui, &format!("{hours:.0} jam"), active).clicked() {
                    app.play_sfx(SfxKind::Click);
                    app.apply(Action::SetWeeklyTargetHours { hours });
                }
            }
        });
        ui.add_space(6.0);
        let mut custom_hours = app
            .state
            .weekly_target_hours
            .clamp(MIN_WEEKLY_TARGET_HOURS, MAX_WEEKLY_TARGET_HOURS)
            .round();
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "Atur bebas ({:.0}–{:.0} jam/minggu): {:.0} jam",
                    MIN_WEEKLY_TARGET_HOURS, MAX_WEEKLY_TARGET_HOURS, custom_hours
                ),
                18.5,
                color::CREAM,
            ))
            .wrap(),
        );
        if theme::pixel_slider(
            ui,
            &mut custom_hours,
            MIN_WEEKLY_TARGET_HOURS..=MAX_WEEKLY_TARGET_HOURS,
            Some(1.0),
        )
        .changed()
        {
            app.apply(Action::SetWeeklyTargetHours {
                hours: custom_hours,
            });
        }
        ui.add_space(6.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                "Bonus mingguan 50 XP otomatis diklaim saat target tercapai.",
                19.0,
                color::MUTED,
            ))
            .wrap(),
        );
    });
    ui.add_space(8.0);

    // Pomodoro.
    show_pomodoro(app, ui);
    ui.add_space(8.0);

    // Form catat sesi.
    if !app.camp.show_form {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Plus,
            "Catat Sesi Belajar",
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            app.camp.session_source = StudySessionSource::Manual;
            app.camp.topic_picker_open = false;
            app.camp.show_form = true;
        }
        ui.add_space(8.0);
    } else {
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            let form_title = match app.camp.session_source {
                StudySessionSource::Pomodoro => "CATAT SESI POMODORO",
                StudySessionSource::Manual => "CATAT SESI BELAJAR",
            };
            sprites::icon_pixel_label(ui, UiIcon::Plus, form_title, 11.0, color::GOLD);
            ui.add_space(6.0);

            ui.label(theme::vt_text("Durasi (menit):", 19.5, color::CREAM));
            let field_w = ui.available_width().max(theme::TOUCH_MIN);
            ui.add(
                egui::TextEdit::singleline(&mut app.camp.duration_text)
                    .id_salt("camp_duration_minutes")
                    .font(egui::TextStyle::Body)
                    .desired_width(field_w)
                    .min_size(egui::vec2(field_w, theme::TOUCH_MIN)),
            );
            ui.add_space(6.0);

            ui.label(theme::vt_text("Topik (T1–T34):", 19.5, color::CREAM));
            let selected_topic_label = if app.camp.topic_id.is_empty() {
                "Topik: Pilih topik...".to_string()
            } else {
                format_camp_topic_label(&app.camp.topic_id)
            };
            if theme::pixel_icon_button_full_width(
                ui,
                if app.camp.topic_picker_open {
                    UiIcon::Cross
                } else {
                    UiIcon::Book
                },
                &selected_topic_label,
                color::DUNGEON,
                if app.camp.topic_id.is_empty() {
                    color::GOLD
                } else {
                    color::CYAN
                },
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.camp.topic_picker_open = !app.camp.topic_picker_open;
            }

            if app.camp.topic_picker_open {
                ui.add_space(4.0);
                egui::Frame::default()
                    .fill(color::PANEL_DARK)
                    .stroke(egui::Stroke::new(2.0, color::BORDER_LIGHT))
                    .inner_margin(egui::Margin::same(6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        egui::ScrollArea::vertical()
                            .id_salt("camp_topic_picker_scroll")
                            .max_height(260.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for topic in dungeon_data::roadmap::all_topics_with_dlc() {
                                    let selected = app.camp.topic_id == topic.id;
                                    let is_dlc = topic.number >= 29;
                                    let label = if is_dlc {
                                        format!("T{} [DLC] · {}", topic.number, topic.name)
                                    } else {
                                        format!("T{} · {}", topic.number, topic.name)
                                    };
                                    let icon = if selected {
                                        UiIcon::Check
                                    } else if is_dlc {
                                        UiIcon::Dlc
                                    } else {
                                        UiIcon::Book
                                    };
                                    let bg = if selected {
                                        color::GREEN_BOX_BG
                                    } else if is_dlc {
                                        color::PURPLE_BOX_BG
                                    } else {
                                        color::PANEL_INNER
                                    };
                                    let fg = if selected {
                                        color::GREEN
                                    } else if is_dlc {
                                        color::PURPLE
                                    } else {
                                        color::CREAM
                                    };
                                    if theme::pixel_icon_button_full_width(
                                        ui, icon, &label, bg, fg,
                                    )
                                    .clicked()
                                    {
                                        app.play_sfx(SfxKind::Click);
                                        app.camp.topic_id = topic.id.clone();
                                        app.camp.topic_picker_open = false;
                                    }
                                    ui.add_space(4.0);
                                }
                            });
                    });
            }
            ui.add_space(6.0);

            ui.label(theme::vt_text("Catatan (opsional):", 19.5, color::CREAM));
            let note_w = ui.available_width().max(theme::TOUCH_MIN);
            ui.add(
                egui::TextEdit::singleline(&mut app.camp.note_text)
                    .id_salt("camp_session_note")
                    .font(egui::TextStyle::Body)
                    .desired_width(note_w)
                    .min_size(egui::vec2(note_w, theme::TOUCH_MIN)),
            );
            ui.add_space(8.0);

            ui.columns(2, |cols| {
                if theme::pixel_icon_button_full_width(
                    &mut cols[0],
                    UiIcon::Check,
                    "Simpan Sesi",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    let minutes: i64 = app.camp.duration_text.trim().parse().unwrap_or(0);
                    if minutes <= 0 {
                        app.play_sfx(SfxKind::Fizzle);
                        app.toast = Some("Durasi harus lebih dari 0 menit.".to_string());
                    } else if app.camp.topic_id.is_empty() {
                        app.play_sfx(SfxKind::Fizzle);
                        app.toast = Some("Pilih topik dulu.".to_string());
                    } else {
                        let now_ms = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as i64)
                            .unwrap_or(0);
                        let note = if app.camp.note_text.trim().is_empty() {
                            None
                        } else {
                            Some(app.camp.note_text.trim().to_string())
                        };
                        let source = app.camp.session_source;
                        app.apply(Action::LogStudySession {
                            session_id: format!("s-{now_ms}"),
                            created_at_ms: now_ms,
                            topic_id: app.camp.topic_id.clone(),
                            duration_minutes: minutes,
                            date: today.clone(),
                            note,
                            source,
                        });
                        app.play_sfx(SfxKind::Click);
                        app.motion.trigger_burst(BurstKind::GoldCoins, None);
                        app.motion
                            .trigger_popup("SESI TERCATAT!", color::GOLD, None);
                        app.camp.show_form = false;
                        app.camp.topic_picker_open = false;
                        app.camp.session_source = StudySessionSource::Manual;
                        app.camp.note_text.clear();
                        app.toast = Some("Sesi belajar tercatat.".to_string());
                    }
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
                    app.camp.show_form = false;
                    app.camp.topic_picker_open = false;
                    app.camp.session_source = StudySessionSource::Manual;
                }
            });
        });
        ui.add_space(8.0);
    }

    // 8 minggu terakhir.
    let buckets = get_last8_weeks_buckets(&app.state.study_sessions, &today);
    let max_bucket_hours = buckets
        .iter()
        .map(|b| b.total_hours)
        .fold(app.state.weekly_target_hours.max(1.0), f64::max);
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.label(theme::pixel_text("8 MINGGU TERAKHIR", 11.0, color::GOLD));
        ui.add_space(6.0);
        for b in &buckets {
            ui.label(theme::vt_text(
                &format!("{}: {:.1} jam", b.date_range_label, b.total_hours),
                19.0,
                if b.total_hours >= app.state.weekly_target_hours {
                    color::GREEN
                } else {
                    color::CREAM
                },
            ));
            let frac = (b.total_hours / max_bucket_hours).clamp(0.0, 1.0) as f32;
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), 6.0),
                egui::Sense::hover(),
            );
            ui.painter().rect_filled(rect, 0.0, color::ABYSS);
            if frac > 0.0 {
                let fill = egui::Rect::from_min_size(
                    rect.min,
                    egui::vec2((rect.width() * frac).max(3.0), rect.height()),
                );
                let bar_color = if b.total_hours >= app.state.weekly_target_hours {
                    color::GREEN
                } else {
                    color::GOLD
                };
                ui.painter().rect_filled(fill, 0.0, bar_color);
            }
            ui.add_space(4.0);
        }
    });
    ui.add_space(8.0);

    // Proyeksi penyelesaian.
    let proj = calculate_projected_completion(
        &app.state.completed_rooms,
        &app.state.study_sessions,
        app.state.weekly_target_hours,
        &today,
    );
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.label(theme::pixel_text("PROYEKSI", 11.0, color::GOLD));
        ui.add_space(4.0);
        ui.label(theme::vt_text(
            &format!(
                "Sisa roadmap: {:.0} minggu (~{:.0} jam). Perkiraan selesai dalam {} minggu ({}) dengan rata-rata {:.1} jam/minggu{}.",
                proj.remaining_roadmap_weeks,
                proj.remaining_estimated_hours,
                proj.estimated_weeks_to_finish,
                proj.projected_month_year,
                proj.effective_hours_per_week,
                if proj.using_actual_average {
                    " — memakai rata-rata aktualmu"
                } else {
                    " — memakai target mingguan"
                }
            ),
            20.0,
            color::CREAM,
        ));
    });
    ui.add_space(8.0);

    // Daftar sesi (terbaru dulu, maks 20).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.label(theme::pixel_text("RIWAYAT SESI", 11.0, color::GOLD));
        ui.add_space(4.0);
        if app.state.study_sessions.is_empty() {
            ui.label(theme::vt_text("Belum ada sesi tercatat.", 20.0, color::MUTED));
        }
        let mut sessions = app.state.study_sessions.to_vec();
        sessions.sort_by_key(|a| std::cmp::Reverse(a.created_at));
        for (idx, s) in sessions.iter().take(20).enumerate() {
            if idx > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            let topic_name = resolve_session_topic_name(&s.topic_id);
            let source_label = match s.source {
                StudySessionSource::Manual => "manual",
                StudySessionSource::Pomodoro => "pomodoro",
            };
            ui.label(theme::vt_text(
                &format!(
                    "{} · {:.0} mnt · {} ({})",
                    s.date, s.duration_minutes, topic_name, source_label
                ),
                19.0,
                color::CREAM,
            ));
            if let Some(note) = &s.note {
                ui.label(theme::vt_text(&format!("\"{note}\""), 18.0, color::MUTED));
            }
            ui.add_space(4.0);
            let id = s.id.clone();
            if theme::pixel_icon_button(ui, UiIcon::Trash, "Hapus", color::RED_DARK, color::CREAM)
                .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.apply(Action::DeleteStudySession { session_id: id });
                app.toast = Some("Sesi belajar dihapus.".to_string());
            }
        }
    });
    ui.add_space(8.0);
    sprites::icon_label_with_colors(
        ui,
        UiIcon::Shield,
        color::GREEN,
        "Sesi belajar & progres tersimpan otomatis secara lokal (atomik + cadangan). Ekspor/impor JSON tersedia di menu Pengaturan.",
        18.0,
        color::MUTED,
    );
}

fn format_camp_topic_label(topic_id: &str) -> String {
    if let Some(t) = dungeon_data::roadmap::topic_by_id(topic_id) {
        if t.number >= 29 {
            format!("Topik: T{} [DLC] · {}", t.number, t.name)
        } else {
            format!("Topik: T{} · {}", t.number, t.name)
        }
    } else if let Some(q) = get_tower_quest_by_id(topic_id) {
        format!("Topik: Menara · {}", q.title)
    } else {
        format!("Topik: {topic_id}")
    }
}

fn resolve_session_topic_name(topic_id: &str) -> String {
    if let Some(t) = dungeon_data::roadmap::topic_by_id(topic_id) {
        if t.number >= 29 {
            format!("T{} [DLC] {}", t.number, t.name)
        } else {
            t.name.clone()
        }
    } else if let Some(q) = get_tower_quest_by_id(topic_id) {
        q.title.clone()
    } else {
        topic_id.to_string()
    }
}

/// Timer pomodoro sederhana (25 menit bawaan): hemat baterai (repaint 1 Hz saat berjalan).
fn show_pomodoro(app: &mut App, ui: &mut Ui) {
    let f = motion::frame_ctx(ui.ctx());
    // Majukan timer bila berjalan; jadwal repaint per 1 detik agar tidak menguras baterai.
    if app.camp.pomodoro_running {
        if let Some(last) = app.camp.pomodoro_last_tick {
            let elapsed = last.elapsed();
            if let Some(left) = app.camp.pomodoro_left {
                if elapsed >= left {
                    app.camp.pomodoro_left = Some(Duration::ZERO);
                    app.camp.pomodoro_running = false;
                    app.camp.pomodoro_last_tick = None;
                    app.play_sfx(SfxKind::Victory);
                    app.toast = Some("Pomodoro selesai! Catat sesinya sekarang.".to_string());
                } else {
                    app.camp.pomodoro_left = Some(left - elapsed);
                }
            }
        }
        if app.camp.pomodoro_running {
            app.camp.pomodoro_last_tick = Some(Instant::now());
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
    }

    let pomo_scope = ui.scope(|ui| {
        theme::pixel_box(ui, PixelBox::Normal, |ui| {
            sprites::icon_pixel_label(ui, UiIcon::Fire, "POMODORO", 11.0, color::GOLD);
            ui.add_space(4.0);
            let label = match app.camp.pomodoro_left {
                Some(left) => {
                    let secs = left.as_secs();
                    format!("{:02}:{:02}", secs / 60, secs % 60)
                }
                None => "25:00".to_string(),
            };
            let timer_color = if app.camp.pomodoro_left == Some(Duration::ZERO) {
                color::GREEN
            } else if app.camp.pomodoro_running {
                color::GOLD
            } else {
                color::CREAM
            };
            ui.label(theme::pixel_text(&label, 22.0, timer_color));
            ui.add_space(6.0);
            if !app.camp.pomodoro_running {
                let is_paused = matches!(app.camp.pomodoro_left, Some(d) if !d.is_zero());
                if is_paused {
                    ui.columns(2, |cols| {
                        if theme::pixel_icon_button_full_width(
                            &mut cols[0],
                            UiIcon::Play,
                            "Lanjutkan",
                            color::GREEN_DARK,
                            color::CREAM,
                        )
                        .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.camp.pomodoro_running = true;
                            app.camp.pomodoro_last_tick = Some(Instant::now());
                            cols[0].ctx().request_repaint_after(Duration::from_secs(1));
                        }
                        if theme::pixel_icon_button_full_width(
                            &mut cols[1],
                            UiIcon::Stop,
                            "Reset",
                            color::DUNGEON,
                            color::RED,
                        )
                        .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.camp.pomodoro_left = None;
                            app.camp.pomodoro_last_tick = None;
                        }
                    });
                } else if app.camp.pomodoro_left == Some(Duration::ZERO) {
                    ui.columns(2, |cols| {
                        if theme::pixel_icon_button_full_width(
                            &mut cols[0],
                            UiIcon::Play,
                            "Mulai 25 mnt",
                            color::GREEN_DARK,
                            color::CREAM,
                        )
                        .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.camp.pomodoro_left = Some(Duration::from_secs(25 * 60));
                            app.camp.pomodoro_running = true;
                            app.camp.pomodoro_last_tick = Some(Instant::now());
                            cols[0].ctx().request_repaint_after(Duration::from_secs(1));
                        }
                        if theme::pixel_icon_button_full_width(
                            &mut cols[1],
                            UiIcon::Plus,
                            "Catat 25 mnt",
                            color::GOLD_DARK,
                            color::CREAM,
                        )
                        .clicked()
                        {
                            app.play_sfx(SfxKind::Click);
                            app.camp.duration_text = "25".to_string();
                            app.camp.session_source = StudySessionSource::Pomodoro;
                            app.camp.topic_picker_open = false;
                            app.camp.show_form = true;
                            app.camp.pomodoro_left = None;
                        }
                    });
                } else if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Play,
                    "Mulai 25 menit",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    app.camp.pomodoro_left = Some(Duration::from_secs(25 * 60));
                    app.camp.pomodoro_running = true;
                    app.camp.pomodoro_last_tick = Some(Instant::now());
                    ui.ctx().request_repaint_after(Duration::from_secs(1));
                }
            } else {
                ui.columns(2, |cols| {
                    if theme::pixel_icon_button_full_width(
                        &mut cols[0],
                        UiIcon::Pause,
                        "Jeda",
                        color::GOLD_DARK,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        app.play_sfx(SfxKind::Click);
                        app.camp.pomodoro_running = false;
                        app.camp.pomodoro_last_tick = None;
                    }
                    if theme::pixel_icon_button_full_width(
                        &mut cols[1],
                        UiIcon::Stop,
                        "Berhenti",
                        color::DUNGEON,
                        color::RED,
                    )
                    .clicked()
                    {
                        app.play_sfx(SfxKind::Click);
                        app.camp.pomodoro_running = false;
                        app.camp.pomodoro_left = None;
                        app.camp.pomodoro_last_tick = None;
                    }
                });
            }
        });
    });

    // Aksen bingkai piksel emas berdenyut lembut saat Pomodoro berjalan (non-Minimal).
    if app.camp.pomodoro_running && !f.quality.is_minimal() {
        let outer = pomo_scope.response.rect;
        let box_rect = Rect::from_min_max(
            outer.min,
            Pos2::new(
                (outer.max.x - 3.0).max(outer.min.x),
                (outer.max.y - 4.0).max(outer.min.y),
            ),
        );
        if ui.is_rect_visible(box_rect) && box_rect.width() >= 16.0 && box_rect.height() >= 16.0 {
            let t = if f.now.is_finite() { f.now as f32 } else { 0.0 };
            let pulse = ((t * 2.8).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
            let alpha = (80.0 + pulse * 165.0).round().clamp(0.0, 255.0) as u8;
            let gold_pulse = Color32::from_rgba_unmultiplied(
                color::GOLD.r(),
                color::GOLD.g(),
                color::GOLD.b(),
                alpha,
            );
            let painter = ui.painter();
            painter.rect_stroke(box_rect, 0.0, Stroke::new(3.0, gold_pulse), StrokeKind::Inside);
            let inset = 4.0;
            let pip = Vec2::splat(3.0);
            for corner in [
                Pos2::new(box_rect.left() + inset, box_rect.top() + inset),
                Pos2::new(box_rect.right() - inset, box_rect.top() + inset),
                Pos2::new(box_rect.left() + inset, box_rect.bottom() - inset),
                Pos2::new(box_rect.right() - inset, box_rect.bottom() - inset),
            ] {
                painter.rect_filled(
                    Rect::from_center_size(
                        Pos2::new(motion::pixel_snap(corner.x), motion::pixel_snap(corner.y)),
                        pip,
                    ),
                    0.0,
                    gold_pulse,
                );
            }
            motion::request_ambient_frame(ui.ctx());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_session(date: &str, minutes: f64) -> StudySession {
        StudySession {
            id: format!("s-{date}"),
            topic_id: "topic-1".to_string(),
            duration_minutes: minutes,
            date: date.to_string(),
            note: None,
            source: StudySessionSource::Manual,
            created_at: 0,
        }
    }

    #[test]
    fn weekly_filter_matches_reducer_and_excludes_future_and_past_weeks() {
        // 2026-12-18 adalah Jumat (minggu mulai Senin 2026-12-14).
        let today = "2026-12-18";
        let sessions = vec![
            mk_session("2026-12-13", 60.0), // minggu lalu (Minggu)
            mk_session("2026-12-14", 30.0), // Senin minggu ini
            mk_session("2026-12-18", 45.0), // Jumat minggu ini
            mk_session("2026-12-21", 90.0), // minggu depan (Senin)
        ];
        assert!((weekly_study_minutes(&sessions, today) - 75.0).abs() < 1e-6);
    }

    #[test]
    fn camp_topic_helpers_cover_all_34_topics_and_dlc_tags() {
        let topics = dungeon_data::roadmap::all_topics_with_dlc();
        assert_eq!(topics.len(), 34);
        let core_label = format_camp_topic_label("topic-1");
        assert!(core_label.contains("T1"));
        assert!(!core_label.contains("[DLC]"));
        let dlc_label = format_camp_topic_label("topic-29");
        assert!(dlc_label.contains("T29 [DLC]"));
        let dlc_session = resolve_session_topic_name("topic-34");
        assert!(dlc_session.contains("T34 [DLC]"));
    }

    #[test]
    fn headless_camp_renders_streak_shield_and_dlc_picker_at_320dp_and_360dp() {
        let dir = std::env::temp_dir().join("dungeon_camp_v31_headless");
        let _ = std::fs::remove_dir_all(&dir);
        let storage = crate::storage::SaveStorage::new(dir.clone());
        let mut app = App::new_with_storage(storage);
        app.screen = crate::app::Screen::Camp;
        app.state.streak = 5;
        app.state.last_active_date = Some(app.cached_today_key().to_string());
        app.state.relics.push("relic-boss-2".to_string());
        app.camp.show_form = true;
        app.camp.topic_picker_open = true;
        app.camp.topic_id = "topic-30".to_string();

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        for width in [320.0_f32, 360.0_f32] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(width, 780.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            out.textures_delta.clear();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn headless_camp_living_campfire_and_pomodoro_pulse_render_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_camp_motion_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = crate::app::Screen::Camp;
        app.camp.pomodoro_left = Some(Duration::from_secs(12 * 60));
        app.camp.pomodoro_running = true;
        app.camp.pomodoro_last_tick = Some(Instant::now());

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        for (reduce_motion, h) in [(false, 640.0_f32), (true, 780.0_f32)] {
            app.state.reduce_motion = reduce_motion;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, h))),
                time: Some(1.6),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= 361.0,
                        "Camp text overflow (max_x={:.1}): '{}'",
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


