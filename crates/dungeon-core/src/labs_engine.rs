//! Pure deterministic Rust math, simulation, evaluator, and reveal-solution engine
//! for all 5 interactive v2.1.0 exercise engines:
//!
//! 1. **Slider Labs** (`SliderLabKind`, all 12 labs: `neuron`, `softmax`, `quant`,
//!    `latency`, `expLog`, `svd`, `gradient`, `overfit`, `lora`, `rlGrid`,
//!    `diffusion`, `llmSampling`).
//! 2. **Predict Sandboxes** (`SandboxKind`, all 7 canvases: `matrix-mult`,
//!    `regression-mse`, `threshold-roc-pr` [+ outlier MAE/RMSE/R² tab],
//!    `svm-margin`, `backprop-flow`, `attention-web`, `causal-mask`).
//! 3. **SpotTheBug** (`evaluate_spot_the_bug`).
//! 4. **PipelineBuilder** (`shuffle_pipeline_indices`, `detect_pipeline_live_warning`,
//!    `evaluate_pipeline_builder`).
//! 5. **ScenarioBranch** (`evaluate_scenario_branch`, `optimal_scenario_choices`).
//!
//! Zero Android/egui dependencies (`std`, `serde`, `serde_json` only). Every constant,
//! sprite pixel, matrix, PRNG seed, formula, and pass condition mirrors v2.1.0
//! (`InteractiveLabs.tsx` + `lessonEngine.ts` + `spellbookEngine.ts`) bit-for-bit.

use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

// ============================================================================
// SHARED HELPERS: DETERMINISTIC PRNG, ROUNDING, AND JSON PARAM LOOKUP
// ============================================================================

/// Alias for JSON parameter/config object maps (`params` / `config`).
pub type ParamMap = serde_json::Map<String, serde_json::Value>;

/// Shared evaluation result with pass flag and Indonesian feedback message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvalOutcome {
    pub passed: bool,
    pub feedback: String,
}

/// Extracts an object map reference from an optional `serde_json::Value`.
pub fn param_map_from_value(value: Option<&serde_json::Value>) -> Option<&ParamMap> {
    value.and_then(serde_json::Value::as_object)
}

/// FNV-1a 32-bit hash matching JS `hashSeed(str)` (UTF-16 code units).
pub fn fnv1a_32(seed: &str) -> u32 {
    let mut h: u32 = 2_166_136_261;
    for unit in seed.encode_utf16() {
        h ^= u32::from(unit);
        h = h.wrapping_mul(16_777_619);
    }
    h
}

/// Seeded Mulberry32 PRNG matching JS `createSeededRng(seedStr)` bit-for-bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mulberry32 {
    state: u32,
}

impl Mulberry32 {
    /// Creates a Mulberry32 instance seeded via FNV-1a 32-bit hash of `seed`.
    pub fn from_seed_str(seed: &str) -> Self {
        let h = fnv1a_32(seed);
        Self {
            state: if h == 0 { 123_456_789 } else { h },
        }
    }

    /// Advances the PRNG and returns the raw unsigned 32-bit output.
    pub fn next_u32(&mut self) -> u32 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let a = self.state;
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        t ^ (t >> 14)
    }

    /// Advances the PRNG and returns a uniform double in `[0.0, 1.0)`.
    pub fn next_f64(&mut self) -> f64 {
        f64::from(self.next_u32()) / 4_294_967_296.0
    }
}

/// JavaScript `Math.round(x)` semantics (ties toward +infinity).
pub fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let rounded = (x + 0.5).floor();
    if rounded == 0.0 {
        0.0
    } else {
        rounded
    }
}

/// JavaScript `Number(val.toFixed(decimals))` semantics: exact decimal string
/// conversion of the IEEE-754 double rounded half-away-from-zero.
pub fn round_fixed(val: f64, decimals: usize) -> f64 {
    if !val.is_finite() {
        return 0.0;
    }
    let negative = val.is_sign_negative();
    let abs_val = val.abs();
    if decimals > 15 || abs_val >= 1e15 {
        return val;
    }

    // Format with 16 extra decimal places so binary representations slightly below
    // a midpoint (e.g. 0.07 + 0.03 + 0.725 = 0.824999999999999956) round down to 0.82
    // while exact midpoints (e.g. 0.125) round away from zero to 0.13, matching V8.
    let extra = 16usize;
    let formatted = format!("{:.*}", decimals + extra, abs_val);
    let mut parts = formatted.split('.');
    let int_part = parts.next().unwrap_or("0");
    let frac_part = parts.next().unwrap_or("");
    let frac_bytes = frac_part.as_bytes();

    let round_up = frac_bytes
        .get(decimals)
        .copied()
        .is_some_and(|b| b >= b'5');

    let mut digits: Vec<u8> = Vec::with_capacity(int_part.len() + decimals + 1);
    digits.extend_from_slice(int_part.as_bytes());
    let frac_take = decimals.min(frac_bytes.len());
    digits.extend_from_slice(&frac_bytes[..frac_take]);
    digits.resize(digits.len() + (decimals - frac_take), b'0');

    if round_up {
        let mut carry = true;
        for d in digits.iter_mut().rev() {
            if !carry {
                break;
            }
            if *d < b'9' {
                *d += 1;
                carry = false;
            } else {
                *d = b'0';
            }
        }
        if carry {
            digits.insert(0, b'1');
        }
    }

    let split_at = digits.len().saturating_sub(decimals);
    let mut out = String::with_capacity(digits.len() + 2);
    if negative {
        out.push('-');
    }
    for &b in &digits[..split_at] {
        out.push(char::from(b));
    }
    if decimals > 0 {
        out.push('.');
        for &b in &digits[split_at..] {
            out.push(char::from(b));
        }
    }

    let parsed = out.parse::<f64>().unwrap_or(val);
    if parsed == 0.0 {
        0.0
    } else {
        parsed
    }
}

/// Reads an optional finite `f64` from the first matching key in `params`.
pub fn read_opt_num(params: Option<&ParamMap>, keys: &[&str]) -> Option<f64> {
    let map = params?;
    for &key in keys {
        if let Some(val) = map.get(key) {
            if let Some(n) = val.as_f64() {
                if n.is_finite() {
                    return Some(n);
                }
            }
            if let Some(s) = val.as_str() {
                let trimmed = s.trim();
                if !trimmed.is_empty() {
                    if let Ok(n) = trimmed.parse::<f64>() {
                        if n.is_finite() {
                            return Some(n);
                        }
                    }
                }
            }
        }
    }
    None
}

/// Reads a finite `f64` from the first matching key in `params`, or `fallback`.
pub fn read_num(params: Option<&ParamMap>, keys: &[&str], fallback: f64) -> f64 {
    read_opt_num(params, keys).unwrap_or(fallback)
}

/// Reads a non-empty trimmed string slice from the first matching key in `params`.
pub fn read_str<'a>(params: Option<&'a ParamMap>, keys: &[&str], fallback: &'a str) -> &'a str {
    let Some(map) = params else {
        return fallback;
    };
    for &key in keys {
        if let Some(s) = map.get(key).and_then(serde_json::Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return trimmed;
            }
        }
    }
    fallback
}

/// Reads a boolean from the first matching key in `params`, or `fallback`.
pub fn read_bool(params: Option<&ParamMap>, keys: &[&str], fallback: bool) -> bool {
    let Some(map) = params else {
        return fallback;
    };
    for &key in keys {
        if let Some(b) = map.get(key).and_then(serde_json::Value::as_bool) {
            return b;
        }
    }
    fallback
}

/// Combines `targetLabel`, `prompt`, and optional `question` into lowercased target text
/// identically to `InteractiveLabs.tsx:1229`.
pub fn make_target_text(target_label: &str, prompt: &str, question: Option<&str>) -> String {
    format!("{target_label} {prompt} {}", question.unwrap_or("")).to_lowercase()
}

fn format_clean_number(v: f64) -> String {
    let clean = if v == 0.0 { 0.0 } else { v };
    format!("{clean}")
}

fn deserialize_opt_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<bool>::deserialize(deserializer)?.unwrap_or(false))
}

// ============================================================================
// PART 1: ALL 12 SLIDER LABS
// ============================================================================

/// Canonical identifier for all 12 v2.1.0 interactive Slider Labs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SliderLabKind {
    #[serde(rename = "neuron")]
    Neuron,
    #[serde(rename = "softmax")]
    Softmax,
    #[serde(rename = "quant")]
    Quant,
    #[serde(rename = "latency")]
    Latency,
    #[serde(rename = "expLog")]
    ExpLog,
    #[serde(rename = "svd")]
    Svd,
    #[serde(rename = "gradient")]
    Gradient,
    #[serde(rename = "overfit")]
    Overfit,
    #[serde(rename = "lora")]
    Lora,
    #[serde(rename = "rlGrid")]
    RlGrid,
    #[serde(rename = "diffusion")]
    Diffusion,
    #[serde(rename = "llmSampling")]
    LlmSampling,
}

impl SliderLabKind {
    /// All 12 slider labs in canonical order.
    pub const ALL: [SliderLabKind; 12] = [
        SliderLabKind::Neuron,
        SliderLabKind::Softmax,
        SliderLabKind::Quant,
        SliderLabKind::Latency,
        SliderLabKind::ExpLog,
        SliderLabKind::Svd,
        SliderLabKind::Gradient,
        SliderLabKind::Overfit,
        SliderLabKind::Lora,
        SliderLabKind::RlGrid,
        SliderLabKind::Diffusion,
        SliderLabKind::LlmSampling,
    ];

    /// Canonical v2.1.0 `labId` string.
    pub const fn as_str(self) -> &'static str {
        match self {
            SliderLabKind::Neuron => "neuron",
            SliderLabKind::Softmax => "softmax",
            SliderLabKind::Quant => "quant",
            SliderLabKind::Latency => "latency",
            SliderLabKind::ExpLog => "expLog",
            SliderLabKind::Svd => "svd",
            SliderLabKind::Gradient => "gradient",
            SliderLabKind::Overfit => "overfit",
            SliderLabKind::Lora => "lora",
            SliderLabKind::RlGrid => "rlGrid",
            SliderLabKind::Diffusion => "diffusion",
            SliderLabKind::LlmSampling => "llmSampling",
        }
    }
}

/// Normalizes any raw `labId` string or alias into one of the 12 `SliderLabKind`s,
/// matching `normalizeLabId` in `InteractiveLabs.tsx:91-106`.
pub fn normalize_lab_id(raw: &str) -> SliderLabKind {
    let clean: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
        .collect();

    if clean.contains("neuron") || clean.contains("relu") || clean.contains("sigmoid") {
        SliderLabKind::Neuron
    } else if clean.contains("softmax") {
        SliderLabKind::Softmax
    } else if clean.contains("quant") {
        SliderLabKind::Quant
    } else if clean.contains("latency") || clean.contains("latensi") {
        SliderLabKind::Latency
    } else if clean.contains("explog") || clean.contains("log") || clean.contains("exp") {
        SliderLabKind::ExpLog
    } else if clean.contains("svd") || clean.contains("rank") {
        SliderLabKind::Svd
    } else if clean.contains("grad") {
        SliderLabKind::Gradient
    } else if clean.contains("overfit") || clean.contains("reg") || clean.contains("earlystop") {
        SliderLabKind::Overfit
    } else if clean.contains("lora") || clean.contains("qlora") || clean.contains("vram") {
        SliderLabKind::Lora
    } else if clean.contains("rl") || clean.contains("slime") || clean.contains("grid") {
        SliderLabKind::RlGrid
    } else if clean.contains("diffus") || clean.contains("denois") {
        SliderLabKind::Diffusion
    } else if clean.contains("sampl") || clean.contains("temp") || clean.contains("llm") {
        SliderLabKind::LlmSampling
    } else {
        SliderLabKind::Neuron
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 1: NEURON
// ----------------------------------------------------------------------------

/// State for the Neuron activation slider lab (`[-3.0, 3.0]`, step `0.5`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NeuronState {
    pub x1: f64,
    pub x2: f64,
    pub w1: f64,
    pub w2: f64,
    pub b: f64,
}

impl NeuronState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        Self {
            x1: read_num(params, &["x1", "fixedX1"], 1.0),
            x2: read_num(params, &["x2", "fixedX2"], -1.0),
            w1: read_num(params, &["w1", "initW1"], 0.5),
            w2: read_num(params, &["w2", "initW2"], 1.5),
            b: read_num(params, &["b", "initB"], -1.0),
        }
    }
}

/// Computed display metrics for the Neuron slider lab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct NeuronMetrics {
    pub z: f64,
    pub relu: f64,
    pub sigmoid: f64,
    pub z_percent: f64,
    pub relu_percent: f64,
    pub sigmoid_percent: f64,
}

pub fn compute_neuron(state: &NeuronState) -> NeuronMetrics {
    let z = js_round((state.w1 * state.x1 + state.w2 * state.x2 + state.b) * 1000.0) / 1000.0;
    let relu = z.max(0.0);
    let sigmoid = 1.0 / (1.0 + (-z).exp());
    NeuronMetrics {
        z,
        relu,
        sigmoid,
        z_percent: (((z + 10.0) / 20.0) * 100.0).clamp(0.0, 100.0),
        relu_percent: ((relu / 10.0) * 100.0).clamp(0.0, 100.0),
        sigmoid_percent: (sigmoid * 100.0).clamp(0.0, 100.0),
    }
}

fn neuron_wants_dead(target_text: &str) -> bool {
    let lower = target_text.to_lowercase();
    lower.contains("relu = 0") || lower.contains("mati") || lower.contains("z <= 0")
}

