//! Modal pertarungan boss (`BossModal.tsx` v2, 1687 baris).
//!
//! Multi-fase (satu fase = pilih mantra yang tepat → jawab varian soal A/B),
//! hati maks 3, ramuan 2 (Lantai 3 & 5: 3 — dari core), pingsan lalu pulih
//! (fase terakhir yang sudah lolos ikut hilang — `recover_boss_after_faint`).
//! Pada jawaban salah, varian soal TIDAK langsung diganti sebelum pemain
//! mengetuk tombol "Soal Berikutnya / Coba Lagi" agar penjelasan tetap tampil
//! dan tidak pernah terjadi soft-lock.

use dungeon_core::{
    reducer::Action,
    spellbook::{
        get_all_spells, get_effective_boss_spell_id, get_spells_by_floor, spell_visual,
        EnrichedSpell,
    },
    state::create_default_boss_progress_for_floor,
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

pub struct BossUi {
    pub floor_id: u32,
    pub hearts: i64,
    pub selected: Option<usize>,
    pub fainted: bool,
    pub defeated: bool,
    /// Apakah pemain sudah memilih mantra yang cocok untuk fase & varian aktif.
    spell_cast_ok: bool,
    /// Pesan kesalahan ketika mantra yang dipilih meleset (fizzle).
    spell_error: Option<String>,
    /// Nomor fase yang baru saja dijawab benar, menunggu tombol "Lanjut Fase".
    cleared_phase_pending: Option<u32>,
    /// Notifikasi singkat setelah menggunakan ramuan.
    potion_notice: Option<String>,
    /// Hati habis — tahan transisi ke layar Pingsan agar penjelasan / pesan
    /// terakhir tetap terbaca sebelum pengguna mengetuk "Lihat Hasil (Pingsan)".
    pending_faint: bool,
    /// Hitungan mundur frame untuk menggulir otomatis ke kotak umpan balik.
    scroll_to_feedback_frames: u8,
    /// Hitungan mundur frame untuk menggulir otomatis kembali ke atas saat ganti fase.
    scroll_to_top_frames: u8,
}

impl BossUi {
    pub fn open(app: &mut App, floor_id: u32) -> Self {
        app.play_sfx(SfxKind::BossAppear);
        Self {
            floor_id,
            hearts: 3,
            selected: None,
            fainted: false,
            defeated: false,
            spell_cast_ok: false,
            spell_error: None,
            cleared_phase_pending: None,
            potion_notice: None,
            pending_faint: false,
            scroll_to_feedback_frames: 0,
            scroll_to_top_frames: 2,
        }
    }

    /// Catat percobaan mantra pada Langkah 1/2.
    fn cast_spell(&mut self, app: &mut App, spell: &EnrichedSpell, effective_spell_id: &str) {
        if self.pending_faint || self.fainted {
            return;
        }
        self.potion_notice = None;
        if spell.id == effective_spell_id {
            self.spell_cast_ok = true;
            self.spell_error = None;
            self.scroll_to_top_frames = 2;
            app.play_sfx(SfxKind::SpellCast);
        } else {
            self.hearts = (self.hearts - 1).max(0);
            app.play_sfx(SfxKind::Fizzle);
            app.play_sfx(SfxKind::PlayerHit);
            self.scroll_to_feedback_frames = 4;
            if self.hearts == 0 {
                self.spell_error = Some(format!(
                    "Mantra \"{}\" meleset (fizzle)! Hati habis — ketuk \"Lihat Hasil (Pingsan)\" di bawah.",
                    spell.name
                ));
                self.pending_faint = true;
            } else {
                self.spell_error = Some(format!(
                    "Mantra \"{}\" meleset (fizzle)! -1 hati. Coba mantra lain.",
                    spell.name
                ));
            }
        }
    }

    /// Catat jawaban soal varian fase pada Langkah 2/2.
    fn submit_phase_answer(
        &mut self,
        app: &mut App,
        phase_num: u32,
        chosen_idx: usize,
        correct_idx: usize,
    ) {
        if self.selected.is_some() || self.pending_faint || self.fainted {
            return;
        }
        self.selected = Some(chosen_idx);
        self.potion_notice = None;
        self.scroll_to_feedback_frames = 4;
        if chosen_idx == correct_idx {
            self.cleared_phase_pending = Some(phase_num);
            app.play_sfx(SfxKind::BossSegmentBreak);
        } else {
            // PERBAIKAN SOFT-LOCK: JANGAN panggil AdvanceBossPhaseVariant di sini!
            // Varian tetap dipertahankan sampai pengguna mengetuk tombol
            // "Soal Berikutnya / Coba Lagi" atau "Pulih & Coba Lagi".
            self.hearts = (self.hearts - 1).max(0);
            app.play_sfx(SfxKind::PlayerHit);
            if self.hearts == 0 {
                // Tampilkan penjelasan kesalahan terakhir dulu sebelum layar Pingsan.
                self.pending_faint = true;
            }
        }
    }
}

/// Gambar dialog boss. Mengembalikan `true` bila dialog masih terbuka.
pub fn show_boss(app: &mut App, ctx: &Context, boss: &mut BossUi) -> bool {
    let mut open = true;
    let floor = dungeon_data::roadmap::floor(boss.floor_id);
    let boss_name = floor
        .map(|f| f.boss.name.clone())
        .unwrap_or_else(|| "Boss".to_string());
    let mut close_after = false;
    let safe_top = app.safe_top_dp();
    let safe_bottom = app.safe_bottom_dp();

    let mut modal_state = (app, boss, &mut close_after);
    theme::show_mobile_modal_with_footer_ctx(
        ctx,
        "modal_boss",
        &boss_name,
        safe_top,
        safe_bottom,
        &mut open,
        &mut modal_state,
        |ui, (app, boss, _)| {
            let top_anchor = ui
                .allocate_exact_size(egui::vec2(1.0, 0.0), egui::Sense::hover())
                .1;
            if boss.scroll_to_top_frames > 0 {
                top_anchor.scroll_to_me(Some(egui::Align::TOP));
                boss.scroll_to_top_frames -= 1;
            }
            if boss.defeated {
                show_boss_reward(app, ui, boss);
            } else {
                show_boss_fight(app, ui, boss);
            }
        },
        |ui, (app, boss, close_after)| {
            show_boss_footer(app, ui, boss, close_after);
        },
    );
    let (app, boss, _) = modal_state;

    if close_after {
        open = false;
    }
    // Bila pemain menutup dialog saat penjelasan fase benar masih tampil,
    // tetap catat fase yang sudah lulus agar progres tidak hilang.
    if !open {
        if let Some(phase_num) = boss.cleared_phase_pending.take() {
            app.apply(Action::CompleteBossPhase {
                floor_id: boss.floor_id,
                phase: phase_num,
            });
        }
    }
    open
}

/// Bilah aksi lengket di bagian bawah modal boss (selalu terlihat & ≥ 48 dp).
fn show_boss_footer(app: &mut App, ui: &mut Ui, boss: &mut BossUi, close: &mut bool) {
    if boss.defeated {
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
            app.boss_reward = None;
            *close = true;
        }
        return;
    }

    let floor_id = boss.floor_id;
    let Some(content) = dungeon_data::content::floor_content(floor_id) else {
        return;
    };
    let progress = app
        .state
        .boss_progress
        .get(&floor_id)
        .cloned()
        .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
    let active_phase = content
        .boss
        .phases
        .iter()
        .find(|p| !progress.cleared_phases.contains(&p.phase));

    if boss.fainted {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Muscle,
            "Pulih & Coba Lagi",
            color::RED_DARK,
            color::CREAM,
        )
        .clicked()
        {
            // Bila pingsan akibat jawaban soal salah, geser varian fase aktif saat pulih.
            if boss.selected.is_some() {
                if let Some(p) = active_phase {
                    app.apply(Action::AdvanceBossPhaseVariant {
                        floor_id,
                        phase: p.phase,
                    });
                }
            }
            app.apply(Action::FaintBossFight { floor_id });
            boss.hearts = 3;
            boss.fainted = false;
            boss.pending_faint = false;
            boss.selected = None;
            boss.spell_cast_ok = false;
            boss.spell_error = None;
            boss.cleared_phase_pending = None;
            boss.potion_notice = None;
            boss.scroll_to_top_frames = 2;
            app.play_sfx(SfxKind::Click);
        }
        return;
    }

    let Some(phase) = active_phase else {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Sword,
            "Kalahkan Boss!",
            color::RED_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.apply(Action::DefeatBoss { floor_id });
            app.play_sfx(SfxKind::Victory);
            boss.defeated = true;
            boss.scroll_to_top_frames = 2;
        }
        return;
    };

    if boss.pending_faint || boss.hearts == 0 {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Cross,
            "Lihat Hasil (Pingsan)",
            color::RED_DARK,
            color::CREAM,
        )
        .clicked()
        {
            boss.pending_faint = false;
            boss.fainted = true;
            boss.scroll_to_top_frames = 2;
            app.play_sfx(SfxKind::Defeat);
        }
        return;
    }

    let variant_idx = progress
        .last_variant_by_phase
        .get(&phase.phase)
        .copied()
        .unwrap_or(0) as usize;
    let variant = phase
        .variants
        .get(variant_idx)
        .or_else(|| phase.variants.first());

    let can_use_potion = progress.potions > 0 && boss.hearts < 3;

    if boss.spell_cast_ok {
        if let (Some(sel), Some(var)) = (boss.selected, variant) {
            let correct = sel == var.correct_index;
            if correct {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Play,
                    "Lanjut ke Fase Berikutnya",
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    let completed_phase = boss.cleared_phase_pending.take().unwrap_or(phase.phase);
                    app.apply(Action::CompleteBossPhase {
                        floor_id,
                        phase: completed_phase,
                    });
                    boss.selected = None;
                    boss.spell_cast_ok = false;
                    boss.spell_error = None;
                    boss.potion_notice = None;
                    boss.scroll_to_top_frames = 2;
                    app.play_sfx(SfxKind::Click);
                }
            } else {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Refresh,
                    "Soal Berikutnya / Coba Lagi",
                    color::GOLD_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    // Baru ganti varian dan reset pilihan saat pemain menekan tombol ini.
                    app.apply(Action::AdvanceBossPhaseVariant {
                        floor_id,
                        phase: phase.phase,
                    });
                    boss.selected = None;
                    boss.spell_cast_ok = false;
                    boss.spell_error = None;
                    boss.potion_notice = None;
                    boss.scroll_to_top_frames = 2;
                    app.play_sfx(SfxKind::Click);
                }
            }
            return;
        }
    }

    if can_use_potion {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Flask,
            &format!("Gunakan Ramuan (sisa {})", progress.potions),
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.apply(Action::UseBossPotion { floor_id });
            boss.hearts = (boss.hearts + 1).min(3);
            boss.potion_notice = Some("Ramuan memulihkan +1 hati!".to_string());
            app.play_sfx(SfxKind::Cast);
        }
    } else {
        let hint = if boss.spell_cast_ok {
            "Langkah 2/2 · Pilih jawaban A–D di atas"
        } else {
            "Langkah 1/2 · Pilih mantra yang tepat di atas"
        };
        let (rect, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), theme::TOUCH_MIN),
            egui::Sense::hover(),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::centered_and_justified(egui::Direction::TopDown)),
        );
        child.add(egui::Label::new(theme::vt_text(hint, 18.0, color::MUTED)).wrap());
    }
}

