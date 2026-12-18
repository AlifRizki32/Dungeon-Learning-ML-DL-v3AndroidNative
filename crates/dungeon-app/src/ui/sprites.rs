//! Sprite piksel (pengganti `PixelSprites.tsx` v2) + ikon UI prosedural 8×8.
//!
//! v2 menggambar sprite sebagai SVG piksel (1969 baris). Di egui,
//! sprite digambar sebagai bitmap 8x8 dari kotak-kotak berwarna —
//! gaya yang sama (pixel-art tajam, tanpa anti-alias), jauh lebih
//! ringan. Setiap sprite adalah 8 baris × 8 kolom karakter:
//! `.` transparan, `#` warna utama, `d` gelap, `l` terang,
//! `e` mata gelap, `g` emas, `r` merah, `w` krem, `c` cyan, `p` ungu terang.
//!
//! Selain sprite entitas/item, modul ini menyediakan `UiIcon` (37 ikon
//! pixel-art 8×8) agar seluruh layar & dialog bebas dari emoji Unicode
//! yang berisiko tampil sebagai kotak hilang (`□`).

use egui::{Color32, Painter, Rect, Vec2};

use crate::ui::theme::{self, color};

/// Satu sprite 8x8.
pub struct Sprite {
    pub rows: [&'static str; 8],
}

#[inline]
fn shade_color(c: Color32, factor: f32) -> Color32 {
    let scale = |v: u8| -> u8 { ((v as f32) * factor).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(scale(c.r()), scale(c.g()), scale(c.b()), c.a())
}

fn draw_sprite(painter: &Painter, rect: Rect, sprite: &Sprite, main: Color32) {
    let cell = rect.width() / 8.0;
    let dark = shade_color(main, 0.55);
    let light = shade_color(main, 1.35);
    for (y, row) in sprite.rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let c = match ch {
                '#' => Some(main),
                'd' => Some(dark),
                'l' => Some(light),
                'e' => Some(color::BORDER_DARK),
                'g' => Some(color::GOLD),
                'r' => Some(color::RED),
                'w' => Some(color::CREAM),
                'c' => Some(color::CYAN),
                'p' => Some(color::PURPLE_LIGHT),
                _ => None,
            };
            if let Some(c) = c {
                let min = rect.min + Vec2::new(x as f32 * cell, y as f32 * cell);
                painter.rect_filled(Rect::from_min_size(min, Vec2::splat(cell)), 0.0, c);
            }
        }
    }
}

/// Gambar sprite di `rect` (persegi). `main` = warna utama sprite.
pub fn draw(painter: &Painter, rect: Rect, sprite: &Sprite, main: Color32) {
    let size = rect.width().min(rect.height());
    let square = Rect::from_center_size(rect.center(), Vec2::splat(size));
    draw_sprite(painter, square, sprite, main);
}

/// Alokasikan area persegi `size` di `ui` lalu gambar sprite di sana.
pub fn show(ui: &mut egui::Ui, sprite: &Sprite, main: Color32, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    draw(ui.painter(), rect, sprite, main);
}

/// Wajah avatar 8x8 (topi/helm berbeda per kelas lewat warna utama).
pub const AVATAR: Sprite = Sprite {
    rows: [
        ".######.",
        "#llllll#",
        "#l####l#",
        "#le##el#",
        "#l####l#",
        ".#d##d#.",
        "..####..",
        ".#d##d#.",
    ],
};

/// Slime Angka (monster Lantai 1).
pub const SLIME: Sprite = Sprite {
    rows: [
        "...##...",
        "..####..",
        ".######.",
        ".#e##e#.",
        "########",
        "#d####d#",
        "########",
        ".##..##.",
    ],
};

/// Golem Pohon (monster Lantai 2).
pub const GOLEM: Sprite = Sprite {
    rows: [
        ".######.",
        ".#l##l#.",
        ".######.",
        "..#ee#..",
        ".######.",
        "#d#dd#d#",
        ".######.",
        ".##..##.",
    ],
};

/// Hydra Neural (monster Lantai 3): tiga kepala.
pub const HYDRA: Sprite = Sprite {
    rows: [
        "#.#..#.#",
        "###..###",
        ".#e##e#.",
        "..####..",
        ".######.",
        "#d#dd#d#",
        ".######.",
        "..#..#..",
    ],
};

