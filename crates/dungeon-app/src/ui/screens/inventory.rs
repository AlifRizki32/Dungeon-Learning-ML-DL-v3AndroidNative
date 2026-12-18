//! Inventori Relik (`Inventory.tsx` v2.1.0).
//!
//! Ringkasan efek mekanis aktif kelas avatar & relik, koleksi 21 relik
//! (6 boss termasuk Boss 7 DLC + 8 Aula Guild Lantai 5 + 7 Menara Master),
//! 6 lencana boss (termasuk `badge-f7`), dan 34 mantra (termasuk Lantai 7 DLC).

use dungeon_core::{
    lesson_engine::MAX_REVIEW_MEMORY_POTIONS,
    spellbook::{
        get_active_relic_effects, get_all_spells, get_avatar_perk, get_relic_effect_entry,
        tower_relics, EnrichedSpell, MAX_RELIC_BONUS_REVIEW_XP_PCT,
        MAX_RELIC_ELIMINATION_LENS_USES, MAX_RELIC_EXTRA_MEMORY_POTIONS,
    },
};
use egui::Ui;

use crate::{
    app::App,
    ui::{
        sprites::{self, UiIcon},
        theme::{self, color, PixelBox},
    },
};

struct RelicDisplay {
    name: String,
    source: String,
    description: String,
    is_tower: bool,
    is_dlc: bool,
}

struct BadgeDisplay {
    name: String,
    description: String,
    is_dlc: bool,
}

