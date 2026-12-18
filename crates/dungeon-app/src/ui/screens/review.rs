//! Ulasan Harian (`ReviewPage.tsx` v2, 393 baris).
//!
//! Antrean kartu yang jatuh tempo (Leitner 0-indexed `0..=4` → 1/3/7/14/30 hari),
//! snapshot sesi tetap (maks 10 kartu tanpa lompat), tombol penilaian
//! Lupa / Ragu / Ingat ≥ 48 dp, dan distribusi 5 kotak Leitner.

use std::collections::BTreeMap;

use dungeon_core::{
    lesson_engine::{
        get_due_review_items, get_review_catalog_item_by_id, schedule_review_item,
        ReviewQueueEntry, ReviewRating, MAX_REVIEW_SESSION_ITEMS, REVIEW_INTERVALS_DAYS,
    },
    reducer::Action,
};
use egui::{Align, Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Warna aksen tiap kotak Leitner 1..5 (baru → mantap jangka panjang).
const LEITNER_BOX_COLORS: [Color32; 5] = [
    color::RED,
    color::ORANGE,
    color::GOLD,
    color::CYAN,
    color::GREEN,
];

#[derive(Default)]
pub struct ReviewUi {
    pub started: bool,
    pub index: usize,
    pub revealed: bool,
    pub graded_count: i64,
    /// Snapshot tetap id kartu sesi ini (maks 10) supaya penjadwalan ulang
    /// kartu yang baru dinilai tidak menggeser atau melompati kartu berikutnya.
    pub session_ids: Vec<String>,
    pub ingat_count: i64,
    pub ragu_count: i64,
    pub lupa_count: i64,
}

impl ReviewUi {
    /// Mulai sesi ulasan baru dengan snapshot daftar id kartu jatuh tempo.
    pub fn start_session(&mut self, item_ids: Vec<String>) {
        self.started = true;
        self.index = 0;
        self.revealed = false;
        self.graded_count = 0;
        self.session_ids = item_ids;
        self.ingat_count = 0;
        self.ragu_count = 0;
        self.lupa_count = 0;
    }

    /// Keluar dari sesi ulasan dan bersihkan state sesi.
    pub fn reset(&mut self) {
        self.started = false;
        self.index = 0;
        self.revealed = false;
        self.graded_count = 0;
        self.session_ids.clear();
        self.ingat_count = 0;
        self.ragu_count = 0;
        self.lupa_count = 0;
    }

    /// Id kartu aktif saat ini dalam snapshot sesi.
    pub fn current_item_id(&self) -> Option<&str> {
        self.session_ids.get(self.index).map(String::as_str)
    }

    /// Apakah seluruh kartu dalam snapshot sesi sudah dinilai.
    pub fn is_session_complete(&self) -> bool {
        self.index >= self.session_ids.len()
    }

    /// Catat penilaian satu kartu dan maju ke indeks berikutnya di snapshot tetap.
    pub fn record_grade(&mut self, rating: ReviewRating) {
        match rating {
            ReviewRating::Ingat => self.ingat_count += 1,
            ReviewRating::Ragu => self.ragu_count += 1,
            ReviewRating::Lupa => self.lupa_count += 1,
        }
        self.graded_count += 1;
        self.index += 1;
        self.revealed = false;
    }
}

/// Hitung distribusi kartu pada 5 kotak Leitner 0-indexed (`0..=4` → 1/3/7/14/30h).
pub(crate) fn compute_box_distribution(
    review_queue: &BTreeMap<String, ReviewQueueEntry>,
) -> [usize; 5] {
    let mut boxes = [0usize; 5];
    for entry in review_queue.values() {
        let idx = (entry.box_ as usize).min(4);
        boxes[idx] += 1;
    }
    boxes
}

#[inline]
fn leitner_font(size_comfortable: f32, size_retro: f32) -> FontId {
    match theme::current_reading_font() {
        ReadingFont::Comfortable => {
            FontId::new(size_comfortable, FontFamily::Name(theme::FONT_READABLE.into()))
        }
        ReadingFont::Retro => FontId::new(size_retro, FontFamily::Name(theme::FONT_VT.into())),
    }
}

/// Gambar satu baris grafik batang kotak Leitner dengan label kontras tinggi berbayangan.
fn render_leitner_bar_row(
    ui: &mut Ui,
    display_box: usize,
    interval_days: i64,
    count: usize,
    total_cards: usize,
    fill_color: Color32,
) {
    let row_w = ui.available_width().max(180.0);
    let row_h = 22.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(row_w, row_h), egui::Sense::hover());

    if !ui.is_rect_visible(rect) {
        return;
    }

    let painter = ui.painter().with_clip_rect(rect);
    let label_w = (row_w * 0.36).clamp(96.0, 118.0);
    let label_text = format!("Kotak {display_box} ({interval_days}h)");
    let label_color = if count > 0 { color::CREAM } else { color::MUTED };
    painter.text(
        Pos2::new(rect.left(), rect.center().y),
        Align2::LEFT_CENTER,
        label_text,
        leitner_font(12.5, 16.0),
        label_color,
    );

    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left() + label_w + 6.0, rect.top() + 1.0),
        Pos2::new(rect.right(), rect.bottom() - 1.0),
    );
    painter.rect_filled(bar_rect, 0.0, color::ABYSS);
    painter.rect_stroke(
        bar_rect,
        0.0,
        Stroke::new(1.5, color::BORDER_LIGHT),
        StrokeKind::Inside,
    );

    let frac = if total_cards > 0 {
        (count as f32 / total_cards as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let inner_w = (bar_rect.width() - 4.0).max(0.0);
    let inner_h = (bar_rect.height() - 4.0).max(0.0);
    if count > 0 && inner_w > 0.0 && inner_h > 0.0 {
        let fill_w = (inner_w * frac).max(6.0).min(inner_w);
        let fill_rect = Rect::from_min_size(
            bar_rect.min + Vec2::new(2.0, 2.0),
            Vec2::new(fill_w, inner_h),
        );
        painter.rect_filled(fill_rect, 0.0, fill_color);
        // Sorot atas tipis khas bar 16-bit.
        let shine = Rect::from_min_size(fill_rect.min, Vec2::new(fill_w, 2.5_f32.min(inner_h)));
        painter.rect_filled(
            shine,
            0.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 55),
        );
    }

    let count_text = format!("{count} kartu");
    let font = leitner_font(12.0, 15.5);
    let center = bar_rect.center();
    // Garis luar gelap 1 px (konsisten dengan `theme::colored_bar`) agar teks selalu tajam.
    for offset in [
        Vec2::new(-1.0, 0.0),
        Vec2::new(1.0, 0.0),
        Vec2::new(0.0, -1.0),
        Vec2::new(0.0, 1.0),
        Vec2::new(1.0, 1.0),
    ] {
        painter.text(
            center + offset,
            Align2::CENTER_CENTER,
            &count_text,
            font.clone(),
            color::BORDER_DARK,
        );
    }
    painter.text(
        center,
        Align2::CENTER_CENTER,
        &count_text,
        font,
        if count > 0 { color::CREAM } else { color::MUTED },
    );
}