/// Mecha-Bot IoT (monster Lantai 4).
pub const MECHABOT: Sprite = Sprite {
    rows: [
        ".#l##l#.",
        ".######.",
        ".#e##e#.",
        ".#g##g#.",
        ".######.",
        "..#dd#..",
        ".#l##l#.",
        "...##...",
    ],
};

/// Raja Deadline (monster Lantai 5): jam + mahkota.
pub const DEADLINE: Sprite = Sprite {
    rows: [
        ".g.g.g..",
        ".######.",
        ".#e##e#.",
        ".######.",
        ".##rr##.",
        "..####..",
        ".#d##d#.",
        "..#..#..",
    ],
};

/// Ilusionis GenAI (monster Lantai 7 DLC & Bos 7 Ilusionis Halusinasi Agung):
/// mahkota prisma, topeng cermin bermata cyan/ungu, inti kristal, ekor etereal.
pub const ILLUSIONIST: Sprite = Sprite {
    rows: [
        "..pggp..",
        ".p####p.",
        "#eceepe#",
        "#p#ww#p#",
        ".d#cc#d.",
        ".d####d.",
        "#d.##.d#",
        "c..pp..c",
    ],
};

/// Pintu dungeon.
pub const DOOR: Sprite = Sprite {
    rows: [
        "..####..",
        ".#l##l#.",
        ".#l##l#.",
        ".#e##e#.",
        ".#l##l#.",
        ".#l##l#.",
        ".#l##l#.",
        ".######.",
    ],
};

/// Pedang piksel.
pub const SWORD: Sprite = Sprite {
    rows: [
        "......#w",
        ".....#w#",
        "....#w#.",
        "...#w#..",
        "..#w#...",
        ".#d#....",
        "..##....",
        ".#d#....",
    ],
};

/// Gembok.
pub const LOCK: Sprite = Sprite {
    rows: [
        "...##...",
        "..#..#..",
        "..#..#..",
        ".######.",
        ".#e##e#.",
        ".#l##l#.",
        ".######.",
        "........",
    ],
};

/// Hati (diisi `filled=true`, kosong = garis luar saja).
pub const HEART: Sprite = Sprite {
    rows: [
        ".##..##.",
        "########",
        "########",
        ".######.",
        "..####..",
        "...##...",
        "........",
        "........",
    ],
};

/// Bintang (badge/relic).
pub const STAR: Sprite = Sprite {
    rows: [
        "...##...",
        "...##...",
        "########",
        ".######.",
        "..####..",
        ".#g##g#.",
        "........",
        "........",
    ],
};

/// Ramuan (potion).
pub const POTION: Sprite = Sprite {
    rows: [
        "...##...",
        "...##...",
        "..####..",
        ".#rrrr#.",
        ".#rrrr#.",
        ".#rrrr#.",
        "..####..",
        "........",
    ],
};

/// Relik (permata).
pub const RELIC: Sprite = Sprite {
    rows: [
        "...##...",
        "..#gg#..",
        ".#gggg#.",
        "#gggggg#",
        ".#gggg#.",
        "..#gg#..",
        "...##...",
        "........",
    ],
};

/// Gulungan (scroll).
pub const SCROLL: Sprite = Sprite {
    rows: [
        ".######.",
        ".#wwww#.",
        ".#w##w#.",
        ".#wwww#.",
        ".#w##w#.",
        ".#wwww#.",
        ".######.",
        "........",
    ],
};

/// Buku mantra (grimoire).
pub const BOOK: Sprite = Sprite {
    rows: [
        ".######.",
        ".#g##g#.",
        ".#g##g#.",
        ".######.",
        ".#w##w#.",
        ".#w##w#.",
        ".######.",
        "........",
    ],
};

/// Sprite monster berdasarkan `monster_type` roadmap
/// (`slime`/`golem`/`hydra`/`mechabot`/`deadline`/`illusionist`, atau `boss-*`).
pub fn monster_sprite(monster_type: &str) -> &'static Sprite {
    match monster_type {
        "slime" | "boss-slime" | "boss-1" => &SLIME,
        "golem" | "boss-golem" | "boss-2" => &GOLEM,
        "hydra" | "boss-hydra" | "boss-3" => &HYDRA,
        "mechabot" | "boss-mechabot" | "boss-4" => &MECHABOT,
        "deadline" | "boss-deadline" | "boss-5" => &DEADLINE,
        "illusionist" | "boss-illusionist" | "boss-7" => &ILLUSIONIST,
        _ => &SLIME,
    }
}