/// Bilah perisai boss multi-segmen (setiap fase = 1 segmen tajam seperti v2).
fn paint_segmented_boss_bar(ui: &mut Ui, cleared: usize, total_phases: usize) {
    let segs = total_phases.max(1);
    let remaining = segs.saturating_sub(cleared);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color::ABYSS);
    painter.rect_stroke(
        rect,
        0.0,
        egui::Stroke::new(2.0, color::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink(3.0);
    let gap = 2.0;
    let total_gaps = gap * segs.saturating_sub(1) as f32;
    let seg_w = ((inner.width() - total_gaps) / segs as f32).max(4.0);

    for idx in 0..segs {
        let left = inner.left() + idx as f32 * (seg_w + gap);
        let seg_rect = egui::Rect::from_min_size(
            egui::pos2(left, inner.top()),
            egui::vec2(seg_w, inner.height()),
        );
        let intact = idx < remaining;
        if intact {
            painter.rect_filled(seg_rect, 0.0, color::RED);
            let highlight = egui::Rect::from_min_size(
                seg_rect.min,
                egui::vec2(seg_rect.width(), (seg_rect.height() * 0.25).min(4.0)),
            );
            painter.rect_filled(highlight, 0.0, egui::Color32::from_rgb(0xff, 0x70, 0x7a));
        } else {
            painter.rect_filled(seg_rect, 0.0, color::DUNGEON);
        }
    }

    let label = format!("{cleared}/{total_phases} FASE");
    let font = egui::FontId::new(10.0, egui::FontFamily::Name(theme::FONT_PIXEL.into()));
    painter.text(
        rect.center() + egui::vec2(1.0, 1.0),
        egui::Align2::CENTER_CENTER,
        &label,
        font.clone(),
        color::ABYSS,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &label,
        font,
        color::CREAM,
    );
}

/// Kartu arena boss bertumpuk vertikal (zero overflow di 320–360 dp, termasuk
/// nama boss panjang seperti "Golem Hutan Keputusan").
fn show_boss_arena(
    app: &App,
    ui: &mut Ui,
    floor: &dungeon_data::roadmap::FloorItem,
    boss: &BossUi,
    cleared: usize,
    total_phases: usize,
    potions: u32,
) {
    let player_name = if app.state.player_name.trim().is_empty() {
        "Petualang"
    } else {
        app.state.player_name.trim()
    };

    theme::pixel_box(ui, PixelBox::Red, |ui| {
        // Baris 1: Pemain (Avatar + Nama + Hati + Ramuan)
        ui.horizontal_top(|ui| {
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(2.0, color::GREEN))
                .inner_margin(egui::Margin::same(3))
                .show(ui, |ui| {
                    sprites::show_avatar(ui, &app.state.avatar_id, 30.0);
                });
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(theme::pixel_text(player_name, 9.5, color::GREEN)).wrap(),
                );
                ui.add_space(2.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for i in 0..3i64 {
                        sprites::show_heart(ui, i < boss.hearts, 16.0);
                    }
                    ui.label(theme::vt_text(
                        &format!("{}/3", boss.hearts),
                        18.0,
                        color::RED,
                    ));
                    ui.label(theme::vt_text("·", 18.0, color::MUTED));
                    sprites::paint_ui_icon(ui, UiIcon::Flask, 14.0, color::CYAN);
                    ui.label(theme::vt_text(
                        &format!("Ramuan: {potions}"),
                        18.0,
                        if potions > 0 { color::CYAN } else { color::MUTED },
                    ));
                });
            });
        });

        // Pemisah "VS BOS" digambar dalam satu alokasi agar tidak pernah meluber
        ui.add_space(4.0);
        let (sep_rect, _) =
            ui.allocate_exact_size(egui::vec2(ui.available_width(), 16.0), egui::Sense::hover());
        let p = ui.painter();
        let mid_y = sep_rect.center().y;
        let half_gap = 34.0;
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
            "VS BOS",
            egui::FontId::new(9.5, egui::FontFamily::Name(theme::FONT_PIXEL.into())),
            color::RED,
        );
        ui.add_space(4.0);

        // Baris 2: Sprite Boss + Nama Penuh Membungkus + Gelar
        ui.horizontal_top(|ui| {
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(2.0, color::GOLD))
                .inner_margin(egui::Margin::same(4))
                .show(ui, |ui| {
                    sprites::show(
                        ui,
                        sprites::monster_sprite(&floor.boss.sprite_type),
                        color::RED,
                        48.0,
                    );
                });
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(theme::pixel_text(&floor.boss.name, 11.0, color::GOLD)).wrap(),
                );
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(theme::vt_text(&floor.boss.title, 18.0, color::CREAM)).wrap(),
                );
            });
        });

        ui.add_space(6.0);
        paint_segmented_boss_bar(ui, cleared, total_phases);
    });
}