pub fn evaluate_neuron(
    state: &NeuronState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> EvalOutcome {
    let res = compute_neuron(state);
    if neuron_wants_dead(target_text) {
        let ok = res.relu <= 0.0;
        return EvalOutcome {
            passed: ok,
            feedback: if ok {
                "Tepat! Karena z ≤ 0, gerbang ReLU(z) menutup menjadi tepat 0.".to_string()
            } else {
                format!(
                    "Saat ini z = {:.2} sehingga ReLU masih aktif ({:.2}).",
                    res.z, res.relu
                )
            },
        };
    }

    let req_relu = read_opt_num(params, &["targetMinRelu", "minRelu", "targetRelu"]).unwrap_or(2.0);
    let min_sig = read_opt_num(params, &["minSigmoid", "targetSigmoid"]);
    let ok = match min_sig {
        Some(ms) => res.relu >= req_relu && res.sigmoid >= ms,
        None => res.relu >= req_relu,
    };
    let feedback = if ok {
        format!(
            "Neuron menyala kuat! z = {:.2}, ReLU = {:.2}, σ(z) = {:.2}.",
            res.z, res.relu, res.sigmoid
        )
    } else if let Some(ms) = min_sig {
        format!(
            "Target belum tercapai: butuh ReLU ≥ {:.1} dan σ(z) ≥ {:.2}.",
            req_relu, ms
        )
    } else {
        format!("Target belum tercapai: butuh ReLU ≥ {:.1}.", req_relu)
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_neuron_pass(
    state: &NeuronState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_neuron(state, params, target_text).passed
}

pub fn reveal_neuron_solution(_params: Option<&ParamMap>, target_text: &str) -> NeuronState {
    if neuron_wants_dead(target_text) {
        NeuronState {
            x1: 1.0,
            x2: -1.0,
            w1: 0.5,
            w2: 1.5,
            b: -1.0,
        }
    } else {
        NeuronState {
            x1: 2.0,
            x2: 1.0,
            w1: 1.5,
            w2: 1.0,
            b: 0.5,
        }
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 2: SOFTMAX
// ----------------------------------------------------------------------------

/// State for the 3-class Softmax slider lab (`[-3.0, 5.0]`, step `0.5`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SoftmaxState {
    pub s1: f64,
    pub s2: f64,
    pub s3: f64,
}

impl SoftmaxState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        Self {
            s1: read_num(params, &["s1"], 0.5),
            s2: read_num(params, &["s2"], 0.5),
            s3: read_num(params, &["s3"], 0.5),
        }
    }
}

/// Computed shifted softmax probabilities for the 3 classes.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SoftmaxMetrics {
    pub probabilities: [f64; 3],
    pub sum: f64,
    pub max_prob: f64,
}

pub fn compute_softmax(state: &SoftmaxState) -> SoftmaxMetrics {
    let max_s = state.s1.max(state.s2).max(state.s3);
    let e1 = (state.s1 - max_s).exp();
    let e2 = (state.s2 - max_s).exp();
    let e3 = (state.s3 - max_s).exp();
    let denom = e1 + e2 + e3;
    let p1 = e1 / denom;
    let p2 = e2 / denom;
    let p3 = e3 / denom;
    SoftmaxMetrics {
        probabilities: [p1, p2, p3],
        sum: p1 + p2 + p3,
        max_prob: p1.max(p2).max(p3),
    }
}

fn softmax_wants_balanced(target_text: &str) -> bool {
    let lower = target_text.to_lowercase();
    lower.contains("seimbang") || lower.contains("merata")
}

pub fn evaluate_softmax(
    state: &SoftmaxState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> EvalOutcome {
    let res = compute_softmax(state);
    if softmax_wants_balanced(target_text) {
        let ok = res.max_prob <= 0.42;
        return EvalOutcome {
            passed: ok,
            feedback: if ok {
                "Suara dewan juri kini merata dan tetap berjumlah 100%!".to_string()
            } else {
                format!(
                    "Salah satu skor masih terlalu dominan ({}%). Samakan skornya!",
                    js_round(res.max_prob * 100.0) as i64
                )
            },
        };
    }

    let min_top = read_num(
        params,
        &["minProb", "targetTopWeight", "minTopProb", "targetProb"],
        0.7,
    );
    let target_class = read_opt_num(params, &["targetClass"])
        .and_then(|v| {
            if (0.0..=2.0).contains(&v) && v.fract() == 0.0 {
                Some(v as usize)
            } else {
                None
            }
        });
    let measured = match target_class {
        Some(idx) => res.probabilities[idx],
        None => res.max_prob,
    };
    let ok = measured >= min_top;
    let feedback = if ok {
        format!(
            "Bobot terfokus {}% sambil menjaga total = 100%!",
            js_round(measured * 100.0) as i64
        )
    } else {
        let label = match target_class {
            Some(idx) => format!("Kelas {}", idx + 1),
            None => "tertinggi".to_string(),
        };
        format!(
            "Probabilitas {label} baru {}%. Naikkan hingga ≥ {}%!",
            js_round(measured * 100.0) as i64,
            js_round(min_top * 100.0) as i64
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_softmax_pass(
    state: &SoftmaxState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_softmax(state, params, target_text).passed
}

pub fn reveal_softmax_solution(params: Option<&ParamMap>, target_text: &str) -> SoftmaxState {
    if softmax_wants_balanced(target_text) {
        return SoftmaxState {
            s1: 0.5,
            s2: 0.5,
            s3: 0.5,
        };
    }
    match read_opt_num(params, &["targetClass"]).map(|v| v as i64) {
        Some(1) => SoftmaxState {
            s1: 0.5,
            s2: 3.0,
            s3: 0.0,
        },
        Some(2) => SoftmaxState {
            s1: 0.5,
            s2: 0.0,
            s3: 3.0,
        },
        _ => SoftmaxState {
            s1: 3.0,
            s2: 0.5,
            s3: 0.0,
        },
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 3: QUANTIZATION (32/16/8/4-bit Pixel Palette + Flash/RAM Budget)
// ----------------------------------------------------------------------------

/// Exact 8×8 Dungeon Crystal Shield RGB sprite (`QUANT_SPRITE_RGB`) from v2.1.0.
pub const QUANT_SPRITE_RGB: [[[u8; 3]; 8]; 8] = [
    [[18, 14, 38], [32, 26, 74], [58, 120, 210], [88, 195, 245], [88, 195, 245], [58, 120, 210], [32, 26, 74], [18, 14, 38]],
    [[24, 20, 56], [62, 130, 224], [104, 210, 250], [215, 245, 255], [160, 228, 252], [95, 190, 240], [54, 115, 206], [24, 20, 56]],
    [[32, 26, 74], [80, 168, 238], [248, 205, 80], [255, 232, 138], [245, 185, 53], [88, 195, 245], [68, 142, 226], [32, 26, 74]],
    [[36, 30, 84], [74, 152, 230], [245, 185, 53], [255, 244, 185], [238, 165, 38], [80, 172, 235], [60, 126, 215], [36, 30, 84]],
    [[28, 22, 64], [58, 120, 210], [112, 214, 132], [56, 216, 100], [42, 184, 86], [90, 185, 235], [46, 98, 184], [28, 22, 64]],
    [[20, 16, 46], [42, 82, 160], [64, 184, 118], [56, 216, 100], [46, 175, 92], [62, 138, 214], [38, 74, 148], [20, 16, 46]],
    [[16, 12, 34], [28, 24, 66], [48, 106, 192], [72, 164, 230], [64, 144, 218], [44, 94, 178], [28, 24, 66], [16, 12, 34]],
    [[13, 10, 26], [18, 14, 38], [26, 22, 58], [54, 124, 208], [46, 104, 188], [26, 22, 58], [18, 14, 38], [13, 10, 26]],
];

/// Supported bit-widths in the Quantization lab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum QuantBits {
    B4 = 4,
    B8 = 8,
    B16 = 16,
    B32 = 32,
}

impl QuantBits {
    pub const ALL_DESC: [QuantBits; 4] = [
        QuantBits::B32,
        QuantBits::B16,
        QuantBits::B8,
        QuantBits::B4,
    ];

    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    pub const fn bytes_per_param(self) -> f64 {
        match self {
            QuantBits::B32 => 4.0,
            QuantBits::B16 => 2.0,
            QuantBits::B8 => 1.0,
            QuantBits::B4 => 0.5,
        }
    }
}

/// Posterizes a single RGB channel identically to `quantizeChannel` in `InteractiveLabs.tsx:124-130`,
/// clamped to valid `0..=255` sRGB byte range.
pub fn quantize_channel(val: u8, bits: QuantBits) -> u8 {
    let raw = match bits {
        QuantBits::B32 => f64::from(val),
        QuantBits::B16 => js_round(f64::from(val) / 8.0) * 8.0,
        QuantBits::B8 => js_round(f64::from(val) / 36.0) * 36.0,
        QuantBits::B4 => js_round(f64::from(val) / 85.0) * 85.0,
    };
    raw.clamp(0.0, 255.0) as u8
}

/// Computes the posterized 8×8 Crystal Shield RGB sprite for the chosen bit-width.
pub fn quantize_sprite_rgb(bits: QuantBits) -> [[[u8; 3]; 8]; 8] {
    let mut out = [[[0u8; 3]; 8]; 8];
    for r in 0..8 {
        for c in 0..8 {
            let [cr, cg, cb] = QUANT_SPRITE_RGB[r][c];
            out[r][c] = [
                quantize_channel(cr, bits),
                quantize_channel(cg, bits),
                quantize_channel(cb, bits),
            ];
        }
    }
    out
}

/// State for the Quantization slider lab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuantState {
    pub bits: QuantBits,
    pub parameter_count: f64,
    pub arena_kb: f64,
}

impl QuantState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        Self {
            bits: QuantBits::B32,
            parameter_count: read_num(params, &["parameterCount", "paramsCount"], 100_000.0),
            arena_kb: read_num(params, &["arenaKB"], 40.0),
        }
    }
}

/// Computed metrics & posterized 8×8 RGB grid for the Quantization lab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct QuantMetrics {
    pub bytes_per_param: f64,
    pub size_kb: f64,
    pub flash_limit_kb: f64,
    pub ram_limit_kb: f64,
    pub fits_flash: bool,
    pub fits_ram: bool,
    pub flash_usage_pct: f64,
    pub ram_usage_pct: f64,
    pub sprite_rgb: [[[u8; 3]; 8]; 8],
}

pub fn compute_quant(state: &QuantState, params: Option<&ParamMap>) -> QuantMetrics {
    let flash_limit_kb = read_num(params, &["flashKB", "maxSizeKB", "limitKB"], 128.0);
    let ram_limit_kb = read_num(params, &["ramKB"], 128.0);
    let bytes_per_param = state.bits.bytes_per_param();
    let size_kb = js_round((state.parameter_count * bytes_per_param) / 100.0) / 10.0;
    let fits_flash = size_kb <= flash_limit_kb;
    let fits_ram = state.arena_kb <= ram_limit_kb;
    let flash_usage_pct = ((size_kb / flash_limit_kb.max(1.0)) * 100.0).clamp(0.0, 100.0);
    let ram_usage_pct = ((state.arena_kb / ram_limit_kb.max(1.0)) * 100.0).clamp(0.0, 100.0);

    QuantMetrics {
        bytes_per_param,
        size_kb,
        flash_limit_kb,
        ram_limit_kb,
        fits_flash,
        fits_ram,
        flash_usage_pct,
        ram_usage_pct,
        sprite_rgb: quantize_sprite_rgb(state.bits),
    }
}

pub fn evaluate_quant(
    state: &QuantState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let m = compute_quant(state, params);
    let req_bits = read_opt_num(params, &["targetBits"]).unwrap_or(16.0);
    let ok = m.fits_flash && m.fits_ram && f64::from(state.bits.as_u8()) <= req_bits;
    let feedback = if ok {
        format!(
            "Kuantisasi {}-bit sukses! Model menyusut jadi {} KB (muat di Flash {} KB)!",
            state.bits.as_u8(),
            format_clean_number(m.size_kb),
            format_clean_number(m.flash_limit_kb)
        )
    } else {
        format!(
            "Ukuran model {} KB masih terlalu besar atau presisi masih {}-bit. Turunkan ke INT8 (8-bit) agar muat di Flash {} KB!",
            format_clean_number(m.size_kb),
            state.bits.as_u8(),
            format_clean_number(m.flash_limit_kb)
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_quant_pass(
    state: &QuantState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_quant(state, params, target_text).passed
}

pub fn reveal_quant_solution(params: Option<&ParamMap>, _target_text: &str) -> QuantState {
    let mut s = QuantState::from_params(params);
    s.bits = QuantBits::B8;
    s
}

// ----------------------------------------------------------------------------
// SLIDER LAB 4: LATENCY
// ----------------------------------------------------------------------------

/// State for the 4-stage Edge Latency pipeline lab (`[5, 120]`, step `5`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatencyState {
    pub akuisisi_ms: f64,
    pub prapemrosesan_ms: f64,
    pub inferensi_ms: f64,
    pub pengiriman_ms: f64,
}

impl LatencyState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        Self {
            akuisisi_ms: read_num(params, &["akuisisi", "acquisitionMs"], 25.0),
            prapemrosesan_ms: read_num(params, &["prapemrosesan", "preprocessMs"], 15.0),
            inferensi_ms: read_num(params, &["inferensi", "inferenceMs"], 75.0),
            pengiriman_ms: read_num(params, &["pengiriman", "sendMs"], 45.0),
        }
    }
}

/// Computed metrics for the Latency pipeline lab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LatencyMetrics {
    pub total_ms: f64,
    pub limit_ms: f64,
    pub within_budget: bool,
    pub delta_ms: f64,
    pub scale_max_ms: f64,
}

pub fn compute_latency(state: &LatencyState, params: Option<&ParamMap>) -> LatencyMetrics {
    let limit_ms = read_num(params, &["deadlineMs", "limitMs", "budgetMs", "maxMs"], 100.0);
    let total_ms =
        state.akuisisi_ms + state.prapemrosesan_ms + state.inferensi_ms + state.pengiriman_ms;
    let within_budget = total_ms <= limit_ms;
    let delta_ms = (limit_ms - total_ms).abs();
    let scale_max_ms = (limit_ms * 1.4).max(total_ms).max(140.0);
    LatencyMetrics {
        total_ms,
        limit_ms,
        within_budget,
        delta_ms,
        scale_max_ms,
    }
}

pub fn evaluate_latency(
    state: &LatencyState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let m = compute_latency(state, params);
    let ok = m.total_ms <= m.limit_ms && state.inferensi_ms >= 5.0;
    let feedback = if ok {
        format!(
            "Pipa Edge lulus anggaran! Total {} ms ≤ batas {} ms.",
            format_clean_number(m.total_ms),
            format_clean_number(m.limit_ms)
        )
    } else {
        format!(
            "Total latensi masih {} ms (> {} ms). Pangkas tahap penghambat terbesarmu!",
            format_clean_number(m.total_ms),
            format_clean_number(m.limit_ms)
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_latency_pass(
    state: &LatencyState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_latency(state, params, target_text).passed
}

pub fn reveal_latency_solution(_params: Option<&ParamMap>, _target_text: &str) -> LatencyState {
    LatencyState {
        akuisisi_ms: 15.0,
        prapemrosesan_ms: 10.0,
        inferensi_ms: 35.0,
        pengiriman_ms: 25.0,
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 5: EXP & LOG (-ln(p) Penalty Explosion)
// ----------------------------------------------------------------------------

/// State for the Exponential & Negative Log-Likelihood lab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExpLogState {
    pub exp_x: f64,
    pub log_p: f64,
}

impl ExpLogState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        let default_p = if read_opt_num(params, &["targetProb"]).is_some() {
            0.85
        } else {
            0.1
        };
        Self {
            exp_x: read_num(params, &["initX"], -1.0),
            log_p: read_num(params, &["initP"], default_p),
        }
    }
}

/// Computed metrics & reference curves for the Exp & Log lab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExpLogMetrics {
    pub exp_val: f64,
    pub neg_log_p: f64,
    /// 25 `(x, e^x)` points across `[-3.0, 3.0]`.
    pub exp_curve: Vec<(f64, f64)>,
    /// 24 `(p, -ln(p))` points across `[0.04, 0.99]`.
    pub neg_log_curve: Vec<(f64, f64)>,
}

pub fn compute_exp_log(state: &ExpLogState) -> ExpLogMetrics {
    let exp_val = state.exp_x.exp();
    let neg_log_p = -(state.log_p.max(0.01).ln());
    let exp_curve = (0..25)
        .map(|i| {
            let x = -3.0 + (i as f64 / 24.0) * 6.0;
            (x, x.exp())
        })
        .collect();
    let neg_log_curve = (0..24)
        .map(|i| {
            let p = 0.04 + (i as f64 / 23.0) * 0.95;
            (p, -p.ln())
        })
        .collect();
    ExpLogMetrics {
        exp_val,
        neg_log_p,
        exp_curve,
        neg_log_curve,
    }
}

fn exp_log_wants_explode(target_text: &str) -> bool {
    let lower = target_text.to_lowercase();
    lower.contains("meledak")
        || lower.contains("> 2")
        || lower.contains("2,0")
        || lower.contains("hukuman besar")
}

pub fn evaluate_exp_log(
    state: &ExpLogState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> EvalOutcome {
    let exp_val = state.exp_x.exp();
    let neg_log_p = -(state.log_p.max(0.01).ln());
    let target_exp_x = read_opt_num(params, &["targetExpX"]);
    let target_prob = read_opt_num(params, &["targetProb"]);

    if target_exp_x.is_some() || target_prob.is_some() {
        let x_ok = target_exp_x.is_none_or(|tx| (state.exp_x - tx).abs() <= 0.25);
        let p_ok = target_prob.is_none_or(|tp| state.log_p <= tp + 0.02);
        let ok = x_ok && p_ok;
        let feedback = if ok {
            format!(
                "Tepat! e^({:.1}) = {:.2} selalu positif, dan saat p = {:.2}, hukuman −ln(p) melonjak ke {:.2} (> 2,0)!",
                state.exp_x, exp_val, state.log_p, neg_log_p
            )
        } else if !x_ok {
            format!(
                "Geser nilai x menuju {} (saat ini x = {:.2}).",
                format_clean_number(target_exp_x.unwrap_or(1.0)),
                state.exp_x
            )
        } else {
            format!(
                "Turunkan peluang p ke ≤ {} (saat ini p = {:.2}) agar melihat hukuman −ln(p) melewati 2,0!",
                format_clean_number(target_prob.unwrap_or(0.1)),
                state.log_p
            )
        };
        return EvalOutcome {
            passed: ok,
            feedback,
        };
    }

    if exp_log_wants_explode(target_text) {
        let ok = neg_log_p >= 2.0;
        return EvalOutcome {
            passed: ok,
            feedback: if ok {
                format!(
                    "Terlihat jelas! Saat peluang benar p = {:.2}, hukuman -ln(p) meledak ke {:.2}!",
                    state.log_p, neg_log_p
                )
            } else {
                format!(
                    "Hukuman -ln(p) masih {:.2}. Turunkan p mendekati 0 untuk melihat ledakannya!",
                    neg_log_p
                )
            },
        };
    }

    let max_loss = read_num(params, &["maxLoss", "targetMaxLoss"], 0.3);
    let ok = neg_log_p <= max_loss && exp_val > 0.0;
    let feedback = if ok {
        format!(
            "Sempurna! Dengan p = {:.2}, hukuman -ln(p) turun jinak menjadi {:.2} dan e^x = {:.2} selalu positif.",
            state.log_p, neg_log_p, exp_val
        )
    } else {
        format!(
            "Hukuman -ln(p) masih {:.2} (target ≤ {:.2}). Naikkan peluang prediksi benar p!",
            neg_log_p, max_loss
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_exp_log_pass(
    state: &ExpLogState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_exp_log(state, params, target_text).passed
}

pub fn reveal_exp_log_solution(params: Option<&ParamMap>, target_text: &str) -> ExpLogState {
    let default_p = if exp_log_wants_explode(target_text) {
        0.1
    } else {
        0.9
    };
    ExpLogState {
        exp_x: read_num(params, &["targetExpX"], 1.0),
        log_p: read_num(params, &["targetProb"], default_p),
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 6: SVD 8x8 PIXEL DUNGEON SPRITE COMPRESSION
// ----------------------------------------------------------------------------

/// Exact 8×8 Dungeon Crossed-Blade + Gem intensity matrix (`SVD_MATRIX_8X8`) from v2.1.0.
pub const SVD_MATRIX_8X8: [[f64; 8]; 8] = [
    [1.0, 0.1, 0.0, 0.0, 0.0, 0.0, 0.1, 1.0],
    [0.1, 1.0, 0.2, 0.0, 0.0, 0.2, 1.0, 0.1],
    [0.0, 0.2, 1.0, 0.3, 0.3, 1.0, 0.2, 0.0],
    [0.0, 0.0, 0.3, 0.9, 1.0, 0.3, 0.0, 0.8],
    [0.0, 0.0, 0.3, 1.0, 0.9, 0.3, 0.8, 0.0],
    [0.0, 0.2, 1.0, 0.3, 0.3, 0.9, 0.2, 0.0],
    [0.1, 1.0, 0.2, 0.0, 0.8, 0.2, 0.8, 0.1],
    [1.0, 0.1, 0.0, 0.8, 0.0, 0.0, 0.1, 0.7],
];

/// One singular triplet `(sigma, u, v)` for the 8×8 SVD decomposition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SvdTriplet {
    pub sigma: f64,
    pub u: [f64; 8],
    pub v: [f64; 8],
}

/// Cached top-6 power-iteration SVD of `SVD_MATRIX_8X8`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PrecomputedSvd {
    pub triplets: Vec<SvdTriplet>,
    pub total_energy: f64,
}

fn vec8_norm(v: &[f64; 8]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Exact 35-iteration deflated power-iteration SVD matching `computeExactTopSvd`
/// in `InteractiveLabs.tsx:151-205`.
pub fn compute_exact_top_svd(matrix: &[[f64; 8]; 8], max_rank: usize) -> PrecomputedSvd {
    let mut residual = *matrix;
    let mut total_energy = 0.0_f64;
    for row in matrix {
        for &val in row {
            total_energy += val * val;
        }
    }

    let mut triplets = Vec::with_capacity(max_rank);
    for k in 0..max_rank {
        let mut v = [0.0_f64; 8];
        for (i, slot) in v.iter_mut().enumerate() {
            *slot = if (i + k + 1).is_multiple_of(3) {
                0.7
            } else {
                0.35
            };
        }
        let norm_init = vec8_norm(&v);
        let norm_init = if norm_init == 0.0 { 1.0 } else { norm_init };
        for slot in &mut v {
            *slot /= norm_init;
        }

        let mut u = [0.0_f64; 8];
        let mut sigma = 0.0_f64;

        for _ in 0..35 {
            // u = R * v
            for (r, u_slot) in u.iter_mut().enumerate() {
                let mut acc = 0.0_f64;
                for c in 0..8 {
                    acc += residual[r][c] * v[c];
                }
                *u_slot = acc;
            }
            let u_norm = vec8_norm(&u);
            if u_norm < 1e-8 {
                sigma = 0.0;
                break;
            }
            for slot in &mut u {
                *slot /= u_norm;
            }

            // v = R^T * u
            for (c, v_slot) in v.iter_mut().enumerate() {
                let mut acc = 0.0_f64;
                for r in 0..8 {
                    acc += residual[r][c] * u[r];
                }
                *v_slot = acc;
            }
            sigma = vec8_norm(&v);
            if sigma < 1e-8 {
                break;
            }
            for slot in &mut v {
                *slot /= sigma;
            }
        }

        triplets.push(SvdTriplet { sigma, u, v });

        // Deflate residual
        for r in 0..8 {
            for c in 0..8 {
                residual[r][c] -= sigma * u[r] * v[c];
            }
        }
    }

    PrecomputedSvd {
        triplets,
        total_energy: total_energy.max(1e-6),
    }
}

/// Returns the lazily computed top-6 SVD of `SVD_MATRIX_8X8`.
pub fn precomputed_svd() -> &'static PrecomputedSvd {
    static CACHE: OnceLock<PrecomputedSvd> = OnceLock::new();
    CACHE.get_or_init(|| compute_exact_top_svd(&SVD_MATRIX_8X8, 6))
}

/// Maps an SVD intensity value in `[0.0, 1.0]` to the v2.1.0 dungeon heatmap RGB color.
pub fn svd_intensity_to_rgb(val: f64) -> [u8; 3] {
    let v = val.clamp(0.0, 1.0);
    [
        js_round(25.0 + v * 220.0).clamp(0.0, 255.0) as u8,
        js_round(20.0 + v * 170.0).clamp(0.0, 255.0) as u8,
        js_round(50.0 + v * 190.0).clamp(0.0, 255.0) as u8,
    ]
}

/// State for the SVD rank compression lab (`rank ∈ [1, 5]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SvdState {
    pub rank: usize,
}

impl SvdState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        let r = js_round(read_num(params, &["initRank"], 1.0)).clamp(1.0, 5.0) as usize;
        Self { rank: r }
    }
}

/// Reconstructed 8×8 intensity/RGB grids and compression statistics for SVD.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SvdMetrics {
    pub rank: usize,
    pub grid: [[f64; 8]; 8],
    pub rgb_grid: [[[u8; 3]; 8]; 8],
    pub original_rgb_grid: [[[u8; 3]; 8]; 8],
    pub energy_pct: u32,
    pub stored_nums: usize,
    pub savings_pct: i32,
}

pub fn compute_svd(state: &SvdState) -> SvdMetrics {
    let pre = precomputed_svd();
    let max_k = pre.triplets.len().max(1);
    let k = state.rank.clamp(1, max_k);
    let mut grid = [[0.0_f64; 8]; 8];
    let mut energy_sum = 0.0_f64;

    for triplet in pre.triplets.iter().take(k) {
        energy_sum += triplet.sigma * triplet.sigma;
        for r in 0..8 {
            for c in 0..8 {
                grid[r][c] += triplet.sigma * triplet.u[r] * triplet.v[c];
            }
        }
    }

    let mut rgb_grid = [[[0u8; 3]; 8]; 8];
    let mut original_rgb_grid = [[[0u8; 3]; 8]; 8];
    for r in 0..8 {
        for c in 0..8 {
            rgb_grid[r][c] = svd_intensity_to_rgb(grid[r][c]);
            original_rgb_grid[r][c] = svd_intensity_to_rgb(SVD_MATRIX_8X8[r][c]);
        }
    }

    let energy_pct = (js_round((energy_sum / pre.total_energy) * 100.0).clamp(0.0, 100.0)) as u32;
    let stored_nums = k * (8 + 8 + 1);
    let savings_pct = js_round(((64.0 - stored_nums as f64) / 64.0) * 100.0) as i32;

    SvdMetrics {
        rank: k,
        grid,
        rgb_grid,
        original_rgb_grid,
        energy_pct,
        stored_nums,
        savings_pct,
    }
}

pub fn evaluate_svd(
    state: &SvdState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let m = compute_svd(state);
    let min_energy = read_num(params, &["minEnergyPct"], 85.0);
    let max_rank = read_num(params, &["maxRank"], 3.0);
    let ok = f64::from(m.energy_pct) >= min_energy && (state.rank as f64) <= max_rank;
    let feedback = if ok {
        format!(
            "Rank k = {} adalah titik manis! {}% energi gambar terjaga dengan hemat {}% penyimpanan.",
            state.rank,
            m.energy_pct,
            m.savings_pct.max(0)
        )
    } else if (state.rank as f64) > max_rank {
        format!(
            "Rank k = {} terlalu tinggi sehingga tidak lagi hemat penyimpanan ({} vs 64 angka). Turunkan ke k ≤ {}!",
            state.rank,
            m.stored_nums,
            format_clean_number(max_rank)
        )
    } else {
        format!(
            "Rank k = {} masih terlalu buram ({}% < {}%). Naikkan rank k!",
            state.rank,
            m.energy_pct,
            format_clean_number(min_energy)
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_svd_pass(
    state: &SvdState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_svd(state, params, target_text).passed
}

pub fn reveal_svd_solution(_params: Option<&ParamMap>, _target_text: &str) -> SvdState {
    SvdState { rank: 3 }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 7: GRADIENT DESCENT ("Turun Lembah Berkabut")
// ----------------------------------------------------------------------------

/// Reads `(target_w, start_w)` for the Gradient Descent lab from `params`.
pub fn gradient_target_and_start(params: Option<&ParamMap>) -> (f64, f64) {
    let target_w = read_num(params, &["targetX", "targetW"], 3.0);
    let start_w = read_num(params, &["startX", "startW"], target_w - 4.0);
    (target_w, start_w)
}

/// State for the Gradient Descent parabola lab (`lr ∈ [0.02, 1.2]`, step `0.02`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradientState {
    pub lr: f64,
    pub history: Vec<f64>,
}

impl GradientState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        let (_, start_w) = gradient_target_and_start(params);
        Self {
            lr: read_num(params, &["initLr", "lr"], 1.1),
            history: vec![start_w],
        }
    }
}

/// Advances the ball `steps` gradient-descent iterations, stopping if diverged (`|w - target| > 8`)
/// and capping `history` to the last 16 positions (matching `InteractiveLabs.tsx:1337-1350`).
pub fn step_gradient(state: &mut GradientState, params: Option<&ParamMap>, steps: usize) {
    let (target_w, start_w) = gradient_target_and_start(params);
    if state.history.is_empty() {
        state.history.push(start_w);
    }
    for _ in 0..steps {
        let cur = state.history.last().copied().unwrap_or(start_w);
        if (cur - target_w).abs() > 8.0 {
            break;
        }
        let slope = 2.0 * (cur - target_w);
        let updated = round_fixed(cur - state.lr * slope, 3);
        state.history.push(updated);
    }
    if state.history.len() > 16 {
        let drain_count = state.history.len() - 16;
        state.history.drain(0..drain_count);
    }
}

/// Resets the ball to `start_w` while keeping the current learning rate.
pub fn reset_gradient(state: &mut GradientState, params: Option<&ParamMap>) {
    let (_, start_w) = gradient_target_and_start(params);
    state.history.clear();
    state.history.push(start_w);
}

/// Computed metrics & parabola curve for the Gradient Descent lab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GradientMetrics {
    pub current_w: f64,
    pub target_w: f64,
    pub start_w: f64,
    pub loss: f64,
    pub diverged: bool,
    pub reached_valley: bool,
    pub step_count: usize,
    /// 49 `(offset, offset^2)` parabola points across `[-5.0, 5.0]`.
    pub parabola_points: Vec<(f64, f64)>,
}

pub fn compute_gradient(state: &GradientState, params: Option<&ParamMap>) -> GradientMetrics {
    let (target_w, start_w) = gradient_target_and_start(params);
    let current_w = state.history.last().copied().unwrap_or(start_w);
    let diff = current_w - target_w;
    let loss = diff * diff;
    let diverged = diff.abs() > 6.5 || !current_w.is_finite();
    let display_threshold = read_num(params, &["maxLoss", "targetMinLoss"], 0.35);
    let reached_valley = !diverged && loss <= display_threshold;
    let step_count = state.history.len().saturating_sub(1);
    let parabola_points = (0..49)
        .map(|i| {
            let offset = -5.0 + (i as f64 / 48.0) * 10.0;
            (offset, offset * offset)
        })
        .collect();
    GradientMetrics {
        current_w,
        target_w,
        start_w,
        loss,
        diverged,
        reached_valley,
        step_count,
        parabola_points,
    }
}

fn evaluate_gradient_core(
    lr: f64,
    history: &[f64],
    params: Option<&ParamMap>,
) -> (EvalOutcome, Vec<f64>) {
    let (target_w, start_w) = gradient_target_and_start(params);
    let mut sim_hist = if history.is_empty() {
        vec![start_w]
    } else {
        history.to_vec()
    };
    let mut cur_w = sim_hist.last().copied().unwrap_or(start_w);
    if sim_hist.len() == 1 {
        for _ in 0..10 {
            if (cur_w - target_w).abs() > 8.0 {
                break;
            }
            cur_w = round_fixed(cur_w - lr * 2.0 * (cur_w - target_w), 3);
            sim_hist.push(cur_w);
        }
    }
    let final_loss = (cur_w - target_w) * (cur_w - target_w);
    let max_loss = read_num(params, &["maxLoss", "targetMinLoss"], 0.4);
    let ok = final_loss <= max_loss && lr <= 0.95;
    let feedback = if ok {
        format!(
            "Bola mendarat mulus di dasar lembah (x = {:.2}, Loss = {:.2}) dengan η = {:.2}!",
            cur_w, final_loss, lr
        )
    } else if lr > 0.95 {
        format!(
            "η = {:.2} terlalu besar sehingga bola memantul keluar lembah (divergen)! Perkecil η.",
            lr
        )
    } else {
        format!(
            "Bola belum mencapai lembah x = {} (saat ini Loss = {:.2} > {}). Sesuaikan η (sekitar 0.15–0.60) lalu jalankan langkah!",
            format_clean_number(target_w),
            final_loss,
            format_clean_number(max_loss)
        )
    };
    (
        EvalOutcome {
            passed: ok,
            feedback,
        },
        sim_hist,
    )
}

/// Pure evaluation of Gradient Descent (auto-simulates 10 steps if `history.len() <= 1`).
pub fn evaluate_gradient(
    state: &GradientState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    evaluate_gradient_core(state.lr, &state.history, params).0
}

/// Stateful submission matching `InteractiveLabs.tsx:1601-1610`: if `history.len() == 1`,
/// persists the auto-run 10 steps into `state.history`.
pub fn evaluate_gradient_mut(
    state: &mut GradientState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let (outcome, sim_hist) = evaluate_gradient_core(state.lr, &state.history, params);
    if state.history.len() <= 1 {
        state.history = sim_hist;
    }
    outcome
}

pub fn evaluate_gradient_pass(
    state: &GradientState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_gradient(state, params, target_text).passed
}

pub fn reveal_gradient_solution(params: Option<&ParamMap>, _target_text: &str) -> GradientState {
    let (target_w, start_w) = gradient_target_and_start(params);
    let mut path = Vec::with_capacity(9);
    path.push(start_w);
    let mut w = start_w;
    for _ in 0..8 {
        w = round_fixed(w - 0.3 * 2.0 * (w - target_w), 3);
        path.push(w);
    }
    GradientState {
        lr: 0.3,
        history: path,
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 8: OVERFITTING + L1/L2 + DROPOUT + EARLY STOPPING
// ----------------------------------------------------------------------------

/// Regularization penalty type for the Overfitting lab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegType {
    #[serde(rename = "none")]
    None,
    #[serde(rename = "l1")]
    L1,
    #[serde(rename = "l2")]
    L2,
}

/// State for the Overfitting & Regularization lab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverfitState {
    pub poly_deg: u32,
    pub reg_type: RegType,
    pub reg_lambda: f64,
    pub dropout_on: bool,
    pub early_stop_on: bool,
}

impl OverfitState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        let deg = js_round(read_num(params, &["initComplexity", "degree"], 8.0)).clamp(1.0, 9.0)
            as u32;
        Self {
            poly_deg: deg,
            reg_type: RegType::None,
            reg_lambda: 0.0,
            dropout_on: false,
            early_stop_on: false,
        }
    }

    /// Switches regularization mode; mirrors v2.1.0 UI auto-bumping `lambda` to `0.4`
    /// when enabling L1/L2 from `0.0`.
    pub fn set_reg_type(&mut self, reg_type: RegType) {
        self.reg_type = reg_type;
        if reg_type != RegType::None && self.reg_lambda == 0.0 {
            self.reg_lambda = 0.4;
        }
    }
}

