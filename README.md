<div align="center">

# ⚔️ Dungeon Learning ML & DL — Android Native (Rust)

**Game RPG Dungeon 16-bit untuk belajar Machine Learning & Deep Learning dari nol hingga mahir — 100% offline, ultra-ringan, dan tanpa izin Android.**

[![Release](https://img.shields.io/badge/release-v3.2.0-38d864?style=for-the-badge)](https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v3AndroidNative/releases/tag/v3.2.0)
[![Rust](https://img.shields.io/badge/Rust-egui%200.37%20%2B%20wgpu%2030-f5b935?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Android](https://img.shields.io/badge/Android-API%2029%E2%80%9336%20(arm64)-3ac5eb?style=for-the-badge&logo=android&logoColor=white)](https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v3AndroidNative/releases/tag/v3.2.0)
[![Offline](https://img.shields.io/badge/100%25_Offline-0_Permissions-9b5de5?style=for-the-badge)](#keputusan-desain--kepatuhan-specmd-v15)

<br/>

**[⬇️ Unduh APK Terbaru (v3.2.0)](https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v3AndroidNative/releases/tag/v3.2.0)** · **[📸 Lihat Screenshot](#-tangkapan-layar-aplikasi)** · **[✨ Fitur Utama](#-fitur-utama)** · **[🛠️ Cara Build](#-panduan-build-dari-source)**

</div>

---

## ⬇️ Unduh APK Android

Tidak perlu mencari file di dalam direktori repo — langsung buka halaman **GitHub Releases** di bawah ini:

| Versi Rilis | Target Perangkat | Ukuran APK | Tautan |
| :--- | :--- | :---: | :--- |
| **`v3.2.0`** *(Terbaru)* | Android 10–16 (`arm64-v8a`) | **11.36 MiB** | [📦 Buka Halaman Unduh v3.2.0](https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v3AndroidNative/releases/tag/v3.2.0) |

<details>
<summary><b>ℹ️ Informasi File APK, Checksum SHA-256 & Cara Instal</b></summary>

- **Nama File:** `Dungeon-Learning-ML-DL-v3.2.0-arm64-v8a.apk`
- **ID Paket:** `dungeonlearning.app` (`minSdk = 29`, `targetSdk = 36`, ABI `arm64-v8a`, *16 KB page-aligned* untuk Android 15/16)
- **Metadata Internal APK:** `versionName = "3.1.0"`, `versionCode = 2`
- **Izin Android:** **0 izin** (tanpa `INTERNET`, tanpa kamera/lokasi/penyimpanan global)
- **SHA-256:** `74822a053da7b8c9939fa8a30009ce28b617e332e41dbe457904a7f3ff95fb6a`
- **Cara Instal:**
  1. Unduh file `.apk` dari halaman [Releases v3.2.0](https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v3AndroidNative/releases/tag/v3.2.0).
  2. Buka file tersebut di HP Android (aktifkan opsi **Instal aplikasi tidak dikenal** jika diminta).
  3. Mulai petualangan — seluruh materi, audio chiptune, lab interaktif, dan Portal 3D berjalan **100% offline**.

> **Catatan:** Rilis `v3.2.0` ditandatangani dengan keystore *dev/release* lokal. Jika file `.apk` belum tampil pada bagian *Assets* di halaman rilis (karena batas upload proxy pada build otomatis), maintainer dapat melampirkannya melalui menu **Edit release** di GitHub.

</details>

---

## 📸 Tangkapan Layar Aplikasi

Seluruh tangkapan layar dirender langsung dari mesin asli **`egui 0.37 + egui-wgpu 30`** pada viewport potret smartphone **360×780 dp @ 2× DPR** (serta bundel lokal WebView untuk Portal 3D).

### 1. Layar Utama, Peta Dungeon & Portal 3D Offline

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/01_title_modes.png" alt="Title Screen" width="210"/><br/><sub><b>Title & Gaya Belajar</b><br/>Pemula · Standar · Ringkas</sub></td>
    <td align="center"><img src="docs/screenshots/02_dungeon_map.png" alt="Peta Dungeon" width="210"/><br/><sub><b>Peta Dungeon (L1–L6)</b><br/>+ Portal Ungu Lantai 7 DLC</sub></td>
    <td align="center"><img src="docs/screenshots/03_dungeon_f7_dlc.png" alt="Lantai 7 DLC" width="210"/><br/><sub><b>Sayap GenAI & Agen (L7)</b><br/>6 topik ekspansi + Boss 7</sub></td>
    <td align="center"><img src="docs/screenshots/04_dungeon_3d.png" alt="Dungeon 3D WebView" width="210"/><br/><sub><b>Portal Dungeon 3D</b><br/>Three.js lokal (offline)</sub></td>
  </tr>
</table>

### 2. Motion Animation 16-bit Pixel Dungeon (Ala Duolingo)

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/05_battle_combo.png" alt="Battle Combo" width="210"/><br/><sub><b>Battle Mid-Hit & Kombo</b><br/>Lunge · HitRecoil · Trail HP</sub></td>
    <td align="center"><img src="docs/screenshots/06_boss7_magic.png" alt="Boss 7 Magic Cast" width="210"/><br/><sub><b>Boss 7 Magic Cast</b><br/>HoverFloat · Arcane Motes</sub></td>
    <td align="center"><img src="docs/screenshots/07_level_up_confetti.png" alt="Level Up Confetti" width="210"/><br/><sub><b>Selebrasi Naik Level</b><br/>Konfeti piksel & lompatan</sub></td>
    <td align="center"><img src="docs/screenshots/08_camp_living_fire.png" alt="Camp Living Fire" width="210"/><br/><sub><b>Camp Api Unggun Hidup</b><br/>Api berlapis + Pomodoro</sub></td>
  </tr>
</table>

### 3. Pedagogi Ramah Pemula, Mode Ringkas Expert & Kamus 52 Simbol

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/09_scroll_symbol_decoder.png" alt="Dekoder Simbol Scroll" width="210"/><br/><sub><b>Dekoder Simbol (Pemula)</b><br/>Cara baca, arti & analogi</sub></td>
    <td align="center"><img src="docs/screenshots/10_lesson_plain_first.png" alt="Plain-First Rumus" width="210"/><br/><sub><b>Rumus Plain-First</b><br/>Bahasa harian di atas simbol</sub></td>
    <td align="center"><img src="docs/screenshots/11_lesson_expert_fasttrack.png" alt="Mode Ringkas Expert" width="210"/><br/><sub><b>Mode Ringkas Expert</b><br/>Intisari & lompat latihan</sub></td>
    <td align="center"><img src="docs/screenshots/12_grimoire_kamus_simbol.png" alt="Kamus Simbol 52" width="210"/><br/><sub><b>Kamus Simbol (52)</b><br/>Pencarian & filter kategori</sub></td>
  </tr>
</table>

### 4. Lab Interaktif, Predict Sandboxes & Engine Latihan

<table>
  <tr>
    <td align="center"><img src="docs/screenshots/13_lab_rl_grid.png" alt="Lab RL Gridworld" width="210"/><br/><sub><b>Lab RL Slime Gridworld</b><br/>4×4 policy + sparkline</sub></td>
    <td align="center"><img src="docs/screenshots/14_sandbox_roc_pr.png" alt="Sandbox ROC PR" width="210"/><br/><sub><b>Sandbox ROC & PR-AUC</b><br/>Matriks 2×2 & ambang batas</sub></td>
    <td align="center"><img src="docs/screenshots/15_sandbox_attention_web.png" alt="Sandbox Self-Attention" width="210"/><br/><sub><b>Self-Attention Web</b><br/>Busur Bézier bobot kata</sub></td>
    <td align="center"><img src="docs/screenshots/16_engine_spot_the_bug.png" alt="Engine SpotTheBug" width="210"/><br/><sub><b>Engine SpotTheBug</b><br/>Ketuk baris kode & perbaikan</sub></td>
  </tr>
</table>

---

## ✨ Fitur Utama

### 📚 Kurikulum & Paritas Penuh v2.1.0
- **34 Topik Lengkap:** 28 topik inti (Lantai 1–5) + **6 topik ekspansi Lantai 7 DLC** (*Sayap GenAI & Agen*, opsional ketat & tidak pernah memblokir Lantai 4 atau Menara Master Lantai 6).
- **6 Boss + 30 Tantangan Interaktif:** Dari *Raja Matematika* hingga *Ilusionis Halusinasi Agung* (Boss 7), dengan **37 fase / 74 varian**.
- **166 Chunk Pelajaran · 530 Latihan (9 Format) · 206 Kartu Leitner · 21 Relik · 6 Lencana · 148 Referensi Gratis Terverifikasi**.
- **12 Slider Labs & 7 Predict Sandboxes Interaktif:** *Neuron*, *Softmax*, *Quantization INT8*, *Latency*, *Exp/Log*, *SVD Rank-k*, *Gradient Descent*, *Overfitting/Regularisasi*, *LoRA/QLoRA VRAM*, *RL Slime Gridworld 4×4*, *Diffusion*, *LLM Sampling*, *ROC/PR Threshold*, *Regression MSE*, *SVM Margin*, *Attention Web*, *Causal Mask*, *Matrix Mult*, *Backprop Flow*, plus `SpotTheBug`, `PipelineBuilder` (deteksi *Data Leakage*), dan `ScenarioBranch`.
- **Sistem RPG & Produktivitas:** *Active Avatar & Relic Perks*, **Lensa Eliminasi**, **3 Daily Micro-Quests**, **Gamified Daily Review** (XP harian + isi ulang Ramuan Memori), **Weekly Streak Shield**, dan **Ekspor Jurnal Markdown (`.md`)**.

### 🧠 Ramah Pemula & Tajam untuk Expert (v3.2)
- **3 Mode Belajar Adaptif (1-ketuk kapan saja):**
  - **`Pemula`:** Bahasa sederhana dulu (*Plain-First*), jembatan intuisi tanpa rumus, analogi harian, contoh pengerjaan bernomor, terjemahan rumus 1-per-1, serta legenda simbol otomatis terbuka.
  - **`Standar` *(Bawaan)*:** Alur seimbang v2.1 lengkap dengan chip Dekoder Simbol siap ketuk.
  - **`Ringkas` *(Expert)*:** *Expert Cheat Sheet*, *Nuansa Produksi & Edge Case*, serta jalur *Fast-Track Refresher* untuk langsung lompat ke latihan/uji cepat (progres tetap adil — wajib menyelesaikan latihan).
- **Kamus & Dekoder 52 Simbol Interaktif:** Mencakup 14 huruf Yunani, 15 simbol kalkulus/aljabar, 11 simbol probabilitas/evaluasi, dan 12 notasi DL/GenAI dengan cara baca, arti sederhana, analogi, dan contoh mini — terpasang non-spoiler di `Battle` & `Boss`, serta dapat dicari di tab **Kamus Simbol (52)** pada Grimoire.
- **Lapisan Pedagogi Additive:** Seluruh 15 file JSON v2.1.0 asli tetap utuh; pendalaman **34/34 topik** & **116 chunk** (Lantai 1–4 & L7 DLC) dimuat dari `crates/dungeon-data/assets/pedagogy/*.json` tanpa merusak kompatibilitas save lama (`v1`/`v2`/`v3.0`/`v3.1`).

### 🎮 Motion Animation 16-bit Pixel Dungeon (Hemat Baterai)
- Tombol piksel 3D empuk ala Duolingo dengan kilau *glint* saat ditekan.
- Animasi *Hero/Monster Lunge*, *HitRecoil* (kilat putih/merah), *HP damage trail* emas, segmen HP Boss pecah, dan pil `KOMBO 2x/3x!`.
- Hujan konfeti piksel, *floating popup* kontras berbingkai pil gelap, getaran modal saat salah jawab, **balik kartu 3D piksel (`240 ms`)** di Ulasan Harian, **obor dinding dungeon** di Title, **api unggun hidup** di Camp, dan indikator tab bawah yang meluncur mulus.
- **0% CPU saat diam** (`Low` / `Kurangi Gerakan`), 16 FPS retro ambien (`Auto`), dan 60 FPS penuh (`High`) + tombol **Tes Efek Animasi** di Pengaturan.

---

## 🔒 Keputusan Desain & Kepatuhan (`SPEC.md` v1.5)

| Aspek | Ketetapan |
| :--- | :--- |
| **ID Paket** | `dungeonlearning.app` |
| **Target Android** | `minSdk = 29` (Android 10), `targetSdk = 36` (Android 16), ABI `arm64-v8a` |
| **Orientasi & UI** | Potret terkunci (`360–430 dp`, target sentuh `≥ 48 dp`), 100% Rust `egui 0.37 + wgpu 30` |
| **Font Lokal** | `Press Start 2P`, `VT323`, `Plus Jakarta Sans` (OFL), `DejaVu Sans Mono` — 0 missing glyph (`□`) |
| **Dungeon 3D** | WebView terisolasi (`Dungeon3DActivity`) memuat bundel Three.js lokal 100% offline |
| **AI Mentor / Jaringan** | **NOL AI Mentor**, tanpa kunci API, tanpa backend, **0 izin Android** (tanpa `INTERNET`) |
| **Save & Audio** | Atomik 51-field (`dungeon-ml-dl:v1` + `.bak`, SAF `.json`/`.md`); audio chiptune prosedural `kira` 0.12 (AAudio, 4-kanal BGM + 11 SFX) |

---

## 🏗️ Arsitektur Workspace

| Komponen | Lokasi | Peran |
| :--- | :--- | :--- |
| **`dungeon-data`** | `crates/dungeon-data` | 15 JSON kurikulum v2.1.0 verbatim (`serde`) + lapisan pedagogi additive (`symbols.json`, `topics_pedagogy.json`, `chunks_f1_f2.json`, `chunks_f3_f4_f7.json`) |
| **`dungeon-core`** | `crates/dungeon-core` | Logika murni: XP/level, buka-kunci inti & DLC, `LearningMode`, detektor 52 simbol anti-false-positive, `labs_engine` (12+7 lab), Perk/Relik, Misi Harian, Perisai Streak, ekspor Jurnal `.md`, migrasi save 51-field |
| **`dungeon-app`** | `crates/dungeon-app` | Aplikasi Android (`libdungeon_app.so`): `egui + wgpu`, sistem `motion.rs`, `symbol_decoder.rs`, seluruh layar & dialog potret, penyimpanan atomik, sintesis chiptune `kira`, jembatan JNI/SAF/IME/Back |
| **Android Wrapper** | `android/` | Thin pure-Java/Gradle (`MainActivity.java` + `Dungeon3DActivity.java`, `classes.dex` `45.8 KB`, 0 izin) |

---

## ✅ Hasil Verifikasi Rilis `v3.2.0`

| Pemeriksaan | Hasil |
| :--- | :--- |
| `cargo test --workspace` | **284 / 284 PASS** (`7` data · `93` core · `184` app) |
| Strict `clippy -D warnings` (Host & ARM64) | **0 warning, 0 error** |
| Audit Visual Smartphone (`360×780` & `360×640`) | **0 / 75 layar statis overflow** · **10 / 10 render *mid-action* motion bersih** · **0 missing glyph (`□`)** |
| `libdungeon_app.so` (ARM64, LTO, stripped) | **10.99 MiB** (`11,523,272` B) · 4/4 ELF 16 KB · **0 `libc++_shared.so`** |
| `app-release.apk` (`zipalign -P 16`, `apksigner`) | **11.36 MiB** (`11,909,322` B) · APK Sig **v2 PASS** · **0 izin Android** |

---

## 🛠️ Panduan Build dari Source

### 1. Uji unit & Clippy di host

```bash
# Jalankan seluruh unit test workspace
cargo test --workspace

# Clippy ketat lintas seluruh crate (host)
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets -- -D warnings

# Clippy ketat target Android ARM64 termasuk audio kira
RUSTFLAGS="-D warnings" cargo ndk -t arm64-v8a -P 29 clippy -p dungeon-app --features kira-audio -- -D warnings
```

### 2. Bangun library native ARM64 (`cargo-ndk`)

```bash
ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-/opt/android-sdk/ndk/27.3.13750724}" \
  cargo ndk -t arm64-v8a -P 29 -o android/app/src/main/jniLibs \
  build --release -p dungeon-app --features kira-audio
```

### 3. Kemas APK Release (`Gradle`)

```bash
gradle -p android assembleRelease --no-daemon
```

Keluaran: `android/app/build/outputs/apk/release/app-release.apk`. Untuk penandatanganan produksi, setel env var `RELEASE_KEYSTORE_PATH`, `RELEASE_STORE_PASSWORD`, `RELEASE_KEY_ALIAS`, dan `RELEASE_KEY_PASSWORD`.

---

## 🗺️ Ringkasan Evolusi Versi

- **v3.0 (M0–M7):** Porting penuh web v2 ke Android Rust Native (`egui + wgpu`, penyimpanan atomik, audio `kira`, Dungeon 3D WebView offline, audit visual smartphone, & 0 izin Android).
- **v3.1 (Sync v2.1.0):** Paritas penuh v2.1.0 — Lantai 7 DLC (*Sayap GenAI & Agen*), 166 chunk, 530 latihan (9 format), 12 Slider Labs, 7 Predict Sandboxes, Perk/Relik, Misi Mikro Harian, HUD Ulasan, Perisai Streak, & Ekspor Jurnal Markdown.
- **v3.2 (Motion + Pedagogi):** Motion animation 16-bit Pixel Dungeon ala Duolingo + `LearningMode` (`Pemula` | `Standar` [bawaan] | `Ringkas Expert`) + Kamus & Dekoder 52 Simbol + pendalaman 34/34 topik & 116 chunk.

## 🔗 Repo Terkait

- **v1 (Web asli):** https://github.com/AlifRizki32/Dungeon-Learning-ML-DL
- **v2 (Web optimasi):** https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v2
