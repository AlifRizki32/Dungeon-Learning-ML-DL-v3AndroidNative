//! Token tema v2 (dari `src/styles/pixel.css`, tidak diubah) + font.
//!
//! - Warna: latar abyss/dungeon/panel, border terang/gelap, teks krem/redup,
//!   aksen hijau/emas/merah/cyan/ungu (+ varian gelap).
//! - Font lokal 100% offline di `assets/fonts/` (dibundel via `build.rs` → `OUT_DIR`):
//!   - `PressStart2P-Regular.ttf` (SIL OFL 1.1) — judul & lencana piksel.
//!   - `VT323-Regular.ttf` (SIL OFL 1.1) — teks RPG retro opsional (`ReadingFont::Retro`).
//!   - `PlusJakartaSans-Regular.ttf` (SIL OFL 1.1) — font baca nyaman default (`ReadingFont::Comfortable`).
//!   - `DejaVuSansMono.ttf` (lisensi Bitstream Vera/DejaVu) — blok kode monospace &
//!     fallback 100% simbol matematika, huruf Yunani, subskrip, superskrip, panah.
//! - Satuan: egui memakai point; di Android `pixels_per_point` = faktor densitas layar,
//!   jadi 1 point ≈ 1 dp. Target sentuh minimum 48 dp = 48 point (lihat `TOUCH_MIN`).

use std::borrow::Cow;
use std::sync::atomic::{AtomicU8, Ordering};

use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, Ui,
};

use crate::ui::sprites::{self, UiIcon};

/// Target sentuh minimum (spec Bagian 4): 48 dp.
pub const TOUCH_MIN: f32 = 48.0;
/// Lebar konten maksimum layar potret (360–430 dp).
pub const CONTENT_MAX_WIDTH: f32 = 430.0;
/// Inset aman atas (status bar) dan bawah (gesture bar). winit 0.30 tidak
/// menyediakan safe area Android, jadi dipakai perkiraan konservatif;
/// dicatat sebagai keterbatasan di `ui.md`.
pub const SAFE_TOP: f32 = 28.0;
pub const SAFE_BOTTOM: f32 = 20.0;

pub mod color {
    use egui::Color32;

    /// `#0d0a1a`
    pub const ABYSS: Color32 = Color32::from_rgb(0x0d, 0x0a, 0x1a);
    /// `#16112b`
    pub const DUNGEON: Color32 = Color32::from_rgb(0x16, 0x11, 0x2b);
    /// `#1f193d`
    pub const PANEL: Color32 = Color32::from_rgb(0x1f, 0x19, 0x3d);
    /// `#2b2352`
    pub const PANEL_INNER: Color32 = Color32::from_rgb(0x2b, 0x23, 0x52);
    /// `#120d26` (bayangan dalam pixel-box)
    pub const PANEL_DARK: Color32 = Color32::from_rgb(0x12, 0x0d, 0x26);
    /// `#3a306e` (sorot dalam pixel-box)
    pub const PANEL_LIGHT: Color32 = Color32::from_rgb(0x3a, 0x30, 0x6e);
    /// `#5c4e99`
    pub const BORDER_LIGHT: Color32 = Color32::from_rgb(0x5c, 0x4e, 0x99);
    /// `#080612`
    pub const BORDER_DARK: Color32 = Color32::from_rgb(0x08, 0x06, 0x12);
    /// `#f4f1ea`
    pub const CREAM: Color32 = Color32::from_rgb(0xf4, 0xf1, 0xea);
    /// `#b3aad1`
    pub const MUTED: Color32 = Color32::from_rgb(0xb3, 0xaa, 0xd1);
    /// `#38d864`
    pub const GREEN: Color32 = Color32::from_rgb(0x38, 0xd8, 0x64);
    /// `#1d8a3d`
    pub const GREEN_DARK: Color32 = Color32::from_rgb(0x1d, 0x8a, 0x3d);
    /// `#f5b935`
    pub const GOLD: Color32 = Color32::from_rgb(0xf5, 0xb9, 0x35);
    /// `#a87312`
    pub const GOLD_DARK: Color32 = Color32::from_rgb(0xa8, 0x73, 0x12);
    /// `#e83b47`
    pub const RED: Color32 = Color32::from_rgb(0xe8, 0x3b, 0x47);
    /// `#941923`
    pub const RED_DARK: Color32 = Color32::from_rgb(0x94, 0x19, 0x23);
    /// `#3ac5eb`
    pub const CYAN: Color32 = Color32::from_rgb(0x3a, 0xc5, 0xeb);
    /// `#9b5de5`
    pub const PURPLE: Color32 = Color32::from_rgb(0x9b, 0x5d, 0xe5);
    /// `#c084fc` (`--accent-purple` v2 `pixel.css`, aksen Sayap GenAI Lantai 7 DLC)
    pub const PURPLE_LIGHT: Color32 = Color32::from_rgb(0xc0, 0x84, 0xfc);
    /// `#fb923c` (aksen oranye Lantai 5, dari DungeonMap v2)
    pub const ORANGE: Color32 = Color32::from_rgb(0xfb, 0x92, 0x3c);
    /// Varian latar pixel-box gold `#241b2f`
    pub const GOLD_BOX_BG: Color32 = Color32::from_rgb(0x24, 0x1b, 0x2f);
    /// Varian latar pixel-box red `#291324`
    pub const RED_BOX_BG: Color32 = Color32::from_rgb(0x29, 0x13, 0x24);
    /// Varian latar pixel-box green `#132924`
    pub const GREEN_BOX_BG: Color32 = Color32::from_rgb(0x13, 0x29, 0x24);
    /// Varian latar pixel-box cyan `#121e33` (Daily Micro-Quests & kartu GenAI)
    pub const CYAN_BOX_BG: Color32 = Color32::from_rgb(0x12, 0x1e, 0x33);
    /// Varian latar pixel-box purple `#21153b` (kartu ekspansi Lantai 7 DLC)
    pub const PURPLE_BOX_BG: Color32 = Color32::from_rgb(0x21, 0x15, 0x3b);
}

/// Nama keluarga font kustom (dipakai sebagai `FontFamily::Name`).
pub const FONT_PIXEL: &str = "PressStart2P";
pub const FONT_VT: &str = "VT323";
pub const FONT_READABLE: &str = "Readable";

/// Kunci entri data font di `FontDefinitions::font_data`.
pub const FONT_PLUS_JAKARTA: &str = "PlusJakartaSans";
pub const FONT_MATH_FALLBACK: &str = "DejaVuSansMono";

/// Rasio normalisasi ukuran antara metrik VT323 (`capH/UPM ≈ 0.56`) dan
/// Plus Jakarta Sans (`capH/UPM ≈ 0.745`) agar teks `vt_text(..., 20.0, ...)`
/// tetap proporsional (~15.5 dp) di layar potret 360–430 dp pada mode Comfortable.
const VT_TO_READABLE_SCALE: f32 = 0.78;
const READABLE_TO_VT_SCALE: f32 = 1.28;

/// Mode font baca utama untuk isi materi, soal kuis, dan label UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadingFont {
    /// Plus Jakarta Sans (OFL) — nyaman untuk membaca materi panjang di HP.
    #[default]
    Comfortable,
    /// VT323 (OFL) — gaya teks terminal/RPG retro seperti v2.
    Retro,
}

impl ReadingFont {
    #[inline]
    fn to_u8(self) -> u8 {
        match self {
            ReadingFont::Comfortable => 0,
            ReadingFont::Retro => 1,
        }
    }

    #[inline]
    fn from_u8(v: u8) -> Self {
        match v {
            1 => ReadingFont::Retro,
            _ => ReadingFont::Comfortable,
        }
    }
}

static ACTIVE_READING_FONT: AtomicU8 = AtomicU8::new(0);

/// Kembalikan mode `ReadingFont` yang sedang aktif.
#[inline]
pub fn current_reading_font() -> ReadingFont {
    ReadingFont::from_u8(ACTIVE_READING_FONT.load(Ordering::Relaxed))
}

/// Kembalikan `FontFamily` untuk teks baca aktif (selalu `FontFamily::Proportional`,
/// yang memetakan ke rantai Plus Jakarta Sans atau VT323 + fallback matematika).
#[inline]
pub fn reading_font_family() -> FontFamily {
    FontFamily::Proportional
}

#[inline]
fn snap_half_pt(v: f32) -> f32 {
    (v * 2.0).round() / 2.0
}

/// Susun `FontDefinitions` lengkap dengan seluruh 4 font lokal dan 5 keluarga
/// font (`PressStart2P`, `VT323`, `Readable`, `Proportional`, `Monospace`)
/// beserta rantai fallback matematika/Yunani 100% tanpa glif hilang.
pub fn build_font_definitions(mode: ReadingFont) -> FontDefinitions {
    let mut fonts = FontDefinitions::default();

    let pixel = include_bytes!(concat!(env!("OUT_DIR"), "/PressStart2P-Regular.ttf"));
    let vt = include_bytes!(concat!(env!("OUT_DIR"), "/VT323-Regular.ttf"));
    let jakarta = include_bytes!(concat!(env!("OUT_DIR"), "/PlusJakartaSans-Regular.ttf"));
    let math_mono = include_bytes!(concat!(env!("OUT_DIR"), "/DejaVuSansMono.ttf"));

    fonts.font_data.insert(
        FONT_PIXEL.to_owned(),
        FontData::from_static(pixel).into(),
    );
    fonts
        .font_data
        .insert(FONT_VT.to_owned(), FontData::from_static(vt).into());
    fonts.font_data.insert(
        FONT_PLUS_JAKARTA.to_owned(),
        FontData::from_static(jakarta).into(),
    );
    fonts.font_data.insert(
        FONT_MATH_FALLBACK.to_owned(),
        FontData::from_static(math_mono).into(),
    );

    let pixel_chain = vec![
        FONT_PIXEL.to_owned(),
        FONT_PLUS_JAKARTA.to_owned(),
        FONT_MATH_FALLBACK.to_owned(),
    ];
    let vt_chain = vec![
        FONT_VT.to_owned(),
        FONT_PLUS_JAKARTA.to_owned(),
        FONT_MATH_FALLBACK.to_owned(),
    ];
    let readable_chain = vec![
        FONT_PLUS_JAKARTA.to_owned(),
        FONT_MATH_FALLBACK.to_owned(),
    ];
    let proportional_chain = match mode {
        ReadingFont::Comfortable => readable_chain.clone(),
        ReadingFont::Retro => vt_chain.clone(),
    };
    let monospace_chain = vec![
        FONT_MATH_FALLBACK.to_owned(),
        FONT_PLUS_JAKARTA.to_owned(),
        FONT_VT.to_owned(),
    ];

    // Daftarkan secara eksplisit seluruh FontFamily::Name agar epaint tidak
    // pernah panic akibat keluarga font tak terdaftar.
    fonts
        .families
        .insert(FontFamily::Name(FONT_PIXEL.into()), pixel_chain);
    fonts
        .families
        .insert(FontFamily::Name(FONT_VT.into()), vt_chain);
    fonts
        .families
        .insert(FontFamily::Name(FONT_READABLE.into()), readable_chain);
    fonts
        .families
        .insert(FontFamily::Proportional, proportional_chain);
    fonts
        .families
        .insert(FontFamily::Monospace, monospace_chain);

    fonts
}