/// Computed losses, weight shrinkage bars, and 10-epoch curves for the Overfitting lab.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OverfitMetrics {
    pub train_loss: f64,
    pub val_loss: f64,
    pub gap: f64,
    pub weights: [f64; 5],
    pub train_curve: [f64; 10],
    pub val_curve: [f64; 10],
    pub optimal_epoch_idx: usize,
}

pub fn compute_overfit(state: &OverfitState) -> OverfitMetrics {
    let reg_power = match state.reg_type {
        RegType::None => 0.0,
        RegType::L2 => state.reg_lambda * 0.6,
        RegType::L1 => state.reg_lambda * 0.52,
    };
    let drop_power = if state.dropout_on { 0.28 } else { 0.0 };
    let stop_power = if state.early_stop_on { 0.3 } else { 0.0 };
    let poly_deg = f64::from(state.poly_deg);
    let underfit_penalty = (3.0 - poly_deg).max(0.0) * 0.22;
    let raw_overfit = (poly_deg - 3.0).max(0.0) * 0.145;
    let dampened_overfit =
        (raw_overfit * (1.0 - (reg_power + drop_power + stop_power).min(0.92))).max(0.0);

    let train_loss = round_fixed(
        (0.13 + underfit_penalty - (poly_deg - 3.0).max(0.0) * 0.012
            + reg_power * 0.09
            + drop_power * 0.04)
            .max(0.05),
        2,
    );
    let val_loss = round_fixed(
        (train_loss + 0.03 + dampened_overfit).clamp(0.14, 1.4),
        2,
    );
    let gap = round_fixed((val_loss - train_loss).max(0.0), 2);

    const BASE_WEIGHTS: [f64; 5] = [1.0, 0.72, 0.45, 0.24, 0.12];
    let mut weights = BASE_WEIGHTS;
    for (slot, &w) in weights.iter_mut().zip(BASE_WEIGHTS.iter()) {
        *slot = match state.reg_type {
            RegType::L1 => round_fixed((w - state.reg_lambda * 0.65).max(0.0), 2),
            RegType::L2 => round_fixed(w / (1.0 + state.reg_lambda * 1.4), 2),
            RegType::None => w,
        };
    }

    let mut train_curve = [0.0_f64; 10];
    let mut val_curve = [0.0_f64; 10];
    let optimal_epoch_idx = 5usize;
    for ep in 0..10 {
        let t = ep as f64 / 9.0;
        let tr = (0.95 * (-2.4 * t).exp() + train_loss * 0.75).max(train_loss);
        let late_rise = if ep > optimal_epoch_idx {
            ((ep - optimal_epoch_idx) as f64 / 4.0)
                * dampened_overfit
                * if state.early_stop_on { 0.12 } else { 1.0 }
        } else {
            0.0
        };
        let vl = (tr
            + 0.05
            + late_rise
            + if state.early_stop_on {
                0.0
            } else {
                raw_overfit * 0.18 * t
            })
        .min(1.35);
        train_curve[ep] = round_fixed(tr, 2);
        val_curve[ep] = round_fixed(vl, 2);
    }

    OverfitMetrics {
        train_loss,
        val_loss,
        gap,
        weights,
        train_curve,
        val_curve,
        optimal_epoch_idx,
    }
}

