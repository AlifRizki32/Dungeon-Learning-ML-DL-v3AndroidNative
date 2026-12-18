# Dungeon Learning ML & DL — v3 (Android Native, Rust)

Game belajar Machine Learning & Deep Learning berbentuk RPG dungeon 16-bit,
ditulis ulang sebagai aplikasi **Android native dengan Rust** (`SPEC.md` v1.3).

> **Status: v3.0 — M0–M7 selesai** (siap uji penerimaan di perangkat fisik Android).
> - **Toolchain:** Rust `1.100.0`, Android SDK API 36, NDK `27.3.13750724`, target `aarch64-linux-android`.
> - **Test & Lint:** 119/119 unit test workspace lulus; 0 warning pada Clippy ketat (`-D warnings`) baik host maupun Android ARM64 (`--features kira-audio`).
> - **APK Release:** `app-release.apk` ~8,8 MiB (`arm64-v8a`, 16 KB page-aligned untuk Android 15/16, 0 izin Android).
> - **Sumber kebenaran:** [`SPEC.md`](SPEC.md) (v1.3).

## Keputusan terkunci (`SPEC.md` v1.3)

- **ID paket:** `dungeonlearning.app`
- **Target Android:** `minSdk = 29` (Android 10), `targetSdk = 36` (Android 16), ABI `arm64-v8a`
- **Orientasi:** potret terkunci (`360–430 dp`, target sentuh minimum `48 dp`)
- **UI native:** 100% Rust (`egui` 0.37 + `wgpu` 30 Vulkan/GLES) untuk seluruh layar kecuali Dungeon 3D, mempertahankan tema pixel-art v2 + font lokal (`Press Start 2P`, `VT323`, `Plus Jakarta Sans`, `DejaVu Sans`)
- **Dungeon 3D:** WebView khusus (`Dungeon3DActivity`) dengan bundel TypeScript/Three.js v2 lokal di `android/app/src/main/assets/dungeon3d/` (100% offline; peta 2D tetap mandiri)
- **AI Mentor / chatbot:** **tidak ada di v3.0** — tanpa UI mentor, tanpa kunci Gemini, tanpa backend/jaringan, tanpa izin `INTERNET` (100% offline)
- **Save & Audio:** penyimpanan lokal atomik + cadangan `.bak` + ekspor/impor save v2 (`dungeon-ml-dl:v1`) via Android SAF; sintesis audio chiptune prosedural murni Rust via `kira` 0.12 (AAudio)
- **Repo:** repo baru, tidak menimpa v1 maupun v2

## Arsitektur

Workspace Rust 3 lapis + pembungkus Android Thin Java/Gradle (tanpa AndroidX/Kotlin bloat):

| Komponen | Lokasi | Peran |
| --- | --- | --- |
| `dungeon-data` | `crates/dungeon-data` | Data kurikulum & konten JSON v2 (`serde`), tanpa menulis ulang konten (5 lantai, 28 topik, 5 boss, 7 quest Menara, 128 chunk pelajaran) |
| `dungeon-core` | `crates/dungeon-core` | Logika murni game: XP, level, unlock, streak, lesson engine, spaced-repetition review (Leitner 0–4), spellbook/dojo, camp tracker, migrasi & validator save |
| `dungeon-app` | `crates/dungeon-app` | Aplikasi Android (`cdylib` `libdungeon_app.so`): render `egui + wgpu`, seluruh layar & dialog potret, penyimpanan atomik, sintesis chiptune `kira`, jembatan JNI/SAF/IME/Back |
| Android wrapper | `android/` | Thin Java/Gradle (`MainActivity.java` + `Dungeon3DActivity.java`, `classes.dex` < 40 KB, 0 dependensi eksternal, 0 izin di `AndroidManifest.xml`) |

## Ringkasan Milestone (M0–M7)

- **M0–M1:** Penyiapan toolchain Rust + Android SDK/NDK dan scaffold workspace 3 crate + manifest `dungeonlearning.app`.
- **M2:** Porting penuh logika inti game v2 (`dungeon-data` + `dungeon-core`) beserta unit test paritas rumus XP/level/review/migrasi.
- **M3:** Implementasi seluruh layar & dialog UI pixel-art v2 secara native (`egui + wgpu`) untuk layar potret Android 360–430 dp.
- **M4:** Penyimpanan lokal atomik (`dungeon_save.json` + `.bak`) dengan debounce pengetikan 400 ms serta impor/ekspor save v2 via Android SAF.
- **M5:** Mesin audio chiptune prosedural 4 kanal BGM + 11 SFX (`kira` + AAudio, tanpa file audio statis).
- **M6:** Integrasi layar Dungeon 3D offline via `Dungeon3DActivity` (WebView lokal terisolasi tanpa akses jaringan).
- **M7:** Pengemasan release Thin Gradle + `cargo-ndk`, profil release hemat ukuran (`opt-level = "s"`, `lto = "thin"`, `strip = "symbols"`), penjajaran halaman 16 KB, dan audit kepatuhan `SPEC.md` v1.3.

## Perintah Build & Pengujian

### 1. Uji unit & Clippy di host

```bash
# Jalankan seluruh 119 unit test workspace (host Linux/macOS)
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

Keluaran: `android/app/build/outputs/apk/release/app-release.apk` (~8,8 MiB, `libdungeon_app.so` uncompressed & 16 KB `zipalign`-aligned).

Untuk penandatanganan keystore rilis produksi, setel variabel lingkungan berikut sebelum menjalankan `gradle`:
`RELEASE_KEYSTORE_PATH`, `RELEASE_STORE_PASSWORD`, `RELEASE_KEY_ALIAS`, dan `RELEASE_KEY_PASSWORD` (jika tidak disetel, build lokal jatuh kembali ke debug keystore).

## Repo terkait

- v1 (asli, web): https://github.com/AlifRizki32/Dungeon-Learning-ML-DL
- v2 (web, dibersihkan & dioptimasi): https://github.com/AlifRizki32/Dungeon-Learning-ML-DL-v2