fn apply_text_styles(style: &mut egui::Style, mode: ReadingFont) {
    style.text_styles.insert(
        egui::TextStyle::Heading,
        FontId::new(20.0, FontFamily::Name(FONT_PIXEL.into())),
    );
    match mode {
        ReadingFont::Comfortable => {
            style.text_styles.insert(
                egui::TextStyle::Body,
                FontId::new(16.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                egui::TextStyle::Button,
                FontId::new(15.5, FontFamily::Proportional),
            );
            style.text_styles.insert(
                egui::TextStyle::Small,
                FontId::new(13.5, FontFamily::Proportional),
            );
        }
        ReadingFont::Retro => {
            style.text_styles.insert(
                egui::TextStyle::Body,
                FontId::new(22.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                egui::TextStyle::Button,
                FontId::new(20.0, FontFamily::Proportional),
            );
            style.text_styles.insert(
                egui::TextStyle::Small,
                FontId::new(18.0, FontFamily::Proportional),
            );
        }
    }
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        FontId::new(14.0, FontFamily::Monospace),
    );
}

/// Pasang font + gaya dasar egui sesuai tema v2 dengan mode baca default
/// (`ReadingFont::Comfortable`). Dipanggil sekali saat engine dibuat
/// (sebelum frame pertama).
pub fn install_theme(ctx: &Context) {
    install_theme_with_font(ctx, ReadingFont::default());
}

/// Pasang font + gaya dasar egui sesuai tema v2 dengan pilihan `ReadingFont`.
pub fn install_theme_with_font(ctx: &Context, mode: ReadingFont) {
    ACTIVE_READING_FONT.store(mode.to_u8(), Ordering::Relaxed);
    ctx.set_fonts(build_font_definitions(mode));

    let mut style = (*ctx.global_style()).clone();
    style.visuals = egui::Visuals {
        dark_mode: true,
        override_text_color: Some(color::CREAM),
        window_fill: color::ABYSS,
        panel_fill: color::PANEL,
        faint_bg_color: color::PANEL_INNER,
        extreme_bg_color: color::ABYSS,
        code_bg_color: color::PANEL_DARK,
        warn_fg_color: color::GOLD,
        error_fg_color: color::RED,
        window_stroke: Stroke::new(3.0, color::BORDER_LIGHT),
        window_corner_radius: egui::CornerRadius::ZERO,
        window_shadow: egui::Shadow::NONE,
        popup_shadow: egui::Shadow::NONE,
        widgets: egui::style::Widgets {
            noninteractive: egui::style::WidgetVisuals {
                bg_fill: color::PANEL_INNER,
                weak_bg_fill: color::PANEL_INNER,
                bg_stroke: Stroke::new(2.0, color::BORDER_LIGHT),
                corner_radius: egui::CornerRadius::ZERO,
                fg_stroke: Stroke::new(1.0, color::CREAM),
                expansion: 0.0,
            },
            inactive: egui::style::WidgetVisuals {
                bg_fill: color::PANEL_INNER,
                weak_bg_fill: color::PANEL_INNER,
                bg_stroke: Stroke::new(2.0, color::BORDER_LIGHT),
                corner_radius: egui::CornerRadius::ZERO,
                fg_stroke: Stroke::new(1.0, color::CREAM),
                expansion: 0.0,
            },
            hovered: egui::style::WidgetVisuals {
                bg_fill: color::PANEL_LIGHT,
                weak_bg_fill: color::PANEL_LIGHT,
                bg_stroke: Stroke::new(2.0, color::GOLD),
                corner_radius: egui::CornerRadius::ZERO,
                fg_stroke: Stroke::new(1.0, color::CREAM),
                expansion: 0.0,
            },
            active: egui::style::WidgetVisuals {
                bg_fill: color::PANEL_DARK,
                weak_bg_fill: color::PANEL_DARK,
                bg_stroke: Stroke::new(2.0, color::GOLD),
                corner_radius: egui::CornerRadius::ZERO,
                fg_stroke: Stroke::new(1.0, color::CREAM),
                expansion: 0.0,
            },
            open: egui::style::WidgetVisuals {
                bg_fill: color::PANEL_LIGHT,
                weak_bg_fill: color::PANEL_LIGHT,
                bg_stroke: Stroke::new(2.0, color::GOLD),
                corner_radius: egui::CornerRadius::ZERO,
                fg_stroke: Stroke::new(1.0, color::CREAM),
                expansion: 0.0,
            },
        },
        selection: egui::style::Selection {
            bg_fill: color::GREEN,
            stroke: Stroke::new(1.0, color::ABYSS),
        },
        hyperlink_color: color::CYAN,
        ..Default::default()
    };
    apply_text_styles(&mut style, mode);
    style.spacing.button_padding = egui::vec2(12.0, 8.0);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    ctx.set_style_of(egui::Theme::Dark, style);
    ctx.set_theme(egui::Theme::Dark);
}

/// Ganti font baca aktif (`Comfortable` = Plus Jakarta Sans vs `Retro` = VT323)
/// secara langsung saat runtime (mis. dari layar Pengaturan).
pub fn apply_reading_font(ctx: &Context, mode: ReadingFont) {
    ACTIVE_READING_FONT.store(mode.to_u8(), Ordering::Relaxed);
    ctx.set_fonts(build_font_definitions(mode));
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        apply_text_styles(style, mode);
    });
}

/// Kode poin Unicode yang belum tercakup di keempat font lokal terbundel
/// (`PressStart2P`, `VT323`, `PlusJakartaSans`, `DejaVuSansMono`), seluruhnya
/// muncul pada aset Floor 7 DLC (`dlc.content.json`, `lessons/dlc.lessons.json`).
#[inline]
fn needs_display_sanitization(ch: char) -> bool {
    matches!(
        ch,
        '\u{226A}' | '\u{1F525}' | '\u{1F9D9}' | '\u{200D}' | '\u{FE0F}'
    )
}

/// Bersihkan 5 kode poin tak-tergambar (`≪`, `🔥`, `🧙`, ZWJ `U+200D`, VS-16
/// `U+FE0F`) dari teks tampilan sebelum diserahkan ke `egui`/`epaint`, sehingga
/// seluruh konten JSON (termasuk rumus & grafik BPE Lantai 7 DLC) 100% bebas
/// kotak tahu `□` tanpa menambah beban ukuran font APK.
///
/// Jalur cepat mengembalikan `Cow::Borrowed(text)` tanpa alokasi apa pun bila
/// tidak ada satu pun dari 5 kode poin tersebut di dalam `text`.
pub fn sanitize_display_text(text: &str) -> Cow<'_, str> {
    if !text.chars().any(needs_display_sanitization) {
        return Cow::Borrowed(text);
    }

    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        if let Some(after) = rest
            .strip_prefix("🔥🧙\u{200d}♂\u{fe0f}")
            .or_else(|| rest.strip_prefix("🔥🧙\u{200d}♂"))
        {
            out.push_str("[Emoji Api+Penyihir]");
            rest = after;
            continue;
        }

        let mut chars = rest.chars();
        if let Some(ch) = chars.next() {
            match ch {
                '\u{226A}' => out.push_str("<<"),
                '\u{1F525}' => out.push_str("[Api]"),
                '\u{1F9D9}' => out.push_str("[Penyihir]"),
                '\u{200D}' | '\u{FE0F}' => {}
                other => out.push(other),
            }
            rest = chars.as_str();
        }
    }
    Cow::Owned(out)
}

/// Tinggi baris standar untuk font piksel `PressStart2P` agar judul yang
/// terbungkus 2–4 baris memiliki celah vertikal lega dan tidak saling menyentuh.
#[inline]
pub fn pixel_line_height(size: f32) -> f32 {
    (size * 1.45).round()
}

/// Teks judul piksel (`PressStart2P` + fallback PlusJakartaSans & DejaVuSansMono).
///
/// Menambahkan `line_height` lega (`(size * 1.45).round()`) untuk judul yang
/// berpotensi membungkus ke 2–4 baris, sambil membiarkan lencana/kata pendek
/// satu baris (`<= 8` karakter tanpa baris baru) tetap ringkas.
pub fn pixel_text(text: &str, size: f32, color: Color32) -> RichText {
    let clean = sanitize_display_text(text);
    let needs_multiline_leading = clean.contains('\n') || clean.chars().count() > 8;
    let rt = RichText::new(clean)
        .font(FontId::new(size, FontFamily::Name(FONT_PIXEL.into())))
        .color(color);
    if needs_multiline_leading {
        rt.line_height(Some(pixel_line_height(size)))
    } else {
        rt
    }
}

/// Teks isi utama (mengikuti `ReadingFont` aktif agar seluruh layar otomatis
/// mendukung toggle Comfortable/Retro; ukuran `size` memakai skala VT323 v2
/// 18–26 pt dan otomatis dinormalisasi ke dp nyaman saat `Comfortable`).
pub fn vt_text(text: &str, size: f32, color: Color32) -> RichText {
    let clean = sanitize_display_text(text);
    match current_reading_font() {
        ReadingFont::Comfortable => RichText::new(clean)
            .font(FontId::new(
                snap_half_pt(size * VT_TO_READABLE_SCALE).max(11.0),
                FontFamily::Name(FONT_READABLE.into()),
            ))
            .color(color),
        ReadingFont::Retro => RichText::new(clean)
            .font(FontId::new(size, FontFamily::Name(FONT_VT.into())))
            .color(color),
    }
}

/// Teks baca nyaman (`PlusJakartaSans` + fallback matematika), ukuran langsung dalam dp.
pub fn readable_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(sanitize_display_text(text))
        .font(FontId::new(size, FontFamily::Name(FONT_READABLE.into())))
        .color(color)
}

/// Teks retro eksplisit (`VT323` + fallback PlusJakartaSans & matematika), selalu
/// memakai VT323 terlepas dari `ReadingFont`.
pub fn retro_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(sanitize_display_text(text))
        .font(FontId::new(size, FontFamily::Name(FONT_VT.into())))
        .color(color)
}

/// Teks isi adaptif (`FontFamily::Proportional`), ukuran langsung dalam dp
/// (mis. `16.0` untuk isi, `14.0` untuk keterangan) dan otomatis disesuaikan
/// saat pengguna memilih mode `ReadingFont::Retro`.
pub fn body_text(text: &str, size: f32, color: Color32) -> RichText {
    let effective = match current_reading_font() {
        ReadingFont::Comfortable => size,
        ReadingFont::Retro => snap_half_pt(size * READABLE_TO_VT_SCALE),
    };
    RichText::new(sanitize_display_text(text))
        .font(FontId::new(effective, FontFamily::Proportional))
        .color(color)
}