/// Sprite monster bawaan berdasarkan `floor_id` (Lantai 1–5 inti + Lantai 7 DLC).
pub fn monster_sprite_for_floor(floor_id: u32) -> &'static Sprite {
    match floor_id {
        1 => &SLIME,
        2 => &GOLEM,
        3 => &HYDRA,
        4 => &MECHABOT,
        5 => &DEADLINE,
        7 => &ILLUSIONIST,
        _ => &SLIME,
    }
}

/// Warna utama avatar berdasarkan id (`alchemist`/`knight`/`ranger`/`tinker`).
/// Diambil dari `AVATARS` roadmap; fallback ungu bila id tidak dikenal.
pub fn avatar_color(avatar_id: &str) -> Color32 {
    match avatar_id {
        "alchemist" => color::PURPLE,
        "knight" => color::GREEN,
        "ranger" => color::CYAN,
        "tinker" => color::GOLD,
        _ => color::PURPLE,
    }
}

/// Parse warna hex `#rrggbb` dari roadmap menjadi `Color32`.
/// Bila gagal, kembalikan krem.
pub fn parse_hex(hex: &str) -> Color32 {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&h[0..2], 16),
            u8::from_str_radix(&h[2..4], 16),
            u8::from_str_radix(&h[4..6], 16),
        ) {
            return Color32::from_rgb(r, g, b);
        }
    }
    color::CREAM
}

/// Gambar avatar (wajah) di `ui` dengan ukuran `size`.
pub fn show_avatar(ui: &mut egui::Ui, avatar_id: &str, size: f32) {
    show(ui, &AVATAR, avatar_color(avatar_id), size);
}

/// Gambar avatar di painter dalam `rect`.
pub fn draw_avatar(painter: &Painter, rect: Rect, avatar_id: &str) {
    draw(painter, rect, &AVATAR, avatar_color(avatar_id));
}

/// Gambar hati (terisi/kosong) di `ui`.
pub fn show_heart(ui: &mut egui::Ui, filled: bool, size: f32) {
    let c = if filled { color::RED } else { color::BORDER_LIGHT };
    show(ui, &HEART, c, size);
}

/// Posisi pemain di peta (panah/penanda): kotak hijau + teks "POSISI"
/// digambar pemanggil; sprite ini panah kecil.
pub const MARKER: Sprite = Sprite {
    rows: [
        "...##...",
        "..####..",
        ".######.",
        "########",
        "...##...",
        "...##...",
        "...##...",
        "........",
    ],
};

// =========================================================================
// Ikon UI Prosedural 8×8 (pengganti seluruh emoji Unicode di UI)
// =========================================================================

/// Ikon UI pixel-art 8×8 untuk menggantikan seluruh simbol emoji Unicode
/// (`⚔ 🔒 🔥 ✓ ✕ 👑 📖 📜 🔄 🧪 🥋 🎓 👁 💪 🗑 ✦ ↩ ⏸ ⏹ ▸ ＋ 😕 🤔 😊`, dll.)
/// supaya rendering 100% tajam dan bebas kotak hilang (`□`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiIcon {
    Sword,
    Lock,
    Fire,
    Check,
    Cross,
    Crown,
    Book,
    Scroll,
    Refresh,
    Flask,
    Dojo,
    GradCap,
    Eye,
    Muscle,
    Trash,
    Sparkle,
    Back,
    Pause,
    Stop,
    Play,
    Menu,
    SoundOn,
    SoundOff,
    Music,
    Shield,
    Trophy,
    Campfire,
    Portal3D,
    /// Tambahan untuk tombol tambah sesi (`＋`) di Camp.
    Plus,
    /// Rating review `Lupa` (`😕`).
    MoodSad,
    /// Rating review `Ragu` (`🤔`).
    MoodUnsure,
    /// Rating review `Ingat` (`😊`).
    MoodHappy,
    /// Lensa Eliminasi (kaca pembesar untuk eliminasi opsi salah).
    Lens,
    /// Ikon kutu piksel untuk latihan `spotTheBug`.
    Bug,
    /// Target / daftar misi untuk Daily Micro-Quests.
    Quest,
    /// Ikon unduh / ekspor untuk Jurnal Markdown.
    ExportMd,
    /// Sayap / kilau neural untuk Lantai 7 DLC "Sayap GenAI & Agen".
    Dlc,
}

