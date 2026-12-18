//! Modal pertarungan boss (`BossModal.tsx` v2.1.0).
//!
//! Multi-fase untuk SEMUA 6 bos (Lantai 1–5 inti + Bos 7 DLC *Ilusionis Halusinasi Agung*):
//! satu fase = pilih mantra yang tepat → jawab varian soal A/B (pilihan ganda ATAU
//! salah satu dari 30 tantangan interaktif `sliderChallenge` / `spotTheBug` /
//! `pipelineBuilder` / `scenarioBranch` / `predictSandbox`).
//!
//! Fitur v2.1.0:
//! - `Action::ApplyBossPerksIfFresh` saat membuka bos baru (Tinker +1 & Relik +1..3 ramuan).
//! - Total ramuan = `boss_progress.potions + state.review_memory_potions`.
//! - Perk Alchemist *Mata Grimoire*: 1× `"Intip Rumus Gratis (1×)"` per sesi bos sebelum memakai ramuan.
//! - Relik *Lensa Eliminasi*: `elimination_lens_uses` pakai per sesi bos pada soal MCQ Langkah 2
//!   (otomatis dinonaktifkan pada tantangan interaktif sesuai aturan v2.1.0).
//! - Pada jawaban salah (MCQ maupun tantangan interaktif), varian TIDAK langsung diganti sebelum
//!   pemain mengetuk `"Soal Berikutnya / Coba Lagi"` atau `"Pulih & Coba Lagi"` (anti soft-lock).

use dungeon_core::{
    reducer::Action,
    rng::Rng,
    spellbook::{
        get_active_relic_effects, get_all_spells, get_avatar_perk, get_effective_boss_spell_id,
        get_spells_by_floor, get_topic_content, spell_visual, EnrichedSpell,
    },
    state::create_default_boss_progress_for_floor,
};
use dungeon_data::{content::BossVariant, lessons::LessonPracticeActivity};
use egui::{Color32, Context, Ui};

use crate::{
    app::App,
    audio::SfxKind,
    ui::{
        dialogs::{
            interactive_engines::{self, EngineOutcome, InteractiveEngineUi},
            slider_labs::{self, SliderLabOutcome, SliderLabUi},
        },
        motion::{self, BurstKind, EdgeFlashKind},
        sprites::{self, SpriteMotion, UiIcon},
        symbol_decoder,
        theme::{self, color, PixelBox},
    },
};

/// Durasi animasi serangan/hantaman arena bos (lunge + recoil) dalam detik.
const COMBAT_HIT_ANIM_SECS: f64 = 0.42;

/// Durasi kilat pecah segmen perisai bos (putih/emas -> pudar) dalam detik.
const SEGMENT_SHATTER_SECS: f64 = 0.35;

#[inline]
fn motion_now(ctx: &Context, f: motion::FrameMotionCtx) -> f64 {
    if f.now > 0.0 {
        f.now
    } else {
        ctx.input(|i| i.time)
    }
}

#[inline]
fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// State UI tantangan interaktif aktif di Langkah 2/2 bos.
enum BossInteractiveUi {
    Slider(SliderLabUi),
    Engine(InteractiveEngineUi),
}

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
    /// Notifikasi singkat setelah menggunakan ramuan atau intipan rumus.
    potion_notice: Option<String>,
    /// Perk Alchemist *Mata Grimoire*: 1× intip rumus gratis per sesi bos.
    pub free_peek_used: bool,
    /// Panel intipan rumus aktif terbuka pada fase & percobaan saat ini.
    pub formula_peek_visible: bool,
    /// Sisa pemakaian relik *Lensa Eliminasi* pada sesi pertarungan bos ini.
    pub lens_uses_left: u32,
    /// Indeks opsi MCQ yang dieliminasi pada fase+varian aktif.
    pub eliminated_options: Vec<usize>,
    /// ID simbol yang sedang dibuka pada Dekoder Simbol non-spoiler Langkah 2/2.
    pub active_symbol_id: Option<String>,
    /// Kunci `(phase_num, variant_idx)` untuk tantangan interaktif yang sedang dimuat.
    interactive_key: Option<(u32, usize)>,
    /// State UI stateful untuk tantangan interaktif (`SliderLabUi` / `InteractiveEngineUi`).
    interactive_ui: Option<BossInteractiveUi>,
    /// Hasil percobaan tantangan interaktif aktif (`Some(true)` = lulus fase,
    /// `Some(false)` = gagal — tahan umpan balik & cegah ganti varian sebelum tombol ditekan).
    pub interactive_result: Option<bool>,
    /// Hati habis — tahan transisi ke layar Pingsan agar penjelasan / pesan
    /// terakhir tetap terbaca sebelum pengguna mengetuk "Lihat Hasil (Pingsan)".
    pending_faint: bool,
    /// Hitungan mundur frame untuk menggulir otomatis ke kotak umpan balik.
    scroll_to_feedback_frames: u8,
    /// Hitungan mundur frame untuk menggulir otomatis kembali ke atas saat ganti fase.
    scroll_to_top_frames: u8,
    /// Waktu frame (`egui` time) saat penyelesaian fase/serangan terakhir (animasi 0.42 dtk).
    last_hit_at: Option<f64>,
    /// True bila penyelesaian fase pada `last_hit_at` benar (`HeroLunge` vs Boss `HitRecoil`).
    last_hit_was_correct: bool,
    /// Indeks segmen perisai bos yang baru pecah + stempel waktu pecahnya (kilat 0.35 dtk).
    shattered_segment: Option<(usize, f64)>,
}

