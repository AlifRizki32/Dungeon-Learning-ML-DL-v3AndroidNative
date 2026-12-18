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
use egui::{Color32, Pos2, Rect, Ui, Vec2};

use crate::{
    app::App,
    ui::{
        motion,
        sprites::{self, SpriteMotion, UiIcon},
        theme::{self, color, PixelBox},
    },
};

/// Kilau bintang piksel emas/ungu berkedip lembut pada entri relik terbuka (non-Minimal).
fn paint_relic_glint(
    painter: &egui::Painter,
    row_rect: Rect,
    idx: usize,
    accent: Color32,
    f: motion::FrameMotionCtx,
) {
    if f.quality.is_minimal() || !row_rect.is_positive() {
        return;
    }
    let t = if f.now.is_finite() { f.now as f32 } else { 0.0 };
    let anchors = [
        (
            Pos2::new(row_rect.left() + 29.0, row_rect.top() + 5.0),
            (idx as f32) * 1.37,
        ),
        (
            Pos2::new(row_rect.right() - 6.0, row_rect.top() + 7.0),
            (idx as f32) * 1.37 + 2.4,
        ),
    ];
    for (anchor, phase) in anchors {
        if !row_rect.contains(anchor) {
            continue;
        }
        let wave = ((t * 3.4 + phase).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let alpha = (75.0 + wave * 175.0).round().clamp(0.0, 255.0) as u8;
        let sx = motion::pixel_snap(anchor.x);
        let sy = motion::pixel_snap(anchor.y);
        let tint = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), alpha);
        let cream = Color32::from_rgba_unmultiplied(
            color::CREAM.r(),
            color::CREAM.g(),
            color::CREAM.b(),
            alpha,
        );
        if wave > 0.55 {
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(sx, sy), Vec2::new(6.0, 2.0)),
                0.0,
                tint,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(sx, sy), Vec2::new(2.0, 6.0)),
                0.0,
                tint,
            );
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(sx, sy), Vec2::new(2.0, 2.0)),
                0.0,
                cream,
            );
        } else {
            painter.rect_filled(
                Rect::from_center_size(Pos2::new(sx, sy), Vec2::new(2.0, 2.0)),
                0.0,
                tint,
            );
        }
    }
    motion::request_ambient_frame(painter.ctx());
}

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
    let f = motion::frame_ctx(ui.ctx());
    sprites::icon_pixel_label(ui, UiIcon::Trophy, "INVENTORI RELIK", 16.0, color::GREEN);
    ui.label(theme::vt_text(
        "Harta, perk kelas, dan efek mekanis aktif yang kau kumpulkan sepanjang petualangan.",
        20.0,
        color::MUTED,
    ));
    ui.add_space(8.0);

    // 1. Ringkasan Efek Mekanis Aktif Kelas Avatar & Relik (PixelBox::Cyan).
    show_active_effects_summary(app, ui, f);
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
        theme::colored_bar_with_id(
            ui,
            "inventory_relics_bar",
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
            let row_resp = ui.horizontal_top(|ui| {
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
            if ui.is_rect_visible(row_resp.response.rect) {
                let glint_accent = if is_dlc {
                    color::PURPLE_LIGHT
                } else {
                    color::GOLD
                };
                paint_relic_glint(ui.painter(), row_resp.response.rect, idx, glint_accent, f);
            }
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
        theme::colored_bar_with_id(
            ui,
            "inventory_badges_bar",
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
        theme::colored_bar_with_id(
            ui,
            "inventory_spells_bar",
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

fn show_active_effects_summary(app: &App, ui: &mut Ui, f: motion::FrameMotionCtx) {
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
            sprites::draw_avatar_animated(
                ui.painter(),
                rect.shrink(3.0),
                &app.state.avatar_id,
                SpriteMotion::IdleBob { phase: 0.5 },
                f,
            );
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

    #[test]
    fn headless_inventory_avatar_bob_and_relic_glints_render_cleanly() {
        let dir = std::env::temp_dir().join(format!(
            "dungeon_inventory_motion_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new_with_storage(crate::storage::SaveStorage::new(dir.clone()));
        app.state.has_started = true;
        app.screen = crate::app::Screen::Inventory;
        app.state.relics = vec![
            "relic-boss-1".to_string(),
            "relic-boss-7".to_string(),
            "relic-m1".to_string(),
        ];

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        for reduce_motion in [false, true] {
            app.state.reduce_motion = reduce_motion;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(360.0, 640.0))),
                time: Some(1.8),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| app.show(ui));
            assert!(!out.shapes.is_empty());
            for clipped in &out.shapes {
                if let egui::Shape::Text(text) = &clipped.shape {
                    let r = text.visual_bounding_rect();
                    assert!(
                        r.max.x <= 361.0,
                        "Inventory text overflow (max_x={:.1}): '{}'",
                        r.max.x,
                        text.galley.text()
                    );
                }
            }
            out.textures_delta.clear();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
