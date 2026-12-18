//! Ulasan Harian (`ReviewPage.tsx` v2.1.0).
//!
//! Antrean 206 kartu Leitner lintas Lantai 1–6 & Ekspansi Lantai 7 DLC
//! (0-indexed `0..=4` → 1/3/7/14/30 hari), HUD Gamifikasi Ulasan Harian
//! (XP harian dengan pengganda Ksatria/Relik + isi ulang Ramuan Memori +
//! Misi Harian 5 kartu), snapshot sesi tetap (maks 10 kartu tanpa lompat),
//! tombol penilaian Lupa / Ragu / Ingat ≥ 48 dp, dan distribusi 5 kotak Leitner.

use std::collections::BTreeMap;

use dungeon_core::{
    lesson_engine::{
        compute_review_xp_rates, get_all_review_catalog_items, get_daily_quest_snapshots,
        get_due_review_items, get_review_catalog_item_by_id, schedule_review_item,
        ReviewCatalogItem, ReviewQueueEntry, ReviewRating, DAILY_QUEST_REVIEW_TARGET,
        DAILY_QUEST_REWARD_XP, MAX_REVIEW_MEMORY_POTIONS, MAX_REVIEW_SESSION_ITEMS,
        REVIEW_CARDS_PER_POTION, REVIEW_CARD_BASE_XP, REVIEW_DAILY_XP_CAP, REVIEW_INTERVALS_DAYS,
    },
    pedagogy::detect_symbols_in_texts,
    reducer::Action,
    spellbook::{get_active_relic_effects, get_avatar_perk},
    state::{DailyQuestId, GameState},
};
use egui::{Align, Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, StrokeKind, Ui, Vec2};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        motion::{self, BurstKind, EdgeFlashKind},
        sprites::{self, UiIcon},
        symbol_decoder,
        theme::{self, color, PixelBox, ReadingFont},
    },
};

/// Durasi animasi balik kartu kilas piksel 3D (0,24 detik).
const FLIP_DURATION_SECS: f64 = 0.24;

#[inline]
fn current_motion_time(ctx: &egui::Context, f: motion::FrameMotionCtx) -> f64 {
    if f.now > 0.0 {
        f.now
    } else {
        ctx.input(|i| i.time)
    }
}

/// Warna aksen tiap kotak Leitner 1..5 (baru → mantap jangka panjang).
const LEITNER_BOX_COLORS: [Color32; 5] = [
    color::RED,
    color::ORANGE,
    color::GOLD,
    color::CYAN,
    color::GREEN,
];

/// Ringkasan HUD Gamifikasi Ulasan Harian untuk tanggal `today`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReviewHudSummary {
    pub card_xp: i64,
    pub daily_cap: i64,
    pub today_xp: i64,
    pub today_cards: u32,
    pub has_bonus_rate: bool,
    pub bonus_badge_text: Option<String>,
    pub potion_progress: u32,
    pub potion_target: u32,
    pub stored_potions: u32,
    pub max_potions: u32,
    pub quest_progress: u32,
    pub quest_target: u32,
    pub quest_claimed: bool,
    pub quest_reward_xp: i64,
}

/// Hitung ringkasan HUD Ulasan Harian efektif untuk `today`.
///
/// Mengikuti aturan v2.1.0:
/// - `today_xp` & `today_cards` otomatis reset ke 0 bila `review_daily_xp.date != today`.
/// - `potion_progress` SELALU dipertahankan lintas hari!
/// - Bonus badge aktif ditampilkan saat `card_xp > 3` (Ksatria 1,5× dan/atau Relik),
///   maupun bila batas harian meningkat dari bonus relik (`daily_cap > 30`).
pub(crate) fn compute_review_hud_summary(state: &GameState, today: &str) -> ReviewHudSummary {
    let (card_xp, daily_cap) = compute_review_xp_rates(&state.avatar_id, &state.relics);
    let same_day = state.review_daily_xp.date == today;
    let today_xp = if same_day {
        state.review_daily_xp.xp.max(0)
    } else {
        0
    };
    let today_cards = if same_day {
        state.review_daily_xp.cards_reviewed
    } else {
        0
    };
    // Progres Ramuan Memori dipertahankan lintas hari sesuai reducer core.
    let potion_progress = state
        .review_daily_xp
        .potion_progress
        .min(REVIEW_CARDS_PER_POTION);
    let stored_potions = state.review_memory_potions.min(MAX_REVIEW_MEMORY_POTIONS);

    let perk = get_avatar_perk(&state.avatar_id);
    let relic_fx = get_active_relic_effects(&state.relics);
    let is_knight_bonus = perk.review_xp_multiplier > 1.0;
    let bonus_pct = relic_fx.bonus_review_xp_pct;
    let has_bonus_rate = card_xp > REVIEW_CARD_BASE_XP;

    let bonus_badge_text = if has_bonus_rate {
        if is_knight_bonus && bonus_pct > 0 {
            Some(format!(
                "Bonus Aktif: {} 1,5x + Relik +{bonus_pct}% (+{card_xp} XP/kartu)",
                perk.avatar_name
            ))
        } else if is_knight_bonus {
            Some(format!(
                "Bonus Aktif: {} — {} (1,5x XP Ulasan)",
                perk.avatar_name, perk.perk_name
            ))
        } else if bonus_pct > 0 {
            Some(format!(
                "Bonus Aktif: Relik +{bonus_pct}% (+{card_xp} XP/kartu)"
            ))
        } else {
            Some(format!("Bonus XP Ulasan Aktif (+{card_xp} XP/kartu)"))
        }
    } else if daily_cap > REVIEW_DAILY_XP_CAP && bonus_pct > 0 {
        Some(format!(
            "Bonus Relik +{bonus_pct}% (Batas harian naik jadi {daily_cap} XP)"
        ))
    } else {
        None
    };

    let review_quest = get_daily_quest_snapshots(state, today)
        .into_iter()
        .find(|q| q.id == DailyQuestId::Review);
    let (quest_progress, quest_target, quest_claimed, quest_reward_xp) = match review_quest {
        Some(q) => (q.progress, q.target, q.claimed, q.reward_xp),
        None => (0, DAILY_QUEST_REVIEW_TARGET, false, DAILY_QUEST_REWARD_XP),
    };

    ReviewHudSummary {
        card_xp,
        daily_cap,
        today_xp,
        today_cards,
        has_bonus_rate,
        bonus_badge_text,
        potion_progress,
        potion_target: REVIEW_CARDS_PER_POTION,
        stored_potions,
        max_potions: MAX_REVIEW_MEMORY_POTIONS,
        quest_progress,
        quest_target,
        quest_claimed,
        quest_reward_xp,
    }
}

