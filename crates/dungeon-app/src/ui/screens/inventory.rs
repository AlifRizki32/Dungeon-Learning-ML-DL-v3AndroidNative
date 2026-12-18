//! Inventori Relik (`Inventory.tsx` v2, 233 baris).
//!
//! Relik (5 boss + 8 Aula Guild Lantai 5 + 7 Menara Master = 20 relik),
//! lencana (badge), dan mantra yang sudah dibuka.

use dungeon_core::spellbook::tower_relics;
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
}

pub fn show_inventory(app: &mut App, ui: &mut Ui) {
    sprites::icon_pixel_label(ui, UiIcon::Trophy, "INVENTORI RELIK", 16.0, color::GREEN);
    ui.label(theme::vt_text(
        "Harta yang kau kumpulkan sepanjang petualangan.",
        20.0,
        color::MUTED,
    ));
    ui.add_space(8.0);

    let total_relics = total_relic_count();
    let total_badges = dungeon_data::roadmap::all_badges().len();

    // Relik (20 total: 5 Boss + 8 Guild + 7 Menara Master).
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
            &format!("{}/{total_relics}", app.state.relics.len()),
        );
        ui.add_space(6.0);
        if app.state.relics.is_empty() {
            ui.label(theme::vt_text(
                "Belum ada relik — kalahkan boss lantai, selesaikan quest Aula Guild Lantai 5, atau taklukkan Menara Master.",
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
            let is_tower = meta.as_ref().map(|m| m.is_tower).unwrap_or(false);
            ui.horizontal_top(|ui| {
                if is_tower {
                    sprites::paint_ui_icon(ui, UiIcon::Trophy, 32.0, color::GOLD);
                } else {
                    sprites::show(ui, &sprites::RELIC, color::GOLD, 32.0);
                }
                ui.vertical(|ui| match meta {
                    Some(m) => {
                        ui.add(
                            egui::Label::new(theme::vt_text(&m.name, 21.0, color::CREAM)).wrap(),
                        );
                        ui.add(
                            egui::Label::new(theme::vt_text(&m.source, 18.0, color::GOLD)).wrap(),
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
                            egui::Label::new(theme::vt_text(relic_id, 20.0, color::CREAM)).wrap(),
                        );
                    }
                });
            });
        }
    });
    ui.add_space(8.0);

    // Lencana (5 boss lantai).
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
            &format!("{}/{total_badges}", app.state.badges.len()),
        );
        ui.add_space(6.0);
        if app.state.badges.is_empty() {
            ui.label(theme::vt_text(
                "Belum ada lencana — kalahkan boss tiap lantai.",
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
            ui.horizontal_top(|ui| {
                sprites::show(ui, &sprites::STAR, color::GOLD, 32.0);
                ui.vertical(|ui| match badge {
                    Some((name, desc)) => {
                        ui.add(egui::Label::new(theme::vt_text(&name, 21.0, color::CREAM)).wrap());
                        if !desc.is_empty() {
                            ui.add(
                                egui::Label::new(theme::vt_text(&desc, 18.5, color::MUTED)).wrap(),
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

    // Mantra yang dibuka (28 topik Lantai 1–5).
    theme::pixel_box(ui, PixelBox::Normal, |ui| {
        sprites::icon_pixel_label(
            ui,
            UiIcon::Book,
            &format!("MANTRA DIBUKA ({}/28)", app.state.spells_unlocked.len()),
            12.0,
            color::GOLD,
        );
        ui.add_space(6.0);
        theme::colored_bar(
            ui,
            app.state.spells_unlocked.len() as f32 / 28.0,
            color::PURPLE,
            &format!("{}/28", app.state.spells_unlocked.len()),
        );
        ui.add_space(6.0);
        if app.state.spells_unlocked.is_empty() {
            ui.label(theme::vt_text(
                "Belum ada mantra — kalahkan monster ruangan untuk membuka.",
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
            let name = find_spell(spell_id).unwrap_or_else(|| spell_id.clone());
            ui.horizontal_top(|ui| {
                sprites::show(ui, &sprites::BOOK, color::PURPLE, 28.0);
                ui.vertical(|ui| {
                    ui.add(egui::Label::new(theme::vt_text(&name, 20.0, color::CREAM)).wrap());
                });
            });
        }
    });
}

fn total_relic_count() -> usize {
    dungeon_data::roadmap::all_relics().len() + tower_relics().len()
}

/// Cari metadata relik lengkap berdasarkan id (boss, Aula Guild Lantai 5, dan Menara Master Lantai 6).
fn find_relic_meta(relic_id: &str) -> Option<RelicDisplay> {
    for floor in dungeon_data::roadmap::floors() {
        if floor.boss.relic.id == relic_id {
            return Some(RelicDisplay {
                name: floor.boss.relic.name.clone(),
                source: floor.boss.relic.source.clone(),
                description: floor.boss.relic.description.clone(),
                is_tower: false,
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
            });
        }
    }
    None
}

fn find_badge_meta(badge_id: &str) -> Option<(String, String)> {
    for floor in dungeon_data::roadmap::floors() {
        if floor.boss.badge.id == badge_id {
            return Some((
                floor.boss.badge.name.clone(),
                floor.boss.badge.description.clone(),
            ));
        }
    }
    None
}

fn find_spell(spell_id: &str) -> Option<String> {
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
    fn inventory_resolves_all_20_relics_including_tower() {
        assert_eq!(total_relic_count(), 20);
        for relic in dungeon_data::roadmap::all_relics() {
            let meta = find_relic_meta(&relic.id)
                .unwrap_or_else(|| panic!("missing roadmap relic {}", relic.id));
            assert!(!meta.name.is_empty());
            assert!(!meta.is_tower);
        }
        for tr in tower_relics() {
            let meta = find_relic_meta(&tr.id)
                .unwrap_or_else(|| panic!("missing tower relic {}", tr.id));
            assert_eq!(meta.name, tr.name);
            assert!(!meta.description.is_empty());
            assert!(meta.is_tower);
        }
        // Pastikan id mentah `relic-m1`..`relic-m7` tampil dengan nama Indonesia.
        for idx in 1..=7 {
            let id = format!("relic-m{idx}");
            let meta = find_relic_meta(&id).unwrap();
            assert_ne!(meta.name, id);
        }
    }
}