impl BossUi {
    pub fn open(app: &mut App, floor_id: u32) -> Self {
        app.motion.reset_combo();
        app.apply(Action::ApplyBossPerksIfFresh { floor_id });
        app.play_sfx(SfxKind::BossAppear);
        let relic_effects = get_active_relic_effects(&app.state.relics);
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
            free_peek_used: false,
            formula_peek_visible: false,
            lens_uses_left: relic_effects.elimination_lens_uses,
            eliminated_options: Vec::new(),
            active_symbol_id: None,
            interactive_key: None,
            interactive_ui: None,
            interactive_result: None,
            pending_faint: false,
            scroll_to_feedback_frames: 0,
            scroll_to_top_frames: 2,
            last_hit_at: None,
            last_hit_was_correct: false,
            shattered_segment: None,
        }
    }

    /// Total ramuan tersedia (`boss_progress.potions + review_memory_potions`).
    pub fn total_available_potions(&self, app: &App) -> u32 {
        let boss_potions = app
            .state
            .boss_progress
            .get(&self.floor_id)
            .map(|p| p.potions)
            .unwrap_or_else(|| create_default_boss_progress_for_floor(self.floor_id).potions);
        boss_potions.saturating_add(app.state.review_memory_potions)
    }

    /// Reset state per-fase/varian (tanpa mereset kuota perk/lensa tingkat sesi bos).
    fn reset_phase_step_state(&mut self) {
        self.selected = None;
        self.spell_cast_ok = false;
        self.spell_error = None;
        self.potion_notice = None;
        self.formula_peek_visible = false;
        self.eliminated_options.clear();
        self.active_symbol_id = None;
        self.interactive_key = None;
        self.interactive_ui = None;
        self.interactive_result = None;
        self.shattered_segment = None;
        self.scroll_to_top_frames = 2;
    }

    /// Picu animasi arena + VFX piksel saat fase bos terselesaikan (MCQ maupun Interaktif).
    fn trigger_phase_resolve_vfx(&mut self, app: &mut App, correct: bool, now: f64) {
        self.last_hit_at = Some(now);
        self.last_hit_was_correct = correct;
        if correct {
            let total_phases = dungeon_data::content::floor_content(self.floor_id)
                .map(|c| c.boss.phases.len())
                .unwrap_or(6);
            let cleared_now = app
                .state
                .boss_progress
                .get(&self.floor_id)
                .map(|p| p.cleared_phases.len())
                .unwrap_or(0);
            let broken_idx = total_phases.saturating_sub(cleared_now.saturating_add(1));
            self.shattered_segment = Some((broken_idx, now));
            app.motion.trigger_burst(BurstKind::HitImpact, None);
            app.motion.trigger_burst(BurstKind::CorrectSpark, None);
            app.motion.record_combo_hit(None);
            app.motion
                .trigger_popup("-1 FASE BOS!", color::GOLD, None);
        } else {
            app.motion.reset_combo();
            app.motion.trigger_burst(BurstKind::WrongSmoke, None);
            app.motion
                .trigger_shake(5.5, 0.28, Some(EdgeFlashKind::HitRed));
        }
    }

    /// Apakah perk Alchemist *Mata Grimoire* (`Intip Rumus Gratis (1×)`) siap dipakai.
    pub fn can_use_free_peek(&self, app: &App) -> bool {
        !self.free_peek_used
            && !self.formula_peek_visible
            && !self.fainted
            && !self.pending_faint
            && self.cleared_phase_pending.is_none()
            && self.selected.is_none()
            && self.interactive_result.is_none()
            && get_avatar_perk(&app.state.avatar_id).free_formula_peek_per_boss > 0
    }

    /// Aktifkan intip rumus gratis Alchemist (1× per sesi bos, tanpa mengurangi ramuan).
    pub fn activate_free_formula_peek(&mut self, app: &mut App) -> bool {
        if !self.can_use_free_peek(app) {
            return false;
        }
        self.free_peek_used = true;
        self.formula_peek_visible = true;
        self.potion_notice =
            Some("Mata Grimoire membuka rumus fase ini gratis (tanpa mengurangi ramuan)!".to_string());
        app.play_sfx(SfxKind::Cast);
        app.motion.trigger_burst(BurstKind::MagicCast, None);
        app.motion
            .trigger_popup("MATA GRIMOIRE!", color::CYAN, None);
        true
    }

    /// Apakah pemain dapat memakai 1 Ramuan Ingatan untuk mengintip rumus fase aktif.
    pub fn can_use_potion_peek(&self, app: &App) -> bool {
        !self.formula_peek_visible
            && !self.fainted
            && !self.pending_faint
            && self.cleared_phase_pending.is_none()
            && self.selected.is_none()
            && self.interactive_result.is_none()
            && !self.can_use_free_peek(app)
            && self.total_available_potions(app) > 0
    }

    /// Pakai 1 Ramuan Ingatan (dari `boss_progress` lalu `review_memory_potions`) untuk mengintip rumus.
    pub fn activate_potion_formula_peek(&mut self, app: &mut App) -> bool {
        if !self.can_use_potion_peek(app) {
            return false;
        }
        let boss_potions_before = app
            .state
            .boss_progress
            .get(&self.floor_id)
            .map(|p| p.potions)
            .unwrap_or_else(|| create_default_boss_progress_for_floor(self.floor_id).potions);
        app.apply(Action::UseBossPotion {
            floor_id: self.floor_id,
        });
        self.formula_peek_visible = true;
        self.potion_notice = Some(if boss_potions_before == 0 {
            "Ramuan Ulasan membuka intipan rumus fase ini!".to_string()
        } else {
            "Ramuan Ingatan membuka intipan rumus fase ini!".to_string()
        });
        app.motion.trigger_burst(BurstKind::GoldCoins, None);
        app.motion
            .trigger_popup("RAMUAN AKTIF!", color::GOLD, None);
        true
    }

    /// Indeks opsi MCQ salah yang belum dieliminasi pada varian aktif.
    fn remaining_wrong_options(&self, variant: &BossVariant) -> Vec<usize> {
        (0..variant.options.len())
            .filter(|&i| i != variant.correct_index && !self.eliminated_options.contains(&i))
            .collect()
    }

    /// Apakah relik *Lensa Eliminasi* dapat dipakai pada Langkah 2/2 non-interaktif.
    /// Otomatis `false` untuk varian `interactive_challenge` sesuai aturan v2.1.0.
    pub fn can_use_elimination_lens(&self, variant: &BossVariant) -> bool {
        self.spell_cast_ok
            && variant.interactive_challenge.is_none()
            && self.lens_uses_left > 0
            && self.selected.is_none()
            && !self.fainted
            && !self.pending_faint
            && self.cleared_phase_pending.is_none()
            && self.remaining_wrong_options(variant).len() >= 2
    }

    /// Eliminasi 1 opsi salah pada soal MCQ Langkah 2/2 (memakai 1 kuota `lens_uses_left`).
    pub fn activate_elimination_lens(
        &mut self,
        app: &mut App,
        variant: &BossVariant,
    ) -> Option<usize> {
        if !self.can_use_elimination_lens(variant) {
            return None;
        }
        let wrong_indices = self.remaining_wrong_options(variant);
        if wrong_indices.len() < 2 {
            return None;
        }
        let pick_pos = (app.rng.next_u64() as usize) % wrong_indices.len();
        let chosen = wrong_indices.get(pick_pos).copied()?;
        self.eliminated_options.push(chosen);
        self.lens_uses_left = self.lens_uses_left.saturating_sub(1);
        app.play_sfx(SfxKind::Cast);
        app.motion.trigger_burst(BurstKind::MagicCast, None);
        app.motion.trigger_popup("LENSA AKTIF!", color::CYAN, None);
        Some(chosen)
    }

    /// Muat atau ambil state UI tantangan interaktif yang dikunci oleh `(phase_num, variant_idx)`.
    fn ensure_interactive_ui(
        &mut self,
        phase_num: u32,
        variant_idx: usize,
        activity: &LessonPracticeActivity,
    ) -> Option<&mut BossInteractiveUi> {
        let key = (phase_num, variant_idx);
        if self.interactive_key != Some(key) || self.interactive_ui.is_none() {
            let next_ui = match activity {
                LessonPracticeActivity::SliderChallenge { .. } => {
                    Some(BossInteractiveUi::Slider(SliderLabUi::from_activity(activity)))
                }
                _ => InteractiveEngineUi::from_activity(activity).map(BossInteractiveUi::Engine),
            };
            self.interactive_key = Some(key);
            self.interactive_ui = next_ui;
        }
        self.interactive_ui.as_mut()
    }

    /// Catat hasil percobaan tantangan interaktif pada Langkah 2/2 (stempel waktu default).
    #[cfg_attr(not(test), allow(dead_code))]
    fn handle_interactive_result(&mut self, app: &mut App, phase_num: u32, passed: bool) {
        self.handle_interactive_result_at(app, phase_num, passed, 0.0);
    }

    /// Catat hasil percobaan tantangan interaktif pada Langkah 2/2 sekaligus memicu VFX & animasi.
    fn handle_interactive_result_at(
        &mut self,
        app: &mut App,
        phase_num: u32,
        passed: bool,
        now: f64,
    ) {
        if self.interactive_result.is_some() || self.pending_faint || self.fainted {
            return;
        }
        self.interactive_result = Some(passed);
        self.potion_notice = None;
        self.scroll_to_feedback_frames = 4;
        if passed {
            self.cleared_phase_pending = Some(phase_num);
            app.play_sfx(SfxKind::BossSegmentBreak);
            self.trigger_phase_resolve_vfx(app, true, now);
        } else {
            // PERBAIKAN SOFT-LOCK: JANGAN panggil AdvanceBossPhaseVariant di sini!
            // Varian tetap dipertahankan sampai pengguna mengetuk tombol
            // "Soal Berikutnya / Coba Lagi" atau "Pulih & Coba Lagi".
            self.hearts = (self.hearts - 1).max(0);
            app.play_sfx(SfxKind::PlayerHit);
            self.trigger_phase_resolve_vfx(app, false, now);
            if self.hearts == 0 {
                self.pending_faint = true;
            }
        }
    }

    /// Catat percobaan mantra pada Langkah 1/2 (stempel waktu default).
    #[cfg_attr(not(test), allow(dead_code))]
    fn cast_spell(&mut self, app: &mut App, spell: &EnrichedSpell, effective_spell_id: &str) {
        self.cast_spell_at(app, spell, effective_spell_id, 0.0);
    }

    /// Catat percobaan mantra pada Langkah 1/2 sekaligus memicu VFX sihir / fizzle.
    fn cast_spell_at(
        &mut self,
        app: &mut App,
        spell: &EnrichedSpell,
        effective_spell_id: &str,
        now: f64,
    ) {
        if self.pending_faint || self.fainted {
            return;
        }
        self.potion_notice = None;
        if spell.id == effective_spell_id {
            self.spell_cast_ok = true;
            self.spell_error = None;
            self.active_symbol_id = None;
            self.scroll_to_top_frames = 2;
            app.play_sfx(SfxKind::SpellCast);
            app.motion.trigger_burst(BurstKind::MagicCast, None);
            app.motion
                .trigger_popup("MANTRA SIAP!", color::PURPLE_LIGHT, None);
        } else {
            self.hearts = (self.hearts - 1).max(0);
            app.play_sfx(SfxKind::Fizzle);
            app.play_sfx(SfxKind::PlayerHit);
            self.trigger_phase_resolve_vfx(app, false, now);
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

    /// Catat jawaban soal varian fase pada Langkah 2/2 (MCQ, stempel waktu default).
    #[cfg_attr(not(test), allow(dead_code))]
    fn submit_phase_answer(
        &mut self,
        app: &mut App,
        phase_num: u32,
        chosen_idx: usize,
        correct_idx: usize,
    ) {
        self.submit_phase_answer_at(app, phase_num, chosen_idx, correct_idx, 0.0);
    }

    /// Catat jawaban soal varian fase pada Langkah 2/2 (MCQ) sekaligus memicu VFX & animasi.
    fn submit_phase_answer_at(
        &mut self,
        app: &mut App,
        phase_num: u32,
        chosen_idx: usize,
        correct_idx: usize,
        now: f64,
    ) {
        if self.selected.is_some()
            || self.eliminated_options.contains(&chosen_idx)
            || self.pending_faint
            || self.fainted
        {
            return;
        }
        self.selected = Some(chosen_idx);
        self.potion_notice = None;
        self.scroll_to_feedback_frames = 4;
        if chosen_idx == correct_idx {
            self.cleared_phase_pending = Some(phase_num);
            app.play_sfx(SfxKind::BossSegmentBreak);
            self.trigger_phase_resolve_vfx(app, true, now);
        } else {
            // PERBAIKAN SOFT-LOCK: JANGAN panggil AdvanceBossPhaseVariant di sini!
            // Varian tetap dipertahankan sampai pengguna mengetuk tombol
            // "Soal Berikutnya / Coba Lagi" atau "Pulih & Coba Lagi".
            self.hearts = (self.hearts - 1).max(0);
            app.play_sfx(SfxKind::PlayerHit);
            self.trigger_phase_resolve_vfx(app, false, now);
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
    let total_potions = progress
        .potions
        .saturating_add(app.state.review_memory_potions);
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
            // Bila pingsan akibat jawaban soal / tantangan interaktif salah, geser varian fase aktif saat pulih.
            if boss.selected.is_some() || boss.interactive_result.is_some() {
                if let Some(p) = active_phase {
                    app.apply(Action::AdvanceBossPhaseVariant {
                        floor_id,
                        phase: p.phase,
                    });
                }
            }
            app.apply(Action::FaintBossFight { floor_id });
            app.motion.reset_combo();
            boss.hearts = 3;
            boss.fainted = false;
            boss.pending_faint = false;
            boss.cleared_phase_pending = None;
            boss.last_hit_at = None;
            boss.last_hit_was_correct = false;
            boss.reset_phase_step_state();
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

    let can_use_potion = total_potions > 0 && boss.hearts < 3;

    if boss.spell_cast_ok {
        let step2_outcome = if let Some(res) = boss.interactive_result {
            Some(res)
        } else if let (Some(sel), Some(var)) = (boss.selected, variant) {
            Some(sel == var.correct_index)
        } else {
            None
        };

        if let Some(correct) = step2_outcome {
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
                    boss.reset_phase_step_state();
                    app.play_sfx(SfxKind::Click);
                }
            } else if theme::pixel_icon_button_full_width(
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
                boss.reset_phase_step_state();
                app.play_sfx(SfxKind::Click);
            }
            return;
        }
    }

    if can_use_potion {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Flask,
            &format!("Gunakan Ramuan (sisa {total_potions})"),
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            let boss_potions_before = progress.potions;
            app.apply(Action::UseBossPotion { floor_id });
            boss.hearts = (boss.hearts + 1).min(3);
            boss.potion_notice = Some(if boss_potions_before == 0 {
                "Ramuan Ulasan memulihkan +1 hati!".to_string()
            } else {
                "Ramuan memulihkan +1 hati!".to_string()
            });
            app.play_sfx(SfxKind::Cast);
            app.motion.trigger_burst(BurstKind::GoldCoins, None);
            app.motion
                .trigger_popup("RAMUAN AKTIF!", color::GOLD, None);
            if !motion::frame_ctx(ui.ctx()).quality.is_minimal() {
                motion::request_active_frame(ui.ctx());
            }
        }
    } else {
        let is_interactive = variant.is_some_and(|v| v.interactive_challenge.is_some());
        let hint = if boss.spell_cast_ok && is_interactive {
            "Langkah 2/2 · Selesaikan tantangan interaktif di atas"
        } else if boss.spell_cast_ok {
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

/// Bilah perisai boss multi-segmen (setiap fase = 1 segmen tajam seperti v2) dengan
/// pulsa halus pada segmen terdepan yang aktif dan kilat pecah emas/putih 0.35 dtk.
fn paint_segmented_boss_bar(
    ui: &mut Ui,
    cleared: usize,
    total_phases: usize,
    shattered: Option<(usize, f64)>,
    f: motion::FrameMotionCtx,
    now: f64,
) {
    let segs = total_phases.max(1);
    let remaining = segs.saturating_sub(cleared);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 22.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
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

            // Pulsa lembut pada segmen terdepan (target fase aktif berikutnya).
            let is_leading = remaining > 0 && idx + 1 == remaining;
            if is_leading && !f.quality.is_minimal() {
                let pulse = ((f.now as f32) * 4.2).sin() * 0.5 + 0.5;
                let glow_a = (45.0 + pulse * 95.0).round().clamp(0.0, 255.0) as u8;
                painter.rect_filled(seg_rect, 0.0, with_alpha(color::GOLD, glow_a / 2));
                painter.rect_stroke(
                    seg_rect,
                    0.0,
                    egui::Stroke::new(1.5, with_alpha(color::GOLD, glow_a)),
                    egui::StrokeKind::Inside,
                );
                motion::request_ambient_frame(ui.ctx());
            }
        } else {
            painter.rect_filled(seg_rect, 0.0, color::DUNGEON);
            // Kilat pecah emas/putih 0.35 dtk pada segmen yang baru saja hancur.
            if !f.quality.is_minimal() {
                if let Some((shat_idx, started_at)) = shattered {
                    if shat_idx == idx {
                        let elapsed = now - started_at;
                        if (0.0..SEGMENT_SHATTER_SECS).contains(&elapsed) {
                            motion::request_active_frame(ui.ctx());
                            let t = motion::clamp01((elapsed / SEGMENT_SHATTER_SECS) as f32);
                            let fade = (1.0 - t) * (1.0 - t);
                            let flash_col = if t < 0.35 { color::CREAM } else { color::GOLD };
                            let flash_a = (245.0 * fade).round().clamp(0.0, 255.0) as u8;
                            painter.rect_filled(seg_rect, 0.0, with_alpha(flash_col, flash_a));
                            let border_a = (255.0 * (1.0 - t)).round().clamp(0.0, 255.0) as u8;
                            painter.rect_stroke(
                                seg_rect,
                                0.0,
                                egui::Stroke::new(1.5, with_alpha(color::CREAM, border_a)),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                }
            }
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

/// Lencana status kompak terukur eksak agar selalu membungkus rapi di 320–360 dp.
fn paint_boss_status_pill(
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

/// Kartu arena boss bertumpuk vertikal (zero overflow di 320–360 dp, termasuk
/// nama boss panjang seperti "Golem Hutan Keputusan" & "Ilusionis Halusinasi Agung").
#[allow(clippy::too_many_arguments)]
fn show_boss_arena(
    app: &App,
    ui: &mut Ui,
    floor: &dungeon_data::roadmap::FloorItem,
    boss: &BossUi,
    cleared: usize,
    total_phases: usize,
    total_potions: u32,
    review_potions: u32,
) {
    let player_name = if app.state.player_name.trim().is_empty() {
        "Petualang"
    } else {
        app.state.player_name.trim()
    };
    let perk = get_avatar_perk(&app.state.avatar_id);
    let relic_effects = get_active_relic_effects(&app.state.relics);
    let is_dlc = boss.floor_id == 7;
    let box_variant = if is_dlc {
        PixelBox::Purple
    } else {
        PixelBox::Red
    };

    let f = motion::frame_ctx(ui.ctx());
    let now = motion_now(ui.ctx(), f);
    let hit_progress = if f.quality.is_minimal() {
        None
    } else {
        boss.last_hit_at.and_then(|t0| {
            let elapsed = now - t0;
            if (0.0..COMBAT_HIT_ANIM_SECS).contains(&elapsed) {
                motion::request_active_frame(ui.ctx());
                Some((elapsed / COMBAT_HIT_ANIM_SECS) as f32)
            } else {
                None
            }
        })
    };
    let boss_hovers = matches!(boss.floor_id, 3 | 7);
    let (hero_motion, boss_motion) = match hit_progress {
        Some(progress) if boss.last_hit_was_correct => (
            SpriteMotion::HeroLunge { progress },
            SpriteMotion::HitRecoil { progress },
        ),
        Some(progress) => (
            SpriteMotion::HitRecoil { progress },
            SpriteMotion::MonsterLunge { progress },
        ),
        None => (
            SpriteMotion::IdleBob { phase: 0.0 },
            if boss_hovers {
                SpriteMotion::HoverFloat { phase: 0.8 }
            } else {
                SpriteMotion::IdleBob { phase: 1.5 }
            },
        ),
    };

    theme::pixel_box(ui, box_variant, |ui| {
        // Header arena: pil kombo beruntun saat kombo >= 2.
        let combo = app.motion.combo_count();
        if combo >= 2 {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                motion::paint_combo_pill(ui, combo, app.motion.combo_pop_scale(f.now), f);
            });
            ui.add_space(4.0);
        }

        // Baris 1: Pemain (Avatar beranimasi clip-safe + Nama + Hati + Total Ramuan)
        ui.horizontal_top(|ui| {
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(2.0, color::GREEN))
                .inner_margin(egui::Margin::symmetric(6, 4))
                .show(ui, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                    if ui.is_rect_visible(rect) {
                        let clip = ui.clip_rect().intersect(rect.expand2(egui::vec2(5.0, 3.0)));
                        let painter = ui.painter().with_clip_rect(clip);
                        sprites::draw_avatar_animated(
                            &painter,
                            rect,
                            &app.state.avatar_id,
                            hero_motion,
                            f,
                        );
                    }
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
                        &format!("Ramuan: {total_potions}"),
                        18.0,
                        if total_potions > 0 {
                            color::CYAN
                        } else {
                            color::MUTED
                        },
                    ));
                });
            });
        });

        // Lencana status perk/relik/DLC/ramuan ulasan (membungkus rapi di 320–360 dp)
        let has_pills = is_dlc
            || review_potions > 0
            || perk.free_formula_peek_per_boss > 0
            || relic_effects.elimination_lens_uses > 0;
        if has_pills {
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(5.0, 4.0);
                if is_dlc {
                    paint_boss_status_pill(
                        ui,
                        UiIcon::Dlc,
                        "L7 DLC",
                        color::PURPLE_BOX_BG,
                        color::PURPLE_LIGHT,
                        color::PURPLE_LIGHT,
                    );
                }
                if review_potions > 0 {
                    paint_boss_status_pill(
                        ui,
                        UiIcon::Flask,
                        &format!("+{review_potions} Ulasan"),
                        color::CYAN_BOX_BG,
                        color::CYAN,
                        color::CYAN,
                    );
                }
                if perk.free_formula_peek_per_boss > 0 {
                    let (label, bg, border, fg) = if boss.free_peek_used {
                        ("Intip 0/1", color::ABYSS, color::PANEL_LIGHT, color::MUTED)
                    } else {
                        ("Intip 1/1", color::CYAN_BOX_BG, color::CYAN, color::CYAN)
                    };
                    paint_boss_status_pill(ui, UiIcon::Eye, label, bg, border, fg);
                }
                if relic_effects.elimination_lens_uses > 0 {
                    let label = format!(
                        "Lensa {}/{}",
                        boss.lens_uses_left, relic_effects.elimination_lens_uses
                    );
                    let (bg, border, fg) = if boss.lens_uses_left > 0 {
                        (color::GOLD_BOX_BG, color::GOLD, color::GOLD)
                    } else {
                        (color::ABYSS, color::PANEL_LIGHT, color::MUTED)
                    };
                    paint_boss_status_pill(ui, UiIcon::Lens, &label, bg, border, fg);
                }
            });
        }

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
            if is_dlc { color::PURPLE_LIGHT } else { color::RED },
        );
        ui.add_space(4.0);

        // Baris 2: Sprite Boss beranimasi (incl. ILLUSIONIST + debu rune arcane L7) + Nama + Gelar
        if is_dlc {
            let banner_w = ui.available_width().max(48.0);
            let banner_rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(banner_w, 64.0));
            if ui.is_rect_visible(banner_rect) {
                motion::paint_arcane_motes(ui.painter(), banner_rect, color::PURPLE_LIGHT, f);
            }
        }
        let boss_sprite = if is_dlc {
            &sprites::ILLUSIONIST
        } else {
            sprites::monster_sprite(&floor.boss.sprite_type)
        };
        let boss_sprite_color = if is_dlc {
            color::PURPLE_LIGHT
        } else {
            color::RED
        };
        ui.horizontal_top(|ui| {
            egui::Frame::default()
                .fill(color::ABYSS)
                .stroke(egui::Stroke::new(
                    2.0,
                    if is_dlc { color::PURPLE_LIGHT } else { color::GOLD },
                ))
                .inner_margin(egui::Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(48.0, 48.0), egui::Sense::hover());
                    if ui.is_rect_visible(rect) {
                        let clip = ui.clip_rect().intersect(rect.expand2(egui::vec2(6.0, 4.0)));
                        let painter = ui.painter().with_clip_rect(clip);
                        sprites::draw_animated(
                            &painter,
                            rect,
                            boss_sprite,
                            boss_sprite_color,
                            boss_motion,
                            f,
                        );
                    }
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
        let effective_cleared = cleared
            .saturating_add(usize::from(boss.cleared_phase_pending.is_some()))
            .min(total_phases);
        paint_segmented_boss_bar(
            ui,
            effective_cleared,
            total_phases,
            boss.shattered_segment,
            f,
            now,
        );
    });
}