impl UiIcon {
    /// Daftar lengkap seluruh varian `UiIcon` (untuk pengujian otomatis).
    pub const ALL: &'static [UiIcon] = &[
        UiIcon::Sword,
        UiIcon::Lock,
        UiIcon::Fire,
        UiIcon::Check,
        UiIcon::Cross,
        UiIcon::Crown,
        UiIcon::Book,
        UiIcon::Scroll,
        UiIcon::Refresh,
        UiIcon::Flask,
        UiIcon::Dojo,
        UiIcon::GradCap,
        UiIcon::Eye,
        UiIcon::Muscle,
        UiIcon::Trash,
        UiIcon::Sparkle,
        UiIcon::Back,
        UiIcon::Pause,
        UiIcon::Stop,
        UiIcon::Play,
        UiIcon::Menu,
        UiIcon::SoundOn,
        UiIcon::SoundOff,
        UiIcon::Music,
        UiIcon::Shield,
        UiIcon::Trophy,
        UiIcon::Campfire,
        UiIcon::Portal3D,
        UiIcon::Plus,
        UiIcon::MoodSad,
        UiIcon::MoodUnsure,
        UiIcon::MoodHappy,
        UiIcon::Lens,
        UiIcon::Bug,
        UiIcon::Quest,
        UiIcon::ExportMd,
        UiIcon::Dlc,
    ];
}

const ICON_SWORD: Sprite = Sprite {
    rows: [
        "......##",
        ".....###",
        "....###.",
        ".#.###..",
        "..###...",
        "..##.#..",
        ".#d.....",
        "##......",
    ],
};

const ICON_LOCK: Sprite = Sprite {
    rows: [
        "..####..",
        ".#....#.",
        ".#....#.",
        "########",
        "###..###",
        "###..###",
        "########",
        ".######.",
    ],
};

const ICON_FIRE: Sprite = Sprite {
    rows: [
        "....#...",
        "...##...",
        "..###.#.",
        ".##ll##.",
        "##llll##",
        "##l##l##",
        ".######.",
        "..####..",
    ],
};

const ICON_CHECK: Sprite = Sprite {
    rows: [
        "........",
        ".......#",
        "......##",
        ".#...##.",
        ".##.##..",
        "..###...",
        "...#....",
        "........",
    ],
};

const ICON_CROSS: Sprite = Sprite {
    rows: [
        "........",
        ".#....#.",
        ".##..##.",
        "..####..",
        "..####..",
        ".##..##.",
        ".#....#.",
        "........",
    ],
};

const ICON_CROWN: Sprite = Sprite {
    rows: [
        "........",
        "#..##..#",
        "##.##.##",
        "########",
        "########",
        "#d#d#d#d",
        "########",
        "........",
    ],
};

const ICON_BOOK: Sprite = Sprite {
    rows: [
        ".######.",
        "##l###l#",
        "##l###l#",
        "##l###l#",
        "##l###l#",
        "##dddd##",
        ".######.",
        "........",
    ],
};

const ICON_SCROLL: Sprite = Sprite {
    rows: [
        ".######.",
        "##llll##",
        ".#l##l#.",
        ".#llll#.",
        ".#l##l#.",
        ".#llll#.",
        "##dddd##",
        ".######.",
    ],
};

const ICON_REFRESH: Sprite = Sprite {
    rows: [
        "..####..",
        ".#...###",
        "#.....##",
        "#.......",
        ".......#",
        "##.....#",
        "###...#.",
        "..####..",
    ],
};

const ICON_FLASK: Sprite = Sprite {
    rows: [
        "..####..",
        "...##...",
        "...##...",
        "..####..",
        ".#llll#.",
        "########",
        "########",
        ".######.",
    ],
};

