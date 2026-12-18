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
            pending_faint: false,
            scroll_to_feedback_frames: 0,
            scroll_to_top_frames: 2,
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
        self.pending_faint = false;
        self.retry_message = None;
        self.scroll_to_feedback_frames = 0;
        self.scroll_to_top_frames = 2;
    }

    /// Catat jawaban untuk soal aktif (`battle.index`).
    fn submit_answer(&mut self, app: &mut App, q: &PreparedBattleQuestion, opt_idx: usize) {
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

/// Kartu arena bertumpuk vertikal ramah layar 360 dp (avatar + hati → VS →
/// sprite monster + nama penuh membungkus + bilah HP merah).
fn show_battle_arena(
    app: &App,
    ui: &mut Ui,
    monster_type: &str,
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

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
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

        // Baris 2: Monster (Sprite + Nama penuh membungkus + Bilah HP merah)
        ui.horizontal_top(|ui| {
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(2.0, color::RED))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    sprites::show(
                        ui,
                        sprites::monster_sprite(monster_type),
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

/// Langkah 2: pertarungan — arena, soal, hati, HP monster.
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

    show_battle_arena(app, ui, &monster_type, &monster_name, theme_color, battle);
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

    let already_selected = battle.selected;
    for (i, opt) in q.shuffled_options.iter().enumerate() {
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
        let label = format!("{}. {}", (b'A' + i as u8) as char, opt.text);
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
}