/// Tombol & panel intipan rumus Grimoire (perk Alchemist gratis 1× sebelum memakai ramuan).
fn show_formula_peek_panel(
    app: &mut App,
    ui: &mut Ui,
    boss: &mut BossUi,
    effective_spell_id: &str,
    total_potions: u32,
) {
    if boss.can_use_free_peek(app) {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Eye,
            "Intip Rumus Gratis (1×)",
            color::CYAN_BOX_BG,
            color::CYAN,
        )
        .clicked()
        {
            if boss.activate_free_formula_peek(app)
                && !motion::frame_ctx(ui.ctx()).quality.is_minimal()
            {
                motion::request_active_frame(ui.ctx());
            }
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    } else if boss.can_use_potion_peek(app) {
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Flask,
            &format!("Intip Rumus (1 Ramuan · sisa {total_potions})"),
            color::PANEL_INNER,
            color::CYAN,
        )
        .clicked()
        {
            if boss.activate_potion_formula_peek(app)
                && !motion::frame_ctx(ui.ctx()).quality.is_minimal()
            {
                motion::request_active_frame(ui.ctx());
            }
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
    }

    if boss.formula_peek_visible {
        if let Some(spell) = find_spell(effective_spell_id) {
            let topic_content = get_topic_content(&spell.roadmap_topic_id);
            theme::pixel_box(ui, PixelBox::Cyan, |ui| {
                sprites::icon_pixel_label(
                    ui,
                    UiIcon::Eye,
                    "INTIPAN RUMUS GRIMOIRE",
                    9.5,
                    color::CYAN,
                );
                ui.add_space(3.0);
                if boss.spell_cast_ok {
                    ui.add(
                        egui::Label::new(theme::vt_text(&spell.name, 19.0, color::GOLD)).wrap(),
                    );
                    ui.add_space(2.0);
                }
                for formula in &spell.formulas {
                    ui.add(
                        egui::Label::new(theme::mono_text(
                            &format!("• {formula}"),
                            13.0,
                            color::CREAM,
                        ))
                        .wrap(),
                    );
                }
                if let Some(tc) = topic_content {
                    if !tc.topic.scroll.worked_example.trim().is_empty() {
                        ui.add_space(4.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("Contoh: {}", tc.topic.scroll.worked_example),
                                18.0,
                                color::CYAN,
                            ))
                            .wrap(),
                        );
                    }
                    if boss.spell_cast_ok && !tc.topic.scroll.common_mistake.trim().is_empty() {
                        ui.add_space(3.0);
                        ui.add(
                            egui::Label::new(theme::vt_text(
                                &format!("Waspada: {}", tc.topic.scroll.common_mistake),
                                18.0,
                                color::MUTED,
                            ))
                            .wrap(),
                        );
                    }
                }
            });
            ui.add_space(6.0);
        }
    }
}