/// Teks monospace (`DejaVuSansMono` + fallback) untuk blok kode Python/PyTorch
/// dan rumus sejajar.
pub fn mono_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(sanitize_display_text(text))
        .font(FontId::new(size, FontFamily::Monospace))
        .color(color)
}

#[inline]
fn active_button_font_id(vt_size: f32) -> FontId {
    match current_reading_font() {
        ReadingFont::Comfortable => FontId::new(
            snap_half_pt(vt_size * VT_TO_READABLE_SCALE).max(12.0),
            FontFamily::Name(FONT_READABLE.into()),
        ),
        ReadingFont::Retro => FontId::new(vt_size, FontFamily::Name(FONT_VT.into())),
    }
}

/// Warna border standar `.pixel-box` autentik v2 (`#6d5db3`).
const PIXEL_BOX_BORDER: Color32 = Color32::from_rgb(0x6d, 0x5d, 0xb3);

/// Varian kotak piksel (`.pixel-box` + varian gold/red/green/cyan/purple v2.1.0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelBox {
    /// `.pixel-box`: panel `#1f193d`, border `#6d5db3`.
    Normal,
    /// `.pixel-box-gold`: bg `#241b2f`, border emas.
    Gold,
    /// `.pixel-box-red`: bg `#291324`, border merah.
    Red,
    /// `.pixel-box-green`: bg `#132924`, border hijau.
    Green,
    /// Varian cyan v2.1.0 (Daily Micro-Quests, Review & aksen GenAI):
    /// bg `#121e33`, border `#3ac5eb`.
    Cyan,
    /// Varian ungu v2.1.0 (kartu ekspansi Lantai 7 DLC "Sayap GenAI & Agen"):
    /// bg `#21153b`, border `#c084fc`.
    Purple,
}

impl PixelBox {
    fn bg(self) -> Color32 {
        match self {
            PixelBox::Normal => color::PANEL,
            PixelBox::Gold => color::GOLD_BOX_BG,
            PixelBox::Red => color::RED_BOX_BG,
            PixelBox::Green => color::GREEN_BOX_BG,
            PixelBox::Cyan => color::CYAN_BOX_BG,
            PixelBox::Purple => color::PURPLE_BOX_BG,
        }
    }

    fn border(self) -> Color32 {
        match self {
            PixelBox::Normal => PIXEL_BOX_BORDER,
            PixelBox::Gold => color::GOLD,
            PixelBox::Red => color::RED,
            PixelBox::Green => color::GREEN,
            PixelBox::Cyan => color::CYAN,
            PixelBox::Purple => color::PURPLE_LIGHT,
        }
    }

    fn highlight(self) -> Color32 {
        match self {
            PixelBox::Normal => color::PANEL_LIGHT,
            PixelBox::Gold => Color32::from_rgb(0x52, 0x3d, 0x38),
            PixelBox::Red => Color32::from_rgb(0x52, 0x26, 0x42),
            PixelBox::Green => Color32::from_rgb(0x23, 0x4c, 0x41),
            PixelBox::Cyan => Color32::from_rgb(0x1e, 0x3d, 0x5c),
            PixelBox::Purple => Color32::from_rgb(0x45, 0x2a, 0x70),
        }
    }

    fn inner_shadow(self) -> Color32 {
        match self {
            PixelBox::Normal | PixelBox::Gold => color::PANEL_DARK,
            PixelBox::Red => Color32::from_rgb(0x18, 0x0b, 0x16),
            PixelBox::Green => Color32::from_rgb(0x0b, 0x1a, 0x17),
            PixelBox::Cyan => Color32::from_rgb(0x0a, 0x12, 0x20),
            PixelBox::Purple => Color32::from_rgb(0x14, 0x0b, 0x26),
        }
    }
}

/// Gambar kotak piksel 16-bit autentik v2 (border 3px + bevel dalam 2px +
/// bayangan berundak `+3,+4` di dalam `outer_margin`) di sekeliling `add_contents`.
///
/// Selalu memaksa `Layout::top_down(Align::Min)` + lebar penuh `available_width()`
/// agar kartu tidak pernah mewarisi `left_to_right` / `Align::Center` atau
/// menyusut tak rata, serta menjamin jarak bersih 9 px antara border dan teks.
pub fn pixel_box<R>(ui: &mut Ui, variant: PixelBox, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    const SHADOW_X: i8 = 3;
    const SHADOW_Y: i8 = 4;

    let shadow_idx = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::new()
        .fill(variant.bg())
        .stroke(Stroke::NONE)
        .corner_radius(egui::CornerRadius::ZERO)
        .inner_margin(egui::Margin::same(12))
        .outer_margin(egui::Margin {
            left: 0,
            right: SHADOW_X,
            top: 0,
            bottom: SHADOW_Y,
        })
        .show(ui, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let target_w = ui.available_width();
                if target_w.is_finite() && target_w > 0.0 {
                    ui.set_min_width(target_w);
                }
                add_contents(ui)
            })
            .inner
        });

    let outer = resp.response.rect;
    let box_rect = egui::Rect::from_min_max(
        outer.min,
        egui::pos2(
            (outer.max.x - SHADOW_X as f32).max(outer.min.x),
            (outer.max.y - SHADOW_Y as f32).max(outer.min.y),
        ),
    );
    if ui.is_rect_visible(outer) && box_rect.width() >= 6.0 && box_rect.height() >= 6.0 {
        // 1. Bayangan berundak (+3 px kanan, +4 px bawah) persis di dalam `outer_margin`.
        let shadow_rect = box_rect.translate(egui::vec2(SHADOW_X as f32, SHADOW_Y as f32));
        ui.painter().set(
            shadow_idx,
            egui::Shape::rect_filled(shadow_rect, 0.0, color::BORDER_DARK),
        );

        let painter = ui.painter();
        // 2. Border luar tajam 3 px (`StrokeKind::Inside`).
        painter.rect_stroke(
            box_rect,
            0.0,
            Stroke::new(3.0, variant.border()),
            egui::StrokeKind::Inside,
        );

        // 3. Bevel dalam 2 px tepat di `box_rect.shrink(3.0)` (7 px aman dari konten).
        let bevel = box_rect.shrink(3.0);
        if bevel.width() >= 4.0 && bevel.height() >= 4.0 {
            let bw = 2.0;
            // Sorot atas
            painter.rect_filled(
                egui::Rect::from_min_max(
                    bevel.left_top(),
                    egui::pos2(bevel.right(), bevel.top() + bw),
                ),
                0.0,
                variant.highlight(),
            );
            // Sorot kiri
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(bevel.left(), bevel.top() + bw),
                    egui::pos2(bevel.left() + bw, bevel.bottom() - bw),
                ),
                0.0,
                variant.highlight(),
            );
            // Bayangan bawah
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(bevel.left(), bevel.bottom() - bw),
                    bevel.right_bottom(),
                ),
                0.0,
                variant.inner_shadow(),
            );
            // Bayangan kanan
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(bevel.right() - bw, bevel.top() + bw),
                    egui::pos2(bevel.right(), bevel.bottom() - bw),
                ),
                0.0,
                variant.inner_shadow(),
            );
        }
    }

    resp.inner
}

// =========================================================================
// Lembar Modal Seluler (`Area` + Scrim Penuh + Header/Footer Tersemat)
// =========================================================================

type ModalFooterFn<'a, S> = Box<dyn FnOnce(&mut Ui, &mut S) + 'a>;

