# Dungeon Learning ML & DL — v3.1 (Android Native, Rust)

Game belajar Machine Learning & Deep Learning berbentuk RPG dungeon 16-bit,
ditulis ulang sebagai aplikasi **Android native dengan Rust** dengan **paritas penuh v2.1.0** (`SPEC.md` v1.4).

> **Status: v3.1.0 — Paritas Penuh v2.1.0 (`SPEC.md` v1.4)** (`versionCode = 2`, `versionName = "3.1.0"`).
> - **Toolchain:** Rust `1.100.0`, Android SDK API 36, NDK `27.3.13750724`, target `aarch64-linux-android`.
> - **Konten & Mekanik:** 6 lantai inti + **Lantai 7 DLC Opsional (*Sayap GenAI & Agen*)**, **34 topik** (28 inti + 6 DLC), **6 boss** (37 fase / 74 varian termasuk 30 tantangan interaktif), **166 chunk pelajaran**, **206 kartu ulasan Leitner**, **530 latihan lintas 9 format** (12 slider lab, 7 sandbox interaktif, `spotTheBug`, `pipelineBuilder`, `scenarioBranch`), **148 referensi gratis terverifikasi**, **Active Avatar & Relic Perks**, **3 Daily Micro-Quests**, **Gamified Daily Review**, **Weekly Streak Shield**, dan **Markdown Journal Export**.
> - **Test & Lint:** Unit test workspace lengkap (`dungeon-data`, `dungeon-core`, `dungeon-app`) & Clippy ketat (`-D warnings`) baik host maupun Android ARM64 (`--features kira-audio`).
> - **APK Release:** `app-release.apk` (`arm64-v8a`, 16 KB page-aligned untuk Android 15/16, **0 izin Android**, 100% offline).
> - **Sumber kebenaran:** [`SPEC.md`](SPEC.md) (v1.4).

## Keputusan terkunci (`SPEC.md` v1.4)

- **ID paket:** `dungeonlearning.app` (`versionCode = 2`, `versionName = "3.1.0"`)
- **Target Android:** `minSdk = 29` (Android 10), `targetSdk = 36` (Android 16), ABI `arm64-v8a`
- **Orientasi:** potret terkunci (`360–430 dp`, target sentuh minimum `48 dp`)
- **UI native:** 100% Rust (`egui` 0.37 + `wgpu` 30 Vulkan/GLES) untuk seluruh layar kecuali Dungeon 3D, mempertahankan tema pixel-art v2 + font lokal (`Press Start 2P`, `VT323`, `Plus Jakarta Sans`, `DejaVu Sans Mono`) dengan mode Font Baca persisten (`Comfortable` / `Pixel`), overlay CRT scanline satu-mesh opsional, dan Mode Performa (`Auto` / `Low` / `High`)
- **Dungeon 3D:** WebView khusus (`Dungeon3DActivity`) dengan bundel TypeScript/Three.js v2 lokal di `android/app/src/main/assets/dungeon3d/` (100% offline; peta 2D tetap mandiri; meneruskan `performanceMode` & mendukung navigasi Lantai 7 DLC)
- **AI Mentor / chatbot:** **NOL AI Mentor di v3.0 maupun v3.1** — tanpa UI mentor, tanpa kunci Gemini, tanpa backend/jaringan, tanpa `POST /api/chat`, tanpa izin `INTERNET` (100% offline)
- **Save & Audio:** penyimpanan lokal atomik 50-field (`dungeon-ml-dl:v1`, kompatibel mundur penuh dengan ekspor v1/v2/v3.0) + cadangan `.bak` + ekspor/impor save `.json` & **ekspor Jurnal Ringkasan `.md`** via Android SAF; sintesis audio chiptune prosedural murni Rust via `kira` 0.12 (AAudio, 4-kanal BGM + 11 SFX)
- **Repo:** repo baru, tidak menimpa v1 maupun v2 (tanpa GitHub Codespaces)

## Cakupan v3.1.0 (Paritas Penuh v2.1.0)

