//! Spellbook engine — paritas penuh `spellbookEngine.ts` v2.1.0.
//!
//! Meliputi: tema visual 34 mantra (Lantai 1–5 + Ekspansi Lantai 7),
//! Avatar Perks aktif, Katalog Efek Relik aktif, mini-lab numerik,
//! deck pertempuran + aturan gema, bobot Dojo, aturan varian/pingsan boss,
//! logika Lantai 6 (Menara Master), dan ekspor Jurnal Ringkasan Markdown.

use crate::formulas::get_level_progress;
use crate::lesson_engine::get_lesson_chunk_by_id;
use crate::rng::Rng;
use crate::state::GameState;
use dungeon_data::content::{
    floor6_content, floor_content, BossPhase, BossVariant, Difficulty, FloorContentFile,
    QuizQuestion, TopicContent, TowerQuestContent,
};
use dungeon_data::roadmap::{
    floor_for_topic_number, normalize_tower_quest_id, topic_by_id, topic_by_number,
};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// KONSTANTA
// ============================================================================

/// XP bonus menjawab soal gema dengan benar.
pub const ECHO_BONUS_XP: i64 = 5;
/// Bonus crit ruangan: +10% XP ruangan, sekali per ruangan.
pub const CRIT_ROOM_BONUS_RATE: f64 = 0.1;
/// XP per jawaban benar di Dojo.
pub const DOJO_CORRECT_XP: i64 = 2;
/// Batas XP Dojo per hari.
pub const DOJO_DAILY_XP_CAP: i64 = 20;
/// Ramuan boss awal (lantai 1, 2, 4).
pub const INITIAL_BOSS_POTIONS: u32 = 2;
/// Ramuan boss Lantai 3.
pub const FLOOR3_BOSS_POTIONS: u32 = 3;
/// Ramuan boss Lantai 5.
pub const FLOOR5_BOSS_POTIONS: u32 = 3;
/// Ramuan boss Lantai 7 (DLC Ekspansi GenAI & Agen).
pub const FLOOR7_BOSS_POTIONS: u32 = 3;
/// Hati maksimal saat melawan boss.
pub const MAX_HEARTS: u32 = 3;

/// Semua ID lantai yang memiliki file konten spellbook (Lantai 1–5 inti + Lantai 7 DLC).
pub const SPELLBOOK_FLOORS: [u32; 6] = [1, 2, 3, 4, 5, 7];

/// Batas maksimum ramuan ingatan tambahan dari relik aktif.
pub const MAX_RELIC_EXTRA_MEMORY_POTIONS: u32 = 3;
/// Batas maksimum penggunaan Lensa Eliminasi dari relik aktif.
pub const MAX_RELIC_ELIMINATION_LENS_USES: u32 = 3;
/// Batas maksimum bonus XP Ulasan Harian (%) dari relik aktif.
pub const MAX_RELIC_BONUS_REVIEW_XP_PCT: u32 = 50;

/// Ramuan awal boss per lantai (F1/F2/F4 = 2, F3/F5/F7 = 3).
pub fn get_initial_boss_potions(floor_id: u32) -> u32 {
    match floor_id {
        3 => FLOOR3_BOSS_POTIONS,
        5 => FLOOR5_BOSS_POTIONS,
        7 => FLOOR7_BOSS_POTIONS,
        _ => INITIAL_BOSS_POTIONS,
    }
}

/// Jumlah fase boss satu lantai (6 bila lantai tidak dikenal).
pub fn get_total_boss_phases(floor_id: u32) -> usize {
    match floor_content(floor_id) {
        Some(f) => f.boss.phases.len(),
        None => 6,
    }
}

// ============================================================================
// PERK AVATAR AKTIF (v2.1.0)
// ============================================================================

/// Menormalkan ID avatar kanonis maupun alias legacy v2 (`tensor-mage`,
/// `data-knight`, `sensor-archer`, `circuit-engineer`). `None` bila tidak dikenal.
pub fn try_normalize_avatar_id(raw_id: &str) -> Option<&'static str> {
    match raw_id.trim().to_ascii_lowercase().as_str() {
        "alchemist" | "tensor-mage" => Some("alchemist"),
        "knight" | "data-knight" => Some("knight"),
        "ranger" | "sensor-archer" => Some("ranger"),
        "tinker" | "circuit-engineer" => Some("tinker"),
        _ => None,
    }
}

/// Menormalkan ID avatar ke ID kanonis (`alchemist` sebagai bawaan bila tidak dikenal).
pub fn normalize_avatar_id(raw_id: &str) -> &'static str {
    try_normalize_avatar_id(raw_id).unwrap_or("alchemist")
}

/// Perk pasif/aktif unik per kelas avatar v2.1.0.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AvatarPerk {
    pub avatar_id: &'static str,
    pub avatar_name: &'static str,
    pub perk_name: &'static str,
    pub perk_description: &'static str,
    pub free_formula_peek_per_boss: u32,
    pub review_xp_multiplier: f64,
    pub battle_hint_shields: u32,
    pub extra_boss_potions: u32,
}

/// Mengambil perk avatar berdasarkan ID kanonis atau alias legacy (default `alchemist`).
pub fn get_avatar_perk(avatar_id: &str) -> AvatarPerk {
    match normalize_avatar_id(avatar_id) {
        "knight" => AvatarPerk {
            avatar_id: "knight",
            avatar_name: "Ksatria Data",
            perk_name: "Disiplin Ulasan",
            perk_description:
                "Bonus 1,5× XP untuk setiap kartu Ulasan Harian yang jatuh tempo beserta batas XP hariannya.",
            free_formula_peek_per_boss: 0,
            review_xp_multiplier: 1.5,
            battle_hint_shields: 0,
            extra_boss_potions: 0,
        },
        "ranger" => AvatarPerk {
            avatar_id: "ranger",
            avatar_name: "Pemanah Sensor",
            perk_name: "Radar Petunjuk",
            perk_description:
                "Mendapat 1 Perisai Petunjuk rumus/ringkasan gratis pada setiap pertempuran ruangan.",
            free_formula_peek_per_boss: 0,
            review_xp_multiplier: 1.0,
            battle_hint_shields: 1,
            extra_boss_potions: 0,
        },
        "tinker" => AvatarPerk {
            avatar_id: "tinker",
            avatar_name: "Insinyur Sirkuit",
            perk_name: "Kapasitor Cadangan",
            perk_description:
                "Mendapat +1 Ramuan Ingatan tambahan otomatis saat memasuki pertarungan boss baru.",
            free_formula_peek_per_boss: 0,
            review_xp_multiplier: 1.0,
            battle_hint_shields: 0,
            extra_boss_potions: 1,
        },
        _ => AvatarPerk {
            avatar_id: "alchemist",
            avatar_name: "Penyihir Tensor",
            perk_name: "Mata Grimoire",
            perk_description:
                "Mendapat 1 intipan rumus gratis per sesi pertarungan boss sebelum memakai Ramuan Ingatan.",
            free_formula_peek_per_boss: 1,
            review_xp_multiplier: 1.0,
            battle_hint_shields: 0,
            extra_boss_potions: 0,
        },
    }
}

// ============================================================================
// EFEK RELIK AKTIF (v2.1.0 — PETA KATALOG PER RELIK)
// ============================================================================

/// Entri efek satu relik di katalog v2.1.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RelicEffectEntry {
    pub relic_id: &'static str,
    pub extra_memory_potions: u32,
    pub elimination_lens_uses: u32,
    pub streak_shield_enabled: bool,
    pub bonus_review_xp_pct: u32,
    pub summary: &'static str,
}

/// Agregat efek aktif dari semua relik milik pemain (sudah dideduplikasi & dijepit cap).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ActiveRelicEffects {
    pub extra_memory_potions: u32,
    pub elimination_lens_uses: u32,
    pub streak_shield_enabled: bool,
    pub bonus_review_xp_pct: u32,
}

/// Katalog lengkap efek 21 relik (6 Boss + 8 Guild Quest + 7 Menara Master) v2.1.0.
pub const RELIC_EFFECT_CATALOG: [RelicEffectEntry; 21] = [
    // Boss relics (Lantai 1–5 + Lantai 7 DLC)
    RelicEffectEntry {
        relic_id: "relic-boss-1",
        extra_memory_potions: 1,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 0,
        summary: "+1 Ramuan Ingatan tambahan untuk pertarungan boss baru.",
    },
    RelicEffectEntry {
        relic_id: "relic-boss-2",
        extra_memory_potions: 0,
        elimination_lens_uses: 1,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 0,
        summary: "+1 Lensa Eliminasi (buang 1 opsi salah di kuis ruangan & fase boss).",
    },
    RelicEffectEntry {
        relic_id: "relic-boss-3",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 15,
        summary: "+15% XP Ulasan Harian (dan batas XP ulasan harian).",
    },
    RelicEffectEntry {
        relic_id: "relic-boss-4",
        extra_memory_potions: 1,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 0,
        summary: "+1 Ramuan Ingatan tambahan untuk pertarungan boss baru.",
    },
    RelicEffectEntry {
        relic_id: "relic-boss-5",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: true,
        bonus_review_xp_pct: 0,
        summary: "Memperkuat Perisai Streak Mingguan hingga jeda 2 hari bolos (min streak 1).",
    },
    RelicEffectEntry {
        relic_id: "relic-boss-7",
        extra_memory_potions: 0,
        elimination_lens_uses: 1,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 10,
        summary: "+1 Lensa Eliminasi & +10% XP Ulasan Harian.",
    },
    // Guild Quest relics (Lantai 5: topik 21–28)
    RelicEffectEntry {
        relic_id: "relic-gq-21",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 5,
        summary: "+5% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-gq-22",
        extra_memory_potions: 0,
        elimination_lens_uses: 1,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 0,
        summary: "+1 Lensa Eliminasi.",
    },
    RelicEffectEntry {
        relic_id: "relic-gq-23",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 5,
        summary: "+5% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-gq-24",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 10,
        summary: "+10% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-gq-25",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: true,
        bonus_review_xp_pct: 0,
        summary: "Memperkuat Perisai Streak Mingguan hingga jeda 2 hari bolos (min streak 1).",
    },
    RelicEffectEntry {
        relic_id: "relic-gq-26",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 5,
        summary: "+5% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-gq-27",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 5,
        summary: "+5% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-gq-28",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 5,
        summary: "+5% XP Ulasan Harian.",
    },
    // Tower Master relics (Lantai 6: m1–m7)
    RelicEffectEntry {
        relic_id: "relic-m1",
        extra_memory_potions: 1,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 0,
        summary: "+1 Ramuan Ingatan tambahan untuk pertarungan boss baru.",
    },
    RelicEffectEntry {
        relic_id: "relic-m2",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 10,
        summary: "+10% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-m3",
        extra_memory_potions: 0,
        elimination_lens_uses: 1,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 0,
        summary: "+1 Lensa Eliminasi.",
    },
    RelicEffectEntry {
        relic_id: "relic-m4",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 5,
        summary: "+5% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-m5",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: true,
        bonus_review_xp_pct: 0,
        summary: "Memperkuat Perisai Streak Mingguan hingga jeda 2 hari bolos (min streak 1).",
    },
    RelicEffectEntry {
        relic_id: "relic-m6",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 5,
        summary: "+5% XP Ulasan Harian.",
    },
    RelicEffectEntry {
        relic_id: "relic-m7",
        extra_memory_potions: 0,
        elimination_lens_uses: 0,
        streak_shield_enabled: false,
        bonus_review_xp_pct: 10,
        summary: "+10% XP Ulasan Harian.",
    },
];