fn show_boss_fight(app: &mut App, ui: &mut Ui, boss: &mut BossUi) {
    let floor_id = boss.floor_id;
    let Some(floor) = dungeon_data::roadmap::floor(floor_id) else {
        sprites::icon_label(ui, UiIcon::Cross, "Lantai tidak dikenal.", 21.0, color::RED);
        return;
    };
    let Some(content) = dungeon_data::content::floor_content(floor_id) else {
        sprites::icon_label(
            ui,
            UiIcon::Cross,
            "Konten boss tidak ditemukan.",
            21.0,
            color::RED,
        );
        return;
    };
    let progress = app
        .state
        .boss_progress
        .get(&floor_id)
        .cloned()
        .unwrap_or_else(|| create_default_boss_progress_for_floor(floor_id));
    let total_phases = content.boss.phases.len();
    let cleared = progress.cleared_phases.len();

    show_boss_arena(app, ui, floor, boss, cleared, total_phases, progress.potions);
    ui.add_space(6.0);

    if let Some(note) = &boss.potion_notice {
        sprites::icon_label(ui, UiIcon::Flask, note, 18.5, color::GREEN);
        ui.add_space(4.0);
    }

    // Fase aktif = fase pertama yang belum lolos.
    let active_phase = content
        .boss
        .phases
        .iter()
        .find(|p| !progress.cleared_phases.contains(&p.phase));

    if boss.fainted {
        theme::pixel_box(ui, PixelBox::Red, |ui| {
            sprites::icon_pixel_label(ui, UiIcon::Cross, "PINGSAN!", 12.0, color::RED);
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Kamu pingsan di hadapan boss. Fase terakhir yang sudah lolos ikut hilang (aturan v2). Ketuk \"Pulih & Coba Lagi\" di bawah.",
                    19.5,
                    color::CREAM,
                ))
                .wrap(),
            );
        });
        return;
    }

    let Some(phase) = active_phase else {
        // Semua fase lolos → kalahkan boss lewat tombol sticky footer.
        theme::pixel_box(ui, PixelBox::Green, |ui| {
            sprites::icon_label(
                ui,
                UiIcon::Trophy,
                "Semua segmen perisai boss telah pecah! Ketuk \"Kalahkan Boss!\" di bawah untuk klaim hadiah.",
                19.5,
                color::GREEN,
            );
        });
        return;
    };

    let variant_idx = progress
        .last_variant_by_phase
        .get(&phase.phase)
        .copied()
        .unwrap_or(0) as usize;
    let variant = phase
        .variants
        .get(variant_idx)
        .or_else(|| phase.variants.first());
    let Some(variant) = variant else {
        sprites::icon_label(
            ui,
            UiIcon::Cross,
            "Varian fase tidak ditemukan.",
            21.0,
            color::RED,
        );
        return;
    };

    let phase_title = phase
        .title
        .clone()
        .unwrap_or_else(|| format!("Fase {}", phase.phase));
    let variant_tag = if variant_idx == 0 { "A" } else { "B" };
    ui.add(
        egui::Label::new(theme::pixel_text(
            &format!(
                "FASE {} (VARIAN {}) — {}",
                phase.phase,
                variant_tag,
                phase_title.to_uppercase()
            ),
            10.0,
            color::GOLD,
        ))
        .wrap(),
    );
    ui.add_space(4.0);

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.add(egui::Label::new(theme::vt_text(&variant.scenario, 19.5, color::CREAM)).wrap());
    });
    ui.add_space(6.0);

    let effective_spell_id = get_effective_boss_spell_id(phase, Some(variant));

    if !boss.spell_cast_ok {
        // Sub-langkah 1: pilih mantra yang sesuai untuk skenario fase ini.
        sprites::icon_label(
            ui,
            UiIcon::Book,
            "Langkah 1/2 — Pilih mantra yang tepat untuk skenario ini:",
            19.0,
            color::CYAN,
        );
        ui.add_space(4.0);

        let candidates = candidate_spells_for_boss_phase(floor_id, &effective_spell_id);
        for spell in &candidates {
            let label = match spell_visual(&spell.id) {
                Some(vis) => format!("{}  [{}]", spell.name, vis.rune_symbol),
                None => spell.name.clone(),
            };
            if theme::pixel_icon_button_full_width(
                ui,
                UiIcon::Sparkle,
                &label,
                color::DUNGEON,
                color::CREAM,
            )
            .clicked()
                && !boss.pending_faint
            {
                boss.cast_spell(app, spell, &effective_spell_id);
                ui.ctx().request_repaint();
            }
            ui.add_space(4.0);
        }

        if let Some(err) = &boss.spell_error {
            theme::pixel_box(ui, PixelBox::Red, |ui| {
                sprites::icon_label(ui, UiIcon::Cross, err, 18.5, color::RED);
            });
            let bottom_anchor = ui
                .allocate_exact_size(egui::vec2(1.0, 14.0), egui::Sense::hover())
                .1;
            if boss.scroll_to_feedback_frames > 0 {
                bottom_anchor.scroll_to_me(Some(egui::Align::BOTTOM));
                boss.scroll_to_feedback_frames -= 1;
                if boss.scroll_to_feedback_frames > 0 {
                    ui.ctx().request_repaint();
                }
            }
        }
    } else {
        // Sub-langkah 2: mantra aktif → jawab soal varian saat ini.
        if let Some(spell) = find_spell(&effective_spell_id) {
            theme::pixel_box(ui, PixelBox::Gold, |ui| {
                sprites::icon_label(
                    ui,
                    UiIcon::Sparkle,
                    &format!("Mantra Aktif: {}", spell.name),
                    19.0,
                    color::GOLD,
                );
                if let Some(f) = spell.formulas.first() {
                    ui.add(egui::Label::new(theme::mono_text(f, 13.0, color::CYAN)).wrap());
                }
            });
            ui.add_space(4.0);
        }
        sprites::icon_label(
            ui,
            UiIcon::Sword,
            "Langkah 2/2 — Pilih jawaban yang benar:",
            19.0,
            color::CYAN,
        );
        ui.add_space(4.0);

        let already_selected = boss.selected;
        for (i, opt) in variant.options.iter().enumerate() {
            let chosen = already_selected == Some(i);
            let bg = if already_selected.is_some() {
                if chosen {
                    if i == variant.correct_index {
                        color::GREEN_DARK
                    } else {
                        color::RED_DARK
                    }
                } else if i == variant.correct_index {
                    color::GREEN_BOX_BG
                } else {
                    color::DUNGEON
                }
            } else {
                color::DUNGEON
            };
            let label = format!("{}. {}", (b'A' + i as u8) as char, opt);
            if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
                && already_selected.is_none()
                && !boss.pending_faint
            {
                boss.submit_phase_answer(app, phase.phase, i, variant.correct_index);
                ui.ctx().request_repaint();
            }
            ui.add_space(4.0);
        }

        if let Some(i) = boss.selected {
            let correct = i == variant.correct_index;
            let fb_title = if correct {
                "Benar! Segmen perisai boss pecah!"
            } else if boss.pending_faint || boss.hearts == 0 {
                "Salah — hati habis! Pelajari penjelasannya sebelum melihat hasil:"
            } else {
                "Salah — varian soal akan berganti saat mencoba lagi."
            };
            ui.add_space(4.0);
            theme::pixel_box(
                ui,
                if correct {
                    PixelBox::Green
                } else {
                    PixelBox::Red
                },
                |ui| {
                    sprites::icon_label(
                        ui,
                        if correct {
                            UiIcon::Check
                        } else {
                            UiIcon::Cross
                        },
                        fb_title,
                        19.5,
                        if correct { color::GREEN } else { color::RED },
                    );
                    ui.add_space(2.0);
                    ui.add(
                        egui::Label::new(theme::vt_text(
                            &variant.explanation,
                            18.5,
                            color::CREAM,
                        ))
                        .wrap(),
                    );
                },
            );
            if !correct && progress.potions > 0 && boss.hearts < 3 && !boss.pending_faint {
                ui.add_space(6.0);
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Flask,
                    &format!("Gunakan Ramuan (sisa {})", progress.potions),
                    color::GREEN_DARK,
                    color::CREAM,
                )
                .clicked()
                {
                    app.apply(Action::UseBossPotion { floor_id });
                    boss.hearts = (boss.hearts + 1).min(3);
                    boss.potion_notice = Some("Ramuan memulihkan +1 hati!".to_string());
                    app.play_sfx(SfxKind::Cast);
                    ui.ctx().request_repaint();
                }
            }
            let bottom_anchor = ui
                .allocate_exact_size(egui::vec2(1.0, 14.0), egui::Sense::hover())
                .1;
            if boss.scroll_to_feedback_frames > 0 {
                bottom_anchor.scroll_to_me(Some(egui::Align::BOTTOM));
                boss.scroll_to_feedback_frames -= 1;
                if boss.scroll_to_feedback_frames > 0 {
                    ui.ctx().request_repaint();
                }
            }
        }
    }

    if progress.potions == 0 {
        ui.add_space(4.0);
        ui.label(theme::vt_text("Ramuan habis.", 17.5, color::MUTED));
    }
}

