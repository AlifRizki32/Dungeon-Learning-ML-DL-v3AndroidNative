//! Detektor simbol deterministik & utilitas lapisan pedagogi v3.2.
//!
//! Seluruh fungsi di modul ini murni, deterministik, bebas panik (ZERO
//! `unwrap()`/`expect()` di kode produksi), dan tanpa dependensi tambahan.
//!
//! Fitur utama:
//! - [`detect_symbols_in_text`] / [`detect_symbols_in_texts`]: mendeteksi simbol
//!   matematika, huruf Yunani, probabilitas/statistik, dan notasi ML/DL dari
//!   teks rumus/materi secara presisi tinggi dengan batas kata ASCII agar
//!   bebas *false positive* pada prosa bahasa Indonesia maupun pemisah UI `" · "`.
//! - [`filter_symbols`]: pencarian kamus simbol *case-insensitive* lintas 7 field.
//! - [`merge_chunk_terms`]: menggabungkan `chunk.terms` + `extra_terms` pedagogi.
//! - [`chunk_step_note`]: mengambil catatan penjelasan langkah chunk.
//! - [`topic_pedagogy_for_id`]: memuat suplemen pedagogi topik dari `"topic-5"` / `"5"`.
//! - [`sorted_references_for_mode`]: mengurutkan referensi sesuai [`LearningMode`].

use std::collections::BTreeSet;

use dungeon_data::content::{ContentReference, ReferenceLevel};
use dungeon_data::lessons::{LessonChunk, LessonTerm};
use dungeon_data::pedagogy::{
    all_symbols, chunk_pedagogy, topic_pedagogy, SymbolCategory, SymbolEntry, TopicPedagogy,
};

use crate::state::LearningMode;