- **Lantai 7 DLC Opsional (*Sayap GenAI & Agen*)**: 6 topik opsional (Topik 29–34, 18 chunk, 24 kartu review) + Boss 7 (*Ilusionis Halusinasi Agung*, 5 fase, 10 varian), relik `relic-boss-7`, dan lencana `badge-f7`. Bersifat **ketat opsional** — tidak pernah memblokir Lantai 4 maupun Lantai 6 (Menara Master), tidak menggelembungkan estimasi inti 66–88 minggu efektif, dan dapat dibuka lebih awal lewat toggle **Pratinjau DLC** di Pengaturan.
- **530 Latihan Interaktif Lintas 9 Format**: `choice`, `fillNumber`, `order`, `match`, **`sliderChallenge`** (12 slider lab interaktif), **`predictSandbox`** (7 sandbox prediksi interaktif: Threshold ROC/PR, Regression MSE, SVM Margin, Attention Web, Causal Mask, Matrix Mult, Backprop Flow), **`spotTheBug`**, **`pipelineBuilder`**, dan **`scenarioBranch`** — aktif di pelajaran maupun **30 tantangan interaktif Boss**.
- **Active Avatar & Relic Perks**: 4 kelas avatar memiliki kemampuan aktif (Intip Rumus gratis per Boss, +50% XP Ulasan Harian, Radar Petunjuk ruangan, +1 Ramuan Memori per Boss), ditambah katalog **21 relik aktif** (14 roadmap + 7 Menara Master) yang memberi Ramuan Memori ekstra, **Lensa Eliminasi**, **Perisai Streak Mingguan**, dan bonus XP Ulasan.
- **3 Daily Micro-Quests & Gamified Daily Review**: 3 misi mikro harian (+15 XP auto-claim: 1 chunk pelajaran, 5 kartu ulasan, 1 pertarungan/boss/dojo), XP harian berbatas pada sesi Ulasan Leitner (206 kartu), serta pengisian **Ramuan Memori** tiap 10 kartu jatuh tempo (hingga 5 ramuan cadangan untuk dipakai di pertarungan Boss).
- **Weekly Streak Shield & Markdown Journal Export**: perisai streak mingguan (1×/minggu, jeda 1 hari standar atau 2 hari dengan relik pelindung) serta ekspor seluruh ringkasan chunk pribadi ke berkas **Markdown (`.md`)** lewat Android SAF atau salin langsung ke clipboard.

## Arsitektur

Workspace Rust 3 lapis + pembungkus Android Thin Java/Gradle (tanpa AndroidX/Kotlin bloat):

| Komponen | Lokasi | Peran |
| --- | --- | --- |
| `dungeon-data` | `crates/dungeon-data` | Data kurikulum & konten JSON v2.1.0 (`serde`), verbatim tanpa menulis ulang konten (5 lantai inti + Menara Master + Lantai 7 DLC, 34 topik, 6 boss, 7 quest Menara, 166 chunk pelajaran, 206 kartu Leitner, 530 latihan, 148 referensi gratis terverifikasi) |
| `dungeon-core` | `crates/dungeon-core` | Logika murni game: XP, level, buka-kunci inti & DLC, Weekly Streak Shield, lesson engine, Leitner review gamifikasi, Daily Micro-Quests, Active Avatar & Relic Perks, 12 slider lab + 7 sandbox engine (`labs_engine`), spellbook/dojo, camp tracker, ekspor Jurnal Markdown, migrasi & validator save 50-field |
| `dungeon-app` | `crates/dungeon-app` | Aplikasi Android (`cdylib` `libdungeon_app.so`): render `egui + wgpu`, seluruh layar & dialog potret (termasuk 9 format latihan & 30 tantangan interaktif Boss), penyimpanan atomik 50-field, sintesis chiptune `kira`, jembatan JNI/SAF/IME/Back |
| Android wrapper | `android/` | Thin Java/Gradle (`MainActivity.java` + `Dungeon3DActivity.java`, `classes.dex` < 40 KB, 0 dependensi eksternal, 0 izin di `AndroidManifest.xml`) |