/// Label sumber kartu ringkas untuk header kartu review (Inti / Menara Master / DLC L7).
pub(crate) fn format_card_source_label(cat: &ReviewCatalogItem) -> (String, Color32) {
    if let Some(qid) = cat.quest_id {
        (
            format!("Menara Master ({}) · {}", qid.to_uppercase(), cat.chunk_title),
            color::GOLD,
        )
    } else if (29..=34).contains(&cat.topic_id) {
        (
            format!("DLC L7 · Topik #{} · {}", cat.topic_id, cat.chunk_title),
            color::PURPLE_LIGHT,
        )
    } else {
        (
            format!("Topik #{} · {}", cat.topic_id, cat.chunk_title),
            color::CYAN,
        )
    }
}

#[derive(Default)]
pub struct ReviewUi {
    pub started: bool,
    pub index: usize,
    pub revealed: bool,
    /// Waktu mulai animasi balik kartu kilas piksel 3D (`None` saat diam / Minimal).
    pub flip_started_at: Option<f64>,
    pub graded_count: i64,
    /// Snapshot tetap id kartu sesi ini (maks 10) supaya penjadwalan ulang
    /// kartu yang baru dinilai tidak menggeser atau melompati kartu berikutnya.
    pub session_ids: Vec<String>,
    pub ingat_count: i64,
    pub ragu_count: i64,
    pub lupa_count: i64,
    /// Total XP ulasan (+ misi harian) yang diperoleh selama sesi ini.
    pub session_xp_earned: i64,
    /// Jumlah Ramuan Memori yang terisi ulang selama sesi ini.
    pub session_potions_refilled: u32,
    /// ID simbol yang sedang dibuka pada Dekoder Simbol kartu kilas aktif.
    pub active_symbol_id: Option<String>,
}

impl ReviewUi {
    /// Mulai sesi ulasan baru dengan snapshot daftar id kartu jatuh tempo.
    pub fn start_session(&mut self, item_ids: Vec<String>) {
        self.started = true;
        self.index = 0;
        self.revealed = false;
        self.flip_started_at = None;
        self.graded_count = 0;
        self.session_ids = item_ids;
        self.ingat_count = 0;
        self.ragu_count = 0;
        self.lupa_count = 0;
        self.session_xp_earned = 0;
        self.session_potions_refilled = 0;
        self.active_symbol_id = None;
    }

    /// Keluar dari sesi ulasan dan bersihkan state sesi.
    pub fn reset(&mut self) {
        self.started = false;
        self.index = 0;
        self.revealed = false;
        self.flip_started_at = None;
        self.graded_count = 0;
        self.session_ids.clear();
        self.ingat_count = 0;
        self.ragu_count = 0;
        self.lupa_count = 0;
        self.session_xp_earned = 0;
        self.session_potions_refilled = 0;
        self.active_symbol_id = None;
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
        self.flip_started_at = None;
        self.active_symbol_id = None;
    }

