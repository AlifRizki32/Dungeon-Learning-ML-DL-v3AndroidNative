//! Modal pertarungan ruangan (`BattleModal.tsx` v2, 1053 baris).
//!
//! Alur v2 (berlaku seragam untuk SEMUA Lantai 1–5):
//! baca scroll → battle (5 soal topik berbobot + hingga 1 soal Gema Masa Lalu,
//! hati maks 3, HP monster 100, −18 per jawaban benar) → wajib lulus minimal
//! 4/5 soal topik → serang monster → hadiah (+10% Crit bonus, +5 XP Echo bonus).

use dungeon_core::{
    reducer::Action,
    spellbook::{
        build_battle_deck, evaluate_floor1_battle, get_monster_dialogue, get_topic_content,
        PreparedBattleQuestion,
    },
};
use egui::{Context, Ui};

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
        }
    }

    /// Jumlah soal topik (non-gema) dalam deck aktif (selalu minimal 1).
    fn topic_question_count(&self) -> i64 {
        (self.deck.iter().filter(|q| !q.is_echo).count() as i64).max(1)
    }

    /// Ulangi kuis (deck diacak ulang, hati pulih) — seragam untuk semua lantai.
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
        self.retry_message = None;
    }
}

/// Gambar dialog battle. Mengembalikan `true` bila dialog masih terbuka.
pub fn show_battle(app: &mut App, ctx: &Context, battle: &mut BattleUi) -> bool {
    let mut open = true;
    let topic_name = dungeon_data::roadmap::topic_by_id(&battle.topic_id)
        .map(|t| t.name.clone())
        .unwrap_or_else(|| battle.topic_id.clone());
    let mut close_after = false;
    let vp_rect = ctx.viewport_rect();
    let vp_max_w = (vp_rect.width() - 16.0).clamp(260.0, 420.0);
    let scroll_max_h = (vp_rect.height() * 0.74).clamp(220.0, 600.0);

    egui::Window::new(theme::pixel_text(&topic_name, 12.0, color::CREAM))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .max_width(vp_max_w)
        .open(&mut open)
        .show(ctx, |ui| {
            let max_w = app.dialog_max_width(ui).min(vp_max_w);
            ui.set_max_width(max_w);
            egui::ScrollArea::vertical()
                .id_salt((
                    "battle_dialog_scroll",
                    battle.topic_id.as_str(),
                    battle.step as u8,
                    battle.index,
                ))
                .auto_shrink([false, false])
                .max_height(scroll_max_h)
                .show(ui, |ui| match battle.step {
                    BattleStep::Scroll => show_scroll_step(app, ui, battle),
                    BattleStep::Battle => show_battle_step(app, ui, battle),
                    BattleStep::Reward => {
                        show_reward_step(app, ui, battle, &mut close_after);
                    }
                });
        });

    if close_after {
        open = false;
    }
    open
}

/// Langkah 1: baca scroll, centang "sudah dibaca", mulai pertarungan.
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
        11.0,
        color::GOLD,
    );
    ui.add_space(2.0);
    for formula in &tc.topic.spell.formulas {
        ui.label(theme::mono_text(&format!("• {formula}"), 14.0, color::CREAM));
    }
    ui.add_space(6.0);
    for para in tc.topic.scroll.paragraphs.iter().take(3) {
        ui.label(theme::vt_text(para, 20.0, color::CREAM));
        ui.add_space(3.0);
    }
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.label(theme::vt_text(
            &format!("Contoh: {}", tc.topic.scroll.worked_example),
            19.0,
            color::CYAN,
        ));
    });
    ui.add_space(4.0);
    theme::pixel_box(ui, PixelBox::Red, |ui| {
        ui.label(theme::vt_text(
            &format!("Kesalahan umum: {}", tc.topic.scroll.common_mistake),
            19.0,
            color::RED,
        ));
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
    }

    ui.add_space(6.0);
    if theme::pixel_icon_button_full_width(
        ui,
        UiIcon::Sword,
        "Mulai Pertarungan",
        color::GREEN_DARK,
        color::CREAM,
    )
    .clicked()
    {
        if battle.scroll_checked {
            app.play_sfx(SfxKind::Cast);
            battle.retry_message = None;
            battle.step = BattleStep::Battle;
        } else {
            app.play_sfx(SfxKind::Fizzle);
            battle.retry_message =
                Some("Ketuk konfirmasi dulu bahwa kamu sudah membaca scroll.".to_string());
        }
    }
    if let Some(msg) = &battle.retry_message {
        ui.add_space(4.0);
        sprites::icon_label(ui, UiIcon::Cross, msg, 19.0, color::RED);
    }
}

