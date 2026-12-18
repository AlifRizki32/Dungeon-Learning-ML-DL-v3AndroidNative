//! Modal pertarungan ruangan (`BattleModal.tsx` v2.1.0).
//!
//! Alur v2.1.0 (berlaku seragam untuk SEMUA Lantai 1–5 inti + Lantai 7 DLC):
//! baca scroll → battle (5 soal topik berbobot + hingga 1 soal Gema Masa Lalu,
//! hati maks 3, HP monster 100, −18 per jawaban benar, perk Ranger Radar
//! Petunjuk 1×/ruangan, relik Lensa Eliminasi 1×/ruangan) → wajib lulus minimal
//! 4/5 soal topik → serang monster → hadiah (+10% Crit bonus, +5 XP Echo bonus).

use dungeon_core::{
    reducer::Action,
    rng::Rng,
    spellbook::{
        build_battle_deck, evaluate_floor1_battle, get_active_relic_effects, get_avatar_perk,
        get_battle_hint_for_topic, get_monster_dialogue, get_topic_content, PreparedBattleQuestion,
        SPELLBOOK_FLOORS,
    },
};
use egui::{Color32, Context, Ui};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

pub const MAX_HEARTS: i64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BattleStep {
    Scroll,
    Battle,
    Reward,
}

pub struct BattleUi {
    pub topic_id: String,
    pub floor_id: u32,
    pub deck: Vec<PreparedBattleQuestion>,
    step: BattleStep,
    pub scroll_checked: bool,
    pub index: usize,
    pub selected: Option<usize>,
    pub hearts: i64,
    pub monster_hp: i64,
    pub topic_correct: i64,
    pub echo_correct: bool,
    pub quiz_completed: bool,
    pub fainted: bool,
    pub retry_message: Option<String>,
    /// Perk Ranger *Radar Petunjuk* (1× per pertarungan ruangan).
    pub hint_shield_used: bool,
    /// Teks petunjuk aktif yang disingkap Radar Petunjuk pada soal saat ini.
    pub active_hint: Option<String>,
    /// Relik *Lensa Eliminasi* (1× per pertarungan ruangan).
    pub lens_used: bool,
    /// Indeks opsi salah yang dieliminasi pada soal aktif (di-reset saat ganti soal).
    pub eliminated_option: Option<usize>,
    /// Hati habis di soal aktif — tahan layar Pingsan agar penjelasan jawaban
    /// terakhir tetap terbaca sebelum pengguna mengetuk "Lihat Hasil (Pingsan)".
    pending_faint: bool,
    /// Hitungan mundur frame untuk menggulir otomatis ke kotak umpan balik.
    scroll_to_feedback_frames: u8,
    /// Hitungan mundur frame untuk menggulir otomatis kembali ke atas saat ganti soal/langkah.
    scroll_to_top_frames: u8,
}

impl BattleUi {
    pub fn open(app: &mut App, topic_id: &str) -> Self {
        let deck = build_battle_deck(
            topic_id,
            &app.state.completed_rooms,
            &app.state.question_stats,
            &mut app.rng,
        );
        let floor_id = get_topic_content(topic_id)
            .map(|t| t.floor_id)
            .unwrap_or(1);
        Self {
            topic_id: topic_id.to_string(),
            floor_id,
            deck,
            step: BattleStep::Scroll,
            scroll_checked: false,
            index: 0,
            selected: None,
            hearts: MAX_HEARTS,
            monster_hp: 100,
            topic_correct: 0,
            echo_correct: false,
            quiz_completed: false,
            fainted: false,
            retry_message: None,
            hint_shield_used: false,
            active_hint: None,
            lens_used: false,
            eliminated_option: None,
            pending_faint: false,
            scroll_to_feedback_frames: 0,
            scroll_to_top_frames: 2,
        }
    }

    /// Jumlah soal topik (non-gema) dalam deck aktif (selalu minimal 1).
    fn topic_question_count(&self) -> i64 {
        (self.deck.iter().filter(|q| !q.is_echo).count() as i64).max(1)
    }

    /// Apakah perk Ranger *Radar Petunjuk* (1×) tersedia pada soal aktif.
    pub fn can_use_hint_shield(&self, app: &App) -> bool {
        !self.hint_shield_used
            && self.selected.is_none()
            && !self.fainted
            && !self.quiz_completed
            && !self.pending_faint
            && get_avatar_perk(&app.state.avatar_id).battle_hint_shields > 0
    }

    /// Aktifkan perk Ranger *Radar Petunjuk* (1× per ruangan): menyingkap rumus
    /// atau ringkasan topik aktif ke kotak petunjuk cyan.
    pub fn activate_hint_shield(&mut self, app: &mut App) -> bool {
        if !self.can_use_hint_shield(app) {
            return false;
        }
        let hint_text = get_battle_hint_for_topic(&self.topic_id)
            .unwrap_or_else(|| "Tinjau kembali konsep inti dan rumus utama topik ini.".to_string());
        self.hint_shield_used = true;
        self.active_hint = Some(hint_text);
        app.play_sfx(SfxKind::Cast);
        true
    }

    /// Daftar indeks opsi salah yang belum dieliminasi pada soal aktif.
    fn remaining_wrong_options(&self, q: &PreparedBattleQuestion) -> Vec<usize> {
        q.shuffled_options
            .iter()
            .enumerate()
            .filter(|(i, opt)| !opt.is_correct && self.eliminated_option != Some(*i))
            .map(|(i, _)| i)
            .collect()
    }

    /// Apakah relik *Lensa Eliminasi* (1×) tersedia pada soal aktif (wajib
    /// tersisa ≥ 2 opsi salah yang belum dieliminasi).
    pub fn can_use_elimination_lens(&self, app: &App, q: &PreparedBattleQuestion) -> bool {
        !self.lens_used
            && self.selected.is_none()
            && !self.fainted
            && !self.quiz_completed
            && !self.pending_faint
            && get_active_relic_effects(&app.state.relics).elimination_lens_uses > 0
            && self.remaining_wrong_options(q).len() >= 2
    }