/// Layar hadiah boss (+300 XP, lencana, relik).
fn show_boss_reward(app: &mut App, ui: &mut Ui, boss: &mut BossUi) {
    let floor = dungeon_data::roadmap::floor(boss.floor_id);
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        sprites::icon_pixel_label(ui, UiIcon::Crown, "BOSS DIKALAHKAN!", 13.0, color::GOLD);
        ui.add_space(6.0);
        if let Some(xp) = app.boss_reward {
            ui.label(theme::vt_text(&format!("+{xp} XP"), 26.0, color::GREEN));
        }
        if let Some(f) = floor {
            ui.add_space(4.0);
            sprites::icon_label(
                ui,
                UiIcon::Shield,
                &format!("Lencana: {}", f.boss.badge.name),
                19.5,
                color::CYAN,
            );
            sprites::icon_label(
                ui,
                UiIcon::Trophy,
                &format!("Relik: {}", f.boss.relic.name),
                19.5,
                color::GOLD,
            );
        } else {
            ui.add(
                egui::Label::new(theme::vt_text(
                    "Lencana dan relik boss ditambahkan ke Inventori.",
                    19.5,
                    color::CREAM,
                ))
                .wrap(),
            );
        }
    });
}

/// Kandidat pilihan mantra untuk satu fase boss: mengambil seluruh mantra
/// dari lantai asal `effective_spell_id` (otomatis mendukung fase Gema lintas
/// lantai dan selalu menjamin mantra yang benar tersedia).
fn candidate_spells_for_boss_phase(floor_id: u32, effective_spell_id: &str) -> Vec<EnrichedSpell> {
    let target_floor = get_all_spells()
        .into_iter()
        .find(|s| s.id == effective_spell_id)
        .map(|s| s.floor_id)
        .unwrap_or(floor_id);
    let mut list = get_spells_by_floor(target_floor);
    if !list.iter().any(|s| s.id == effective_spell_id) {
        if let Some(s) = find_spell(effective_spell_id) {
            list.push(s);
        }
    }
    list
}