/// Langkah 2: pertarungan — soal, hati, HP monster.
fn show_battle_step(app: &mut App, ui: &mut Ui, battle: &mut BattleUi) {
    let topic = dungeon_data::roadmap::topic_by_id(&battle.topic_id);
    let floor = topic.and_then(|t| dungeon_data::roadmap::floor(t.floor_id));
    let monster_type = floor
        .map(|f| f.monster_type.clone())
        .unwrap_or_else(|| "slime".to_string());
    let monster_name = topic.map(|t| t.monster_name.clone()).unwrap_or_default();
    let theme_color = floor
        .map(|f| sprites::parse_hex(&f.theme_color))
        .unwrap_or(color::GREEN);

    // Kepala: monster + HP + hati pemain.
    ui.horizontal(|ui| {
        sprites::show(ui, sprites::monster_sprite(&monster_type), theme_color, 56.0);
        ui.vertical(|ui| {
            sprites::icon_pixel_label(ui, UiIcon::Sword, &monster_name, 11.0, color::CREAM);
            theme::xp_bar(
                ui,
                battle.monster_hp as f32 / 100.0,
                &format!("HP {}", battle.monster_hp),
            );
            ui.horizontal(|ui| {
                for i in 0..MAX_HEARTS {
                    sprites::show_heart(ui, i < battle.hearts, 20.0);
                }
                ui.label(theme::vt_text(
                    &format!("{}/{} Hati", battle.hearts, MAX_HEARTS),
                    19.0,
                    color::RED,
                ));
            });
        });
    });
    ui.add_space(4.0);
    ui.label(theme::vt_text(
        &get_monster_dialogue(&battle.topic_id, ""),
        19.0,
        color::MUTED,
    ));
    ui.add_space(6.0);

    if battle.fainted {
        theme::pixel_box(ui, PixelBox::Red, |ui| {
            sprites::icon_pixel_label(
                ui,
                UiIcon::Cross,
                "PINGSAN — HATI HABIS!",
                12.0,
                color::RED,
            );
            ui.add_space(4.0);
            ui.label(theme::vt_text(
                "Monster terlalu kuat kali ini. Pelajari lagi scroll-nya, lalu coba lagi.",
                20.0,
                color::CREAM,
            ));
            ui.add_space(6.0);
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
        });
        return;
    }

    if battle.quiz_completed {
        // Kuis selesai — evaluasi 4/5 seragam untuk SEMUA Lantai 1–5.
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
                    20.0,
                    if passed { color::GREEN } else { color::RED },
                );
                if passed {
                    ui.add_space(2.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Sparkle,
                        "Bonus Kritikal +10% XP siap diklaim saat menyerang!",
                        19.0,
                        color::GOLD,
                    );
                }
                if battle.echo_correct {
                    ui.add_space(2.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Sparkle,
                        "Gema Masa Lalu dijawab benar (+5 XP saat menang).",
                        19.0,
                        color::GOLD,
                    );
                }
                ui.add_space(8.0);
                if passed {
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
    ui.label(theme::pixel_text(
        &format!("SOAL {}/{} · {}", battle.index + 1, total, q.spell_name),
        10.0,
        color::GOLD,
    ));
    if q.is_echo {
        sprites::icon_label(
            ui,
            UiIcon::Sparkle,
            "Gema Masa Lalu (soal bonus +5 XP)",
            19.0,
            color::GOLD,
        );
    }
    ui.add_space(2.0);
    ui.label(theme::vt_text(&q.question, 21.0, color::CREAM));
    ui.add_space(6.0);

    let selected = battle.selected;
    for (i, opt) in q.shuffled_options.iter().enumerate() {
        let chosen = selected == Some(i);
        let bg = if selected.is_some() {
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
        let label = format!("{}. {}", (b'A' + i as u8) as char, opt.text);
        if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
            && selected.is_none()
        {
            battle.selected = Some(i);
            app.apply(Action::RecordQuestionAnswer {
                question_id: q.id.clone(),
                is_correct: opt.is_correct,
            });
            if opt.is_correct {
                if q.is_echo {
                    battle.echo_correct = true;
                } else {
                    battle.topic_correct += 1;
                }
                battle.monster_hp = (battle.monster_hp - 18).max(15);
                app.play_sfx(SfxKind::Attack);
            } else {
                battle.hearts = (battle.hearts - 1).max(0);
                app.play_sfx(SfxKind::PlayerHit);
                if battle.hearts == 0 {
                    battle.fainted = true;
                    app.play_sfx(SfxKind::Defeat);
                }
            }
        }
        ui.add_space(4.0);
    }

    if let Some(i) = selected {
        if let Some(opt) = q.shuffled_options.get(i) {
            ui.add_space(4.0);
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
                        if opt.is_correct { "Benar!" } else { "Salah." },
                        21.0,
                        if opt.is_correct {
                            color::GREEN
                        } else {
                            color::RED
                        },
                    );
                    ui.label(theme::vt_text(&q.explanation, 19.0, color::CREAM));
                },
            );
            ui.add_space(6.0);
            let last = battle.index + 1 >= total;
            let label = if last {
                "Selesai Kuis"
            } else {
                "Soal Berikutnya"
            };
            let icon = if last { UiIcon::Check } else { UiIcon::Play };
            if theme::pixel_icon_button_full_width(ui, icon, label, color::GREEN_DARK, color::CREAM)
                .clicked()
            {
                app.play_sfx(SfxKind::Click);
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
            }
        }
    }

    if let Some(msg) = &battle.retry_message {
        ui.add_space(4.0);
        sprites::icon_label(ui, UiIcon::Cross, msg, 19.0, color::RED);
    }
}