/// Mengambil definisi efek satu relik dari katalog.
pub fn get_relic_effect_entry(relic_id: &str) -> Option<&'static RelicEffectEntry> {
    RELIC_EFFECT_CATALOG.iter().find(|e| e.relic_id == relic_id)
}

/// Menghitung agregat efek relik aktif (deduplikasi ID + menjepit batas maksimum).
pub fn get_active_relic_effects(relics: &[String]) -> ActiveRelicEffects {
    let unique: BTreeSet<&str> = relics.iter().map(String::as_str).collect();
    let mut extra_memory_potions = 0u32;
    let mut elimination_lens_uses = 0u32;
    let mut streak_shield_enabled = false;
    let mut bonus_review_xp_pct = 0u32;

    for id in unique {
        if let Some(entry) = get_relic_effect_entry(id) {
            extra_memory_potions += entry.extra_memory_potions;
            elimination_lens_uses += entry.elimination_lens_uses;
            streak_shield_enabled |= entry.streak_shield_enabled;
            bonus_review_xp_pct += entry.bonus_review_xp_pct;
        }
    }

    ActiveRelicEffects {
        extra_memory_potions: extra_memory_potions.min(MAX_RELIC_EXTRA_MEMORY_POTIONS),
        elimination_lens_uses: elimination_lens_uses.min(MAX_RELIC_ELIMINATION_LENS_USES),
        streak_shield_enabled,
        bonus_review_xp_pct: bonus_review_xp_pct.min(MAX_RELIC_BONUS_REVIEW_XP_PCT),
    }
}

/// Total Ramuan Ingatan efektif saat menghadapi boss lantai tertentu:
/// `base(F1/2/4=2, F3/5/7=3) + avatar.extra_boss_potions + relic.extra_memory_potions + review_memory_potions`.
pub fn get_effective_boss_potions(
    floor_id: u32,
    avatar_id: &str,
    relics: &[String],
    review_memory_potions: u32,
) -> u32 {
    let base = get_initial_boss_potions(floor_id);
    let perk = get_avatar_perk(avatar_id);
    let relic_effects = get_active_relic_effects(relics);
    base + perk.extra_boss_potions + relic_effects.extra_memory_potions + review_memory_potions
}

// ============================================================================
// TEMA VISUAL MANTRA (34: LANTAI 1–5 + LANTAI 7 DLC)
// ============================================================================

/// Tema visual satu mantra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpellVisualTheme {
    pub spell_id: &'static str,
    pub floor_id: u8,
    pub color: &'static str,
    pub bg_color: &'static str,
    pub anim_style: &'static str,
    pub rune_symbol: &'static str,
}

pub const SPELL_VISUALS: [SpellVisualTheme; 34] = [
    SpellVisualTheme { spell_id: "s1", floor_id: 1, color: "#38d864", bg_color: "#0a1714", anim_style: "beam", rune_symbol: "% / y=mx+c" },
    SpellVisualTheme { spell_id: "s2", floor_id: 1, color: "#3ac5eb", bg_color: "#0d1b2a", anim_style: "orbs", rune_symbol: "P(A|B)" },
    SpellVisualTheme { spell_id: "s3", floor_id: 1, color: "#f5b935", bg_color: "#291324", anim_style: "lightning", rune_symbol: "p < α" },
    SpellVisualTheme { spell_id: "s4", floor_id: 1, color: "#9b5de5", bg_color: "#16112b", anim_style: "grid", rune_symbol: "A·v = λv" },
    SpellVisualTheme { spell_id: "s5", floor_id: 1, color: "#e83b47", bg_color: "#291324", anim_style: "spiral", rune_symbol: "θ − η∇L" },
    SpellVisualTheme { spell_id: "s6", floor_id: 1, color: "#f4f1ea", bg_color: "#1f193d", anim_style: "code", rune_symbol: "df.groupby" },
    SpellVisualTheme { spell_id: "s7", floor_id: 2, color: "#1d8a3d", bg_color: "#0a1714", anim_style: "roots", rune_symbol: "Train|Val|Test" },
    SpellVisualTheme { spell_id: "s8", floor_id: 2, color: "#a87312", bg_color: "#241909", anim_style: "leaves", rune_symbol: "F1 = 2PR/(P+R)" },
    SpellVisualTheme { spell_id: "s9", floor_id: 2, color: "#94a3b8", bg_color: "#121b28", anim_style: "prisms", rune_symbol: "σ(z) · Gini" },
    SpellVisualTheme { spell_id: "s10", floor_id: 2, color: "#64748b", bg_color: "#161e29", anim_style: "forge", rune_symbol: "z = (x−μ)/s" },
    SpellVisualTheme { spell_id: "s11", floor_id: 2, color: "#5c4e99", bg_color: "#16112b", anim_style: "constellation", rune_symbol: "K-Means · PC1" },
    SpellVisualTheme { spell_id: "s12", floor_id: 3, color: "#b3aad1", bg_color: "#1a142e", anim_style: "synapse", rune_symbol: "z = w·x+b · ReLU" },
    SpellVisualTheme { spell_id: "s13", floor_id: 3, color: "#941923", bg_color: "#260d14", anim_style: "tensor", rune_symbol: "zero_grad · step" },
    SpellVisualTheme { spell_id: "s14", floor_id: 3, color: "#0284c7", bg_color: "#0c1f33", anim_style: "kernel", rune_symbol: "Conv2D · Pool" },
    SpellVisualTheme { spell_id: "s15", floor_id: 3, color: "#b45309", bg_color: "#241509", anim_style: "sequence", rune_symbol: "h_t = tanh(Wh)" },
    SpellVisualTheme { spell_id: "s16", floor_id: 3, color: "#fcd34d", bg_color: "#261f0a", anim_style: "attention", rune_symbol: "softmax(QK^T/√d)" },
    SpellVisualTheme { spell_id: "s17", floor_id: 3, color: "#7e22ce", bg_color: "#1b0d2e", anim_style: "schedule", rune_symbol: "AdamW · CosineLR" },
    SpellVisualTheme { spell_id: "s18", floor_id: 4, color: "#0891b2", bg_color: "#08202b", anim_style: "pipeline", rune_symbol: "API · Drift · RPS" },
    SpellVisualTheme { spell_id: "s19", floor_id: 4, color: "#2dd4bf", bg_color: "#092424", anim_style: "quantize", rune_symbol: "FP32 → INT8 · KB" },
    SpellVisualTheme { spell_id: "s20", floor_id: 4, color: "#fb923c", bg_color: "#281508", anim_style: "edge", rune_symbol: "Σ t_tahap ≤ batas" },
    SpellVisualTheme { spell_id: "s21", floor_id: 5, color: "#f43f5e", bg_color: "#280a14", anim_style: "code", rune_symbol: "git commit · pytest" },
    SpellVisualTheme { spell_id: "s22", floor_id: 5, color: "#10b981", bg_color: "#06241b", anim_style: "prisms", rune_symbol: "w_k = N/(K·N_k)" },
    SpellVisualTheme { spell_id: "s23", floor_id: 5, color: "#f97316", bg_color: "#291205", anim_style: "lightning", rune_symbol: "ADC 2^N · MQTT QoS" },
    SpellVisualTheme { spell_id: "s24", floor_id: 5, color: "#c084fc", bg_color: "#1f0d2e", anim_style: "grid", rune_symbol: "Δ% Baseline · Seed" },
    SpellVisualTheme { spell_id: "s25", floor_id: 5, color: "#eab308", bg_color: "#261d05", anim_style: "forge", rune_symbol: "P(A∩B) = P(A)·P(B)" },
    SpellVisualTheme { spell_id: "s26", floor_id: 5, color: "#ec4899", bg_color: "#290a1d", anim_style: "beam", rune_symbol: "10m Pitch · Q&A" },
    SpellVisualTheme { spell_id: "s27", floor_id: 5, color: "#38bdf8", bg_color: "#082032", anim_style: "schedule", rune_symbol: "MVP · Jam × (1−buf)" },
    SpellVisualTheme { spell_id: "s28", floor_id: 5, color: "#84cc16", bg_color: "#162407", anim_style: "constellation", rune_symbol: "TLS · OWASP IoT" },
    // Lantai 7 DLC — Ekspansi GenAI & Agen (s29..s34)
    SpellVisualTheme { spell_id: "s29", floor_id: 7, color: "#a855f7", bg_color: "#1e1033", anim_style: "constellation", rune_symbol: "BPE · cos(u,v)" },
    SpellVisualTheme { spell_id: "s30", floor_id: 7, color: "#fb7185", bg_color: "#2c0d19", anim_style: "sequence", rune_symbol: "exp(z/T) · Top-p" },
    SpellVisualTheme { spell_id: "s31", floor_id: 7, color: "#22d3ee", bg_color: "#09222c", anim_style: "beam", rune_symbol: "RAG · Top-k" },
    SpellVisualTheme { spell_id: "s32", floor_id: 7, color: "#facc15", bg_color: "#292107", anim_style: "pipeline", rune_symbol: "ReAct · MCP" },
    SpellVisualTheme { spell_id: "s33", floor_id: 7, color: "#818cf8", bg_color: "#151836", anim_style: "forge", rune_symbol: "W + B·A · CFG" },
    SpellVisualTheme { spell_id: "s34", floor_id: 7, color: "#34d399", bg_color: "#07261c", anim_style: "spiral", rune_symbol: "Q(s,a) · γ·r" },
];

/// Tema visual satu mantra berdasarkan id (`s1`–`s34`).
pub fn spell_visual(spell_id: &str) -> Option<&'static SpellVisualTheme> {
    SPELL_VISUALS.iter().find(|v| v.spell_id == spell_id)
}

// ============================================================================
// MINI-LAB
// ============================================================================

/// Hasil mini-lab neuron (Topik 12): z dibulatkan 3 desimal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NeuronMiniLabResult {
    pub z: f64,
    pub relu: f64,
    pub sigmoid: f64,
}

pub fn compute_neuron_mini_lab(x1: f64, x2: f64, w1: f64, w2: f64, b: f64) -> NeuronMiniLabResult {
    let z = ((w1 * x1 + w2 * x2 + b) * 1000.0).round() / 1000.0;
    let relu = z.max(0.0);
    let sigmoid = 1.0 / (1.0 + (-z).exp());
    NeuronMiniLabResult { z, relu, sigmoid }
}

/// Hasil mini-lab softmax (Topik 16): pengurangan max untuk stabilitas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoftmaxMiniLabResult {
    pub probabilities: [f64; 3],
    pub sum: f64,
}

pub fn compute_softmax_mini_lab(s1: f64, s2: f64, s3: f64) -> SoftmaxMiniLabResult {
    let max_s = s1.max(s2).max(s3);
    let e1 = (s1 - max_s).exp();
    let e2 = (s2 - max_s).exp();
    let e3 = (s3 - max_s).exp();
    let denom = e1 + e2 + e3;
    let p1 = e1 / denom;
    let p2 = e2 / denom;
    let p3 = e3 / denom;
    SoftmaxMiniLabResult {
        probabilities: [p1, p2, p3],
        sum: p1 + p2 + p3,
    }
}

/// Jenis data mini-lab quant (Topik 19).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantDataType {
    Float32,
    Int8,
}

/// Hasil mini-lab quant: 1 KB = 1000 byte; float32 = 4 byte, int8 = 1 byte.
#[derive(Debug, Clone, PartialEq)]
pub struct QuantMiniLabResult {
    pub bytes_per_parameter: u32,
    pub model_size_bytes: f64,
    pub model_size_kb: f64,
    pub fits_in_flash: bool,
    pub fits_in_ram: bool,
    pub flash_status: &'static str,
    pub ram_status: &'static str,
}

