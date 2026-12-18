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
    /// `#fb923c` (aksen oranye Lantai 5, dari DungeonMap v2)
    pub const ORANGE: Color32 = Color32::from_rgb(0xfb, 0x92, 0x3c);
    /// Varian latar pixel-box gold `#241b2f`
    pub const GOLD_BOX_BG: Color32 = Color32::from_rgb(0x24, 0x1b, 0x2f);
    /// Varian latar pixel-box red `#291324`
    pub const RED_BOX_BG: Color32 = Color32::from_rgb(0x29, 0x13, 0x24);
    /// Varian latar pixel-box green `#132924`
    pub const GREEN_BOX_BG: Color32 = Color32::from_rgb(0x13, 0x29, 0x24);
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
                bg_fill: color::GREEN_DARK,
                weak_bg_fill: color::GREEN_DARK,
                bg_stroke: Stroke::new(2.0, color::GREEN),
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

/// Teks judul piksel (`PressStart2P` + fallback PlusJakartaSans & DejaVuSansMono).
pub fn pixel_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Name(FONT_PIXEL.into())))
        .color(color)
}

/// Teks isi utama (mengikuti `ReadingFont` aktif agar seluruh layar otomatis
/// mendukung toggle Comfortable/Retro; ukuran `size` memakai skala VT323 v2
/// 18–26 pt dan otomatis dinormalisasi ke dp nyaman saat `Comfortable`).
pub fn vt_text(text: &str, size: f32, color: Color32) -> RichText {
    match current_reading_font() {
        ReadingFont::Comfortable => RichText::new(text)
            .font(FontId::new(
                snap_half_pt(size * VT_TO_READABLE_SCALE).max(11.0),
                FontFamily::Name(FONT_READABLE.into()),
            ))
            .color(color),
        ReadingFont::Retro => RichText::new(text)
            .font(FontId::new(size, FontFamily::Name(FONT_VT.into())))
            .color(color),
    }
}

/// Teks baca nyaman (`PlusJakartaSans` + fallback matematika), ukuran langsung dalam dp.
pub fn readable_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text)
        .font(FontId::new(size, FontFamily::Name(FONT_READABLE.into())))
        .color(color)
}

/// Teks retro eksplisit (`VT323` + fallback PlusJakartaSans & matematika), selalu
/// memakai VT323 terlepas dari `ReadingFont`.
pub fn retro_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text)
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
    RichText::new(text)
        .font(FontId::new(effective, FontFamily::Proportional))
        .color(color)
}

/// Teks monospace (`DejaVuSansMono` + fallback) untuk blok kode Python/PyTorch
/// dan rumus sejajar.
pub fn mono_text(text: &str, size: f32, color: Color32) -> RichText {
    RichText::new(text)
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

/// Varian kotak piksel (`.pixel-box` + varian gold/red/green di pixel.css).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelBox {
    /// `.pixel-box`: panel `#1f193d`, border `#5c4e99`.
    Normal,
    /// `.pixel-box-gold`: bg `#241b2f`, border emas.
    Gold,
    /// `.pixel-box-red`: bg `#291324`, border merah.
    Red,
    /// `.pixel-box-green`: bg `#132924`, border hijau.
    Green,
}

impl PixelBox {
    fn bg(self) -> Color32 {
        match self {
            PixelBox::Normal => color::PANEL,
            PixelBox::Gold => color::GOLD_BOX_BG,
            PixelBox::Red => color::RED_BOX_BG,
            PixelBox::Green => color::GREEN_BOX_BG,
        }
    }

    fn border(self) -> Color32 {
        match self {
            PixelBox::Normal => color::BORDER_LIGHT,
            PixelBox::Gold => color::GOLD,
            PixelBox::Red => color::RED,
            PixelBox::Green => color::GREEN,
        }
    }
}

/// Gambar kotak piksel (border 3px + bayangan berundak khas v2) di
/// sekeliling `content`. Dipakai untuk semua panel/kartu.
/// Mengembalikan respons area konten.
pub fn pixel_box<R>(ui: &mut Ui, variant: PixelBox, add_contents: impl FnOnce(&mut Ui) -> R) -> R {
    let outer_stroke = Stroke::new(3.0, variant.border());
    let shadow = 4i8;
    egui::Frame::default()
        .fill(variant.bg())
        .stroke(outer_stroke)
        .inner_margin(egui::Margin::same(10))
        .outer_margin(egui::Margin {
            left: shadow,
            right: shadow,
            top: shadow,
            bottom: shadow,
        })
        .show(ui, |ui| {
            // Sorot dalam (inset 3px #3a306e) + bayangan gelap bawah:
            // digambar sebagai frame dalam tipis di atas latar.
            egui::Frame::default()
                .fill(variant.bg())
                .stroke(Stroke::new(1.0, color::PANEL_LIGHT))
                .inner_margin(egui::Margin::same(2))
                .show(ui, add_contents)
                .inner
        })
        .inner
}