/// Langkah 3: hadiah kemenangan (dari `Effect::RoomDefeated`).
fn show_reward_step(app: &mut App, ui: &mut Ui, battle: &mut BattleUi, close: &mut bool) {
    let _ = battle;
    if let Some(reward) = app.room_reward.clone() {
        theme::pixel_box(ui, PixelBox::Gold, |ui| {
            ui.vertical_centered(|ui| {
                sprites::icon_pixel_label(
                    ui,
                    UiIcon::Trophy,
                    "MONSTER DIKALAHKAN!",
                    14.0,
                    color::GOLD,
                );
                ui.add_space(4.0);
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
                    sprites::icon_label(
                        ui,
                        UiIcon::Sparkle,
                        &format!("Bonus Kritikal +10%: +{} XP", reward.bonus_xp),
                        19.0,
                        color::GOLD,
                    );
                }
                if reward.echo_xp > 0 {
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
                    ui.add_space(2.0);
                    sprites::icon_label(
                        ui,
                        UiIcon::Book,
                        &format!("Mantra baru dibuka: {name}"),
                        20.0,
                        color::PURPLE,
                    );
                }
            });
        });
    } else {
        sprites::icon_label(ui, UiIcon::Check, "Ruangan selesai.", 21.0, color::GREEN);
    }
    ui.add_space(8.0);
    if theme::pixel_icon_button_full_width(
        ui,
        UiIcon::Check,
        "Lanjutkan",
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

fn find_spell_name(spell_id: &str) -> Option<String> {
    for floor_id in 1..=5u32 {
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
            let mut battle = BattleUi::open(&mut app, topic_id);
            assert_eq!(battle.topic_question_count(), 5);

            // Render Scroll, Battle, Quiz Completed (failed & passed), Fainted, Reward
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            battle.step = BattleStep::Battle;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            battle.quiz_completed = true;
            battle.topic_correct = 3;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();
            battle.topic_correct = 4;
            battle.echo_correct = true;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                let _ = show_battle(&mut app, ui.ctx(), &mut battle);
            });
            out.textures_delta.clear();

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
        }
    }
}