pub fn compute_quant_mini_lab(
    parameter_count: f64,
    data_type: QuantDataType,
    flash_kb: f64,
    ram_kb: f64,
    arena_kb: f64,
) -> QuantMiniLabResult {
    let bytes_per_parameter: u32 = match data_type {
        QuantDataType::Float32 => 4,
        QuantDataType::Int8 => 1,
    };
    let model_size_bytes = parameter_count * bytes_per_parameter as f64;
    let model_size_kb = model_size_bytes / 1000.0;
    let fits_in_flash = model_size_kb <= flash_kb;
    let fits_in_ram = arena_kb <= ram_kb;
    QuantMiniLabResult {
        bytes_per_parameter,
        model_size_bytes,
        model_size_kb,
        fits_in_flash,
        fits_in_ram,
        flash_status: if fits_in_flash {
            "Muat di flash"
        } else {
            "Tidak muat di flash"
        },
        ram_status: if fits_in_ram {
            "Muat di RAM"
        } else {
            "Tidak muat di RAM"
        },
    }
}

/// Hasil mini-lab latensi (Topik 20).
#[derive(Debug, Clone, PartialEq)]
pub struct LatencyMiniLabResult {
    pub total_ms: f64,
    pub limit_ms: f64,
    pub within_budget: bool,
    pub delta_ms: f64,
    pub status_text: String,
}

pub fn compute_latency_mini_lab(
    akuisisi_ms: f64,
    prapemrosesan_ms: f64,
    inferensi_ms: f64,
    pengiriman_ms: f64,
    limit_ms: f64,
) -> LatencyMiniLabResult {
    let total_ms = akuisisi_ms + prapemrosesan_ms + inferensi_ms + pengiriman_ms;
    let within_budget = total_ms <= limit_ms;
    let delta_ms = (limit_ms - total_ms).abs();
    let status_text = if within_budget {
        format!("Sisa {delta_ms} ms")
    } else {
        format!("Melebihi {delta_ms} ms")
    };
    LatencyMiniLabResult {
        total_ms,
        limit_ms,
        within_budget,
        delta_ms,
        status_text,
    }
}

// ============================================================================
// PENCARIAN TOPIK, MANTRA & PETUNJUK PERTEMPURAN (LANTAI 1–5 + LANTAI 7 DLC)
// ============================================================================

/// Nomor topik dari id roadmap `"topic-N"` (1–34); `None` bila bukan format itu.
pub fn get_numeric_topic_id(topic_id: &str) -> Option<u32> {
    let num_str = topic_id.strip_prefix("topic-")?;
    if num_str.is_empty() || !num_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let num: u32 = num_str.parse().ok()?;
    if (1..=34).contains(&num) {
        Some(num)
    } else {
        None
    }
}

/// Id roadmap `"topic-N"` dari nomor topik.
pub fn get_roadmap_topic_id(numeric_topic_id: u32) -> String {
    format!("topic-{numeric_topic_id}")
}

/// Lantai untuk nomor topik: 1–6 → 1, 7–11 → 2, 12–17 → 3, 18–20 → 4,
/// 21–28 → 5, 29–34 → 7 (DLC), selain itu 1.
pub fn get_floor_for_topic_number(numeric_topic_id: u32) -> u32 {
    floor_for_topic_number(numeric_topic_id)
}

/// Konten satu lantai spellbook (1–5 inti atau 7 DLC).
pub fn get_floor_content(floor_id: u32) -> Option<&'static FloorContentFile> {
    floor_content(floor_id)
}

/// Konten topik beserta lantai tempatnya.
pub struct TopicContentWithFloor {
    pub topic: &'static TopicContent,
    pub floor_id: u32,
}

pub fn get_topic_content(topic_id: &str) -> Option<TopicContentWithFloor> {
    let num_id = get_numeric_topic_id(topic_id)?;
    for floor_id in SPELLBOOK_FLOORS {
        if let Some(floor_data) = floor_content(floor_id) {
            if let Some(found) = floor_data.topics.iter().find(|t| t.topic_id == num_id) {
                return Some(TopicContentWithFloor {
                    topic: found,
                    floor_id,
                });
            }
        }
    }
    None
}

/// Alias `get_topic_content` (kompatibilitas v2).
pub fn get_floor1_topic_content(topic_id: &str) -> Option<TopicContentWithFloor> {
    get_topic_content(topic_id)
}