pub fn evaluate_overfit(
    state: &OverfitState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let stats = compute_overfit(state);
    let max_val = read_num(params, &["maxValError", "maxValLoss"], 0.35);
    let max_gap = read_num(params, &["maxGap", "targetMaxGap"], 0.15);
    let ok = stats.val_loss <= max_val && stats.gap <= max_gap;
    let feedback = if ok {
        format!(
            "Overfitting teratasi! Val Loss = {:.2}, Gap = {:.2}. Model siap menggeneralisasi!",
            stats.val_loss, stats.gap
        )
    } else {
        format!(
            "Model masih overfit/underfit (Val Loss = {:.2} [target ≤ {}], Gap = {:.2} [target ≤ {}]). Coba turunkan derajat polinomial ke 3–4, aktifkan L2/Dropout, atau tarik rem Early Stopping!",
            stats.val_loss,
            format_clean_number(max_val),
            stats.gap,
            format_clean_number(max_gap)
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_overfit_pass(
    state: &OverfitState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_overfit(state, params, target_text).passed
}

pub fn reveal_overfit_solution(_params: Option<&ParamMap>, _target_text: &str) -> OverfitState {
    OverfitState {
        poly_deg: 3,
        reg_type: RegType::L2,
        reg_lambda: 0.5,
        dropout_on: true,
        early_stop_on: true,
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 9: LoRA / QLoRA 7B VRAM BUDGET
// ----------------------------------------------------------------------------

/// Fine-tuning mode in the LoRA/QLoRA VRAM lab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoraMode {
    #[serde(rename = "full")]
    Full,
    #[serde(rename = "lora")]
    Lora,
    #[serde(rename = "qlora")]
    Qlora,
}

impl LoraMode {
    pub const fn label_upper(self) -> &'static str {
        match self {
            LoraMode::Full => "FULL",
            LoraMode::Lora => "LORA",
            LoraMode::Qlora => "QLORA",
        }
    }
}

/// State for the LoRA/QLoRA VRAM lab (`rank ∈ [2, 64]`, step `2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoraState {
    pub mode: LoraMode,
    pub rank: u32,
}

impl LoraState {
    pub fn from_params(_params: Option<&ParamMap>) -> Self {
        Self {
            mode: LoraMode::Full,
            rank: 8,
        }
    }
}

/// Computed 7B VRAM breakdown for Full Fine-Tune, LoRA, or QLoRA.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoraMetrics {
    pub base_gb: f64,
    pub opt_grad_gb: f64,
    pub adapter_gb: f64,
    pub total_gb: f64,
    pub trainable_pct: f64,
    pub vram_limit_gb: f64,
    pub fits: bool,
}

pub fn compute_lora(state: &LoraState, params: Option<&ParamMap>) -> LoraMetrics {
    let vram_limit_gb = read_num(params, &["vramLimitGB", "vramGB", "limitGB"], 8.0);
    let r = f64::from(state.rank);
    match state.mode {
        LoraMode::Full => LoraMetrics {
            base_gb: 14.0,
            opt_grad_gb: 42.0,
            adapter_gb: 0.0,
            total_gb: 56.0,
            trainable_pct: 100.0,
            vram_limit_gb,
            fits: 56.0 <= vram_limit_gb,
        },
        LoraMode::Lora => {
            let adapter_gb = round_fixed(0.35 + r * 0.045, 2);
            let total_gb = round_fixed(14.0 + 1.2 + adapter_gb, 2);
            LoraMetrics {
                base_gb: 14.0,
                opt_grad_gb: 1.2,
                adapter_gb,
                total_gb,
                trainable_pct: round_fixed(r * 0.06, 2),
                vram_limit_gb,
                fits: total_gb <= vram_limit_gb,
            }
        }
        LoraMode::Qlora => {
            let adapter_gb = round_fixed(0.25 + r * 0.045, 2);
            let total_gb = round_fixed(4.2 + 1.1 + adapter_gb, 2);
            LoraMetrics {
                base_gb: 4.2,
                opt_grad_gb: 1.1,
                adapter_gb,
                total_gb,
                trainable_pct: round_fixed(r * 0.06, 2),
                vram_limit_gb,
                fits: total_gb <= vram_limit_gb,
            }
        }
    }
}

pub fn evaluate_lora(
    state: &LoraState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let m = compute_lora(state, params);
    let ok = m.fits && state.mode != LoraMode::Full && (4..=32).contains(&state.rank);
    let feedback = if ok {
        format!(
            "Muat di GPU {} GB! {} (r={}) hanya memakai {} GB VRAM & melatih {}% parameter!",
            format_clean_number(m.vram_limit_gb),
            state.mode.label_upper(),
            state.rank,
            format_clean_number(m.total_gb),
            format_clean_number(m.trainable_pct)
        )
    } else if state.mode == LoraMode::Full {
        format!(
            "Full Fine-Tune butuh {} GB VRAM (OOM di GPU {} GB)! Beralihlah ke QLoRA 4-bit.",
            format_clean_number(m.total_gb),
            format_clean_number(m.vram_limit_gb)
        )
    } else {
        format!(
            "VRAM masih {} GB (> {} GB) atau rank di luar 4..32. Gunakan QLoRA 4-bit dengan rank r = 4..32!",
            format_clean_number(m.total_gb),
            format_clean_number(m.vram_limit_gb)
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_lora_pass(
    state: &LoraState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_lora(state, params, target_text).passed
}

pub fn reveal_lora_solution(_params: Option<&ParamMap>, _target_text: &str) -> LoraState {
    LoraState {
        mode: LoraMode::Qlora,
        rank: 16,
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 10: RL 4x4 SLIME EXPLORER TABULAR Q-LEARNING
// ----------------------------------------------------------------------------

/// Learned policy symbol / tile marker for a cell in the 4×4 RL Slime grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RlCellPolicy {
    Up,
    Down,
    Left,
    Right,
    Treasure,
    Bait,
    Lava,
}

impl RlCellPolicy {
    /// Exact v2.1.0 display glyph (`↑`, `↓`, `←`, `→`, `★`, `🪙`, `🔥`).
    pub const fn arrow_symbol(self) -> &'static str {
        match self {
            RlCellPolicy::Up => "↑",
            RlCellPolicy::Down => "↓",
            RlCellPolicy::Left => "←",
            RlCellPolicy::Right => "→",
            RlCellPolicy::Treasure => "★",
            RlCellPolicy::Bait => "🪙",
            RlCellPolicy::Lava => "🔥",
        }
    }

    /// Bundled-font-safe symbol (zero missing emoji glyphs on Android).
    pub const fn safe_symbol(self) -> &'static str {
        match self {
            RlCellPolicy::Up => "↑",
            RlCellPolicy::Down => "↓",
            RlCellPolicy::Left => "←",
            RlCellPolicy::Right => "→",
            RlCellPolicy::Treasure => "★",
            RlCellPolicy::Bait => "$",
            RlCellPolicy::Lava => "X",
        }
    }
}

const RL_ACTIONS: [(i32, i32, RlCellPolicy); 4] = [
    (-1, 0, RlCellPolicy::Up),
    (1, 0, RlCellPolicy::Down),
    (0, -1, RlCellPolicy::Left),
    (0, 1, RlCellPolicy::Right),
];

const fn is_rl_lava(r: usize, c: usize) -> bool {
    (r == 1 && c == 1) || (r == 1 && c == 3) || (r == 2 && c == 2)
}

const fn is_rl_bait(r: usize, c: usize) -> bool {
    r == 0 && c == 2
}

const fn is_rl_treasure(r: usize, c: usize) -> bool {
    r == 3 && c == 3
}

/// Complete output of the 4×4 Slime Q-Learning simulation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RlSimulationResult {
    pub episode_rewards: Vec<f64>,
    pub wins: u32,
    pub lava_hits: u32,
    pub bait_hits: u32,
    pub win_rate_pct: u32,
    pub avg_last5_reward: f64,
    pub best_actions: [[RlCellPolicy; 4]; 4],
    pub state_values: [[f64; 4]; 4],
}

/// Runs exact 30-sweep Bellman Q-iteration + `episodes` ε-greedy rollouts
/// (max 24 steps/ep) seeded with `slime-rl-{epsilon:.2}-{gamma:.2}`,
/// matching `runSlimeQLearning` in `InteractiveLabs.tsx:355-481` bit-for-bit.
pub fn run_slime_q_learning(epsilon: f64, gamma: f64, episodes: usize) -> RlSimulationResult {
    let seed = format!("slime-rl-{epsilon:.2}-{gamma:.2}");
    let mut rng = Mulberry32::from_seed_str(&seed);
    let mut q = [[[0.0_f64; 4]; 4]; 4];

    let knows_treasure = epsilon >= 0.05;
    for _sweep in 0..30 {
        for r in 0..4 {
            for c in 0..4 {
                if is_rl_treasure(r, c) || is_rl_bait(r, c) || is_rl_lava(r, c) {
                    continue;
                }
                for (a, &(dr, dc, _)) in RL_ACTIONS.iter().enumerate() {
                    let nr = (r as i32 + dr).clamp(0, 3) as usize;
                    let nc = (c as i32 + dc).clamp(0, 3) as usize;
                    let (reward, done) = if is_rl_treasure(nr, nc) {
                        if knows_treasure {
                            (10.0, true)
                        } else {
                            (-0.1, false)
                        }
                    } else if is_rl_bait(nr, nc) {
                        (1.5, true)
                    } else if is_rl_lava(nr, nc) {
                        (-10.0, true)
                    } else {
                        (-0.1, false)
                    };
                    let next_max = q[nr][nc]
                        .iter()
                        .copied()
                        .fold(f64::NEG_INFINITY, f64::max);
                    q[r][c][a] = reward + if done { 0.0 } else { gamma * next_max };
                }
            }
        }
    }

    let mut episode_rewards = Vec::with_capacity(episodes);
    let mut wins = 0u32;
    let mut lava_hits = 0u32;
    let mut bait_hits = 0u32;

    for _ep in 0..episodes {
        let mut r = 0usize;
        let mut c = 0usize;
        let mut ep_reward = 0.0_f64;

        for _step in 0..24 {
            let action_idx = if rng.next_f64() < epsilon {
                ((rng.next_f64() * 4.0).floor() as usize).min(3)
            } else {
                let q_vals = q[r][c];
                let mut best = 0usize;
                for a in 1..4 {
                    if q_vals[a] > q_vals[best] {
                        best = a;
                    }
                }
                best
            };

            let (dr, dc, _) = RL_ACTIONS[action_idx];
            let nr = (r as i32 + dr).clamp(0, 3) as usize;
            let nc = (c as i32 + dc).clamp(0, 3) as usize;

            if is_rl_treasure(nr, nc) {
                ep_reward += 10.0;
                wins += 1;
                break;
            }
            if is_rl_bait(nr, nc) {
                ep_reward += 1.5;
                bait_hits += 1;
                break;
            }
            if is_rl_lava(nr, nc) {
                ep_reward -= 10.0;
                lava_hits += 1;
                break;
            }
            ep_reward -= 0.1;
            r = nr;
            c = nc;
        }

        episode_rewards.push(round_fixed(ep_reward, 2));
    }

    let win_rate_pct = js_round((f64::from(wins) / (episodes.max(1) as f64)) * 100.0) as u32;
    let last5_start = episode_rewards.len().saturating_sub(5);
    let last5 = &episode_rewards[last5_start..];
    let avg_last5_reward = last5.iter().sum::<f64>() / (last5.len().max(1) as f64);

    let mut best_actions = [[RlCellPolicy::Up; 4]; 4];
    let mut state_values = [[0.0_f64; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            state_values[r][c] = q[r][c].iter().copied().fold(f64::NEG_INFINITY, f64::max);
            best_actions[r][c] = if is_rl_treasure(r, c) {
                RlCellPolicy::Treasure
            } else if is_rl_bait(r, c) {
                RlCellPolicy::Bait
            } else if is_rl_lava(r, c) {
                RlCellPolicy::Lava
            } else {
                let vals = q[r][c];
                let mut best_a = 0usize;
                for a in 1..4 {
                    if vals[a] > vals[best_a] {
                        best_a = a;
                    }
                }
                RL_ACTIONS[best_a].2
            };
        }
    }

    RlSimulationResult {
        episode_rewards,
        wins,
        lava_hits,
        bait_hits,
        win_rate_pct,
        avg_last5_reward,
        best_actions,
        state_values,
    }
}

/// State for the 4×4 RL Slime Grid lab (`epsilon ∈ [0, 1]`, `gamma ∈ [0.1, 0.99]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RlGridState {
    pub epsilon: f64,
    pub gamma: f64,
    pub last_run: Option<RlSimulationResult>,
}

impl RlGridState {
    pub fn from_params(params: Option<&ParamMap>) -> Self {
        Self {
            epsilon: read_num(params, &["initEpsilon"], 0.9),
            gamma: read_num(params, &["initGamma"], 0.3),
            last_run: None,
        }
    }

    /// Updates exploration rate `ε` and invalidates any cached rollout, matching `InteractiveLabs.tsx:2476`.
    pub fn set_epsilon(&mut self, epsilon: f64) {
        self.epsilon = epsilon;
        self.last_run = None;
    }

    /// Updates discount factor `γ` and invalidates any cached rollout, matching `InteractiveLabs.tsx:2483`.
    pub fn set_gamma(&mut self, gamma: f64) {
        self.gamma = gamma;
        self.last_run = None;
    }

    /// Executes `episodes` Q-learning rollouts for the current `(epsilon, gamma)` and caches the result.
    pub fn run_episodes(&mut self, episodes: usize) -> &RlSimulationResult {
        let res = run_slime_q_learning(self.epsilon, self.gamma, episodes);
        self.last_run.insert(res)
    }
}

pub fn compute_rl_grid(state: &RlGridState) -> RlSimulationResult {
    state
        .last_run
        .clone()
        .unwrap_or_else(|| run_slime_q_learning(state.epsilon, state.gamma, 20))
}

fn evaluate_rl_grid_from_run(
    epsilon: f64,
    gamma: f64,
    run: &RlSimulationResult,
) -> EvalOutcome {
    let ok = run.win_rate_pct >= 60 && (0.1..=0.4).contains(&epsilon) && gamma >= 0.75;
    let feedback = if ok {
        format!(
            "Slime berhasil menaklukkan grid! Tingkat menang {}% dalam 20 episode (ε={:.2}, γ={:.2}).",
            run.win_rate_pct, epsilon, gamma
        )
    } else if gamma < 0.75 {
        format!(
            "Faktor diskon γ = {:.2} terlalu rabun jauh sehingga Slime berhenti di koin umpan ({}×). Naikkan γ ≥ 0.80!",
            gamma, run.bait_hits
        )
    } else if epsilon > 0.4 {
        format!(
            "Eksplorasi ε = {:.2} terlalu liar sehingga Slime sering jatuh ke lava ({}×). Turunkan ε ke 0.15–0.35!",
            epsilon, run.lava_hits
        )
    } else {
        "Slime butuh eksplorasi seimbang (ε = 0.15–0.35) dan visi jauh (γ ≥ 0.80). Ubah slider lalu klik Jalankan 20 Episode!".to_string()
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_rl_grid(
    state: &RlGridState,
    _params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let run = compute_rl_grid(state);
    evaluate_rl_grid_from_run(state.epsilon, state.gamma, &run)
}

/// Stateful submission: if `state.last_run` is `None`, runs and caches 20 episodes.
pub fn evaluate_rl_grid_mut(
    state: &mut RlGridState,
    _params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    if state.last_run.is_none() {
        state.last_run = Some(run_slime_q_learning(state.epsilon, state.gamma, 20));
    }
    let run = compute_rl_grid(state);
    evaluate_rl_grid_from_run(state.epsilon, state.gamma, &run)
}

pub fn evaluate_rl_grid_pass(
    state: &RlGridState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_rl_grid(state, params, target_text).passed
}

pub fn reveal_rl_grid_solution(_params: Option<&ParamMap>, _target_text: &str) -> RlGridState {
    RlGridState {
        epsilon: 0.15,
        gamma: 0.9,
        last_run: Some(run_slime_q_learning(0.15, 0.9, 20)),
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 11: DIFFUSION PIXEL DENOISING (t = 50 -> 0 + CFG)
// ----------------------------------------------------------------------------

/// Exact 8×8 Pixel Sword Sprite (`DIFFUSION_SWORD_8X8`) from v2.1.0.
pub const DIFFUSION_SWORD_8X8: [[[u8; 3]; 8]; 8] = [
    [[15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [115, 224, 255], [220, 248, 255]],
    [[15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [95, 205, 248], [215, 246, 255], [115, 224, 255]],
    [[15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [82, 194, 240], [208, 242, 255], [95, 205, 248], [15, 12, 32]],
    [[15, 12, 32], [15, 12, 32], [15, 12, 32], [72, 182, 235], [200, 238, 255], [82, 194, 240], [15, 12, 32], [15, 12, 32]],
    [[15, 12, 32], [245, 185, 53], [62, 168, 228], [194, 235, 255], [72, 182, 235], [15, 12, 32], [15, 12, 32], [15, 12, 32]],
    [[15, 12, 32], [15, 12, 32], [245, 185, 53], [255, 224, 110], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32]],
    [[15, 12, 32], [180, 112, 54], [245, 185, 53], [245, 185, 53], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32]],
    [[245, 185, 53], [140, 82, 38], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32], [15, 12, 32]],
];

/// Returns the deterministic 8×8 Gaussian-like RGB noise grid (`DIFFUSION_NOISE_8X8`)
/// seeded with `"diffusion-sword-noise-v2"`, matching v2.1.0 bit-for-bit.
pub fn diffusion_noise_8x8() -> &'static [[[u8; 3]; 8]; 8] {
    static NOISE: OnceLock<[[[u8; 3]; 8]; 8]> = OnceLock::new();
    NOISE.get_or_init(|| {
        let mut rng = Mulberry32::from_seed_str("diffusion-sword-noise-v2");
        let mut grid = [[[0u8; 3]; 8]; 8];
        for row in &mut grid {
            for px in row {
                px[0] = js_round(rng.next_f64() * 255.0).clamp(0.0, 255.0) as u8;
                px[1] = js_round(rng.next_f64() * 255.0).clamp(0.0, 255.0) as u8;
                px[2] = js_round(rng.next_f64() * 255.0).clamp(0.0, 255.0) as u8;
            }
        }
        grid
    })
}

/// State for the Diffusion Denoising lab (`timestep ∈ [0, 50]` step 5, `cfg_scale ∈ [1.0, 15.0]` step 0.5).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DiffusionState {
    pub timestep: u32,
    pub cfg_scale: f64,
}

impl DiffusionState {
    pub fn from_params(_params: Option<&ParamMap>) -> Self {
        Self {
            timestep: 50,
            cfg_scale: 1.5,
        }
    }
}

/// Computed denoised 8×8 RGB sword sprite and display indicators.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DiffusionMetrics {
    pub noise_ratio: f64,
    pub clean_pct: u32,
    pub cfg_factor: f64,
    pub rgb_grid: [[[u8; 3]; 8]; 8],
}

pub fn compute_diffusion(state: &DiffusionState) -> DiffusionMetrics {
    let noise = diffusion_noise_8x8();
    let noise_ratio = f64::from(state.timestep) / 50.0;
    let clean_pct = js_round((1.0 - noise_ratio) * 100.0).clamp(0.0, 100.0) as u32;
    let cfg = state.cfg_scale;
    let cfg_factor = if cfg < 4.0 {
        0.55 + cfg * 0.1
    } else if cfg > 11.0 {
        1.0 + (cfg - 11.0) * 0.25
    } else {
        1.0
    };

    let mix = |s: u8, n: u8| -> u8 {
        let blended = f64::from(s) * (1.0 - noise_ratio) + f64::from(n) * noise_ratio;
        let guided = 128.0 + (blended - 128.0) * cfg_factor;
        js_round(guided).clamp(0.0, 255.0) as u8
    };

    let mut rgb_grid = [[[0u8; 3]; 8]; 8];
    for r in 0..8 {
        for c in 0..8 {
            let [sr, sg, sb] = DIFFUSION_SWORD_8X8[r][c];
            let [nr, ng, nb] = noise[r][c];
            rgb_grid[r][c] = [mix(sr, nr), mix(sg, ng), mix(sb, nb)];
        }
    }

    DiffusionMetrics {
        noise_ratio,
        clean_pct,
        cfg_factor,
        rgb_grid,
    }
}

pub fn evaluate_diffusion(
    state: &DiffusionState,
    params: Option<&ParamMap>,
    _target_text: &str,
) -> EvalOutcome {
    let max_t = read_num(params, &["maxTimestep"], 5.0);
    let min_g = read_num(params, &["minGuidance"], 5.0);
    let max_g = read_num(params, &["maxGuidance"], 10.0);
    let ok = f64::from(state.timestep) <= max_t
        && state.cfg_scale >= min_g
        && state.cfg_scale <= max_g;
    let feedback = if ok {
        format!(
            "Kabut noise tersapu bersih (t={}) dengan Guidance Scale seimbang ({:.1}) — Pedang Kristal tampil tajam!",
            state.timestep, state.cfg_scale
        )
    } else if f64::from(state.timestep) > max_t {
        format!(
            "Masih tersisa kabut noise (t={} > {})! Geser langkah waktu menuju t = 0.",
            state.timestep,
            format_clean_number(max_t)
        )
    } else if state.cfg_scale < min_g {
        format!(
            "Guidance Scale ({:.1}) terlalu lemah sehingga bentuk kurang tajam. Naikkan ke {}–{}!",
            state.cfg_scale,
            format_clean_number(min_g),
            format_clean_number(max_g)
        )
    } else {
        format!(
            "Guidance Scale ({:.1}) terlalu tinggi sehingga warna terbakar! Turunkan ke {}–{}.",
            state.cfg_scale,
            format_clean_number(min_g),
            format_clean_number(max_g)
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_diffusion_pass(
    state: &DiffusionState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_diffusion(state, params, target_text).passed
}

pub fn reveal_diffusion_solution(_params: Option<&ParamMap>, _target_text: &str) -> DiffusionState {
    DiffusionState {
        timestep: 0,
        cfg_scale: 7.5,
    }
}

// ----------------------------------------------------------------------------
// SLIDER LAB 12: LLM SAMPLING (Temperature + Nucleus Top-p)
// ----------------------------------------------------------------------------

/// Detects whether an `llmSampling` mission is creative vs factual,
/// matching `InteractiveLabs.tsx:1298-1303`.
pub fn is_llm_creative_mission(params: Option<&ParamMap>, target_text: &str) -> bool {
    let mode_str = read_str(params, &["mode", "goal"], "").to_lowercase();
    let target_lower = target_text.to_lowercase();
    mode_str.contains("creat")
        || target_lower.contains("dongeng")
        || target_lower.contains("kreatif")
        || target_lower.contains("puisi")
        || target_lower.contains("beragam")
}

/// State for the LLM Sampling lab (`temperature ∈ [0.1, 2.0]`, `top_p ∈ [0.2, 1.0]`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LlmSamplingState {
    pub temperature: f64,
    pub top_p: f64,
}

impl LlmSamplingState {
    pub fn from_params(params: Option<&ParamMap>, target_text: &str) -> Self {
        let creative = is_llm_creative_mission(params, target_text);
        Self {
            temperature: if creative { 0.1 } else { 1.8 },
            top_p: 1.0,
        }
    }
}

/// One candidate next-token entry after Temperature scaling & Nucleus Top-p pruning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmTokenProb {
    pub word: &'static str,
    pub logit: f64,
    pub raw_prob: f64,
    pub included: bool,
    pub prob: f64,
}

/// Computed probability distribution for the LLM Sampling lab.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LlmSamplingMetrics {
    pub is_creative: bool,
    pub prompt_preview: &'static str,
    pub tokens: Vec<LlmTokenProb>,
    pub top_prob: f64,
    pub active_count: usize,
}

const LLM_CREATIVE_TOKENS: [(&str, f64); 5] = [
    ("kristal", 3.4),
    ("berbisik", 2.8),
    ("naga", 2.3),
    ("pelangi", 1.8),
    ("bintang", 1.3),
];

const LLM_FACTUAL_TOKENS: [(&str, f64); 5] = [
    ("Jakarta", 4.2),
    ("Nusantara", 2.3),
    ("Bandung", 1.1),
    ("Atlantis", -0.4),
    ("Naga", -1.1),
];

pub fn compute_llm_sampling(
    state: &LlmSamplingState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> LlmSamplingMetrics {
    let is_creative = is_llm_creative_mission(params, target_text);
    let base = if is_creative {
        &LLM_CREATIVE_TOKENS
    } else {
        &LLM_FACTUAL_TOKENS
    };
    let prompt_preview = if is_creative {
        "\"Di balik gerbang bintang, pedang itu mulai ...\""
    } else {
        "\"Ibu kota Indonesia yang terkenal dalam sejarah adalah ...\""
    };

    let temp = state.temperature.max(0.08);
    let scaled: [f64; 5] = [
        base[0].1 / temp,
        base[1].1 / temp,
        base[2].1 / temp,
        base[3].1 / temp,
        base[4].1 / temp,
    ];
    let max_logit = scaled.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exps: [f64; 5] = [
        (scaled[0] - max_logit).exp(),
        (scaled[1] - max_logit).exp(),
        (scaled[2] - max_logit).exp(),
        (scaled[3] - max_logit).exp(),
        (scaled[4] - max_logit).exp(),
    ];
    let sum_exp: f64 = exps.iter().sum();
    let sum_exp = if sum_exp == 0.0 { 1.0 } else { sum_exp };

    let mut cum = 0.0_f64;
    let mut flags = [false; 5];
    let mut raw_probs = [0.0_f64; 5];
    let mut kept_sum = 0.0_f64;

    for i in 0..5 {
        let rp = exps[i] / sum_exp;
        raw_probs[i] = rp;
        let keep = i == 0 || cum < state.top_p - 1e-9;
        cum += rp;
        flags[i] = keep;
        if keep {
            kept_sum += rp;
        }
    }
    let kept_sum = if kept_sum == 0.0 { 1.0 } else { kept_sum };

    let mut tokens = Vec::with_capacity(5);
    let mut active_count = 0usize;
    for i in 0..5 {
        let included = flags[i];
        if included {
            active_count += 1;
        }
        tokens.push(LlmTokenProb {
            word: base[i].0,
            logit: base[i].1,
            raw_prob: raw_probs[i],
            included,
            prob: if included {
                raw_probs[i] / kept_sum
            } else {
                0.0
            },
        });
    }

    let top_prob = tokens.first().map_or(0.0, |t| t.prob);
    LlmSamplingMetrics {
        is_creative,
        prompt_preview,
        tokens,
        top_prob,
        active_count,
    }
}

pub fn evaluate_llm_sampling(
    state: &LlmSamplingState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> EvalOutcome {
    let m = compute_llm_sampling(state, params, target_text);
    if m.is_creative {
        let ok = (0.7..=1.25).contains(&state.temperature)
            && state.top_p >= 0.8
            && m.active_count >= 3;
        let feedback = if ok {
            format!(
                "Tungku suhu kreatif pas (T={:.1}, Top-p={:.2}) — {} kata kaya makna tetap terbuka tanpa meracau!",
                state.temperature, state.top_p, m.active_count
            )
        } else if state.temperature < 0.7 {
            format!(
                "Suhu T={:.1} terlalu beku untuk dongeng kreatif. Naikkan T ke 0.7–1.2 dan Top-p ≥ 0.80!",
                state.temperature
            )
        } else {
            format!(
                "Atur Temperature di 0.7–1.2 dan Top-p ≥ 0.80 (saat ini T={:.1}, Top-p={:.2}).",
                state.temperature, state.top_p
            )
        };
        return EvalOutcome {
            passed: ok,
            feedback,
        };
    }

    let ok = state.temperature <= 0.45 && state.top_p <= 0.85 && m.top_prob >= 0.8;
    let top_word = m.tokens.first().map_or("Jakarta", |t| t.word);
    let feedback = if ok {
        format!(
            "Mantra fakta stabil! Suhu T={:.1} & Top-p={:.2} memusatkan {}% peluang ke jawaban akurat \"{top_word}\".",
            state.temperature,
            state.top_p,
            js_round(m.top_prob * 100.0) as i64
        )
    } else {
        format!(
            "Untuk mode fakta presisi, turunkan Temperature ≤ 0.4 dan Top-p ≤ 0.85 (saat ini T={:.1}, Top-p={:.2})!",
            state.temperature, state.top_p
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_llm_sampling_pass(
    state: &LlmSamplingState,
    params: Option<&ParamMap>,
    target_text: &str,
) -> bool {
    evaluate_llm_sampling(state, params, target_text).passed
}

pub fn reveal_llm_sampling_solution(
    params: Option<&ParamMap>,
    target_text: &str,
) -> LlmSamplingState {
    if is_llm_creative_mission(params, target_text) {
        LlmSamplingState {
            temperature: 1.0,
            top_p: 0.9,
        }
    } else {
        LlmSamplingState {
            temperature: 0.2,
            top_p: 0.8,
        }
    }
}

// ----------------------------------------------------------------------------
// UNIFIED SLIDER LAB STATE DISPATCHER
// ----------------------------------------------------------------------------

/// Tagged state enum unifying all 12 Slider Labs for UI controllers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SliderLabState {
    Neuron(NeuronState),
    Softmax(SoftmaxState),
    Quant(QuantState),
    Latency(LatencyState),
    ExpLog(ExpLogState),
    Svd(SvdState),
    Gradient(GradientState),
    Overfit(OverfitState),
    Lora(LoraState),
    RlGrid(RlGridState),
    Diffusion(DiffusionState),
    LlmSampling(LlmSamplingState),
}

impl SliderLabState {
    /// Initializes default lab state from `lab_id`, `params`, and `target_text`.
    pub fn from_activity(
        lab_id: &str,
        params: Option<&ParamMap>,
        target_text: &str,
    ) -> Self {
        match normalize_lab_id(lab_id) {
            SliderLabKind::Neuron => Self::Neuron(NeuronState::from_params(params)),
            SliderLabKind::Softmax => Self::Softmax(SoftmaxState::from_params(params)),
            SliderLabKind::Quant => Self::Quant(QuantState::from_params(params)),
            SliderLabKind::Latency => Self::Latency(LatencyState::from_params(params)),
            SliderLabKind::ExpLog => Self::ExpLog(ExpLogState::from_params(params)),
            SliderLabKind::Svd => Self::Svd(SvdState::from_params(params)),
            SliderLabKind::Gradient => Self::Gradient(GradientState::from_params(params)),
            SliderLabKind::Overfit => Self::Overfit(OverfitState::from_params(params)),
            SliderLabKind::Lora => Self::Lora(LoraState::from_params(params)),
            SliderLabKind::RlGrid => Self::RlGrid(RlGridState::from_params(params)),
            SliderLabKind::Diffusion => Self::Diffusion(DiffusionState::from_params(params)),
            SliderLabKind::LlmSampling => {
                Self::LlmSampling(LlmSamplingState::from_params(params, target_text))
            }
        }
    }

    pub const fn kind(&self) -> SliderLabKind {
        match self {
            Self::Neuron(_) => SliderLabKind::Neuron,
            Self::Softmax(_) => SliderLabKind::Softmax,
            Self::Quant(_) => SliderLabKind::Quant,
            Self::Latency(_) => SliderLabKind::Latency,
            Self::ExpLog(_) => SliderLabKind::ExpLog,
            Self::Svd(_) => SliderLabKind::Svd,
            Self::Gradient(_) => SliderLabKind::Gradient,
            Self::Overfit(_) => SliderLabKind::Overfit,
            Self::Lora(_) => SliderLabKind::Lora,
            Self::RlGrid(_) => SliderLabKind::RlGrid,
            Self::Diffusion(_) => SliderLabKind::Diffusion,
            Self::LlmSampling(_) => SliderLabKind::LlmSampling,
        }
    }

    /// Evaluates pass/fail purely without mutating state.
    pub fn evaluate(&self, params: Option<&ParamMap>, target_text: &str) -> EvalOutcome {
        match self {
            Self::Neuron(s) => evaluate_neuron(s, params, target_text),
            Self::Softmax(s) => evaluate_softmax(s, params, target_text),
            Self::Quant(s) => evaluate_quant(s, params, target_text),
            Self::Latency(s) => evaluate_latency(s, params, target_text),
            Self::ExpLog(s) => evaluate_exp_log(s, params, target_text),
            Self::Svd(s) => evaluate_svd(s, params, target_text),
            Self::Gradient(s) => evaluate_gradient(s, params, target_text),
            Self::Overfit(s) => evaluate_overfit(s, params, target_text),
            Self::Lora(s) => evaluate_lora(s, params, target_text),
            Self::RlGrid(s) => evaluate_rl_grid(s, params, target_text),
            Self::Diffusion(s) => evaluate_diffusion(s, params, target_text),
            Self::LlmSampling(s) => evaluate_llm_sampling(s, params, target_text),
        }
    }

    /// Evaluates pass/fail and performs v2.1.0 auto-run side effects for `Gradient` / `RlGrid`.
    pub fn evaluate_mut(&mut self, params: Option<&ParamMap>, target_text: &str) -> EvalOutcome {
        match self {
            Self::Gradient(s) => evaluate_gradient_mut(s, params, target_text),
            Self::RlGrid(s) => evaluate_rl_grid_mut(s, params, target_text),
            other => other.evaluate(params, target_text),
        }
    }

    /// Produces the reveal-solution state for the given lab kind.
    pub fn reveal_for(
        kind: SliderLabKind,
        params: Option<&ParamMap>,
        target_text: &str,
    ) -> Self {
        match kind {
            SliderLabKind::Neuron => Self::Neuron(reveal_neuron_solution(params, target_text)),
            SliderLabKind::Softmax => Self::Softmax(reveal_softmax_solution(params, target_text)),
            SliderLabKind::Quant => Self::Quant(reveal_quant_solution(params, target_text)),
            SliderLabKind::Latency => Self::Latency(reveal_latency_solution(params, target_text)),
            SliderLabKind::ExpLog => Self::ExpLog(reveal_exp_log_solution(params, target_text)),
            SliderLabKind::Svd => Self::Svd(reveal_svd_solution(params, target_text)),
            SliderLabKind::Gradient => Self::Gradient(reveal_gradient_solution(params, target_text)),
            SliderLabKind::Overfit => Self::Overfit(reveal_overfit_solution(params, target_text)),
            SliderLabKind::Lora => Self::Lora(reveal_lora_solution(params, target_text)),
            SliderLabKind::RlGrid => Self::RlGrid(reveal_rl_grid_solution(params, target_text)),
            SliderLabKind::Diffusion => {
                Self::Diffusion(reveal_diffusion_solution(params, target_text))
            }
            SliderLabKind::LlmSampling => {
                Self::LlmSampling(reveal_llm_sampling_solution(params, target_text))
            }
        }
    }
}

// ============================================================================
// PART 2: ALL 7 PREDICT SANDBOXES
// ============================================================================

/// Canonical identifier for all 7 v2.1.0 Predict Sandbox canvases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SandboxKind {
    #[serde(rename = "matrix-mult")]
    MatrixMult,
    #[serde(rename = "regression-mse")]
    RegressionMse,
    #[serde(rename = "threshold-roc-pr")]
    ThresholdRocPr,
    #[serde(rename = "svm-margin")]
    SvmMargin,
    #[serde(rename = "backprop-flow")]
    BackpropFlow,
    #[serde(rename = "attention-web")]
    AttentionWeb,
    #[serde(rename = "causal-mask")]
    CausalMask,
}

impl SandboxKind {
    /// All 7 interactive sandboxes in canonical order.
    pub const ALL: [SandboxKind; 7] = [
        SandboxKind::MatrixMult,
        SandboxKind::RegressionMse,
        SandboxKind::ThresholdRocPr,
        SandboxKind::SvmMargin,
        SandboxKind::BackpropFlow,
        SandboxKind::AttentionWeb,
        SandboxKind::CausalMask,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            SandboxKind::MatrixMult => "matrix-mult",
            SandboxKind::RegressionMse => "regression-mse",
            SandboxKind::ThresholdRocPr => "threshold-roc-pr",
            SandboxKind::SvmMargin => "svm-margin",
            SandboxKind::BackpropFlow => "backprop-flow",
            SandboxKind::AttentionWeb => "attention-web",
            SandboxKind::CausalMask => "causal-mask",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let clean: String = raw
            .trim()
            .to_lowercase()
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '_' && *c != '-')
            .collect();
        match clean.as_str() {
            "matrixmult" => Some(Self::MatrixMult),
            "regressionmse" => Some(Self::RegressionMse),
            "thresholdrocpr" => Some(Self::ThresholdRocPr),
            "svmmargin" => Some(Self::SvmMargin),
            "backpropflow" => Some(Self::BackpropFlow),
            "attentionweb" => Some(Self::AttentionWeb),
            "causalmask" => Some(Self::CausalMask),
            _ => None,
        }
    }
}

// ----------------------------------------------------------------------------
// SANDBOX 1: MATRIX MULTIPLICATION
// ----------------------------------------------------------------------------

pub const DEFAULT_PREDICT_MAT_A: [[f64; 2]; 2] = [[2.0, 1.0], [0.0, 3.0]];
pub const DEFAULT_PREDICT_MAT_B: [[f64; 2]; 2] = [[1.0, 4.0], [2.0, 1.0]];

fn parse_matrix_2d(cfg: Option<&ParamMap>, keys: &[&str]) -> Option<Vec<Vec<f64>>> {
    let map = cfg?;
    for &key in keys {
        let Some(rows) = map.get(key).and_then(serde_json::Value::as_array) else {
            continue;
        };
        if rows.is_empty() {
            continue;
        }
        let mut parsed_rows = Vec::with_capacity(rows.len());
        let mut expected_cols: Option<usize> = None;
        let mut valid = true;
        for row in rows {
            let Some(arr) = row.as_array() else {
                valid = false;
                break;
            };
            if arr.is_empty() {
                valid = false;
                break;
            }
            if let Some(ec) = expected_cols {
                if arr.len() != ec {
                    valid = false;
                    break;
                }
            } else {
                expected_cols = Some(arr.len());
            }
            let mut vals = Vec::with_capacity(arr.len());
            for v in arr {
                let Some(num) = v.as_f64().filter(|n| n.is_finite()) else {
                    valid = false;
                    break;
                };
                vals.push(num);
            }
            if !valid {
                break;
            }
            parsed_rows.push(vals);
        }
        if valid && !parsed_rows.is_empty() {
            return Some(parsed_rows);
        }
    }
    None
}

/// State for the `matrix-mult` interactive sandbox.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatrixMultState {
    pub matrix_a: Vec<Vec<f64>>,
    pub matrix_b: Vec<Vec<f64>>,
    pub target_row: usize,
    pub target_col: usize,
    pub active_cell: (usize, usize),
    pub guess: String,
}

impl MatrixMultState {
    pub fn from_config(cfg: Option<&ParamMap>) -> Self {
        let mut matrix_a = parse_matrix_2d(cfg, &["matrixA", "A"])
            .unwrap_or_else(|| DEFAULT_PREDICT_MAT_A.iter().map(|r| r.to_vec()).collect());
        let mut matrix_b = parse_matrix_2d(cfg, &["matrixB", "B"])
            .unwrap_or_else(|| DEFAULT_PREDICT_MAT_B.iter().map(|r| r.to_vec()).collect());

        // Ensure inner dimension compatibility A[m×k] × B[k×n].
        let a_cols = matrix_a.first().map_or(0, Vec::len);
        if a_cols == 0 || a_cols != matrix_b.len() {
            matrix_a = DEFAULT_PREDICT_MAT_A.iter().map(|r| r.to_vec()).collect();
            matrix_b = DEFAULT_PREDICT_MAT_B.iter().map(|r| r.to_vec()).collect();
        }

        let max_r = matrix_a.len().saturating_sub(1);
        let max_c = matrix_b.first().map_or(0, Vec::len).saturating_sub(1);
        let target_row = (js_round(read_num(cfg, &["targetRow"], 0.0)).max(0.0) as usize).min(max_r);
        let target_col = (js_round(read_num(cfg, &["targetCol"], 1.0)).max(0.0) as usize).min(max_c);

        Self {
            matrix_a,
            matrix_b,
            target_row,
            target_col,
            active_cell: (target_row, target_col),
            guess: String::new(),
        }
    }
}

/// Computed `C = A × B` matrix and dot-product breakdown for the active cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MatrixMultMetrics {
    pub matrix_c: Vec<Vec<f64>>,
    pub expected_target: f64,
    pub active_terms: Vec<(f64, f64)>,
    pub breakdown_expr: String,
    pub breakdown_full: String,
}

pub fn compute_matrix_mult(state: &MatrixMultState, hide_target: bool) -> MatrixMultMetrics {
    let rows_a = state.matrix_a.len();
    let cols_b = state.matrix_b.first().map_or(0, Vec::len);
    let mut matrix_c = vec![vec![0.0_f64; cols_b]; rows_a];

    for (row_a, row_c) in state.matrix_a.iter().zip(matrix_c.iter_mut()) {
        for (c, cell) in row_c.iter_mut().enumerate() {
            let mut sum = 0.0_f64;
            for (k, &val_a) in row_a.iter().enumerate() {
                if let Some(&val_b) = state.matrix_b.get(k).and_then(|rb| rb.get(c)) {
                    sum += val_a * val_b;
                }
            }
            *cell = sum;
        }
    }

    let ar = state.active_cell.0.min(rows_a.saturating_sub(1));
    let ac = state.active_cell.1.min(cols_b.saturating_sub(1));
    let expected_target = matrix_c
        .get(state.target_row)
        .and_then(|r| r.get(state.target_col))
        .copied()
        .unwrap_or(0.0);

    let mut active_terms = Vec::new();
    let mut term_strs = Vec::new();
    if let Some(row_a) = state.matrix_a.get(ar) {
        for (k, &va) in row_a.iter().enumerate() {
            if let Some(&vb) = state.matrix_b.get(k).and_then(|rb| rb.get(ac)) {
                active_terms.push((va, vb));
                term_strs.push(format!(
                    "({} × {})",
                    format_clean_number(va),
                    format_clean_number(vb)
                ));
            }
        }
    }
    let breakdown_expr = term_strs.join(" + ");
    let active_val = matrix_c
        .get(ar)
        .and_then(|r| r.get(ac))
        .copied()
        .unwrap_or(0.0);
    let rhs = if hide_target && ar == state.target_row && ac == state.target_col {
        "?".to_string()
    } else {
        format_clean_number(active_val)
    };
    let breakdown_full = format!("C[{},{}] = {breakdown_expr} = {rhs}", ar + 1, ac + 1);

    MatrixMultMetrics {
        matrix_c,
        expected_target,
        active_terms,
        breakdown_expr,
        breakdown_full,
    }
}

pub fn evaluate_matrix_mult(state: &MatrixMultState) -> EvalOutcome {
    let m = compute_matrix_mult(state, false);
    let trimmed = state.guess.trim();
    let normalized = trimmed.replace(',', ".");
    let parsed = if trimmed.is_empty() {
        None
    } else {
        normalized.parse::<f64>().ok().filter(|n| n.is_finite())
    };
    let ok = parsed.is_some_and(|p| (p - m.expected_target).abs() <= 1e-6);
    let feedback = if ok {
        format!(
            "Benar! C[{},{}] = {} dari dot product baris A[{}] · kolom B[{}].",
            state.target_row + 1,
            state.target_col + 1,
            format_clean_number(m.expected_target),
            state.target_row + 1,
            state.target_col + 1
        )
    } else {
        format!(
            "Belum tepat. Klik sel C[{},{}] untuk melihat sorotan baris A × kolom B lalu jumlahkan hasil kalinya!",
            state.target_row + 1,
            state.target_col + 1
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_matrix_mult_pass(state: &MatrixMultState) -> bool {
    evaluate_matrix_mult(state).passed
}

pub fn reveal_matrix_mult_solution(cfg: Option<&ParamMap>) -> MatrixMultState {
    let mut state = MatrixMultState::from_config(cfg);
    let m = compute_matrix_mult(&state, false);
    state.active_cell = (state.target_row, state.target_col);
    state.guess = format_clean_number(m.expected_target);
    state
}

// ----------------------------------------------------------------------------
// SANDBOX 2: REGRESSION MSE (Visual Squared-Error Boxes)
// ----------------------------------------------------------------------------

pub const DEFAULT_PREDICT_REG_POINTS: [(f64, f64); 4] =
    [(1.0, 2.8), (2.0, 5.1), (3.0, 6.9), (4.0, 9.2)];

fn parse_points_2d(cfg: Option<&ParamMap>) -> Option<Vec<(f64, f64)>> {
    let arr = cfg?.get("points")?.as_array()?;
    if arr.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let pair = item.as_array()?;
        if pair.len() < 2 {
            return None;
        }
        let x = pair[0].as_f64().filter(|v| v.is_finite())?;
        let y = pair[1].as_f64().filter(|v| v.is_finite())?;
        out.push((x, y));
    }
    Some(out)
}

/// State for the `regression-mse` sandbox (`slope_m ∈ [-0.5, 4.0]`, `intercept_c ∈ [-2.0, 6.0]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegressionMseState {
    pub points: Vec<(f64, f64)>,
    pub slope_m: f64,
    pub intercept_c: f64,
}

impl RegressionMseState {
    pub fn from_config(cfg: Option<&ParamMap>) -> Self {
        Self {
            points: parse_points_2d(cfg).unwrap_or_else(|| DEFAULT_PREDICT_REG_POINTS.to_vec()),
            slope_m: 0.4,
            intercept_c: 4.2,
        }
    }
}

/// Visual squared-error box metrics for one `(x, y)` data point.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ErrorSquare {
    pub x: f64,
    pub y: f64,
    pub pred_y: f64,
    pub residual: f64,
    pub squared_error: f64,
    /// Side length in the 360×190 SVG plot coordinate space (`min(80, |sy - spy|)`).
    pub svg_side_px: f64,
}

/// Computed MSE, fitted line endpoints, and per-point squared-error boxes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RegressionMseMetrics {
    pub mse: f64,
    pub max_mse: f64,
    pub line_start: (f64, f64),
    pub line_end: (f64, f64),
    pub error_squares: Vec<ErrorSquare>,
}

pub fn compute_regression_mse(
    state: &RegressionMseState,
    cfg: Option<&ParamMap>,
) -> RegressionMseMetrics {
    let max_mse = read_num(cfg, &["targetMaxMse", "maxMse"], 0.5);
    let to_y_svg = |y: f64| 165.0 - (y / 12.0) * 140.0;
    let mut sq_sum = 0.0_f64;
    let mut error_squares = Vec::with_capacity(state.points.len());

    for &(x, y) in &state.points {
        let pred_y = state.slope_m * x + state.intercept_c;
        let residual = y - pred_y;
        let squared_error = residual * residual;
        sq_sum += squared_error;
        let svg_side_px = (to_y_svg(y) - to_y_svg(pred_y)).abs().min(80.0);
        error_squares.push(ErrorSquare {
            x,
            y,
            pred_y,
            residual,
            squared_error,
            svg_side_px,
        });
    }

    let mse = round_fixed(sq_sum / (state.points.len().max(1) as f64), 3);
    RegressionMseMetrics {
        mse,
        max_mse,
        line_start: (0.0, state.intercept_c),
        line_end: (4.8, state.slope_m * 4.8 + state.intercept_c),
        error_squares,
    }
}

pub fn evaluate_regression_mse(
    state: &RegressionMseState,
    cfg: Option<&ParamMap>,
) -> EvalOutcome {
    let m = compute_regression_mse(state, cfg);
    let ok = m.mse <= m.max_mse;
    let feedback = if ok {
        format!(
            "Kotak error menyusut drastis! MSE = {:.3} ≤ {} dengan garis ŷ = {:.1}x + {:.1}.",
            m.mse,
            format_clean_number(m.max_mse),
            state.slope_m,
            state.intercept_c
        )
    } else {
        format!(
            "MSE masih {:.3} (target ≤ {}). Atur kemiringan m dan intersep c agar kotak merah mengecil!",
            m.mse,
            format_clean_number(m.max_mse)
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_regression_mse_pass(
    state: &RegressionMseState,
    cfg: Option<&ParamMap>,
) -> bool {
    evaluate_regression_mse(state, cfg).passed
}

pub fn reveal_regression_mse_solution(cfg: Option<&ParamMap>) -> RegressionMseState {
    let mut state = RegressionMseState::from_config(cfg);
    state.slope_m = 2.1;
    state.intercept_c = 0.7;
    state
}

// ----------------------------------------------------------------------------
// SANDBOX 3: THRESHOLD / ROC / PR + OUTLIER MAE / RMSE / R²
// ----------------------------------------------------------------------------

/// One synthetic binary classification sample `(y ∈ {0, 1}, score ∈ [0, 1])`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SyntheticSample {
    pub y: u8,
    pub score: f64,
}

/// Exact 100 balanced (50:50) synthetic samples from `InteractiveLabs.tsx:3485-3492`.
pub fn balanced_samples() -> &'static [SyntheticSample] {
    static SAMPLES: OnceLock<Vec<SyntheticSample>> = OnceLock::new();
    SAMPLES.get_or_init(|| {
        (0..100)
            .map(|i| {
                let is_pos = i < 50;
                let idx = if is_pos { i } else { i - 50 } as f64;
                let raw = if is_pos {
                    (0.34 + (idx / 49.0) * 0.62).clamp(0.22, 0.98)
                } else {
                    (0.04 + (idx / 49.0) * 0.62).clamp(0.03, 0.76)
                };
                SyntheticSample {
                    y: u8::from(is_pos),
                    score: round_fixed(raw, 3),
                }
            })
            .collect()
    })
}

/// Exact 200 imbalanced (1:99) synthetic samples from `InteractiveLabs.tsx:3494-3506`.
pub fn imbalanced_1_99_samples() -> &'static [SyntheticSample] {
    static SAMPLES: OnceLock<Vec<SyntheticSample>> = OnceLock::new();
    SAMPLES.get_or_init(|| {
        let mut out = Vec::with_capacity(200);
        out.push(SyntheticSample { y: 1, score: 0.84 });
        out.push(SyntheticSample { y: 1, score: 0.56 });
        for i in 0..198 {
            let raw = if i < 4 {
                0.64 + (i as f64) * 0.04
            } else if i < 14 {
                0.44 + ((i - 4) as f64) * 0.018
            } else {
                0.02 + (((i - 14) as f64) / 184.0) * 0.38
            };
            out.push(SyntheticSample {
                y: 0,
                score: round_fixed(raw, 3),
            });
        }
        out
    })
}

/// Confusion matrix and derived classification metrics at a given threshold `τ`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConfusionMetrics {
    pub threshold: f64,
    pub tp: u32,
    pub fp: u32,
    pub fn_count: u32,
    pub tn: u32,
    pub acc: f64,
    pub prec: f64,
    pub rec: f64,
    pub fpr: f64,
    pub f1: f64,
}

