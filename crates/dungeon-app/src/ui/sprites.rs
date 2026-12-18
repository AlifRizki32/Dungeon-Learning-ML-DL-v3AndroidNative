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

use egui::{Color32, Painter, Rect, Vec2, pos2, vec2};

use crate::ui::motion;
use crate::ui::theme::{self, color};

/// Satu sprite 8x8.
pub struct Sprite {
    pub rows: [&'static str; 8],
}

/// Profil gerak piksel 16-bit untuk sprite pahlawan, monster, dan bos.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpriteMotion {
    /// Pantulan napas lembut 16-bit (2–3 dp vertikal + pulsa bayangan bawah).
    IdleBob { phase: f32 },
    /// Levitasi arcane untuk Ilusionis Lantai 7 & Bos (melayang 3–4 dp + kilau aura cyan/ungu).
    HoverFloat { phase: f32 },
    /// Serangan cepat pahlawan (`0.0..=1.0`): maju `+10 dp` ke kanan lalu memantul + kilau tebasan putih.
    HeroLunge { progress: f32 },
    /// Serangan cepat monster (`0.0..=1.0`): maju `-10 dp` ke kiri menuju pahlawan lalu memantul kembali.
    MonsterLunge { progress: f32 },
    /// Terkena hantaman (`0.0..=1.0`): terpental + kedip kilat kerusakan putih/merah 16-bit (`< 0.45`).
    HitRecoil { progress: f32 },
    /// Lompatan kemenangan ceria bergaya Duolingo (`-5 dp`) dengan bintang piksel emas berkedip.
    CelebrateHop { phase: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum SpriteFx {
    None,
    ArcaneAura { phase: f32 },
    HeroSlash { progress: f32 },
    MonsterSlash { progress: f32 },
    CelebrateStars { phase: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpriteRepaintKind {
    None,
    Ambient,
    Active,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct SpriteMotionPose {
    dx: f32,
    dy: f32,
    lift: f32,
    flash_tint: Option<Color32>,
    fx: SpriteFx,
    repaint: SpriteRepaintKind,
}

#[inline]
fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

#[inline]
fn shade_color(c: Color32, factor: f32) -> Color32 {
    let scale = |v: u8| -> u8 { ((v as f32) * factor).round().clamp(0.0, 255.0) as u8 };
    Color32::from_rgba_unmultiplied(scale(c.r()), scale(c.g()), scale(c.b()), c.a())
}

fn draw_sprite_tinted(
    painter: &Painter,
    rect: Rect,
    sprite: &Sprite,
    main: Color32,
    flash_tint: Option<Color32>,
) {
    let cell = rect.width() / 8.0;
    if !cell.is_finite() || cell <= 0.0 {
        return;
    }
    let dark = shade_color(main, 0.55);
    let light = shade_color(main, 1.35);
    for (y, row) in sprite.rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let c = if let Some(tint) = flash_tint {
                if ch == '.' {
                    None
                } else if tint == color::CREAM {
                    Some(color::CREAM)
                } else {
                    match ch {
                        'e' => Some(color::BORDER_DARK),
                        'd' => Some(shade_color(tint, 0.7)),
                        'w' | 'l' => Some(color::CREAM),
                        _ => Some(tint),
                    }
                }
            } else {
                match ch {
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
                }
            };
            if let Some(c) = c {
                let min = rect.min + Vec2::new(x as f32 * cell, y as f32 * cell);
                painter.rect_filled(Rect::from_min_size(min, Vec2::splat(cell)), 0.0, c);
            }
        }
    }
}

fn draw_sprite(painter: &Painter, rect: Rect, sprite: &Sprite, main: Color32) {
    draw_sprite_tinted(painter, rect, sprite, main, None);
}

fn compute_sprite_pose(
    motion_kind: SpriteMotion,
    f: motion::FrameMotionCtx,
    size: f32,
) -> SpriteMotionPose {
    if f.quality.is_minimal() {
        return SpriteMotionPose {
            dx: 0.0,
            dy: 0.0,
            lift: 0.0,
            flash_tint: None,
            fx: SpriteFx::None,
            repaint: SpriteRepaintKind::None,
        };
    }

    let amp_scale = (size / 24.0).clamp(0.0, 1.0);
    let t = if f.now.is_finite() { f.now as f32 } else { 0.0 };

    match motion_kind {
        SpriteMotion::IdleBob { phase } => {
            let ph = if phase.is_finite() { phase } else { 0.0 };
            let lift = (t * 2.6 + ph).sin() * 0.5 + 0.5;
            let dy = motion::pixel_snap(-lift * 2.5 * amp_scale);
            SpriteMotionPose {
                dx: 0.0,
                dy,
                lift,
                flash_tint: None,
                fx: SpriteFx::None,
                repaint: SpriteRepaintKind::Ambient,
            }
        }
        SpriteMotion::HoverFloat { phase } => {
            let ph = if phase.is_finite() { phase } else { 0.0 };
            let lift = (t * 2.2 + ph).sin() * 0.5 + 0.5;
            let dy = motion::pixel_snap(-(1.0 + lift * 3.0) * amp_scale);
            let dx = motion::pixel_snap((t * 1.1 + ph).cos() * 1.0 * amp_scale);
            SpriteMotionPose {
                dx,
                dy,
                lift: 0.35 + lift * 0.65,
                flash_tint: None,
                fx: SpriteFx::ArcaneAura { phase: ph },
                repaint: SpriteRepaintKind::Ambient,
            }
        }
        SpriteMotion::HeroLunge { progress } => {
            let active = progress.is_finite() && (0.0..1.0).contains(&progress);
            let p = motion::clamp01(progress);
            let repaint = if active {
                SpriteRepaintKind::Active
            } else {
                SpriteRepaintKind::None
            };
            if p <= 0.0 || p >= 1.0 {
                return SpriteMotionPose {
                    dx: 0.0,
                    dy: 0.0,
                    lift: 0.0,
                    flash_tint: None,
                    fx: SpriteFx::None,
                    repaint,
                };
            }
            let thrust = if p < 0.32 {
                motion::ease_out_cubic(p / 0.32)
            } else {
                1.0 - motion::ease_out_back((p - 0.32) / 0.68)
            };
            let arc = (p * std::f32::consts::PI).sin();
            let fx = if (0.14..=0.58).contains(&p) {
                SpriteFx::HeroSlash {
                    progress: motion::clamp01((p - 0.14) / 0.44),
                }
            } else {
                SpriteFx::None
            };
            SpriteMotionPose {
                dx: motion::pixel_snap(10.0 * thrust * amp_scale),
                dy: motion::pixel_snap(-2.0 * arc * amp_scale),
                lift: (arc * 0.55).clamp(0.0, 1.0),
                flash_tint: None,
                fx,
                repaint,
            }
        }
        SpriteMotion::MonsterLunge { progress } => {
            let active = progress.is_finite() && (0.0..1.0).contains(&progress);
            let p = motion::clamp01(progress);
            let repaint = if active {
                SpriteRepaintKind::Active
            } else {
                SpriteRepaintKind::None
            };
            if p <= 0.0 || p >= 1.0 {
                return SpriteMotionPose {
                    dx: 0.0,
                    dy: 0.0,
                    lift: 0.0,
                    flash_tint: None,
                    fx: SpriteFx::None,
                    repaint,
                };
            }
            let thrust = if p < 0.32 {
                motion::ease_out_cubic(p / 0.32)
            } else {
                1.0 - motion::ease_out_back((p - 0.32) / 0.68)
            };
            let arc = (p * std::f32::consts::PI).sin();
            let fx = if (0.14..=0.58).contains(&p) {
                SpriteFx::MonsterSlash {
                    progress: motion::clamp01((p - 0.14) / 0.44),
                }
            } else {
                SpriteFx::None
            };
            SpriteMotionPose {
                dx: motion::pixel_snap(-10.0 * thrust * amp_scale),
                dy: motion::pixel_snap(-2.0 * arc * amp_scale),
                lift: (arc * 0.55).clamp(0.0, 1.0),
                flash_tint: None,
                fx,
                repaint,
            }
        }
        SpriteMotion::HitRecoil { progress } => {
            let active = progress.is_finite() && (0.0..1.0).contains(&progress);
            let p = motion::clamp01(progress);
            let repaint = if active {
                SpriteRepaintKind::Active
            } else {
                SpriteRepaintKind::None
            };
            if p <= 0.0 || p >= 1.0 {
                return SpriteMotionPose {
                    dx: 0.0,
                    dy: 0.0,
                    lift: 0.0,
                    flash_tint: None,
                    fx: SpriteFx::None,
                    repaint,
                };
            }
            let shudder = motion::damped_shake(p, 1.0, 5.5 * amp_scale, 4.5);
            let knock = (1.0 - p) * (1.0 - p) * 2.5 * amp_scale;
            let lift = ((1.0 - p) * (p * std::f32::consts::PI).sin()).clamp(0.0, 1.0);
            let flash_tint = if p < 0.45 {
                let blink_step = (p * 18.0).floor() as u32;
                Some(if blink_step.is_multiple_of(2) {
                    color::CREAM
                } else {
                    color::RED
                })
            } else {
                None
            };
            SpriteMotionPose {
                dx: motion::pixel_snap(shudder + knock),
                dy: motion::pixel_snap(-2.0 * lift * amp_scale),
                lift,
                flash_tint,
                fx: SpriteFx::None,
                repaint,
            }
        }
        SpriteMotion::CelebrateHop { phase } => {
            let ph = if phase.is_finite() { phase } else { 0.0 };
            let hop = (t * 4.8 + ph).sin().abs().powf(0.8);
            let dy = motion::pixel_snap(-hop * 5.0 * amp_scale);
            SpriteMotionPose {
                dx: 0.0,
                dy,
                lift: hop,
                flash_tint: None,
                fx: SpriteFx::CelebrateStars { phase: ph },
                repaint: SpriteRepaintKind::Ambient,
            }
        }
    }
}

fn paint_sprite_fx(
    painter: &Painter,
    square: Rect,
    sprite_rect: Rect,
    fx: SpriteFx,
    f: motion::FrameMotionCtx,
) {
    let t = if f.now.is_finite() { f.now as f32 } else { 0.0 };
    let px = (square.width() / 16.0).clamp(2.0, 3.0).round();

    match fx {
        SpriteFx::None => {}
        SpriteFx::ArcaneAura { phase } => {
            // 4 kilau sudut piksel cyan & ungu melayang halus di dalam `square`.
            let inset = (px * 1.5).min(square.width() * 0.22);
            let corners = [
                (pos2(square.left() + inset, square.top() + inset), color::CYAN),
                (pos2(square.right() - inset, square.top() + inset), color::PURPLE_LIGHT),
                (pos2(square.left() + inset, square.bottom() - inset * 2.0), color::PURPLE_LIGHT),
                (pos2(square.right() - inset, square.bottom() - inset * 2.0), color::CYAN),
            ];
            for (idx, (anchor, col)) in corners.into_iter().enumerate() {
                let wave = (t * 3.6 + phase + (idx as f32) * 1.57).sin() * 0.5 + 0.5;
                let alpha = (90.0 + wave * 150.0).round().clamp(0.0, 255.0) as u8;
                let drift_y = motion::pixel_snap((wave - 0.5) * px * 1.5);
                let cx = motion::pixel_snap(anchor.x);
                let cy = motion::pixel_snap(anchor.y + drift_y);
                if wave > 0.55 {
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px * 2.0, px)),
                        0.0,
                        with_alpha(col, alpha),
                    );
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px, px * 2.0)),
                        0.0,
                        with_alpha(col, alpha),
                    );
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px, px)),
                        0.0,
                        with_alpha(color::CREAM, alpha),
                    );
                } else {
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px, px)),
                        0.0,
                        with_alpha(col, alpha),
                    );
                }
            }
        }
        SpriteFx::HeroSlash { progress } => {
            // Kilau tebasan piksel putih-krem tajam di sisi kanan depan pahlawan.
            let fade = (1.0 - progress).clamp(0.0, 1.0);
            let white_a = (240.0 * fade).round().clamp(0.0, 255.0) as u8;
            let gold_a = (190.0 * fade).round().clamp(0.0, 255.0) as u8;
            let base_x = sprite_rect.right() + px;
            let mid_y = sprite_rect.center().y;
            let offsets = [(-px * 2.5, -px * 0.5), (0.0, px * 0.5), (px * 2.5, -px * 0.5)];
            for (dy, dx_arc) in offsets {
                let sx = motion::pixel_snap(base_x + dx_arc + progress * px * 2.0);
                let sy = motion::pixel_snap(mid_y + dy);
                painter.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(px * 1.5, px * 2.0)),
                    0.0,
                    with_alpha(color::CREAM, white_a),
                );
                painter.rect_filled(
                    Rect::from_center_size(pos2(sx - px, sy), vec2(px, px * 1.5)),
                    0.0,
                    with_alpha(color::GOLD, gold_a),
                );
            }
        }
        SpriteFx::MonsterSlash { progress } => {
            // Kilau cakaran/serangan merah-krem di sisi kiri depan monster.
            let fade = (1.0 - progress).clamp(0.0, 1.0);
            let white_a = (225.0 * fade).round().clamp(0.0, 255.0) as u8;
            let red_a = (195.0 * fade).round().clamp(0.0, 255.0) as u8;
            let base_x = sprite_rect.left() - px;
            let mid_y = sprite_rect.center().y;
            let offsets = [(-px * 2.5, px * 0.5), (0.0, -px * 0.5), (px * 2.5, px * 0.5)];
            for (dy, dx_arc) in offsets {
                let sx = motion::pixel_snap(base_x + dx_arc - progress * px * 2.0);
                let sy = motion::pixel_snap(mid_y + dy);
                painter.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(px * 1.5, px * 2.0)),
                    0.0,
                    with_alpha(color::CREAM, white_a),
                );
                painter.rect_filled(
                    Rect::from_center_size(pos2(sx + px, sy), vec2(px, px * 1.5)),
                    0.0,
                    with_alpha(color::RED, red_a),
                );
            }
        }
        SpriteFx::CelebrateStars { phase } => {
            // 3 bintang piksel emas-krem berkedip di sudut atas sprite saat merayakan kemenangan.
            let anchors = [
                pos2(square.left() + px * 1.5, square.top() + px * 1.5),
                pos2(square.right() - px * 1.5, square.top() + px * 1.5),
                pos2(square.center().x, square.top() + px),
            ];
            for (idx, anchor) in anchors.into_iter().enumerate() {
                let wave = (t * 5.2 + phase + (idx as f32) * 2.09).sin() * 0.5 + 0.5;
                let alpha = (110.0 + wave * 145.0).round().clamp(0.0, 255.0) as u8;
                let cx = motion::pixel_snap(anchor.x);
                let cy = motion::pixel_snap(anchor.y);
                let star_col = if idx.is_multiple_of(2) {
                    color::GOLD
                } else {
                    color::CREAM
                };
                if wave > 0.45 {
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px * 3.0, px)),
                        0.0,
                        with_alpha(star_col, alpha),
                    );
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px, px * 3.0)),
                        0.0,
                        with_alpha(star_col, alpha),
                    );
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px, px)),
                        0.0,
                        with_alpha(color::CREAM, alpha),
                    );
                } else {
                    painter.rect_filled(
                        Rect::from_center_size(pos2(cx, cy), vec2(px, px)),
                        0.0,
                        with_alpha(color::GOLD, alpha),
                    );
                }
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