pub fn show_inventory(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Trophy, "INVENTORI RELIK", 16.0, color::GREEN);
    ui.label(theme::vt_text(
        "Harta, perk kelas, dan efek mekanis aktif yang kau kumpulkan sepanjang petualangan.",
        20.0,
        color::MUTED,
    ));
    ui.add_space(8.0);

    // 1. Ringkasan Efek Mekanis Aktif Kelas Avatar & Relik (PixelBox::Cyan).
    show_active_effects_summary(app, ui);
    ui.add_space(8.0);

    let total_relics = total_relic_count();
    let total_badges = total_badge_count();
    let all_spells = get_all_spells();
    let total_spells = all_spells.len();

    // 2. Relik (21 total: 5 Boss Inti + 1 Boss L7 DLC + 8 Guild + 7 Menara Master).
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Trophy,
            &format!("RELIK ({}/{total_relics})", app.state.relics.len()),
            12.0,
            color::GOLD,
        );
        ui.add_space(6.0);
        theme::colored_bar(
            ui,
            app.state.relics.len() as f32 / total_relics.max(1) as f32,
            color::GOLD,
            &format!("{}/{total_relics} Relik", app.state.relics.len()),
        );
        ui.add_space(6.0);
        if app.state.relics.is_empty() {
            ui.label(theme::vt_text(
                "Belum ada relik — kalahkan boss lantai (termasuk Ekspansi GenAI), selesaikan quest Aula Guild Lantai 5, atau taklukkan Menara Master.",
                20.0,
                color::MUTED,
            ));
        }
        for (idx, relic_id) in app.state.relics.iter().enumerate() {
            if idx > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            let meta = find_relic_meta(relic_id);
            let effect_entry = get_relic_effect_entry(relic_id);
            let is_tower = meta.as_ref().map(|m| m.is_tower).unwrap_or(false);
            let is_dlc = meta.as_ref().map(|m| m.is_dlc).unwrap_or(false);
            ui.horizontal_top(|ui| {
                if is_dlc {
                    sprites::paint_ui_icon(ui, UiIcon::Dlc, 32.0, color::PURPLE_LIGHT);
                } else if is_tower {
                    sprites::paint_ui_icon(ui, UiIcon::Trophy, 32.0, color::GOLD);
                } else {
                    sprites::show(ui, &sprites::RELIC, color::GOLD, 32.0);
                }
                ui.vertical(|ui| {
                    match meta {
                        Some(m) => {
                            let name_color = if m.is_dlc {
                                color::PURPLE_LIGHT
                            } else {
                                color::CREAM
                            };
                            let display_name = if m.is_dlc {
                                format!("{} [DLC]", m.name)
                            } else {
                                m.name
                            };
                            ui.add(
                                egui::Label::new(theme::vt_text(&display_name, 21.0, name_color))
                                    .wrap(),
                            );
                            ui.add(
                                egui::Label::new(theme::vt_text(&m.source, 18.0, color::GOLD))
                                    .wrap(),
                            );
                            if !m.description.is_empty() {
                                ui.add(
                                    egui::Label::new(theme::vt_text(
                                        &m.description,
                                        18.5,
                                        color::MUTED,
                                    ))
                                    .wrap(),
                                );
                            }
                        }
                        None => {
                            ui.add(
                                egui::Label::new(theme::vt_text(relic_id, 20.0, color::CREAM))
                                    .wrap(),
                            );
                        }
                    }
                    if let Some(entry) = effect_entry {
                        ui.add_space(2.0);
                        sprites::icon_label_with_colors(
                            ui,
                            UiIcon::Sparkle,
                            color::CYAN,
                            &format!("Efek aktif: {}", entry.summary),
                            18.0,
                            color::CYAN,
                        );
                    }
                });
            });
        }
    });
    ui.add_space(8.0);

    // 3. Lencana (6 total: 5 boss inti + 1 boss Lantai 7 DLC `badge-f7`).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Crown,
            &format!("LENCANA ({}/{total_badges})", app.state.badges.len()),
            12.0,
            color::GOLD,
        );
        ui.add_space(6.0);
        theme::colored_bar(
            ui,
            app.state.badges.len() as f32 / total_badges.max(1) as f32,
            color::CYAN,
            &format!("{}/{total_badges} Lencana", app.state.badges.len()),
        );
        ui.add_space(6.0);
        if app.state.badges.is_empty() {
            ui.label(theme::vt_text(
                "Belum ada lencana — kalahkan boss tiap lantai (Lantai 1–5 & Ekspansi Lantai 7).",
                20.0,
                color::MUTED,
            ));
        }
        for (idx, badge_id) in app.state.badges.iter().enumerate() {
            if idx > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            let badge = find_badge_meta(badge_id);
            let is_dlc = badge.as_ref().map(|b| b.is_dlc).unwrap_or(false);
            ui.horizontal_top(|ui| {
                sprites::show(
                    ui,
                    &sprites::STAR,
                    if is_dlc {
                        color::PURPLE_LIGHT
                    } else {
                        color::GOLD
                    },
                    32.0,
                );
                ui.vertical(|ui| match badge {
                    Some(b) => {
                        let label = if b.is_dlc {
                            format!("{} [DLC]", b.name)
                        } else {
                            b.name
                        };
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &label,
                                21.0,
                                if b.is_dlc {
                                    color::PURPLE_LIGHT
                                } else {
                                    color::CREAM
                                },
                            ))
                            .wrap(),
                        );
                        if !b.description.is_empty() {
                            ui.add(
                                egui::Label::new(theme::vt_text(
                                    &b.description,
                                    18.5,
                                    color::MUTED,
                                ))
                                .wrap(),
                            );
                        }
                    }
                    None => {
                        ui.add(
                            egui::Label::new(theme::vt_text(badge_id, 21.0, color::CREAM)).wrap(),
                        );
                    }
                });
            });
        }
    });
    ui.add_space(8.0);

    // 4. Mantra yang dibuka (34 total: 28 topik inti Lantai 1–5 + 6 DLC Lantai 7).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Book,
            &format!(
                "MANTRA DIBUKA ({}/{total_spells})",
                app.state.spells_unlocked.len()
            ),
            12.0,
            color::GOLD,
        );
        ui.add_space(6.0);
        theme::colored_bar(
            ui,
            app.state.spells_unlocked.len() as f32 / total_spells.max(1) as f32,
            color::PURPLE_LIGHT,
            &format!("{}/{total_spells} Mantra", app.state.spells_unlocked.len()),
        );
        ui.add_space(6.0);
        if app.state.spells_unlocked.is_empty() {
            ui.label(theme::vt_text(
                "Belum ada mantra — kalahkan monster ruangan di Lantai 1–5 atau Sayap GenAI (L7) untuk membuka.",
                20.0,
                color::MUTED,
            ));
        }
        for (idx, spell_id) in app.state.spells_unlocked.iter().enumerate() {
            if idx > 0 {
                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);
            }
            let spell = find_spell_in(&all_spells, spell_id);
            let is_dlc = spell.map(|s| s.floor_id == 7).unwrap_or(false);
            ui.horizontal_top(|ui| {
                sprites::show(
                    ui,
                    &sprites::BOOK,
                    if is_dlc {
                        color::PURPLE_LIGHT
                    } else {
                        color::PURPLE
                    },
                    28.0,
                );
                ui.vertical(|ui| match spell {
                    Some(s) => {
                        let label = if s.floor_id == 7 {
                            format!("{} [DLC L7]", s.name)
                        } else {
                            format!("{} (Lantai {})", s.name, s.floor_id)
                        };
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &label,
                                20.0,
                                if s.floor_id == 7 {
                                    color::PURPLE_LIGHT
                                } else {
                                    color::CREAM
                                },
                            ))
                            .wrap(),
                        );
                    }
                    None => {
                        ui.add(
                            egui::Label::new(theme::vt_text(spell_id, 20.0, color::CREAM)).wrap(),
                        );
                    }
                });
            });
        }
    });
}