    /// Catat perolehan XP & isi ulang Ramuan Memori dari kartu yang baru dinilai.
    pub fn record_grade_rewards(&mut self, xp_gained: i64, potions_gained: u32) {
        self.session_xp_earned += xp_gained.max(0);
        self.session_potions_refilled = self
            .session_potions_refilled
            .saturating_add(potions_gained);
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

/// Lukis animasi balik kartu kilas piksel 3D bergaya Duolingo (`0,24 s`):
/// menskalakan lebar kartu terpusat memakai `card_flip_scale_x(p)`, menampilkan sisi
/// pertanyaan saat `p < 0.5` dan sisi jawaban saat `p >= 0.5`, serta bilah kilau
/// piksel emas/krem vertikal melintang di tengah sesuai `card_flip_glint_alpha(p)`.
fn paint_flipping_flashcard(ui: &mut Ui, front: &str, back: &str, progress: f32) {
    let p = motion::clamp01(progress);
    let scale_x = motion::card_flip_scale_x(p);
    let glint = motion::card_flip_glint_alpha(p);
    let full_w = ui.available_width().max(64.0);
    let text_wrap_w = (full_w - 20.0).max(44.0);

    let front_clean = theme::sanitize_display_text(front).into_owned();
    let back_clean = theme::sanitize_display_text(back).into_owned();
    let front_galley = ui.painter().layout(
        front_clean,
        leitner_font(16.5, 21.5),
        color::CREAM,
        text_wrap_w,
    );
    let back_galley = ui.painter().layout(
        back_clean,
        leitner_font(15.5, 20.0),
        color::CREAM,
        text_wrap_w,
    );

    let front_h = front_galley.size().y + 20.0;
    let back_h = back_galley.size().y + 38.0;
    let card_h = front_h.max(back_h).clamp(64.0, 320.0);

    let (slot_rect, _) = ui.allocate_exact_size(Vec2::new(full_w, card_h), egui::Sense::hover());
    if !ui.is_rect_visible(slot_rect) {
        return;
    }

    let card_w = motion::pixel_snap((full_w * scale_x).max(8.0)).min(full_w);
    let card_rect = Rect::from_center_size(slot_rect.center(), Vec2::new(card_w, card_h));
    let painter = ui.painter().with_clip_rect(slot_rect);

    let show_back = p >= 0.5;
    let (bg, base_border, top_bevel) = if show_back {
        (
            color::GREEN_BOX_BG,
            color::GREEN,
            Color32::from_rgb(0x23, 0x4c, 0x41),
        )
    } else {
        (color::PANEL_DARK, color::BORDER_LIGHT, color::PANEL_LIGHT)
    };

    // Bayangan tipis 2px di dasar kartu selama berputar.
    let shadow_rect = Rect::from_center_size(
        Pos2::new(card_rect.center().x, card_rect.bottom() - 1.0),
        Vec2::new((card_w - 2.0).max(4.0), 3.0),
    );
    painter.rect_filled(shadow_rect, 0.0, color::BORDER_DARK);

    // Badan kartu + bevel sorot atas 2px.
    painter.rect_filled(card_rect, 0.0, bg);
    let bevel_rect = Rect::from_min_max(
        card_rect.left_top() + Vec2::new(2.0, 2.0),
        Pos2::new(
            (card_rect.right() - 2.0).max(card_rect.left() + 2.0),
            (card_rect.top() + 4.0).min(card_rect.bottom()),
        ),
    );
    if bevel_rect.width() > 0.0 && bevel_rect.height() > 0.0 {
        painter.rect_filled(bevel_rect, 0.0, top_bevel);
    }

    // Konten sisi depan / belakang diklip kaku di dalam kartu tanpa reflow vertikal.
    if card_w >= 40.0 {
        let content_clip = card_rect.shrink2(Vec2::new(6.0, 4.0));
        if content_clip.is_positive() {
            let cp = painter.with_clip_rect(content_clip);
            let anchor_x = card_rect.center().x - text_wrap_w * 0.5;
            if show_back {
                let header_y = card_rect.top() + 10.0;
                cp.text(
                    Pos2::new(anchor_x, header_y),
                    Align2::LEFT_TOP,
                    "JAWABAN",
                    FontId::new(9.0, FontFamily::Name(theme::FONT_PIXEL.into())),
                    color::GREEN,
                );
                cp.galley(
                    Pos2::new(anchor_x, header_y + 18.0),
                    back_galley,
                    color::CREAM,
                );
            } else {
                let text_y = card_rect.center().y - front_galley.size().y * 0.5;
                cp.galley(Pos2::new(anchor_x, text_y), front_galley, color::CREAM);
            }
        }
    }

    let border_col = if glint > 0.25 { color::GOLD } else { base_border };
    painter.rect_stroke(card_rect, 0.0, Stroke::new(2.0, border_col), StrokeKind::Inside);

    // Bilah kilau piksel emas/krem vertikal tajam melintang di tengah kartu sesuai `glint`.
    if glint > 0.02 {
        let gp = painter.with_clip_rect(card_rect);
        let outer_w = motion::pixel_snap((card_w * 0.42).clamp(4.0, 24.0)).min(card_w);
        let core_w = motion::pixel_snap((card_w * 0.16).clamp(2.0, 8.0)).min(outer_w);
        let gold_a = (glint * 215.0).round().clamp(0.0, 255.0) as u8;
        let cream_a = (glint * 250.0).round().clamp(0.0, 255.0) as u8;
        let cx = motion::pixel_snap(card_rect.center().x);
        gp.rect_filled(
            Rect::from_center_size(
                Pos2::new(cx, card_rect.center().y),
                Vec2::new(outer_w, card_h),
            ),
            0.0,
            Color32::from_rgba_unmultiplied(
                color::GOLD.r(),
                color::GOLD.g(),
                color::GOLD.b(),
                gold_a,
            ),
        );
        gp.rect_filled(
            Rect::from_center_size(
                Pos2::new(cx, card_rect.center().y),
                Vec2::new(core_w, card_h),
            ),
            0.0,
            Color32::from_rgba_unmultiplied(
                color::CREAM.r(),
                color::CREAM.g(),
                color::CREAM.b(),
                cream_a,
            ),
        );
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

/// Gambar kartu HUD Gamifikasi Ulasan Harian (`PixelBox::Cyan`):
/// 1) Bilah XP harian dengan pengganda Ksatria/Relik + lencana bonus aktif,
/// 2) Isi Ulang Ramuan Memori (`potion_progress / 10` + simpanan `X/5`),
/// 3) Counter Misi Harian ulasan (`X/5 kartu hari ini`, `+15 XP`).
fn render_review_hud(ui: &mut Ui, hud: &ReviewHudSummary) {
    theme::pixel_box(ui, PixelBox::Cyan, |ui| {
        ui.set_min_width(ui.available_width());
        sprites::icon_pixel_label(ui, UiIcon::Sparkle, "HUD ULASAN HARIAN", 10.5, color::CYAN);
        ui.add_space(6.0);

        // 1. Progres XP Ulasan Hari Ini
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!(
                    "XP Ulasan Hari Ini ({} kartu jatuh tempo dinilai)",
                    hud.today_cards
                ),
                18.0,
                color::CREAM,
            ))
            .wrap(),
        );
        ui.add_space(4.0);
        let xp_frac = (hud.today_xp as f32 / hud.daily_cap.max(1) as f32).clamp(0.0, 1.0);
        theme::colored_bar_with_id(
            ui,
            "review_hud_xp",
            xp_frac,
            color::CYAN,
            &format!("{}/{} XP (+{} XP/kartu)", hud.today_xp, hud.daily_cap, hud.card_xp),
        );

        if let Some(badge) = &hud.bonus_badge_text {
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(color::GOLD_BOX_BG)
                .stroke(Stroke::new(1.5, color::GOLD))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        sprites::paint_ui_icon(ui, UiIcon::Sparkle, 14.0, color::GOLD);
                        ui.add(
                            egui::Label::new(theme::vt_text(badge, 17.5, color::GOLD)).wrap(),
                        );
                    });
                });
        }
        if hud.today_xp >= hud.daily_cap {
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Batas XP harian tercapai — ulasan tetap mengisi Ramuan Memori & jadwal Leitner.",
                    17.5,
                    color::MUTED,
                ))
                .wrap(),
            );
        }

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        // 2. Isi Ulang Ramuan Memori (`potion_progress / 10` + simpanan `X/5`)
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            sprites::paint_ui_icon(ui, UiIcon::Flask, 15.0, color::GOLD);
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!(
                        "Isi Ulang Ramuan Memori · Ramuan Tersimpan: {}/{}",
                        hud.stored_potions, hud.max_potions
                    ),
                    18.5,
                    color::GOLD,
                ))
                .wrap(),
            );
        });
        ui.add_space(4.0);
        let potion_frac =
            (hud.potion_progress as f32 / hud.potion_target.max(1) as f32).clamp(0.0, 1.0);
        theme::colored_bar_with_id(
            ui,
            "review_hud_potion",
            potion_frac,
            color::GOLD,
            &format!("{}/{} kartu (+1 Ramuan)", hud.potion_progress, hud.potion_target),
        );
        ui.add_space(4.0);
        let potion_note = if hud.stored_potions >= hud.max_potions {
            "Simpanan penuh (5/5) — bisa dipakai saat pertarungan Boss untuk mengintip rumus!"
        } else {
            "Setiap 10 kartu jatuh tempo mengisi +1 Ramuan Memori (dipakai di pertarungan Boss)."
        };
        ui.add(egui::Label::new(theme::vt_text(potion_note, 17.5, color::MUTED)).wrap());

        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);

        // 3. Counter ringkas Misi Harian Ulasan (Daily Micro-Quest: X/5 kartu hari ini, +15 XP)
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (q_icon, q_color) = if hud.quest_claimed {
                (UiIcon::Check, color::GREEN)
            } else {
                (UiIcon::Quest, color::CYAN)
            };
            sprites::paint_ui_icon(ui, q_icon, 14.0, q_color);
            let status_suffix = if hud.quest_claimed {
                " · Diklaim!"
            } else {
                ""
            };
            ui.add(
                egui::Label::new(theme::vt_text(
                    &format!(
                        "Misi Harian: {}/{} kartu hari ini (+{} XP){status_suffix}",
                        hud.quest_progress, hud.quest_target, hud.quest_reward_xp
                    ),
                    18.0,
                    if hud.quest_claimed {
                        color::GREEN
                    } else {
                        color::CREAM
                    },
                ))
                .wrap(),
            );
        });
    });
}