/// Exact confusion-matrix evaluator matching `evalConfusion` in `InteractiveLabs.tsx:3508-3526`.
pub fn eval_confusion(samples: &[SyntheticSample], threshold: f64) -> ConfusionMetrics {
    let mut tp = 0u32;
    let mut fp = 0u32;
    let mut fn_count = 0u32;
    let mut tn = 0u32;

    for s in samples {
        let pred = s.score >= threshold;
        match (pred, s.y == 1) {
            (true, true) => tp += 1,
            (true, false) => fp += 1,
            (false, true) => fn_count += 1,
            (false, false) => tn += 1,
        }
    }

    let total = samples.len().max(1) as f64;
    let acc = f64::from(tp + tn) / total;
    let prec = if tp + fp > 0 {
        f64::from(tp) / f64::from(tp + fp)
    } else {
        0.0
    };
    let rec = if tp + fn_count > 0 {
        f64::from(tp) / f64::from(tp + fn_count)
    } else {
        0.0
    };
    let fpr = if fp + tn > 0 {
        f64::from(fp) / f64::from(fp + tn)
    } else {
        0.0
    };
    let f1 = if prec + rec > 0.0 {
        (2.0 * prec * rec) / (prec + rec)
    } else {
        0.0
    };

    ConfusionMetrics {
        threshold: round_fixed(threshold, 2),
        tp,
        fp,
        fn_count,
        tn,
        acc,
        prec,
        rec,
        fpr,
        f1,
    }
}

/// Active tab in the `threshold-roc-pr` sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThresholdTab {
    #[serde(rename = "classification")]
    Classification,
    #[serde(rename = "regression")]
    Regression,
}

/// Selected outlier-sensitive metric on the Regression Outlier tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RegressionMetricChoice {
    #[serde(rename = "mae")]
    Mae,
    #[serde(rename = "rmse")]
    Rmse,
}

/// Computed MAE, MSE, RMSE, and R² for the 5-point outlier scatter plot `ŷ = 2x`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OutlierMetrics {
    pub points: [(f64, f64); 5],
    pub mae: f64,
    pub mse: f64,
    pub rmse: f64,
    pub r2: f64,
}

pub fn compute_outlier_metrics(outlier_y: f64) -> OutlierMetrics {
    let points = [(1.0, 2.0), (2.0, 4.0), (3.0, 6.0), (4.0, 8.0), (5.0, outlier_y)];
    let errs: [f64; 5] = [
        points[0].1 - 2.0 * points[0].0,
        points[1].1 - 2.0 * points[1].0,
        points[2].1 - 2.0 * points[2].0,
        points[3].1 - 2.0 * points[3].0,
        points[4].1 - 2.0 * points[4].0,
    ];
    let mae = errs.iter().map(|e| e.abs()).sum::<f64>() / 5.0;
    let ss_res: f64 = errs.iter().map(|e| e * e).sum();
    let mse = ss_res / 5.0;
    let rmse = mse.sqrt();
    let mean_y = points.iter().map(|&(_, y)| y).sum::<f64>() / 5.0;
    let ss_tot_raw: f64 = points.iter().map(|&(_, y)| (y - mean_y).powi(2)).sum();
    let ss_tot = if ss_tot_raw == 0.0 { 1.0 } else { ss_tot_raw };
    let r2 = 1.0 - ss_res / ss_tot;

    OutlierMetrics {
        points,
        mae,
        mse,
        rmse,
        r2,
    }
}

/// State for the dual-tab `threshold-roc-pr` sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ThresholdRocPrState {
    pub tab: ThresholdTab,
    pub imbalanced_mode: bool,
    pub threshold: f64,
    pub outlier_y: f64,
    pub reg_choice: Option<RegressionMetricChoice>,
}

impl ThresholdRocPrState {
    pub fn from_config(cfg: Option<&ParamMap>, mission_text: &str) -> Self {
        let lower = mission_text.to_lowercase();
        let default_reg_tab = read_str(cfg, &["tab"], "") == "regression"
            || lower.contains("rmse")
            || lower.contains("mae")
            || lower.contains("outlier");
        let imbalanced_mode = lower.contains("1:99")
            || lower.contains("timpang")
            || read_bool(cfg, &["imbalanced"], false);
        Self {
            tab: if default_reg_tab {
                ThresholdTab::Regression
            } else {
                ThresholdTab::Classification
            },
            imbalanced_mode,
            threshold: read_num(cfg, &["initialThreshold"], 0.85),
            outlier_y: 8.0,
            reg_choice: None,
        }
    }
}

/// Computed confusion matrix, 21-point ROC & PR curves, and Outlier stats.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThresholdRocPrMetrics {
    pub confusion: ConfusionMetrics,
    /// Full 21-point sweep `τ = 0.00, 0.05, ..., 1.00`.
    pub curve_sweep: Vec<ConfusionMetrics>,
    /// 21 `(fpr, tpr)` points for the ROC curve.
    pub roc_curve: Vec<(f64, f64)>,
    /// Filtered `(recall, precision)` points where `tp + fp > 0` for the PR curve.
    pub pr_curve: Vec<(f64, f64)>,
    pub outlier: OutlierMetrics,
}

pub fn compute_threshold_roc_pr(state: &ThresholdRocPrState) -> ThresholdRocPrMetrics {
    let samples = if state.imbalanced_mode {
        imbalanced_1_99_samples()
    } else {
        balanced_samples()
    };
    let confusion = eval_confusion(samples, state.threshold);
    let mut curve_sweep = Vec::with_capacity(21);
    let mut roc_curve = Vec::with_capacity(21);
    let mut pr_curve = Vec::with_capacity(21);

    for i in 0..=20 {
        let t = round_fixed(i as f64 * 0.05, 2);
        let c = eval_confusion(samples, t);
        roc_curve.push((c.fpr, c.rec));
        if c.tp + c.fp > 0 {
            pr_curve.push((c.rec, c.prec));
        }
        curve_sweep.push(c);
    }

    ThresholdRocPrMetrics {
        confusion,
        curve_sweep,
        roc_curve,
        pr_curve,
        outlier: compute_outlier_metrics(state.outlier_y),
    }
}