/// Gambar sprite piksel beranimasi di `rect` dengan bayangan tanah piksel (menyusut
/// saat sprite terangkat), perpindahan tersnap piksel, kilat kerusakan putih/merah,
/// dan kilau aura/tebasan/bintang perayaan. Menghormati `MotionQuality::Minimal`
/// (statis tajam + bayangan halus, nol repaint ambient).
pub fn draw_animated(
    painter: &Painter,
    rect: Rect,
    sprite: &Sprite,
    main: Color32,
    motion_kind: SpriteMotion,
    f: motion::FrameMotionCtx,
) {
    let size = rect.width().min(rect.height());
    if !size.is_finite() || size <= 1.0 {
        return;
    }

    let square = Rect::from_center_size(rect.center(), Vec2::splat(size));
    let pose = compute_sprite_pose(motion_kind, f, size);

    // 1. Bayangan tanah piksel di dasar kotak (menyusut dan memudar saat sprite terangkat).
    let shadow_h = (size * 0.10).clamp(2.0, 4.0).round();
    let base_shadow_w = size * 0.72;
    let shadow_w = (base_shadow_w * (1.0 - 0.34 * pose.lift)).round().max(4.0);
    let shadow_a = (135.0 * (1.0 - 0.28 * pose.lift)).round().clamp(40.0, 180.0) as u8;
    let shadow_cx = motion::pixel_snap(square.center().x + pose.dx * 0.55);
    let shadow_cy = motion::pixel_snap(square.bottom() - shadow_h * 0.5);
    painter.rect_filled(
        Rect::from_center_size(pos2(shadow_cx, shadow_cy), vec2(shadow_w, shadow_h)),
        0.0,
        with_alpha(color::BORDER_DARK, shadow_a),
    );
    let inner_shadow_w = (shadow_w - 4.0).max(2.0);
    painter.rect_filled(
        Rect::from_center_size(
            pos2(shadow_cx, shadow_cy),
            vec2(inner_shadow_w, (shadow_h - 1.0).max(1.0)),
        ),
        0.0,
        with_alpha(color::BORDER_DARK, shadow_a.saturating_add(35)),
    );

    // 2. Sprite 8×8 tersnap piksel di atas bayangan tanah.
    let sprite_size = (size - shadow_h * 0.75).max(4.0);
    let rest_center = pos2(
        square.center().x,
        square.bottom() - shadow_h * 0.65 - sprite_size * 0.5,
    );
    let sprite_center = pos2(
        motion::pixel_snap(rest_center.x + pose.dx),
        motion::pixel_snap(rest_center.y + pose.dy),
    );
    let sprite_rect = Rect::from_center_size(sprite_center, Vec2::splat(sprite_size));
    draw_sprite_tinted(painter, sprite_rect, sprite, main, pose.flash_tint);

    // 3. Kilau aura / tebasan / bintang perayaan (no-op di `Minimal`).
    if !f.quality.is_minimal() {
        paint_sprite_fx(painter, square, sprite_rect, pose.fx, f);
        match pose.repaint {
            SpriteRepaintKind::Ambient => motion::request_ambient_frame(painter.ctx()),
            SpriteRepaintKind::Active => motion::request_active_frame(painter.ctx()),
            SpriteRepaintKind::None => {}
        }
    }
}