/// Petunjuk pertempuran (dipakai perk Ranger *Radar Petunjuk* di `BattleModal`):
/// mengembalikan `spell.formulas[0]`, jika kosong 150 karakter pertama
/// `scroll.paragraphs[0]`, jika kosong `topic.scope`.
pub fn get_battle_hint_for_topic(topic_id: &str) -> Option<String> {
    if let Some(content) = get_topic_content(topic_id) {
        if let Some(formula) = content.topic.spell.formulas.first() {
            let trimmed = formula.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
        if let Some(paragraph) = content.topic.scroll.paragraphs.first() {
            let trimmed = paragraph.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.chars().take(150).collect());
            }
        }
    }
    topic_by_id(topic_id).and_then(|t| {
        let trimmed = t.scope.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

/// Mantra yang diperkaya info topik/lantai.
#[derive(Debug, Clone, PartialEq)]
pub struct EnrichedSpell {
    pub id: String,
    pub name: String,
    pub formulas: Vec<String>,
    pub topic_id: u32,
    pub floor_id: u32,
    pub roadmap_topic_id: String,
    /// Paragraf pertama scroll topik (atau "" bila kosong).
    pub summary: String,
}

pub fn get_spells_by_floor(floor_id: u32) -> Vec<EnrichedSpell> {
    let Some(floor_data) = floor_content(floor_id) else {
        return Vec::new();
    };
    floor_data
        .topics
        .iter()
        .map(|t| EnrichedSpell {
            id: t.spell.id.clone(),
            name: t.spell.name.clone(),
            formulas: t.spell.formulas.clone(),
            topic_id: t.topic_id,
            floor_id,
            roadmap_topic_id: get_roadmap_topic_id(t.topic_id),
            summary: t.scroll.paragraphs.first().cloned().unwrap_or_default(),
        })
        .collect()
}

/// Semua 34 mantra (28 inti Lantai 1–5 + 6 Ekspansi Lantai 7 DLC).
pub fn get_all_spells() -> Vec<EnrichedSpell> {
    SPELLBOOK_FLOORS
        .into_iter()
        .flat_map(get_spells_by_floor)
        .collect()
}

/// Semua 28 mantra inti (Lantai 1–5 saja).
pub fn get_core_spells() -> Vec<EnrichedSpell> {
    (1..=5u32).flat_map(get_spells_by_floor).collect()
}

/// Mantra yang sudah terbuka milik pemain (mencakup Lantai 1–5 + Lantai 7 `s29..s34`).
pub fn get_unlocked_spells(unlocked_spell_ids: &[String]) -> Vec<EnrichedSpell> {
    let unlocked: BTreeSet<&str> = unlocked_spell_ids.iter().map(String::as_str).collect();
    get_all_spells()
        .into_iter()
        .filter(|s| unlocked.contains(s.id.as_str()))
        .collect()
}

/// Alias `get_spells_by_floor(1)`.
pub fn get_all_floor1_spells() -> Vec<EnrichedSpell> {
    get_spells_by_floor(1)
}

/// SpellId efektif fase boss: override varian menang atas spellId fase
/// (mendukung Lantai 1–5 maupun Boss 7 DLC).
pub fn get_effective_boss_spell_id(
    phase_data: &BossPhase,
    variant_data: Option<&BossVariant>,
) -> String {
    if let Some(v) = variant_data {
        if let Some(s) = &v.spell_id {
            return s.clone();
        }
    }
    phase_data.spell_id.clone()
}

// ============================================================================
// DECK PERTEMPURAN & DOJO
// ============================================================================

/// Statistik riwayat satu soal (untuk bobot Dojo/gema).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct QuestionStat {
    pub seen: u32,
    pub wrong: u32,
    pub correct_streak: u32,
}

/// Satu opsi jawaban yang sudah diacak (kebenaran ikut identitas opsi).
#[derive(Debug, Clone, PartialEq)]
pub struct ShuffledOption {
    pub option_id: String,
    pub original_index: usize,
    pub text: String,
    pub is_correct: bool,
}

/// Satu soal siap tempur.
#[derive(Debug, Clone, PartialEq)]
pub struct PreparedBattleQuestion {
    pub id: String,
    pub topic_id: u32,
    pub floor_id: u32,
    pub roadmap_topic_id: String,
    pub spell_id: String,
    pub spell_name: String,
    pub difficulty: Difficulty,
    pub question: String,
    pub explanation: String,
    pub is_echo: bool,
    pub shuffled_options: Vec<ShuffledOption>,
}

/// Mengacak opsi jawaban sambil menjaga kebenaran lewat identitas opsi.
pub fn shuffle_options_by_identity(
    options: &[String],
    correct_index: usize,
    rng: &mut impl Rng,
) -> Vec<ShuffledOption> {
    let mut mapped: Vec<ShuffledOption> = options
        .iter()
        .enumerate()
        .map(|(idx, text)| ShuffledOption {
            option_id: format!("opt-{idx}"),
            original_index: idx,
            text: text.clone(),
            is_correct: idx == correct_index,
        })
        .collect();
    crate::rng::shuffle(&mut mapped, rng);
    mapped
}

fn to_prepared_question(
    topic: &TopicContent,
    floor_id: u32,
    q: &QuizQuestion,
    is_echo: bool,
    rng: &mut impl Rng,
) -> PreparedBattleQuestion {
    PreparedBattleQuestion {
        id: q.id.clone(),
        topic_id: topic.topic_id,
        floor_id,
        roadmap_topic_id: get_roadmap_topic_id(topic.topic_id),
        spell_id: topic.spell.id.clone(),
        spell_name: topic.spell.name.clone(),
        difficulty: q.difficulty,
        question: q.question.clone(),
        explanation: q.explanation.clone(),
        is_echo,
        shuffled_options: shuffle_options_by_identity(&q.options, q.correct_index, rng),
    }
}

/// Bobot Dojo/gema: `max(1, 1 + 2*salah - streakBenar)`.
pub fn calculate_question_weight(stat: Option<&QuestionStat>) -> i64 {
    let wrong = stat.map(|s| s.wrong as i64).unwrap_or(0);
    let streak = stat.map(|s| s.correct_streak as i64).unwrap_or(0);
    (1 + 2 * wrong - streak).max(1)
}

/// Memperbarui statistik soal setelah satu jawaban.
pub fn update_question_stat(prev: Option<&QuestionStat>, is_correct: bool) -> QuestionStat {
    let seen = prev.map(|s| s.seen).unwrap_or(0) + 1;
    if is_correct {
        QuestionStat {
            seen,
            wrong: prev.map(|s| s.wrong).unwrap_or(0),
            correct_streak: prev.map(|s| s.correct_streak).unwrap_or(0) + 1,
        }
    } else {
        QuestionStat {
            seen,
            wrong: prev.map(|s| s.wrong).unwrap_or(0) + 1,
            correct_streak: 0,
        }
    }
}

fn pick_weighted_echo_question<'a>(
    topics: &[(&'a TopicContent, u32)],
    question_stats: &BTreeMap<String, QuestionStat>,
    rng: &mut impl Rng,
) -> Option<(&'a TopicContent, u32, &'a QuizQuestion)> {
    let mut pool: Vec<(&TopicContent, u32, &QuizQuestion, i64)> = Vec::new();
    for (topic, floor_id) in topics {
        for q in &topic.quiz {
            let weight = calculate_question_weight(question_stats.get(&q.id));
            pool.push((topic, *floor_id, q, weight));
        }
    }
    if pool.is_empty() {
        return None;
    }
    let total_weight: i64 = pool.iter().map(|p| p.3).sum();
    let mut roll = rng.next_f64() * total_weight as f64;
    for item in &pool {
        roll -= item.3 as f64;
        if roll <= 0.0 {
            return Some((item.0, item.1, item.2));
        }
    }
    let last = pool.last()?;
    Some((last.0, last.1, last.2))
}

/// Membangun deck pertempuran satu ruangan (Lantai 1–5 + Ekspansi Lantai 7):
/// 5 soal topik (diacak) + 1 soal gema ("Gema Masa Lalu") bila ada topik
/// yang sudah dikalahkan:
/// - Lantai 1: dari topik Lantai 1 yang sudah dikalahkan.
/// - Lantai 2–4 & Lantai 7: 60% lantai sebelumnya / 40% lantai saat ini
///   (fallback ke pool mana pun yang tersedia).
/// - Lantai 5: dari SEMUA topik yang sudah dikalahkan, lantai mana pun.
pub fn build_battle_deck(
    topic_id: &str,
    completed_room_ids: &[String],
    question_stats: &BTreeMap<String, QuestionStat>,
    rng: &mut impl Rng,
) -> Vec<PreparedBattleQuestion> {
    let Some(topic_content) = get_topic_content(topic_id) else {
        return Vec::new();
    };
    let current_floor_id = topic_content.floor_id;
    let current_roadmap_id = get_roadmap_topic_id(topic_content.topic.topic_id);

    let mut base_questions: Vec<PreparedBattleQuestion> = topic_content
        .topic
        .quiz
        .iter()
        .map(|q| to_prepared_question(topic_content.topic, current_floor_id, q, false, rng))
        .collect();
    crate::rng::shuffle(&mut base_questions, rng);

    let mut earlier_floor_topics: Vec<(&TopicContent, u32)> = Vec::new();
    let mut current_floor_topics: Vec<(&TopicContent, u32)> = Vec::new();
    let mut all_defeated_topics: Vec<(&TopicContent, u32)> = Vec::new();

    for floor_id in SPELLBOOK_FLOORS {
        let Some(f_content) = floor_content(floor_id) else {
            continue;
        };
        for t in &f_content.topics {
            let r_id = get_roadmap_topic_id(t.topic_id);
            if r_id == current_roadmap_id || !completed_room_ids.iter().any(|c| c == &r_id) {
                continue;
            }
            all_defeated_topics.push((t, floor_id));
            if floor_id < current_floor_id {
                earlier_floor_topics.push((t, floor_id));
            } else if floor_id == current_floor_id {
                current_floor_topics.push((t, floor_id));
            }
        }
    }

    let chosen_pool: Vec<(&TopicContent, u32)> = if current_floor_id == 5 {
        all_defeated_topics
    } else if current_floor_id >= 2 {
        if !earlier_floor_topics.is_empty() && !current_floor_topics.is_empty() {
            if rng.next_f64() < 0.6 {
                earlier_floor_topics
            } else {
                current_floor_topics
            }
        } else if !earlier_floor_topics.is_empty() {
            earlier_floor_topics
        } else {
            current_floor_topics
        }
    } else {
        current_floor_topics
    };

    if chosen_pool.is_empty() {
        return base_questions;
    }
    let Some((picked_topic, picked_floor, picked_q)) =
        pick_weighted_echo_question(&chosen_pool, question_stats, rng)
    else {
        return base_questions;
    };
    let echo_question =
        to_prepared_question(picked_topic, picked_floor, picked_q, true, rng);
    let insert_idx = (rng.next_f64() * (base_questions.len() + 1) as f64).floor() as usize;
    let insert_idx = insert_idx.min(base_questions.len());
    base_questions.insert(insert_idx, echo_question);
    base_questions
}

/// Alias `build_battle_deck` (kompatibilitas v2).
pub fn build_floor1_battle_deck(
    topic_id: &str,
    completed_room_ids: &[String],
    question_stats: &BTreeMap<String, QuestionStat>,
    rng: &mut impl Rng,
) -> Vec<PreparedBattleQuestion> {
    build_battle_deck(topic_id, completed_room_ids, question_stats, rng)
}

/// Hasil evaluasi pertempuran ruangan.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BattleEvaluation {
    pub passed_quiz: bool,
    pub score_percent: i64,
}

/// Lulus = minimal 4 dari 5 soal topik benar; soal gema tidak pernah
/// memengaruhi lulus/gagal.
pub fn evaluate_floor1_battle(
    topic_correct_count: i64,
    topic_total_count: i64,
) -> BattleEvaluation {
    let safe_total = topic_total_count.max(1);
    let score_percent = ((topic_correct_count as f64 / safe_total as f64) * 100.0).round() as i64;
    BattleEvaluation {
        passed_quiz: topic_correct_count >= 4,
        score_percent,
    }
}

/// Bonus crit ruangan: +10% XP ruangan, sekali per ruangan.
pub fn calculate_room_crit_bonus_xp(base_room_xp: i64, crit_bonus_already_claimed: bool) -> i64 {
    if crit_bonus_already_claimed {
        return 0;
    }
    (base_room_xp as f64 * CRIT_ROOM_BONUS_RATE).round() as i64
}

/// Satu soal Dojo beserta bobotnya.
#[derive(Debug, Clone, PartialEq)]
pub struct DojoQuestion {
    pub question: PreparedBattleQuestion,
    pub weight: i64,
}

/// Memilih hingga `max_questions` soal dari topik Lantai 1–5 & Lantai 7 DLC
/// yang sudah dikalahkan, berbobot riwayat, tanpa pengulangan.
pub fn build_dojo_question_set(
    completed_room_ids: &[String],
    question_stats: &BTreeMap<String, QuestionStat>,
    max_questions: usize,
    rng: &mut impl Rng,
) -> Vec<DojoQuestion> {
    let mut pool: Vec<(&TopicContent, u32, &QuizQuestion, i64)> = Vec::new();
    for floor_id in SPELLBOOK_FLOORS {
        let Some(f_content) = floor_content(floor_id) else {
            continue;
        };
        for t in &f_content.topics {
            if !completed_room_ids
                .iter()
                .any(|c| c == &get_roadmap_topic_id(t.topic_id))
            {
                continue;
            }
            for q in &t.quiz {
                let weight = calculate_question_weight(question_stats.get(&q.id));
                pool.push((t, floor_id, q, weight));
            }
        }
    }

    let mut selected: Vec<DojoQuestion> = Vec::new();
    let mut remaining = pool;
    let target_count = max_questions.min(remaining.len());

    for _ in 0..target_count {
        let total_weight: i64 = remaining.iter().map(|p| p.3).sum();
        let mut roll = rng.next_f64() * total_weight as f64;
        let mut chosen_idx = 0usize;
        for (i, item) in remaining.iter().enumerate() {
            roll -= item.3 as f64;
            if roll <= 0.0 {
                chosen_idx = i;
                break;
            }
        }
        let picked = remaining.remove(chosen_idx);
        let question = to_prepared_question(picked.0, picked.1, picked.2, false, rng);
        selected.push(DojoQuestion {
            question,
            weight: picked.3,
        });
    }
    selected
}

// ============================================================================
// ATURAN BOSS
// ============================================================================

/// Varian boss berikutnya: A (0) dulu, lalu B (1), lalu bergantian.
pub fn get_next_boss_variant_index(previous_variant_index: Option<u8>) -> u8 {
    match previous_variant_index {
        None => 0,
        Some(0) => 1,
        Some(_) => 0,
    }
}

/// Pulih setelah pingsan: boss merebut kembali satu segmen (fase terakhir
/// yang sudah dibersihkan dihapus); tidak pernah di bawah 0.
pub fn recover_boss_after_faint(cleared_phases: &[u32]) -> Vec<u32> {
    if cleared_phases.is_empty() {
        return Vec::new();
    }
    cleared_phases[..cleared_phases.len() - 1].to_vec()
}

// ============================================================================
// LANTAI 6 — MENARA MASTER
// ============================================================================

/// Meta relik Menara Master (diturunkan dari quest Lantai 6).
#[derive(Debug, Clone, PartialEq)]
pub struct TowerRelicMeta {
    pub id: String,
    pub quest_id: String,
    pub name: String,
    pub source: String,
    pub icon_type: String,
    pub description: String,
}

/// Relik Menara Master: satu per quest, `id = "relic-{questId}"`.
pub fn tower_relics() -> Vec<TowerRelicMeta> {
    floor6_content()
        .quests
        .iter()
        .enumerate()
        .map(|(idx, q)| TowerRelicMeta {
            id: format!("relic-{}", q.id),
            quest_id: q.id.clone(),
            name: q.relic.clone(),
            source: format!("Menara Master — Lantai Menara {}: {}", idx + 1, q.title),
            icon_type: format!("tower-{}", q.id),
            description: q.summary.clone(),
        })
        .collect()
}

/// Id relik untuk satu quest Menara (`m1`–`m7`, juga menerima alias `master-N`/`tower-N`).
pub fn get_tower_relic_id(quest_id: &str) -> String {
    let canonical = normalize_tower_quest_id(quest_id).unwrap_or(quest_id);
    format!("relic-{canonical}")
}

/// Quest Menara berdasarkan id (`m1`–`m7`, atau alias `master-1..7` / `tower-1..7`).
pub fn get_tower_quest_by_id(quest_id: &str) -> Option<&'static TowerQuestContent> {
    let canonical = normalize_tower_quest_id(quest_id).unwrap_or(quest_id);
    floor6_content().quests.iter().find(|q| q.id == canonical)
}

/// Kemajuan langkah satu quest: (dicentang, total).
pub fn get_tower_quest_step_progress(
    quest_id: &str,
    tower_steps: &BTreeMap<String, BTreeMap<String, bool>>,
) -> (usize, usize) {
    let Some(quest) = get_tower_quest_by_id(quest_id) else {
        return (0, 0);
    };
    let step_map = tower_steps.get(quest.id.as_str());
    let ticked = quest
        .steps
        .iter()
        .filter(|s| step_map.and_then(|m| m.get(&s.id)).copied().unwrap_or(false))
        .count();
    (ticked, quest.steps.len())
}

/// Status quest Menara.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TowerQuestStatus {
    BelumDimulai,
    Berjalan,
    Selesai,
}

impl TowerQuestStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            TowerQuestStatus::BelumDimulai => "Belum dimulai",
            TowerQuestStatus::Berjalan => "Berjalan",
            TowerQuestStatus::Selesai => "Selesai",
        }
    }
}

pub fn get_tower_quest_status(
    quest_id: &str,
    tower_steps: &BTreeMap<String, BTreeMap<String, bool>>,
    tower_completed: &[String],
) -> TowerQuestStatus {
    let canonical = normalize_tower_quest_id(quest_id).unwrap_or(quest_id);
    if tower_completed.iter().any(|c| c == canonical) {
        return TowerQuestStatus::Selesai;
    }
    let (ticked, _) = get_tower_quest_step_progress(canonical, tower_steps);
    if ticked > 0 {
        TowerQuestStatus::Berjalan
    } else {
        TowerQuestStatus::BelumDimulai
    }
}