fn show_active_effects_summary(app: &App, ui: &mut Ui) {
    let perk = get_avatar_perk(&app.state.avatar_id);
    let effects = get_active_relic_effects(&app.state.relics);

    theme::pixel_box(ui, PixelBox::Cyan, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Sparkle,
            "EFEK AKTIF KELAS & RELIK",
            11.0,
            color::CYAN,
        );
        ui.add_space(6.0);

        // Perk kelas avatar aktif.
        ui.horizontal_top(|ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 44.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, color::PANEL_DARK);
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(2.0, color::CYAN),
                egui::StrokeKind::Inside,
            );
            sprites::draw_avatar(ui.painter(), rect.shrink(4.0), &app.state.avatar_id);
            ui.vertical(|ui| {
                ui.add(
                    egui::Label::new(theme::pixel_text(
                        &format!("{} — {}", perk.avatar_name, perk.perk_name),
                        9.5,
                        color::GOLD,
                    ))
                    .wrap(),
                );
                ui.add(
                    egui::Label::new(theme::vt_text(perk.perk_description, 18.0, color::CREAM))
                        .wrap(),
                );
            });
        });

        ui.add_space(6.0);
        ui.separator();
        ui.add_space(6.0);

        // Ringkasan bonus mekanis relik + simpanan ramuan ulasan.
        let class_potion_note = if perk.extra_boss_potions > 0 {
            format!(" (+{} kelas)", perk.extra_boss_potions)
        } else {
            String::new()
        };
        sprites::icon_label_with_colors(
            ui,
            UiIcon::Flask,
            color::GOLD,
            &format!(
                "Ramuan Boss Ekstra: +{}/{MAX_RELIC_EXTRA_MEMORY_POTIONS}{class_potion_note} · Ramuan Ulasan: {}/{MAX_REVIEW_MEMORY_POTIONS}",
                effects.extra_memory_potions, app.state.review_memory_potions
            ),
            18.5,
            color::CREAM,
        );
        ui.add_space(3.0);

        sprites::icon_label_with_colors(
            ui,
            UiIcon::Lens,
            color::CYAN,
            &format!(
                "Lensa Eliminasi: {}/{MAX_RELIC_ELIMINATION_LENS_USES} pakai per bos (1x per ruangan)",
                effects.elimination_lens_uses
            ),
            18.5,
            if effects.elimination_lens_uses > 0 {
                color::CYAN
            } else {
                color::MUTED
            },
        );
        ui.add_space(3.0);

        let (shield_label, shield_color) = if effects.streak_shield_enabled {
            (
                "Perisai Streak Mingguan: Aktif 2 hari jeda (diperkuat relik)",
                color::GREEN,
            )
        } else {
            (
                "Perisai Streak Mingguan: Standar 1 hari jeda",
                color::MUTED,
            )
        };
        sprites::icon_label_with_colors(
            ui,
            UiIcon::Shield,
            shield_color,
            shield_label,
            18.5,
            shield_color,
        );
        ui.add_space(3.0);

        let class_xp_note = if perk.review_xp_multiplier > 1.0 {
            format!(" (x{:.1} kelas)", perk.review_xp_multiplier)
        } else {
            String::new()
        };
        sprites::icon_label_with_colors(
            ui,
            UiIcon::Refresh,
            color::GREEN,
            &format!(
                "Bonus XP Ulasan Harian: +{}% / +{MAX_RELIC_BONUS_REVIEW_XP_PCT}%{class_xp_note}",
                effects.bonus_review_xp_pct
            ),
            18.5,
            if effects.bonus_review_xp_pct > 0 || perk.review_xp_multiplier > 1.0 {
                color::GREEN
            } else {
                color::MUTED
            },
        );
    });
}