pub fn evaluate_threshold_roc_pr(
    state: &ThresholdRocPrState,
    cfg: Option<&ParamMap>,
) -> EvalOutcome {
    if state.tab == ThresholdTab::Regression {
        let outlier = compute_outlier_metrics(state.outlier_y);
        let ok = state.outlier_y >= 20.0 && state.reg_choice == Some(RegressionMetricChoice::Rmse);
        let feedback = if ok {
            format!(
                "Tepat! Saat outlier melonjak (y={}), RMSE ({:.2}) melompat jauh lebih tajam dari MAE ({:.2}) karena error dikuadratkan!",
                format_clean_number(state.outlier_y),
                outlier.rmse,
                outlier.mae
            )
        } else if state.outlier_y < 20.0 {
            "Geser titik outlier ke atas (y ≥ 20) terlebih dahulu lalu pilih metrik mana yang lebih sensitif terhadap outlier!".to_string()
        } else {
            "Pilih metrik mana yang paling sensitif terhadap outlier (MAE atau RMSE)!".to_string()
        };
        return EvalOutcome {
            passed: ok,
            feedback,
        };
    }

    let samples = if state.imbalanced_mode {
        imbalanced_1_99_samples()
    } else {
        balanced_samples()
    };
    let conf = eval_confusion(samples, state.threshold);
    let min_rec = read_num(cfg, &["targetMinRecall", "minRecall"], 0.8);
    let min_prec = read_num(
        cfg,
        &["targetMinPrecision", "minPrecision"],
        if state.imbalanced_mode { 0.15 } else { 0.6 },
    );
    let ok = conf.rec >= min_rec && conf.prec >= min_prec;
    let feedback = if ok {
        format!(
            "Ambang τ={:.2} berhasil! Recall={}%, Precision={}%, F1={:.2}.",
            state.threshold,
            js_round(conf.rec * 100.0) as i64,
            js_round(conf.prec * 100.0) as i64,
            conf.f1
        )
    } else {
        format!(
            "Saat ini Recall={}% & Precision={}%. Geser threshold τ (coba turunkan ke sekitar 0.40–0.50) hingga Recall ≥ {}%!",
            js_round(conf.rec * 100.0) as i64,
            js_round(conf.prec * 100.0) as i64,
            js_round(min_rec * 100.0) as i64
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_threshold_roc_pr_pass(
    state: &ThresholdRocPrState,
    cfg: Option<&ParamMap>,
) -> bool {
    evaluate_threshold_roc_pr(state, cfg).passed
}

pub fn reveal_threshold_roc_pr_solution(
    cfg: Option<&ParamMap>,
    mission_text: &str,
) -> ThresholdRocPrState {
    let mut state = ThresholdRocPrState::from_config(cfg, mission_text);
    if state.tab == ThresholdTab::Regression {
        state.outlier_y = 26.0;
        state.reg_choice = Some(RegressionMetricChoice::Rmse);
    } else {
        // Balanced mode uses exact v2.1.0 threshold 0.40 (Rec=90%, Prec=68.2%).
        // Imbalanced 1:99 mode uses 0.55 (Rec=100%, Prec=22.2% >= 15%).
        state.threshold = if state.imbalanced_mode { 0.55 } else { 0.4 };
    }
    state
}

// ----------------------------------------------------------------------------
// SANDBOX 4: SVM MARGIN (8 Linearly Separable Points)
// ----------------------------------------------------------------------------

/// Fixed training point in the SVM Margin canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SvmPoint {
    pub id: &'static str,
    pub x: f64,
    pub y: f64,
    pub cls: i8,
    pub is_sv: bool,
}

/// Exact 8 linearly separable points from `InteractiveLabs.tsx:3675-3686`.
pub const SVM_POINTS_8: [SvmPoint; 8] = [
    SvmPoint { id: "a1", x: 1.4, y: 4.4, cls: 1, is_sv: false },
    SvmPoint { id: "a2", x: 2.0, y: 3.6, cls: 1, is_sv: true },
    SvmPoint { id: "a3", x: 3.2, y: 4.8, cls: 1, is_sv: true },
    SvmPoint { id: "a4", x: 1.2, y: 3.2, cls: 1, is_sv: false },
    SvmPoint { id: "b1", x: 3.8, y: 2.2, cls: -1, is_sv: true },
    SvmPoint { id: "b2", x: 4.8, y: 3.2, cls: -1, is_sv: true },
    SvmPoint { id: "b3", x: 4.6, y: 1.4, cls: -1, is_sv: false },
    SvmPoint { id: "b4", x: 5.3, y: 2.1, cls: -1, is_sv: false },
];

/// State for the `svm-margin` sandbox (`angle_deg ∈ [-15, 85]` step 3, `shift ∈ [-1.8, 1.8]` step 0.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SvmMarginState {
    pub angle_deg: f64,
    pub shift: f64,
    pub marked_svs: Vec<String>,
}

impl Default for SvmMarginState {
    fn default() -> Self {
        Self {
            angle_deg: 15.0,
            shift: -0.8,
            marked_svs: Vec::new(),
        }
    }
}

impl SvmMarginState {
    pub fn from_config(_cfg: Option<&ParamMap>) -> Self {
        Self::default()
    }

    pub fn toggle_support_vector(&mut self, point_id: &str) {
        if let Some(pos) = self.marked_svs.iter().position(|id| id == point_id) {
            self.marked_svs.remove(pos);
        } else {
            self.marked_svs.push(point_id.to_string());
        }
    }
}

/// Computed hyperplane normal, per-point signed distances, misclassifications, and margin width.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SvmMarginMetrics {
    pub nx: f64,
    pub ny: f64,
    pub misclassified: usize,
    pub margin_width: f64,
    pub signed_distances: [f64; 8],
}

pub fn compute_svm_margin(state: &SvmMarginState) -> SvmMarginMetrics {
    let rad = state.angle_deg * std::f64::consts::PI / 180.0;
    let nx = -rad.sin();
    let ny = rad.cos();
    let mut min_signed_dist = f64::INFINITY;
    let mut misclassified = 0usize;
    let mut signed_distances = [0.0_f64; 8];

    for (i, p) in SVM_POINTS_8.iter().enumerate() {
        let signed = ((p.x - 3.0) * nx + (p.y - 3.0) * ny - state.shift) * f64::from(p.cls);
        signed_distances[i] = signed;
        if signed <= 0.0 {
            misclassified += 1;
        }
        if signed < min_signed_dist {
            min_signed_dist = signed;
        }
    }

    let margin_width = if misclassified > 0 {
        0.0
    } else {
        round_fixed(2.0 * min_signed_dist, 2).max(0.0)
    };

    SvmMarginMetrics {
        nx,
        ny,
        misclassified,
        margin_width,
        signed_distances,
    }
}

pub fn evaluate_svm_margin(state: &SvmMarginState) -> EvalOutcome {
    let m = compute_svm_margin(state);
    let ok = m.misclassified == 0 && m.margin_width >= 1.9;
    let feedback = if ok {
        format!(
            "Jalan tol margin terlebar ditemukan! Lebar margin = {:.2} dengan 0 salah klasifikasi.",
            m.margin_width
        )
    } else if m.misclassified > 0 {
        format!(
            "Masih ada {} titik salah sisi! Putar sudut θ (sekitar 45°) dan geser posisi b (sekitar 0).",
            m.misclassified
        )
    } else {
        format!(
            "Garis sudah memisahkan kedua kelas, tapi jalan tol margin ({:.2}) masih bisa diperlebar (target ≥ 1.90)!",
            m.margin_width
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_svm_margin_pass(state: &SvmMarginState) -> bool {
    evaluate_svm_margin(state).passed
}

pub fn reveal_svm_margin_solution() -> SvmMarginState {
    SvmMarginState {
        angle_deg: 45.0,
        shift: 0.0,
        marked_svs: vec![
            "a2".to_string(),
            "a3".to_string(),
            "b1".to_string(),
            "b2".to_string(),
        ],
    }
}

// ----------------------------------------------------------------------------
// SANDBOX 5: BACKPROP FLOW (3-Node Computational Graph)
// ----------------------------------------------------------------------------

/// Interactive stage of the 3-node Backprop graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackpropStage {
    #[serde(rename = "idle")]
    Idle,
    #[serde(rename = "forward")]
    Forward,
    #[serde(rename = "backward")]
    Backward,
}

/// State for the `backprop-flow` sandbox (`u = x*w`, `ŷ = u + b`, `L = (ŷ - y)^2`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BackpropFlowState {
    pub x: f64,
    pub w: f64,
    pub b: f64,
    pub y_target: f64,
    pub stage: BackpropStage,
}

impl BackpropFlowState {
    pub fn from_config(cfg: Option<&ParamMap>) -> Self {
        Self {
            x: read_num(cfg, &["x"], 2.0),
            w: read_num(cfg, &["initW"], 1.0),
            b: read_num(cfg, &["b"], 1.0),
            y_target: read_num(cfg, &["yTarget", "target"], 7.0),
            stage: BackpropStage::Idle,
        }
    }
}

/// Exact 2-decimal rounded node values and chain-rule gradients (`InteractiveLabs.tsx:3706-3711`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BackpropMetrics {
    pub u: f64,
    pub y_hat: f64,
    pub err: f64,
    pub loss: f64,
    pub dl_dy_hat: f64,
    pub dl_dw: f64,
}

pub fn compute_backprop_flow(state: &BackpropFlowState) -> BackpropMetrics {
    let u = round_fixed(state.x * state.w, 2);
    let y_hat = round_fixed(u + state.b, 2);
    let err = round_fixed(y_hat - state.y_target, 2);
    let loss = round_fixed(err * err, 2);
    let dl_dy_hat = round_fixed(2.0 * err, 2);
    let dl_dw = round_fixed(dl_dy_hat * state.x, 2);
    BackpropMetrics {
        u,
        y_hat,
        err,
        loss,
        dl_dy_hat,
        dl_dw,
    }
}

/// Executes one gradient update step `w ← round2(w - 0.1 * dL/dw)` when in `Backward` stage.
/// Returns `true` if `w` was updated, `false` if disabled (stage != `Backward`).
pub fn step_backprop_update(state: &mut BackpropFlowState) -> bool {
    if state.stage != BackpropStage::Backward {
        return false;
    }
    let m = compute_backprop_flow(state);
    state.w = round_fixed(state.w - 0.1 * m.dl_dw, 2);
    true
}

pub fn evaluate_backprop_flow(state: &BackpropFlowState) -> EvalOutcome {
    let m = compute_backprop_flow(state);
    let ok = m.loss <= 0.25 && state.stage != BackpropStage::Idle;
    let feedback = if ok {
        format!(
            "Aliran backprop sukses menurunkan Loss menjadi {:.2} (ŷ = {} mendekati target {})!",
            m.loss,
            format_clean_number(m.y_hat),
            format_clean_number(state.y_target)
        )
    } else if state.stage == BackpropStage::Idle {
        "Jalankan Forward Pass lalu Backward Pass untuk menghitung gradien ∂L/∂w, kemudian perbarui bobot w!".to_string()
    } else {
        format!(
            "Loss masih {:.2} (target ≤ 0.25). Klik tombol Update Bobot untuk menurunkan error mengikuti gradien!",
            m.loss
        )
    };
    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_backprop_flow_pass(state: &BackpropFlowState) -> bool {
    evaluate_backprop_flow(state).passed
}

pub fn reveal_backprop_flow_solution(cfg: Option<&ParamMap>) -> BackpropFlowState {
    let mut state = BackpropFlowState::from_config(cfg);
    if state.x.abs() > 1e-12 {
        state.w = round_fixed((state.y_target - state.b) / state.x, 2);
    }
    state.stage = BackpropStage::Backward;
    state
}

// ----------------------------------------------------------------------------
// SANDBOX 6: ATTENTION WEB ("Senter Perpustakaan Sihir")
// ----------------------------------------------------------------------------

/// Exact 10-word Indonesian sentence from `InteractiveLabs.tsx:264-275`.
pub const DEFAULT_PREDICT_ATTN_TOKENS: [&str; 10] = [
    "Ksatria",
    "menyimpan",
    "koin",
    "di",
    "bank",
    "dekat",
    "sungai",
    "karena",
    "ia",
    "lelah",
];

/// Multi-head selector in the Attention Web sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AttentionHead {
    Subject = 1,
    Context = 2,
}

impl AttentionHead {
    pub const fn number(self) -> u8 {
        self as u8
    }
}

fn parse_string_tokens(cfg: Option<&ParamMap>) -> Option<Vec<String>> {
    let arr = cfg?.get("tokens")?.as_array()?;
    if arr.is_empty() {
        return None;
    }
    let tokens: Vec<String> = arr
        .iter()
        .filter_map(|v| v.as_str().map(ToString::to_string))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens)
    }
}

/// State for the `attention-web` sandbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttentionWebState {
    pub tokens: Vec<String>,
    pub selected_word_idx: usize,
    pub head: AttentionHead,
    pub without_scale: bool,
    pub explored_scale: bool,
}

impl AttentionWebState {
    pub fn from_config(cfg: Option<&ParamMap>) -> Self {
        let tokens = parse_string_tokens(cfg).unwrap_or_else(|| {
            DEFAULT_PREDICT_ATTN_TOKENS
                .iter()
                .map(|s| (*s).to_string())
                .collect()
        });
        let ia_pos = tokens.iter().position(|t| t == "ia");
        let default_idx = ia_pos.unwrap_or(4).min(tokens.len().saturating_sub(1));
        Self {
            tokens,
            selected_word_idx: default_idx,
            head: AttentionHead::Subject,
            without_scale: false,
            explored_scale: false,
        }
    }

    /// Toggles `÷√d_k` scaling and marks `explored_scale = true`.
    pub fn toggle_scale(&mut self) {
        self.without_scale = !self.without_scale;
        self.explored_scale = true;
    }
}

/// Computed raw semantic scores and shifted-softmax attention weights.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AttentionWebMetrics {
    pub raw_scores: Vec<f64>,
    pub weights: Vec<f64>,
    pub top_token_idx: usize,
    pub top_weight: f64,
}

pub fn compute_attention_web(state: &AttentionWebState) -> AttentionWebMetrics {
    if state.tokens.is_empty() {
        return AttentionWebMetrics {
            raw_scores: Vec::new(),
            weights: Vec::new(),
            top_token_idx: 0,
            top_weight: 0.0,
        };
    }

    let sel = state.selected_word_idx.min(state.tokens.len() - 1);
    let word = state.tokens[sel].to_lowercase();

    let raw_scores: Vec<f64> = state
        .tokens
        .iter()
        .enumerate()
        .map(|(idx, tok)| {
            let tl = tok.to_lowercase();
            if idx == sel {
                return 0.6;
            }
            match state.head {
                AttentionHead::Subject => {
                    if word == "ia" && (tl == "ksatria" || idx == 0) {
                        return 3.6;
                    }
                    if word == "ia" && tl == "lelah" {
                        return 1.8;
                    }
                    if word == "bank" && tl == "koin" {
                        return 3.2;
                    }
                    if word == "bank" && tl == "sungai" {
                        return 1.4;
                    }
                }
                AttentionHead::Context => {
                    if word == "bank" && tl == "sungai" {
                        return 3.4;
                    }
                    if word == "bank" && tl == "koin" {
                        return 2.9;
                    }
                    if word == "ia" && tl == "menyimpan" {
                        return 2.8;
                    }
                    if word == "ia" && (tl == "ksatria" || idx == 0) {
                        return 2.4;
                    }
                }
            }
            let dist = idx.abs_diff(sel) as f64;
            (1.4 - dist * 0.25).max(0.1)
        })
        .collect();

    let mult = if state.without_scale { 4.5 } else { 1.0 };
    let scaled: Vec<f64> = raw_scores.iter().map(|&s| s * mult).collect();
    let max_s = scaled.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let exps: Vec<f64> = scaled.iter().map(|&s| (s - max_s).exp()).collect();
    let sum_raw: f64 = exps.iter().sum();
    let sum = if sum_raw == 0.0 { 1.0 } else { sum_raw };
    let weights: Vec<f64> = exps.into_iter().map(|e| e / sum).collect();

    let mut top_token_idx = 0usize;
    let mut top_weight = weights.first().copied().unwrap_or(0.0);
    for (i, &w) in weights.iter().enumerate().skip(1) {
        if w > top_weight {
            top_weight = w;
            top_token_idx = i;
        }
    }

    AttentionWebMetrics {
        raw_scores,
        weights,
        top_token_idx,
        top_weight,
    }
}

pub fn evaluate_attention_web(
    state: &AttentionWebState,
    cfg: Option<&ParamMap>,
) -> EvalOutcome {
    let m = compute_attention_web(state);
    let require_scale_toggle = read_str(cfg, &["focusToggle"], "") == "scale-sqrt-dk";
    let selected_lower = state
        .tokens
        .get(state.selected_word_idx)
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    let ok = if require_scale_toggle {
        state.explored_scale && !state.without_scale
    } else {
        (selected_lower == "ia" || selected_lower == "bank" || state.explored_scale)
            && !state.without_scale
    };

    let target_word = state
        .tokens
        .get(state.selected_word_idx)
        .map(String::as_str)
        .unwrap_or("");
    let top_word = state
        .tokens
        .get(m.top_token_idx)
        .map(String::as_str)
        .unwrap_or("");

    let feedback = if ok {
        format!(
            "Senter Attention terfokus! Kata \"{target_word}\" (Kepala #{}) menyorot kuat ke \"{top_word}\" ({}%) dengan penskalaan ÷√d_k aktif.",
            state.head.number(),
            js_round(m.top_weight * 100.0) as i64
        )
    } else if state.without_scale {
        "Peringatan! Mode \"Tanpa ÷√d_k\" membuat softmax saturasi ekstrem! Aktifkan kembali penskalaan \"Dengan ÷√d_k\" agar gradien sehat.".to_string()
    } else if require_scale_toggle {
        "Coba klik tombol \"Dengan ÷√d_k\" sekali untuk melihat saturasi tanpa penskalaan, lalu aktifkan kembali ÷√d_k agar bobot kembali sehat!".to_string()
    } else {
        "Klik kata ambigu seperti \"ia\" atau \"bank\", uji saklar ÷√d_k, lalu pastikan ÷√d_k aktif!".to_string()
    };

    EvalOutcome {
        passed: ok,
        feedback,
    }
}

pub fn evaluate_attention_web_pass(
    state: &AttentionWebState,
    cfg: Option<&ParamMap>,
) -> bool {
    evaluate_attention_web(state, cfg).passed
}

pub fn reveal_attention_web_solution(cfg: Option<&ParamMap>) -> AttentionWebState {
    let mut state = AttentionWebState::from_config(cfg);
    if let Some(ia_idx) = state.tokens.iter().position(|t| t.eq_ignore_ascii_case("ia")) {
        state.selected_word_idx = ia_idx;
    }
    state.without_scale = false;
    state.explored_scale = true;
    state
}

// ----------------------------------------------------------------------------
// SANDBOX 7: CAUSAL MASK (Upper-Triangle N×N Mask Grid)
// ----------------------------------------------------------------------------

pub const DEFAULT_PREDICT_CAUSAL_TOKENS: [&str; 4] = ["Aku", "suka", "sihir", "AI"];

/// State for the `causal-mask` N×N upper-triangle mask sandbox.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalMaskState {
    pub tokens: Vec<String>,
    /// Masked `(row, col)` coordinates set to `−∞ → 0`.
    pub masked_cells: BTreeSet<(usize, usize)>,
}

impl CausalMaskState {
    pub fn from_config(cfg: Option<&ParamMap>) -> Self {
        let tokens = parse_string_tokens(cfg).unwrap_or_else(|| {
            DEFAULT_PREDICT_CAUSAL_TOKENS
                .iter()
                .map(|s| (*s).to_string())
                .collect()
        });
        Self {
            tokens,
            masked_cells: BTreeSet::new(),
        }
    }

    pub fn toggle_cell(&mut self, row: usize, col: usize) {
        if row >= self.tokens.len() || col >= self.tokens.len() {
            return;
        }
        if !self.masked_cells.remove(&(row, col)) {
            self.masked_cells.insert((row, col));
        }
    }

    pub fn is_masked(&self, row: usize, col: usize) -> bool {
        self.masked_cells.contains(&(row, col))
    }
}

/// Validation counts for the N×N causal attention mask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalMaskMetrics {
    pub size: usize,
    pub missing_upper: usize,
    pub bad_lower: usize,
    pub is_valid: bool,
}

pub fn compute_causal_mask(state: &CausalMaskState) -> CausalMaskMetrics {
    let n = state.tokens.len();
    let mut missing_upper = 0usize;
    let mut bad_lower = 0usize;
    for r in 0..n {
        for c in 0..n {
            let masked = state.masked_cells.contains(&(r, c));
            if c > r && !masked {
                missing_upper += 1;
            }
            if c <= r && masked {
                bad_lower += 1;
            }
        }
    }
    CausalMaskMetrics {
        size: n,
        missing_upper,
        bad_lower,
        is_valid: missing_upper == 0 && bad_lower == 0,
    }
}

pub fn evaluate_causal_mask(state: &CausalMaskState) -> EvalOutcome {
    let m = compute_causal_mask(state);
    let feedback = if m.is_valid {
        "Topeng Kausal sempurna! Semua token masa depan (segitiga atas) tertutup −∞ → 0, sedangkan masa lalu & kini tetap terbuka.".to_string()
    } else if m.missing_upper > 0 {
        format!(
            "Masih ada {} sel masa depan (segitiga kanan-atas) yang bocor! Klik sel-sel tersebut untuk menutupnya (−∞).",
            m.missing_upper
        )
    } else {
        format!(
            "Ada {} sel masa lalu/diagonal yang ikut tertutup! Buka kembali sel segitiga kiri-bawah agar model bisa membaca konteks sebelumnya.",
            m.bad_lower
        )
    };
    EvalOutcome {
        passed: m.is_valid,
        feedback,
    }
}

pub fn evaluate_causal_mask_pass(state: &CausalMaskState) -> bool {
    evaluate_causal_mask(state).passed
}

pub fn reveal_causal_mask_solution(cfg: Option<&ParamMap>) -> CausalMaskState {
    let mut state = CausalMaskState::from_config(cfg);
    let n = state.tokens.len();
    for r in 0..n {
        for c in (r + 1)..n {
            state.masked_cells.insert((r, c));
        }
    }
    state
}

// ----------------------------------------------------------------------------
// UNIFIED PREDICT SANDBOX STATE DISPATCHER
// ----------------------------------------------------------------------------

/// Tagged state enum unifying all 7 Predict Sandboxes for UI controllers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum SandboxState {
    MatrixMult(MatrixMultState),
    RegressionMse(RegressionMseState),
    ThresholdRocPr(ThresholdRocPrState),
    SvmMargin(SvmMarginState),
    BackpropFlow(BackpropFlowState),
    AttentionWeb(AttentionWebState),
    CausalMask(CausalMaskState),
}

impl SandboxState {
    pub fn from_activity(
        kind: SandboxKind,
        cfg: Option<&ParamMap>,
        mission_text: &str,
    ) -> Self {
        match kind {
            SandboxKind::MatrixMult => Self::MatrixMult(MatrixMultState::from_config(cfg)),
            SandboxKind::RegressionMse => Self::RegressionMse(RegressionMseState::from_config(cfg)),
            SandboxKind::ThresholdRocPr => {
                Self::ThresholdRocPr(ThresholdRocPrState::from_config(cfg, mission_text))
            }
            SandboxKind::SvmMargin => Self::SvmMargin(SvmMarginState::from_config(cfg)),
            SandboxKind::BackpropFlow => Self::BackpropFlow(BackpropFlowState::from_config(cfg)),
            SandboxKind::AttentionWeb => Self::AttentionWeb(AttentionWebState::from_config(cfg)),
            SandboxKind::CausalMask => Self::CausalMask(CausalMaskState::from_config(cfg)),
        }
    }

    pub const fn kind(&self) -> SandboxKind {
        match self {
            Self::MatrixMult(_) => SandboxKind::MatrixMult,
            Self::RegressionMse(_) => SandboxKind::RegressionMse,
            Self::ThresholdRocPr(_) => SandboxKind::ThresholdRocPr,
            Self::SvmMargin(_) => SandboxKind::SvmMargin,
            Self::BackpropFlow(_) => SandboxKind::BackpropFlow,
            Self::AttentionWeb(_) => SandboxKind::AttentionWeb,
            Self::CausalMask(_) => SandboxKind::CausalMask,
        }
    }