/// Mencentang langkah `m6s3` ("Pilih satu spesialisasi...") hanya boleh
/// setelah spesialisasi dipilih.
pub fn can_tick_tower_step(
    quest_id: &str,
    step_id: &str,
    specialization: Option<&str>,
) -> bool {
    let canonical = normalize_tower_quest_id(quest_id).unwrap_or(quest_id);
    if canonical == "m6" && step_id == "m6s3" {
        return specialization.map(|s| !s.trim().is_empty()).unwrap_or(false);
    }
    true
}

/// Quest Menara bisa ditandai selesai bila: belum selesai, semua langkah
/// dicentang, dan (untuk m6) spesialisasi sudah dipilih.
pub fn can_complete_tower_quest(
    quest_id: &str,
    tower_steps: &BTreeMap<String, BTreeMap<String, bool>>,
    tower_completed: &[String],
    specialization: Option<&str>,
) -> bool {
    let canonical = normalize_tower_quest_id(quest_id).unwrap_or(quest_id);
    if tower_completed.iter().any(|c| c == canonical) {
        return false;
    }
    let Some(quest) = get_tower_quest_by_id(canonical) else {
        return false;
    };
    if canonical == "m6" && !specialization.map(|s| !s.trim().is_empty()).unwrap_or(false) {
        return false;
    }
    let step_map = tower_steps.get(canonical);
    quest
        .steps
        .iter()
        .all(|s| step_map.and_then(|m| m.get(&s.id)).copied().unwrap_or(false))
}

/// Cermin Puncak terbuka bila ke-7 quest Menara selesai.
pub fn can_unlock_cermin_puncak(tower_completed: &[String]) -> bool {
    floor6_content()
        .quests
        .iter()
        .all(|q| tower_completed.iter().any(|c| c == &q.id))
}

/// Semua 5 prompt refleksi sudah dijawab (tidak kosong).
pub fn are_all_reflections_answered(reflections: &BTreeMap<String, String>) -> bool {
    floor6_content()
        .guardian
        .reflection_prompts
        .iter()
        .all(|p| {
            reflections
                .get(&p.id)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        })
}

/// Masukan teks ringkasan Piagam ("Salin ringkasan").
#[derive(Debug, Clone, PartialEq)]
pub struct CertificateSummaryInput {
    pub player_name: String,
    pub level: i64,
    pub level_title: String,
    pub rooms_defeated: usize,
    pub total_rooms: usize,
    pub bosses_defeated: usize,
    pub total_bosses: usize,
    pub relics_count: usize,
    pub total_relics: usize,
    pub tower_quests_completed: usize,
    pub total_tower_quests: usize,
    pub specialization: Option<String>,
    pub issued_date_formatted: String,
}

/// Teks ringkasan Piagam; memakai judul, honestNote, dan closing persis
/// dari `floor6.content.json` (judul di-UPPERCASE-kan).
pub fn format_certificate_summary_text(input: &CertificateSummaryInput) -> String {
    let cert = &floor6_content().certificate;
    let spec_text = match &input.specialization {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => "Belum dipilih".to_string(),
    };
    [
        format!("=== {} ===", cert.title.to_uppercase()),
        format!("Nama Petualang: {}", input.player_name),
        format!(
            "Level & Gelar: Level {} — {}",
            input.level, input.level_title
        ),
        format!(
            "Ruang/Quest Dikalahkan: {}/{}",
            input.rooms_defeated, input.total_rooms
        ),
        format!(
            "Boss Dikalahkan: {}/{}",
            input.bosses_defeated, input.total_bosses
        ),
        format!("Jumlah Relik: {}/{}", input.relics_count, input.total_relics),
        format!(
            "Quest Menara Selesai: {}/{}",
            input.tower_quests_completed, input.total_tower_quests
        ),
        format!("Spesialisasi Pilihan: {spec_text}"),
        format!("Tanggal Terbit: {}", input.issued_date_formatted),
        String::new(),
        cert.honest_note.clone(),
        cert.closing.clone(),
    ]
    .join("\n")
}

// ============================================================================
// EKSPOR JURNAL RINGKASAN MARKDOWN (v2.1.0 — DashboardPage)
// ============================================================================

/// Satu entri ringkasan chunk yang siap diekspor ke Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    pub chunk_id: String,
    pub source_label: String,
    pub chunk_title: String,
    pub prompt: String,
    pub summary_text: String,
}

/// Nama file standar ekspor jurnal Markdown v2.1.0 (`jurnal-ringkasan-ml-dl-{todayKey}.md`).
pub fn journal_export_filename(today_key: &str) -> String {
    format!("jurnal-ringkasan-ml-dl-{today_key}.md")
}

/// Perbandingan natural/numerik menaik (setara `localeCompare(..., { numeric: true })`).
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let mut i = 0usize;
    let mut j = 0usize;

    while i < ab.len() && j < bb.len() {
        if ab[i].is_ascii_digit() && bb[j].is_ascii_digit() {
            let start_i = i;
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            let start_j = j;
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let num_a = &a[start_i..i];
            let num_b = &b[start_j..j];
            let trim_a = num_a.trim_start_matches('0');
            let trim_b = num_b.trim_start_matches('0');
            let ord = trim_a
                .len()
                .cmp(&trim_b.len())
                .then_with(|| trim_a.cmp(trim_b))
                .then_with(|| num_a.len().cmp(&num_b.len()));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let ca = ab[i].to_ascii_lowercase();
            let cb = bb[j].to_ascii_lowercase();
            let ord = ca.cmp(&cb).then_with(|| ab[i].cmp(&bb[j]));
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
        }
    }
    ab.len().cmp(&bb.len())
}

fn parse_chunk_prefix_number(chunk_id: &str, prefix: char) -> Option<u32> {
    let mut chars = chunk_id.chars();
    let first = chars.next()?;
    if !first.eq_ignore_ascii_case(&prefix) {
        return None;
    }
    let rest = chars.as_str();
    let c_pos = rest.find(['c', 'C'])?;
    if c_pos == 0 {
        return None;
    }
    let digits = &rest[..c_pos];
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<u32>().ok()
}

/// Menyelesaikan metadata satu entri ringkasan (`chunkId` + teks ringkasan)
/// mengikuti aturan `resolveJournalEntry` v2.1.0:
/// - `^t(\d+)c` → `Lantai {floorId} · Topik #{num}: {name}`
/// - `^d(\d+)c` → `Ekspansi GenAI · Topik #{num}: {name}`
/// - `^(m\d+)c` → `Menara Master ({QID}): {quest.title}`
pub fn resolve_journal_entry(chunk_id: &str, text: &str) -> JournalEntry {
    let chunk = get_lesson_chunk_by_id(chunk_id);
    let chunk_title = chunk
        .map(|c| c.title.clone())
        .unwrap_or_else(|| format!("Potongan {chunk_id}"));
    let prompt = chunk
        .map(|c| c.summary_prompt.clone())
        .unwrap_or_else(|| "Ringkasan pribadi (Tahap 7)".to_string());

    let source_label = if let Some(num) = parse_chunk_prefix_number(chunk_id, 't') {
        if let Some(topic) = topic_by_number(num) {
            format!("Lantai {} · Topik #{num}: {}", topic.floor_id, topic.name)
        } else {
            format!("Lantai {} · Topik #{num}", get_floor_for_topic_number(num))
        }
    } else if let Some(num) = parse_chunk_prefix_number(chunk_id, 'd') {
        if let Some(topic) = topic_by_number(num) {
            format!("Ekspansi GenAI · Topik #{num}: {}", topic.name)
        } else {
            format!("Ekspansi GenAI · Topik #{num}")
        }
    } else if let Some(num) = parse_chunk_prefix_number(chunk_id, 'm') {
        let qid_lower = format!("m{num}");
        let qid_upper = format!("M{num}");
        if let Some(quest) = get_tower_quest_by_id(&qid_lower) {
            format!("Menara Master ({qid_upper}): {}", quest.title)
        } else {
            format!("Menara Master ({qid_upper})")
        }
    } else {
        format!("Catatan Belajar ({chunk_id})")
    };

    JournalEntry {
        chunk_id: chunk_id.to_string(),
        source_label,
        chunk_title,
        prompt,
        summary_text: text.trim().to_string(),
    }
}

/// Mengumpulkan seluruh ringkasan non-kosong dari `state.summaries`,
/// diurutkan menaik secara natural/numerik berdasarkan `chunkId`.
pub fn collect_journal_entries(state: &GameState) -> Vec<JournalEntry> {
    let mut pairs: Vec<(&String, &String)> = state
        .summaries
        .iter()
        .filter(|(_, text)| !text.trim().is_empty())
        .collect();
    pairs.sort_by(|(a, _), (b, _)| natural_cmp(a, b));
    pairs
        .into_iter()
        .map(|(chunk_id, text)| resolve_journal_entry(chunk_id, text))
        .collect()
}

/// Memformat seluruh ringkasan belajar pemain menjadi dokumen Markdown v2.1.0
/// persis mengikuti `DashboardPage.tsx` (`handleExportJournalMarkdown`).
pub fn format_journal_markdown(state: &GameState, today_key: &str) -> String {
    let entries = collect_journal_entries(state);
    let lp = get_level_progress(state.xp);
    let perk = get_avatar_perk(&state.avatar_id);
    let spec = state
        .specialization
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Belum dipilih");

    let mut out = format!(
        "# Jurnal Ringkasan Belajar — Dungeon Belajar ML & DL\n\n\
         - **Petualang:** {}\n\
         - **Kelas Avatar:** {} ({})\n\
         - **Level & Gelar:** Level {} — {} ({} XP)\n\
         - **Spesialisasi:** {}\n\
         - **Diekspor pada:** {}\n\
         - **Total Ringkasan:** {} catatan\n",
        state.player_name,
        perk.avatar_name,
        perk.perk_name,
        lp.level,
        lp.title,
        state.xp,
        spec,
        today_key,
        entries.len(),
    );

    for entry in &entries {
        out.push_str(&format!(
            "\n---\n\n\
             ## {}\n\
             ### {} (`{}`)\n\
             > *Pertanyaan panduan:* {}\n\n\
             {}\n",
            entry.source_label,
            entry.chunk_title,
            entry.chunk_id,
            entry.prompt,
            entry.summary_text,
        ));
    }

    out
}

// ============================================================================
// DIALOG MONSTER & TOPIK TERLEMAH
// ============================================================================