/// Aturan pencocokan presisi tinggi untuk satu pola simbol/notasi.
#[derive(Debug, Clone, Copy)]
enum MatchRule {
    /// Substring persis tanpa batas kata (khusus simbol non-ASCII tak ambigu & operator tanda baca).
    Exact(&'static str),
    /// Pencocokan *case-sensitive* dengan batas kata ASCII pada tepi alfanumerik/`_`.
    CsWord(&'static str),
    /// Pencocokan *case-insensitive* ASCII (pola wajib huruf kecil ASCII murni)
    /// dengan batas kata ASCII pada tepi alfanumerik/`_`.
    CiWord(&'static str),
    /// Seperti `CsWord`, tetapi juga menolak tanda hubung `'-'` tepat di depan
    /// (mis. `"AUC"` tidak boleh memicu pada `"PR-AUC"`).
    CsWordNoLeadingHyphen(&'static str),
}

fn is_ascii_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Mencari kecocokan paling awal `needle` di `haystack` yang menghormati batas
/// kata ASCII pada tepi alfanumerik/`_` (dan opsional menolak `'-'` di kiri).
fn find_bounded(haystack: &str, needle: &str, reject_leading_hyphen: bool) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    let bytes = haystack.as_bytes();
    let needle_bytes = needle.as_bytes();
    let check_left = needle_bytes.first().is_some_and(|&b| is_ascii_word_byte(b));
    let check_right = needle_bytes.last().is_some_and(|&b| is_ascii_word_byte(b));

    let mut search_from = 0usize;
    while search_from <= haystack.len() - needle.len() {
        let rel = haystack[search_from..].find(needle)?;
        let start = search_from + rel;
        let end = start + needle.len();

        let left_ok = if check_left && start > 0 {
            let prev = bytes[start - 1];
            !is_ascii_word_byte(prev) && (!reject_leading_hyphen || prev != b'-')
        } else {
            true
        };
        let right_ok = if check_right && end < bytes.len() {
            !is_ascii_word_byte(bytes[end])
        } else {
            true
        };

        if left_ok && right_ok {
            return Some(start);
        }

        let next_step = haystack[start..].chars().next().map_or(1, char::len_utf8);
        search_from = start + next_step;
    }
    None
}

fn eval_rule(text: &str, ascii_lower: &str, rule: MatchRule) -> Option<usize> {
    match rule {
        MatchRule::Exact(pat) => text.find(pat),
        MatchRule::CsWord(pat) => find_bounded(text, pat, false),
        MatchRule::CiWord(pat) => find_bounded(ascii_lower, pat, false),
        MatchRule::CsWordNoLeadingHyphen(pat) => find_bounded(text, pat, true),
    }
}

/// Peta aturan deteksi presisi tinggi untuk 52 entri kanonis `assets/pedagogy/symbols.json`.
///
/// Mengembalikan `Some(rules)` untuk entri yang dikenal; `None` jatuh ke fallback
/// generik aman dari `entry.symbol` & `entry.aliases`.
fn curated_rules_for_id(id: &str) -> Option<&'static [MatchRule]> {
    use MatchRule::{CiWord, CsWord, CsWordNoLeadingHyphen, Exact};

    let rules: &'static [MatchRule] = match id {
        // --- Huruf Yunani (14) ---
        "nabla" => &[Exact("∇"), CiWord("nabla")],
        "partial" => &[Exact("∂"), CiWord("turunan parsial")],
        "sigma_upper" => &[Exact("Σ"), CiWord("sigma besar")],
        "sigma_lower" => &[Exact("σ"), CiWord("sigmoid"), CiWord("simpangan baku")],
        "theta" => &[Exact("θ"), CiWord("theta")],
        "eta" => &[Exact("η"), CiWord("learning rate"), CiWord("laju belajar")],
        "lambda" => &[Exact("λ"), CiWord("eigenvalue"), CiWord("weight decay")],
        "epsilon" => &[Exact("ε"), CiWord("epsilon")],
        "gamma" => &[Exact("γ"), CiWord("faktor diskon"), CiWord("gamma")],
        "beta" => &[Exact("β"), CiWord("beta")],
        "alpha" => &[Exact("α"), CiWord("tingkat signifikansi"), CiWord("alpha")],
        "pi" => &[Exact("π"), CsWord("Policy (π)")],
        "tau" => &[Exact("τ"), CiWord("threshold")],
        "mu" => &[Exact("μ")],

        // --- Kalkulus & Aljabar (15) ---
        "vector_norm" => &[Exact("‖"), CsWord("cos(u, v)")],
        "transpose" => &[Exact("ᵀ"), CiWord("transpose")],
        // Anti-false-positive: JANGAN pernah cocokkan `" · "` (bullet UI) atau `"A · B"`.
        "dot_product" => &[
            CsWord("a·b"),
            CsWord("a · b"),
            CsWord("u · v"),
            CsWord("u·v"),
            CsWord("W·x"),
            CsWord("w·x"),
            CsWord("W_x·x_t"),
            CsWord("W_h·h_("),
            CsWord("A·v"),
            CsWord("Q·K"),
            CsWord("Q · K"),
            CsWord("B · A"),
            CsWord("A·B"),
            CsWord("B·A"),
            CsWord("U · Σ"),
            Exact("Σ · Vᵀ"),
            CiWord("dot product"),
        ],
        // Anti-false-positive: JANGAN cocokkan `@` di email / URL `/@handle` / dekorator.
        "matmul_at" => &[Exact(" @ "), CiWord("operator @"), CiWord("matmul")],
        "derivative_prime" => &[
            CsWord("f'("),
            CsWord("g'("),
            Exact(")'"),
            CsWord("dy/dx"),
            CsWord("dL/dw"),
            CsWord("xⁿ⁻¹"),
        ],
        "exponential" => &[
            CsWord("e^"),
            CsWord("exp("),
            CsWord("e²"),
            CsWord("e⁰"),
            CsWord("e¹"),
        ],
        "natural_log" => &[CsWord("ln(")],
        "log_base_2" => &[CsWord("log₂"), CsWord("log2")],
        "sqrt" => &[Exact("√")],
        "plus_minus" => &[Exact("±")],
        "approx" => &[Exact("≈")],
        "less_equal" => &[Exact("≤"), Exact("≥"), Exact("<="), Exact(">=")],
        "not_equal" => &[Exact("≠"), Exact("!=")],
        "much_less" => &[Exact("≪"), Exact("<<")],
        "neg_infinity" => &[Exact("−∞"), Exact("-∞"), Exact("∞")],

        // --- Probabilitas & Statistik (11) ---
        "y_hat" => &[Exact("ŷ"), CsWord("y_hat")],
        "cond_prob" => &[CsWord("P("), CsWord("| H0"), CiWord("bayes")],
        "null_hypothesis" => &[CsWord("H0"), CiWord("hipotesis nol")],
        "p_value" => &[CiWord("p-value"), CiWord("nilai-p"), CsWord("p < α")],
        "confusion_matrix" => &[
            CsWord("TP"),
            CsWord("FP"),
            CsWord("FN"),
            CsWord("TN"),
            CiWord("confusion matrix"),
        ],
        "r_squared" => &[
            CsWord("R²"),
            CsWord("R^2"),
            CsWord("SS_res"),
            CsWord("SS_tot"),
        ],
        "mse_mae_rmse" => &[CsWord("MSE"), CsWord("MAE"), CsWord("RMSE")],
        // Anti-false-positive: `"AUC"` tidak boleh memicu pada `"PR-AUC"`.
        "roc_auc" => &[
            CsWord("ROC-AUC"),
            CsWord("ROC"),
            CsWordNoLeadingHyphen("AUC"),
        ],
        "pr_auc" => &[CsWord("PR-AUC"), CiWord("precision-recall")],
        "f1_score" => &[CsWord("F1"), CsWord("F1-score"), CsWord("2·P·R")],
        "combination_cnk" => &[
            CsWord("C(n,k)"),
            CsWord("C(n, k)"),
            CsWord("P(X=k)"),
            CsWord("P(X = k)"),
            CiWord("binomial"),
        ],

        // --- Deep Learning & GenAI (12) ---
        "softmax" => &[CiWord("softmax"), CsWord("e^(z_k)"), CsWord("P(k)")],
        "qkv_attention" => &[
            CsWord("Attention(Q, K, V)"),
            CsWord("Q, K, V"),
            CsWord("Q·Kᵀ"),
            CsWord("Q · Kᵀ"),
            CsWord("Query (Q)"),
            CsWord("Key (K)"),
            CsWord("Value (V)"),
        ],
        "d_k_dim" => &[CsWord("d_k"), CsWord("d_model")],
        "big_o_n2" => &[
            CsWord("O(n²)"),
            CsWord("O(n^2)"),
            CsWord("n × n"),
            CiWord("kuadratik"),
        ],
        "l1_l2_reg" => &[
            CsWord("L1"),
            CsWord("L2"),
            CiWord("lasso"),
            CiWord("ridge"),
            CiWord("weight decay"),
        ],
        // Anti-false-positive: JANGAN pernah cocokkan huruf tunggal `"r"`.
        "lora_rank" => &[
            CiWord("lora"),
            CsWord("W_adapt"),
            CsWord("B · A"),
            CsWord("r·("),
            CsWord("r × ("),
            CsWord("d×r"),
            CsWord("r×k"),
            CsWord("r ="),
            CiWord("rank r"),
        ],
        // Anti-false-positive: JANGAN pernah cocokkan huruf tunggal `"T"` atau kata umum `"suhu"`.
        "temperature_t" => &[
            CsWord("÷ T"),
            CsWord("T →"),
            CsWord("T ="),
            CsWord("T ≈"),
            CsWord("T >"),
            CsWord("T <"),
            CsWord("T tinggi"),
            CsWord("T rendah"),
            CiWord("temperature"),
            CiWord("suhu sampling"),
        ],
        "top_p_sampling" => &[CiWord("top-p"), CiWord("top-k"), CiWord("nucleus")],
        "discounted_return" => &[
            CsWord("G_t"),
            CsWord("r_1"),
            CsWord("r₁"),
            Exact("γ²"),
            CiWord("return terdiskon"),
        ],
        "cfg_scale" => &[CsWord("CFG"), CiWord("guidance scale")],
        // Anti-false-positive: JANGAN pernah cocokkan huruf tunggal `"z"`.
        "logit_z" => &[
            CsWord("z_i"),
            CsWord("z_k"),
            CsWord("z_j"),
            CiWord("logit"),
            CiWord("logits"),
            Exact("σ(z)"),
            CsWord("ReLU(z)"),
            CsWord("z = w·x"),
            CsWord("e^(−z)"),
            CsWord("f(z)"),
        ],
        "hidden_state" => &[
            CsWord("h_t"),
            CsWord("c_t"),
            CsWord("h_(t−1)"),
            CsWord("RNN"),
            CsWord("LSTM"),
            CiWord("hidden state"),
        ],
        _ => return None,
    };
    Some(rules)
}

/// Fallback generik aman bila `symbols.json` kelak menambah simbol baru di luar daftar kurasi.
fn fallback_earliest_match(text: &str, entry: &SymbolEntry) -> Option<usize> {
    let mut best: Option<usize> = None;
    let mut consider = |pat: &str| {
        if pat.is_empty() || pat == "·" || pat == "@" {
            return;
        }
        // Jangan pernah cocokkan huruf tunggal ASCII secara mentah.
        let pos = if !pat.is_ascii() || pat.len() >= 2 {
            find_bounded(text, pat, false)
        } else {
            None
        };
        if let Some(p) = pos {
            best = Some(best.map_or(p, |cur| cur.min(p)));
        }
    };

    consider(&entry.symbol);
    for alias in &entry.aliases {
        consider(alias);
    }
    best
}

fn earliest_match_offset(text: &str, ascii_lower: &str, entry: &SymbolEntry) -> Option<usize> {
    if let Some(rules) = curated_rules_for_id(&entry.id) {
        let mut best: Option<usize> = None;
        for &rule in rules {
            if let Some(pos) = eval_rule(text, ascii_lower, rule) {
                best = Some(best.map_or(pos, |cur| cur.min(pos)));
            }
        }
        best
    } else {
        fallback_earliest_match(text, entry)
    }
}

/// Mendeteksi seluruh simbol matematika, huruf Yunani, statistik, dan notasi ML/DL
/// yang muncul pada `text` secara deterministik dan berpresisi tinggi.
///
/// Hasil dikembalikan tanpa duplikat dan terurut berdasarkan posisi byte
/// kemunculan paling awal di dalam `text` (tie-break: urutan kanonis `symbols.json`).
pub fn detect_symbols_in_text(text: &str) -> Vec<&'static SymbolEntry> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    // `to_ascii_lowercase` menjamin panjang byte dan offset 100% identik dengan `text`.
    let ascii_lower = text.to_ascii_lowercase();
    let mut matched: Vec<(usize, usize, &'static SymbolEntry)> = Vec::new();

    for (idx, entry) in all_symbols().iter().enumerate() {
        if let Some(pos) = earliest_match_offset(text, &ascii_lower, entry) {
            matched.push((pos, idx, entry));
        }
    }

    matched.sort_by_key(|&(pos, idx, _)| (pos, idx));
    matched.into_iter().map(|(_, _, entry)| entry).collect()
}

/// Mendeteksi simbol melintasi beberapa potongan teks (mis. daftar baris rumus
/// atau kombinasi rumus + contoh kerja), tanpa duplikat dan mempertahankan
/// urutan kemunculan paling awal.
pub fn detect_symbols_in_texts<'a>(
    texts: impl IntoIterator<Item = &'a str>,
) -> Vec<&'static SymbolEntry> {
    let mut seen: BTreeSet<&'static str> = BTreeSet::new();
    let mut out: Vec<&'static SymbolEntry> = Vec::new();

    for text in texts {
        for entry in detect_symbols_in_text(text) {
            if seen.insert(entry.id.as_str()) {
                out.push(entry);
            }
        }
    }
    out
}