const ICON_DOJO: Sprite = Sprite {
    rows: [
        "########",
        ".######.",
        "..#..#..",
        ".######.",
        "..#..#..",
        "..#..#..",
        "..#..#..",
        ".##..##.",
    ],
};

const ICON_GRAD_CAP: Sprite = Sprite {
    rows: [
        "...##...",
        "..####..",
        "########",
        ".#.##.#.",
        ".#.####.",
        ".#......",
        ".#......",
        "........",
    ],
};

const ICON_EYE: Sprite = Sprite {
    rows: [
        "........",
        "..####..",
        ".#....#.",
        "#..##..#",
        "#..##..#",
        ".#....#.",
        "..####..",
        "........",
    ],
};

const ICON_MUSCLE: Sprite = Sprite {
    rows: [
        "..###...",
        ".###....",
        ".##.....",
        ".##.###.",
        ".#######",
        ".#######",
        "..#####.",
        "........",
    ],
};

const ICON_TRASH: Sprite = Sprite {
    rows: [
        "..####..",
        "########",
        ".#....#.",
        ".#.##.#.",
        ".#.##.#.",
        ".#.##.#.",
        ".#....#.",
        "..####..",
    ],
};

const ICON_SPARKLE: Sprite = Sprite {
    rows: [
        "...##...",
        "...##...",
        "..####..",
        "########",
        "########",
        "..####..",
        "...##...",
        "...##...",
    ],
};

const ICON_BACK: Sprite = Sprite {
    rows: [
        "..#.....",
        ".###....",
        "######..",
        ".###..#.",
        "..#...#.",
        "......#.",
        "..#####.",
        "........",
    ],
};

const ICON_PAUSE: Sprite = Sprite {
    rows: [
        "........",
        ".##..##.",
        ".##..##.",
        ".##..##.",
        ".##..##.",
        ".##..##.",
        ".##..##.",
        "........",
    ],
};

const ICON_STOP: Sprite = Sprite {
    rows: [
        "........",
        ".######.",
        ".######.",
        ".######.",
        ".######.",
        ".######.",
        ".######.",
        "........",
    ],
};

const ICON_PLAY: Sprite = Sprite {
    rows: [
        ".#......",
        ".###....",
        ".#####..",
        ".#######",
        ".#######",
        ".#####..",
        ".###....",
        ".#......",
    ],
};

const ICON_MENU: Sprite = Sprite {
    rows: [
        "........",
        ".######.",
        "........",
        ".######.",
        "........",
        ".######.",
        "........",
        "........",
    ],
};

const ICON_SOUND_ON: Sprite = Sprite {
    rows: [
        "...#..#.",
        "..##...#",
        "####.#.#",
        "####.#.#",
        "####.#.#",
        "..##...#",
        "...#..#.",
        "........",
    ],
};

const ICON_SOUND_OFF: Sprite = Sprite {
    rows: [
        "...#....",
        "..##....",
        "####.#.#",
        "####..#.",
        "####.#.#",
        "..##....",
        "...#....",
        "........",
    ],
};

const ICON_MUSIC: Sprite = Sprite {
    rows: [
        "..######",
        "..#....#",
        "..#....#",
        "..#....#",
        "###..###",
        "###..###",
        ".#....#.",
        "........",
    ],
};

const ICON_SHIELD: Sprite = Sprite {
    rows: [
        ".######.",
        "########",
        "##l##l##",
        "########",
        ".######.",
        "..####..",
        "...##...",
        "........",
    ],
};

const ICON_TROPHY: Sprite = Sprite {
    rows: [
        ".######.",
        "########",
        "#.####.#",
        "..####..",
        "...##...",
        "...##...",
        "..####..",
        ".######.",
    ],
};

const ICON_CAMPFIRE: Sprite = Sprite {
    rows: [
        "...##...",
        "..####..",
        ".##ll##.",
        ".######.",
        "..####..",
        "#d....d#",
        ".dddddd.",
        "#d....d#",
    ],
};

const ICON_PORTAL_3D: Sprite = Sprite {
    rows: [
        "..####..",
        ".#....#.",
        "########",
        "#..##..#",
        "#..##..#",
        "#.#..#.#",
        ".#....#.",
        "..####..",
    ],
};