    /// Aktifkan relik *Lensa Eliminasi* (1× per ruangan): membuang 1 opsi salah
    /// secara acak dari soal aktif.
    pub fn activate_elimination_lens(
        &mut self,
        app: &mut App,
        q: &PreparedBattleQuestion,
    ) -> Option<usize> {
        if !self.can_use_elimination_lens(app, q) {
            return None;
        }
        let wrong_indices = self.remaining_wrong_options(q);
        if wrong_indices.len() < 2 {
            return None;
        }
        let pick_pos = (app.rng.next_u64() as usize) % wrong_indices.len();
        let chosen = wrong_indices.get(pick_pos).copied()?;
        self.eliminated_option = Some(chosen);
        self.lens_used = true;
        app.play_sfx(SfxKind::Cast);
        Some(chosen)
    }

    /// Ulangi kuis (deck diacak ulang, hati & perk sesi pulih) — seragam untuk semua lantai.
    fn retry(&mut self, app: &mut App) {
        let topic_total = self.topic_question_count();
        if self.topic_correct > 0 {
            let eval = evaluate_floor1_battle(self.topic_correct, topic_total);
            app.apply(Action::RecordQuizAttempt {
                topic_id: self.topic_id.clone(),
                score_percent: eval.score_percent,
            });
        }
        self.deck = build_battle_deck(
            &self.topic_id,
            &app.state.completed_rooms,
            &app.state.question_stats,
            &mut app.rng,
        );
        self.index = 0;
        self.selected = None;
        self.topic_correct = 0;
        self.echo_correct = false;
        self.hearts = MAX_HEARTS;
        self.monster_hp = 100;
        self.quiz_completed = false;
        self.fainted = false;
        self.pending_faint = false;
        self.retry_message = None;
        self.hint_shield_used = false;
        self.active_hint = None;
        self.lens_used = false;
        self.eliminated_option = None;
        self.scroll_to_feedback_frames = 0;
        self.scroll_to_top_frames = 2;
    }

    /// Catat jawaban untuk soal aktif (`battle.index`).
    fn submit_answer(&mut self, app: &mut App, q: &PreparedBattleQuestion, opt_idx: usize) {
        if self.selected.is_some()
            || self.eliminated_option == Some(opt_idx)
            || self.pending_faint
            || self.fainted
        {
            return;
        }
        let Some(opt) = q.shuffled_options.get(opt_idx) else {
            return;
        };
        self.selected = Some(opt_idx);
        self.scroll_to_feedback_frames = 4;
        app.apply(Action::RecordQuestionAnswer {
            question_id: q.id.clone(),
            is_correct: opt.is_correct,
        });
        if opt.is_correct {
            if q.is_echo {
                self.echo_correct = true;
            } else {
                self.topic_correct += 1;
            }
            self.monster_hp = (self.monster_hp - 18).max(15);
            app.play_sfx(SfxKind::Attack);
        } else {
            self.hearts = (self.hearts - 1).max(0);
            app.play_sfx(SfxKind::PlayerHit);
            if self.hearts == 0 {
                // Tampilkan penjelasan kesalahan terakhir dulu; transisi ke layar
                // Pingsan terjadi saat pengguna mengetuk "Lihat Hasil (Pingsan)".
                self.pending_faint = true;
            }
        }
    }
}

/// Gambar dialog battle. Mengembalikan `true` bila dialog masih terbuka.
pub fn show_battle(app: &mut App, ctx: &Context, battle: &mut BattleUi) -> bool {
    let mut open = true;
    let topic_name = dungeon_data::roadmap::topic_by_id(&battle.topic_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| battle.topic_id.clone());
    let mut close_after = false;
    let safe_top = app.safe_top_dp();
    let safe_bottom = app.safe_bottom_dp();

    let mut modal_state = (app, battle, &mut close_after);
    theme::show_mobile_modal_with_footer_ctx(
        ctx,
        "modal_battle",
        &topic_name,
        safe_top,
        safe_bottom,
        &mut open,
        &mut modal_state,
        |ui, (app, battle, _)| {
            let top_anchor = ui
                .allocate_exact_size(egui::vec2(1.0, 0.0), egui::Sense::hover())
                .1;
            if battle.scroll_to_top_frames > 0 {
                top_anchor.scroll_to_me(Some(egui::Align::TOP));
                battle.scroll_to_top_frames -= 1;
            }
            match battle.step {
                BattleStep::Scroll => show_scroll_step(app, ui, battle),
                BattleStep::Battle => show_battle_step(app, ui, battle),
                BattleStep::Reward => show_reward_step(app, ui, battle),
            }
        },
        |ui, (app, battle, close_after)| {
            show_battle_footer(app, ui, battle, close_after);
        },
    );

    if close_after {
        open = false;
    }
    open
}