/// Menyaring Kamus Simbol Universal berdasarkan kata kunci (*case-insensitive*
/// substring pada `symbol`, `aliases`, `name`, `pronunciation`, `plain_meaning`,
/// `analogy`, dan `mini_example`) serta kategori opsional.
pub fn filter_symbols(
    query: &str,
    category: Option<SymbolCategory>,
) -> Vec<&'static SymbolEntry> {
    let q = query.trim().to_lowercase();

    all_symbols()
        .iter()
        .filter(|entry| category.is_none_or(|cat| entry.category == cat))
        .filter(|entry| {
            if q.is_empty() {
                return true;
            }
            entry.symbol.to_lowercase().contains(&q)
                || entry
                    .aliases
                    .iter()
                    .any(|alias| alias.to_lowercase().contains(&q))
                || entry.name.to_lowercase().contains(&q)
                || entry.pronunciation.to_lowercase().contains(&q)
                || entry.plain_meaning.to_lowercase().contains(&q)
                || entry.analogy.to_lowercase().contains(&q)
                || entry.mini_example.to_lowercase().contains(&q)
        })
        .collect()
}

/// Menggabungkan istilah bawaan `chunk.terms` dengan `extra_terms` dari lapisan
/// pedagogi (`chunk_pedagogy(&chunk.chunk_id)`), melakukan deduplikasi
/// *case-insensitive* sambil menjaga seluruh istilah asli tetap di urutan depan.
pub fn merge_chunk_terms(chunk: &LessonChunk) -> Vec<LessonTerm> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut merged: Vec<LessonTerm> = Vec::with_capacity(chunk.terms.len());

    for term in &chunk.terms {
        let key = term.term.trim().to_lowercase();
        if !key.is_empty() && seen.insert(key) {
            merged.push(term.clone());
        }
    }

    if let Some(ped) = chunk_pedagogy(&chunk.chunk_id) {
        for extra in &ped.extra_terms {
            let key = extra.term.trim().to_lowercase();
            if !key.is_empty() && seen.insert(key) {
                merged.push(extra.clone());
            }
        }
    }

    merged
}