fn find_spell(spell_id: &str) -> Option<EnrichedSpell> {
    get_all_spells().into_iter().find(|s| s.id == spell_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_boss_phase_and_variant_has_effective_spell_in_candidates() {
        for floor_id in 1..=5u32 {
            let fc = dungeon_data::content::floor_content(floor_id)
                .expect("floor content 1..=5 exists");
            for phase in &fc.boss.phases {
                for variant in &phase.variants {
                    let eff = get_effective_boss_spell_id(phase, Some(variant));
                    let cands = candidate_spells_for_boss_phase(floor_id, &eff);
                    assert!(
                        cands.iter().any(|s| s.id == eff),
                        "floor {floor_id} phase {} missing effective spell {eff}",
                        phase.phase
                    );
                }
            }
        }
    }

    #[test]
    fn boss_third_wrong_answer_and_wrong_spell_defer_faint_until_confirmed() {
        let mut app = App::new();
        let mut boss = BossUi::open(&mut app, 2);
        boss.hearts = 1;
        let fc = dungeon_data::content::floor_content(2).expect("floor 2 content");
        let phase = &fc.boss.phases[0];
        let v0 = &phase.variants[0];
        let eff = get_effective_boss_spell_id(phase, Some(v0));
        let wrong_spell = candidate_spells_for_boss_phase(2, &eff)
            .into_iter()
            .find(|s| s.id != eff)
            .expect("has wrong spell");

        boss.cast_spell(&mut app, &wrong_spell, &eff);
        assert_eq!(boss.hearts, 0);
        assert!(boss.pending_faint);
        assert!(!boss.fainted, "wrong spell must show fizzle message before faint");
        assert!(boss.spell_error.is_some());

        // Also test wrong phase answer on last heart
        let mut boss2 = BossUi::open(&mut app, 2);
        boss2.hearts = 1;
        boss2.spell_cast_ok = true;
        let wrong_idx = (v0.correct_index + 1) % v0.options.len();
        boss2.submit_phase_answer(&mut app, phase.phase, wrong_idx, v0.correct_index);
        assert_eq!(boss2.hearts, 0);
        assert!(boss2.pending_faint);
        assert!(
            !boss2.fainted,
            "wrong phase answer must keep explanation visible before faint"
        );
        assert_eq!(boss2.selected, Some(wrong_idx));
    }

    fn assert_boss_no_overflow(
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
    fn boss_renders_all_states_at_360dp_without_soft_lock() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 640.0),
            )),
            ..Default::default()
        };

        for floor_id in [1u32, 2u32] {
            let mut app = App::new();
            app.set_safe_insets(32.0, 24.0);
            let mut boss = BossUi::open(&mut app, floor_id);

            // 1. Fase pilih mantra (termasuk Lantai 2 "Golem Hutan Keputusan")
            let mut out = ctx.run_ui(input.clone(), |ui| {
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            assert_boss_no_overflow(&out.shapes, 360.0, &format!("boss L{floor_id} spell"));

            // 2. Jawaban salah: pastikan varian TIDAK langsung berpindah sementara selected = Some(wrong)
            let fc = dungeon_data::content::floor_content(floor_id).expect("floor content");
            let v0 = &fc.boss.phases[0].variants[0];
            let wrong_idx = (v0.correct_index + 1) % v0.options.len();
            boss.spell_cast_ok = true;
            boss.selected = Some(wrong_idx);
            boss.hearts = 2;

            let mut texts = Vec::new();
            for _ in 0..2 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    assert!(show_boss(&mut app, ui.ctx(), &mut boss));
                });
                out.textures_delta.clear();
                texts =
                    assert_boss_no_overflow(&out.shapes, 360.0, &format!("boss L{floor_id} wrong"));
            }
            assert!(
                texts.iter().any(|t| t.contains("Soal Berikutnya / Coba Lagi")),
                "sticky footer must display retry CTA on wrong answer"
            );
            let variant_after = app
                .state
                .boss_progress
                .get(&floor_id)
                .and_then(|p| p.last_variant_by_phase.get(&1))
                .copied()
                .unwrap_or(0);
            assert_eq!(variant_after, 0, "variant must stay on A until retry button clicked");

            // 3. Pending faint, Pingsan & hadiah
            boss.hearts = 0;
            boss.pending_faint = true;
            let mut texts = Vec::new();
            for _ in 0..2 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    assert!(show_boss(&mut app, ui.ctx(), &mut boss));
                });
                out.textures_delta.clear();
                texts = assert_boss_no_overflow(
                    &out.shapes,
                    360.0,
                    &format!("boss L{floor_id} pending_faint"),
                );
            }
            assert!(
                texts.iter().any(|t| t.contains("Lihat Hasil (Pingsan)")),
                "sticky footer must offer 'Lihat Hasil (Pingsan)' when hearts hit 0"
            );

            boss.pending_faint = false;
            boss.fainted = true;
            let mut out = ctx.run_ui(input.clone(), |ui| {
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            assert_boss_no_overflow(&out.shapes, 360.0, &format!("boss L{floor_id} fainted"));

            boss.fainted = false;
            boss.defeated = true;
            app.boss_reward = Some(300);
            let mut out = ctx.run_ui(input.clone(), |ui| {
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            assert_boss_no_overflow(&out.shapes, 360.0, &format!("boss L{floor_id} reward"));
        }
    }
}