/// Bilah aksi lengket di bagian bawah modal battle (selalu terlihat & ≥ 48 dp).
fn show_battle_footer(app: &mut App, ui: &mut Ui, battle: &mut BattleUi, close: &mut bool) {
    match battle.step {
        BattleStep::Scroll => {
            let cta_bg = if battle.scroll_checked {
                color::GREEN_DARK
            } else {
                color::PANEL_LIGHT
            };
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Sword,
                "Mulai Pertarungan",
                cta_bg,
                color::CREAM,
            )
            .clicked()
            {
                if battle.scroll_checked {
                    app.play_sfx(SfxKind::Cast);
                    battle.retry_message = None;
                    battle.step = BattleStep::Battle;
                    battle.scroll_to_top_frames = 2;
                } else {
                    app.play_sfx(SfxKind::Fizzle);
                    battle.retry_message = Some(
                        "Ketuk konfirmasi dulu bahwa kamu sudah membaca scroll.".to_string(),
                    );
                    battle.scroll_to_feedback_frames = 2;
                }
            }
        }
        BattleStep::Battle => {
            if battle.fainted {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Refresh,
                    "Coba Lagi",
                    color::RED_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    battle.retry(app);
                }
            } else if battle.quiz_completed {
                let topic_total = battle.topic_question_count();
                let eval = evaluate_floor1_battle(battle.topic_correct, topic_total);
                if eval.passed_quiz {
                    if theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Sword,
                        "SERANG MONSTER!",
                        color::RED_DARK,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        battle.monster_hp = 0;
                        app.play_sfx(SfxKind::Attack);
                        app.play_sfx(SfxKind::Victory);
                        app.apply(Action::DefeatRoom {
                            topic_id: battle.topic_id.clone(),
                            correct_quiz_answers: battle.topic_correct,
                            quiz_score_percent: Some(eval.score_percent),
                            echo_correct: battle.echo_correct,
                        });
                        battle.step = BattleStep::Reward;
                        battle.scroll_to_top_frames = 2;
                    }
                } else if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Refresh,
                    "Ulangi Kuis",
                    color::GOLD_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    app.play_sfx(SfxKind::Click);
                    battle.retry(app);
                }
            } else if battle.selected.is_some() {
                let total = battle.deck.len();
                if battle.pending_faint || battle.hearts == 0 {
                    if theme::pixel_icon_button_full_width(
                        ui,
                        UiIcon::Cross,
                        "Lihat Hasil (Pingsan)",
                        color::RED_DARK,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        battle.pending_faint = false;
                        battle.fainted = true;
                        battle.scroll_to_top_frames = 2;
                        app.play_sfx(SfxKind::Defeat);
                    }
                } else {
                    let last = battle.index + 1 >= total;
                    let (icon, label) = if last {
                        (UiIcon::Check, "Selesai Kuis")
                    } else {
                        (UiIcon::Play, "Soal Berikutnya")
                    };
                    if theme::pixel_icon_button_full_width(
                        ui,
                        icon,
                        label,
                        color::GREEN_DARK,
                        color::CREAM,
                    )
                    .clicked()
                    {
                        app.play_sfx(SfxKind::Click);
                        battle.eliminated_option = None;
                        battle.active_hint = None;
                        if last {
                            battle.quiz_completed = true;
                            let topic_total = battle.topic_question_count();
                            let eval = evaluate_floor1_battle(battle.topic_correct, topic_total);
                            app.apply(Action::RecordQuizAttempt {
                                topic_id: battle.topic_id.clone(),
                                score_percent: eval.score_percent,
                            });
                        } else {
                            battle.index += 1;
                            battle.selected = None;
                        }
                        battle.scroll_to_top_frames = 2;
                    }
                }
            } else {
                let total = battle.deck.len().max(1);
                let num = (battle.index + 1).min(total);
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), theme::TOUCH_MIN),
                    egui::Sense::hover(),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)),
                );
                child.add(
                    egui::Label::new(theme::vt_text(
                        &format!("Soal {num}/{total} · Pilih salah satu jawaban di atas"),
                        18.0,
                        color::MUTED,
                    ))
                    .wrap(),
                );
            }
        }
        BattleStep::Reward => {
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Check,
                "Selesai & Tutup",
                color::GREEN_DARK,
                color::CREAM,
            )
            .clicked()
            {
                app.play_sfx(SfxKind::Click);
                app.room_reward = None;
                *close = true;
            }
        }
    }
}

/// Langkah 1: baca scroll, centang "sudah dibaca", lalu tekan "Mulai Pertarungan" di footer.
fn show_scroll_step(app: &mut App, ui: &mut Ui, battle: &mut BattleUi) {
    let Some(tc) = get_topic_content(&battle.topic_id) else {
        sprites::icon_label(
            ui,
            UiIcon::Cross,
            "Konten topik tidak ditemukan.",
            21.0,
            color::RED,
        );
        return;
    };
    sprites::icon_pixel_label(
        ui,
        UiIcon::Scroll,
        &format!("MANTRA: {}", tc.topic.spell.name),
        10.5,
        color::GOLD,
    );
    ui.add_space(4.0);
    if !tc.topic.spell.formulas.is_empty() {
        egui::Frame::default()
            .fill(color::ABYSS)
            .stroke(egui::Stroke::new(2.0, color::BORDER_LIGHT))
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                for formula in &tc.topic.spell.formulas {
                    ui.add(
                        egui::Label::new(theme::mono_text(
                            &format!("• {formula}"),
                            13.5,
                            color::CREAM,
                        ))
                        .wrap(),
                    );
                }
            });
        ui.add_space(6.0);
    }
    for para in tc.topic.scroll.paragraphs.iter().take(3) {
        ui.add(egui::Label::new(theme::vt_text(para, 19.5, color::CREAM)).wrap());
        ui.add_space(4.0);
    }
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!("Contoh: {}", tc.topic.scroll.worked_example),
                19.0,
                color::CYAN,
            ))
            .wrap(),
        );
    });
    ui.add_space(4.0);
    theme::pixel_box(ui, PixelBox::Red, |ui| {
        ui.add(
            egui::Label::new(theme::vt_text(
                &format!("Kesalahan umum: {}", tc.topic.scroll.common_mistake),
                19.0,
                color::CREAM,
            ))
            .wrap(),
        );
    });
    ui.add_space(8.0);

    // Tombol konfirmasi baca scroll ramah sentuh ≥ 48 dp.
    let (check_icon, check_bg, check_fg, check_label) = if battle.scroll_checked {
        (
            UiIcon::Check,
            color::GREEN_BOX_BG,
            color::GREEN,
            "Sudah saya baca — siap bertarung",
        )
    } else {
        (
            UiIcon::Book,
            color::DUNGEON,
            color::CREAM,
            "Saya sudah membaca scroll ini",
        )
    };
    if theme::pixel_icon_button_full_width(ui, check_icon, check_label, check_bg, check_fg)
        .clicked()
    {
        battle.scroll_checked = !battle.scroll_checked;
        if battle.scroll_checked {
            battle.retry_message = None;
        }
        app.play_sfx(SfxKind::Click);
        ui.ctx().request_repaint();
    }

    if let Some(msg) = &battle.retry_message {
        ui.add_space(4.0);
        let err_resp = ui
            .scope(|ui| {
                sprites::icon_label(ui, UiIcon::Cross, msg, 18.5, color::RED);
            })
            .response;
        if battle.scroll_to_feedback_frames > 0 {
            err_resp.scroll_to_me(Some(egui::Align::BOTTOM));
            battle.scroll_to_feedback_frames -= 1;
        }
    }
}