pub fn show_review(app: &mut App, ui: &mut Ui) {
    let f = motion::frame_ctx(ui.ctx());
    let now = current_motion_time(ui.ctx(), f);
    let catalog_total = get_all_review_catalog_items().len();
    sprites::icon_pixel_label(ui, UiIcon::Refresh, "ULASAN HARIAN", 15.0, color::GREEN);
    ui.add(
        egui::Label::new(theme::vt_text(
            &format!(
                "{catalog_total} kartu Leitner (Lantai 1–6 & DLC L7) — nilai jujur: Lupa / Ragu / Ingat."
            ),
            19.0,
            color::MUTED,
        ))
        .wrap(),
    );
    ui.add_space(8.0);

    let today = app.cached_today_key().to_string();
    let hud = compute_review_hud_summary(&app.state, &today);
    render_review_hud(ui, &hud);
    ui.add_space(8.0);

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
                    "Total antrean: {total_cards}/{catalog_total} kartu · Jatuh tempo hari ini: {}",
                    due.total_due_count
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
                app.motion.reset_combo();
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
        app.review.flip_started_at = None;
        app.review.active_symbol_id = None;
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
            if app.review.session_xp_earned > 0 || app.review.session_potions_refilled > 0 {
                ui.add_space(4.0);
                let potion_part = if app.review.session_potions_refilled > 0 {
                    format!(" · +{} Ramuan Memori", app.review.session_potions_refilled)
                } else {
                    String::new()
                };
                ui.add(
                    egui::Label::new(theme::vt_text(
                        &format!(
                            "Hadiah sesi: +{} XP{potion_part}",
                            app.review.session_xp_earned
                        ),
                        18.5,
                        color::GOLD,
                    ))
                    .wrap(),
                );
            }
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
                    app.motion.reset_combo();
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
                app.motion.reset_combo();
                app.review.reset();
            }
        });
        return;
    }

    let Some(item_id) = app.review.current_item_id().map(str::to_owned) else {
        app.review.reset();
        return;
    };
    let Some(cat) = get_review_catalog_item_by_id(&item_id) else {
        app.review.reset();
        return;
    };
    let current_entry = app.state.review_queue.get(&item_id).cloned();
    let current_box = current_entry.as_ref().map(|e| e.box_.min(4)).unwrap_or(0);
    let display_box = current_box + 1;
    let interval_days = REVIEW_INTERVALS_DAYS
        .get(current_box as usize)
        .copied()
        .unwrap_or(REVIEW_INTERVALS_DAYS[0]);
    let total_in_session = app.review.session_ids.len();
    let scroll_id = ui.make_persistent_id("review_scroll_to_ratings_frames");
    let (source_label, source_color) = format_card_source_label(cat);

    // Hitung progres balik kartu 3D (`0.0..1.0`) selama jendela `0,24 s` (non-Minimal).
    let active_flip_p: Option<f32> = if f.quality.is_minimal() {
        app.review.flip_started_at = None;
        None
    } else if let Some(started) = app.review.flip_started_at {
        let elapsed = now - started;
        if (0.0..FLIP_DURATION_SECS).contains(&elapsed) {
            motion::request_active_frame(ui.ctx());
            Some((elapsed as f32 / FLIP_DURATION_SECS as f32).clamp(0.0, 1.0))
        } else {
            app.review.flip_started_at = None;
            None
        }
    } else {
        None
    };

    let mut jump_topic_id: Option<u32> = None;

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.set_min_width(ui.available_width());
        ui.add(
            egui::Label::new(theme::pixel_text(
                &format!(
                    "KARTU {}/{} · KOTAK {} ({}h)",
                    app.review.index + 1,
                    total_in_session,
                    display_box,
                    interval_days,
                ),
                10.0,
                color::GOLD,
            ))
            .wrap(),
        );
        ui.add_space(2.0);
        ui.add(egui::Label::new(theme::vt_text(&source_label, 18.0, source_color)).wrap());
        if app.motion.combo_count() >= 2 {
            ui.add_space(4.0);
            motion::paint_combo_pill(
                ui,
                app.motion.combo_count(),
                app.motion.combo_pop_scale(now),
                f,
            );
        }
        ui.add_space(8.0);

        if let Some(flip_p) = active_flip_p {
            paint_flipping_flashcard(ui, &cat.item.front, &cat.item.back, flip_p);
        } else {
            // Kotak pertanyaan gelap penuh 100% (tata letak normal & snapshot statis).
            egui::Frame::default()
                .fill(color::PANEL_DARK)
                .stroke(Stroke::new(1.5, color::BORDER_LIGHT))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.add(
                        egui::Label::new(theme::vt_text(&cat.item.front, 21.5, color::CREAM))
                            .wrap(),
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
                            egui::Label::new(theme::vt_text(&cat.item.back, 20.0, color::CREAM))
                                .wrap(),
                        );
                    });
            }
        }

        if app.review.revealed {
            // Dekoder Simbol interaktif tepat di bawah sisi jawaban (sebelum 3 tombol penilaian).
            let sym_texts = [cat.item.front.as_str(), cat.item.back.as_str()];
            if !detect_symbols_in_texts(sym_texts).is_empty() {
                ui.add_space(8.0);
                let sym_salt = format!("review_sym_{}", cat.item.id);
                let sym_out = symbol_decoder::show_symbol_chip_bar(
                    ui,
                    &sym_salt,
                    &sym_texts,
                    &mut app.review.active_symbol_id,
                    app.state.learning_mode,
                    true,
                );
                if sym_out.toggled_symbol {
                    app.play_sfx(SfxKind::Click);
                    ui.ctx().request_repaint();
                }
                if let Some(tid) = sym_out.clicked_topic_id {
                    jump_topic_id = Some(tid);
                }
            }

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
            for (idx, (icon, label, rating, bg, sfx)) in ratings.into_iter().enumerate() {
                let resp = ui
                    .push_id(("review_rate", idx), |ui| {
                        theme::pixel_icon_button_full_width(ui, icon, &label, bg, color::CREAM)
                    })
                    .inner;
                if resp.clicked() {
                    let xp_before = app.state.xp;
                    let potions_before = app.state.review_memory_potions;
                    app.play_sfx(sfx);
                    app.apply(Action::GradeReviewItem {
                        item_id: item_id.clone(),
                        rating,
                    });
                    let xp_gained = (app.state.xp - xp_before).max(0);
                    let potions_gained = app
                        .state
                        .review_memory_potions
                        .saturating_sub(potions_before);
                    match rating {
                        ReviewRating::Ingat => {
                            app.motion.trigger_burst(BurstKind::CorrectSpark, None);
                            app.motion.record_combo_hit(None);
                            let popup = if xp_gained > 0 {
                                format!("+{xp_gained} XP! INGAT")
                            } else {
                                "INGAT!".to_string()
                            };
                            app.motion.trigger_popup(popup, color::GREEN, None);
                        }
                        ReviewRating::Ragu => {
                            app.motion.trigger_burst(BurstKind::GoldCoins, None);
                            let popup = if xp_gained > 0 {
                                format!("+{xp_gained} XP")
                            } else {
                                "RAGU".to_string()
                            };
                            app.motion.trigger_popup(popup, color::GOLD, None);
                        }
                        ReviewRating::Lupa => {
                            app.motion.reset_combo();
                            app.motion
                                .trigger_shake(3.5, 0.20, Some(EdgeFlashKind::HitRed));
                        }
                    }
                    app.review.record_grade(rating);
                    app.review.record_grade_rewards(xp_gained, potions_gained);
                    if app.review.is_session_complete() && app.review.ingat_count > 0 {
                        app.motion.trigger_confetti_shower();
                    }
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
            let flip_clicked = ui
                .push_id("review_flip_btn", |ui| {
                    theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Eye,
                        "Lihat Jawaban",
                        color::DUNGEON,
                        color::CYAN,
                    )
                })
                .inner
                .clicked();
            if flip_clicked {
                app.play_sfx(SfxKind::Click);
                app.review.revealed = true;
                if !f.quality.is_minimal() {
                    app.review.flip_started_at = Some(now);
                    motion::request_active_frame(ui.ctx());
                }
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
            app.motion.reset_combo();
            ui.ctx().data_mut(|d| d.insert_temp(scroll_id, 0u8));
            app.review.reset();
        }
    });

    if let Some(tid) = jump_topic_id {
        app.open_scroll_for_topic_num(tid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dungeon_core::{
        lesson_engine::get_all_review_catalog_items,
        reducer::{ActionContext, Reducer},
        state::{GameState, ReviewDailyXp},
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

    #[test]
    fn gamified_review_hud_handles_multipliers_day_rollover_potion_refill_and_daily_quest() {
        let today = "2026-12-18";

        // 1. Default Alchemist tanpa relik -> 3 XP/kartu, cap 30, tanpa lencana bonus.
        let base_state = GameState::default();
        let base_hud = compute_review_hud_summary(&base_state, today);
        assert_eq!(base_hud.card_xp, 3);
        assert_eq!(base_hud.daily_cap, 30);
        assert!(!base_hud.has_bonus_rate);
        assert!(base_hud.bonus_badge_text.is_none());
        assert_eq!(base_hud.potion_target, 10);
        assert_eq!(base_hud.max_potions, 5);
        assert_eq!(base_hud.quest_progress, 0);
        assert_eq!(base_hud.quest_target, 5);
        assert_eq!(base_hud.quest_reward_xp, 15);

        // 2. Knight + relik bonus XP -> card_xp > 3, lencana bonus aktif, rollover mempertahankan potion_progress!
        let mut knight_state = GameState {
            avatar_id: "knight".to_string(),
            relics: vec!["relic-boss-3".to_string(), "relic-boss-7".to_string()],
            review_daily_xp: ReviewDailyXp {
                date: "2026-12-17".to_string(),
                xp: 45,
                cards_reviewed: 9,
                potion_progress: 7,
            },
            review_memory_potions: 2,
            ..GameState::default()
        };
        knight_state.daily_quests.date = "2026-12-17".to_string();
        knight_state.daily_quests.review_count = 5;
        knight_state.daily_quests.claimed_ids = vec![DailyQuestId::Review];

        let rollover_hud = compute_review_hud_summary(&knight_state, today);
        assert!(rollover_hud.card_xp > 3);
        assert!(rollover_hud.has_bonus_rate);
        assert!(rollover_hud
            .bonus_badge_text
            .as_deref()
            .is_some_and(|s| s.contains("Ksatria Data") && s.contains("+25%")));
        // Hari berganti -> today_xp, today_cards, & quest reset ke 0, tapi potion_progress (7) & simpanan (2) tetap!
        assert_eq!(rollover_hud.today_xp, 0);
        assert_eq!(rollover_hud.today_cards, 0);
        assert_eq!(rollover_hud.potion_progress, 7);
        assert_eq!(rollover_hud.stored_potions, 2);
        assert_eq!(rollover_hud.quest_progress, 0);
        assert!(!rollover_hud.quest_claimed);

        // 3. Simulasi 10 kartu jatuh tempo via reducer: cap XP harian terisi, +1 Ramuan Memori, +Misi Harian 5/5 (+15 XP).
        let ctx = ActionContext {
            today_key: today.to_string(),
            now_iso: "2026-12-18T10:00:00Z".to_string(),
        };
        let mut live_state = GameState {
            avatar_id: "knight".to_string(),
            ..GameState::default()
        };
        let items = get_all_review_catalog_items();
        for cat in items.iter().take(10) {
            live_state.review_queue.insert(
                cat.item.id.clone(),
                ReviewQueueEntry {
                    box_: 0,
                    due: today.to_string(),
                },
            );
        }
        let mut ui_state = ReviewUi::default();
        let ids: Vec<String> = items.iter().take(10).map(|c| c.item.id.clone()).collect();
        ui_state.start_session(ids.clone());
        for id in ids {
            let xp_before = live_state.xp;
            let potions_before = live_state.review_memory_potions;
            let (next, _) = Reducer::apply(
                live_state,
                Action::GradeReviewItem {
                    item_id: id,
                    rating: ReviewRating::Ingat,
                },
                &ctx,
            );
            let xp_gain = (next.xp - xp_before).max(0);
            let potion_gain = next.review_memory_potions.saturating_sub(potions_before);
            live_state = next;
            ui_state.record_grade(ReviewRating::Ingat);
            ui_state.record_grade_rewards(xp_gain, potion_gain);
        }
        let after_hud = compute_review_hud_summary(&live_state, today);
        assert_eq!(after_hud.card_xp, 5);
        assert_eq!(after_hud.daily_cap, 45);
        assert_eq!(after_hud.today_xp, 45);
        assert_eq!(after_hud.today_cards, 10);
        assert_eq!(after_hud.potion_progress, 0);
        assert_eq!(after_hud.stored_potions, 1);
        assert_eq!(after_hud.quest_progress, 5);
        assert!(after_hud.quest_claimed);
        assert_eq!(ui_state.session_xp_earned, 45 + DAILY_QUEST_REWARD_XP);
        assert_eq!(ui_state.session_potions_refilled, 1);
    }

    #[test]
    fn review_catalog_covers_all_206_cards_including_24_floor7_dlc_cards() {
        let all_cards = get_all_review_catalog_items();
        assert_eq!(all_cards.len(), 206);

        let dlc_cards: Vec<_> = all_cards
            .iter()
            .copied()
            .filter(|c| (29..=34).contains(&c.topic_id))
            .collect();
        assert_eq!(dlc_cards.len(), 24);

        // Semua 24 kartu DLC L7 dapat dijadwalkan, dilabeli DLC L7, dan dinilai tanpa error.
        let today = "2026-12-18";
        let mut queue = BTreeMap::new();
        for cat in &dlc_cards {
            let (label, accent) = format_card_source_label(cat);
            assert!(label.starts_with("DLC L7 · Topik #"));
            assert_eq!(accent, color::PURPLE_LIGHT);
            queue.insert(
                cat.item.id.clone(),
                ReviewQueueEntry {
                    box_: 0,
                    due: today.to_string(),
                },
            );
        }
        let due = get_due_review_items(&queue, today, MAX_REVIEW_SESSION_ITEMS);
        assert_eq!(due.total_due_count, 24);
        assert_eq!(due.session_items.len(), 10);
    }

    #[test]
    fn headless_review_flashcard_flip_combo_and_minimal_render_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_review_flip_motion_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = crate::app::Screen::Review;

        let today = app.cached_today_key().to_string();
        let first_card = get_all_review_catalog_items()[0];
        app.state.review_queue.insert(
            first_card.item.id.clone(),
            ReviewQueueEntry {
                box_: 0,
                due: today,
            },
        );
        app.review.start_session(vec![first_card.item.id.clone()]);
        app.review.revealed = true;
        app.review.flip_started_at = Some(1.0);
        app.motion.record_combo_hit(None);
        app.motion.record_combo_hit(None);
        app.motion.record_combo_hit(None);

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        // 1. Mid-flip frames (`p = 0.0, 0.25, 0.5, 0.75`) keep `flip_started_at` active with 0 overflow.
        for t in [1.00_f64, 1.06, 1.12, 1.18] {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 640.0))),
                time: Some(t),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            assert!(
                app.review.flip_started_at.is_some(),
                "flip should remain active at t={t}"
            );
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= 361.0,
                        "Review flip text overflow at t={t} (max_x={:.1}): '{}'",
                        r.max.x,
                        text.galley.text()
                    );
                }
            }
            out.textures_delta.clear();
        }

        // 2. After 0.24s (`t = 1.30`), flip settles cleanly (`flip_started_at == None`) at full width.
        let settle_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 780.0))),
            time: Some(1.30),
            ..Default::default()
        };
        let mut settle_out = ctx.run_ui(settle_input, |ui| app.show(ui));
        assert!(app.review.flip_started_at.is_none());
        settle_out.textures_delta.clear();

        // 3. In Minimal mode (`reduce_motion = true`), flip is skipped immediately.
        app.state.reduce_motion = true;
        app.review.flip_started_at = Some(2.0);
        let min_input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 640.0))),
            time: Some(2.05),
            ..Default::default()
        };
        let mut min_out = ctx.run_ui(min_input, |ui| app.show(ui));
        assert!(app.review.flip_started_at.is_none());
        min_out.textures_delta.clear();

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn review_flashcard_symbol_decoder_reveals_jumps_and_resets_at_360dp() {
        use dungeon_core::state::LearningMode;

        let dir = std::env::temp_dir().join(format!(
            "dungeon_review_symbol_decoder_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = crate::app::Screen::Review;

        // Pilih kartu ulasan nyata yang front/back-nya mendeteksi simbol dengan topik terkait.
        let (card, target_sym, target_tid) = get_all_review_catalog_items()
            .iter()
            .copied()
            .find_map(|cat| {
                let syms = detect_symbols_in_texts([cat.item.front.as_str(), cat.item.back.as_str()]);
                syms.into_iter().find_map(|sym| {
                    sym.related_topic_ids
                        .first()
                        .copied()
                        .map(|tid| (cat, sym, tid))
                })
            })
            .expect("review catalog must include a flashcard with detectable math/ML symbols");

        let today = app.cached_today_key().to_string();
        app.state.review_queue.insert(
            card.item.id.clone(),
            ReviewQueueEntry {
                box_: 0,
                due: today,
            },
        );
        app.review.start_session(vec![card.item.id.clone()]);
        assert!(app.review.active_symbol_id.is_none());

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        let collect_texts = |shapes: &[egui::epaint::ClippedShape], max_w: f32, tag: &str| {
            let mut out = Vec::new();
            for clipped in shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= max_w + 1.0,
                        "[{tag}] Review text overflow (max_x={:.1}): '{}'",
                        r.max.x,
                        text.galley.text()
                    );
                    out.push((text.galley.text().to_string(), r));
                }
            }
            out
        };

        // 1. Sebelum `revealed == true`, Dekoder Simbol tidak ditampilkan.
        app.state.learning_mode = LearningMode::Standard;
        let mut pre_out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 1400.0))),
                time: Some(1.0),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        pre_out.textures_delta.clear();
        let pre_texts = collect_texts(&pre_out.shapes, 360.0, "review_unrevealed");
        assert!(
            !pre_texts.iter().any(|(t, _)| t.contains("DEKODER SIMBOL")),
            "Symbol Decoder must stay hidden while flashcard answer is unrevealed"
        );

        // 2. Setelah `revealed == true`, Dekoder Simbol tampil di semua mode belajar tanpa overflow.
        app.review.revealed = true;
        app.review.active_symbol_id = Some(target_sym.id.clone());
        let expected_jump = format!("Pelajari T{target_tid}");

        for mode in LearningMode::ALL {
            app.state.learning_mode = mode;
            for (w, h) in [(360.0_f32, 780.0_f32), (360.0, 640.0), (360.0, 2200.0)] {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h))),
                        time: Some(1.5),
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                out.textures_delta.clear();
                let texts = collect_texts(&out.shapes, w, &format!("review_sym_{mode:?}_{w}x{h}"));
                if mode == LearningMode::Standard && h >= 2200.0 {
                    assert!(texts.iter().any(|(t, _)| t.contains("DEKODER SIMBOL")));
                    assert!(texts.iter().any(|(t, _)| t.contains("ARTI SEDERHANA")));
                }
            }
        }

        // 3. Klik tombol `Pelajari T{tid}` di kartu detail simbol Review -> buka scroll topik!
        app.state.learning_mode = LearningMode::Standard;
        let tall_size = Vec2::new(360.0, 2200.0);
        let mut settle = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, tall_size)),
                time: Some(1.9),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        settle.textures_delta.clear();
        let settle_texts = collect_texts(&settle.shapes, 360.0, "review_sym_settle_click");
        let jump_rect = settle_texts
            .iter()
            .find(|(t, _)| t == &expected_jump)
            .map(|(_, r)| *r)
            .expect("Review Symbol Decoder must show Pelajari T* button");
        let mut down = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, tall_size)),
                time: Some(2.0),
                events: vec![
                    egui::Event::PointerMoved(jump_rect.center()),
                    egui::Event::PointerButton {
                        pos: jump_rect.center(),
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        down.textures_delta.clear();
        let mut up = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, tall_size)),
                time: Some(2.05),
                events: vec![
                    egui::Event::PointerMoved(jump_rect.center()),
                    egui::Event::PointerButton {
                        pos: jump_rect.center(),
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers: egui::Modifiers::NONE,
                    },
                ],
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        up.textures_delta.clear();
        assert_eq!(
            app.dialog,
            Some(crate::app::Dialog::Scroll {
                topic_id: format!("topic-{target_tid}"),
            }),
            "clicking Pelajari T* on Review flashcard must open topic scroll"
        );

        // 4. `record_grade`, `start_session`, dan `reset` semuanya wajib mereset `active_symbol_id`.
        app.review.active_symbol_id = Some(target_sym.id.clone());
        app.review.record_grade(ReviewRating::Ingat);
        assert!(app.review.active_symbol_id.is_none());

        app.review.active_symbol_id = Some(target_sym.id.clone());
        app.review.start_session(vec![card.item.id.clone()]);
        assert!(app.review.active_symbol_id.is_none());

        app.review.active_symbol_id = Some(target_sym.id.clone());
        app.review.reset();
        assert!(app.review.active_symbol_id.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