#[allow(clippy::too_many_arguments)]
fn show_mobile_modal_internal<S>(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    safe_top: f32,
    safe_bottom: f32,
    max_height: Option<f32>,
    open: &mut bool,
    state: &mut S,
    add_body: impl FnOnce(&mut Ui, &mut S),
    add_footer: Option<ModalFooterFn<'_, S>>,
) {
    if !*open {
        return;
    }

    let raw_vp = ctx.viewport_rect();
    let vp = if raw_vp.width() > 1.0 && raw_vp.height() > 1.0 {
        raw_vp
    } else {
        ctx.content_rect()
    };

    let modal_w = (vp.width() - 16.0)
        .clamp(280.0, 420.0)
        .min((vp.width() - 8.0).max(200.0));
    let top_bound = safe_top.max(8.0) + 8.0;
    let bottom_bound = safe_bottom.max(8.0) + 8.0;
    let usable_h = (vp.height() - top_bound - bottom_bound).max(0.0);
    let max_fit_h = (vp.height() - 16.0).max(160.0);
    let full_h = usable_h.max(240.0).min(max_fit_h);
    let (modal_h, top_y) = if let Some(cap) = max_height {
        let clamped_h = cap.max(200.0).min(full_h);
        let free_top = vp.top() + top_bound;
        let band_h = usable_h.max(clamped_h);
        let centered_y = free_top + ((band_h - clamped_h) * 0.5).max(0.0);
        let y = centered_y
            .min((vp.bottom() - bottom_bound - clamped_h).max(vp.top() + 8.0))
            .max(vp.top() + 8.0);
        (clamped_h, y)
    } else {
        let y = (vp.top() + top_bound)
            .min((vp.bottom() - bottom_bound - full_h).max(vp.top() + 8.0))
            .max(vp.top() + 8.0);
        (full_h, y)
    };
    let left_x = vp.left() + ((vp.width() - modal_w) * 0.5).max(4.0);
    let modal_rect = egui::Rect::from_min_size(
        egui::pos2(left_x.round(), top_y.round()),
        egui::vec2(modal_w.round(), modal_h.round()),
    );

    let area_id = egui::Id::unique(id_salt);
    let area = egui::Area::new(area_id)
        .kind(egui::UiKind::Modal)
        .order(egui::Order::Foreground)
        .fixed_pos(modal_rect.min)
        .default_size(modal_rect.size())
        .constrain_to(vp)
        .constrain(false)
        .movable(false)
        .interactable(true)
        .sense(egui::Sense::hover())
        .fade_in(false);

    ctx.memory_mut(|mem| {
        mem.set_modal_layer(area.layer());
    });

    area.show(ctx, |ui| {
        // 1. Scrim latar redup layar penuh yang memblokir klik & gulir di belakang modal.
        let mut backdrop_ui = ui.new_child(
            egui::UiBuilder::new()
                .sense(egui::Sense::click_and_drag())
                .max_rect(vp),
        );
        backdrop_ui.set_min_size(vp.size());
        ui.painter()
            .rect_filled(vp, 0.0, Color32::from_black_alpha(200));
        let _backdrop_resp = backdrop_ui.response();

        // 2. Kartu lembar modal buram (mencegah klik tembus ke scrim).
        ui.scope_builder(
            egui::UiBuilder::new()
                .max_rect(modal_rect)
                .layout(egui::Layout::top_down(egui::Align::Min))
                .sense(egui::Sense::click_and_drag()),
            |ui| {
                ui.set_min_size(modal_rect.size());
                ui.set_max_size(modal_rect.size());

                // Bayangan lembut di dalam batas viewport + latar & border 3px piksel.
                let shadow_rect = modal_rect
                    .translate(egui::vec2(3.0, 4.0))
                    .intersect(vp);
                ui.painter()
                    .rect_filled(shadow_rect, 0.0, color::BORDER_DARK);
                ui.painter().rect_filled(modal_rect, 0.0, color::PANEL);
                ui.painter().rect_stroke(
                    modal_rect,
                    0.0,
                    Stroke::new(3.0, PIXEL_BOX_BORDER),
                    egui::StrokeKind::Inside,
                );

                let inner_rect = modal_rect.shrink(3.0);
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(inner_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                    |ui| {
                        ui.set_clip_rect(ui.clip_rect().intersect(inner_rect));

                        // --- Header Tersemat ---
                        let header_pad = 8.0;
                        let title_gap = 8.0;
                        let title_max_w =
                            (inner_rect.width() - header_pad * 2.0 - TOUCH_MIN - title_gap)
                                .max(80.0);
                        let title_size = 11.0_f32;
                        let title_font =
                            FontId::new(title_size, FontFamily::Name(FONT_PIXEL.into()));
                        let mut title_job = egui::text::LayoutJob::single_section(
                            sanitize_display_text(title).into_owned(),
                            egui::TextFormat {
                                font_id: title_font,
                                color: color::GOLD,
                                line_height: Some(pixel_line_height(title_size)),
                                ..Default::default()
                            },
                        );
                        title_job.wrap.max_width = title_max_w;
                        let title_galley = ui.painter().layout_job(title_job);
                        let header_content_h = title_galley.size().y.max(TOUCH_MIN);
                        let header_h = (header_content_h + header_pad * 2.0 + 2.0)
                            .min((inner_rect.height() * 0.35).max(TOUCH_MIN + 18.0));

                        let header_resp = egui::Panel::top(area_id.with("modal_header"))
                            .resizable(false)
                            .show_separator_line(false)
                            .exact_size(header_h)
                            .frame(
                                egui::Frame::new()
                                    .fill(color::PANEL_DARK)
                                    .inner_margin(egui::Margin {
                                        left: 8,
                                        right: 8,
                                        top: 8,
                                        bottom: 10,
                                    }),
                            )
                            .show(ui, |ui| {
                                let row_w = ui.available_width();
                                let row_h = (header_h - 18.0).max(TOUCH_MIN);
                                let row_rect = egui::Rect::from_min_size(
                                    ui.cursor().min,
                                    egui::vec2(row_w, row_h),
                                );
                                ui.allocate_rect(row_rect, egui::Sense::hover());

                                // Judul piksel terbungkus di sisi kiri (terpotong aman sebelum tombol tutup).
                                let title_clip = egui::Rect::from_min_max(
                                    row_rect.min,
                                    egui::pos2(
                                        (row_rect.right() - TOUCH_MIN - title_gap)
                                            .max(row_rect.left()),
                                        row_rect.bottom(),
                                    ),
                                );
                                let title_y = (row_rect.center().y - title_galley.size().y * 0.5)
                                    .max(row_rect.top());
                                ui.painter()
                                    .with_clip_rect(ui.clip_rect().intersect(title_clip))
                                    .galley(
                                        egui::pos2(row_rect.left(), title_y),
                                        title_galley,
                                        color::GOLD,
                                    );

                                // Tombol tutup 48×48 dp di sisi kanan.
                                let close_rect = egui::Rect::from_min_size(
                                    egui::pos2(
                                        row_rect.right() - TOUCH_MIN,
                                        row_rect.center().y - TOUCH_MIN * 0.5,
                                    ),
                                    egui::vec2(TOUCH_MIN, TOUCH_MIN),
                                );
                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(close_rect)
                                        .layout(egui::Layout::top_down(egui::Align::Min)),
                                    |ui| {
                                        if pixel_icon_only_button(
                                            ui,
                                            UiIcon::Cross,
                                            "Tutup",
                                            color::DUNGEON,
                                            color::CREAM,
                                        )
                                        .clicked()
                                        {
                                            *open = false;
                                        }
                                    },
                                );
                            });

                        let hr = header_resp.response.rect;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_max(
                                egui::pos2(hr.left(), (hr.bottom() - 2.0).max(hr.top())),
                                hr.right_bottom(),
                            ),
                            0.0,
                            PIXEL_BOX_BORDER,
                        );

                        // --- Footer Tersemat (opsional) ---
                        if let Some(add_footer_fn) = add_footer {
                            let footer_id = area_id.with("modal_footer");
                            let prev_h_id = area_id.with("modal_footer_prev_h");
                            let prev_h = ctx
                                .data(|d| d.get_temp::<f32>(prev_h_id))
                                .unwrap_or(68.0);
                            let mut measured_footer_h = 0.0_f32;

                            egui::Panel::bottom(footer_id)
                                .resizable(false)
                                .show_separator_line(false)
                                .min_size(0.0)
                                .default_size(prev_h)
                                .max_size((inner_rect.height() * 0.42).max(80.0))
                                .frame(egui::Frame::NONE)
                                .show(ui, |ui| {
                                    let bg_idx = ui.painter().add(egui::Shape::Noop);
                                    let avail = ui.available_rect_before_wrap();
                                    let inner_max = egui::Rect::from_min_max(
                                        avail.min + egui::vec2(8.0, 10.0),
                                        egui::pos2(
                                            (avail.max.x - 8.0).max(avail.min.x + 8.0),
                                            (avail.max.y - 8.0).max(avail.min.y + 10.0),
                                        ),
                                    );
                                    let mut child = ui.new_child(
                                        egui::UiBuilder::new()
                                            .max_rect(inner_max)
                                            .layout(egui::Layout::top_down(egui::Align::Min)),
                                    );
                                    child.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                                    let child_w = child.available_width();
                                    if child_w.is_finite() && child_w > 0.0 {
                                        child.set_min_width(child_w);
                                    }
                                    add_footer_fn(&mut child, state);
                                    let used_h = child.min_rect().height();
                                    if used_h > 0.5 {
                                        let total_h = used_h + 18.0; // 2 border + 8 top + 8 bottom
                                        measured_footer_h = total_h;
                                        let footer_rect = egui::Rect::from_min_size(
                                            avail.min,
                                            egui::vec2(avail.width(), total_h),
                                        );
                                        ui.allocate_rect(footer_rect, egui::Sense::hover());
                                        let bg_shape = egui::Shape::Vec(vec![
                                            egui::Shape::rect_filled(
                                                footer_rect,
                                                0.0,
                                                color::PANEL_DARK,
                                            ),
                                            egui::Shape::rect_filled(
                                                egui::Rect::from_min_max(
                                                    footer_rect.left_top(),
                                                    egui::pos2(
                                                        footer_rect.right(),
                                                        footer_rect.top() + 2.0,
                                                    ),
                                                ),
                                                0.0,
                                                color::PANEL_LIGHT,
                                            ),
                                        ]);
                                        ui.painter().set(bg_idx, bg_shape);
                                    }
                                });

                            if (measured_footer_h - prev_h).abs() > 0.5 {
                                ctx.data_mut(|d| d.insert_temp(prev_h_id, measured_footer_h));
                                ctx.request_repaint();
                            }
                        }

                        // --- Badan Gulir Tengah (mengisi tepat sisa tinggi antara header & footer) ---
                        egui::CentralPanel::default()
                            .frame(
                                egui::Frame::new()
                                    .fill(color::PANEL)
                                    .inner_margin(egui::Margin::same(10)),
                            )
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical()
                                    .id_salt((id_salt, "modal_body_scroll"))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.with_layout(
                                            egui::Layout::top_down(egui::Align::Min),
                                            |ui| {
                                                ui.style_mut().wrap_mode =
                                                    Some(egui::TextWrapMode::Wrap);
                                                let body_w = ui.available_width();
                                                if body_w.is_finite() && body_w > 0.0 {
                                                    ui.set_min_width(body_w);
                                                }
                                                add_body(ui, state);
                                            },
                                        );
                                    });
                            });
                    },
                );
            },
        );
    });
}

/// Varian [`show_mobile_modal_with_footer`] yang meneruskan `&mut S` secara
/// berurutan ke `add_footer` lalu `add_body` agar pemanggil dapat berbagi
/// `&mut App` / state dialog tanpa konflik borrow ganda `E0524`.
#[allow(clippy::too_many_arguments)]
pub fn show_mobile_modal_with_footer_ctx<S>(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    safe_top: f32,
    safe_bottom: f32,
    open: &mut bool,
    state: &mut S,
    add_body: impl FnOnce(&mut Ui, &mut S),
    add_footer: impl FnOnce(&mut Ui, &mut S),
) {
    show_mobile_modal_internal(
        ctx,
        id_salt,
        title,
        safe_top,
        safe_bottom,
        None,
        open,
        state,
        add_body,
        Some(Box::new(add_footer)),
    );
}

/// Tampilkan lembar modal seluler dengan latar redup penuh (blokir klik/gulir
/// di belakang), header tersemat + tombol tutup 48×48 dp, badan gulir vertikal
/// otomatis, dan footer aksi tersemat di bawah (dijamin tidak pernah terpotong
/// di layar 360×640 maupun 360×780).
#[allow(clippy::too_many_arguments)]
pub fn show_mobile_modal_with_footer(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    safe_top: f32,
    safe_bottom: f32,
    open: &mut bool,
    add_body: impl FnOnce(&mut Ui),
    add_footer: impl FnOnce(&mut Ui),
) {
    let mut unit = ();
    show_mobile_modal_internal(
        ctx,
        id_salt,
        title,
        safe_top,
        safe_bottom,
        None,
        open,
        &mut unit,
        |ui, _| add_body(ui),
        Some(Box::new(|ui, _| add_footer(ui))),
    );
}

/// Varian ringkas terpusat vertikal dari [`show_mobile_modal_with_footer`]
/// untuk dialog peringatan/konfirmasi singkat (`LevelUp`, `ImportConfirm`,
/// `Notice`): tinggi lembar dijepit ke `max_height.min(avail_h)` dan dipusatkan
/// secara vertikal di dalam `[top_bound, vp.height() - bottom_bound]` tanpa
/// ruang kosong berlebih, sambil tetap mempertahankan scrim penuh, header
/// tersemat 48×48 dp, badan gulir, dan footer aksi tersemat.
#[allow(clippy::too_many_arguments)]
pub fn show_compact_mobile_modal_with_footer(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    safe_top: f32,
    safe_bottom: f32,
    max_height: f32,
    open: &mut bool,
    add_body: impl FnOnce(&mut Ui),
    add_footer: impl FnOnce(&mut Ui),
) {
    let mut unit = ();
    show_mobile_modal_internal(
        ctx,
        id_salt,
        title,
        safe_top,
        safe_bottom,
        Some(max_height),
        open,
        &mut unit,
        |ui, _| add_body(ui),
        Some(Box::new(|ui, _| add_footer(ui))),
    );
}