/// Lencana status kompak (terukur eksak agar selalu membungkus rapi di 320–360 dp).
fn paint_status_pill(
    ui: &mut Ui,
    icon: UiIcon,
    text: &str,
    bg: Color32,
    border: Color32,
    fg: Color32,
) {
    let clean = theme::sanitize_display_text(text);
    let font = egui::FontId::new(11.5, egui::FontFamily::Monospace);
    let galley = ui.painter().layout_no_wrap(clean.into_owned(), font, fg);
    let icon_sz = 12.0;
    let pad_x = 7.0;
    let pad_y = 4.0;
    let gap = 5.0;
    let desired_w = pad_x * 2.0 + icon_sz + gap + galley.size().x;
    let desired_h = (galley.size().y.max(icon_sz) + pad_y * 2.0).max(22.0);
    let max_w = ui.available_width().max(80.0);
    let pill_w = desired_w.min(max_w);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(pill_w, desired_h), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, 0.0, bg);
        p.rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.5, border),
            egui::StrokeKind::Inside,
        );
        let clipped = p.with_clip_rect(ui.clip_rect().intersect(rect.shrink(2.0)));
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(rect.left() + pad_x + icon_sz * 0.5, rect.center().y),
            egui::vec2(icon_sz, icon_sz),
        );
        sprites::draw_ui_icon(&clipped, icon_rect, icon, fg);
        let text_pos = egui::pos2(
            icon_rect.right() + gap,
            rect.center().y - galley.size().y * 0.5,
        );
        clipped.galley(text_pos, galley, fg);
    }
}

/// Kartu arena bertumpuk vertikal ramah layar 320–360 dp (avatar + hati + lencana
/// perk/relik → VS → sprite monster `monster_sprite_for_floor` + nama penuh
/// membungkus + bilah HP merah).
fn show_battle_arena(
    app: &App,
    ui: &mut Ui,
    monster_name: &str,
    theme_color: egui::Color32,
    battle: &BattleUi,
) {
    let player_name = if app.state.player_name.trim().is_empty() {
        "Petualang"
    } else {
        app.state.player_name.trim()
    };
    let display_monster = if monster_name.trim().is_empty() {
        "Monster Ruangan"
    } else {
        monster_name.trim()
    };
    let perk = get_avatar_perk(&app.state.avatar_id);
    let relic_effects = get_active_relic_effects(&app.state.relics);
    let arena_box = if battle.floor_id == 7 {
        PixelBox::Purple
    } else {
        PixelBox::Normal
    };

    theme::pixel_box(ui, arena_box, |ui| {
        // Baris 1: Pemain (Avatar + Nama + 3 Hati)
        ui.horizontal_top(|ui| {
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(2.0, color::GREEN))
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    sprites::show_avatar(ui, &app.state.avatar_id, 32.0);
                });
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(theme::pixel_text(player_name, 9.5, color::GREEN)).wrap(),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for i in 0..MAX_HEARTS {
                        sprites::show_heart(ui, i < battle.hearts, 16.0);
                    }
                    ui.label(theme::vt_text(
                        &format!("{}/{} Hati", battle.hearts, MAX_HEARTS),
                        18.0,
                        color::RED,
                    ));
                });
            });
        });

        // Lencana perk avatar & relik aktif (membungkus rapi tanpa overflow di 320–360 dp)
        let has_pills = battle.floor_id == 7
            || perk.battle_hint_shields > 0
            || relic_effects.elimination_lens_uses > 0;
        if has_pills {
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                if battle.floor_id == 7 {
                    paint_status_pill(
                        ui,
                        UiIcon::Dlc,
                        "L7 DLC",
                        color::PURPLE_BOX_BG,
                        color::PURPLE_LIGHT,
                        color::PURPLE_LIGHT,
                    );
                }
                if perk.battle_hint_shields > 0 {
                    let (label, bg, border, fg) = if battle.hint_shield_used {
                        (
                            "Radar 0/1",
                            color::ABYSS,
                            color::PANEL_LIGHT,
                            color::MUTED,
                        )
                    } else {
                        ("Radar 1/1", color::CYAN_BOX_BG, color::CYAN, color::CYAN)
                    };
                    paint_status_pill(ui, UiIcon::Shield, label, bg, border, fg);
                }
                if relic_effects.elimination_lens_uses > 0 {
                    let (label, bg, border, fg) = if battle.lens_used {
                        (
                            "Lensa 0/1",
                            color::ABYSS,
                            color::PANEL_LIGHT,
                            color::MUTED,
                        )
                    } else {
                        ("Lensa 1/1", color::GOLD_BOX_BG, color::GOLD, color::GOLD)
                    };
                    paint_status_pill(ui, UiIcon::Lens, label, bg, border, fg);
                }
            });
        }

        // Pemisah VS ringkas (satu alokasi agar tidak pernah meluber)
        ui.add_space(3.0);
        let (sep_rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
        let p = ui.painter();
        let mid_y = sep_rect.center().y;
        let half_gap = 18.0;
        if sep_rect.width() > half_gap * 2.0 + 16.0 {
            p.line_segment(
                [
                    egui::pos2(sep_rect.left(), mid_y),
                    egui::pos2(sep_rect.center().x - half_gap, mid_y),
                ],
                egui::Stroke::new(1.5, color::PANEL_LIGHT),
            );
            p.line_segment(
                [
                    egui::pos2(sep_rect.center().x + half_gap, mid_y),
                    egui::pos2(sep_rect.right(), mid_y),
                ],
                egui::Stroke::new(1.5, color::PANEL_LIGHT),
            );
        }
        p.text(
            sep_rect.center(),
            egui::Align2::CENTER_CENTER,
            "VS",
            egui::FontId::new(9.5, egui::FontFamily::Name(theme::FONT_PIXEL.into())),
            color::GOLD,
        );
        ui.add_space(3.0);

        // Baris 2: Monster (Sprite per lantai incl. ILLUSIONIST L7 + Nama penuh + Bilah HP merah)
        let monster_border = if battle.floor_id == 7 {
            color::PURPLE_LIGHT
        } else {
            color::RED
        };
        ui.horizontal_top(|ui| {
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(2.0, monster_border))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    sprites::show(
                        ui,
                        sprites::monster_sprite_for_floor(battle.floor_id),
                        theme_color,
                        44.0,
                    );
                });
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(theme::pixel_text(display_monster, 11.0, color::GOLD)).wrap(),
                );
                ui.add_space(4.0);
                theme::colored_bar(
                    ui,
                    battle.monster_hp as f32 / 100.0,
                    color::RED,
                    &format!("HP {}/100", battle.monster_hp),
                );
            });
        });
    });
}