    pub fn evaluate(&self, cfg: Option<&ParamMap>) -> EvalOutcome {
        match self {
            Self::MatrixMult(s) => evaluate_matrix_mult(s),
            Self::RegressionMse(s) => evaluate_regression_mse(s, cfg),
            Self::ThresholdRocPr(s) => evaluate_threshold_roc_pr(s, cfg),
            Self::SvmMargin(s) => evaluate_svm_margin(s),
            Self::BackpropFlow(s) => evaluate_backprop_flow(s),
            Self::AttentionWeb(s) => evaluate_attention_web(s, cfg),
            Self::CausalMask(s) => evaluate_causal_mask(s),
        }
    }

    pub fn reveal_for(
        kind: SandboxKind,
        cfg: Option<&ParamMap>,
        mission_text: &str,
    ) -> Self {
        match kind {
            SandboxKind::MatrixMult => Self::MatrixMult(reveal_matrix_mult_solution(cfg)),
            SandboxKind::RegressionMse => Self::RegressionMse(reveal_regression_mse_solution(cfg)),
            SandboxKind::ThresholdRocPr => {
                Self::ThresholdRocPr(reveal_threshold_roc_pr_solution(cfg, mission_text))
            }
            SandboxKind::SvmMargin => Self::SvmMargin(reveal_svm_margin_solution()),
            SandboxKind::BackpropFlow => Self::BackpropFlow(reveal_backprop_flow_solution(cfg)),
            SandboxKind::AttentionWeb => Self::AttentionWeb(reveal_attention_web_solution(cfg)),
            SandboxKind::CausalMask => Self::CausalMask(reveal_causal_mask_solution(cfg)),
        }
    }
}

// ============================================================================
// PART 3: SPOT THE BUG, PIPELINE BUILDER & SCENARIO BRANCH EVALUATORS
// ============================================================================

/// Evaluates whether the player clicked the buggy code line (`lessonEngine.ts:764`).
pub const fn evaluate_spot_the_bug(clicked_idx: usize, bug_line_index: usize) -> bool {
    clicked_idx == bug_line_index
}

/// Deterministically shuffles `0..len` for a `pipelineBuilder` activity using seed
/// `pipe-{id}` and guarantees the pool never starts identical to `correct_order`
/// when `len >= 2` (`InteractiveLabs.tsx:2858-2869`).
pub fn shuffle_pipeline_indices(id: &str, len: usize, correct_order: &[usize]) -> Vec<usize> {
    let mut idxs: Vec<usize> = (0..len).collect();
    if len <= 1 {
        return idxs;
    }
    let mut rng = Mulberry32::from_seed_str(&format!("pipe-{id}"));
    for i in (1..len).rev() {
        let j = ((rng.next_f64() * ((i + 1) as f64)).floor() as usize).min(i);
        idxs.swap(i, j);
    }
    let already_solved = idxs
        .iter()
        .enumerate()
        .all(|(i, &val)| correct_order.get(i).copied() == Some(val));
    if idxs.len() >= 2 && already_solved {
        idxs.swap(0, 1);
    }
    idxs
}

fn matches_scale_or_fit(label_lower: &str) -> bool {
    label_lower.contains("scal")
        || label_lower.contains("normal")
        || label_lower.contains("standar")
        || label_lower.contains("imput")
        || label_lower.contains("fit_transform")
        || label_lower.contains("fit scaler")
        || label_lower.contains("fit(")
}

fn matches_split(label_lower: &str) -> bool {
    if label_lower.contains("split")
        || label_lower.contains("bagi data")
        || label_lower.contains("train/val")
    {
        return true;
    }
    // Equivalent to `/train.*test/i` (single-line match).
    label_lower.lines().any(|line| {
        line.find("train")
            .is_some_and(|pos| line[pos + "train".len()..].contains("test"))
    })
}

fn matches_eval(label_lower: &str) -> bool {
    label_lower.contains("evaluasi")
        || label_lower.contains("test")
        || label_lower.contains("uji final")
        || label_lower.contains("prediksi")
}

fn matches_train(label_lower: &str) -> bool {
    label_lower.contains("latih")
        || label_lower.contains("fit model")
        || label_lower.contains("train model")
}

/// Detects live Data Leakage (scaling/fit before split) or reverse eval-before-train
/// order while the user builds a pipeline (`InteractiveLabs.tsx:2888-2903`).
pub fn detect_pipeline_live_warning(blocks: &[String], selected_order: &[usize]) -> Option<String> {
    let labels: Vec<String> = selected_order
        .iter()
        .map(|&idx| blocks.get(idx).map(|s| s.to_lowercase()).unwrap_or_default())
        .collect();

    let scale_pos = labels.iter().position(|l| matches_scale_or_fit(l));
    let split_pos = labels.iter().position(|l| matches_split(l));
    if let (Some(sc), Some(sp)) = (scale_pos, split_pos) {
        if sc < sp {
            return Some(
                "⚠ Data Leakage Terdeteksi! Scaling/Fit dilakukan SEBELUM Split Train/Test — statistik data uji bocor ke latihan!"
                    .to_string(),
            );
        }
    }

    let eval_pos = labels
        .iter()
        .position(|l| matches_eval(l) && !matches_split(l));
    let train_pos = labels.iter().position(|l| matches_train(l));
    if let (Some(ev), Some(tr)) = (eval_pos, train_pos) {
        if ev < tr {
            return Some(
                "⚠ Urutan Terbalik! Evaluasi dilakukan sebelum model dilatih!".to_string(),
            );
        }
    }

    None
}

/// Evaluation result for a `pipelineBuilder` submission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineEvalResult {
    pub is_correct: bool,
    pub wrong_positions: Vec<usize>,
    pub diagnostic_message: Option<String>,
    pub live_warning: Option<String>,
}

/// Evaluates `selected_order` against `correct_order`, resolving diagnostics in exact v2.1.0
/// priority: `selectedOrder.join(",")` → `selectedOrder.join("->")` → `"pos-" + wrongPositions[0]`
/// → fallback `live_warning` (`lessonEngine.ts:771-800` + `InteractiveLabs.tsx:2964`).
pub fn evaluate_pipeline_builder(
    blocks: &[String],
    selected_order: &[usize],
    correct_order: &[usize],
    diagnostics: &BTreeMap<String, String>,
) -> PipelineEvalResult {
    let mut wrong_positions = Vec::new();
    for (i, &expected) in correct_order.iter().enumerate() {
        if selected_order.get(i).copied() != Some(expected) {
            wrong_positions.push(i);
        }
    }
    let is_correct = selected_order.len() == correct_order.len() && wrong_positions.is_empty();
    let live_warning = if is_correct {
        None
    } else {
        detect_pipeline_live_warning(blocks, selected_order)
    };

    let diagnostic_message = if is_correct {
        None
    } else {
        let order_key = selected_order
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let arrow_key = selected_order
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("->");
        let pos_key = wrong_positions.first().map(|p| format!("pos-{p}"));

        diagnostics
            .get(&order_key)
            .or_else(|| diagnostics.get(&arrow_key))
            .or_else(|| pos_key.as_deref().and_then(|k| diagnostics.get(k)))
            .cloned()
            .or_else(|| live_warning.clone())
    };

    PipelineEvalResult {
        is_correct,
        wrong_positions,
        diagnostic_message,
        live_warning,
    }
}

/// Default initial credibility in `scenarioBranch` exercises.
pub const DEFAULT_SCENARIO_CREDIBILITY: i32 = 60;
/// Default initial time remaining in `scenarioBranch` exercises.
pub const DEFAULT_SCENARIO_TIME: i32 = 10;

/// Option specification for one decision in a `scenarioBranch` turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioOptionSpec {
    pub label: String,
    #[serde(rename = "credibilityDelta")]
    pub credibility_delta: i32,
    #[serde(rename = "timeDelta")]
    pub time_delta: i32,
    pub feedback: String,
    #[serde(rename = "isOptimal", default, deserialize_with = "deserialize_opt_bool")]
    pub is_optimal: bool,
}

/// One crisis turn in a `scenarioBranch` exercise.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioTurnSpec {
    pub situation: String,
    pub options: Vec<ScenarioOptionSpec>,
}

/// Outcome of evaluating a partial or complete sequence of `scenarioBranch` choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioEvalResult {
    pub credibility: i32,
    pub time_remaining: i32,
    pub passed: bool,
    pub optimal_count: usize,
}

/// Evaluates `chosen` option indices across `turns`, clamping credibility to `[0, 100]`
/// and time to `[0, +∞)`. Passes iff all turns answered, `credibility >= 50`, and
/// `time_remaining > 0` (`lessonEngine.ts:802-839`).
pub fn evaluate_scenario_branch(
    initial_credibility: i32,
    initial_time: i32,
    turns: &[ScenarioTurnSpec],
    chosen: &[usize],
) -> ScenarioEvalResult {
    let mut credibility = initial_credibility;
    let mut time_remaining = initial_time;
    let mut optimal_count = 0usize;

    for (i, turn) in turns.iter().enumerate() {
        let Some(&opt_idx) = chosen.get(i) else {
            continue;
        };
        let Some(opt) = turn.options.get(opt_idx) else {
            continue;
        };
        credibility = (credibility + opt.credibility_delta).clamp(0, 100);
        time_remaining = (time_remaining + opt.time_delta).max(0);
        if opt.is_optimal {
            optimal_count += 1;
        }
    }

    let passed = chosen.len() >= turns.len() && credibility >= 50 && time_remaining > 0;
    ScenarioEvalResult {
        credibility,
        time_remaining,
        passed,
        optimal_count,
    }
}

/// Returns the reveal-solution optimal option index for each turn: first option with
/// `is_optimal == true`, falling back to highest `credibility_delta` (`InteractiveLabs.tsx:3264-3273`).
pub fn optimal_scenario_choices(turns: &[ScenarioTurnSpec]) -> Vec<usize> {
    turns
        .iter()
        .map(|turn| {
            if let Some(idx) = turn.options.iter().position(|o| o.is_optimal) {
                return idx;
            }
            let mut best = 0usize;
            for i in 1..turn.options.len() {
                if turn.options[i].credibility_delta > turn.options[best].credibility_delta {
                    best = i;
                }
            }
            best
        })
        .collect()
}