## Ringkasan Milestone (M0–M7 + v3.1)

- **M0–M1:** Penyiapan toolchain Rust + Android SDK/NDK dan scaffold workspace 3 crate + manifest `dungeonlearning.app`.
- **M2:** Porting penuh logika inti game (`dungeon-data` + `dungeon-core`) beserta unit test paritas rumus XP/level/review/migrasi.
- **M3:** Implementasi seluruh layar & dialog UI pixel-art secara native (`egui + wgpu`) untuk layar potret Android 360–430 dp.
- **M4:** Penyimpanan lokal atomik (`dungeon_save.json` + `.bak`) dengan debounce pengetikan 400 ms serta impor/ekspor save v2 via Android SAF.
- **M5:** Mesin audio chiptune prosedural 4 kanal BGM + 11 SFX (`kira` + AAudio, tanpa file audio statis).
- **M6:** Integrasi layar Dungeon 3D offline via `Dungeon3DActivity` (WebView lokal terisolasi tanpa akses jaringan).
- **M7:** Pengemasan release Thin Gradle + `cargo-ndk`, profil release hemat ukuran (`opt-level = "s"`, `lto = "thin"`, `strip = "symbols"`), penjajaran halaman 16 KB, dan audit kepatuhan `SPEC.md`.
- **v3.1 (Sync v2.1.0 — `SPEC.md` v1.4):** Sinkronisasi paritas penuh v2.1.0 — Lantai 7 DLC Opsional (*Sayap GenAI & Agen*), 166 chunk, 206 kartu Leitner, 530 latihan lintas 9 format (12 slider lab, 7 sandbox interaktif, `spotTheBug`, `pipelineBuilder`, `scenarioBranch`), 30 tantangan interaktif Boss, Active Avatar/Relic Perks, 3 Daily Micro-Quests, Gamified Review, Weekly Streak Shield, ekspor Jurnal Markdown, persistensi 50-field, dan 100% offline tanpa AI Mentor.

## Perintah Build & Pengujian

### 1. Uji unit & Clippy di host

```bash
# Jalankan seluruh unit test workspace (host Linux/macOS)
cargo test --workspace

# Clippy ketat lintas seluruh crate & target host (0 warning)
RUSTFLAGS="-D warnings" cargo clippy --workspace --all-targets -- -D warnings

# Clippy ketat target Android ARM64 termasuk backend audio kira
RUSTFLAGS="-D warnings" cargo clippy -p dungeon-app --target aarch64-linux-android --features kira-audio -- -D warnings
```

### 2. Bangun library native ARM64 (`cargo-ndk`)

Pastikan `ANDROID_HOME` dan `ANDROID_NDK_HOME` menunjuk ke Android SDK API 36 dan NDK r27+:

```bash
ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-/opt/android-sdk/ndk/27.3.13750724}" \
  cargo ndk -t arm64-v8a -P 29 -o android/app/src/main/jniLibs \
  build --release -p dungeon-app --features kira-audio
```

Keluaran: `android/app/src/main/jniLibs/arm64-v8a/libdungeon_app.so` (16 KB ELF `LOAD` aligned, tanpa `libc++_shared.so`).

### 3. Kemas APK Release (`Gradle`)

```bash
gradle -p android assembleRelease --no-daemon
```

Keluaran: `android/app/build/outputs/apk/release/app-release.apk` (`libdungeon_app.so` uncompressed & 16 KB `zipalign`-aligned, `versionCode = 2`, `versionName = "3.1.0"`).

Untuk penandatanganan keystore rilis produksi, setel variabel lingkungan berikut sebelum menjalankan `gradle`:
`RELEASE_KEYSTORE_PATH`, `RELEASE_STORE_PASSWORD`, `RELEASE_KEY_ALIAS`, dan `RELEASE_KEY_PASSWORD` (jika tidak disetel, build lokal jatuh kembali ke debug keystore).

## Repo terkait

- v1 (asli, web): https://github.com/AlifRizki32/Dungeon-Learning-ML-DL
- v2 (web, dibersihkan & dioptimasi): https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v2