const ICON_PLUS: Sprite = Sprite {
    rows: [
        "........",
        "...##...",
        "...##...",
        ".######.",
        ".######.",
        "...##...",
        "...##...",
        "........",
    ],
};

const ICON_MOOD_SAD: Sprite = Sprite {
    rows: [
        "..####..",
        ".#....#.",
        "#.#..#.#",
        "#......#",
        "#..##..#",
        "#.#..#.#",
        ".#....#.",
        "..####..",
    ],
};

const ICON_MOOD_UNSURE: Sprite = Sprite {
    rows: [
        "..####..",
        ".#....#.",
        "#.#..#.#",
        "#......#",
        "#.####.#",
        "#......#",
        ".#....#.",
        "..####..",
    ],
};

const ICON_MOOD_HAPPY: Sprite = Sprite {
    rows: [
        "..####..",
        ".#....#.",
        "#.#..#.#",
        "#......#",
        "#.#..#.#",
        "#..##..#",
        ".#....#.",
        "..####..",
    ],
};

const ICON_LENS: Sprite = Sprite {
    rows: [
        ".####...",
        "#l...#..",
        "#....#..",
        "#....#..",
        ".####...",
        "....##..",
        ".....##.",
        "......##",
    ],
};

const ICON_BUG: Sprite = Sprite {
    rows: [
        ".#....#.",
        "..####..",
        "#d####d#",
        "..#ll#..",
        "#d####d#",
        "..####..",
        "#d####d#",
        "...##...",
    ],
};

const ICON_QUEST: Sprite = Sprite {
    rows: [
        "...##...",
        ".######.",
        ".#....#.",
        "##.ll.##",
        "##.ll.##",
        ".#....#.",
        ".######.",
        "...##...",
    ],
};

const ICON_EXPORT_MD: Sprite = Sprite {
    rows: [
        "...##...",
        "...##...",
        ".######.",
        "..####..",
        "...##...",
        "#......#",
        "########",
        ".dddddd.",
    ],
};

const ICON_DLC: Sprite = Sprite {
    rows: [
        "#......#",
        "##.##.##",
        "###ll###",
        ".##ll##.",
        ".#d##d#.",
        ".#....#.",
        "...ll...",
        "...##...",
    ],
};

/// Kembalikan bitmap 8×8 untuk `UiIcon`.
pub fn ui_icon_sprite(icon: UiIcon) -> &'static Sprite {
    match icon {
        UiIcon::Sword => &ICON_SWORD,
        UiIcon::Lock => &ICON_LOCK,
        UiIcon::Fire => &ICON_FIRE,
        UiIcon::Check => &ICON_CHECK,
        UiIcon::Cross => &ICON_CROSS,
        UiIcon::Crown => &ICON_CROWN,
        UiIcon::Book => &ICON_BOOK,
        UiIcon::Scroll => &ICON_SCROLL,
        UiIcon::Refresh => &ICON_REFRESH,
        UiIcon::Flask => &ICON_FLASK,
        UiIcon::Dojo => &ICON_DOJO,
        UiIcon::GradCap => &ICON_GRAD_CAP,
        UiIcon::Eye => &ICON_EYE,
        UiIcon::Muscle => &ICON_MUSCLE,
        UiIcon::Trash => &ICON_TRASH,
        UiIcon::Sparkle => &ICON_SPARKLE,
        UiIcon::Back => &ICON_BACK,
        UiIcon::Pause => &ICON_PAUSE,
        UiIcon::Stop => &ICON_STOP,
        UiIcon::Play => &ICON_PLAY,
        UiIcon::Menu => &ICON_MENU,
        UiIcon::SoundOn => &ICON_SOUND_ON,
        UiIcon::SoundOff => &ICON_SOUND_OFF,
        UiIcon::Music => &ICON_MUSIC,
        UiIcon::Shield => &ICON_SHIELD,
        UiIcon::Trophy => &ICON_TROPHY,
        UiIcon::Campfire => &ICON_CAMPFIRE,
        UiIcon::Portal3D => &ICON_PORTAL_3D,
        UiIcon::Plus => &ICON_PLUS,
        UiIcon::MoodSad => &ICON_MOOD_SAD,
        UiIcon::MoodUnsure => &ICON_MOOD_UNSURE,
        UiIcon::MoodHappy => &ICON_MOOD_HAPPY,
        UiIcon::Lens => &ICON_LENS,
        UiIcon::Bug => &ICON_BUG,
        UiIcon::Quest => &ICON_QUEST,
        UiIcon::ExportMd => &ICON_EXPORT_MD,
        UiIcon::Dlc => &ICON_DLC,
    }
}