/// Tampilkan lembar modal seluler tanpa footer tersemat (scrim penuh + header
/// tersemat 48×48 dp tutup + badan gulir vertikal otomatis).
pub fn show_mobile_modal(
    ctx: &Context,
    id_salt: &str,
    title: &str,
    safe_top: f32,
    safe_bottom: f32,
    open: &mut bool,
    add_body: impl FnOnce(&mut Ui),
) {
    let mut unit = ();
    show_mobile_modal_internal(
        ctx,
        id_salt,
        title,
        safe_top,
        safe_bottom,
        None,
        open,
        &mut unit,
        |ui, _| add_body(ui),
        None,
    );
}

// =========================================================================
// Tombol Piksel 16-bit (Bayangan Terbatas, Tekan Dinamis, Rata Kiri Konsisten)
// =========================================================================

#[inline]
fn brighten_fill(c: Color32, delta: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r().saturating_add(delta),
        c.g().saturating_add(delta),
        c.b().saturating_add(delta),
        c.a(),
    )
}

#[inline]
fn darken_fill(c: Color32, factor: f32) -> Color32 {
    let scale = |v: u8| -> u8 { ((v as f32) * factor).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(scale(c.r()), scale(c.g()), scale(c.b()), c.a())
}

/// Hitung warna isi saat tombol ditekan secara dinamis dari `bg` (tidak pernah
/// menimpa tombol merah/emas/gelap dengan `GREEN_DARK`).
#[inline]
fn pressed_fill(bg: Color32) -> Color32 {
    let lum = bg.r() as u16 + bg.g() as u16 + bg.b() as u16;
    if lum < 96 {
        brighten_fill(bg, 14)
    } else {
        darken_fill(bg, 0.72)
    }
}

#[allow(clippy::too_many_arguments)]
fn render_pixel_button_internal(
    ui: &mut Ui,
    icon: Option<UiIcon>,
    label: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
    hover_border: Color32,
    draw_shadow: bool,
    full_width: bool,
    vt_size: f32,
) -> egui::Response {
    let shadow_x = if draw_shadow { 2.0 } else { 0.0 };
    let shadow_y = if draw_shadow { 2.0 } else { 0.0 };
    let icon_size = if icon.is_some() { 16.0 } else { 0.0 };
    let pad_x = 12.0;
    let pad_y = 10.0;
    let gap = if icon.is_some() && !label.is_empty() {
        8.0
    } else {
        0.0
    };

    let raw_avail_w = ui.available_width();
    let avail_w = if raw_avail_w.is_finite() {
        raw_avail_w.max(TOUCH_MIN)
    } else {
        CONTENT_MAX_WIDTH
    };
    let max_text_w = (avail_w - shadow_x - pad_x * 2.0 - icon_size - gap).max(32.0);

    let font_id = active_button_font_id(vt_size);
    let galley = if label.is_empty() {
        None
    } else {
        Some(ui.painter().layout(
            sanitize_display_text(label).into_owned(),
            font_id,
            fg,
            max_text_w,
        ))
    };

    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x);
    let text_h = galley.as_ref().map_or(0.0, |g| g.size().y);
    let content_w = icon_size + gap + text_w;
    let content_h = text_h.max(icon_size);

    let desired_w = if full_width {
        avail_w
    } else {
        (pad_x * 2.0 + content_w + shadow_x)
            .max(TOUCH_MIN)
            .min(avail_w)
    };
    let face_h = (pad_y * 2.0 + content_h).max(TOUCH_MIN);
    let desired_h = face_h + shadow_y;

    let (outer_rect, resp) =
        ui.allocate_exact_size(egui::vec2(desired_w, desired_h), egui::Sense::click());
    if ui.is_rect_visible(outer_rect) {
        let is_pressed = resp.is_pointer_button_down_on();
        let fill = if is_pressed {
            pressed_fill(bg)
        } else if resp.hovered() {
            brighten_fill(bg, 18)
        } else {
            bg
        };
        let stroke_color = if resp.hovered() || resp.has_focus() {
            hover_border
        } else {
            border
        };

        let base_face = egui::Rect::from_min_max(
            outer_rect.min,
            egui::pos2(
                (outer_rect.max.x - shadow_x).max(outer_rect.min.x),
                (outer_rect.max.y - shadow_y).max(outer_rect.min.y),
            ),
        );
        let press_offset = if is_pressed && draw_shadow {
            egui::vec2(1.0, 1.0)
        } else {
            egui::Vec2::ZERO
        };
        let face_rect = base_face.translate(press_offset);

        let painter = ui.painter();
        if draw_shadow {
            // Bayangan 2 px kanan/bawah tetap 100% di dalam `outer_rect` (tidak
            // pernah meluber menimpa tombol tetangga yang berjarak 4 dp).
            let shadow_rect = egui::Rect::from_min_max(
                egui::pos2(base_face.left() + shadow_x, base_face.top() + shadow_y),
                outer_rect.max,
            );
            painter.rect_filled(shadow_rect, 0.0, color::BORDER_DARK);
        }

        painter.rect_filled(face_rect, 0.0, fill);

        // Bevel tipis 16-bit di dalam border 2 px.
        let inner = face_rect.shrink(2.0);
        if inner.width() >= 4.0 && inner.height() >= 4.0 {
            let (top_left_col, bot_right_col) = if is_pressed {
                (
                    Color32::from_black_alpha(48),
                    Color32::from_white_alpha(24),
                )
            } else {
                (
                    Color32::from_white_alpha(30),
                    Color32::from_black_alpha(48),
                )
            };
            let b = 2.0;
            painter.rect_filled(
                egui::Rect::from_min_max(inner.left_top(), egui::pos2(inner.right(), inner.top() + b)),
                0.0,
                top_left_col,
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(inner.left(), inner.top() + b),
                    egui::pos2(inner.left() + b, inner.bottom() - b),
                ),
                0.0,
                top_left_col,
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(inner.left(), inner.bottom() - b),
                    inner.right_bottom(),
                ),
                0.0,
                bot_right_col,
            );
            painter.rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(inner.right() - b, inner.top() + b),
                    egui::pos2(inner.right(), inner.bottom() - b),
                ),
                0.0,
                bot_right_col,
            );
        }

        painter.rect_stroke(
            face_rect,
            0.0,
            Stroke::new(2.0, stroke_color),
            egui::StrokeKind::Inside,
        );

        let start_x = if full_width {
            // Rata kiri konsisten pada SEMUA tombol full-width (baik dengan maupun
            // tanpa ikon) agar opsi kuis tidak pernah meloncat kiri/kanan saat dipilih.
            face_rect.left() + pad_x
        } else {
            (face_rect.center().x - content_w * 0.5).max(face_rect.left() + pad_x)
        };

        let mut text_x = start_x;
        if let Some(icon_kind) = icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(start_x + icon_size * 0.5, face_rect.center().y),
                egui::vec2(icon_size, icon_size),
            );
            sprites::draw_ui_icon(painter, icon_rect, icon_kind, fg);
            text_x = icon_rect.right() + gap;
        }

        if let Some(galley) = galley {
            let text_pos = egui::pos2(text_x, face_rect.center().y - galley.size().y * 0.5);
            painter.galley(text_pos, galley, fg);
        }
    }
    resp
}

/// Tombol piksel (`.pixel-btn`): border 2px krem + bayangan 2px gelap tercadang,
/// target sentuh minimum 48×48 dp (`TOUCH_MIN`). `bg` = warna latar tombol,
/// `fg` = warna teks.
pub fn pixel_button(ui: &mut Ui, label: &str, bg: Color32, fg: Color32) -> egui::Response {
    render_pixel_button_internal(
        ui,
        None,
        label,
        bg,
        fg,
        color::CREAM,
        color::GOLD,
        true,
        false,
        22.0,
    )
}

/// Tombol piksel ramah sentuh seluler (≥ 48×48 dp) dengan bungkus teks otomatis
/// agar label panjang tidak meluber di layar potret 360 dp.
pub fn pixel_button_min48(ui: &mut Ui, label: &str, bg: Color32, fg: Color32) -> egui::Response {
    render_pixel_button_internal(
        ui,
        None,
        label,
        bg,
        fg,
        color::CREAM,
        color::GOLD,
        true,
        false,
        21.0,
    )
}