#[inline]
fn paint_pixel_button_shadow(ui: &Ui, rect: egui::Rect) {
    ui.painter().rect_filled(
        egui::Rect::from_min_max(
            egui::pos2(rect.left() + 2.0, rect.bottom()),
            egui::pos2(rect.right() + 2.0, rect.bottom() + 4.0),
        ),
        0.0,
        color::BORDER_DARK,
    );
}

#[inline]
fn brighten_fill(c: Color32, delta: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(
        c.r().saturating_add(delta),
        c.g().saturating_add(delta),
        c.b().saturating_add(delta),
        c.a(),
    )
}

/// Tombol piksel (`.pixel-btn`): border 2px krem + bayangan 4px gelap,
/// target sentuh minimum 48×48 dp (`TOUCH_MIN`). `bg` = warna latar tombol,
/// `fg` = warna teks.
pub fn pixel_button(ui: &mut Ui, label: &str, bg: Color32, fg: Color32) -> egui::Response {
    let text = vt_text(label, 22.0, fg);
    let button = egui::Button::new(text)
        .fill(bg)
        .stroke(Stroke::new(2.0, color::CREAM))
        .min_size(egui::vec2(TOUCH_MIN, TOUCH_MIN));
    let resp = ui.add(button);
    paint_pixel_button_shadow(ui, resp.rect);
    resp
}

/// Tombol piksel ramah sentuh seluler (≥ 48×48 dp) dengan bungkus teks otomatis
/// agar label panjang tidak meluber di layar potret 360 dp.
pub fn pixel_button_min48(ui: &mut Ui, label: &str, bg: Color32, fg: Color32) -> egui::Response {
    let text = vt_text(label, 21.0, fg);
    let button = egui::Button::new(text)
        .fill(bg)
        .stroke(Stroke::new(2.0, color::CREAM))
        .wrap()
        .min_size(egui::vec2(TOUCH_MIN, TOUCH_MIN));
    let resp = ui.add(button);
    paint_pixel_button_shadow(ui, resp.rect);
    resp
}

/// Tombol piksel lebar penuh (`available_width() × ≥ 48 dp`) dengan bungkus teks,
/// ideal untuk pilihan jawaban kuis dan aksi utama di layar potret.
pub fn pixel_button_full_width(
    ui: &mut Ui,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> egui::Response {
    let width = ui.available_width().max(TOUCH_MIN);
    let text = vt_text(label, 21.0, fg);
    let button = egui::Button::new(text)
        .fill(bg)
        .stroke(Stroke::new(2.0, color::CREAM))
        .wrap()
        .min_size(egui::vec2(width, TOUCH_MIN));
    let resp = ui.add(button);
    paint_pixel_button_shadow(ui, resp.rect);
    resp
}

/// Tombol piksel kecil (mis. chip navigasi): tetap ≥ 48×48 dp target sentuhnya.
pub fn pixel_chip(ui: &mut Ui, label: &str, active: bool) -> egui::Response {
    let (bg, fg) = if active {
        (color::GREEN, color::ABYSS)
    } else {
        (color::DUNGEON, color::CREAM)
    };
    let text = vt_text(label, 20.0, fg);
    ui.add(
        egui::Button::new(text)
            .fill(bg)
            .stroke(Stroke::new(
                2.0,
                if active {
                    color::CREAM
                } else {
                    color::BORDER_LIGHT
                },
            ))
            .min_size(egui::vec2(TOUCH_MIN, TOUCH_MIN)),
    )
}

#[allow(clippy::too_many_arguments)]
fn render_icon_button_internal(
    ui: &mut Ui,
    icon: UiIcon,
    label: &str,
    bg: Color32,
    fg: Color32,
    border: Color32,
    hover_border: Color32,
    draw_shadow: bool,
    full_width: bool,
    vt_size: f32,
) -> egui::Response {
    let icon_size = 16.0;
    let pad_x = 12.0;
    let pad_y = 10.0;
    let gap = if label.is_empty() { 0.0 } else { 8.0 };
    let avail_w = ui.available_width().max(TOUCH_MIN);
    let max_text_w = (avail_w - pad_x * 2.0 - icon_size - gap).max(32.0);

    let font_id = active_button_font_id(vt_size);
    let galley = ui
        .painter()
        .layout(label.to_owned(), font_id, fg, max_text_w);

    let content_w = icon_size + gap + galley.size().x;
    let desired_w = if full_width {
        avail_w
    } else {
        (pad_x * 2.0 + content_w).max(TOUCH_MIN).min(avail_w)
    };
    let desired_h = (pad_y * 2.0 + galley.size().y.max(icon_size)).max(TOUCH_MIN);

    let (rect, resp) = ui.allocate_exact_size(egui::vec2(desired_w, desired_h), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.is_pointer_button_down_on() {
            color::GREEN_DARK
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

        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, fill);
        painter.rect_stroke(rect, 0.0, Stroke::new(2.0, stroke_color), egui::StrokeKind::Inside);
        if draw_shadow {
            paint_pixel_button_shadow(ui, rect);
        }

        let start_x = if full_width {
            rect.left() + pad_x
        } else {
            (rect.center().x - content_w * 0.5).max(rect.left() + pad_x)
        };
        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(start_x + icon_size * 0.5, rect.center().y),
            egui::vec2(icon_size, icon_size),
        );
        sprites::draw_ui_icon(painter, icon_rect, icon, fg);

        if !label.is_empty() {
            let text_pos = egui::pos2(
                icon_rect.right() + gap,
                rect.center().y - galley.size().y * 0.5,
            );
            painter.galley(text_pos, galley, fg);
        }
    }
    resp
}