/// Gambar `UiIcon` 8×8 langsung ke `painter` di dalam `rect` (persegi terpusat).
pub fn draw_ui_icon(painter: &Painter, rect: Rect, icon: UiIcon, color: Color32) {
    draw(painter, rect, ui_icon_sprite(icon), color);
}

/// Alokasikan kotak persegi `size × size` di `ui` lalu gambar `UiIcon` 8×8.
pub fn paint_ui_icon(ui: &mut egui::Ui, icon: UiIcon, size: f32, color: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    draw_ui_icon(ui.painter(), rect, icon, color);
    resp
}

/// Tampilkan baris `[ikon 8×8] [teks]` memakai font baca aktif (`theme::vt_text`).
pub fn icon_label(ui: &mut egui::Ui, icon: UiIcon, text: &str, size: f32, color: Color32) {
    icon_label_with_colors(ui, icon, color, text, size, color);
}

/// Tampilkan baris `[ikon 8×8] [teks]` dengan warna ikon dan teks terpisah.
/// Memakai `horizontal_top` + `Label::wrap()` agar teks membungkus rapi di
/// layar potret 360 dp (tidak pernah meluber horizontal tak terbatas).
pub fn icon_label_with_colors(
    ui: &mut egui::Ui,
    icon: UiIcon,
    icon_color: Color32,
    text: &str,
    size: f32,
    text_color: Color32,
) {
    let icon_size = (size * 0.8).clamp(12.0, 24.0);
    let top_pad = (size - icon_size).max(0.0) * 0.35;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(icon_size, icon_size + top_pad),
            egui::Sense::hover(),
        );
        let icon_rect = Rect::from_min_size(
            rect.min + Vec2::new(0.0, top_pad),
            Vec2::splat(icon_size),
        );
        draw_ui_icon(ui.painter(), icon_rect, icon, icon_color);
        ui.add(egui::Label::new(theme::vt_text(text, size, text_color)).wrap());
    });
}

