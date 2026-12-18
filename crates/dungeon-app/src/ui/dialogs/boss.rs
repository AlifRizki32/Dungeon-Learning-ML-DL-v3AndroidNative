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
    let vp_rect = ctx.viewport_rect();
    let vp_max_w = (vp_rect.width() - 16.0).clamp(260.0, 420.0);
    let scroll_max_h = (vp_rect.height() * 0.74).clamp(220.0, 600.0);

    egui::Window::new(theme::pixel_text(&boss_name, 12.0, color::CREAM))
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .collapsible(false)
        .resizable(false)
        .max_width(vp_max_w)
        .open(&mut open)
        .show(ctx, |ui| {
            let max_w = app.dialog_max_width(ui).min(vp_max_w);
            ui.set_max_width(max_w);
            egui::ScrollArea::vertical()
                .id_salt(("boss_dialog_scroll", boss.floor_id, boss.defeated))
                .auto_shrink([false, false])
                .max_height(scroll_max_h)
                .show(ui, |ui| {
                    if boss.defeated {
                        show_boss_reward(app, ui, boss, &mut close_after);
                    } else {
                        show_boss_fight(app, ui, boss);
                    }
                });
        });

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

    // Kepala: sprite boss + nama + hati + ramuan.
    ui.horizontal(|ui| {
        sprites::show(
            ui,
            sprites::monster_sprite(&floor.boss.sprite_type),
            color::RED,
            60.0,
        );
        ui.vertical(|ui| {
            sprites::icon_pixel_label(ui, UiIcon::Crown, &floor.boss.name, 12.0, color::CREAM);
            ui.label(theme::vt_text(&floor.boss.title, 19.0, color::GOLD));
            ui.horizontal(|ui| {
                for i in 0..3i64 {
                    sprites::show_heart(ui, i < boss.hearts, 20.0);
                }
                ui.label(theme::vt_text(
                    &format!("{}/3 Hati", boss.hearts),
                    19.0,
                    color::RED,
                ));
            });
            ui.label(theme::vt_text(
                &format!("Fase: {cleared}/{total_phases} · Ramuan: {}", progress.potions),
                18.0,
                color::MUTED,
            ));
        });
    });
    ui.add_space(4.0);
    theme::xp_bar(
        ui,
        cleared as f32 / total_phases.max(1) as f32,
        &format!("{cleared}/{total_phases} fase"),
    );
    ui.add_space(6.0);

    // Fase aktif = fase pertama yang belum lolos.
    let active_phase = content
        .boss
        .phases
        .iter()
        .find(|p| !progress.cleared_phases.contains(&p.phase));

    if boss.fainted {
        theme::pixel_box(ui, PixelBox::Red, |ui| {
            sprites::icon_pixel_label(ui, UiIcon::Cross, "PINGSAN!", 13.0, color::RED);
            ui.add_space(4.0);
            ui.label(theme::vt_text(
                "Kamu pingsan di hadapan boss. Fase terakhir yang sudah lolos ikut hilang (aturan v2). Pulihkan dirimu dan coba lagi.",
                20.0,
                color::CREAM,
            ));
            ui.add_space(6.0);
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
                boss.selected = None;
                boss.spell_cast_ok = false;
                boss.spell_error = None;
                boss.cleared_phase_pending = None;
                boss.potion_notice = None;
                app.play_sfx(SfxKind::Click);
            }
        });
        return;
    }

    let Some(phase) = active_phase else {
        // Semua fase lolos → kalahkan boss.
        theme::pixel_box(ui, PixelBox::Green, |ui| {
            sprites::icon_label(
                ui,
                UiIcon::Trophy,
                "Semua segmen perisai boss telah pecah!",
                20.0,
                color::GREEN,
            );
            ui.add_space(6.0);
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
            }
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
    ui.label(theme::pixel_text(
        &format!(
            "FASE {} (VARIAN {}) — {}",
            phase.phase,
            variant_tag,
            phase_title.to_uppercase()
        ),
        10.5,
        color::GOLD,
    ));
    ui.add_space(4.0);

    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        ui.label(theme::vt_text(&variant.scenario, 20.5, color::CREAM));
    });
    ui.add_space(6.0);

    let effective_spell_id = get_effective_boss_spell_id(phase, Some(variant));

    if !boss.spell_cast_ok {
        // Sub-langkah 1: pilih mantra yang sesuai untuk skenario fase ini.
        sprites::icon_label(
            ui,
            UiIcon::Book,
            "Langkah 1/2 — Pilih mantra yang tepat untuk skenario ini:",
            19.5,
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
            {
                boss.potion_notice = None;
                if spell.id == effective_spell_id {
                    boss.spell_cast_ok = true;
                    boss.spell_error = None;
                    app.play_sfx(SfxKind::SpellCast);
                } else {
                    boss.hearts = (boss.hearts - 1).max(0);
                    app.play_sfx(SfxKind::Fizzle);
                    app.play_sfx(SfxKind::PlayerHit);
                    boss.spell_error = Some(format!(
                        "Mantra \"{}\" meleset (fizzle)! -1 hati. Coba mantra lain.",
                        spell.name
                    ));
                    if boss.hearts == 0 {
                        boss.fainted = true;
                        app.play_sfx(SfxKind::Defeat);
                    }
                }
            }
            ui.add_space(4.0);
        }

        if let Some(err) = &boss.spell_error {
            theme::pixel_box(ui, PixelBox::Red, |ui| {
                sprites::icon_label(ui, UiIcon::Cross, err, 19.0, color::RED);
            });
        }
    } else {
        // Sub-langkah 2: mantra aktif → jawab soal varian saat ini.
        if let Some(spell) = find_spell(&effective_spell_id) {
            theme::pixel_box(ui, PixelBox::Gold, |ui| {
                sprites::icon_label(
                    ui,
                    UiIcon::Sparkle,
                    &format!("Mantra Aktif: {}", spell.name),
                    19.5,
                    color::GOLD,
                );
                if let Some(f) = spell.formulas.first() {
                    ui.label(theme::mono_text(f, 13.5, color::CYAN));
                }
            });
            ui.add_space(4.0);
        }
        sprites::icon_label(
            ui,
            UiIcon::Sword,
            "Langkah 2/2 — Pilih jawaban yang benar:",
            19.5,
            color::CYAN,
        );
        ui.add_space(4.0);

        let selected = boss.selected;
        for (i, opt) in variant.options.iter().enumerate() {
            let chosen = selected == Some(i);
            let bg = if selected.is_some() {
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
                && selected.is_none()
            {
                boss.selected = Some(i);
                boss.potion_notice = None;
                if i == variant.correct_index {
                    boss.cleared_phase_pending = Some(phase.phase);
                    app.play_sfx(SfxKind::BossSegmentBreak);
                } else {
                    // PERBAIKAN SOFT-LOCK: JANGAN panggil AdvanceBossPhaseVariant di sini!
                    // Varian tetap dipertahankan sampai pengguna mengetuk tombol
                    // "Soal Berikutnya / Coba Lagi" di bawah.
                    boss.hearts = (boss.hearts - 1).max(0);
                    app.play_sfx(SfxKind::PlayerHit);
                    if boss.hearts == 0 {
                        boss.fainted = true;
                        app.play_sfx(SfxKind::Defeat);
                    }
                }
            }
            ui.add_space(4.0);
        }

        if let Some(i) = boss.selected {
            let correct = i == variant.correct_index;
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
                        if correct {
                            "Benar! Segmen perisai boss pecah!"
                        } else {
                            "Salah — varian soal akan berganti saat mencoba lagi."
                        },
                        20.0,
                        if correct { color::GREEN } else { color::RED },
                    );
                    ui.add_space(2.0);
                    ui.label(theme::vt_text(&variant.explanation, 19.0, color::CREAM));
                },
            );
            ui.add_space(6.0);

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
                    app.play_sfx(SfxKind::Click);
                }
            } else if boss.hearts > 0
                && theme::pixel_icon_button_full_width(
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
                app.play_sfx(SfxKind::Click);
            }
        }
    }

    // Ramuan: pulihkan 1 hati bila masih ada dan belum pingsan.
    ui.add_space(8.0);
    if let Some(note) = &boss.potion_notice {
        sprites::icon_label(ui, UiIcon::Flask, note, 19.0, color::GREEN);
        ui.add_space(4.0);
    }
    if progress.potions > 0 && boss.hearts < 3 && !boss.fainted {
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
    } else if progress.potions == 0 {
        ui.label(theme::vt_text("Ramuan habis.", 18.0, color::MUTED));
    }
}