/// Tombol piksel ≥ 48 dp dengan ikon pixel-art 8×8 (`UiIcon`) di kiri label.
pub fn pixel_icon_button(
    ui: &mut Ui,
    icon: UiIcon,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> egui::Response {
    render_icon_button_internal(
        ui,
        icon,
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

/// Tombol piksel lebar penuh (`available_width() × ≥ 48 dp`) dengan ikon 8×8.
pub fn pixel_icon_button_full_width(
    ui: &mut Ui,
    icon: UiIcon,
    label: &str,
    bg: Color32,
    fg: Color32,
) -> egui::Response {
    render_icon_button_internal(
        ui,
        icon,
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
    render_icon_button_internal(
        ui,
        icon,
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

/// Tombol ikon persegi 48×48 dp (mis. tombol audio/menu/kembali di bilah atas).
pub fn pixel_icon_only_button(
    ui: &mut Ui,
    icon: UiIcon,
    tooltip: &str,
    bg: Color32,
    icon_color: Color32,
) -> egui::Response {
    let resp = render_icon_button_internal(
        ui,
        icon,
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
        resp.on_hover_text(tooltip)
    }
}

/// Bilah progres gaya XP v2: latar gelap + isi hijau bergaris.
pub fn xp_bar(ui: &mut Ui, fraction: f32, label: &str) {
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 20.0), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 0.0, color::ABYSS);
    painter.rect_stroke(
        rect,
        0.0,
        Stroke::new(2.0, color::BORDER_LIGHT),
        egui::StrokeKind::Outside,
    );
    let fill_w = (rect.width() * fraction.clamp(0.0, 1.0)).max(0.0);
    if fill_w > 4.0 {
        let fill = egui::Rect::from_min_size(
            rect.min + egui::vec2(2.0, 2.0),
            egui::vec2((fill_w - 4.0).max(0.0), (rect.height() - 4.0).max(0.0)),
        );
        painter.rect_filled(fill, 0.0, color::GREEN);
        // Garis terang shimmer (statis; animasi mengikuti reduce-motion di v2).
        painter.rect_filled(
            egui::Rect::from_min_size(
                fill.min,
                egui::vec2((fill_w * 0.25).min(24.0).min(fill.width()), fill.height()),
            ),
            0.0,
            Color32::from_rgb(0x6e, 0xf2, 0x91),
        );
    }
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::new(13.0, FontFamily::Name(FONT_PIXEL.into())),
        color::CREAM,
    );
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

        // Kumpulkan seluruh karakter non-kontrol dari seluruh JSON aset dungeon-data.
        let mut all_chars = BTreeSet::new();
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../dungeon-data/assets");
        fn collect_json_chars(dir: &std::path::Path, out: &mut BTreeSet<char>) {
            for entry in std::fs::read_dir(dir).expect("read dungeon-data/assets") {
                let path = entry.expect("dir entry").path();
                if path.is_dir() {
                    collect_json_chars(&path, out);
                } else if path.extension().and_then(|s| s.to_str()) == Some("json") {
                    let raw = std::fs::read_to_string(&path).expect("read json");
                    for ch in raw.chars() {
                        if !ch.is_control() {
                            out.insert(ch);
                        }
                    }
                }
            }
        }
        collect_json_chars(&assets_dir, &mut all_chars);
        // Tambahkan seluruh karakter matematika/Yunani dari core & prompt.
        for ch in "ΣΔαβγεηθλμσ←→↔▶▸∇∂∩⌊⌋ᵀᵢ⁰¹²³⁴⁸⁻ⁿ₂ₖ≤≥≠≈×÷·−—–…•°√∞ŷ✓✕✗✦↩".chars() {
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
}