/// Alokasikan area persegi `size` di `ui` lalu gambar sprite beranimasi dengan
/// penjadwalan repaint ambient/aktif otomatis (hanya saat terlihat di viewport).
pub fn show_animated(
    ui: &mut egui::Ui,
    sprite: &Sprite,
    main: Color32,
    size: f32,
    motion_kind: SpriteMotion,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let f = motion::frame_ctx(ui.ctx());
        draw_animated(ui.painter(), rect, sprite, main, motion_kind, f);
    }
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

/// Kembalikan pasangan `(sprite, warna)` untuk avatar berdasarkan `avatar_id`.
pub fn avatar_color_and_sprite(avatar_id: &str) -> (&'static Sprite, Color32) {
    (&AVATAR, avatar_color(avatar_id))
}

/// Kembalikan pasangan `(sprite, warna)` untuk monster bawaan lantai (`1..=5` inti & `7` DLC).
pub fn monster_color_and_sprite(floor_id: u32) -> (&'static Sprite, Color32) {
    let accent = match floor_id {
        1 => color::GREEN,
        2 => color::GOLD,
        3 => color::PURPLE,
        4 => color::CYAN,
        5 => color::RED,
        7 => color::PURPLE_LIGHT,
        _ => color::GREEN,
    };
    (monster_sprite_for_floor(floor_id), accent)
}