/// Tombol piksel lebar penuh (`available_width() × ≥ 48 dp`) dengan bungkus teks
/// rata kiri konsisten, ideal untuk pilihan jawaban kuis dan aksi utama potret.
pub fn pixel_button_full_width(
    ui: &mut Ui,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> egui::Response {
    render_pixel_button_internal(
        ui,
        None,
        label,
        bg,
        fg,
        color::CREAM,
        color::GOLD,
        true,
        true,
        21.0,
    )
}

/// Tombol piksel kecil (mis. chip navigasi): tetap ≥ 48×48 dp target sentuhnya.
pub fn pixel_chip(ui: &mut Ui, label: &str, active: bool) -> egui::Response {
    let (bg, fg, border) = if active {
        (color::GREEN, color::ABYSS, color::CREAM)
    } else {
        (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
    };
    render_pixel_button_internal(
        ui,
        None,
        label,
        bg,
        fg,
        border,
        color::GOLD,
        false,
        false,
        20.0,
    )
}

/// Tombol piksel ≥ 48 dp dengan ikon pixel-art 8×8 (`UiIcon`) di kiri label.
pub fn pixel_icon_button(
    ui: &mut Ui,
    icon: UiIcon,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> egui::Response {
    render_pixel_button_internal(
        ui,
        Some(icon),
        label,
        bg,
        fg,
        color::CREAM,
        color::GOLD,
        true,
        false,
        21.0,
    )
}

/// Tombol piksel lebar penuh (`available_width() × ≥ 48 dp`) dengan ikon 8×8
/// dan teks rata kiri konsisten.
pub fn pixel_icon_button_full_width(
    ui: &mut Ui,
    icon: UiIcon,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> egui::Response {
    render_pixel_button_internal(
        ui,
        Some(icon),
        label,
        bg,
        fg,
        color::CREAM,
        color::GOLD,
        true,
        true,
        21.0,
    )
}

/// Chip navigasi/filter ≥ 48 dp dengan ikon pixel-art 8×8 (`UiIcon`).
pub fn pixel_icon_chip(ui: &mut Ui, icon: UiIcon, label: &str, active: bool) -> egui::Response {
    let (bg, fg, border) = if active {
        (color::GREEN, color::ABYSS, color::CREAM)
    } else {
        (color::DUNGEON, color::CREAM, color::BORDER_LIGHT)
    };
    render_pixel_button_internal(
        ui,
        Some(icon),
        label,
        bg,
        fg,
        border,
        color::GOLD,
        false,
        false,
        20.0,
    )
}

/// Tombol ikon persegi 48×48 dp (mis. tombol audio/menu/kembali/tutup).
pub fn pixel_icon_only_button(
    ui: &mut Ui,
    icon: UiIcon,
    tooltip: &str,
    bg: Color32,
    icon_color: Color32,
) -> egui::Response {
    let resp = render_pixel_button_internal(
        ui,
        Some(icon),
        "",
        bg,
        icon_color,
        color::BORDER_LIGHT,
        color::GOLD,
        false,
        false,
        20.0,
    );
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(sanitize_display_text(tooltip).into_owned())
    }
}

// =========================================================================
// Bilah Progres Berwarna & Penggeser Piksel Ramah Sentuh
// =========================================================================

/// Bilah progres piksel serbaguna (tinggi `22 dp`, border `StrokeKind::Inside`,
/// garis luar gelap di balik label krem agar 100% terbaca di atas hijau terang,
/// emas, merah, maupun latar gelap).
pub fn colored_bar(ui: &mut Ui, fraction: f32, fill_color: Color32, label: &str) {
    let bar_w = ui.available_width().max(48.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(bar_w, 22.0), egui::Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color::ABYSS);

    let inner = rect.shrink(2.0);
    let fill_w = (inner.width() * fraction.clamp(0.0, 1.0)).round().max(0.0);
    if fill_w >= 1.0 && inner.height() >= 2.0 {
        let fill = egui::Rect::from_min_size(inner.min, egui::vec2(fill_w, inner.height()));
        painter.rect_filled(fill, 0.0, fill_color);
        // Sorot piksel atas tipis + kilau lembut sisi kiri.
        let top_h = 3.0_f32.min(fill.height());
        painter.rect_filled(
            egui::Rect::from_min_size(fill.min, egui::vec2(fill.width(), top_h)),
            0.0,
            brighten_fill(fill_color, 36),
        );
        let shimmer_w = (fill_w * 0.20).min(18.0).min(fill.width());
        if shimmer_w >= 2.0 {
            painter.rect_filled(
                egui::Rect::from_min_size(fill.min, egui::vec2(shimmer_w, fill.height())),
                0.0,
                Color32::from_white_alpha(38),
            );
        }
    }

    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(2.0, color::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );

    if !label.is_empty() {
        let label = sanitize_display_text(label);
        let font = FontId::new(10.5, FontFamily::Name(FONT_PIXEL.into()));
        let outline = Color32::from_rgba_unmultiplied(0x08, 0x06, 0x12, 245);
        let center = rect.center();
        for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] {
            painter.text(
                center + egui::vec2(dx, dy),
                egui::Align2::CENTER_CENTER,
                label.as_ref(),
                font.clone(),
                outline,
            );
        }
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            label.as_ref(),
            font,
            color::CREAM,
        );
    }
}

/// Bilah progres gaya XP v2: delegasi ke `colored_bar` berwarna hijau.
pub fn xp_bar(ui: &mut Ui, fraction: f32, label: &str) {
    colored_bar(ui, fraction, color::GREEN, label);
}

/// Penggeser piksel ringkas ramah sentuh (`38 dp` tinggi, jalur gelap `10 dp`
/// dengan isi aktif cyan terang, kenop piksel emas `18×28 dp` berborder krem,
/// serta margin tepi `8 dp` kiri/kanan agar usapan gulir vertikal di tepi layar
/// tidak terperangkap).
pub fn pixel_slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: Option<f64>,
) -> egui::Response {
    const EDGE_MARGIN: f32 = 8.0;
    const SLIDER_H: f32 = 38.0;
    const TRACK_H: f32 = 10.0;
    const THUMB_W: f32 = 18.0;
    const THUMB_H: f32 = 28.0;

    let min = *range.start();
    let max = *range.end();
    let span = (max - min).max(0.0);

    let total_w = ui.available_width().max(80.0);
    let (outer_rect, outer_resp) =
        ui.allocate_exact_size(egui::vec2(total_w, SLIDER_H), egui::Sense::hover());

    let interact_rect = egui::Rect::from_min_max(
        egui::pos2(
            (outer_rect.left() + EDGE_MARGIN).min(outer_rect.center().x),
            outer_rect.top(),
        ),
        egui::pos2(
            (outer_rect.right() - EDGE_MARGIN).max(outer_rect.center().x),
            outer_rect.bottom(),
        ),
    );
    let slider_id = outer_resp.id.with("pixel_slider");
    let mut resp = ui.interact(interact_rect, slider_id, egui::Sense::click_and_drag());

    let track_left = interact_rect.left() + THUMB_W * 0.5;
    let track_right = (interact_rect.right() - THUMB_W * 0.5).max(track_left + 1.0);
    let track_span = (track_right - track_left).max(1.0);

    let quantize = |raw: f64| -> f64 {
        let snapped = match step {
            Some(s) if s > 0.0 && s.is_finite() => min + ((raw - min) / s).round() * s,
            _ => raw,
        };
        snapped.clamp(min, max)
    };

    if span > 0.0 {
        if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let t = ((pos.x - track_left) / track_span).clamp(0.0, 1.0) as f64;
                let next = quantize(min + t * span);
                if (next - *value).abs() > 1e-9 {
                    *value = next;
                    resp.mark_changed();
                }
            }
        } else if resp.has_focus() {
            let delta_step = step
                .filter(|s| *s > 0.0 && s.is_finite())
                .unwrap_or(span * 0.05);
            let dec = ui.input(|i| {
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown)
            });
            let inc = ui.input(|i| {
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp)
            });
            if dec || inc {
                let dir = if inc { 1.0 } else { -1.0 };
                let next = quantize(*value + dir * delta_step);
                if (next - *value).abs() > 1e-9 {
                    *value = next;
                    resp.mark_changed();
                }
            }
        }
    }

    if ui.is_rect_visible(outer_rect) {
        let t = if span > 0.0 {
            ((*value - min) / span).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        let cy = interact_rect.center().y;
        let thumb_x = track_left + track_span * t;
        let painter = ui.painter();

        // Jalur piksel gelap 10 dp.
        let track_rect = egui::Rect::from_min_max(
            egui::pos2(track_left, cy - TRACK_H * 0.5),
            egui::pos2(track_right, cy + TRACK_H * 0.5),
        );
        painter.rect_filled(track_rect, 0.0, color::ABYSS);

        // Isi aktif cyan terang.
        let active_w = (thumb_x - track_left).max(0.0);
        if active_w >= 1.0 {
            let active_rect = egui::Rect::from_min_size(
                track_rect.min,
                egui::vec2(active_w.min(track_rect.width()), track_rect.height()),
            );
            painter.rect_filled(active_rect, 0.0, color::CYAN);
            painter.rect_filled(
                egui::Rect::from_min_size(active_rect.min, egui::vec2(active_rect.width(), 2.0)),
                0.0,
                brighten_fill(color::CYAN, 40),
            );
        }

        painter.rect_stroke(
            track_rect,
            0.0,
            Stroke::new(2.0, color::BORDER_LIGHT),
            egui::StrokeKind::Inside,
        );

        // Kenop piksel solid emas 18×28 dp berborder krem + bayangan 2 px.
        let thumb_rect = egui::Rect::from_center_size(
            egui::pos2(thumb_x, cy),
            egui::vec2(THUMB_W, THUMB_H),
        );
        painter.rect_filled(
            thumb_rect.translate(egui::vec2(2.0, 2.0)),
            0.0,
            color::BORDER_DARK,
        );
        let thumb_fill = if resp.dragged() || resp.is_pointer_button_down_on() {
            darken_fill(color::GOLD, 0.82)
        } else if resp.hovered() || resp.has_focus() {
            brighten_fill(color::GOLD, 24)
        } else {
            color::GOLD
        };
        painter.rect_filled(thumb_rect, 0.0, thumb_fill);
        // Bevel tipis + garis pegangan tengah pada kenop.
        let thumb_inner = thumb_rect.shrink(2.0);
        painter.rect_filled(
            egui::Rect::from_min_max(
                thumb_inner.left_top(),
                egui::pos2(thumb_inner.right(), thumb_inner.top() + 2.0),
            ),
            0.0,
            Color32::from_rgb(0xff, 0xe0, 0x82),
        );
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(thumb_inner.left(), thumb_inner.bottom() - 2.0),
                thumb_inner.right_bottom(),
            ),
            0.0,
            color::GOLD_DARK,
        );
        painter.rect_filled(
            egui::Rect::from_center_size(thumb_rect.center(), egui::vec2(2.0, 10.0)),
            0.0,
            color::GOLD_DARK,
        );
        painter.rect_stroke(
            thumb_rect,
            0.0,
            Stroke::new(2.0, color::CREAM),
            egui::StrokeKind::Inside,
        );
    }

    resp
}