/// Kotak umpan balik akhir Langkah 2/2 (dipakai bersama oleh MCQ & Tantangan Interaktif).
#[allow(clippy::too_many_arguments)]
fn show_step2_feedback_and_heal(
    app: &mut App,
    ui: &mut Ui,
    boss: &mut BossUi,
    floor_id: u32,
    correct: bool,
    explanation: &str,
    boss_potions: u32,
    total_potions: u32,
    is_interactive: bool,
) {
    let fb_title = if correct {
        "Benar! Segmen perisai boss pecah!"
    } else if boss.pending_faint || boss.hearts == 0 {
        "Salah — hati habis! Pelajari penjelasannya sebelum melihat hasil:"
    } else if is_interactive {
        "Belum tepat — varian tantangan akan berganti saat mencoba lagi."
    } else {
        "Salah — varian soal akan berganti saat mencoba lagi."
    };
    ui.add_space(6.0);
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
            if !explanation.trim().is_empty() {
                ui.add_space(2.0);
                ui.add(egui::Label::new(theme::vt_text(explanation, 18.5, color::CREAM)).wrap());
            }
        },
    );
    if !correct && total_potions > 0 && boss.hearts < 3 && !boss.pending_faint {
        ui.add_space(6.0);
        if theme::pixel_icon_button_full_width(
            ui,
            UiIcon::Flask,
            &format!("Gunakan Ramuan (sisa {total_potions})"),
            color::GREEN_DARK,
            color::CREAM,
        )
        .clicked()
        {
            app.apply(Action::UseBossPotion { floor_id });
            boss.hearts = (boss.hearts + 1).min(3);
            boss.potion_notice = Some(if boss_potions == 0 {
                "Ramuan Ulasan memulihkan +1 hati!".to_string()
            } else {
                "Ramuan memulihkan +1 hati!".to_string()
            });
            app.play_sfx(SfxKind::Cast);
            app.motion.trigger_burst(BurstKind::GoldCoins, None);
            app.motion
                .trigger_popup("RAMUAN AKTIF!", color::GOLD, None);
            if !motion::frame_ctx(ui.ctx()).quality.is_minimal() {
                motion::request_active_frame(ui.ctx());
            }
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
    let review_potions = app.state.review_memory_potions;
    let total_potions = progress.potions.saturating_add(review_potions);
    let total_phases = content.boss.phases.len();
    let cleared = progress.cleared_phases.len();

    show_boss_arena(
        app,
        ui,
        floor,
        boss,
        cleared,
        total_phases,
        total_potions,
        review_potions,
    );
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
        show_formula_peek_panel(app, ui, boss, &effective_spell_id, total_potions);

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
                let f = motion::frame_ctx(ui.ctx());
                let now = motion_now(ui.ctx(), f);
                boss.cast_spell_at(app, spell, &effective_spell_id, now);
                if !f.quality.is_minimal() {
                    motion::request_active_frame(ui.ctx());
                }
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
        // Sub-langkah 2: Dekoder Simbol non-spoiler (`allow_topic_jump = false`)
        // tepat di bawah kartu skenario agar pemain dapat mengecek arti notasi tanpa
        // keluar dari pertarungan bos atau membuka scroll topik.
        let sym_salt = format!("boss_sym_{}_{}_{}", boss.floor_id, phase.phase, variant_idx);
        let sym_texts = [variant.scenario.as_str()];
        let sym_top = ui.cursor().top();
        let sym_out = symbol_decoder::show_symbol_chip_bar(
            ui,
            &sym_salt,
            &sym_texts,
            &mut boss.active_symbol_id,
            app.state.learning_mode,
            false,
        );
        if sym_out.toggled_symbol {
            app.play_sfx(SfxKind::Click);
            ui.ctx().request_repaint();
        }
        if ui.cursor().top() > sym_top {
            ui.add_space(6.0);
        }

        // Sub-langkah 2: mantra aktif → selesaikan tantangan interaktif ATAU jawab soal MCQ.
        if let Some(spell) = find_spell(&effective_spell_id) {
            theme::pixel_box(ui, PixelBox::Gold, |ui| {
                sprites::icon_label(
                    ui,
                    UiIcon::Sparkle,
                    &format!("Mantra Aktif: {}", spell.name),
                    19.0,
                    color::GOLD,
                );
                if let Some(vis) = spell_visual(&spell.id) {
                    ui.add(
                        egui::Label::new(theme::mono_text(vis.rune_symbol, 12.5, color::CYAN))
                            .wrap(),
                    );
                }
            });
            ui.add_space(4.0);
        }

        show_formula_peek_panel(app, ui, boss, &effective_spell_id, total_potions);

        if let Some(activity) = variant.interactive_challenge.as_deref() {
            sprites::icon_label(
                ui,
                UiIcon::Sword,
                "Langkah 2/2 — Selesaikan tantangan interaktif:",
                19.0,
                color::CYAN,
            );
            if boss.lens_uses_left > 0 && boss.interactive_result.is_none() {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(theme::vt_text(
                        "Lensa Eliminasi dinonaktifkan pada tantangan interaktif.",
                        17.0,
                        color::MUTED,
                    ))
                    .wrap(),
                );
            }
            ui.add_space(4.0);

            let allow_interaction = boss.interactive_result.is_none() && !boss.pending_faint;
            let keep_bright = allow_interaction || boss.interactive_result == Some(true);
            let mut passed_now = false;
            let mut failed_now = false;

            if let Some(interactive) =
                boss.ensure_interactive_ui(phase.phase, variant_idx, activity)
            {
                ui.add_enabled_ui(keep_bright, |ui| match interactive {
                    BossInteractiveUi::Slider(lab_ui) => {
                        match slider_labs::show_slider_lab_challenge(ui, lab_ui, activity, true) {
                            SliderLabOutcome::Passed => passed_now = true,
                            SliderLabOutcome::FailedAttempt => failed_now = true,
                            SliderLabOutcome::Pending | SliderLabOutcome::Revealed => {}
                        }
                    }
                    BossInteractiveUi::Engine(engine_ui) => {
                        match interactive_engines::show_interactive_engine(
                            ui, engine_ui, activity, true,
                        ) {
                            EngineOutcome::Passed => passed_now = true,
                            EngineOutcome::FailedAttempt => failed_now = true,
                            EngineOutcome::Pending | EngineOutcome::Revealed => {}
                        }
                    }
                });
            }

            if allow_interaction && (passed_now || failed_now) {
                let f = motion::frame_ctx(ui.ctx());
                let now = motion_now(ui.ctx(), f);
                boss.handle_interactive_result_at(app, phase.phase, passed_now, now);
                if !f.quality.is_minimal() {
                    motion::request_active_frame(ui.ctx());
                }
                ui.ctx().request_repaint();
            }

            if let Some(passed) = boss.interactive_result {
                show_step2_feedback_and_heal(
                    app,
                    ui,
                    boss,
                    floor_id,
                    passed,
                    &variant.explanation,
                    progress.potions,
                    total_potions,
                    true,
                );
            }
        } else {
            sprites::icon_label(
                ui,
                UiIcon::Sword,
                "Langkah 2/2 — Pilih jawaban yang benar:",
                19.0,
                color::CYAN,
            );
            ui.add_space(4.0);

            if boss.can_use_elimination_lens(variant) {
                if theme::pixel_icon_button_full_width(
                    ui,
                    UiIcon::Lens,
                    &format!("Lensa Eliminasi (sisa {})", boss.lens_uses_left),
                    color::GOLD_BOX_BG,
                    color::GOLD,
                )
                .clicked()
                {
                    if boss.activate_elimination_lens(app, variant).is_some()
                        && !motion::frame_ctx(ui.ctx()).quality.is_minimal()
                    {
                        motion::request_active_frame(ui.ctx());
                    }
                    ui.ctx().request_repaint();
                }
                ui.add_space(4.0);
            }

            let already_selected = boss.selected;
            for (i, opt) in variant.options.iter().enumerate() {
                let letter = (b'A' + (i.min(25) as u8)) as char;
                if boss.eliminated_options.contains(&i) {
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
                                            &format!("{letter}. {opt} [Dieliminasi]"),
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
                let label = format!("{letter}. {opt}");
                if theme::pixel_button_full_width(ui, &label, bg, color::CREAM).clicked()
                    && already_selected.is_none()
                    && !boss.pending_faint
                {
                    let f = motion::frame_ctx(ui.ctx());
                    let now = motion_now(ui.ctx(), f);
                    boss.submit_phase_answer_at(app, phase.phase, i, variant.correct_index, now);
                    if !f.quality.is_minimal() {
                        motion::request_active_frame(ui.ctx());
                    }
                    ui.ctx().request_repaint();
                }
                ui.add_space(4.0);
            }

            if let Some(i) = boss.selected {
                let correct = i == variant.correct_index;
                show_step2_feedback_and_heal(
                    app,
                    ui,
                    boss,
                    floor_id,
                    correct,
                    &variant.explanation,
                    progress.potions,
                    total_potions,
                    false,
                );
            }
        }
    }

    if total_potions == 0 {
        ui.add_space(4.0);
        ui.label(theme::vt_text("Ramuan habis.", 17.5, color::MUTED));
    }
}