/// Gambar avatar (wajah) di `ui` dengan ukuran `size`.
pub fn show_avatar(ui: &mut egui::Ui, avatar_id: &str, size: f32) {
    show(ui, &AVATAR, avatar_color(avatar_id), size);
}

/// Gambar avatar di painter dalam `rect`.
pub fn draw_avatar(painter: &Painter, rect: Rect, avatar_id: &str) {
    draw(painter, rect, &AVATAR, avatar_color(avatar_id));
}

/// Gambar avatar beranimasi di `painter` dalam `rect` mengikuti profil [`SpriteMotion`].
pub fn draw_avatar_animated(
    painter: &Painter,
    rect: Rect,
    avatar_id: &str,
    motion_kind: SpriteMotion,
    f: motion::FrameMotionCtx,
) {
    let (sprite, main) = avatar_color_and_sprite(avatar_id);
    draw_animated(painter, rect, sprite, main, motion_kind, f);
}

/// Gambar monster lantai `floor_id` beranimasi di `painter` dalam `rect` mengikuti [`SpriteMotion`].
pub fn draw_monster_animated(
    painter: &Painter,
    rect: Rect,
    floor_id: u32,
    motion_kind: SpriteMotion,
    f: motion::FrameMotionCtx,
) {
    let (sprite, main) = monster_color_and_sprite(floor_id);
    draw_animated(painter, rect, sprite, main, motion_kind, f);
}