fn total_relic_count() -> usize {
    dungeon_data::roadmap::all_relics_with_dlc().len() + tower_relics().len()
}

fn total_badge_count() -> usize {
    dungeon_data::roadmap::all_badges_with_dlc().len()
}

/// Cari metadata relik lengkap berdasarkan id (boss inti, Boss 7 DLC, Aula Guild Lantai 5, dan Menara Master Lantai 6).
fn find_relic_meta(relic_id: &str) -> Option<RelicDisplay> {
    for floor in dungeon_data::roadmap::all_floors_with_dlc() {
        if floor.boss.relic.id == relic_id {
            return Some(RelicDisplay {
                name: floor.boss.relic.name.clone(),
                source: floor.boss.relic.source.clone(),
                description: floor.boss.relic.description.clone(),
                is_tower: false,
                is_dlc: floor.optional,
            });
        }
        for topic in &floor.topics {
            if let Some(r) = &topic.relic {
                if r.id == relic_id {
                    return Some(RelicDisplay {
                        name: r.name.clone(),
                        source: r.source.clone(),
                        description: r.description.clone(),
                        is_tower: false,
                        is_dlc: floor.optional,
                    });
                }
            }
        }
    }
    for tr in tower_relics() {
        if tr.id == relic_id {
            return Some(RelicDisplay {
                name: tr.name,
                source: tr.source,
                description: tr.description,
                is_tower: true,
                is_dlc: false,
            });
        }
    }
    None
}

fn find_badge_meta(badge_id: &str) -> Option<BadgeDisplay> {
    for floor in dungeon_data::roadmap::all_floors_with_dlc() {
        if floor.boss.badge.id == badge_id {
            return Some(BadgeDisplay {
                name: floor.boss.badge.name.clone(),
                description: floor.boss.badge.description.clone(),
                is_dlc: floor.optional,
            });
        }
    }
    None
}