/// Layar hadiah boss (+300 XP, lencana, relik).
fn show_boss_reward(app: &mut App, ui: &mut Ui, boss: &mut BossUi) {
    let floor = dungeon_data::roadmap::floor(boss.floor_id);
    let f = motion::frame_ctx(ui.ctx());
    theme::pixel_box(ui, PixelBox::Gold, |ui| {
        // Panggung kemenangan bos 16-bit: Pahlawan melompat gembira + mahkota emas.
        let stage_w = ui.available_width().max(140.0);
        let (stage_rect, _) =
            ui.allocate_exact_size(egui::vec2(stage_w, 60.0), egui::Sense::hover());
        if ui.is_rect_visible(stage_rect) {
            let clip = ui.clip_rect().intersect(stage_rect);
            let painter = ui.painter().with_clip_rect(clip);
            let avatar_rect = egui::Rect::from_center_size(
                egui::pos2(stage_rect.center().x - 26.0, stage_rect.center().y + 3.0),
                egui::Vec2::splat(44.0),
            );
            let crown_rect = egui::Rect::from_center_size(
                egui::pos2(stage_rect.center().x + 26.0, stage_rect.center().y + 2.0),
                egui::Vec2::splat(36.0),
            );
            sprites::draw_avatar_animated(
                &painter,
                avatar_rect,
                &app.state.avatar_id,
                SpriteMotion::CelebrateHop { phase: 0.0 },
                f,
            );
            sprites::draw_ui_icon(&painter, crown_rect, UiIcon::Crown, color::GOLD);
        }
        ui.add_space(4.0);
        sprites::icon_pixel_label(ui, UiIcon::Crown, "BOSS DIKALAHKAN!", 13.0, color::GOLD);
        ui.add_space(6.0);
        if let Some(xp) = app.boss_reward {
            ui.label(theme::vt_text(&format!("+{xp} XP"), 26.0, color::GREEN));
        }
        if let Some(fl) = floor {
            ui.add_space(4.0);
            sprites::icon_label(
                ui,
                UiIcon::Shield,
                &format!("Lencana: {}", fl.boss.badge.name),
                19.5,
                color::CYAN,
            );
            sprites::icon_label(
                ui,
                UiIcon::Trophy,
                &format!("Relik: {}", fl.boss.relic.name),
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
        let card_rect = ui.min_rect();
        if ui.is_rect_visible(card_rect) {
            motion::paint_celebration_stars(ui.painter(), card_rect, f);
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
        for floor_id in dungeon_core::spellbook::SPELLBOOK_FLOORS {
            let fc = dungeon_data::content::floor_content(floor_id)
                .expect("floor content 1..=5 & 7 exists");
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

    #[test]
    fn boss7_perks_alchemist_free_peek_review_potions_and_lens_rules() {
        let ctx = Context::default();
        theme::install_theme(&ctx);

        // 1. Tinker + relic-boss-1 (+1) + 2 review_memory_potions di Bos 7 (base 3 → 3+1+1=5 boss + 2 review = 7).
        let mut tinker_app = App::new();
        tinker_app.state.avatar_id = "tinker".to_string();
        tinker_app.state.relics = vec!["relic-boss-1".to_string()];
        tinker_app.state.review_memory_potions = 2;
        let tinker_boss = BossUi::open(&mut tinker_app, 7);
        let fp7 = tinker_app
            .state
            .boss_progress
            .get(&7)
            .expect("floor 7 boss progress exists");
        assert_eq!(fp7.perks_applied, Some(true));
        assert_eq!(
            fp7.potions, 5,
            "Floor 7 base 3 + Tinker 1 + relic-boss-1 1 = 5 boss potions"
        );
        assert_eq!(
            tinker_boss.total_available_potions(&tinker_app),
            7,
            "Total potions must include review_memory_potions (5 + 2)"
        );
        assert!(
            !tinker_boss.can_use_free_peek(&tinker_app),
            "Tinker must not get Alchemist free formula peek"
        );

        // 2. Alchemist + 2 lens relics (`relic-boss-2` + `relic-boss-7`) + 1 review potion di Bos 7.
        let mut app = App::new();
        app.set_safe_insets(28.0, 20.0);
        app.state.avatar_id = "alchemist".to_string();
        app.state.relics = vec!["relic-boss-2".to_string(), "relic-boss-7".to_string()];
        app.state.review_memory_potions = 1;
        let mut boss = BossUi::open(&mut app, 7);
        assert_eq!(boss.lens_uses_left, 2);
        let potions_before_peek = boss.total_available_potions(&app);
        assert_eq!(potions_before_peek, 4, "Floor 7 base 3 + 1 review potion");

        // Render Langkah 1 Bos 7 pada 320 dp & 360 dp — tampilkan nama Bos 7 & "Intip Rumus Gratis (1×)".
        for width in [320.0_f32, 360.0_f32] {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 960.0),
                )),
                ..Default::default()
            };
            let mut texts = Vec::new();
            for _ in 0..2 {
                let mut out = ctx.run_ui(input.clone(), |ui| {
                    assert!(show_boss(&mut app, ui.ctx(), &mut boss));
                });
                out.textures_delta.clear();
                texts = assert_boss_no_overflow(
                    &out.shapes,
                    width,
                    &format!("boss7 step1 alchemist {width}dp"),
                );
            }
            assert!(
                texts.iter().any(|t| t.contains("Ilusionis Halusinasi Agung")),
                "Boss 7 must render full name; got {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t.contains("Intip Rumus Gratis (1×)")),
                "Alchemist must see free formula peek button before spending potions; got {texts:?}"
            );
            assert!(
                texts.iter().any(|t| t.contains("Ramuan: 4")),
                "Arena must display combined boss + review potions; got {texts:?}"
            );
        }

        // Aktifkan Intip Rumus Gratis (1×) — tidak mengurangi ramuan dan hanya berlaku 1×.
        assert!(boss.activate_free_formula_peek(&mut app));
        assert!(boss.free_peek_used);
        assert!(boss.formula_peek_visible);
        assert_eq!(
            boss.total_available_potions(&app),
            potions_before_peek,
            "Alchemist free peek must NOT spend any potion"
        );
        assert!(!boss.can_use_free_peek(&app));

        // Masuk ke Langkah 2 Fase 1 (MCQ non-interaktif) → Lensa Eliminasi aktif!
        let fc7 = dungeon_data::content::floor_content(7).expect("floor 7 dlc content");
        assert_eq!(fc7.boss.phases.len(), 5);
        let p1_v0 = &fc7.boss.phases[0].variants[0];
        assert!(p1_v0.interactive_challenge.is_none());
        boss.spell_cast_ok = true;
        assert!(boss.can_use_elimination_lens(p1_v0));

        let elim1 = boss
            .activate_elimination_lens(&mut app, p1_v0)
            .expect("first elimination succeeds");
        assert_ne!(elim1, p1_v0.correct_index);
        assert_eq!(boss.lens_uses_left, 1);

        // Menjawab opsi yang dieliminasi harus ditolak.
        boss.submit_phase_answer(&mut app, 1, elim1, p1_v0.correct_index);
        assert_eq!(boss.selected, None);

        // Render Langkah 2 MCQ dengan intipan rumus + opsi tereliminasi di 320 dp.
        let input320_tall = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(320.0, 2400.0),
            )),
            ..Default::default()
        };
        let mut texts = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(input320_tall.clone(), |ui| {
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            texts = assert_boss_no_overflow(&out.shapes, 320.0, "boss7 p1 mcq peek+lens 320dp");
        }
        assert!(
            texts.iter().any(|t| t.contains("INTIPAN RUMUS GRIMOIRE")),
            "formula peek header missing; got {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("[Dieliminasi]")),
            "eliminated tag missing; got {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("Lensa Eliminasi (sisa 1)")),
            "remaining lens button missing; got {texts:?}"
        );

        // Pada Fase 2 (tantangan interaktif `llmSampling`), Lensa Eliminasi WAJIB nonaktif!
        let p2_v0 = &fc7.boss.phases[1].variants[0];
        assert!(p2_v0.interactive_challenge.is_some());
        assert!(
            !boss.can_use_elimination_lens(p2_v0),
            "Elimination Lens must be disabled on interactive boss challenges"
        );
    }

    #[test]
    fn all_30_interactive_boss_challenges_render_and_handle_pass_fail_without_soft_lock() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let input320 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(320.0, 960.0),
            )),
            ..Default::default()
        };

        let mut interactive_count = 0usize;
        for floor_id in dungeon_core::spellbook::SPELLBOOK_FLOORS {
            let fc = dungeon_data::content::floor_content(floor_id).expect("floor content");
            for phase in &fc.boss.phases {
                for (variant_idx, variant) in phase.variants.iter().enumerate() {
                    if variant.interactive_challenge.is_none() {
                        continue;
                    }
                    interactive_count += 1;

                    let mut app = App::new();
                    app.set_safe_insets(28.0, 20.0);
                    let mut boss = BossUi::open(&mut app, floor_id);
                    // Arahkan progres tepat ke `(phase.phase, variant_idx)`.
                    if let Some(fp) = app.state.boss_progress.get_mut(&floor_id) {
                        fp.cleared_phases = (1..phase.phase).collect();
                        fp.last_variant_by_phase
                            .insert(phase.phase, variant_idx as u8);
                    }
                    boss.spell_cast_ok = true;

                    for _ in 0..2 {
                        let mut out = ctx.run_ui(input320.clone(), |ui| {
                            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
                        });
                        out.textures_delta.clear();
                        assert_boss_no_overflow(
                            &out.shapes,
                            320.0,
                            &format!(
                                "boss L{floor_id} P{}V{variant_idx} interactive 320dp",
                                phase.phase
                            ),
                        );
                    }
                    assert!(
                        boss.interactive_ui.is_some(),
                        "boss L{floor_id} P{}V{variant_idx} must mount interactive UI state",
                        phase.phase
                    );
                }
            }
        }
        assert_eq!(
            interactive_count, 30,
            "must cover all 30 interactive boss challenges across Floors 1-5 & 7"
        );

        // Uji siklus lengkap FailedAttempt → tidak ganti varian prematur → pending_faint & Passed di Bos 7 Fase 2!
        let mut app = App::new();
        app.set_safe_insets(28.0, 20.0);
        let mut boss = BossUi::open(&mut app, 7);
        app.apply(Action::CompleteBossPhase {
            floor_id: 7,
            phase: 1,
        });
        boss.spell_cast_ok = true;
        boss.hearts = 2;

        // Gagal percobaan interaktif → -1 hati, varian TETAP di 0, footer "Soal Berikutnya / Coba Lagi".
        boss.handle_interactive_result(&mut app, 2, false);
        assert_eq!(boss.hearts, 1);
        assert_eq!(boss.interactive_result, Some(false));
        assert!(!boss.pending_faint);
        let v_after_fail = app
            .state
            .boss_progress
            .get(&7)
            .and_then(|p| p.last_variant_by_phase.get(&2))
            .copied()
            .unwrap_or(0);
        assert_eq!(
            v_after_fail, 0,
            "interactive fail must NOT advance variant until retry button clicked"
        );
        let mut texts = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(input320.clone(), |ui| {
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            texts = assert_boss_no_overflow(&out.shapes, 320.0, "boss7 p2 interactive fail");
        }
        assert!(texts.iter().any(|t| t.contains("Soal Berikutnya / Coba Lagi")));

        // Gagal pada hati terakhir → pending_faint = true, footer "Lihat Hasil (Pingsan)".
        boss.reset_phase_step_state();
        boss.spell_cast_ok = true;
        boss.hearts = 1;
        boss.handle_interactive_result(&mut app, 2, false);
        assert_eq!(boss.hearts, 0);
        assert!(boss.pending_faint);
        assert!(!boss.fainted);
        let mut texts = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(input320.clone(), |ui| {
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            texts =
                assert_boss_no_overflow(&out.shapes, 320.0, "boss7 p2 interactive pending_faint");
        }
        assert!(texts.iter().any(|t| t.contains("Lihat Hasil (Pingsan)")));

        // Lulus tantangan interaktif → cleared_phase_pending = Some(2), footer "Lanjut ke Fase Berikutnya".
        boss.pending_faint = false;
        boss.hearts = 3;
        boss.reset_phase_step_state();
        boss.spell_cast_ok = true;
        boss.handle_interactive_result(&mut app, 2, true);
        assert_eq!(boss.interactive_result, Some(true));
        assert_eq!(boss.cleared_phase_pending, Some(2));
        let mut texts = Vec::new();
        for _ in 0..2 {
            let mut out = ctx.run_ui(input320.clone(), |ui| {
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            texts = assert_boss_no_overflow(&out.shapes, 320.0, "boss7 p2 interactive pass");
        }
        assert!(texts.iter().any(|t| t.contains("Lanjut ke Fase Berikutnya")));
    }

    #[test]
    fn boss_motion_vfx_shatter_combo_and_minimal_quality_render_cleanly() {
        use dungeon_core::state::PerformanceMode;

        let ctx = Context::default();
        theme::install_theme(&ctx);
        let mut app = App::new();
        app.set_safe_insets(28.0, 20.0);
        app.state.avatar_id = "alchemist".to_string();
        app.state.relics = vec!["relic-boss-2".to_string()];

        // Combo lama harus di-reset saat membuka boss baru.
        app.motion.record_combo_hit(None);
        app.motion.record_combo_hit(None);
        assert_eq!(app.motion.combo_count(), 2);

        let mut boss = BossUi::open(&mut app, 7);
        assert_eq!(app.motion.combo_count(), 0);
        assert!(boss.last_hit_at.is_none());
        assert!(boss.shattered_segment.is_none());

        let make_input = |h: f32, time: f64| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, h),
            )),
            time: Some(time),
            ..Default::default()
        };
        let mut warm = ctx.run_ui(make_input(780.0, 1.0), |ui| {
            let _ = app
                .motion
                .begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
        });
        warm.textures_delta.clear();

        // Alchemist Free Formula Peek -> MagicCast + "MATA GRIMOIRE!"
        assert!(boss.activate_free_formula_peek(&mut app));
        assert!(app.motion.particle_count() > 0);
        assert!(app.motion.popup_count() > 0);

        // Spell cast benar (Langkah 1 -> 2) -> MagicCast + "MANTRA SIAP!"
        let Some(fc7) = dungeon_data::content::floor_content(7) else {
            panic!("floor 7 content must exist");
        };
        let p1 = &fc7.boss.phases[0];
        let p1_v0 = &p1.variants[0];
        let eff = get_effective_boss_spell_id(p1, Some(p1_v0));
        let Some(right_spell) = candidate_spells_for_boss_phase(7, &eff)
            .into_iter()
            .find(|s| s.id == eff)
        else {
            panic!("effective spell must be in candidates");
        };
        let popups_before_cast = app.motion.popup_count();
        boss.cast_spell_at(&mut app, &right_spell, &eff, 1.0);
        assert!(boss.spell_cast_ok);
        assert!(app.motion.popup_count() > popups_before_cast);

        // Elimination Lens -> MagicCast + "LENSA AKTIF!"
        let popups_before_lens = app.motion.popup_count();
        assert!(boss.activate_elimination_lens(&mut app, p1_v0).is_some());
        assert!(app.motion.popup_count() > popups_before_lens);

        // Phase 1 MCQ benar -> kombo 1, shattered_segment Some((4, 1.0)), HitImpact+CorrectSpark.
        boss.submit_phase_answer_at(&mut app, p1.phase, p1_v0.correct_index, p1_v0.correct_index, 1.0);
        assert_eq!(app.motion.combo_count(), 1);
        assert!(boss.last_hit_was_correct);
        assert_eq!(boss.shattered_segment, Some((4, 1.0)));

        // Render di tengah animasi lunge (0.42s) & kilat pecah segmen (0.35s) di 360x780 & 360x640.
        for height in [780.0_f32, 640.0_f32] {
            let mut out = ctx.run_ui(make_input(height, 1.12), |ui| {
                let _ = app
                    .motion
                    .begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
                assert!(show_boss(&mut app, ui.ctx(), &mut boss));
            });
            out.textures_delta.clear();
            assert_boss_no_overflow(
                &out.shapes,
                360.0,
                &format!("boss7 shatter+lunge 360x{height}"),
            );
        }

        // Selesaikan fase 1 -> lanjut fase 2 (Interaktif) benar -> kombo 2x & pil kombo tampil!
        app.apply(Action::CompleteBossPhase {
            floor_id: 7,
            phase: 1,
        });
        boss.cleared_phase_pending = None;
        boss.reset_phase_step_state();
        boss.spell_cast_ok = true;
        boss.handle_interactive_result_at(&mut app, 2, true, 2.0);
        assert_eq!(app.motion.combo_count(), 2);
        assert_eq!(boss.shattered_segment, Some((3, 2.0)));

        let mut out = ctx.run_ui(make_input(780.0, 2.10), |ui| {
            let _ = app
                .motion
                .begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
        });
        out.textures_delta.clear();
        let texts = assert_boss_no_overflow(&out.shapes, 360.0, "boss7 interactive combo 360x780");
        assert!(
            texts.iter().any(|t| t.contains("KOMBO 2x!")),
            "boss arena must display combo pill at combo >= 2; got {texts:?}"
        );

        // Jawaban salah -> reset combo + shake + smoke.
        boss.cleared_phase_pending = None;
        boss.reset_phase_step_state();
        boss.spell_cast_ok = true;
        boss.handle_interactive_result_at(&mut app, 2, false, 3.0);
        assert_eq!(app.motion.combo_count(), 0);
        assert!(!boss.last_hit_was_correct);

        // Ramuan Ingatan (potion formula peek) -> GoldCoins + "RAMUAN AKTIF!"
        boss.reset_phase_step_state();
        let popups_before_potion = app.motion.popup_count();
        assert!(boss.activate_potion_formula_peek(&mut app));
        assert!(app.motion.popup_count() > popups_before_potion);

        // Boss 3 Hydra (HoverFloat) + Boss 7 Victory screen pada Balanced & Minimal di 360x780 & 360x640.
        let mut boss3 = BossUi::open(&mut app, 3);
        let mut out = ctx.run_ui(make_input(640.0, 3.5), |ui| {
            let _ = app
                .motion
                .begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            assert!(show_boss(&mut app, ui.ctx(), &mut boss3));
        });
        out.textures_delta.clear();
        assert_boss_no_overflow(&out.shapes, 360.0, "boss3 hydra hover 360x640");

        boss.defeated = true;
        app.boss_reward = Some(300);
        for (reduce_motion, label) in [(false, "balanced"), (true, "minimal")] {
            for height in [780.0_f32, 640.0_f32] {
                let mut out = ctx.run_ui(make_input(height, 4.0), |ui| {
                    let _ = app
                        .motion
                        .begin_frame(ui.ctx(), 1, reduce_motion, PerformanceMode::Auto);
                    assert!(show_boss(&mut app, ui.ctx(), &mut boss));
                });
                out.textures_delta.clear();
                assert_boss_no_overflow(
                    &out.shapes,
                    360.0,
                    &format!("boss7 victory {label} 360x{height}"),
                );
            }
        }
        assert_eq!(app.motion.particle_count(), 0);
        assert_eq!(app.motion.popup_count(), 0);
    }

    #[test]
    fn boss_symbol_decoder_step2_is_non_spoiler_and_resets_cleanly() {
        use dungeon_core::{pedagogy::detect_symbols_in_texts, state::LearningMode};

        let ctx = Context::default();
        theme::install_theme(&ctx);
        let mut app = App::new();
        app.set_safe_insets(28.0, 20.0);

        // Lantai 1 Fase 3 Varian A memuat simbol `H0`, `p-value`, `α` di skenario.
        let mut boss = BossUi::open(&mut app, 1);
        assert!(boss.active_symbol_id.is_none());
        if let Some(fp) = app.state.boss_progress.get_mut(&1) {
            fp.cleared_phases = vec![1, 2];
            fp.last_variant_by_phase.insert(3, 0);
        }

        let fc1 = dungeon_data::content::floor_content(1).expect("floor 1 content");
        let p3_v0 = &fc1.boss.phases[2].variants[0];
        let detected = detect_symbols_in_texts([p3_v0.scenario.as_str()]);
        assert!(
            !detected.is_empty(),
            "Floor 1 Phase 3 scenario must contain detectable symbols"
        );
        let first_sym_id = detected[0].id.clone();

        // 1. Langkah 1 (`spell_cast_ok == false`): Dekoder Simbol belum tampil agar tidak membocorkan mantra.
        app.state.learning_mode = LearningMode::Standard;
        let step1_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 900.0),
            )),
            ..Default::default()
        };
        let mut step1_out = ctx.run_ui(step1_input, |ui| {
            assert!(show_boss(&mut app, ui.ctx(), &mut boss));
        });
        step1_out.textures_delta.clear();
        let step1_texts = assert_boss_no_overflow(&step1_out.shapes, 360.0, "boss L1 P3 step1");
        assert!(
            !step1_texts.iter().any(|t| t.contains("DEKODER SIMBOL")),
            "Step 1 must not show Symbol Decoder before spell is cast"
        );

        // 2. Langkah 2 (`spell_cast_ok == true`): Dekoder Simbol aktif, non-spoiler (`allow_topic_jump = false`), 0 overflow.
        boss.spell_cast_ok = true;
        boss.active_symbol_id = Some(first_sym_id);

        for mode in LearningMode::ALL {
            app.state.learning_mode = mode;
            for (width, height) in [(360.0_f32, 780.0_f32), (360.0, 640.0), (320.0, 1200.0)] {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, height),
                    )),
                    ..Default::default()
                };
                let mut texts = Vec::new();
                for _ in 0..2 {
                    let mut out = ctx.run_ui(input.clone(), |ui| {
                        assert!(show_boss(&mut app, ui.ctx(), &mut boss));
                    });
                    out.textures_delta.clear();
                    texts = assert_boss_no_overflow(
                        &out.shapes,
                        width,
                        &format!("boss sym_decoder {mode:?} {width}x{height}"),
                    );
                }
                assert!(
                    !texts.iter().any(|t| t.contains("Pelajari T")),
                    "Boss Symbol Decoder must NEVER render Pelajari T* topic jump buttons ({mode:?}): {texts:?}"
                );
                if matches!(mode, LearningMode::Beginner | LearningMode::Standard) && height >= 1000.0
                {
                    assert!(
                        texts.iter().any(|t| t.contains("DEKODER SIMBOL")),
                        "Boss Step 2 must render Symbol Decoder header in {mode:?}: {texts:?}"
                    );
                    assert!(
                        texts.iter().any(|t| t.contains("ARTI SEDERHANA")),
                        "Boss Step 2 must render active symbol detail card in {mode:?}: {texts:?}"
                    );
                }
                assert!(
                    app.dialog.is_none(),
                    "Boss Symbol Decoder must never open a scroll dialog mid-fight"
                );
            }
        }

        // 3. Reset fase/retry wajib membersihkan `active_symbol_id`.
        assert!(boss.active_symbol_id.is_some());
        boss.reset_phase_step_state();
        assert!(
            boss.active_symbol_id.is_none(),
            "reset_phase_step_state must clear active_symbol_id"
        );
    }
}