pub fn show_review(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Refresh, "ULASAN HARIAN", 15.0, color::GREEN);
    ui.add(
        egui::Label::new(theme::vt_text(
            "Kartu review terjadwal — nilai kejujuranmu: Lupa / Ragu / Ingat.",
            19.0,
            color::MUTED,
        ))
        .wrap(),
    );
    ui.add_space(8.0);

    let today = app.cached_today_key().to_string();
    let due = get_due_review_items(&app.state.review_queue, &today, MAX_REVIEW_SESSION_ITEMS);

    // Distribusi 5 kotak Leitner (core menyimpan 0..=4 → tampilkan Kotak 1..5).
    let boxes = compute_box_distribution(&app.state.review_queue);
    let total_cards = app.state.review_queue.len();
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(
            egui::Label::new(theme::pixel_text(
                "DISTRIBUSI KOTAK LEITNER",
                10.5,
                color::GOLD,
            ))
            .wrap(),
        );
        ui.add_space(8.0);
        for (idx, &count) in boxes.iter().enumerate() {
            render_leitner_bar_row(
                ui,
                idx + 1,
                REVIEW_INTERVALS_DAYS[idx],
                count,
                total_cards,
                LEITNER_BOX_COLORS[idx],
            );
            if idx + 1 < boxes.len() {
                ui.add_space(5.0);
            }
        }
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "Total antrean: {} kartu · Jatuh tempo hari ini: {}",
                    total_cards, due.total_due_count
                ),
                18.0,
                color::MUTED,
            ))
            .wrap(),
        );
    });
    ui.add_space(8.0);

    if !app.review.started {
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!(
                        "Kartu jatuh tempo hari ini: {} (maks {MAX_REVIEW_SESSION_ITEMS} per sesi).",
                        due.total_due_count
                    ),
                    19.5,
                    color::CREAM,
                ))
                .wrap(),
            );
            ui.add_space(8.0);
            if due.session_items.is_empty() {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    sprites::paint_ui_icon(ui, UiIcon::Check, 15.0, color::GREEN);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            "Tidak ada kartu jatuh tempo. Selesaikan chunk pelajaran untuk menambah kartu review.",
                            18.5,
                            color::MUTED,
                        ))
                        .wrap(),
                    );
                });
            } else if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Play,
                &format!("Mulai Sesi Ulasan ({} kartu)", due.session_items.len()),
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                let snapshot_ids: Vec<String> = due
                    .session_items
                    .iter()
                    .map(|item| item.id.to_string())
                    .collect();
                app.review.start_session(snapshot_ids);
            }
        });
        return;
    }

    // Lewati entri basi bila state di-reset/impor di tengah sesi.
    while let Some(id) = app.review.current_item_id() {
        if get_review_catalog_item_by_id(id).is_some() && app.state.review_queue.contains_key(id) {
            break;
        }
        app.review.index += 1;
        app.review.revealed = false;
    }

    if app.review.is_session_complete() {
        theme::pixel_box(ui, PixelBox::Green, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                sprites::paint_ui_icon(ui, UiIcon::Check, 16.0, color::GREEN);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!("Sesi selesai! {} kartu dinilai hari ini.", app.review.graded_count),
                        20.5,
                        color::GREEN,
                    ))
                    .wrap(),
                );
            });
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!(
                        "Ingat: {} · Ragu: {} · Lupa: {}",
                        app.review.ingat_count, app.review.ragu_count, app.review.lupa_count
                    ),
                    19.0,
                    color::CREAM,
                ))
                .wrap(),
            );
            ui.add_space(8.0);
            if !due.session_items.is_empty() {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Refresh,
                    &format!("Mulai Sesi Baru ({} kartu tersisa)", due.total_due_count),
                    color::GOLD_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    let next_ids: Vec<String> = due
                        .session_items
                        .iter()
                        .map(|item| item.id.to_string())
                        .collect();
                    app.review.start_session(next_ids);
                }
                ui.add_space(6.0);
            }
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Check,
                "Selesai",
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.review.reset();
            }
        });
        return;
    }

    let item_id = app.review.session_ids[app.review.index].clone();
    let Some(cat) = get_review_catalog_item_by_id(&item_id) else {
        app.review.reset();
        return;
    };
    let current_entry = app.state.review_queue.get(&item_id).cloned();
    let current_box = current_entry.as_ref().map(|e| e.box_.min(4)).unwrap_or(0);
    let display_box = current_box + 1;
    let total_in_session = app.review.session_ids.len();
    let scroll_id = ui.make_persistent_id("review_scroll_to_ratings_frames");

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(
            egui::Label::new(theme::pixel_text(
                &format!(
                    "KARTU {}/{} · KOTAK {} ({}h)",
                    app.review.index + 1,
                    total_in_session,
                    display_box,
                    REVIEW_INTERVALS_DAYS[current_box as usize],
                ),
                10.0,
                color::GOLD,
            ))
            .wrap(),
        );
        ui.add_space(2.0);
        ui.add(
            egui::Label::new(theme::vt_text(cat.chunk_title, 18.0, color::CYAN)).wrap(),
        );
        ui.add_space(8.0);

        // Kotak pertanyaan gelap.
        egui::Frame::default()
            .fill(color::PANEL_DARK)
            .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.add(
                    egui::Label::new(theme::vt_text(&cat.item.front, 21.5, color::CREAM)).wrap(),
                );
            });

        if app.review.revealed {
            ui.add_space(8.0);
            egui::Frame::default()
                .fill(color::GREEN_BOX_BG)
                .stroke(Stroke::new(1.5, color::GREEN))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(theme::pixel_text("JAWABAN", 9.0, color::GREEN));
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(&cat.item.back, 20.0, color::CREAM)).wrap(),
                    );
                });

            ui.add_space(10.0);
            ui.add(
                egui::Label::new(theme::pixel_text("SEBERAPA INGAT?", 10.0, color::GOLD)).wrap(),
            );
            ui.add_space(6.0);

            let scale = app.state.settings.interval_scale;
            let lupa_sched =
                schedule_review_item(current_entry.as_ref(), ReviewRating::Lupa, scale, &today);
            let ragu_sched =
                schedule_review_item(current_entry.as_ref(), ReviewRating::Ragu, scale, &today);
            let ingat_sched =
                schedule_review_item(current_entry.as_ref(), ReviewRating::Ingat, scale, &today);

            let ratings = [
                (
                    UiIcon::MoodSad,
                    format!(
                        "Lupa · Kotak {} ({}h)",
                        lupa_sched.box_ + 1,
                        lupa_sched.interval_days
                    ),
                    ReviewRating::Lupa,
                    color::RED_DARK,
                    SfxKind::PlayerHit,
                ),
                (
                    UiIcon::MoodUnsure,
                    format!(
                        "Ragu · Kotak {} ({}h)",
                        ragu_sched.box_ + 1,
                        ragu_sched.interval_days
                    ),
                    ReviewRating::Ragu,
                    color::GOLD_DARK,
                    SfxKind::Attack,
                ),
                (
                    UiIcon::MoodHappy,
                    format!(
                        "Ingat · Kotak {} ({}h)",
                        ingat_sched.box_ + 1,
                        ingat_sched.interval_days
                    ),
                    ReviewRating::Ingat,
                    color::GREEN_DARK,
                    SfxKind::Victory,
                ),
            ];
            let mut last_rating_resp = None;
            for (icon, label, rating, bg, sfx) in ratings {
                let resp =
                    theme::pixel_icon_button_full_width(ui, icon, &label, bg, color::CREAM);
                if resp.clicked() {
                    app.play_sfx(sfx);
                    app.apply(Action::GradeReviewItem {
                        item_id: item_id.clone(),
                        rating,
                    });
                    app.review.record_grade(rating);
                    ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 0u8));
                }
                last_rating_resp = Some(resp);
                ui.add_space(6.0);
            }
            if let Some(last_resp) = last_rating_resp {
                let pending_scroll = ui
                    .ctx()
                    .data(|d| d.get_temp::<u8>(scroll_id))
                    .unwrap_or(0);
                if pending_scroll > 0 {
                    last_resp.scroll_to_me(Some(Align::BOTTOM));
                    let next_count = pending_scroll - 1;
                    ui.ctx().data_mut(|d| d.insert_temp(scroll_id, next_count));
                    if next_count > 0 {
                        ui.ctx().request_repaint();
                    }
                }
            }
        } else {
            ui.add_space(10.0);
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Eye,
                "Lihat Jawaban",
                color::DUNGEON,
                color::CYAN,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.review.revealed = true;
                ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 2u8));
            }
        }

        ui.add_space(6.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Back,
            "Keluar Sesi",
            color::DUNGEON,
            color::MUTED,
        )
        .clicked()
        {
            app.play_sfx(SfxKind::Click);
            ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 0u8));
            app.review.reset();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_core::{
        lesson_engine::get_all_review_catalog_items,
        reducer::{ActionContext, Reducer},
        state::GameState,
    };

    #[test]
    fn box_distribution_counts_zero_indexed_boxes_0_to_4_without_dropping_box_0() {
        let mut queue = BTreeMap::new();
        queue.insert(
            "a".to_string(),
            ReviewQueueEntry {
                box_: 0,
                due: "2026-12-18".to_string(),
            },
        );
        queue.insert(
            "b".to_string(),
            ReviewQueueEntry {
                box_: 0,
                due: "2026-12-18".to_string(),
            },
        );
        queue.insert(
            "c".to_string(),
            ReviewQueueEntry {
                box_: 1,
                due: "2026-12-21".to_string(),
            },
        );
        queue.insert(
            "d".to_string(),
            ReviewQueueEntry {
                box_: 4,
                due: "2027-01-17".to_string(),
            },
        );
        // Nilai di luar rentang di-clamp aman ke kotak terakhir (4).
        queue.insert(
            "e".to_string(),
            ReviewQueueEntry {
                box_: 9,
                due: "2027-01-17".to_string(),
            },
        );

        let dist = compute_box_distribution(&queue);
        assert_eq!(dist, [2, 1, 0, 0, 2]);
        assert_eq!(dist.iter().sum::<usize>(), queue.len());
    }

    #[test]
    fn snapshot_session_reviews_all_10_due_cards_without_skipping_any() {
        let today = "2026-12-18";
        let ctx = ActionContext {
            today_key: today.to_string(),
            now_iso: "2026-12-18T10:00:00Z".to_string(),
        };
        let mut state = GameState::default();
        let catalog_items = get_all_review_catalog_items();
        assert!(catalog_items.len() >= 12);

        for cat in catalog_items.iter().take(12) {
            state.review_queue.insert(
                cat.item.id.clone(),
                ReviewQueueEntry {
                    box_: 0,
                    due: today.to_string(),
                },
            );
        }

        let due = get_due_review_items(&state.review_queue, today, MAX_REVIEW_SESSION_ITEMS);
        assert_eq!(due.total_due_count, 12);
        assert_eq!(due.session_items.len(), 10);

        let expected_ids: Vec<String> = due
            .session_items
            .iter()
            .map(|i| i.id.to_string())
            .collect();

        let mut ui_state = ReviewUi::default();
        ui_state.start_session(expected_ids.clone());

        let mut reviewed_ids = Vec::new();
        let ratings = [
            ReviewRating::Ingat,
            ReviewRating::Ragu,
            ReviewRating::Lupa,
        ];

        while !ui_state.is_session_complete() {
            let id = ui_state.current_item_id().expect("card present").to_string();
            assert!(get_review_catalog_item_by_id(&id).is_some());
            reviewed_ids.push(id.clone());

            let rating = ratings[ui_state.index % ratings.len()];
            let (next_state, _) = Reducer::apply(
                state,
                Action::GradeReviewItem {
                    item_id: id,
                    rating,
                },
                &ctx,
            );
            state = next_state;
            ui_state.record_grade(rating);
        }

        // Semua 10 kartu dinilai tepat satu kali sesuai urutan snapshot, nol lompat!
        assert_eq!(reviewed_ids, expected_ids);
        assert_eq!(ui_state.graded_count, 10);
        assert_eq!(ui_state.ingat_count, 4);
        assert_eq!(ui_state.ragu_count, 3);
        assert_eq!(ui_state.lupa_count, 3);

        // Sisa 2 kartu masih jatuh tempo untuk sesi berikutnya.
        let remaining = get_due_review_items(&state.review_queue, today, MAX_REVIEW_SESSION_ITEMS);
        assert_eq!(remaining.total_due_count, 2);
    }
}