/// Langkah 2: pertarungan — arena, perk/relik aktif, soal, hati, HP monster.
fn show_battle_step(app: &mut App, ui: &mut Ui, battle: &mut BattleUi) {
    let topic = dungeon_data::roadmap::topic_by_id(&battle.topic_id);
    let floor = topic
        .and_then(|t| dungeon_data::roadmap::floor(t.floor_id))
        .or_else(|| dungeon_data::roadmap::floor(battle.floor_id));
    let monster_name = topic.map(|t| t.monster_name.clone()).unwrap_or_default();
    let theme_color = if battle.floor_id == 7 {
        color::PURPLE_LIGHT
    } else {
        floor
            .map(|f| sprites::parse_hex(&f.theme_color))
            .unwrap_or(color::GREEN)
    };

    show_battle_arena(app, ui, &monster_name, theme_color, battle);
    ui.add_space(4.0);
    ui.add(
        egui::Label::new(theme::vt_text(
            &get_monster_dialogue(&battle.topic_id, ""),
            18.5,
            color::MUTED,
        ))
        .wrap(),
    );
    ui.add_space(6.0);

    if battle.fainted {
        theme::pixel_box(ui, PixelBox::Red, |ui| {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Cross,
                "PINGSAN — HATI HABIS!",
                11.5,
                color::RED,
            );
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Monster terlalu kuat kali ini. Pelajari lagi scroll-nya, lalu ketuk \"Coba Lagi\" di bawah.",
                    19.5,
                    color::CREAM,
                ))
                .wrap(),
            );
        });
        return;
    }

    if battle.quiz_completed {
        // Kuis selesai — evaluasi 4/5 seragam untuk SEMUA Lantai 1–5 + Lantai 7 DLC.
        let topic_total = battle.topic_question_count();
        let eval = evaluate_floor1_battle(battle.topic_correct, topic_total);
        let passed = eval.passed_quiz;
        theme::pixel_box(
            ui,
            if passed {
                PixelBox::Green
            } else {
                PixelBox::Red
            },
            |ui| {
                sprites::icon_label(
                    ui,
                    if passed { UiIcon::Check } else { UiIcon::Cross },
                    &format!(
                        "UJIAN MANTRA {}! (Skor topik: {}/{} — {}%, minimal 4/{})",
                        if passed { "LULUS" } else { "BELUM LULUS" },
                        battle.topic_correct,
                        topic_total,
                        eval.score_percent,
                        topic_total
                    ),
                    19.5,
                    if passed { color::GREEN } else { color::RED },
                );
                if passed {
                    ui.add_space(2.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Sparkle,
                        "Bonus Kritikal +10% XP siap diklaim saat menyerang!",
                        18.5,
                        color::GOLD,
                    );
                }
                if battle.echo_correct {
                    ui.add_space(2.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Sparkle,
                        "Gema Masa Lalu dijawab benar (+5 XP saat menang).",
                        18.5,
                        color::GOLD,
                    );
                }
            },
        );
        return;
    }

    // Soal aktif.
    let Some(q) = battle.deck.get(battle.index).cloned() else {
        battle.quiz_completed = true;
        return;
    };
    let total = battle.deck.len();
    ui.add(
        egui::Label::new(theme::pixel_text(
            &format!("SOAL {}/{} · {}", battle.index + 1, total, q.spell_name),
            10.0,
            color::GOLD,
        ))
        .wrap(),
    );
    if q.is_echo {
        sprites::icon_label(
            ui,
            UiIcon::Sparkle,
            "Gema Masa Lalu (soal bonus +5 XP)",
            18.5,
            color::GOLD,
        );
    }
    ui.add_space(3.0);
    ui.add(egui::Label::new(theme::vt_text(&q.question, 20.5, color::CREAM)).wrap());
    ui.add_space(6.0);

    // Tombol perk Ranger (Radar Petunjuk 1×) & Relik (Lensa Eliminasi 1×) ≥ 48 dp.
    if battle.can_use_hint_shield(app) {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Shield,
            "Radar Petunjuk (1×)",
            color::CYAN_BOX_BG,
            color::CYAN,
        )
        .clicked()
        {
            battle.activate_hint_shield(app);
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    }
    if battle.can_use_elimination_lens(app, &q) {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Lens,
            "Lensa Eliminasi (1×)",
            color::GOLD_BOX_BG,
            color::GOLD,
        )
        .clicked()
        {
            battle.activate_elimination_lens(app, &q);
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    }

    // Kotak inset cyan hasil perk Ranger *Radar Petunjuk*.
    if let Some(hint_text) = battle.active_hint.as_deref() {
        theme::pixel_box(ui, PixelBox::Cyan, |ui| {
            sprites::icon_pixel_label(ui, UiIcon::Shield, "RADAR PETUNJUK", 9.5, color::CYAN);
            ui.add_space(3.0);
            ui.add(egui::Label::new(theme::vt_text(hint_text, 19.0, color::CREAM)).wrap());
        });
        ui.add_space(6.0);
    }

    let already_selected = battle.selected;
    let eliminated = battle.eliminated_option;
    for (i, opt) in q.shuffled_options.iter().enumerate() {
        let letter = (b'A' + (i.min(25) as u8)) as char;
        if eliminated == Some(i) {
            let full_w = ui.available_width().max(160.0);
            egui::Frame::new()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(2.0, color::PANEL_LIGHT))
                .inner_margin(egui::Margin::symmetric(12, 10))
                .show(ui, |ui| {
                    ui.set_min_width((full_w - 24.0).max(112.0));
                    ui.set_min_height((theme::TOUCH_MIN - 20.0).max(24.0));
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        sprites::paint_ui_icon(ui, UiIcon::Lens, 16.0, color::MUTED);
                        ui.add(
                            egui::Label::new(
                                theme::vt_text(
                                    &format!("{letter}. {} [Dieliminasi]", opt.text),
                                    19.5,
                                    color::MUTED,
                                )
                                .strikethrough(),
                            )
                            .wrap(),
                        );
                    });
                });
            ui.add_space(4.0);
            continue;
        }

        let chosen = already_selected == Some(i);
        let bg = if already_selected.is_some() {
            if chosen {
                if opt.is_correct {
                    color::GREEN_DARK
                } else {
                    color::RED_DARK
                }
            } else if opt.is_correct {
                color::GREEN_BOX_BG
            } else {
                color::DUNGEON
            }
        } else {
            color::DUNGEON
        };
        let label = format!("{letter}. {}", opt.text);
        if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
            && already_selected.is_none()
        {
            battle.submit_answer(app, &q, i);
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    }

    if let Some(i) = battle.selected {
        if let Some(opt) = q.shuffled_options.get(i) {
            ui.add_space(4.0);
            let fb_title = if opt.is_correct {
                "Benar!"
            } else if battle.pending_faint || battle.hearts == 0 {
                "Salah — hati habis! Pelajari penjelasannya:"
            } else {
                "Salah."
            };
            theme::pixel_box(
                ui,
                if opt.is_correct {
                    PixelBox::Green
                } else {
                    PixelBox::Red
                },
                |ui| {
                    sprites::icon_label(
                        ui,
                        if opt.is_correct {
                            UiIcon::Check
                        } else {
                            UiIcon::Cross
                        },
                        fb_title,
                        20.0,
                        if opt.is_correct {
                            color::GREEN
                        } else {
                            color::RED
                        },
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(&q.explanation, 19.0, color::CREAM))
                            .wrap(),
                    );
                },
            );
            let bottom_anchor = ui
                .allocate_exact_size(egui::vec2(1.0, 14.0), egui::Sense::hover())
                .1;
            if battle.scroll_to_feedback_frames > 0 {
                bottom_anchor.scroll_to_me(Some(egui::Align::BOTTOM));
                battle.scroll_to_feedback_frames -= 1;
                if battle.scroll_to_feedback_frames > 0 {
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    if let Some(msg) = &battle.retry_message {
        ui.add_space(4.0);
        sprites::icon_label(ui, UiIcon::Cross, msg, 18.5, color::RED);
    }
}

/// Langkah 3: hadiah kemenangan (dari `Effect::RoomDefeated`).
fn show_reward_step(app: &mut App, ui: &mut Ui, battle: &mut BattleUi) {
    let _ = battle;
    if let Some(reward) = app.room_reward.clone() {
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Trophy,
                "MONSTER DIKALAHKAN!",
                13.0,
                color::GOLD,
            );
            ui.add_space(6.0);
            ui.label(theme::vt_text(
                &format!("+{} XP", reward.total_xp),
                26.0,
                color::GREEN,
            ));
            ui.label(theme::vt_text(
                &format!("(Basis: +{} XP)", reward.base_xp),
                19.0,
                color::CREAM,
            ));
            if reward.bonus_xp > 0 {
                ui.add_space(2.0);
                sprites::icon_label(
                    ui,
                    UiIcon::Sparkle,
                    &format!("Bonus Kritikal +10%: +{} XP", reward.bonus_xp),
                    19.0,
                    color::GOLD,
                );
            }
            if reward.echo_xp > 0 {
                ui.add_space(2.0);
                sprites::icon_label(
                    ui,
                    UiIcon::Sparkle,
                    &format!("Bonus Gema Masa Lalu: +{} XP", reward.echo_xp),
                    19.0,
                    color::GOLD,
                );
            }
            if let Some(spell_id) = &reward.unlocked_spell_id {
                let name = find_spell_name(spell_id).unwrap_or_else(|| spell_id.clone());
                ui.add_space(4.0);
                sprites::icon_label(
                    ui,
                    UiIcon::Book,
                    &format!("Mantra baru dibuka: {name}"),
                    19.5,
                    color::PURPLE,
                );
            }
        });
    } else {
        sprites::icon_label(ui, UiIcon::Check, "Ruangan selesai.", 21.0, color::GREEN);
    }
}