/// Mengambil catatan penjelasan tambahan untuk langkah `steps[step_index]` pada
/// satu chunk bila tersedia di `assets/pedagogy/chunks_*.json`.
pub fn chunk_step_note(chunk_id: &str, step_index: usize) -> Option<&'static str> {
    chunk_pedagogy(chunk_id)?
        .step_notes
        .iter()
        .find(|n| n.step_index == step_index)
        .map(|n| n.note.as_str())
}

/// Mengambil suplemen pedagogi topik dari string ID seperti `"topic-5"` atau `"5"`.
pub fn topic_pedagogy_for_id(topic_id_str: &str) -> Option<&'static TopicPedagogy> {
    let trimmed = topic_id_str.trim();
    let num_str = trimmed
        .strip_prefix("topic-")
        .or_else(|| trimmed.strip_prefix("TOPIC-"))
        .unwrap_or(trimmed);
    if num_str.is_empty() || !num_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id = num_str.parse::<u32>().ok()?;
    topic_pedagogy(id)
}

/// Mengurutkan daftar referensi belajar sesuai [`LearningMode`] secara stabil:
/// - [`LearningMode::Beginner`]: `Pemula` → tanpa label (`None`) → `Lanjutan`.
/// - [`LearningMode::Expert`]: `Lanjutan` → tanpa label (`None`) → `Pemula`.
/// - [`LearningMode::Standard`]: urutan asli dipertahankan.
pub fn sorted_references_for_mode(
    refs: &[ContentReference],
    mode: LearningMode,
) -> Vec<&ContentReference> {
    let mut out: Vec<&ContentReference> = refs.iter().collect();
    match mode {
        LearningMode::Standard => out,
        LearningMode::Beginner => {
            out.sort_by_key(|r| match r.level {
                Some(ReferenceLevel::Pemula) => 0u8,
                None => 1u8,
                Some(ReferenceLevel::Lanjutan) => 2u8,
            });
            out
        }
        LearningMode::Expert => {
            out.sort_by_key(|r| match r.level {
                Some(ReferenceLevel::Lanjutan) => 0u8,
                None => 1u8,
                Some(ReferenceLevel::Pemula) => 2u8,
            });
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lesson_engine::get_lesson_chunk_by_id;

    fn detected_ids(text: &str) -> Vec<&'static str> {
        detect_symbols_in_text(text)
            .into_iter()
            .map(|e| e.id.as_str())
            .collect()
    }

    #[test]
    fn detect_symbols_matches_real_formulas_across_floors_1_to_7_in_order() {
        // Lantai 1 (Kalkulus — Gradient Descent)
        assert_eq!(
            detected_ids("θ_baru = θ − η · ∇L"),
            vec!["theta", "eta", "nabla"]
        );

        // Lantai 3 (Transformer Self-Attention)
        assert_eq!(
            detected_ids("Attention(Q, K, V) = softmax(Q·Kᵀ ÷ √d_k) · V"),
            vec![
                "qkv_attention",
                "softmax",
                "dot_product",
                "transpose",
                "sqrt",
                "d_k_dim",
            ]
        );

        // Lantai 7 DLC (Embedding — Cosine Similarity)
        assert_eq!(
            detected_ids("cos(u, v) = (u · v) ÷ (‖u‖ · ‖v‖)"),
            vec!["vector_norm", "dot_product"]
        );

        // Lantai 1 (Aljabar Linear — SVD)
        assert_eq!(
            detected_ids("A = U · Σ · Vᵀ"),
            vec!["dot_product", "sigma_upper", "transpose"]
        );

        // Lantai 7 DLC (Reinforcement Learning — Discounted Return)
        assert_eq!(
            detected_ids("G_t = r_1 + γ·r_2 + γ²·r_3"),
            vec!["discounted_return", "gamma"]
        );

        // Lantai 7 DLC (Fine-Tuning — LoRA)
        assert_eq!(
            detected_ids("LoRA: W_adapt = W_beku + B · A"),
            vec!["lora_rank", "dot_product"]
        );

        // Lantai 2 (Evaluasi — Confusion Matrix, F1, PR-AUC, Regresi, Regularisasi)
        assert_eq!(
            detected_ids("precision = TP ÷ (TP + FP); recall = TP ÷ (TP + FN); F1 = 2·P·R ÷ (P + R)"),
            vec!["confusion_matrix", "f1_score"]
        );
        assert_eq!(
            detected_ids("PR-AUC lebih tajam untuk kelas positif langka"),
            vec!["pr_auc"]
        );
        assert_eq!(
            detected_ids("MAE = rata-rata |y − ŷ|; RMSE = √MSE; R² = 1 − (SS_res ÷ SS_tot)"),
            vec!["mse_mae_rmse", "y_hat", "sqrt", "r_squared"]
        );
        assert_eq!(
            detected_ids("L1 Lasso (λ·Σ|w|); L2 Ridge (λ·Σw²)"),
            vec!["l1_l2_reg", "lambda", "sigma_upper"]
        );

        // Lantai 7 DLC (LLM Temperature & Top-p/Top-k & Diffusion CFG)
        assert_eq!(
            detected_ids("p_i = exp(z_i ÷ T) ÷ Σ exp(z_j ÷ T)"),
            vec!["exponential", "logit_z", "temperature_t", "sigma_upper"]
        );
        assert_eq!(
            detected_ids("Top-k dan Top-p (nucleus) serta CFG scale"),
            vec!["top_p_sampling", "cfg_scale"]
        );

        // Lantai 1 (Python matmul, logaritma, peluang & p-value)
        assert_eq!(detected_ids("a @ b untuk perkalian matriks"), vec!["matmul_at"]);
        assert_eq!(
            detected_ids("p-value = P(hasil | H0 benar); jika p-value < α"),
            vec!["p_value", "cond_prob", "null_hypothesis", "alpha"]
        );
        assert_eq!(
            detected_ids("ln(e^x) = x; −ln(p); log₂(8) = 3"),
            vec!["natural_log", "exponential", "log_base_2"]
        );
    }

    #[test]
    fn detect_symbols_has_zero_false_positives_on_indonesian_prose_and_traps() {
        // Prosa UI bahasa Indonesia baku — WAJIB kosong!
        assert!(
            detect_symbols_in_text(
                "Pilih pintu lantai, pelajari chunk, baca scroll, lalu kalahkan monster tiap ruangan."
            )
            .is_empty()
        );

        // Pemisah bullet UI (`·`), huruf tunggal (`r`, `T`, `z`), substring dalam kata (`HTTP`, `F12`, `println`),
        // email/URL `@`, klitik `-mu`, sensor suhu, Raspberry Pi, akar masalah — semuanya WAJIB kosong!
        let traps = [
            "Lantai 1 · 6 topik · Pemula",
            "A · B · C",
            "Server mengembalikan kode HTTP 200 tanpa galat.",
            "Tekan tombol F12 untuk membuka konsol browser.",
            "Pintu terbuka lebar untuk materi zaman baru.",
            "Kalibrasi sensor suhu ESP32-mu pada Raspberry Pi untuk mencari akar masalah.",
            "Dokumentasi di https://www.youtube.com/@belajaridn/playlists atau admin@example.com.",
            "Fungsi println(hasil) mencetak kombinasi pesan ke terminal.",
            "Kombinasi strategi pertahanan membantu menjaga keamanan perangkat.",
            "Encoder: baca masukan · decoder: hasilkan token demi token.",
        ];
        for trap in traps {
            let hits = detected_ids(trap);
            assert!(
                hits.is_empty(),
                "false positive terdeteksi pada {trap:?}: {hits:?}"
            );
        }
    }

    #[test]
    fn detect_symbols_in_texts_deduplicates_preserving_first_seen_order() {
        let lines = [
            "θ_baru = θ − η · ∇L",
            "w ← w − η · ∂L/∂w",
            "Attention(Q, K, V) = softmax(Q·Kᵀ ÷ √d_k) · V",
        ];
        let ids: Vec<&str> = detect_symbols_in_texts(lines)
            .into_iter()
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(
            ids,
            vec![
                "theta",
                "eta",
                "nabla",
                "partial",
                "qkv_attention",
                "softmax",
                "dot_product",
                "transpose",
                "sqrt",
                "d_k_dim",
            ]
        );
    }

    #[test]
    fn every_curated_symbol_in_symbols_json_has_explicit_rules() {
        for entry in all_symbols() {
            assert!(
                curated_rules_for_id(&entry.id).is_some(),
                "simbol '{}' belum memiliki aturan kurasi di curated_rules_for_id",
                entry.id
            );
            let detected_self = detect_symbols_in_text(&entry.mini_example)
                .iter()
                .any(|e| e.id == entry.id)
                || detect_symbols_in_text(&entry.symbol)
                    .iter()
                    .any(|e| e.id == entry.id)
                || entry
                    .aliases
                    .iter()
                    .any(|a| detect_symbols_in_text(a).iter().any(|e| e.id == entry.id));
            assert!(
                detected_self,
                "simbol '{}' ({}) tidak pernah terdeteksi pada mini_example/symbol/aliases",
                entry.id,
                entry.symbol
            );
        }
    }

    #[test]
    fn filter_symbols_matches_query_and_category_case_insensitively() {
        // Tanpa query & tanpa kategori -> seluruh simbol.
        let all = filter_symbols("", None);
        assert_eq!(all.len(), all_symbols().len());

        // Filter kategori saja.
        let greek = filter_symbols("   ", Some(SymbolCategory::Greek));
        assert!(!greek.is_empty());
        assert!(greek.iter().all(|s| s.category == SymbolCategory::Greek));

        // Pencarian case-insensitive across name / pronunciation / alias / plain_meaning / analogy.
        let nabla = filter_symbols("NABLA", None);
        assert!(nabla.iter().any(|s| s.id == "nabla"));

        let by_analogy = filter_symbols("spidometer", Some(SymbolCategory::MathCalc));
        assert_eq!(by_analogy.len(), 1);
        assert_eq!(by_analogy[0].id, "derivative_prime");

        let by_alias = filter_symbols("Weight Decay", Some(SymbolCategory::MlDl));
        assert_eq!(by_alias.len(), 1);
        assert_eq!(by_alias[0].id, "l1_l2_reg");

        let by_pronunciation = filter_symbols("soft-meks", None);
        assert_eq!(by_pronunciation.len(), 1);
        assert_eq!(by_pronunciation[0].id, "softmax");

        assert!(filter_symbols("tidak-ada-simbol-xyz-999", None).is_empty());
    }

    #[test]
    fn merge_chunk_terms_preserves_original_first_and_deduplicates_case_insensitively() {
        let real_chunk = get_lesson_chunk_by_id("t1c1").expect("t1c1 harus ada");
        let merged = merge_chunk_terms(real_chunk);
        assert!(
            merged.len() > real_chunk.terms.len(),
            "t1c1 harus mendapat extra_terms dari chunks_f1_f2.json"
        );
        // Seluruh istilah asli berada di depan dalam urutan persis sama.
        for (i, orig) in real_chunk.terms.iter().enumerate() {
            assert_eq!(merged[i].term, orig.term);
        }

        // Uji deduplikasi case-insensitive terhadap extra_terms t1c1 ("pecahan senilai").
        let mut dup_chunk = real_chunk.clone();
        dup_chunk.terms.push(LessonTerm {
            term: "  PECAHAN SENILAI ".to_string(),
            plain: "definisi asli yang harus menang".to_string(),
        });
        let merged_dup = merge_chunk_terms(&dup_chunk);
        let matches: Vec<&LessonTerm> = merged_dup
            .iter()
            .filter(|t| t.term.trim().eq_ignore_ascii_case("pecahan senilai"))
            .collect();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].plain, "definisi asli yang harus menang");
    }

    #[test]
    fn chunk_step_note_and_topic_pedagogy_for_id_work_for_valid_and_invalid_inputs() {
        // t1c1 memiliki stepNotes untuk stepIndex 1 dan 2, bukan 0 atau 99.
        assert!(chunk_step_note("t1c1", 0).is_none());
        assert!(chunk_step_note("t1c1", 1).is_some_and(|n| !n.is_empty()));
        assert!(chunk_step_note("t1c1", 2).is_some_and(|n| !n.is_empty()));
        assert!(chunk_step_note("t1c1", 99).is_none());
        assert!(chunk_step_note("chunk-tidak-ada", 0).is_none());

        // topic_pedagogy_for_id mendukung "topic-5", "5", dan menolak format tak valid.
        let p5_a = topic_pedagogy_for_id("topic-5");
        let p5_b = topic_pedagogy_for_id("5");
        let p5_c = topic_pedagogy_for_id(" topic-5 ");
        assert!(p5_a.is_some());
        assert_eq!(p5_a, p5_b);
        assert_eq!(p5_a, p5_c);
        assert_eq!(p5_a.map(|p| p.topic_id), Some(5));

        assert_eq!(topic_pedagogy_for_id("topic-34").map(|p| p.topic_id), Some(34));
        assert!(topic_pedagogy_for_id("topic-0").is_none());
        assert!(topic_pedagogy_for_id("topic-35").is_none());
        assert!(topic_pedagogy_for_id("topic-").is_none());
        assert!(topic_pedagogy_for_id("boss-1").is_none());
        assert!(topic_pedagogy_for_id("").is_none());
    }

    #[test]
    fn sorted_references_for_mode_orders_stably_for_all_three_modes() {
        let refs = vec![
            ContentReference {
                label: "L1".to_string(),
                url: None,
                level: Some(ReferenceLevel::Lanjutan),
            },
            ContentReference {
                label: "N1".to_string(),
                url: None,
                level: None,
            },
            ContentReference {
                label: "P1".to_string(),
                url: None,
                level: Some(ReferenceLevel::Pemula),
            },
            ContentReference {
                label: "L2".to_string(),
                url: None,
                level: Some(ReferenceLevel::Lanjutan),
            },
            ContentReference {
                label: "N2".to_string(),
                url: None,
                level: None,
            },
            ContentReference {
                label: "P2".to_string(),
                url: None,
                level: Some(ReferenceLevel::Pemula),
            },
        ];

        let labels = |mode: LearningMode| -> Vec<&str> {
            sorted_references_for_mode(&refs, mode)
                .into_iter()
                .map(|r| r.label.as_str())
                .collect()
        };

        assert_eq!(
            labels(LearningMode::Standard),
            vec!["L1", "N1", "P1", "L2", "N2", "P2"]
        );
        assert_eq!(
            labels(LearningMode::Beginner),
            vec!["P1", "P2", "N1", "N2", "L1", "L2"]
        );
        assert_eq!(
            labels(LearningMode::Expert),
            vec!["L1", "L2", "N1", "N2", "P1", "P2"]
        );
    }
}