/// Dialog singkat monster lantai per topik (Lantai 1–5 + Lantai 7 DLC, maks 2 kalimat).
pub fn get_monster_dialogue(topic_id: &str, fallback_flavor: &str) -> String {
    let dialogue: Option<&str> = match topic_id {
        "topic-1" => Some("Hahaha! Banyak petualang tersesat saat melihat rumus panjang, padahal rahasianya hanya menyederhanakan pecahan dan membaca kemiringan grafik!"),
        "topic-2" => Some("Jangan tertipu oleh angka rata-rata semata! Buktikan dulu apakah kamu tahu cara memperbarui peluang lewat Teorema Bayes saat bukti baru muncul!"),
        "topic-3" => Some("Nilai p-value kecil sering disalahartikan oleh pemula yang terburu-buru! Beranikah kamu menjelaskan maknanya tanpa terjebak ilusi kebetulan?"),
        "topic-4" => Some("Setiap baris dan kolom di tubuhku adalah ruang vektor! Jika kamu tak paham mengapa matriks dikalikan, langkahmu di dunia ML akan terhenti di sini!"),
        "topic-5" => Some("Rasakan curamnya lereng fungsi ini! Tanpa arah gradien dan aturan rantai, kamu hanya akan berputar-putar di puncak bukit error!"),
        "topic-6" => Some("Tabel dataku penuh nilai kosong dan angka berantakan! Bersihkan aku dengan NumPy dan pandas, lalu tunjukkan wujud asliku lewat grafik matplotlib!"),
        "topic-7" => Some("Akar-akarku membelah tanah menjadi kawasan latih, validasi, dan uji yang tak boleh saling bocor! Beranikah kau melangkah tanpa mengintip masa depan?"),
        "topic-8" => Some("Di hutan yang timpang ini, akurasi semu hanyalah fatamorgana daun kering! Tunjukkan keseimbangan presisi dan recall-mu sebelum melintas!"),
        "topic-9" => Some("Setiap dahan di tubuhku bercabang mengikuti penurunan impuritas Gini! Tebaslah ambang batas keputusanku jika kau paham rahasia kurva sigmoid!"),
        "topic-10" => Some("Kayu mentah takkan menjadi perisai kokoh tanpa pembersihan dan penyetaraan skala! Hanya fitur yang diolah tanpa kebocoran yang sanggup menembus kulitku!"),
        "topic-11" => Some("Tanpa label penunjuk jalan, gugus-gugus spora di rimba ini berkumpul menurut jarak terdekat! Temukan pusat klaster dan sumbu variansi utamaku!"),
        "topic-12" => Some("Denyut sinapsisku memadukan bobot dan bias sebelum membangkitkan gerbang aktivasi non-linear! Tanpa aktivasi yang tepat, lapisanku hanyalah bayangan garis lurus biasa!"),
        "topic-13" => Some("Aliran gradien di tubuhku tak pernah lupa dijumlahkan jika kau lalai mengosongkannya! Tunjukkan ritme lima langkah latihan PyTorch sebelum melangkah lebih dalam!"),
        "topic-14" => Some("Mataku memindai setiap petak piksel dengan filter lokal yang berbagi bobot di seluruh ruang! Bisakah kau menghitung ukuran peta fiturku setelah melintasi stride dan pooling?"),
        "topic-15" => Some("Ingatanku mengalir dari langkah waktu ke langkah waktu melalui keadaan tersembunyi yang berantai! Waspadalah terhadap gradien yang meredup di lorong urutan panjang ini!"),
        "topic-16" => Some("Setiap kepalaku menimbang Query dan Key untuk memusatkan perhatian langsung ke bagian urutan terpenting! Bagi skor dot-product dengan akar dimensi agar bobot softmax-ku tidak membeku!"),
        "topic-17" => Some("Hanya penjadwalan laju belajar, pencari AdamW, dan perisai regularisasi yang sanggup menjaga latihanku tetap stabil! Buktikan kau mampu meredam overfitting di kuil terdalam ini!"),
        "topic-18" => Some("Kontainer serverku hanya menerima model yang dikemas rapi beserta langkah prapemrosesannya! Waspadalah terhadap pergeseran distribusi data saat sistemmu berjalan di produksi!"),
        "topic-19" => Some("Sirkuit mikrokontrolerku hanya menyediakan ruang kilobyte yang sempit di flash dan RAM! Padatkan bobot float32-mu menjadi int8 dan pastikan tensor arena muat sebelum melintas!"),
        "topic-20" => Some("Dari pembacaan sensor hingga aksi perangkat, setiap milidetik dihitung dalam anggaran latensi total! Bangunlah pipa ujung-ke-ujung yang tangguh dan temukan penghambat utamanya!"),
        "topic-21" => Some("Satu commit raksasa tanpa pesan jelas atau kunci rahasia yang bocor di riwayat Git akan mengacaukan proyekmu! Tunjukkan cabang yang rapi dan barisan tes otomatis yang lulus!"),
        "topic-22" => Some("Data sensor dunia nyata penuh nilai hilang, derau, dan kelas yang timpang! Selidiki penyebab kejanggalan data dan catat kualitasnya sebelum kau berani melatih model!"),
        "topic-23" => Some("Tegangan ADC, kalibrasi dua titik, dan tingkat QoS MQTT menentukan apakah perangkatmu bertahan 24 jam! Hitung daya bateraimu dengan cermat sebelum sirkuit ini padam!"),
        "topic-24" => Some("Skor tinggi tanpa pembanding hanyalah ilusi jika kalah oleh baseline sederhana! Buktikan peningkatan relatif modelmu dan catat seed eksperimen agar hasilnya jujur serta dapat diulang!"),
        "topic-25" => Some("Semakin banyak komponen saat demo, semakin besar peluang ada yang gagal di panggung! Siapkan log yang jelas, langkah reproduksi minimal, serta rekaman cadangan sebelum hari-H!"),
        "topic-26" => Some("Waktu sepuluh menit di panggung akan habis jika kau tenggelam dalam tabel mentah! Sampaikan satu pesan per slide dan jawab pertanyaan sulit dengan jujur beserta data analisis kesalahan!"),
        "topic-27" => Some("Fitur tambahan yang terus menyelinap akan menenggelamkan proyek solomu sebelum selesai! Kunci rencana satu halaman dengan batas lingkup tertulis dan fokuslah menuntaskan MVP!"),
        "topic-28" => Some("Kata sandi bawaan dan broker terbuka adalah celah empuk bagi penyusup perangkat IoT! Terapkan enkripsi, minimisasi data pengguna, dan siapkan jawaban keamanan untuk setiap proyekmu!"),
        "topic-29" => Some("Setiap kalimat kutebas menjadi potongan subword BPE lalu kupetakan ke ruang vektor semantik! Buktikan kau sanggup membedakan kemiripan makna lewat cosine similarity!"),
        "topic-30" => Some("Suhu terlalu panas memicu halusinasi liar, terlalu dingin membuat jawabanku kaku! Kendalikan temperature, Top-p, dan causal mask sebelum melangkah lebih jauh!"),
        "topic-31" => Some("Tanpa pencarian dokumen yang tepat, jendela konteksku cepat penuh dan aku mulai mengarang fakta! Susun alur RAG yang jernih dan periksa sumbernya!"),
        "topic-32" => Some("Agen tanpa batas alat dan guardrail hanyalah golem liar yang mudah disusupi prompt injection! Tunjukkan siklus ReAct dan validasi skema MCP-mu!"),
        "topic-33" => Some("Bobot 7 miliar parameter terlalu berat untuk GPU biasa jika dilatih penuh! Ringankan memorimu dengan QLoRA berperingkat rendah dan kendalikan kabut difusi lewat CFG!"),
        "topic-34" => Some("Antara umpan kecil cepat dan harta karun jangka panjang, hanya keseimbangan eksplorasi ε dan diskon γ yang membimbing agen! Waspadalah pula terhadap serangan keamanan GenAI!"),
        _ => None,
    };
    dialogue.unwrap_or(fallback_flavor).to_string()
}

/// Ringkasan satu topik terlemah untuk seksi "Kelemahan" Dashboard.
#[derive(Debug, Clone, PartialEq)]
pub struct WeakTopicSummary {
    pub topic_id: String,
    pub number: u32,
    pub floor_id: u32,
    pub name: String,
    pub best_score_percent: i64,
    pub needs_review: bool,
}

