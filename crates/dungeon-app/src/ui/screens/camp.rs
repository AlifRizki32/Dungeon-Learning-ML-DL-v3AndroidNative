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
    reducer::Action,
};
use egui::Ui;

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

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

    // Panggung api unggun.
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        let flame_color = if stage.percent >= 100 {
            color::GOLD
        } else if stage.percent > 0 {
            color::ORANGE
        } else {
            color::MUTED
        };
        ui.vertical_centered(|ui| {
            sprites::paint_ui_icon(ui, UiIcon::Campfire, 32.0, flame_color);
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
        theme::colored_bar(
            ui,
            stage.percent as f32 / 100.0,
            color::GREEN,
            &format!("{}%", stage.percent),
        );
    });
    ui.add_space(8.0);

    // Target mingguan.
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Fire, "TARGET MINGGUAN", 11.0, color::GOLD);
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for hours in [3.0, 6.0, 9.0, 12.0] {
                let active = (app.state.weekly_target_hours - hours).abs() < 0.01;
                if theme::pixel_chip(ui, &format!("{hours:.0} jam"), active).clicked() {
                    app.play_sfx(SfxKind::Click);
                    app.apply(Action::SetWeeklyTargetHours { hours });
                }
            }
        });
        ui.add_space(6.0);
        ui.label(theme::vt_text(
            "Bonus mingguan 50 XP otomatis diklaim saat target tercapai.",
            19.0,
            color::MUTED,
        ));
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

            ui.label(theme::vt_text("Topik:", 19.5, color::CREAM));
            let selected_topic_label = if app.camp.topic_id.is_empty() {
                "Topik: Pilih topik...".to_string()
            } else {
                dungeon_data::roadmap::topic_by_id(&app.camp.topic_id)
                    .map(|t| format!("Topik: T{} · {}", t.number, t.name))
                    .unwrap_or_else(|| format!("Topik: {}", app.camp.topic_id))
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
                                for topic in dungeon_data::roadmap::all_topics() {
                                    let selected = app.camp.topic_id == topic.id;
                                    let label = format!("T{} · {}", topic.number, topic.name);
                                    if theme::pixel_icon_button_full_width(
                                        ui,
                                        if selected {
                                            UiIcon::Check
                                        } else {
                                            UiIcon::Book
                                        },
                                        &label,
                                        if selected {
                                            color::GREEN_BOX_BG
                                        } else {
                                            color::PANEL_INNER
                                        },
                                        if selected {
                                            color::GREEN
                                        } else {
                                            color::CREAM
                                        },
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
            let topic_name = dungeon_data::roadmap::topic_by_id(&s.topic_id)
                .map(|t| t.name.clone())
                .unwrap_or_else(|| s.topic_id.clone());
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

/// Timer pomodoro sederhana (25 menit bawaan): hemat baterai (repaint 1 Hz saat berjalan).
fn show_pomodoro(app: &mut App, ui: &mut Ui) {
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
}