fn find_spell_in<'a>(spells: &'a [EnrichedSpell], spell_id: &str) -> Option<&'a EnrichedSpell> {
    spells.iter().find(|s| s.id == spell_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_resolves_all_21_relics_6_badges_and_34_spells_with_effects() {
        assert_eq!(total_relic_count(), 21);
        assert_eq!(total_badge_count(), 6);

        for relic in dungeon_data::roadmap::all_relics_with_dlc() {
            let meta = find_relic_meta(&relic.id)
                .unwrap_or_else(|| panic!("missing roadmap relic {}", relic.id));
            assert!(!meta.name.is_empty());
            assert!(!meta.is_tower);
            let effect = get_relic_effect_entry(&relic.id)
                .unwrap_or_else(|| panic!("missing relic effect entry for {}", relic.id));
            assert!(!effect.summary.is_empty());
        }

        // Relik Boss 7 DLC: Prisma Kebenaran GenAI.
        let dlc_relic = find_relic_meta("relic-boss-7").unwrap();
        assert_eq!(dlc_relic.name, "Prisma Kebenaran GenAI");
        assert!(dlc_relic.is_dlc);
        assert!(!dlc_relic.is_tower);
        let dlc_effect = get_relic_effect_entry("relic-boss-7").unwrap();
        assert_eq!(dlc_effect.elimination_lens_uses, 1);
        assert_eq!(dlc_effect.bonus_review_xp_pct, 10);

        for tr in tower_relics() {
            let meta = find_relic_meta(&tr.id)
                .unwrap_or_else(|| panic!("missing tower relic {}", tr.id));
            assert_eq!(meta.name, tr.name);
            assert!(!meta.description.is_empty());
            assert!(meta.is_tower);
            assert!(!meta.is_dlc);
            let effect = get_relic_effect_entry(&tr.id)
                .unwrap_or_else(|| panic!("missing tower relic effect {}", tr.id));
            assert!(!effect.summary.is_empty());
        }
        // Pastikan id mentah `relic-m1`..`relic-m7` tampil dengan nama Indonesia.
        for idx in 1..=7 {
            let id = format!("relic-m{idx}");
            let meta = find_relic_meta(&id).unwrap();
            assert_ne!(meta.name, id);
        }

        // Semua 6 badge (5 inti + `badge-f7` DLC).
        for badge in dungeon_data::roadmap::all_badges_with_dlc() {
            let meta = find_badge_meta(&badge.id)
                .unwrap_or_else(|| panic!("missing badge {}", badge.id));
            assert!(!meta.name.is_empty());
        }
        let dlc_badge = find_badge_meta("badge-f7").unwrap();
        assert!(dlc_badge.is_dlc);

        // Semua 34 mantra (28 inti + 6 DLC `s29..s34`).
        let all_spells = get_all_spells();
        assert_eq!(all_spells.len(), 34);
        for num in 1..=34 {
            let id = format!("s{num}");
            let spell = find_spell_in(&all_spells, &id)
                .unwrap_or_else(|| panic!("missing spell {id}"));
            assert!(!spell.name.is_empty());
            if num >= 29 {
                assert_eq!(spell.floor_id, 7);
            }
        }
    }

    #[test]
    fn active_avatar_perks_and_relic_effect_caps_match_v21() {
        assert_eq!(get_avatar_perk("alchemist").perk_name, "Mata Grimoire");
        assert_eq!(get_avatar_perk("knight").perk_name, "Disiplin Ulasan");
        assert_eq!(get_avatar_perk("ranger").perk_name, "Radar Petunjuk");
        assert_eq!(get_avatar_perk("tinker").perk_name, "Kapasitor Cadangan");

        let all_relic_ids: Vec<String> = dungeon_data::roadmap::all_relics_with_dlc()
            .into_iter()
            .map(|r| r.id.clone())
            .chain(tower_relics().into_iter().map(|r| r.id))
            .collect();
        assert_eq!(all_relic_ids.len(), 21);
        let eff = get_active_relic_effects(&all_relic_ids);
        assert_eq!(eff.extra_memory_potions, MAX_RELIC_EXTRA_MEMORY_POTIONS);
        assert_eq!(eff.elimination_lens_uses, MAX_RELIC_ELIMINATION_LENS_USES);
        assert!(eff.streak_shield_enabled);
        assert_eq!(eff.bonus_review_xp_pct, MAX_RELIC_BONUS_REVIEW_XP_PCT);
    }
}