fn find_spell_name(spell_id: &str) -> Option<String> {
    for floor_id in SPELLBOOK_FLOORS {
        if let Some(fc) = dungeon_data::content::floor_content(floor_id) {
            for topic in &fc.topics {
                if topic.spell.id == spell_id {
                    return Some(topic.spell.name.clone());
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_wrong_answer_defers_faint_so_explanation_stays_visible() {
        let mut app = App::new();
        let mut battle = BattleUi::open(&mut app, "topic-1");
        battle.step = BattleStep::Battle;
        battle.hearts = 1;
        let q = battle.deck[0].clone();
        let wrong_idx = q
            .shuffled_options
            .iter()
            .position(|o| !o.is_correct)
            .expect("question has a wrong option");

        battle.submit_answer(&mut app, &q, wrong_idx);
        assert_eq!(battle.hearts, 0);
        assert!(battle.pending_faint, "must enter pending_faint before faint screen");
        assert!(
            !battle.fainted,
            "must stay on quiz view so 3rd-wrong explanation is visible"
        );
        assert_eq!(battle.selected, Some(wrong_idx));
    }

    fn assert_battle_no_overflow(
        shapes: &[egui::epaint::ClippedShape],
        screen_w: f32,
        label: &str,
    ) -> Vec<String> {
        fn walk(
            shape: &egui::Shape,
            screen_w: f32,
            texts: &mut Vec<String>,
            errs: &mut Vec<String>,
        ) {
            match shape {
                egui::Shape::Vec(v) => {
                    for s in v {
                        walk(s, screen_w, texts, errs);
                    }
                }
                egui::Shape::Text(ts) => {
                    let r = ts.visual_bounding_rect();
                    texts.push(ts.galley.text().to_string());
                    if r.width() > 0.5 && (r.left() < -1.0 || r.right() > screen_w + 1.0) {
                        errs.push(format!(
                            "{:?} rect=[{:.1}..{:.1}]",
                            ts.galley.text(),
                            r.left(),
                            r.right()
                        ));
                    }
                }
                _ => {}
            }
        }
        let mut texts = Vec::new();
        let mut errs = Vec::new();
        for cs in shapes {
            walk(&cs.shape, screen_w, &mut texts, &mut errs);
        }
        assert!(
            errs.is_empty(),
            "{label} had horizontal overflow at {screen_w}dp:\n{}",
            errs.join("\n")
        );
        texts
    }

    #[test]
    fn floors_2_to_5_receive_crit_and_echo_bonuses_and_render_at_360dp() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 640.0),
            )),
            ..Default::default()
        };

        for topic_id in ["topic-1", "topic-7", "topic-12", "topic-18", "topic-21"] {
            let mut app = App::new();
            app.set_safe_insets(32.0, 24.0);
            let mut battle = BattleUi::open(&mut app, topic_id);
            assert_eq!(battle.topic_question_count(), 5);
            let expected_monster = dungeon_data::roadmap::topic_by_id(topic_id)
                .map(|t| t.monster_name.clone())
                .unwrap_or_default();

            // Render Scroll, Battle, Pending Faint, Fainted, Quiz Completed (failed & passed), Reward
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            assert_battle_no_overflow(&out.shapes, 360.0, &format!("{topic_id} scroll"));

            battle.step = BattleStep::Battle;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            let texts = assert_battle_no_overflow(&out.shapes, 360.0, &format!("{topic_id} quiz"));
            assert!(
                texts.iter().any(|t| t.contains(&expected_monster)),
                "{topic_id} battle view must render full monster name {expected_monster:?}"
            );

            battle.hearts = 0;
            battle.selected = Some(0);
            battle.pending_faint = true;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            let texts =
                assert_battle_no_overflow(&out.shapes, 360.0, &format!("{topic_id} pending_faint"));
            assert!(
                texts.iter().any(|t| t.contains("Lihat Hasil (Pingsan)")),
                "sticky footer must offer 'Lihat Hasil (Pingsan)' when hearts hit 0"
            );

            battle.pending_faint = false;
            battle.fainted = true;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            assert_battle_no_overflow(&out.shapes, 360.0, &format!("{topic_id} fainted"));

            battle.fainted = false;
            battle.hearts = MAX_HEARTS;
            battle.quiz_completed = true;
            battle.topic_correct = 3;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            assert_battle_no_overflow(&out.shapes, 360.0, &format!("{topic_id} failed"));

            battle.topic_correct = 4;
            battle.echo_correct = true;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            assert_battle_no_overflow(&out.shapes, 360.0, &format!("{topic_id} passed"));

            // Verifikasi DefeatRoom untuk semua lantai menyertakan Crit +10% & Echo +5 XP.
            let eval = evaluate_floor1_battle(battle.topic_correct, battle.topic_question_count());
            assert!(eval.passed_quiz);
            app.apply(Action::DefeatRoom {
                topic_id: battle.topic_id.clone(),
                correct_quiz_answers: battle.topic_correct,
                quiz_score_percent: Some(eval.score_percent),
                echo_correct: battle.echo_correct,
            });
            let reward = app.room_reward.clone().expect("room reward emitted");
            assert!(reward.bonus_xp > 0, "{topic_id} must award +10% crit bonus");
            assert_eq!(reward.echo_xp, 5, "{topic_id} must award +5 echo bonus");

            battle.step = BattleStep::Reward;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            assert_battle_no_overflow(&out.shapes, 360.0, &format!("{topic_id} reward"));
        }
    }

    #[test]
    fn ranger_hint_shield_and_elimination_lens_work_and_render_cleanly_at_320dp() {
        let ctx = Context::default();
        theme::install_theme(&ctx);

        // 1. Non-ranger tanpa relik tidak bisa memakai Radar Petunjuk atau Lensa Eliminasi.
        let mut base_app = App::new();
        base_app.state.avatar_id = "alchemist".to_string();
        base_app.state.relics.clear();
        let mut base_battle = BattleUi::open(&mut base_app, "topic-1");
        base_battle.step = BattleStep::Battle;
        let q0 = base_battle.deck[0].clone();
        assert!(!base_battle.can_use_hint_shield(&base_app));
        assert!(!base_battle.activate_hint_shield(&mut base_app));
        assert!(!base_battle.can_use_elimination_lens(&base_app, &q0));
        assert_eq!(base_battle.activate_elimination_lens(&mut base_app, &q0), None);

        // 2. Ranger + Relik Lensa Eliminasi (`relic-boss-2`) di Floor 7 (`topic-29`).
        let mut app = App::new();
        app.set_safe_insets(32.0, 24.0);
        app.state.avatar_id = "ranger".to_string();
        app.state.relics = vec!["relic-boss-2".to_string()];
        let mut battle = BattleUi::open(&mut app, "topic-29");
        assert_eq!(battle.floor_id, 7);
        battle.step = BattleStep::Battle;
        let q = battle.deck[0].clone();

        assert!(battle.can_use_hint_shield(&app));
        assert!(battle.can_use_elimination_lens(&app, &q));

        // Render sebelum dipakai pada 320 dp & 360 dp — tombol perk & lensa muncul.
        for width in [320.0_f32, 360.0_f32] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 900.0),
                )),
                ..Default::default()
            };
            let mut texts = Vec::new();
            for _ in 0..2 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    let _ = show_battle(&mut app, ui.ctx(), &mut battle);
                });
                out.textures_delta.clear();
                texts = assert_battle_no_overflow(
                    &out.shapes,
                    width,
                    &format!("ranger+lens pre-use {width}dp"),
                );
            }
            assert!(
                texts.iter().any(|t| t.contains("Radar Petunjuk (1×)")),
                "Ranger must see Radar Petunjuk (1×) button; got {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t.contains("Lensa Eliminasi (1×)")),
                "Relic lens holder must see Lensa Eliminasi (1×) button; got {texts:?}"
            );
        }

        // Aktifkan Radar Petunjuk (1×) → mengungkapkan petunjuk topik & hanya bisa 1×.
        let expected_hint =
            get_battle_hint_for_topic("topic-29").expect("topic-29 has battle hint");
        assert!(battle.activate_hint_shield(&mut app));
        assert!(battle.hint_shield_used);
        assert_eq!(battle.active_hint.as_deref(), Some(expected_hint.as_str()));
        assert!(
            !battle.activate_hint_shield(&mut app),
            "hint shield is once per room battle"
        );

        // Aktifkan Lensa Eliminasi (1×) → eliminasi 1 opsi salah (bukan yang benar).
        let eliminated = battle
            .activate_elimination_lens(&mut app, &q)
            .expect("must eliminate 1 wrong option");
        assert!(battle.lens_used);
        assert_eq!(battle.eliminated_option, Some(eliminated));
        assert!(
            !q.shuffled_options[eliminated].is_correct,
            "elimination lens must never eliminate the correct answer"
        );
        // Menjawab opsi yang dieliminasi harus ditolak.
        battle.submit_answer(&mut app, &q, eliminated);
        assert_eq!(battle.selected, None);
        assert_eq!(
            battle.activate_elimination_lens(&mut app, &q),
            None,
            "elimination lens is once per room battle"
        );

        // Render setelah Radar & Lensa dipakai pada 320 dp & 360 dp — kotak cyan & coretan aman.
        for width in [320.0_f32, 360.0_f32] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 1500.0),
                )),
                ..Default::default()
            };
            let mut texts = Vec::new();
            for _ in 0..2 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    let _ = show_battle(&mut app, ui.ctx(), &mut battle);
                });
                out.textures_delta.clear();
                texts = assert_battle_no_overflow(
                    &out.shapes,
                    width,
                    &format!("ranger+lens active {width}dp"),
                );
            }
            assert!(
                texts.iter().any(|t| t.contains("RADAR PETUNJUK")),
                "active hint box must render RADAR PETUNJUK header; got {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t.contains("[Dieliminasi]")),
                "eliminated option must render [Dieliminasi] tag; got {texts:?}"
            );
        }

        // Retry harus mereset kedua perk sesi.
        battle.retry(&mut app);
        assert!(!battle.hint_shield_used);
        assert!(battle.active_hint.is_none());
        assert!(!battle.lens_used);
        assert!(battle.eliminated_option.is_none());
    }

    #[test]
    fn floor7_dlc_topics_support_illusionist_sprite_spells_and_render_cleanly() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(320.0, 640.0),
            )),
            ..Default::default()
        };

        assert_eq!(
            sprites::monster_sprite_for_floor(7).rows,
            sprites::ILLUSIONIST.rows
        );

        for topic_num in 29..=34u32 {
            let topic_id = format!("topic-{topic_num}");
            let spell_id = format!("s{topic_num}");
            assert!(
                find_spell_name(&spell_id).is_some(),
                "Floor 7 spell {spell_id} must resolve via SPELLBOOK_FLOORS"
            );

            let mut app = App::new();
            app.set_safe_insets(28.0, 20.0);
            let mut battle = BattleUi::open(&mut app, &topic_id);
            assert_eq!(battle.floor_id, 7);
            assert_eq!(battle.topic_question_count(), 5);

            battle.step = BattleStep::Battle;
            let mut texts = Vec::new();
            for _ in 0..2 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    let _ = show_battle(&mut app, ui.ctx(), &mut battle);
                });
                out.textures_delta.clear();
                texts =
                    assert_battle_no_overflow(&out.shapes, 320.0, &format!("{topic_id} quiz"));
            }
            assert!(
                texts.iter().any(|t| t.contains("L7 DLC")),
                "{topic_id} arena must show L7 DLC pill; got {texts:?}"
            );

            let eval = evaluate_floor1_battle(4, battle.topic_question_count());
            assert!(eval.passed_quiz);
            app.apply(Action::DefeatRoom {
                topic_id: topic_id.clone(),
                correct_quiz_answers: 4,
                quiz_score_percent: Some(eval.score_percent),
                echo_correct: true,
            });
            let reward = app.room_reward.clone().expect("Floor 7 room reward emitted");
            assert!(reward.bonus_xp > 0);
            assert_eq!(reward.echo_xp, 5);
            assert_eq!(reward.unlocked_spell_id.as_deref(), Some(spell_id.as_str()));

            battle.step = BattleStep::Reward;
            for _ in 0..2 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    let _ = show_battle(&mut app, ui.ctx(), &mut battle);
                });
                out.textures_delta.clear();
                assert_battle_no_overflow(&out.shapes, 320.0, &format!("{topic_id} reward"));
            }
        }
    }
}