/// Layar hadiah boss (+300 XP, lencana, relik).
fn show_boss_reward(app: &mut App, ui: &mut Ui, boss: &mut BossUi, close: &mut bool) {
    let floor = dungeon_data::roadmap::floor(boss.floor_id);
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        ui.vertical_centered(|ui| {
            sprites::icon_pixel_label(ui, UiIcon::Crown, "BOSS DIKALAHKAN!", 14.0, color::GOLD);
            ui.add_space(4.0);
            if let Some(xp) = app.boss_reward {
                ui.label(theme::vt_text(&format!("+{xp} XP"), 26.0, color::GREEN));
            }
            if let Some(f) = floor {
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
                ui.label(theme::vt_text(
                    "Lencana dan relik boss ditambahkan ke Inventori.",
                    20.0,
                    color::CREAM,
                ));
            }
        });
    });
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
        app.boss_reward = None;
        *close = true;
    }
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

        let mut app = App::new();
        let mut boss = BossUi::open(&mut app, 1);

        // 1. Fase pilih mantra
        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
        });
        out.textures_delta.clear();

        // 2. Jawaban salah: pastikan varian TIDAK langsung berpindah sementara selected = Some(wrong)
        let fc = dungeon_data::content::floor_content(1).expect("floor 1 content");
        let v0 = &fc.boss.phases[0].variants[0];
        let wrong_idx = (v0.correct_index + 1) % v0.options.len();
        boss.spell_cast_ok = true;
        boss.selected = Some(wrong_idx);
        boss.hearts = 2;

        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
        });
        out.textures_delta.clear();
        let variant_after = app
            .state
            .boss_progress
            .get(&1)
            .and_then(|p| p.last_variant_by_phase.get(&1))
            .copied()
            .unwrap_or(0);
        assert_eq!(variant_after, 0, "variant must stay on A until retry button clicked");

        // 3. Pingsan & hadiah
        boss.fainted = true;
        let mut out = ctx.run_ui(input.clone(), |ui| {
            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
        });
        out.textures_delta.clear();
        boss.fainted = false;
        boss.defeated = true;
        app.boss_reward = Some(300);
        let mut out = ctx.run_ui(input, |ui| {
            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
        });
        out.textures_delta.clear();
    }
}