/// Varian `f32` untuk [`pixel_slider`].
pub fn pixel_slider_f32(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: Option<f32>,
) -> egui::Response {
    let mut v = *value as f64;
    let r = (*range.start() as f64)..=(*range.end() as f64);
    let s = step.map(f64::from);
    let resp = pixel_slider(ui, &mut v, r, s);
    let clamped = (v as f32).clamp(*range.start(), *range.end());
    if (clamped - *value).abs() > 1e-6 {
        *value = clamped;
    }
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn font_definitions_register_all_families_in_both_modes() {
        for mode in [ReadingFont::Comfortable, ReadingFont::Retro] {
            let defs = build_font_definitions(mode);
            for key in [FONT_PIXEL, FONT_VT, FONT_PLUS_JAKARTA, FONT_MATH_FALLBACK] {
                assert!(
                    defs.font_data.contains_key(key),
                    "missing font_data entry {key:?} in mode {mode:?}"
                );
            }
            for family in [
                FontFamily::Name(FONT_PIXEL.into()),
                FontFamily::Name(FONT_VT.into()),
                FontFamily::Name(FONT_READABLE.into()),
                FontFamily::Proportional,
                FontFamily::Monospace,
            ] {
                let chain = defs
                    .families
                    .get(&family)
                    .unwrap_or_else(|| panic!("unregistered font family {family:?}"));
                assert!(!chain.is_empty(), "empty chain for {family:?}");
                for font_name in chain {
                    assert!(
                        defs.font_data.contains_key(font_name),
                        "chain {family:?} references unknown font {font_name:?}"
                    );
                }
            }
        }
        assert_eq!(
            build_font_definitions(ReadingFont::Comfortable).families[&FontFamily::Proportional][0],
            FONT_PLUS_JAKARTA
        );
        assert_eq!(
            build_font_definitions(ReadingFont::Retro).families[&FontFamily::Proportional][0],
            FONT_VT
        );
    }

    use std::sync::Mutex;

    static FONT_MODE_TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn headless_egui_renders_all_families_and_modes_without_panic() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();
        let ctx = Context::default();
        install_theme(&ctx);
        assert_eq!(current_reading_font(), ReadingFont::Comfortable);

        for mode in [
            ReadingFont::Comfortable,
            ReadingFont::Retro,
            ReadingFont::Comfortable,
        ] {
            apply_reading_font(&ctx, mode);
            assert_eq!(current_reading_font(), mode);

            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.label(pixel_text("DUNGEON LEARNING", 16.0, color::GOLD));
                    ui.label(vt_text("y = γ·x̂ + β, Σ αᵢ ≤ ∞", 20.0, color::CREAM));
                    ui.label(readable_text("θ ← θ − η·∇L(θ) ≈ 0", 16.0, color::CREAM));
                    ui.label(retro_text("⌊n/2⌋ + 2⁰ + 10⁻⁸ + xₖ", 20.0, color::MUTED));
                    ui.label(body_text("Proportional adaptive body", 16.0, color::CREAM));
                    ui.label(mono_text(
                        "def forward(x): return σ(Wᵀx + b)",
                        14.0,
                        color::CYAN,
                    ));

                    let b1 = pixel_button(ui, "Mulai", color::GREEN_DARK, color::CREAM);
                    assert!(b1.rect.height() >= TOUCH_MIN);
                    let b2 = pixel_button_min48(
                        ui,
                        "Aksi Panjang",
                        color::PANEL_INNER,
                        color::CREAM,
                    );
                    assert!(b2.rect.height() >= TOUCH_MIN);
                    let b3 = pixel_icon_button(
                        ui,
                        UiIcon::Sword,
                        "Serang",
                        color::RED_DARK,
                        color::CREAM,
                    );
                    assert!(b3.rect.height() >= TOUCH_MIN);
                    let c1 = pixel_chip(ui, "Peta", true);
                    assert!(c1.rect.height() >= TOUCH_MIN);
                    let c2 = pixel_icon_chip(ui, UiIcon::Book, "Grimoire", false);
                    assert!(c2.rect.height() >= TOUCH_MIN);
                    let ib = pixel_icon_only_button(
                        ui,
                        UiIcon::SoundOn,
                        "Suara",
                        color::DUNGEON,
                        color::CREAM,
                    );
                    assert!(ib.rect.width() >= TOUCH_MIN && ib.rect.height() >= TOUCH_MIN);
                    sprites::icon_label(ui, UiIcon::Fire, "Streak 7 hari", 20.0, color::GOLD);
                    sprites::icon_pixel_label(ui, UiIcon::Crown, "BOSS", 14.0, color::GOLD);
                    xp_bar(ui, 0.5, "120 / 240 XP");
                    xp_bar(ui, 0.001, "0 / 240 XP");
                });
            });
            out.textures_delta.clear();
        }
    }

    #[test]
    fn epaint_covers_100_percent_of_dungeon_data_json_characters() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();
        let ctx = Context::default();

        // Kumpulkan seluruh karakter non-kontrol dari seluruh JSON aset dungeon-data
        // (termasuk Floor 7 DLC) setelah melewati `sanitize_display_text`.
        let mut all_chars = BTreeSet::new();
        let mut json_file_count = 0usize;
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../dungeon-data/assets");
        fn collect_value_chars(val: &serde_json::Value, out: &mut BTreeSet<char>) {
            match val {
                serde_json::Value::String(s) => {
                    for ch in sanitize_display_text(s).chars() {
                        if !ch.is_control() {
                            out.insert(ch);
                        }
                    }
                }
                serde_json::Value::Array(items) => {
                    for item in items {
                        collect_value_chars(item, out);
                    }
                }
                serde_json::Value::Object(map) => {
                    for v in map.values() {
                        collect_value_chars(v, out);
                    }
                }
                _ => {}
            }
        }
        fn collect_json_chars(
            dir: &std::path::Path,
            out: &mut BTreeSet<char>,
            file_count: &mut usize,
        ) {
            for entry in std::fs::read_dir(dir).expect("read dungeon-data/assets") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    collect_json_chars(&path, out, file_count);
                } else if path.extension().and_then(|s| s.to_str()) == Some("json") {
                    *file_count += 1;
                    let raw = std::fs::read_to_string(&path).expect("read json");
                    for ch in sanitize_display_text(&raw).chars() {
                        if !ch.is_control() {
                            out.insert(ch);
                        }
                    }
                    let parsed: serde_json::Value =
                        serde_json::from_str(&raw).expect("valid json asset");
                    collect_value_chars(&parsed, out);
                }
            }
        }
        collect_json_chars(&assets_dir, &mut all_chars, &mut json_file_count);
        assert!(
            json_file_count >= 15,
            "expected all 15 dungeon-data JSON files (incl. Floor 7 DLC), found {json_file_count}"
        );
        // Tambahkan seluruh karakter matematika/Yunani dari core, prompt, dan DLC.
        for ch in "ΣΔαβγεηθλμσπ←→↔▶▸∇∂∩⌊⌋⌈⌉ᵀᵢ⁰¹²³⁴⁵⁸⁻ⁿ₁₂₃₄ₖ≤≥≠≈×÷·−—–…•°√∞ŷȳ‖∈♂✓✕✗✦↩"
            .chars()
        {
            all_chars.insert(ch);
        }
        assert!(all_chars.len() > 120, "expected full JSON character set");

        // Pastikan seluruh keluarga font di epaint (pada kedua mode ReadingFont)
        // memiliki glif untuk 100% karakter tanpa jatuh ke kotak `□`.
        for mode in [ReadingFont::Comfortable, ReadingFont::Retro] {
            install_theme_with_font(&ctx, mode);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.ctx().fonts_mut(|fonts| {
                    for family in [
                        FontFamily::Name(FONT_PIXEL.into()),
                        FontFamily::Name(FONT_VT.into()),
                        FontFamily::Name(FONT_READABLE.into()),
                        FontFamily::Proportional,
                        FontFamily::Monospace,
                    ] {
                        let font_id = FontId::new(16.0, family.clone());
                        let mut missing = Vec::new();
                        for &ch in &all_chars {
                            if !fonts.has_glyph(&font_id, ch) {
                                missing.push(format!("U+{:04X} ({ch})", ch as u32));
                            }
                        }
                        assert!(
                            missing.is_empty(),
                            "mode {mode:?} family {family:?} missing {} glyphs: {:?}",
                            missing.len(),
                            missing
                        );
                    }
                });
            });
            out.textures_delta.clear();
        }
        // Kembalikan ke default Comfortable.
        ACTIVE_READING_FONT.store(ReadingFont::Comfortable.to_u8(), Ordering::Relaxed);
    }

    #[test]
    fn sanitize_display_text_handles_floor7_dlc_glyphs_and_fast_path() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();

        // Jalur cepat: tidak mengalokasikan bila 5 kode poin bermasalah tidak ada.
        let clean_input = "y = γ·x̂ + β, Σ αᵢ ≤ ∞ (ȳ, π, ‖x‖, ⌈n/2⌉)";
        let borrowed = sanitize_display_text(clean_input);
        assert!(
            matches!(borrowed, Cow::Borrowed(_)),
            "clean text must stay Cow::Borrowed"
        );
        assert!(std::ptr::eq(borrowed.as_ref(), clean_input));

        // 3 lokasi nyata di aset Floor 7 DLC (`dlc.content.json` & `dlc.lessons.json`).
        let lora_formula = "r·(d + k) ≪ d·k";
        let lora_clean = sanitize_display_text(lora_formula);
        assert_eq!(lora_clean.as_ref(), "r·(d + k) << d·k");

        let lora_lesson = "r × (baris + kolom) ≪ baris × kolom";
        assert_eq!(
            sanitize_display_text(lora_lesson).as_ref(),
            "r × (baris + kolom) << baris × kolom"
        );

        let bpe_emoji_vs = "\"🔥🧙\u{200d}♂\u{fe0f}\"";
        let bpe_clean = sanitize_display_text(bpe_emoji_vs);
        assert_eq!(bpe_clean.as_ref(), "\"[Emoji Api+Penyihir]\"");

        let bpe_emoji_no_vs = "🔥🧙\u{200d}♂";
        assert_eq!(
            sanitize_display_text(bpe_emoji_no_vs).as_ref(),
            "[Emoji Api+Penyihir]"
        );

        // Penggantian individual & pembersihan ZWJ/VS-16 terpisah.
        assert_eq!(
            sanitize_display_text("Api 🔥 dan penyihir 🧙\u{200d}\u{fe0f}!").as_ref(),
            "Api [Api] dan penyihir [Penyihir]!"
        );

        // Seluruh 6 pembangun RichText menyaring teks secara transparan.
        assert_eq!(
            pixel_text(lora_formula, 12.0, color::GOLD).text(),
            "r·(d + k) << d·k"
        );
        assert_eq!(
            vt_text(bpe_emoji_vs, 20.0, color::CREAM).text(),
            "\"[Emoji Api+Penyihir]\""
        );
        assert_eq!(
            readable_text(lora_formula, 16.0, color::CREAM).text(),
            "r·(d + k) << d·k"
        );
        assert_eq!(
            retro_text(bpe_emoji_vs, 20.0, color::CREAM).text(),
            "\"[Emoji Api+Penyihir]\""
        );
        assert_eq!(
            body_text(lora_formula, 16.0, color::CREAM).text(),
            "r·(d + k) << d·k"
        );
        assert_eq!(
            mono_text(bpe_emoji_vs, 14.0, color::CYAN).text(),
            "\"[Emoji Api+Penyihir]\""
        );

        // Pastikan 100% karakter keluaran sanitizer tercakup oleh epaint di semua keluarga font.
        let ctx = Context::default();
        for mode in [ReadingFont::Comfortable, ReadingFont::Retro] {
            install_theme_with_font(&ctx, mode);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.ctx().fonts_mut(|fonts| {
                    for family in [
                        FontFamily::Name(FONT_PIXEL.into()),
                        FontFamily::Name(FONT_VT.into()),
                        FontFamily::Name(FONT_READABLE.into()),
                        FontFamily::Proportional,
                        FontFamily::Monospace,
                    ] {
                        let font_id = FontId::new(16.0, family.clone());
                        for sample in [lora_clean.as_ref(), bpe_clean.as_ref()] {
                            for ch in sample.chars() {
                                assert!(
                                    fonts.has_glyph(&font_id, ch),
                                    "mode {mode:?} family {family:?} missing sanitized glyph U+{:04X} ({ch})",
                                    ch as u32
                                );
                            }
                        }
                    }
                });
            });
            out.textures_delta.clear();
        }
        ACTIVE_READING_FONT.store(ReadingFont::Comfortable.to_u8(), Ordering::Relaxed);
    }

    #[test]
    fn pixel_box_cyan_and_purple_render_cleanly() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();
        assert_eq!(PixelBox::Cyan.bg(), Color32::from_rgb(0x12, 0x1e, 0x33));
        assert_eq!(PixelBox::Cyan.border(), color::CYAN);
        assert_eq!(PixelBox::Purple.bg(), Color32::from_rgb(0x21, 0x15, 0x3b));
        assert_eq!(PixelBox::Purple.border(), Color32::from_rgb(0xc0, 0x84, 0xfc));

        let ctx = Context::default();
        install_theme(&ctx);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 780.0),
            )),
            ..Default::default()
        };
        let mut max_right = 0.0_f32;
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                pixel_box(ui, PixelBox::Cyan, |ui| {
                    ui.label(pixel_text("MISI HARIAN", 11.0, color::CYAN));
                    ui.label(vt_text("Selesaikan 1 kuis harian.", 19.0, color::CREAM));
                });
                ui.add_space(8.0);
                pixel_box(ui, PixelBox::Purple, |ui| {
                    ui.label(pixel_text("SAYAP GENAI & AGEN", 11.0, color::PURPLE_LIGHT));
                    ui.label(vt_text("r·(d + k) ≪ d·k — \"🔥🧙\u{200d}♂\u{fe0f}\"", 19.0, color::CREAM));
                });
                max_right = ui.min_rect().right();
            });
        });
        out.textures_delta.clear();
        assert!(
            max_right <= 360.0,
            "Cyan/Purple PixelBox must stay inside 360dp viewport, got {max_right}"
        );
    }

    #[test]
    fn pixel_box_forces_top_down_left_aligned_full_width_even_inside_horizontal() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();
        let ctx = Context::default();
        install_theme(&ctx);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 780.0),
            )),
            ..Default::default()
        };

        let mut layout_is_vertical = false;
        let mut h_align = egui::Align::Center;
        let mut inner_w = 0.0_f32;
        let mut second_below_first = false;
        let mut max_right = 0.0_f32;

        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                // Simulasi kasus terburuk: `pixel_box` dibungkus `ui.horizontal`
                // dan `ui.vertical_centered`.
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    pixel_box(ui, PixelBox::Gold, |ui| {
                        layout_is_vertical = ui.layout().is_vertical();
                        h_align = ui.layout().cross_align();
                        inner_w = ui.available_width();
                        let r1 = ui.label(pixel_text("JUDUL KARTU", 12.0, color::GOLD));
                        let r2 = ui.label(vt_text("Baris kedua di bawah judul.", 20.0, color::CREAM));
                        second_below_first = r2.rect.top() >= r1.rect.bottom();
                    });
                });
                max_right = ui.min_rect().right();
            });
        });
        out.textures_delta.clear();

        assert!(layout_is_vertical, "pixel_box must force top_down layout");
        assert_eq!(
            h_align,
            egui::Align::Min,
            "pixel_box must force Align::Min cross alignment"
        );
        assert!(
            second_below_first,
            "children inside pixel_box must stack vertically, not horizontally"
        );
        assert!(
            (260.0..=340.0).contains(&inner_w),
            "pixel_box should fill available width cleanly, got inner_w={inner_w}"
        );
        assert!(
            max_right <= 360.0,
            "pixel_box must stay within 360dp viewport, got max_right={max_right}"
        );
    }

    #[test]
    fn mobile_modal_clamps_within_safe_bounds_and_preserves_sticky_footer() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();
        let ctx = Context::default();
        install_theme(&ctx);

        for (vp_h, safe_top, safe_bottom) in [(780.0_f32, 32.0_f32, 24.0_f32), (640.0, 28.0, 20.0)] {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(360.0, vp_h),
                )),
                ..Default::default()
            };
            let mut open = true;
            let mut footer_rect = egui::Rect::NOTHING;
            let mut body_ran = false;

            // Jalankan 2 frame agar Area sizing-pass selesai & posisi final stabil.
            for _ in 0..3 {
                let mut out = ctx.run_ui(raw.clone(), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        ui.label("Latar belakang");
                    });
                    show_mobile_modal_with_footer(
                        ui.ctx(),
                        "test_mobile_modal",
                        "Probabilitas dan statistik deskriptif panjang",
                        safe_top,
                        safe_bottom,
                        &mut open,
                        |ui| {
                            body_ran = true;
                            for i in 0..25 {
                                ui.label(vt_text(
                                    &format!("Paragraf konten panjang #{i} untuk menguji gulir vertikal."),
                                    20.0,
                                    color::CREAM,
                                ));
                            }
                        },
                        |ui| {
                            let r = pixel_icon_button_full_width(
                                ui,
                                UiIcon::Play,
                                "Lanjut ke Soal",
                                color::GREEN_DARK,
                                color::CREAM,
                            );
                            footer_rect = r.rect;
                        },
                    );
                });
                out.textures_delta.clear();
            }

            assert!(body_ran);
            assert!(open);
            assert!(
                footer_rect.left() >= 8.0 && footer_rect.right() <= 352.0,
                "footer horizontally out of modal bounds at 360x{vp_h}: {footer_rect:?}"
            );
            assert!(
                footer_rect.bottom() <= vp_h - safe_bottom - 8.0 + 1.0,
                "footer clipped past safe_bottom at 360x{vp_h}: bottom={} limit={}",
                footer_rect.bottom(),
                vp_h - safe_bottom - 8.0
            );
            assert!(
                footer_rect.height() >= TOUCH_MIN,
                "footer CTA must preserve 48dp touch target, got {}",
                footer_rect.height()
            );

            // Uji pula varian tanpa footer (`show_mobile_modal`).
            let mut open_plain = true;
            for _ in 0..2 {
                let mut out = ctx.run_ui(raw.clone(), |ui| {
                    show_mobile_modal(
                        ui.ctx(),
                        "test_plain_modal",
                        "Dialog Ringkas",
                        safe_top,
                        safe_bottom,
                        &mut open_plain,
                        |ui| {
                            ui.label("Isi modal tanpa footer.");
                        },
                    );
                });
                out.textures_delta.clear();
            }
            assert!(open_plain);
        }
    }

    #[test]
    fn colored_bar_sliders_and_pressed_fill_behave_cleanly() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();
        let ctx = Context::default();
        install_theme(&ctx);

        // Pastikan `pressed_fill` tidak pernah memaksa warna hijau pada tombol merah/emas.
        let red_pressed = pressed_fill(color::RED_DARK);
        assert!(red_pressed.r() > red_pressed.g(), "red button pressed fill must stay reddish");
        let gold_pressed = pressed_fill(color::GOLD);
        assert!(gold_pressed.r() > gold_pressed.b(), "gold button pressed fill must stay golden");
        assert_ne!(red_pressed, color::GREEN_DARK);
        assert_ne!(gold_pressed, color::GREEN_DARK);

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 780.0),
            )),
            ..Default::default()
        };
        let mut s64 = 0.5_f64;
        let mut s32 = 0.75_f32;
        let mut r1_rect = egui::Rect::NOTHING;
        let mut r2_rect = egui::Rect::NOTHING;
        let mut id1 = egui::Id::NULL;
        let mut id2 = egui::Id::NULL;

        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                colored_bar(ui, 0.8, color::GREEN, "80%");
                colored_bar(ui, 1.0, color::RED, "FLASH: 4000 / 1024 KB");
                colored_bar(ui, 0.4, color::GOLD, "2/5");
                let r1 = pixel_slider(ui, &mut s64, 0.0..=1.0, Some(0.05));
                let r2 = pixel_slider_f32(ui, &mut s32, 0.0..=1.0, Some(0.05));
                r1_rect = r1.rect;
                r2_rect = r2.rect;
                id1 = r1.id;
                id2 = r2.id;
            });
        });
        out.textures_delta.clear();

        assert_ne!(id1, id2, "stacked pixel sliders must have distinct IDs");
        assert!(
            (36.0..=40.0).contains(&r1_rect.height()),
            "pixel_slider height should be 36..=40 dp, got {}",
            r1_rect.height()
        );
        assert!(
            (36.0..=40.0).contains(&r2_rect.height()),
            "pixel_slider_f32 height should be 36..=40 dp, got {}",
            r2_rect.height()
        );
    }

    #[test]
    fn compact_mobile_modal_centers_vertically_and_clamps_to_max_height() {
        let _guard = FONT_MODE_TEST_LOCK.lock().unwrap();
        let ctx = Context::default();
        install_theme(&ctx);

        // Kasus 1: 360×780 (safe_top=32, safe_bottom=24 -> avail_h=708), max_height=380 -> terpusat di y=204..584.
        let raw_780 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 780.0),
            )),
            ..Default::default()
        };
        let mut open = true;
        let mut body_top = 0.0_f32;
        let mut footer_rect = egui::Rect::NOTHING;
        for _ in 0..3 {
            let mut out = ctx.run_ui(raw_780.clone(), |ui| {
                show_compact_mobile_modal_with_footer(
                    ui.ctx(),
                    "test_compact_levelup",
                    "NAIK LEVEL!",
                    32.0,
                    24.0,
                    380.0,
                    &mut open,
                    |ui| {
                        let r = ui.label(pixel_text("LEVEL 6", 16.0, color::GOLD));
                        body_top = r.rect.top();
                    },
                    |ui| {
                        footer_rect = pixel_icon_button_full_width(
                            ui,
                            UiIcon::Check,
                            "Lanjutkan!",
                            color::GREEN_DARK,
                            color::CREAM,
                        )
                        .rect;
                    },
                );
            });
            out.textures_delta.clear();
        }
        assert!(open);
        // Sheet 380dp terpusat pada [40..748] -> top=204, bottom=584.
        assert!(
            (250.0..=310.0).contains(&body_top),
            "compact modal body should sit inside vertically centered 380dp sheet, got body_top={body_top}"
        );
        assert!(
            (540.0..=586.0).contains(&footer_rect.bottom()),
            "compact modal footer should align to bottom of centered 380dp sheet (~584), got {:?}",
            footer_rect
        );
        assert!(footer_rect.height() >= TOUCH_MIN);

        // Kasus 2: 360×640 dengan IME terbuka (safe_bottom=300 -> avail_h=296 < max_height=460) -> dijepit ke avail_h.
        let raw_ime = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(360.0, 640.0),
            )),
            ..Default::default()
        };
        let mut open_ime = true;
        let mut ime_footer_rect = egui::Rect::NOTHING;
        for _ in 0..3 {
            let mut out = ctx.run_ui(raw_ime.clone(), |ui| {
                show_compact_mobile_modal_with_footer(
                    ui.ctx(),
                    "test_compact_ime",
                    "KONFIRMASI IMPOR SAVE",
                    28.0,
                    300.0,
                    460.0,
                    &mut open_ime,
                    |ui| {
                        ui.label("Ringkasan impor.");
                    },
                    |ui| {
                        ime_footer_rect = pixel_icon_button_full_width(
                            ui,
                            UiIcon::Check,
                            "Impor",
                            color::GREEN_DARK,
                            color::CREAM,
                        )
                        .rect;
                    },
                );
            });
            out.textures_delta.clear();
        }
        assert!(open_ime);
        assert!(
            ime_footer_rect.bottom() <= 640.0 - 300.0 - 8.0 + 1.0,
            "compact modal must clamp above IME safe_bottom, got bottom={}",
            ime_footer_rect.bottom()
        );
    }
}