/// Alokasikan kotak persegi `size` di `ui` lalu gambar avatar beranimasi.
pub fn show_avatar_animated(
    ui: &mut egui::Ui,
    avatar_id: &str,
    size: f32,
    motion_kind: SpriteMotion,
) {
    let (sprite, main) = avatar_color_and_sprite(avatar_id);
    show_animated(ui, sprite, main, size, motion_kind);
}

/// Alokasikan kotak persegi `size` di `ui` lalu gambar monster lantai `floor_id` beranimasi.
pub fn show_monster_animated(
    ui: &mut egui::Ui,
    floor_id: u32,
    size: f32,
    motion_kind: SpriteMotion,
) {
    let (sprite, main) = monster_color_and_sprite(floor_id);
    show_animated(ui, sprite, main, size, motion_kind);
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

    #[test]
    fn sprite_motion_poses_cover_all_variants_minimal_and_rest_settlement() {
        let balanced_at = |now: f64| motion::FrameMotionCtx {
            now,
            dt: 0.016,
            quality: motion::MotionQuality::Balanced,
            ..Default::default()
        };
        let minimal_at = |now: f64| motion::FrameMotionCtx {
            now,
            dt: 0.016,
            quality: motion::MotionQuality::Minimal,
            ..Default::default()
        };

        // Di mode Minimal, seluruh varian statis di (0, 0) tanpa kilat/repaint.
        for kind in [
            SpriteMotion::IdleBob { phase: 0.5 },
            SpriteMotion::HoverFloat { phase: 1.0 },
            SpriteMotion::HeroLunge { progress: 0.3 },
            SpriteMotion::MonsterLunge { progress: 0.3 },
            SpriteMotion::HitRecoil { progress: 0.2 },
            SpriteMotion::CelebrateHop { phase: 0.4 },
        ] {
            let p = compute_sprite_pose(kind, minimal_at(1.25), 48.0);
            assert_eq!(p.dx, 0.0, "Minimal dx must be 0 for {kind:?}");
            assert_eq!(p.dy, 0.0, "Minimal dy must be 0 for {kind:?}");
            assert_eq!(p.lift, 0.0, "Minimal lift must be 0 for {kind:?}");
            assert_eq!(p.flash_tint, None, "Minimal flash must be None for {kind:?}");
            assert_eq!(p.repaint, SpriteRepaintKind::None);
        }

        // IdleBob: 0..-3 dp vertikal + repaint ambient.
        let idle = compute_sprite_pose(SpriteMotion::IdleBob { phase: 0.0 }, balanced_at(0.6), 44.0);
        assert!((-3.0..=0.0).contains(&idle.dy), "IdleBob dy out of range: {}", idle.dy);
        assert_eq!(idle.dx, 0.0);
        assert_eq!(idle.repaint, SpriteRepaintKind::Ambient);

        // HoverFloat: -1..-4 dp levitasi + aura arcane + repaint ambient.
        let hover =
            compute_sprite_pose(SpriteMotion::HoverFloat { phase: 0.0 }, balanced_at(0.7), 48.0);
        assert!((-4.0..=-1.0).contains(&hover.dy), "HoverFloat dy out of range: {}", hover.dy);
        assert!(matches!(hover.fx, SpriteFx::ArcaneAura { .. }));
        assert_eq!(hover.repaint, SpriteRepaintKind::Ambient);

        // HeroLunge: maju kanan +10 dp di puncak (0.32), kilau tebasan, dan tepat (0,0) di 1.0.
        let hero_peak =
            compute_sprite_pose(SpriteMotion::HeroLunge { progress: 0.32 }, balanced_at(1.0), 44.0);
        assert!(
            hero_peak.dx >= 9.0 && hero_peak.dx <= 10.0,
            "HeroLunge peak dx should reach ~+10 dp, got {}",
            hero_peak.dx
        );
        assert!(matches!(hero_peak.fx, SpriteFx::HeroSlash { .. }));
        assert_eq!(hero_peak.repaint, SpriteRepaintKind::Active);

        let hero_done =
            compute_sprite_pose(SpriteMotion::HeroLunge { progress: 1.0 }, balanced_at(1.0), 44.0);
        assert_eq!(hero_done.dx, 0.0);
        assert_eq!(hero_done.dy, 0.0);
        assert_eq!(hero_done.repaint, SpriteRepaintKind::None);

        // MonsterLunge: maju kiri -10 dp di puncak, tepat (0,0) di 1.0.
        let mon_peak = compute_sprite_pose(
            SpriteMotion::MonsterLunge { progress: 0.32 },
            balanced_at(1.0),
            44.0,
        );
        assert!(
            mon_peak.dx <= -9.0 && mon_peak.dx >= -10.0,
            "MonsterLunge peak dx should reach ~-10 dp, got {}",
            mon_peak.dx
        );
        assert!(matches!(mon_peak.fx, SpriteFx::MonsterSlash { .. }));
        assert_eq!(mon_peak.repaint, SpriteRepaintKind::Active);

        let mon_done = compute_sprite_pose(
            SpriteMotion::MonsterLunge { progress: 1.0 },
            balanced_at(1.0),
            44.0,
        );
        assert_eq!(mon_done.dx, 0.0);
        assert_eq!(mon_done.dy, 0.0);
        assert_eq!(mon_done.repaint, SpriteRepaintKind::None);

        // HitRecoil: kedip kilat putih/merah di < 0.45, tanpa kilat di >= 0.45, tenang di 1.0.
        let hit_white =
            compute_sprite_pose(SpriteMotion::HitRecoil { progress: 0.02 }, balanced_at(1.0), 44.0);
        assert_eq!(hit_white.flash_tint, Some(color::CREAM));
        let hit_red =
            compute_sprite_pose(SpriteMotion::HitRecoil { progress: 0.08 }, balanced_at(1.0), 44.0);
        assert_eq!(hit_red.flash_tint, Some(color::RED));
        let hit_late =
            compute_sprite_pose(SpriteMotion::HitRecoil { progress: 0.60 }, balanced_at(1.0), 44.0);
        assert_eq!(hit_late.flash_tint, None);
        let hit_done =
            compute_sprite_pose(SpriteMotion::HitRecoil { progress: 1.0 }, balanced_at(1.0), 44.0);
        assert_eq!(hit_done.dx, 0.0);
        assert_eq!(hit_done.dy, 0.0);
        assert_eq!(hit_done.flash_tint, None);
        assert_eq!(hit_done.repaint, SpriteRepaintKind::None);

        // CelebrateHop: lompatan -5 dp + bintang perayaan + repaint ambient.
        let hop = compute_sprite_pose(
            SpriteMotion::CelebrateHop { phase: 0.0 },
            balanced_at(0.32),
            48.0,
        );
        assert!((-5.0..=0.0).contains(&hop.dy), "CelebrateHop dy out of range: {}", hop.dy);
        assert!(matches!(hop.fx, SpriteFx::CelebrateStars { .. }));
        assert_eq!(hop.repaint, SpriteRepaintKind::Ambient);
    }

    #[test]
    fn animated_sprite_helpers_render_cleanly_and_respect_minimal_and_bounds() {
        assert_eq!(avatar_color_and_sprite("knight").1, color::GREEN);
        assert_eq!(monster_color_and_sprite(7).0.rows, ILLUSIONIST.rows);
        assert_eq!(monster_color_and_sprite(7).1, color::PURPLE_LIGHT);
        assert_eq!(monster_color_and_sprite(1).1, color::GREEN);
        assert_eq!(monster_color_and_sprite(5).1, color::RED);

        let ctx = egui::Context::default();
        theme::install_theme(&ctx);

        // Warmup 2 frame agar layout CentralPanel egui tenang sebelum memeriksa `repaint_delay`.
        for i in 0..2 {
            let mut warm = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(360.0, 640.0),
                    )),
                    time: Some(0.5 + i as f64 * 0.05),
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |_ui| {});
                },
            );
            warm.textures_delta.clear();
        }

        for (quality, expect_idle) in [
            (motion::MotionQuality::Minimal, true),
            (motion::MotionQuality::Balanced, false),
        ] {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(360.0, 640.0))),
                time: Some(1.5),
                ..Default::default()
            };
            let mut max_right = 0.0_f32;
            let mut out = ctx.run_ui(raw, |ui| {
                let f = motion::FrameMotionCtx {
                    now: 1.5,
                    dt: 0.016,
                    quality,
                    ..Default::default()
                };
                motion::store_frame_ctx(ui.ctx(), f);
                egui::CentralPanel::default().show(ui, |ui| {
                    show_animated(ui, &SLIME, color::GREEN, 44.0, SpriteMotion::IdleBob { phase: 0.0 });
                    show_avatar_animated(ui, "alchemist", 40.0, SpriteMotion::CelebrateHop { phase: 0.5 });
                    show_monster_animated(ui, 7, 48.0, SpriteMotion::HoverFloat { phase: 0.2 });
                    let (r1, _) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
                    draw_avatar_animated(
                        ui.painter(),
                        r1,
                        "ranger",
                        SpriteMotion::HeroLunge { progress: 0.3 },
                        f,
                    );
                    let (r2, _) = ui.allocate_exact_size(Vec2::splat(44.0), egui::Sense::hover());
                    draw_monster_animated(
                        ui.painter(),
                        r2,
                        3,
                        SpriteMotion::HitRecoil { progress: 0.2 },
                        f,
                    );
                    max_right = ui.min_rect().right();
                });
                motion::flush_schedule(ui.ctx());
            });
            out.textures_delta.clear();
            assert!(
                max_right <= 360.0,
                "animated sprites overflowed 360dp viewport: max_right={max_right}"
            );
            let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            if expect_idle {
                assert_eq!(
                    delay,
                    std::time::Duration::MAX,
                    "Minimal mode animated sprites must never request repaints"
                );
            } else {
                assert!(
                    delay < std::time::Duration::from_millis(100),
                    "Balanced active animated sprites should schedule repaint, got {delay:?}"
                );
            }
        }
    }
}
