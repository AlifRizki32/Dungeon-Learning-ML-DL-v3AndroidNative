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
use egui::Ui;

use crate::{
    app::{today_key, App},
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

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

pub fn show_review(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Refresh, "ULASAN HARIAN", 16.0, color::GREEN);
    ui.label(theme::vt_text(
        "Kartu review terjadwal — nilai kejujuranmu: Lupa / Ragu / Ingat.",
        20.0,
        color::MUTED,
    ));
    ui.add_space(8.0);

    let today = today_key();
    let due = get_due_review_items(&app.state.review_queue, &today, MAX_REVIEW_SESSION_ITEMS);

    // Distribusi 5 kotak Leitner (core menyimpan 0..=4 → tampilkan Kotak 1..5).
    let boxes = compute_box_distribution(&app.state.review_queue);
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(theme::pixel_text("DISTRIBUSI KOTAK LEITNER", 11.0, color::GOLD));
        ui.add_space(4.0);
        for (idx, &count) in boxes.iter().enumerate() {
            let display_box = idx + 1;
            let interval_days = REVIEW_INTERVALS_DAYS[idx];
            ui.label(theme::vt_text(
                &format!("Kotak {display_box} ({interval_days}h): {count} kartu"),
                20.0,
                if count > 0 { color::CREAM } else { color::MUTED },
            ));
        }
        ui.add_space(2.0);
        ui.label(theme::vt_text(
            &format!(
                "Total kartu dalam antrean: {} · Jatuh tempo: {}",
                app.state.review_queue.len(),
                due.total_due_count
            ),
            19.0,
            color::MUTED,
        ));
    });
    ui.add_space(8.0);

    if !app.review.started {
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(theme::vt_text(
                &format!(
                    "Kartu jatuh tempo hari ini: {} (maks {MAX_REVIEW_SESSION_ITEMS} per sesi).",
                    due.total_due_count
                ),
                21.0,
                color::CREAM,
            ));
            ui.add_space(6.0);
            if due.session_items.is_empty() {
                sprites::icon_label(
                    ui,
                    UiIcon::Check,
                    "Tidak ada kartu jatuh tempo. Selesaikan chunk pelajaran untuk menambah kartu review.",
                    19.0,
                    color::MUTED,
                );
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
            sprites::icon_label(
                ui,
                UiIcon::Check,
                &format!("Sesi selesai! {} kartu dinilai hari ini.", app.review.graded_count),
                22.0,
                color::GREEN,
            );
            ui.label(theme::vt_text(
                &format!(
                    "Ingat: {} · Ragu: {} · Lupa: {}",
                    app.review.ingat_count, app.review.ragu_count, app.review.lupa_count
                ),
                20.0,
                color::CREAM,
            ));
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

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(theme::pixel_text(
            &format!(
                "KARTU {}/{} · Kotak {} ({}h) · {}",
                app.review.index + 1,
                total_in_session,
                display_box,
                REVIEW_INTERVALS_DAYS[current_box as usize],
                cat.chunk_title
            ),
            10.0,
            color::GOLD,
        ));
        ui.add_space(6.0);
        ui.label(theme::vt_text(&cat.item.front, 23.0, color::CREAM));

        if app.review.revealed {
            ui.add_space(8.0);
            egui::Frame::default()
                .fill(color::GREEN_BOX_BG)
                .stroke(egui::Stroke::new(1.0, color::GREEN))
                .inner_margin(egui::Margin::same(8))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(theme::vt_text(&cat.item.back, 21.0, color::GREEN));
                });

            ui.add_space(10.0);
            ui.label(theme::pixel_text("SEBERAPA INGAT?", 10.0, color::GOLD));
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
            for (icon, label, rating, bg, sfx) in ratings {
                if theme::pixel_icon_button_full_width(ui, icon, &label, bg, color::CREAM).clicked()
                {
                    app.play_sfx(sfx);
                    app.apply(Action::GradeReviewItem {
                        item_id: item_id.clone(),
                        rating,
                    });
                    app.review.record_grade(rating);
                }
                ui.add_space(4.0);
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