/// Daftar topik terlemah (skor terbaik terendah dulu, lalu nomor topik),
/// maksimal `max_items` (bawaan 5).
pub fn get_weakest_topics(
    quiz_best_scores: &BTreeMap<String, i64>,
    max_items: usize,
) -> Vec<WeakTopicSummary> {
    let mut entries: Vec<WeakTopicSummary> = Vec::new();
    for (topic_id, best_score) in quiz_best_scores {
        let Some(topic) = topic_by_id(topic_id) else {
            continue;
        };
        entries.push(WeakTopicSummary {
            topic_id: topic_id.clone(),
            number: topic.number,
            floor_id: topic.floor_id,
            name: topic.name.clone(),
            best_score_percent: *best_score,
            needs_review: *best_score < 100,
        });
    }
    entries.sort_by(|a, b| {
        a.best_score_percent
            .cmp(&b.best_score_percent)
            .then(a.number.cmp(&b.number))
    });
    entries.truncate(max_items);
    entries
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::ConstRng;

    #[test]
    fn floor_content_verbatim_structures_including_dlc_floor7() {
        // Struktur verbatim v2.1.0 lantai 1–5 + Lantai 7 DLC.
        let f1 = floor_content(1).unwrap();
        assert_eq!(f1.review_status, "reviewed");
        assert_eq!(f1.floor, 1);
        assert_eq!(f1.topics.len(), 6);
        for (i, t) in f1.topics.iter().enumerate() {
            assert_eq!(t.topic_id, (i + 1) as u32);
            assert_eq!(t.spell.id, format!("s{}", i + 1));
            assert_eq!(t.quiz.len(), 5);
        }
        assert_eq!(f1.boss.name, "Raja Matematika");
        assert_eq!(f1.boss.phases.len(), 6);
        for p in &f1.boss.phases {
            assert_eq!(p.variants.len(), 2);
        }

        let f2 = floor_content(2).unwrap();
        assert_eq!(f2.review_status, "reviewed");
        assert_eq!(f2.floor, 2);
        assert_eq!(f2.topics.len(), 5);
        for (i, t) in f2.topics.iter().enumerate() {
            assert_eq!(t.topic_id, (i + 7) as u32);
            assert_eq!(t.spell.id, format!("s{}", i + 7));
            assert_eq!(t.quiz.len(), 5);
        }
        assert_eq!(f2.boss.name, "Golem Hutan Keputusan");
        assert_eq!(f2.boss.phases.len(), 6);
        let phase6 = &f2.boss.phases[5];
        assert_eq!(phase6.phase, 6);
        assert_eq!(phase6.title.as_deref(), Some("Gema Lantai 1"));
        assert_eq!(
            get_effective_boss_spell_id(phase6, Some(&phase6.variants[0])),
            "s5"
        );
        assert_eq!(
            get_effective_boss_spell_id(phase6, Some(&phase6.variants[1])),
            "s2"
        );

        let f3 = floor_content(3).unwrap();
        assert_eq!(f3.review_status, "reviewed");
        assert_eq!(f3.floor, 3);
        assert_eq!(f3.topics.len(), 6);
        for (i, t) in f3.topics.iter().enumerate() {
            assert_eq!(t.topic_id, (i + 12) as u32);
            assert_eq!(t.spell.id, format!("s{}", i + 12));
            assert_eq!(t.quiz.len(), 5);
        }
        assert_eq!(f3.topics[0].mini_lab.as_deref(), Some("neuron"));
        assert_eq!(f3.topics[4].mini_lab.as_deref(), Some("softmax"));
        assert_eq!(f3.boss.name, "Hydra Arsitek Neural");
        assert_eq!(f3.boss.phases.len(), 7);
        assert_eq!(get_total_boss_phases(3), 7);
        assert_eq!(get_initial_boss_potions(3), 3);
        assert_eq!(get_initial_boss_potions(2), 2);
        let phase7 = &f3.boss.phases[6];
        assert_eq!(phase7.phase, 7);
        assert_eq!(phase7.title.as_deref(), Some("Gema Lantai 1-2"));
        assert_eq!(
            get_effective_boss_spell_id(phase7, Some(&phase7.variants[0])),
            "s5"
        );
        assert_eq!(
            get_effective_boss_spell_id(phase7, Some(&phase7.variants[1])),
            "s8"
        );

        let f4 = floor_content(4).unwrap();
        assert_eq!(f4.review_status, "reviewed");
        assert_eq!(f4.floor, 4);
        assert_eq!(f4.topics.len(), 3);
        for (i, t) in f4.topics.iter().enumerate() {
            assert_eq!(t.topic_id, (i + 18) as u32);
            assert_eq!(t.spell.id, format!("s{}", i + 18));
            assert_eq!(t.quiz.len(), 5);
        }
        assert_eq!(f4.topics[0].mini_lab, None);
        assert_eq!(f4.topics[1].mini_lab.as_deref(), Some("quant"));
        assert_eq!(f4.topics[2].mini_lab.as_deref(), Some("latency"));
        assert_eq!(f4.boss.name, "Kolosus Mecha-IoT");
        assert_eq!(f4.boss.phases.len(), 5);
        assert_eq!(get_total_boss_phases(4), 5);
        assert_eq!(get_initial_boss_potions(4), 2);

        let f5 = floor_content(5).unwrap();
        assert_eq!(f5.review_status, "reviewed-wave2");
        assert_eq!(f5.floor, 5);
        assert_eq!(f5.topics.len(), 8);
        assert_eq!(f5.boss.name, "Raja Deadline Agung");
        assert_eq!(f5.boss.phases.len(), 8);
        assert_eq!(get_total_boss_phases(5), 8);
        assert_eq!(get_initial_boss_potions(5), 3);

        // Lantai 7 DLC
        let f7 = floor_content(7).unwrap();
        assert_eq!(f7.review_status, "reviewed-v2");
        assert_eq!(f7.floor, 7);
        assert_eq!(f7.topics.len(), 6);
        for (i, t) in f7.topics.iter().enumerate() {
            assert_eq!(t.topic_id, (i + 29) as u32);
            assert_eq!(t.spell.id, format!("s{}", i + 29));
            assert_eq!(t.quiz.len(), 5);
        }
        assert_eq!(f7.boss.name, "Ilusionis Halusinasi Agung");
        assert_eq!(f7.boss.phases.len(), 5);
        assert_eq!(get_total_boss_phases(7), 5);
        assert_eq!(get_initial_boss_potions(7), 3);
        assert_eq!(
            get_effective_boss_spell_id(&f7.boss.phases[0], Some(&f7.boss.phases[0].variants[1])),
            "s29"
        );
        assert_eq!(get_topic_content("topic-29").unwrap().floor_id, 7);
        assert_eq!(get_topic_content("topic-34").unwrap().floor_id, 7);
        assert_eq!(get_floor_for_topic_number(29), 7);
        assert_eq!(get_floor_for_topic_number(34), 7);

        // 34 mantra total (28 inti + 6 DLC), semua memiliki warna unik.
        let all_spells = get_all_spells();
        assert_eq!(all_spells.len(), 34);
        assert_eq!(get_core_spells().len(), 28);
        assert_eq!(get_spells_by_floor(7).len(), 6);
        let mut colors: Vec<&str> = all_spells
            .iter()
            .filter_map(|s| spell_visual(&s.id).map(|v| v.color))
            .collect();
        colors.sort_unstable();
        colors.dedup();
        assert_eq!(colors.len(), 34);

        let unlocked = get_unlocked_spells(&["s1".to_string(), "s29".to_string(), "s34".to_string()]);
        assert_eq!(unlocked.len(), 3);
        assert!(unlocked.iter().any(|s| s.id == "s29" && s.floor_id == 7));
        assert!(unlocked.iter().any(|s| s.id == "s34" && s.floor_id == 7));
    }

    #[test]
    fn avatar_perks_aliases_and_battle_hints() {
        let alch = get_avatar_perk("alchemist");
        assert_eq!(alch.avatar_name, "Penyihir Tensor");
        assert_eq!(alch.perk_name, "Mata Grimoire");
        assert_eq!(alch.free_formula_peek_per_boss, 1);
        assert_eq!(alch.review_xp_multiplier, 1.0);
        assert_eq!(alch.battle_hint_shields, 0);
        assert_eq!(alch.extra_boss_potions, 0);
        assert_eq!(get_avatar_perk("tensor-mage"), alch);
        assert_eq!(get_avatar_perk("unknown-id"), alch);

        let knight = get_avatar_perk("data-knight");
        assert_eq!(knight.avatar_id, "knight");
        assert_eq!(knight.avatar_name, "Ksatria Data");
        assert_eq!(knight.perk_name, "Disiplin Ulasan");
        assert_eq!(knight.review_xp_multiplier, 1.5);

        let ranger = get_avatar_perk("sensor-archer");
        assert_eq!(ranger.avatar_id, "ranger");
        assert_eq!(ranger.avatar_name, "Pemanah Sensor");
        assert_eq!(ranger.perk_name, "Radar Petunjuk");
        assert_eq!(ranger.battle_hint_shields, 1);

        let tinker = get_avatar_perk("circuit-engineer");
        assert_eq!(tinker.avatar_id, "tinker");
        assert_eq!(tinker.avatar_name, "Insinyur Sirkuit");
        assert_eq!(tinker.perk_name, "Kapasitor Cadangan");
        assert_eq!(tinker.extra_boss_potions, 1);

        // Petunjuk pertempuran bekerja untuk Lantai 1–5 dan Lantai 7 DLC.
        let h1 = get_battle_hint_for_topic("topic-1").unwrap();
        assert!(!h1.is_empty());
        let h29 = get_battle_hint_for_topic("topic-29").unwrap();
        assert!(h29.contains("BPE"));
        assert!(get_battle_hint_for_topic("topic-99").is_none());
    }

    #[test]
    fn active_relic_effects_catalog_dedup_caps_and_effective_boss_potions() {
        assert_eq!(RELIC_EFFECT_CATALOG.len(), 21);

        // Deduplikasi: duplikat tidak dihitung dua kali.
        let dup = get_active_relic_effects(&[
            "relic-boss-1".to_string(),
            "relic-boss-1".to_string(),
            "relic-boss-7".to_string(),
        ]);
        assert_eq!(dup.extra_memory_potions, 1);
        assert_eq!(dup.elimination_lens_uses, 1);
        assert_eq!(dup.bonus_review_xp_pct, 10);
        assert!(!dup.streak_shield_enabled);

        // Semua 21 relik: terbatasi oleh cap (3 potions, 3 lens, 50% review XP, shield true).
        let all_ids: Vec<String> = RELIC_EFFECT_CATALOG
            .iter()
            .map(|e| e.relic_id.to_string())
            .collect();
        let maxed = get_active_relic_effects(&all_ids);
        assert_eq!(maxed.extra_memory_potions, 3);
        assert_eq!(maxed.elimination_lens_uses, 3);
        assert_eq!(maxed.bonus_review_xp_pct, 50);
        assert!(maxed.streak_shield_enabled);

        // Efektif ramuan boss = base(F7=3) + tinker(+1) + relic-boss-1(+1) + reviewPotions(2) = 7.
        let eff = get_effective_boss_potions(7, "tinker", &["relic-boss-1".to_string()], 2);
        assert_eq!(eff, 7);
        // Lantai 1 (base=2) + alchemist(0) + tanpa relik(0) + 0 review = 2.
        assert_eq!(get_effective_boss_potions(1, "alchemist", &[], 0), 2);
    }

    #[test]
    fn journal_markdown_export_matches_v21_format_and_natural_sort() {
        let mut state = GameState {
            player_name: "Ratu Tensor".to_string(),
            avatar_id: "knight".to_string(),
            xp: 600, // Lv 4 -> Pembaca Rumus (60*(4-1)^2 = 540)
            specialization: Some("TinyML & Edge AI".to_string()),
            ..GameState::default()
        };
        state.summaries.insert("t10c1".to_string(), "Catatan topik sepuluh.".to_string());
        state.summaries.insert("t2c1".to_string(), "Catatan topik dua.".to_string());
        state.summaries.insert("d29c1".to_string(), "Tokenisasi BPE & cosine.".to_string());
        state.summaries.insert("m1c1".to_string(), "Ringkasan teori menara.".to_string());
        state.summaries.insert("t1c1".to_string(), "   ".to_string()); // kosong -> diabaikan

        let entries = collect_journal_entries(&state);
        assert_eq!(entries.len(), 4);
        // Urutan natural ascending: d29c1, m1c1, t2c1, t10c1 (bukan t10c1 sebelum t2c1!).
        let ids: Vec<&str> = entries.iter().map(|e| e.chunk_id.as_str()).collect();
        assert_eq!(ids, vec!["d29c1", "m1c1", "t2c1", "t10c1"]);
        assert!(entries[0]
            .source_label
            .starts_with("Ekspansi GenAI · Topik #29:"));
        assert!(entries[1].source_label.starts_with("Menara Master (M1):"));
        assert!(entries[2].source_label.starts_with("Lantai 1 · Topik #2:"));
        assert!(entries[3].source_label.starts_with("Lantai 2 · Topik #10:"));

        let md = format_journal_markdown(&state, "2026-12-18");
        assert_eq!(
            journal_export_filename("2026-12-18"),
            "jurnal-ringkasan-ml-dl-2026-12-18.md"
        );
        assert!(md.starts_with("# Jurnal Ringkasan Belajar — Dungeon Belajar ML & DL\n"));
        assert!(md.contains("- **Petualang:** Ratu Tensor\n"));
        assert!(md.contains("- **Kelas Avatar:** Ksatria Data (Disiplin Ulasan)\n"));
        assert!(md.contains("- **Level & Gelar:** Level 4 — Pembaca Rumus (600 XP)\n"));
        assert!(md.contains("- **Spesialisasi:** TinyML & Edge AI\n"));
        assert!(md.contains("- **Diekspor pada:** 2026-12-18\n"));
        assert!(md.contains("- **Total Ringkasan:** 4 catatan\n"));
        assert!(md.contains(&format!("## {}\n", entries[0].source_label)));
        assert!(md.contains(&format!("### {} (`d29c1`)\n", entries[0].chunk_title)));
        assert!(md.contains(&format!("> *Pertanyaan panduan:* {}\n\nTokenisasi BPE & cosine.\n", entries[0].prompt)));
    }

    #[test]
    fn mini_lab_math_helpers() {
        let neuron = compute_neuron_mini_lab(2.0, -1.0, 1.5, 2.0, -0.5);
        assert_eq!(neuron.z, 0.5);
        assert_eq!(neuron.relu, 0.5);
        assert!(neuron.sigmoid > 0.62 && neuron.sigmoid < 0.63);

        let neg = compute_neuron_mini_lab(-2.0, -1.0, 1.0, 1.0, 0.0);
        assert_eq!(neg.z, -3.0);
        assert_eq!(neg.relu, 0.0);

        let sm_equal = compute_softmax_mini_lab(0.0, 0.0, 0.0);
        assert!((sm_equal.sum - 1.0).abs() < 1e-9);
        assert!((sm_equal.probabilities[0] - 1.0 / 3.0).abs() < 1e-6);

        let sm_ex = compute_softmax_mini_lab(2.0, 1.0, 0.0);
        assert!((sm_ex.sum - 1.0).abs() < 1e-9);
        assert!((sm_ex.probabilities[0] - 0.665).abs() < 0.01);
        assert!((sm_ex.probabilities[1] - 0.244).abs() < 0.01);
        assert!((sm_ex.probabilities[2] - 0.09).abs() < 0.01);

        let quant_float =
            compute_quant_mini_lab(50000.0, QuantDataType::Float32, 1000.0, 256.0, 50.0);
        assert_eq!(quant_float.bytes_per_parameter, 4);
        assert_eq!(quant_float.model_size_bytes, 200000.0);
        assert_eq!(quant_float.model_size_kb, 200.0);
        assert!(quant_float.fits_in_flash);
        assert!(quant_float.fits_in_ram);
        assert_eq!(quant_float.flash_status, "Muat di flash");
        assert_eq!(quant_float.ram_status, "Muat di RAM");

        let quant_int8 = compute_quant_mini_lab(50000.0, QuantDataType::Int8, 40.0, 256.0, 300.0);
        assert_eq!(quant_int8.bytes_per_parameter, 1);
        assert_eq!(quant_int8.model_size_kb, 50.0);
        assert!(!quant_int8.fits_in_flash);
        assert!(!quant_int8.fits_in_ram);

        let lat_within = compute_latency_mini_lab(15.0, 10.0, 35.0, 20.0, 100.0);
        assert_eq!(lat_within.total_ms, 80.0);
        assert!(lat_within.within_budget);
        assert_eq!(lat_within.status_text, "Sisa 20 ms");

        let lat_over = compute_latency_mini_lab(40.0, 30.0, 50.0, 20.0, 100.0);
        assert_eq!(lat_over.total_ms, 140.0);
        assert!(!lat_over.within_budget);
        assert_eq!(lat_over.status_text, "Melebihi 40 ms");
    }

    #[test]
    fn shuffle_options_by_identity_keeps_correctness() {
        let options = vec![
            "1/3".to_string(),
            "1/4".to_string(),
            "1/6".to_string(),
            "3/4".to_string(),
        ];
        let shuffled = shuffle_options_by_identity(&options, 1, &mut ConstRng(0.01));
        assert_eq!(shuffled.len(), 4);
        let correct: Vec<&ShuffledOption> =
            shuffled.iter().filter(|o| o.is_correct).collect();
        assert_eq!(correct.len(), 1);
        assert_eq!(correct[0].text, "1/4");
        assert_eq!(correct[0].original_index, 1);
    }

    #[test]
    fn battle_deck_echo_rules_floors_1_4_5_and_7_dlc() {
        let empty_stats: BTreeMap<String, QuestionStat> = BTreeMap::new();

        let deck_no_defeated =
            build_floor1_battle_deck("topic-1", &[], &empty_stats, &mut ConstRng(0.5));
        assert_eq!(deck_no_defeated.len(), 5);
        assert_eq!(deck_no_defeated.iter().filter(|q| q.is_echo).count(), 0);

        let deck_with_echo = build_floor1_battle_deck(
            "topic-2",
            &["topic-1".to_string()],
            &empty_stats,
            &mut ConstRng(0.5),
        );
        assert_eq!(deck_with_echo.len(), 6);
        let echoes: Vec<&PreparedBattleQuestion> =
            deck_with_echo.iter().filter(|q| q.is_echo).collect();
        assert_eq!(echoes.len(), 1);
        assert_eq!(echoes[0].roadmap_topic_id, "topic-1");

        // Lantai 4, rng 0.3 (< 0.6): gema dari lantai sebelumnya (topic-12).
        let deck_f4_earlier = build_battle_deck(
            "topic-19",
            &["topic-12".to_string(), "topic-18".to_string()],
            &empty_stats,
            &mut ConstRng(0.3),
        );
        let echo_earlier = deck_f4_earlier.iter().find(|q| q.is_echo).unwrap();
        assert_eq!(echo_earlier.floor_id, 3);
        assert_eq!(echo_earlier.roadmap_topic_id, "topic-12");

        // Lantai 4, rng 0.85 (>= 0.6): gema dari lantai saat ini (topic-18).
        let deck_f4_current = build_battle_deck(
            "topic-19",
            &["topic-12".to_string(), "topic-18".to_string()],
            &empty_stats,
            &mut ConstRng(0.85),
        );
        let echo_current = deck_f4_current.iter().find(|q| q.is_echo).unwrap();
        assert_eq!(echo_current.floor_id, 4);
        assert_eq!(echo_current.roadmap_topic_id, "topic-18");

        // Lantai 5: gema dari SEMUA lantai yang sudah dikalahkan.
        let deck_f5_any = build_battle_deck(
            "topic-22",
            &["topic-21".to_string(), "topic-3".to_string()],
            &empty_stats,
            &mut ConstRng(0.5),
        );
        assert_eq!(deck_f5_any.len(), 6);

        // Lantai 7 DLC: 5 soal + 1 gema dari lantai 7 / sebelumnya.
        let deck_f7 = build_battle_deck(
            "topic-30",
            &["topic-29".to_string()],
            &empty_stats,
            &mut ConstRng(0.5),
        );
        assert_eq!(deck_f7.len(), 6);
        let echo_f7 = deck_f7.iter().find(|q| q.is_echo).unwrap();
        assert_eq!(echo_f7.floor_id, 7);
        assert_eq!(echo_f7.roadmap_topic_id, "topic-29");
    }

    #[test]
    fn dojo_weight_and_floor4_and_dlc_inclusion() {
        let mut stat = update_question_stat(None, false);
        assert_eq!(stat.wrong, 1);
        assert_eq!(stat.correct_streak, 0);
        assert_eq!(calculate_question_weight(Some(&stat)), 3);

        stat = update_question_stat(Some(&stat), false);
        assert_eq!(calculate_question_weight(Some(&stat)), 5);

        stat = update_question_stat(Some(&stat), true);
        assert_eq!(calculate_question_weight(Some(&stat)), 4);

        let mut stats: BTreeMap<String, QuestionStat> = BTreeMap::new();
        stats.insert("t18q1".to_string(), stat);
        let dojo_set = build_dojo_question_set(
            &[
                "topic-1".to_string(),
                "topic-7".to_string(),
                "topic-12".to_string(),
                "topic-18".to_string(),
                "topic-29".to_string(),
            ],
            &stats,
            10,
            &mut ConstRng(0.95),
        );
        assert_eq!(dojo_set.len(), 10);
        assert!(dojo_set.iter().any(|q| q.question.floor_id == 7));
    }

    #[test]
    fn battle_evaluation_crit_and_boss_rules() {
        assert!(evaluate_floor1_battle(4, 5).passed_quiz);
        assert!(!evaluate_floor1_battle(3, 5).passed_quiz);

        assert_eq!(calculate_room_crit_bonus_xp(150, false), 15);
        assert_eq!(calculate_room_crit_bonus_xp(150, true), 0);

        assert_eq!(get_next_boss_variant_index(None), 0);
        assert_eq!(get_next_boss_variant_index(Some(0)), 1);
        assert_eq!(get_next_boss_variant_index(Some(1)), 0);

        assert_eq!(recover_boss_after_faint(&[1, 2, 3]), vec![1, 2]);
        assert!(recover_boss_after_faint(&[]).is_empty());
    }

    #[test]
    fn floor6_tower_rules_and_certificate() {
        let f6 = floor6_content();
        assert_eq!(f6.review_status, "reviewed-wave2");
        assert_eq!(f6.floor, 6);
        assert!(f6.steps_are_suggestions);
        assert_eq!(f6.quests.len(), 7);
        assert_eq!(f6.specializations.len(), 5);
        assert_eq!(f6.guardian.name, "Cermin Puncak");
        assert_eq!(f6.guardian.reflection_prompts.len(), 5);
        assert_eq!(f6.certificate.title, "Piagam Penyelesai Peta Belajar");
        assert_eq!(tower_relics().len(), 7);

        for q in &f6.quests {
            assert_eq!(q.xp, 150);
            assert!(!q.relic.is_empty());
            assert!(q.steps.len() >= 4);
        }

        // Alias normalization master-1 / tower-1 -> m1.
        assert_eq!(get_tower_quest_by_id("master-1").unwrap().id, "m1");
        assert_eq!(get_tower_quest_by_id("tower-1").unwrap().id, "m1");
        assert_eq!(get_tower_relic_id("master-3"), "relic-m3");

        assert_eq!(
            get_tower_quest_status("m1", &BTreeMap::new(), &[]),
            TowerQuestStatus::BelumDimulai
        );
        let mut steps_m1: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
        steps_m1.insert(
            "m1".to_string(),
            [("m1s1".to_string(), true)].into_iter().collect(),
        );
        assert_eq!(
            get_tower_quest_status("m1", &steps_m1, &[]),
            TowerQuestStatus::Berjalan
        );
        assert_eq!(
            get_tower_quest_status("m1", &steps_m1, &["m1".to_string()]),
            TowerQuestStatus::Selesai
        );

        assert!(!can_tick_tower_step("m6", "m6s3", None));
        assert!(!can_tick_tower_step("m6", "m6s3", Some("")));
        assert!(can_tick_tower_step("m6", "m6s3", Some("TinyML")));
        assert!(can_tick_tower_step("m6", "m6s1", None));

        assert!(!can_unlock_cermin_puncak(&[
            "m1".to_string(),
            "m2".to_string(),
            "m3".to_string(),
            "m4".to_string(),
            "m5".to_string(),
            "m6".to_string(),
        ]));
        assert!(can_unlock_cermin_puncak(&[
            "m1".to_string(),
            "m2".to_string(),
            "m3".to_string(),
            "m4".to_string(),
            "m5".to_string(),
            "m6".to_string(),
            "m7".to_string(),
        ]));

        let mut refl: BTreeMap<String, String> = BTreeMap::new();
        refl.insert("r1".to_string(), "A".to_string());
        refl.insert("r2".to_string(), "B".to_string());
        refl.insert("r3".to_string(), "C".to_string());
        refl.insert("r4".to_string(), "D".to_string());
        assert!(!are_all_reflections_answered(&refl));
        refl.insert("r5".to_string(), "   ".to_string());
        assert!(!are_all_reflections_answered(&refl));
        refl.insert("r5".to_string(), "E".to_string());
        assert!(are_all_reflections_answered(&refl));

        let cert_text = format_certificate_summary_text(&CertificateSummaryInput {
            player_name: "Alya Tensor".to_string(),
            level: 14,
            level_title: "Grandmaster ML/DL".to_string(),
            rooms_defeated: 28,
            total_rooms: 28,
            bosses_defeated: 5,
            total_bosses: 5,
            relics_count: 20,
            total_relics: 20,
            tower_quests_completed: 7,
            total_tower_quests: 7,
            specialization: Some("TinyML".to_string()),
            issued_date_formatted: "31 Oktober 2026".to_string(),
        });
        assert!(cert_text.contains("PIAGAM PENYELESAI PETA BELAJAR"));
        assert!(cert_text.contains("TinyML"));
        assert!(cert_text.contains(&f6.certificate.honest_note));
        assert!(cert_text.contains(&f6.certificate.closing));

        // Dialog monster: ada untuk 34 topik (incl. Lantai 7), fallback bila tidak dikenal.
        assert!(get_monster_dialogue("topic-1", "").contains("pecahan"));
        assert!(get_monster_dialogue("topic-29", "").contains("BPE"));
        assert!(get_monster_dialogue("topic-34", "").contains("eksplorasi"));
        assert_eq!(get_monster_dialogue("topic-99", "Rasa"), "Rasa");

        // Topik terlemah: skor terendah dulu, lalu nomor topik.
        let mut scores: BTreeMap<String, i64> = BTreeMap::new();
        scores.insert("topic-3".to_string(), 60);
        scores.insert("topic-1".to_string(), 60);
        scores.insert("topic-2".to_string(), 100);
        let weakest = get_weakest_topics(&scores, 5);
        assert_eq!(weakest.len(), 3);
        assert_eq!(weakest[0].topic_id, "topic-1");
        assert!(weakest[0].needs_review);
        assert_eq!(weakest[1].topic_id, "topic-3");
        assert_eq!(weakest[2].topic_id, "topic-2");
        assert!(!weakest[2].needs_review);
    }
}