// ============================================================================
// EXHAUSTIVE PARITY & REVEAL-SOLUTION UNIT TESTS
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn map_from(val: serde_json::Value) -> ParamMap {
        val.as_object().cloned().unwrap_or_default()
    }

    fn approx(a: f64, b: f64, eps: f64) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn fnv1a_and_mulberry32_match_v21_js_bit_for_bit() {
        assert_eq!(fnv1a_32("diffusion-sword-noise-v2"), 3_582_114_362);

        let noise = diffusion_noise_8x8();
        assert_eq!(
            &noise[0][0..4],
            &[[122, 144, 182], [117, 8, 166], [70, 58, 71], [159, 138, 93]]
        );
        assert_eq!(
            &noise[7][4..8],
            &[[75, 75, 152], [64, 28, 119], [141, 5, 21], [249, 52, 65]]
        );
    }

    #[test]
    fn round_fixed_matches_ecmascript_to_fixed_midpoints() {
        assert_eq!(round_fixed(0.07 + 0.03 + 0.725, 2), 0.82);
        assert_eq!(round_fixed(0.45 - 0.5 * 0.65, 2), 0.13);
        assert_eq!(round_fixed(1.0 - 0.5 * 0.65, 2), 0.68);
        assert_eq!(round_fixed(-0.0, 2), 0.0);
        let noisy_neg = -0.1_f64 - 0.1 - 0.1 - 10.0;
        assert_eq!(round_fixed(noisy_neg, 2), -10.3);
        assert_eq!(round_fixed(-10.2, 2), -10.2);
    }

    #[test]
    fn normalize_lab_id_covers_all_12_labs_and_aliases() {
        assert_eq!(normalize_lab_id("neuron"), SliderLabKind::Neuron);
        assert_eq!(normalize_lab_id("ReLU-Gate"), SliderLabKind::Neuron);
        assert_eq!(normalize_lab_id("softmax"), SliderLabKind::Softmax);
        assert_eq!(normalize_lab_id("quant"), SliderLabKind::Quant);
        assert_eq!(normalize_lab_id("latensi_edge"), SliderLabKind::Latency);
        assert_eq!(normalize_lab_id("expLog"), SliderLabKind::ExpLog);
        assert_eq!(normalize_lab_id("svd"), SliderLabKind::Svd);
        assert_eq!(normalize_lab_id("rank_compress"), SliderLabKind::Svd);
        assert_eq!(normalize_lab_id("gradient"), SliderLabKind::Gradient);
        assert_eq!(normalize_lab_id("overfit"), SliderLabKind::Overfit);
        assert_eq!(normalize_lab_id("early_stop"), SliderLabKind::Overfit);
        assert_eq!(normalize_lab_id("lora"), SliderLabKind::Lora);
        assert_eq!(normalize_lab_id("qlora-vram"), SliderLabKind::Lora);
        assert_eq!(normalize_lab_id("rlGrid"), SliderLabKind::RlGrid);
        assert_eq!(normalize_lab_id("slime"), SliderLabKind::RlGrid);
        assert_eq!(normalize_lab_id("diffusion"), SliderLabKind::Diffusion);
        assert_eq!(normalize_lab_id("denoising"), SliderLabKind::Diffusion);
        assert_eq!(normalize_lab_id("llmSampling"), SliderLabKind::LlmSampling);
        assert_eq!(normalize_lab_id("temperature"), SliderLabKind::LlmSampling);
        assert_eq!(normalize_lab_id("unknown-fallback"), SliderLabKind::Neuron);
    }

    #[test]
    fn sandbox_kind_parse_covers_all_7_modes() {
        for kind in SandboxKind::ALL {
            assert_eq!(SandboxKind::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(SandboxKind::parse("matrix_mult"), Some(SandboxKind::MatrixMult));
        assert_eq!(SandboxKind::parse("bogus"), None);
    }

    // ---- ALL 12 SLIDER LABS: DEFAULT FAILS, REVEAL PASSES + EXACT PARITY ----

    #[test]
    fn slider_01_neuron_fails_default_passes_reveal() {
        let params = map_from(json!({ "targetMinRelu": 2 }));
        let target = "atur w1, w2, dan bias b hingga relu(z) ≥ 2,0";

        let def = NeuronState::from_params(Some(&params));
        let def_m = compute_neuron(&def);
        assert_eq!(def_m.z, -2.0);
        assert_eq!(def_m.relu, 0.0);
        assert!(!evaluate_neuron_pass(&def, Some(&params), target));

        let rev = reveal_neuron_solution(Some(&params), target);
        let rev_m = compute_neuron(&rev);
        assert_eq!(rev_m.z, 4.5);
        assert_eq!(rev_m.relu, 4.5);
        assert!(approx(rev_m.sigmoid, 0.989_013, 1e-5));
        assert!(evaluate_neuron_pass(&rev, Some(&params), target));
    }

    #[test]
    fn slider_02_softmax_fails_default_passes_reveal() {
        let params = map_from(json!({ "targetClass": 0, "minProb": 0.7 }));
        let target = "naikkan peluang kelas pertama di atas 70%";

        let def = SoftmaxState::from_params(Some(&params));
        let def_m = compute_softmax(&def);
        assert!(approx(def_m.sum, 1.0, 1e-12));
        assert!(approx(def_m.probabilities[0], 1.0 / 3.0, 1e-9));
        assert!(!evaluate_softmax_pass(&def, Some(&params), target));

        let rev = reveal_softmax_solution(Some(&params), target);
        let rev_m = compute_softmax(&rev);
        assert!(approx(rev_m.sum, 1.0, 1e-12));
        assert!(approx(rev_m.probabilities[0], 0.883_49, 1e-4));
        assert!(evaluate_softmax_pass(&rev, Some(&params), target));
    }

    #[test]
    fn slider_03_quant_fails_default_passes_reveal() {
        let params = map_from(json!({ "targetBits": 8 }));
        let def = QuantState::from_params(Some(&params));
        let def_m = compute_quant(&def, Some(&params));
        assert_eq!(def_m.size_kb, 400.0);
        assert!(!def_m.fits_flash);
        assert_eq!(def_m.sprite_rgb, QUANT_SPRITE_RGB);
        assert!(!evaluate_quant_pass(&def, Some(&params), ""));

        let rev = reveal_quant_solution(Some(&params), "");
        let rev_m = compute_quant(&rev, Some(&params));
        assert_eq!(rev.bits, QuantBits::B8);
        assert_eq!(rev_m.size_kb, 100.0);
        assert!(rev_m.fits_flash);
        assert!(rev_m.fits_ram);
        assert_eq!(quantize_channel(248, QuantBits::B8), 252);
        assert_eq!(quantize_channel(248, QuantBits::B4), 255);
        assert!(evaluate_quant_pass(&rev, Some(&params), ""));
    }

    #[test]
    fn slider_04_latency_fails_default_passes_reveal() {
        let params = map_from(json!({ "deadlineMs": 100 }));
        let def = LatencyState::from_params(Some(&params));
        assert_eq!(compute_latency(&def, Some(&params)).total_ms, 160.0);
        assert!(!evaluate_latency_pass(&def, Some(&params), ""));

        let rev = reveal_latency_solution(Some(&params), "");
        assert_eq!(compute_latency(&rev, Some(&params)).total_ms, 85.0);
        assert!(evaluate_latency_pass(&rev, Some(&params), ""));
    }

    #[test]
    fn slider_05_exp_log_fails_default_passes_reveal_both_modes() {
        // Mode A: default normal (no params)
        let def_norm = ExpLogState::from_params(None);
        assert!(!evaluate_exp_log_pass(&def_norm, None, "turunkan loss"));
        let rev_norm = reveal_exp_log_solution(None, "turunkan loss");
        assert!(evaluate_exp_log_pass(&rev_norm, None, "turunkan loss"));

        // Mode B: exact v2.1.0 t1c4p1 JSON params
        let params = map_from(json!({ "targetExpX": 2, "targetProb": 0.1 }));
        let target = "geser peluang p ≤ 0,1 agar hukuman −ln(p) meledak > 2";
        let def = ExpLogState::from_params(Some(&params));
        assert_eq!(def.exp_x, -1.0);
        assert_eq!(def.log_p, 0.85);
        assert!(!evaluate_exp_log_pass(&def, Some(&params), target));

        let rev = reveal_exp_log_solution(Some(&params), target);
        let rev_m = compute_exp_log(&rev);
        assert_eq!(rev.exp_x, 2.0);
        assert_eq!(rev.log_p, 0.1);
        assert!(approx(rev_m.exp_val, 2.0_f64.exp(), 1e-12));
        assert!(approx(rev_m.neg_log_p, std::f64::consts::LN_10, 1e-12));
        assert_eq!(rev_m.exp_curve.len(), 25);
        assert_eq!(rev_m.neg_log_curve.len(), 24);
        assert!(evaluate_exp_log_pass(&rev, Some(&params), target));
    }

    #[test]
    fn slider_06_svd_matches_exact_v21_sigmas_and_passes_reveal() {
        let pre = precomputed_svd();
        assert!(approx(pre.total_energy, 18.24, 1e-9));
        let expected_sigmas = [2.99594, 1.963119, 1.668679, 1.33063, 0.780206, 0.384015];
        for (t, &exp) in pre.triplets.iter().zip(expected_sigmas.iter()) {
            assert!(approx(t.sigma, exp, 1e-5), "sigma {} != {}", t.sigma, exp);
        }

        let expected_table = [(1, 49, 17, 73), (2, 70, 34, 47), (3, 86, 51, 20), (4, 95, 68, -6), (5, 99, 85, -33)];
        for (k, e_pct, stored, sav) in expected_table {
            let m = compute_svd(&SvdState { rank: k });
            assert_eq!((m.energy_pct, m.stored_nums, m.savings_pct), (e_pct, stored, sav));
        }

        let params = map_from(json!({ "minEnergyPct": 85, "maxRank": 3 }));
        let def = SvdState::from_params(Some(&params));
        assert!(!evaluate_svd_pass(&def, Some(&params), ""));

        let rev = reveal_svd_solution(Some(&params), "");
        assert_eq!(rev.rank, 3);
        assert!(evaluate_svd_pass(&rev, Some(&params), ""));
    }

    #[test]
    fn slider_07_gradient_fails_default_passes_reveal() {
        let params = map_from(json!({ "startX": 1, "targetX": 5, "maxLoss": 0.5 }));
        let def = GradientState::from_params(Some(&params));
        assert_eq!(def.history, vec![1.0]);
        assert!(!evaluate_gradient_pass(&def, Some(&params), ""));

        let rev = reveal_gradient_solution(Some(&params), "");
        assert_eq!(rev.lr, 0.3);
        assert_eq!(rev.history.len(), 9);
        assert!(compute_gradient(&rev, Some(&params)).loss < 0.001);
        assert!(evaluate_gradient_pass(&rev, Some(&params), ""));
    }

    #[test]
    fn slider_08_overfit_matches_exact_v21_curves_and_passes_reveal() {
        let def = OverfitState::from_params(None);
        let def_m = compute_overfit(&def);
        assert_eq!(def_m.train_loss, 0.07);
        assert_eq!(def_m.val_loss, 0.82);
        assert_eq!(def_m.gap, 0.75);
        assert_eq!(
            def_m.train_curve,
            [1.0, 0.78, 0.61, 0.48, 0.38, 0.3, 0.24, 0.2, 0.17, 0.14]
        );
        assert_eq!(
            def_m.val_curve,
            [1.05, 0.84, 0.69, 0.57, 0.49, 0.43, 0.56, 0.71, 0.87, 1.04]
        );
        assert!(!evaluate_overfit_pass(&def, None, ""));

        let l1 = OverfitState {
            poly_deg: 5,
            reg_type: RegType::L1,
            reg_lambda: 0.5,
            dropout_on: false,
            early_stop_on: false,
        };
        let l1_m = compute_overfit(&l1);
        assert_eq!(l1_m.weights, [0.68, 0.39, 0.13, 0.0, 0.0]);

        let rev = reveal_overfit_solution(None, "");
        let rev_m = compute_overfit(&rev);
        assert_eq!(rev_m.train_loss, 0.17);
        assert_eq!(rev_m.val_loss, 0.2);
        assert_eq!(rev_m.gap, 0.03);
        assert_eq!(rev_m.weights, [0.59, 0.42, 0.26, 0.14, 0.07]);
        assert!(evaluate_overfit_pass(&rev, None, ""));
    }

    #[test]
    fn slider_09_lora_fails_default_passes_reveal() {
        let params = map_from(json!({ "vramLimitGB": 8 }));
        let def = LoraState::from_params(Some(&params));
        let def_m = compute_lora(&def, Some(&params));
        assert_eq!(def_m.total_gb, 56.0);
        assert!(!def_m.fits);
        assert!(!evaluate_lora_pass(&def, Some(&params), ""));

        let mid = LoraState {
            mode: LoraMode::Lora,
            rank: 8,
        };
        let mid_m = compute_lora(&mid, Some(&params));
        assert_eq!(mid_m.adapter_gb, 0.71);
        assert_eq!(mid_m.total_gb, 15.91);
        assert_eq!(mid_m.trainable_pct, 0.48);

        let rev = reveal_lora_solution(Some(&params), "");
        let rev_m = compute_lora(&rev, Some(&params));
        assert_eq!(rev_m.adapter_gb, 0.97);
        assert_eq!(rev_m.total_gb, 6.27);
        assert_eq!(rev_m.trainable_pct, 0.96);
        assert!(rev_m.fits);
        assert!(evaluate_lora_pass(&rev, Some(&params), ""));
    }

    #[test]
    fn slider_10_rl_grid_matches_v21_qlearning_bit_for_bit() {
        let def = RlGridState::from_params(None);
        let def_run = compute_rl_grid(&def);
        assert_eq!((def_run.wins, def_run.lava_hits, def_run.bait_hits, def_run.win_rate_pct), (1, 11, 7, 5));
        assert_eq!(
            def_run.episode_rewards,
            vec![
                -10.2, 1.2, -10.4, 0.4, -10.7, -11.2, -2.4, -10.1, 8.1, -10.1, 0.7, -10.1, 1.4,
                -11.1, 1.2, 1.3, -10.1, -10.6, -10.1, 1.3
            ]
        );
        assert!(!evaluate_rl_grid_pass(&def, None, ""));

        let rev = reveal_rl_grid_solution(None, "");
        let rev_run = compute_rl_grid(&rev);
        assert_eq!((rev_run.wins, rev_run.lava_hits, rev_run.bait_hits, rev_run.win_rate_pct), (19, 1, 0, 95));
        assert_eq!(
            rev_run.episode_rewards,
            vec![
                9.4, 9.4, 9.2, 9.5, 9.4, 9.5, 9.5, 9.5, 9.5, 9.5, -10.5, 9.3, 9.5, 9.5, 9.0, 9.5,
                9.1, 9.4, 9.5, 9.5
            ]
        );
        assert_eq!(rev_run.best_actions[0][0], RlCellPolicy::Down);
        assert_eq!(rev_run.best_actions[3][3], RlCellPolicy::Treasure);
        assert!(evaluate_rl_grid_pass(&rev, None, ""));

        // Pure greedy (epsilon = 0.0) never discovers treasure, gets stuck on bait 20/20!
        let greedy = run_slime_q_learning(0.0, 0.9, 20);
        assert_eq!((greedy.wins, greedy.bait_hits, greedy.lava_hits), (0, 20, 0));
    }

    #[test]
    fn slider_11_diffusion_fails_default_passes_reveal() {
        let params = map_from(json!({ "maxTimestep": 5, "minGuidance": 5, "maxGuidance": 10 }));
        let def = DiffusionState::from_params(Some(&params));
        let def_m = compute_diffusion(&def);
        assert_eq!(def_m.clean_pct, 0);
        assert!(!evaluate_diffusion_pass(&def, Some(&params), ""));

        let rev = reveal_diffusion_solution(Some(&params), "");
        let rev_m = compute_diffusion(&rev);
        assert_eq!(rev_m.clean_pct, 100);
        assert_eq!(rev_m.cfg_factor, 1.0);
        assert_eq!(rev_m.rgb_grid, DIFFUSION_SWORD_8X8);
        assert!(evaluate_diffusion_pass(&rev, Some(&params), ""));
    }

    #[test]
    fn slider_12_llm_sampling_fails_default_passes_reveal_factual_and_creative() {
        // Factual mode
        let f_params = map_from(json!({ "mode": "factual" }));
        let f_def = LlmSamplingState::from_params(Some(&f_params), "");
        assert_eq!(f_def.temperature, 1.8);
        assert!(!evaluate_llm_sampling_pass(&f_def, Some(&f_params), ""));
        let f_rev = reveal_llm_sampling_solution(Some(&f_params), "");
        let f_m = compute_llm_sampling(&f_rev, Some(&f_params), "");
        assert_eq!(f_m.active_count, 1);
        assert!(approx(f_m.top_prob, 1.0, 1e-6));
        assert!(evaluate_llm_sampling_pass(&f_rev, Some(&f_params), ""));

        // Creative mode
        let c_params = map_from(json!({ "mode": "creative" }));
        let c_def = LlmSamplingState::from_params(Some(&c_params), "");
        assert_eq!(c_def.temperature, 0.1);
        assert!(!evaluate_llm_sampling_pass(&c_def, Some(&c_params), ""));
        let c_rev = reveal_llm_sampling_solution(Some(&c_params), "");
        let c_m = compute_llm_sampling(&c_rev, Some(&c_params), "");
        assert_eq!(c_m.active_count, 4);
        assert!(approx(c_m.tokens[0].prob, 0.479_943, 1e-5));
        assert!(!c_m.tokens[4].included);
        assert!(evaluate_llm_sampling_pass(&c_rev, Some(&c_params), ""));
    }

    // ---- ALL 7 PREDICT SANDBOXES: DEFAULT FAILS, REVEAL PASSES + EXACT PARITY ----

    #[test]
    fn sandbox_01_matrix_mult_fails_default_passes_reveal() {
        let cfg = map_from(json!({ "matrixA": [[2, 1], [0, 3]], "matrixB": [[1, 2], [4, 1]] }));
        let def = MatrixMultState::from_config(Some(&cfg));
        let def_m = compute_matrix_mult(&def, true);
        assert_eq!(def_m.matrix_c, vec![vec![6.0, 5.0], vec![12.0, 3.0]]);
        assert_eq!(def_m.breakdown_full, "C[1,2] = (2 × 2) + (1 × 1) = ?");
        assert!(!evaluate_matrix_mult_pass(&def));

        let rev = reveal_matrix_mult_solution(Some(&cfg));
        assert_eq!(rev.guess, "5");
        assert!(evaluate_matrix_mult_pass(&rev));

        // Comma decimal acceptance within 1e-6
        let mut comma = rev.clone();
        comma.guess = "5,0000005".to_string();
        assert!(evaluate_matrix_mult_pass(&comma));
    }

    #[test]
    fn sandbox_02_regression_mse_fails_default_passes_reveal() {
        let cfg = map_from(json!({
            "targetMaxMse": 0.5,
            "points": [[1, 3], [2, 5], [3, 7], [4, 9]]
        }));
        let def = RegressionMseState::from_config(Some(&cfg));
        assert_eq!(compute_regression_mse(&def, Some(&cfg)).mse, 3.84);
        assert!(!evaluate_regression_mse_pass(&def, Some(&cfg)));

        let rev = reveal_regression_mse_solution(Some(&cfg));
        let rev_m = compute_regression_mse(&rev, Some(&cfg));
        assert_eq!(rev_m.mse, 0.015);
        assert_eq!(rev_m.error_squares.len(), 4);
        assert!(evaluate_regression_mse_pass(&rev, Some(&cfg)));

        // Also verify default points when config is omitted
        let fallback_def = RegressionMseState::from_config(None);
        assert_eq!(compute_regression_mse(&fallback_def, None).mse, 4.265);
        assert!(!evaluate_regression_mse_pass(&fallback_def, None));
        let fallback_rev = reveal_regression_mse_solution(None);
        assert_eq!(compute_regression_mse(&fallback_rev, None).mse, 0.015);
        assert!(evaluate_regression_mse_pass(&fallback_rev, None));
    }

    #[test]
    fn sandbox_03_threshold_roc_pr_and_outlier_fail_default_pass_reveal() {
        // Tab A: Balanced classification (exact v2.1.0 t9c2bp1)
        let cfg = map_from(json!({ "targetMinRecall": 0.85, "initialThreshold": 0.5 }));
        let def = ThresholdRocPrState::from_config(Some(&cfg), "Temukan titik threshold");
        let def_m = compute_threshold_roc_pr(&def);
        assert_eq!(def_m.curve_sweep.len(), 21);
        assert_eq!(def_m.roc_curve.len(), 21);
        assert_eq!((def_m.confusion.tp, def_m.confusion.fp, def_m.confusion.fn_count, def_m.confusion.tn), (37, 13, 13, 37));
        assert!(!evaluate_threshold_roc_pr_pass(&def, Some(&cfg)));

        let rev = reveal_threshold_roc_pr_solution(Some(&cfg), "Temukan titik threshold");
        let rev_m = compute_threshold_roc_pr(&rev);
        assert_eq!((rev_m.confusion.tp, rev_m.confusion.fp, rev_m.confusion.fn_count, rev_m.confusion.tn), (45, 21, 5, 29));
        assert!(approx(rev_m.confusion.rec, 0.90, 1e-9));
        assert!(approx(rev_m.confusion.prec, 45.0 / 66.0, 1e-9));
        assert!(evaluate_threshold_roc_pr_pass(&rev, Some(&cfg)));

        // Tab A: Imbalanced 1:99 dataset exact counts
        let imb_def = ThresholdRocPrState::from_config(None, "dataset timpang 1:99");
        assert!(imb_def.imbalanced_mode);
        assert!(!evaluate_threshold_roc_pr_pass(&imb_def, None));
        let imb_rev = reveal_threshold_roc_pr_solution(None, "dataset timpang 1:99");
        assert!(evaluate_threshold_roc_pr_pass(&imb_rev, None));

        // Tab B: Regression Outlier MAE / RMSE / R²
        let reg_def = ThresholdRocPrState::from_config(None, "uji outlier mae vs rmse");
        assert_eq!(reg_def.tab, ThresholdTab::Regression);
        let reg_def_out = compute_outlier_metrics(reg_def.outlier_y);
        assert!(approx(reg_def_out.mae, 0.4, 1e-9));
        assert!(approx(reg_def_out.rmse, 0.894_427, 1e-5));
        assert!(approx(reg_def_out.r2, 0.852_941, 1e-5));
        assert!(!evaluate_threshold_roc_pr_pass(&reg_def, None));

        let reg_rev = reveal_threshold_roc_pr_solution(None, "uji outlier mae vs rmse");
        let reg_rev_out = compute_outlier_metrics(reg_rev.outlier_y);
        assert!(approx(reg_rev_out.mae, 3.2, 1e-9));
        assert!(approx(reg_rev_out.rmse, 7.155_418, 1e-5));
        assert!(approx(reg_rev_out.r2, 0.313_305, 1e-5));
        assert!(evaluate_threshold_roc_pr_pass(&reg_rev, None));
    }

    #[test]
    fn sandbox_04_svm_margin_fails_default_passes_reveal() {
        let def = SvmMarginState::default();
        let def_m = compute_svm_margin(&def);
        assert_eq!(def_m.misclassified, 1);
        assert_eq!(def_m.margin_width, 0.0);
        assert!(!evaluate_svm_margin_pass(&def));

        let rev = reveal_svm_margin_solution();
        let rev_m = compute_svm_margin(&rev);
        assert_eq!(rev_m.misclassified, 0);
        assert_eq!(rev_m.margin_width, 2.26);
        assert!(evaluate_svm_margin_pass(&rev));
    }

    #[test]
    fn sandbox_05_backprop_flow_fails_default_steps_and_passes_reveal() {
        let mut state = BackpropFlowState::from_config(None);
        assert!(!evaluate_backprop_flow_pass(&state));
        assert!(!step_backprop_update(&mut state)); // disabled while Idle

        state.stage = BackpropStage::Forward;
        let m0 = compute_backprop_flow(&state);
        assert_eq!((m0.u, m0.y_hat, m0.err, m0.loss, m0.dl_dy_hat, m0.dl_dw), (2.0, 3.0, -4.0, 16.0, -8.0, -16.0));
        assert!(!step_backprop_update(&mut state)); // disabled while Forward

        state.stage = BackpropStage::Backward;
        assert!(step_backprop_update(&mut state));
        assert_eq!(state.w, 2.6); // 1.0 - 0.1 * (-16.0) = 2.6

        let rev = reveal_backprop_flow_solution(None);
        assert_eq!(rev.w, 3.0);
        assert_eq!(compute_backprop_flow(&rev).loss, 0.0);
        assert!(evaluate_backprop_flow_pass(&rev));
    }

    #[test]
    fn sandbox_06_attention_web_matches_v21_weights_and_passes_reveal() {
        // Scale-toggle mission (t16c3p3): default init FAILS, reveal PASSES
        let scale_cfg = map_from(json!({ "focusToggle": "scale-sqrt-dk" }));
        let def = AttentionWebState::from_config(Some(&scale_cfg));
        assert_eq!(def.selected_word_idx, 8); // "ia"
        assert!(!evaluate_attention_web_pass(&def, Some(&scale_cfg)));

        let m_scaled = compute_attention_web(&def);
        assert!(approx(m_scaled.weights[0], 0.643_572, 1e-5)); // "Ksatria"
        assert!(approx(m_scaled.weights[9], 0.106_382, 1e-5)); // "lelah"

        let mut unscaled = def.clone();
        unscaled.toggle_scale();
        let m_unscaled = compute_attention_web(&unscaled);
        assert!(approx(m_unscaled.weights[0], 0.999_671, 1e-5));
        assert!(!evaluate_attention_web_pass(&unscaled, Some(&scale_cfg)));

        let mut bank_h2 = def.clone();
        bank_h2.selected_word_idx = 4; // "bank"
        bank_h2.head = AttentionHead::Context;
        let m_h2 = compute_attention_web(&bank_h2);
        assert!(approx(m_h2.weights[6], 0.466_343, 1e-5)); // "sungai"
        assert!(approx(m_h2.weights[2], 0.282_851, 1e-5)); // "koin"

        let rev = reveal_attention_web_solution(Some(&scale_cfg));
        assert!(evaluate_attention_web_pass(&rev, Some(&scale_cfg)));
    }

    #[test]
    fn sandbox_07_causal_mask_fails_default_passes_reveal() {
        let def = CausalMaskState::from_config(None);
        let def_m = compute_causal_mask(&def);
        assert_eq!((def_m.size, def_m.missing_upper, def_m.bad_lower), (4, 6, 0));
        assert!(!evaluate_causal_mask_pass(&def));

        let mut rev = reveal_causal_mask_solution(None);
        assert!(evaluate_causal_mask_pass(&rev));

        // Masking a lower-triangle/diagonal cell breaks validity
        rev.toggle_cell(2, 1);
        assert_eq!(compute_causal_mask(&rev).bad_lower, 1);
        assert!(!evaluate_causal_mask_pass(&rev));
    }

    // ---- SPOT THE BUG, PIPELINE BUILDER & SCENARIO BRANCH ----

    #[test]
    fn spot_the_bug_evaluator_exact() {
        assert!(!evaluate_spot_the_bug(0, 2));
        assert!(evaluate_spot_the_bug(2, 2));
    }

    #[test]
    fn pipeline_builder_shuffle_leakage_and_diagnostics_match_v21() {
        assert_eq!(shuffle_pipeline_indices("b5p1v2", 4, &[1, 3, 0, 2]), vec![3, 1, 0, 2]);
        assert_eq!(shuffle_pipeline_indices("test-1", 4, &[0, 1, 2, 3]), vec![1, 0, 3, 2]);

        let blocks = vec![
            "Split data menjadi Train/Test".to_string(),
            "Fit Scaler StandardScaler pada Train".to_string(),
            "Latih model Random Forest".to_string(),
            "Evaluasi skor uji final".to_string(),
        ];
        let correct = [0, 1, 2, 3];

        // Live data leakage warning (scaling before split)
        let leak_warn = detect_pipeline_live_warning(&blocks, &[1, 0, 2, 3]);
        assert!(leak_warn.as_deref().is_some_and(|w| w.contains("Data Leakage")));

        // Live reverse-order warning (eval before train)
        let rev_warn = detect_pipeline_live_warning(&blocks, &[0, 1, 3, 2]);
        assert!(rev_warn.as_deref().is_some_and(|w| w.contains("Urutan Terbalik")));

        // Default shuffled order fails with diagnostic priority
        let mut diags = BTreeMap::new();
        diags.insert("1,0,2,3".to_string(), "Kebocoran data! Split dulu.".to_string());
        diags.insert("pos-0".to_string(), "Tahap pertama salah.".to_string());

        let fail_res = evaluate_pipeline_builder(&blocks, &[1, 0, 2, 3], &correct, &diags);
        assert!(!fail_res.is_correct);
        assert_eq!(fail_res.wrong_positions, vec![0, 1]);
        assert_eq!(
            fail_res.diagnostic_message.as_deref(),
            Some("Kebocoran data! Split dulu.")
        );

        // Reveal (correct order) passes with zero warnings
        let pass_res = evaluate_pipeline_builder(&blocks, &correct, &correct, &diags);
        assert!(pass_res.is_correct);
        assert!(pass_res.wrong_positions.is_empty());
        assert!(pass_res.diagnostic_message.is_none());
        assert!(pass_res.live_warning.is_none());
    }

    #[test]
    fn scenario_branch_evaluator_and_optimal_choices_match_v21() {
        let turns = vec![
            ScenarioTurnSpec {
                situation: "Wi-Fi ruang demo putus!".to_string(),
                options: vec![
                    ScenarioOptionSpec {
                        label: "Pindah ke video cadangan + log lokal".to_string(),
                        credibility_delta: 15,
                        time_delta: -2,
                        feedback: "Mantap!".to_string(),
                        is_optimal: true,
                    },
                    ScenarioOptionSpec {
                        label: "Restart router 5 menit".to_string(),
                        credibility_delta: -25,
                        time_delta: -5,
                        feedback: "Kehabisan waktu!".to_string(),
                        is_optimal: false,
                    },
                ],
            },
            ScenarioTurnSpec {
                situation: "Juri tanya kelemahan model.".to_string(),
                options: vec![
                    ScenarioOptionSpec {
                        label: "Klaim akurasi 100%".to_string(),
                        credibility_delta: -40,
                        time_delta: -1,
                        feedback: "Tidak jujur.".to_string(),
                        is_optimal: false,
                    },
                    ScenarioOptionSpec {
                        label: "Tunjukkan error analysis jujur".to_string(),
                        credibility_delta: 20,
                        time_delta: -2,
                        feedback: "Kuat!".to_string(),
                        is_optimal: true,
                    },
                ],
            },
        ];

        // Default empty choices fail
        let empty = evaluate_scenario_branch(
            DEFAULT_SCENARIO_CREDIBILITY,
            DEFAULT_SCENARIO_TIME,
            &turns,
            &[],
        );
        assert!(!empty.passed);

        // Bad choices fail credibility < 50
        let bad = evaluate_scenario_branch(60, 10, &turns, &[1, 0]);
        assert!(!bad.passed);
        assert_eq!(bad.credibility, 0);
        assert_eq!(bad.time_remaining, 4);

        // Optimal reveal choices pass with exact values from lessonEngine.test.ts:269-272
        let opt = optimal_scenario_choices(&turns);
        assert_eq!(opt, vec![0, 1]);
        let good = evaluate_scenario_branch(60, 10, &turns, &opt);
        assert!(good.passed);
        assert_eq!(good.credibility, 95);
        assert_eq!(good.time_remaining, 6);
        assert_eq!(good.optimal_count, 2);
    }

    #[test]
    fn unified_dispatchers_cover_all_12_sliders_and_7_sandboxes() {
        for kind in SliderLabKind::ALL {
            let mut def = SliderLabState::from_activity(kind.as_str(), None, "");
            assert_eq!(def.kind(), kind);
            assert!(
                !def.evaluate_mut(None, "").passed,
                "default slider {:?} unexpectedly passed",
                kind
            );

            let rev = SliderLabState::reveal_for(kind, None, "");
            assert_eq!(rev.kind(), kind);
            assert!(
                rev.evaluate(None, "").passed,
                "reveal slider {:?} failed",
                kind
            );
        }

        for kind in SandboxKind::ALL {
            let cfg = if kind == SandboxKind::AttentionWeb {
                Some(map_from(json!({ "focusToggle": "scale-sqrt-dk" })))
            } else {
                None
            };
            let def = SandboxState::from_activity(kind, cfg.as_ref(), "");
            assert_eq!(def.kind(), kind);
            assert!(
                !def.evaluate(cfg.as_ref()).passed,
                "default sandbox {:?} unexpectedly passed",
                kind
            );

            let rev = SandboxState::reveal_for(kind, cfg.as_ref(), "");
            assert_eq!(rev.kind(), kind);
            assert!(
                rev.evaluate(cfg.as_ref()).passed,
                "reveal sandbox {:?} failed",
                kind
            );
        }
    }

    #[test]
    fn rl_grid_setters_invalidate_cached_run_and_t7c2p3_has_no_false_warning() {
        let mut rl = RlGridState::from_params(None);
        assert_eq!(rl.run_episodes(20).win_rate_pct, 5);
        assert!(rl.last_run.is_some());
        rl.set_epsilon(0.15);
        assert!(rl.last_run.is_none());
        rl.set_gamma(0.9);
        assert!(rl.last_run.is_none());
        assert_eq!(rl.run_episodes(20).win_rate_pct, 95);
        assert!(evaluate_rl_grid_pass(&rl, None, ""));

        // Exact v2.1.0 t7c2p3 blocks: Split/Transform contain "Test" but must NOT false-alarm.
        let t7_blocks = vec![
            "Split Train / Val / Test".to_string(),
            "Fit Imputer & Scaler pada Train".to_string(),
            "Transform Train, Val & Test".to_string(),
            "Latih Model pada Train".to_string(),
        ];
        assert!(detect_pipeline_live_warning(&t7_blocks, &[0, 1, 2, 3]).is_none());
        assert!(
            detect_pipeline_live_warning(&t7_blocks, &[1, 0, 2, 3])
                .as_deref()
                .is_some_and(|w| w.contains("Data Leakage"))
        );
    }
}