/// Tampilkan baris `[ikon 8×8] [teks judul piksel]` memakai `theme::pixel_text`.
/// Memakai `horizontal_top` + `Label::wrap()` agar judul piksel panjang
/// membungkus rapi di dalam kartu/modal 360 dp tanpa memotong teks.
pub fn icon_pixel_label(ui: &mut egui::Ui, icon: UiIcon, text: &str, size: f32, color: Color32) {
    let icon_size = (size * 1.15).clamp(12.0, 28.0);
    let top_pad = (size - icon_size).max(0.0) * 0.35;
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(icon_size, icon_size + top_pad),
            egui::Sense::hover(),
        );
        let icon_rect = Rect::from_min_size(
            rect.min + Vec2::new(0.0, top_pad),
            Vec2::splat(icon_size),
        );
        draw_ui_icon(ui.painter(), icon_rect, icon, color);
        ui.add(egui::Label::new(theme::pixel_text(text, size, color)).wrap());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_valid_8x8(name: &str, sprite: &Sprite) {
        assert_eq!(sprite.rows.len(), 8, "{name}: must have 8 rows");
        let mut lit = 0usize;
        for (y, row) in sprite.rows.iter().enumerate() {
            assert_eq!(
                row.chars().count(),
                8,
                "{name}: row {y} must have 8 columns, got {:?}",
                row
            );
            for ch in row.chars() {
                assert!(
                    matches!(ch, '.' | '#' | 'd' | 'l' | 'e' | 'g' | 'r' | 'w' | 'c' | 'p'),
                    "{name}: invalid pixel char {ch:?} at row {y}"
                );
                if ch != '.' {
                    lit += 1;
                }
            }
        }
        assert!(lit > 0, "{name}: sprite must draw at least 1 pixel");
    }

    #[test]
    fn all_entity_sprites_are_valid_8x8() {
        let mut unique = std::collections::BTreeSet::new();
        for (name, sprite) in [
            ("AVATAR", &AVATAR),
            ("SLIME", &SLIME),
            ("GOLEM", &GOLEM),
            ("HYDRA", &HYDRA),
            ("MECHABOT", &MECHABOT),
            ("DEADLINE", &DEADLINE),
            ("ILLUSIONIST", &ILLUSIONIST),
            ("DOOR", &DOOR),
            ("SWORD", &SWORD),
            ("LOCK", &LOCK),
            ("HEART", &HEART),
            ("STAR", &STAR),
            ("POTION", &POTION),
            ("RELIC", &RELIC),
            ("SCROLL", &SCROLL),
            ("BOOK", &BOOK),
            ("MARKER", &MARKER),
        ] {
            assert_valid_8x8(name, sprite);
            assert!(
                unique.insert(sprite.rows),
                "{name}: entity sprite bitmap collides with another sprite"
            );
        }
    }

    #[test]
    fn monster_sprite_and_floor_lookup_cover_floor7_dlc() {
        assert_eq!(monster_sprite("illusionist").rows, ILLUSIONIST.rows);
        assert_eq!(monster_sprite("boss-illusionist").rows, ILLUSIONIST.rows);
        assert_eq!(monster_sprite("boss-7").rows, ILLUSIONIST.rows);
        assert_eq!(monster_sprite_for_floor(1).rows, SLIME.rows);
        assert_eq!(monster_sprite_for_floor(2).rows, GOLEM.rows);
        assert_eq!(monster_sprite_for_floor(3).rows, HYDRA.rows);
        assert_eq!(monster_sprite_for_floor(4).rows, MECHABOT.rows);
        assert_eq!(monster_sprite_for_floor(5).rows, DEADLINE.rows);
        assert_eq!(monster_sprite_for_floor(7).rows, ILLUSIONIST.rows);
        assert_eq!(monster_sprite_for_floor(99).rows, SLIME.rows);
    }

    #[test]
    fn all_ui_icons_are_valid_8x8_and_distinct() {
        assert_eq!(UiIcon::ALL.len(), 37);
        let mut unique_icons = std::collections::BTreeSet::new();
        let mut unique_bitmaps = std::collections::BTreeSet::new();
        for &icon in UiIcon::ALL {
            assert!(
                unique_icons.insert(format!("{icon:?}")),
                "duplicate UiIcon variant in UiIcon::ALL: {icon:?}"
            );
            let sprite = ui_icon_sprite(icon);
            assert_valid_8x8(&format!("{icon:?}"), sprite);
            assert!(
                unique_bitmaps.insert(sprite.rows),
                "UiIcon::{icon:?} shares an identical 8x8 bitmap with another icon"
            );
        }
    }

    #[test]
    fn shade_color_clamps_safely_without_panic() {
        assert_eq!(shade_color(Color32::WHITE, 1.35), Color32::WHITE);
        assert_eq!(shade_color(Color32::BLACK, 0.55), Color32::BLACK);
        assert_eq!(shade_color(color::GOLD, 1.35).a(), 255);
    }

    #[test]
    fn icon_labels_wrap_within_mobile_width() {
        let ctx = egui::Context::default();
        theme::install_theme(&ctx);
        let raw = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(360.0, 780.0))),
            ..Default::default()
        };
        let mut used_max_x = 0.0_f32;
        let mut out = ctx.run_ui(raw, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.set_max_width(320.0);
                icon_label(
                    ui,
                    UiIcon::Book,
                    "Topik 6 (Python) adalah Side Quest panjang yang harus membungkus rapi di dalam kartu 320 dp tanpa pernah meluber ke kanan layar ponsel.",
                    20.0,
                    color::CREAM,
                );
                icon_pixel_label(
                    ui,
                    UiIcon::Crown,
                    "PROBABILITAS DAN STATISTIK DESKRIPTIF LANJUTAN",
                    12.0,
                    color::GOLD,
                );
                used_max_x = ui.min_rect().right();
            });
        });
        out.textures_delta.clear();
        assert!(
            used_max_x <= 360.0,
            "icon_label / icon_pixel_label overflowed 360dp viewport: max_x={used_max_x}"
        );
    }
}
