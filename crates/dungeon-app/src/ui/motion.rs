//! Mesin Gerak Piksel 16-bit bergaya Duolingo (`motion.rs`) — hemat baterai.
//!
//! Menyediakan:
//! - Profil kualitas gerak adaptif ([`MotionQuality`]: `Minimal` / `Balanced` / `Full`)
//!   yang menghormati `reduce_motion` dan `PerformanceMode` tanpa membakar CPU/GPU saat idle.
//! - Konteks gerak per-frame ([`FrameMotionCtx`]) + penjadwal repaint terpadu
//!   ([`request_active_frame`], [`request_ambient_frame`], [`flush_schedule`]).
//! - Fungsi kurva easing & matematika piksel tajam (`ease_out_back`, `damped_shake`,
//!   `pixel_snap`, `card_flip_scale_x`, `card_flip_glint_alpha`).
//! - Sistem VFX piksel lapisan depan ([`MotionEngine`]): ledakan partikel 16-bit,
//!   teks skor mengambang dengan garis tepi gelap 4-arah (`PressStart2P`),
//!   getaran layar teredam, kilatan tepi vignette, kombo beruntun, dan hujan konfeti.
//! - Antrean VFX lintas-widget ([`PendingVfx`]: `queue_burst`, `queue_popup`,
//!   `queue_shake`, `queue_confetti`) sehingga widget tanpa `&mut App` tetap bisa memicu efek.
//! - 6 pelukis atmosfer piksel 16-bit yang aman terhadap clip-rect & kualitas gerak:
//!   obor dinding dungeon, partikel rune arcane, api unggun hidup, bintang perayaan,
//!   pil kombo beruntun, dan lencana api streak.

use std::time::Duration;

use dungeon_core::state::PerformanceMode;
use egui::{Align2, Color32, Context, FontFamily, FontId, Painter, Pos2, Rect, Ui, pos2, vec2};

use crate::ui::theme::{self, color};

/// Batas maksimum partikel VFX aktif sekaligus agar beban GPU/CPU tetap sangat ringan.
pub const MAX_PARTICLES: usize = 96;

/// Batas maksimum teks mengambang aktif sekaligus.
pub const MAX_POPUPS: usize = 12;

/// Interval repaint ambient untuk mode `Balanced` (~16 FPS retro 16-bit).
const AMBIENT_BALANCED_MS: u64 = 62;

/// Interval repaint ambient untuk mode `Full` (~30 FPS).
const AMBIENT_FULL_MS: u64 = 33;

/// Durasi transisi masuk layar baru (160 ms, geser vertikal `+10 dp -> 0 dp`).
const SCREEN_TRANSITION_SECS: f64 = 0.16;

/// Jarak geser masuk layar baru dalam dp.
const SCREEN_SLIDE_DP: f32 = 10.0;

/// Durasi animasi pantulan skala pil kombo (300 ms).
const COMBO_POP_SECS: f64 = 0.30;

/// Frekuensi standar getaran layar teredam (Hz).
const DEFAULT_SHAKE_FREQ_HZ: f32 = 22.0;

/// Batas atas delta waktu per-frame (50 ms) agar lonjakan frame tidak melompati fisika.
const MAX_DT_SECS: f32 = 0.05;

// ============================================================================
// 1. KUALITAS GERAK & KONTEKS PER-FRAME + PENJADWAL REPAINT HEMAT BATERAI
// ============================================================================

/// Profil kualitas animasi berbasis baterai & aksesibilitas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MotionQuality {
    /// `reduce_motion == true` atau `PerformanceMode::Low`: tanpa loop ambient,
    /// transisi instan, partikel/getaran dimatikan, 0% beban idle CPU/GPU.
    Minimal,
    /// `PerformanceMode::Auto`: 60 FPS saat VFX/transisi aktif (otomatis berhenti
    /// saat selesai) + ~16 FPS (`62 ms`) untuk loop ambient retro 16-bit.
    #[default]
    Balanced,
    /// `PerformanceMode::High`: 60 FPS aktif + 30 FPS (`33 ms`) ambient + ledakan partikel lebih kaya.
    Full,
}

impl MotionQuality {
    /// Tentukan kualitas gerak dari preferensi `reduce_motion` dan `PerformanceMode`.
    #[inline]
    pub fn resolve(reduce_motion: bool, perf: PerformanceMode) -> Self {
        if reduce_motion || matches!(perf, PerformanceMode::Low) {
            Self::Minimal
        } else {
            match perf {
                PerformanceMode::Low => Self::Minimal,
                PerformanceMode::Auto => Self::Balanced,
                PerformanceMode::High => Self::Full,
            }
        }
    }

    /// True jika seluruh animasi ambient & VFX harus dinonaktifkan.
    #[inline]
    pub fn is_minimal(self) -> bool {
        matches!(self, Self::Minimal)
    }

    /// True jika loop ambient halus (obor, api unggun, rune) diizinkan.
    #[inline]
    pub fn allows_ambient(self) -> bool {
        !self.is_minimal()
    }

    /// Interval repaint untuk animasi ambient, atau `None` saat `Minimal`.
    #[inline]
    pub fn ambient_interval(self) -> Option<Duration> {
        match self {
            Self::Minimal => None,
            Self::Balanced => Some(Duration::from_millis(AMBIENT_BALANCED_MS)),
            Self::Full => Some(Duration::from_millis(AMBIENT_FULL_MS)),
        }
    }
}

/// Snapshot konteks gerak untuk frame saat ini (disimpan di temp data `egui::Context`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameMotionCtx {
    /// Waktu frame dalam detik dari `egui` input (deterministik dalam uji unit).
    pub now: f64,
    /// Delta waktu frame dalam detik, dibatasi `0.0..=0.05`.
    pub dt: f32,
    /// Kualitas gerak aktif pada frame ini.
    pub quality: MotionQuality,
    /// Offset getaran horizontal aktif dalam dp (untuk arena/modal).
    pub active_shake_x: f32,
    /// Progres transisi masuk layar (`0.0..=1.0`, `1.0` saat selesai).
    pub screen_enter_t: f32,
    /// Offset geser vertikal masuk layar dalam dp (`0.0` saat selesai).
    pub screen_slide_y: f32,
}

impl Default for FrameMotionCtx {
    /// Nilai bawaan dalam keadaan tenang (`Balanced`, sudah selesai transisi)
    /// agar uji unit widget mandiri berjalan bersih tanpa perlu memanggil `begin_frame`.
    fn default() -> Self {
        Self {
            now: 0.0,
            dt: 0.0,
            quality: MotionQuality::Balanced,
            active_shake_x: 0.0,
            screen_enter_t: 1.0,
            screen_slide_y: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct RepaintSchedule {
    active: bool,
    ambient: bool,
}

#[inline]
fn frame_ctx_id() -> egui::Id {
    egui::Id::unique("dungeon_motion_frame_ctx")
}

#[inline]
fn schedule_id() -> egui::Id {
    egui::Id::unique("dungeon_motion_repaint_schedule")
}

#[inline]
fn pending_vfx_id() -> egui::Id {
    egui::Id::unique("dungeon_motion_pending_vfx")
}

/// Simpan [`FrameMotionCtx`] ke data sementara `egui::Context`.
pub fn store_frame_ctx(ctx: &Context, f: FrameMotionCtx) {
    ctx.data_mut(|d| {
        d.insert_temp(frame_ctx_id(), f);
    });
}

/// Baca [`FrameMotionCtx`] terbaru dari `egui::Context` (atau default tenang `Balanced` jika belum ada).
pub fn frame_ctx(ctx: &Context) -> FrameMotionCtx {
    ctx.data(|d| d.get_temp::<FrameMotionCtx>(frame_ctx_id()))
        .unwrap_or_default()
}

/// Tandai bahwa animasi transien aktif sedang bergerak sehingga frame berikutnya perlu 60 FPS.
///
/// Panggil hanya saat efek/pegas/transisi benar-benar masih bergerak; jangan dipanggil saat idle.
pub fn request_active_frame(ctx: &Context) {
    ctx.data_mut(|d| {
        let sched = d.get_temp_mut_or_default::<RepaintSchedule>(schedule_id());
        sched.active = true;
    });
}

/// Tandai bahwa elemen atmosfer ambient membutuhkan tick periodik (`62 ms` di `Balanced`,
/// `33 ms` di `Full`; no-op di `Minimal`).
pub fn request_ambient_frame(ctx: &Context) {
    if frame_ctx(ctx).quality.is_minimal() {
        return;
    }
    ctx.data_mut(|d| {
        let sched = d.get_temp_mut_or_default::<RepaintSchedule>(schedule_id());
        sched.ambient = true;
    });
}

/// Terapkan jadwal repaint terkumpul sekali di akhir `App::show()`, mengeluarkan
/// paling banyak SATU panggilan `ctx.request_repaint()` atau `ctx.request_repaint_after(...)`.
pub fn flush_schedule(ctx: &Context) {
    let sched = ctx.data_mut(|d| {
        let slot = d.get_temp_mut_or_default::<RepaintSchedule>(schedule_id());
        std::mem::take(slot)
    });

    if sched.active {
        ctx.request_repaint();
    } else if sched.ambient {
        if let Some(interval) = frame_ctx(ctx).quality.ambient_interval() {
            ctx.request_repaint_after(interval);
        }
    }
}

// ============================================================================
// 2. KURVA EASING GAYA DUOLINGO & MATEMATIKA PIKSEL TAJAM
// ============================================================================

/// Batasi nilai ke rentang `0.0..=1.0` secara aman (NaN/tak-hingga menjadi `0.0`).
#[inline]
pub fn clamp01(t: f32) -> f32 {
    if !t.is_finite() {
        return 0.0;
    }
    t.clamp(0.0, 1.0)
}

/// Kurva `easeOutCubic`: awal cepat lalu berhenti halus di `1.0`.
#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - clamp01(t);
    1.0 - u * u * u
}

/// Kurva `easeOutBack` bergaya Duolingo: melampaui `1.0` sesaat (~1.10) lalu mantap di `1.0`.
#[inline]
pub fn ease_out_back(t: f32) -> f32 {
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    let x = clamp01(t);
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let u = x - 1.0;
    1.0 + C3 * u * u * u + C1 * u * u
}

/// Kurva `easeInOutQuad`: percepatan & perlambatan simetris halus.
#[inline]
pub fn ease_in_out_quad(t: f32) -> f32 {
    let x = clamp01(t);
    if x < 0.5 {
        2.0 * x * x
    } else {
        let u = -2.0 * x + 2.0;
        1.0 - (u * u) * 0.5
    }
}

/// Osilasi getaran teredam kuadratik; mengembalikan tepat `0.0` saat `elapsed >= duration`.
#[inline]
pub fn damped_shake(elapsed: f32, duration: f32, amplitude: f32, freq_hz: f32) -> f32 {
    if !elapsed.is_finite()
        || !duration.is_finite()
        || !amplitude.is_finite()
        || !freq_hz.is_finite()
        || duration <= 0.0
        || elapsed < 0.0
        || elapsed >= duration
    {
        return 0.0;
    }
    let progress = elapsed / duration;
    let envelope = (1.0 - progress) * (1.0 - progress);
    let wave = (elapsed * freq_hz * std::f32::consts::TAU).sin();
    amplitude * envelope * wave
}

/// Bulatkan koordinat ke piksel bulat terdekat untuk estetika piksel tajam.
#[inline]
pub fn pixel_snap(v: f32) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    v.round()
}

/// Skala lebar horizontal kartu saat dibalik (`0.0..=1.0`), simetris dan minimum `0.04`.
#[inline]
pub fn card_flip_scale_x(progress: f32) -> f32 {
    (1.0 - 2.0 * clamp01(progress)).abs().max(0.04)
}

/// Intensitas kilau cahaya saat kartu melewati titik tepi (`progress == 0.5`).
#[inline]
pub fn card_flip_glint_alpha(progress: f32) -> f32 {
    let dist = (clamp01(progress) - 0.5).abs() * 2.0;
    let peak = (1.0 - dist).max(0.0);
    peak * peak * peak
}

// ============================================================================
// 3. SISTEM VFX PIKSEL LAPISAN DEPAN (`MotionEngine`)
// ============================================================================

/// Jenis ledakan partikel 16-bit untuk berbagai momen permainan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BurstKind {
    CorrectSpark,
    HitImpact,
    WrongSmoke,
    GoldCoins,
    VictoryConfetti,
    MagicCast,
}

/// Bentuk geometri piksel partikel (tanpa anti-alias kabur).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParticleShape {
    PixelSquare,
    Diamond,
    StarPlus,
    Coin,
}

/// Satu partikel piksel 16-bit yang disimulasikan di lapisan Foreground.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PixelParticle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub gravity: f32,
    pub drag: f32,
    pub size: f32,
    pub color: Color32,
    pub shape: ParticleShape,
    pub age: f32,
    pub max_age: f32,
    pub twinkle_phase: f32,
}

/// Teks umpan balik mengambang (mis. `+25 XP`, `KOMBO 3x!`) dengan outline piksel 4-arah.
#[derive(Debug, Clone, PartialEq)]
pub struct FloatingPopup {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub vy: f32,
    pub color: Color32,
    pub age: f32,
    pub max_age: f32,
    pub scale: f32,
}

/// Jenis kilatan vignette halus di tepi layar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeFlashKind {
    HitRed,
    VictoryGold,
    MagicPurple,
}

/// Permintaan ledakan partikel yang diantrekan lewat `egui::Context`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QueuedBurst {
    pub kind: BurstKind,
    pub origin: Option<Pos2>,
}

/// Permintaan teks mengambang yang diantrekan lewat `egui::Context`.
#[derive(Debug, Clone, PartialEq)]
pub struct QueuedPopup {
    pub text: String,
    pub color: Color32,
    pub origin: Option<Pos2>,
}

/// Permintaan getaran layar (+ kilatan tepi opsional) yang diantrekan lewat `egui::Context`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QueuedShake {
    pub amplitude: f32,
    pub duration: f32,
    pub flash: Option<EdgeFlashKind>,
}

/// Penampung sementara VFX yang dipicu dari widget/dialog tanpa akses `&mut App`.
#[derive(Debug, Clone, Default)]
pub struct PendingVfx {
    pub bursts: Vec<QueuedBurst>,
    pub popups: Vec<QueuedPopup>,
    pub shakes: Vec<QueuedShake>,
    pub confetti: bool,
}

impl PendingVfx {
    #[inline]
    fn is_empty(&self) -> bool {
        self.bursts.is_empty()
            && self.popups.is_empty()
            && self.shakes.is_empty()
            && !self.confetti
    }
}

/// Antrekan ledakan partikel 16-bit untuk dieksekusi di akhir frame ini oleh [`MotionEngine::drain_queued`].
pub fn queue_burst(ctx: &Context, kind: BurstKind, origin: Option<Pos2>) {
    ctx.data_mut(|d| {
        let pending = d.get_temp_mut_or_default::<PendingVfx>(pending_vfx_id());
        if pending.bursts.len() < 16 {
            pending.bursts.push(QueuedBurst { kind, origin });
        }
    });
}

/// Antrekan teks mengambang untuk dieksekusi di akhir frame ini oleh [`MotionEngine::drain_queued`].
pub fn queue_popup(
    ctx: &Context,
    text: impl Into<String>,
    color: Color32,
    origin: Option<Pos2>,
) {
    let text = text.into();
    ctx.data_mut(|d| {
        let pending = d.get_temp_mut_or_default::<PendingVfx>(pending_vfx_id());
        if pending.popups.len() < MAX_POPUPS {
            pending.popups.push(QueuedPopup {
                text,
                color,
                origin,
            });
        }
    });
}

/// Antrekan getaran layar & kilatan vignette tepi untuk dieksekusi oleh [`MotionEngine::drain_queued`].
pub fn queue_shake(ctx: &Context, amp: f32, dur: f32, flash: Option<EdgeFlashKind>) {
    ctx.data_mut(|d| {
        let pending = d.get_temp_mut_or_default::<PendingVfx>(pending_vfx_id());
        if pending.shakes.len() < 8 {
            pending.shakes.push(QueuedShake {
                amplitude: amp,
                duration: dur,
                flash,
            });
        }
    });
}

/// Antrekan hujan konfeti perayaan penuh di sepertiga atas layar.
pub fn queue_confetti(ctx: &Context) {
    ctx.data_mut(|d| {
        let pending = d.get_temp_mut_or_default::<PendingVfx>(pending_vfx_id());
        pending.confetti = true;
    });
}

/// Mesin gerak & VFX utama yang dimiliki `App`.
pub struct MotionEngine {
    particles: Vec<PixelParticle>,
    popups: Vec<FloatingPopup>,
    shake_elapsed: f32,
    shake_duration: f32,
    shake_amp: f32,
    edge_flash: Option<(EdgeFlashKind, f32, f32)>,
    screen_changed_at: Option<f64>,
    last_screen_id: u8,
    has_seen_screen: bool,
    combo_count: u32,
    combo_pop_at: Option<f64>,
    last_time: Option<f64>,
    rng_state: u64,
    last_viewport: Rect,
    last_quality: MotionQuality,
}

impl Default for MotionEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl MotionEngine {
    /// Buat instance `MotionEngine` baru dengan seed PRNG deterministik ringan.
    pub fn new() -> Self {
        Self {
            particles: Vec::with_capacity(MAX_PARTICLES),
            popups: Vec::with_capacity(MAX_POPUPS),
            shake_elapsed: 0.0,
            shake_duration: 0.0,
            shake_amp: 0.0,
            edge_flash: None,
            screen_changed_at: None,
            last_screen_id: 0,
            has_seen_screen: false,
            combo_count: 0,
            combo_pop_at: None,
            last_time: None,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            last_viewport: Rect::from_min_size(Pos2::ZERO, vec2(390.0, 844.0)),
            last_quality: MotionQuality::Balanced,
        }
    }

    /// Mulai frame baru: perbarui seluruh VFX berdasarkan waktu `egui`, deteksi
    /// perpindahan layar, simpan [`FrameMotionCtx`] ke `ctx`, dan minta frame aktif
    /// hanya bila masih ada animasi yang berjalan.
    pub fn begin_frame(
        &mut self,
        ctx: &Context,
        screen_id: u8,
        reduce_motion: bool,
        perf: PerformanceMode,
    ) -> FrameMotionCtx {
        // Bersihkan sisa jadwal frame sebelumnya bila belum di-flush.
        ctx.data_mut(|d| {
            d.insert_temp(schedule_id(), RepaintSchedule::default());
        });

        let now = ctx.input(|i| i.time);
        let raw_dt = match self.last_time {
            Some(prev) if now >= prev => (now - prev) as f32,
            _ => 0.0,
        };
        let dt = if raw_dt.is_finite() {
            raw_dt.clamp(0.0, MAX_DT_SECS)
        } else {
            0.0
        };
        self.last_time = Some(now);

        let vp = resolve_viewport(ctx);
        if vp.width() > 1.0 && vp.height() > 1.0 {
            self.last_viewport = vp;
        }

        let quality = MotionQuality::resolve(reduce_motion, perf);
        self.last_quality = quality;

        if quality.is_minimal() {
            self.particles.clear();
            self.popups.clear();
            self.shake_elapsed = 0.0;
            self.shake_duration = 0.0;
            self.shake_amp = 0.0;
            self.edge_flash = None;
            self.screen_changed_at = None;
            self.combo_pop_at = None;
            self.has_seen_screen = true;
            self.last_screen_id = screen_id;

            let fctx = FrameMotionCtx {
                now,
                dt,
                quality,
                active_shake_x: 0.0,
                screen_enter_t: 1.0,
                screen_slide_y: 0.0,
            };
            store_frame_ctx(ctx, fctx);
            return fctx;
        }

        // Deteksi perpindahan layar -> transisi geser masuk 160 ms.
        if !self.has_seen_screen {
            self.has_seen_screen = true;
            self.last_screen_id = screen_id;
        } else if screen_id != self.last_screen_id {
            self.last_screen_id = screen_id;
            self.screen_changed_at = Some(now);
        }

        // Majukan partikel, teks mengambang, getaran, dan kilatan tepi.
        if dt > 0.0 {
            for p in &mut self.particles {
                p.age += dt;
                let damping = (1.0 - p.drag * dt).clamp(0.0, 1.0);
                p.vx *= damping;
                p.vy = p.vy * damping + p.gravity * dt;
                p.x += p.vx * dt;
                p.y += p.vy * dt;
            }
            self.particles.retain(|p| p.age < p.max_age);

            for pop in &mut self.popups {
                pop.age += dt;
                pop.y += pop.vy * dt;
                pop.vy *= (1.0 - 2.2 * dt).clamp(0.0, 1.0);
            }
            self.popups.retain(|pop| pop.age < pop.max_age);

            if self.shake_duration > 0.0 {
                self.shake_elapsed += dt;
                if self.shake_elapsed >= self.shake_duration {
                    self.shake_elapsed = 0.0;
                    self.shake_duration = 0.0;
                    self.shake_amp = 0.0;
                }
            }

            if let Some((kind, elapsed, dur)) = self.edge_flash {
                let next = elapsed + dt;
                if next >= dur || dur <= 0.0 {
                    self.edge_flash = None;
                } else {
                    self.edge_flash = Some((kind, next, dur));
                }
            }
        }

        if let Some(pop_at) = self.combo_pop_at {
            if now < pop_at || now - pop_at >= COMBO_POP_SECS {
                self.combo_pop_at = None;
            }
        }

        let active_shake_x = if self.shake_duration > 0.0 {
            damped_shake(
                self.shake_elapsed,
                self.shake_duration,
                self.shake_amp,
                DEFAULT_SHAKE_FREQ_HZ,
            )
        } else {
            0.0
        };

        let (screen_enter_t, screen_slide_y) = match self.screen_changed_at {
            Some(started) => {
                let elapsed = (now - started).max(0.0);
                if elapsed >= SCREEN_TRANSITION_SECS {
                    self.screen_changed_at = None;
                    (1.0, 0.0)
                } else {
                    let eased = ease_out_cubic((elapsed / SCREEN_TRANSITION_SECS) as f32);
                    (eased, pixel_snap((1.0 - eased) * SCREEN_SLIDE_DP))
                }
            }
            None => (1.0, 0.0),
        };

        let fctx = FrameMotionCtx {
            now,
            dt,
            quality,
            active_shake_x,
            screen_enter_t,
            screen_slide_y,
        };
        store_frame_ctx(ctx, fctx);

        if self.has_active_effects() {
            request_active_frame(ctx);
        }

        fctx
    }

    /// Picu ledakan partikel piksel 16-bit di `origin` (atau tengah-atas viewport bila `None`).
    pub fn trigger_burst(&mut self, kind: BurstKind, origin: Option<Pos2>) {
        if self.last_quality.is_minimal() {
            return;
        }
        let center = origin.unwrap_or_else(|| self.default_origin(0.34));
        let count = match (kind, self.last_quality) {
            (_, MotionQuality::Minimal) => 0,
            (BurstKind::WrongSmoke, MotionQuality::Balanced) => 12,
            (BurstKind::HitImpact, MotionQuality::Balanced) => 14,
            (BurstKind::MagicCast, MotionQuality::Balanced) => 16,
            (BurstKind::CorrectSpark, MotionQuality::Balanced) => 18,
            (BurstKind::GoldCoins, MotionQuality::Balanced) => 18,
            (BurstKind::VictoryConfetti, MotionQuality::Balanced) => 24,
            (BurstKind::WrongSmoke, MotionQuality::Full) => 18,
            (BurstKind::HitImpact, MotionQuality::Full) => 22,
            (BurstKind::MagicCast, MotionQuality::Full) => 24,
            (BurstKind::CorrectSpark, MotionQuality::Full) => 28,
            (BurstKind::GoldCoins, MotionQuality::Full) => 28,
            (BurstKind::VictoryConfetti, MotionQuality::Full) => 36,
        };
        self.spawn_burst_particles(kind, center, count);
    }

    /// Picu teks umpan balik mengambang (`PressStart2P` + outline gelap 4-arah).
    pub fn trigger_popup(&mut self, text: impl Into<String>, color: Color32, origin: Option<Pos2>) {
        if self.last_quality.is_minimal() {
            return;
        }
        let raw = text.into();
        let clean = theme::sanitize_display_text(&raw);
        let trimmed = clean.trim();
        if trimmed.is_empty() {
            return;
        }

        let mut pos = origin.unwrap_or_else(|| self.default_origin(0.38));
        // Geser sedikit ke atas bila ada popup lain yang sangat dekat agar tidak saling menimpa.
        for existing in &self.popups {
            if existing.age < 0.35
                && (existing.x - pos.x).abs() < 64.0
                && (existing.y - pos.y).abs() < 26.0
            {
                pos.y -= 28.0;
            }
        }
        let min_x = self.last_viewport.left() + 56.0;
        let max_x = (self.last_viewport.right() - 56.0).max(min_x);
        let min_y = self.last_viewport.top() + 52.0;
        let max_y = (self.last_viewport.bottom() - 72.0).max(min_y);
        pos.x = pos.x.clamp(min_x, max_x);
        pos.y = pos.y.clamp(min_y, max_y);

        if self.popups.len() >= MAX_POPUPS {
            self.popups.remove(0);
        }

        self.popups.push(FloatingPopup {
            text: trimmed.to_owned(),
            x: pos.x,
            y: pos.y,
            vy: -48.0,
            color,
            age: 0.0,
            max_age: 0.95,
            scale: 1.0,
        });
    }

    /// Picu getaran layar horizontal teredam (+ kilatan vignette tepi opsional).
    pub fn trigger_shake(&mut self, amplitude: f32, duration: f32, flash: Option<EdgeFlashKind>) {
        if self.last_quality.is_minimal() {
            return;
        }
        if amplitude.is_finite() && duration.is_finite() && amplitude > 0.0 && duration > 0.0 {
            self.shake_elapsed = 0.0;
            self.shake_duration = duration.clamp(0.05, 0.80);
            self.shake_amp = amplitude.clamp(1.0, 18.0);
        }
        if let Some(kind) = flash {
            let flash_dur = if duration.is_finite() && duration > 0.0 {
                duration.clamp(0.14, 0.55)
            } else {
                0.26
            };
            self.edge_flash = Some((kind, 0.0, flash_dur));
        }
    }

    /// Catat jawaban benar beruntun: menaikkan penghitung kombo dan memicu pantulan
    /// + popup `"KOMBO {n}x!"` / `"BERUNTUN {n}x!"` (bebas emoji) saat `n >= 2`.
    pub fn record_combo_hit(&mut self, origin: Option<Pos2>) -> u32 {
        self.combo_count = self.combo_count.saturating_add(1);
        if !self.last_quality.is_minimal() {
            self.combo_pop_at = Some(self.last_time.unwrap_or(0.0));
            if self.combo_count >= 2 {
                let (label, tint) = if self.combo_count >= 5 {
                    (format!("BERUNTUN {}x!", self.combo_count), color::ORANGE)
                } else {
                    (format!("KOMBO {}x!", self.combo_count), color::GOLD)
                };
                self.trigger_popup(label, tint, origin);
            }
        }
        self.combo_count
    }

    /// Atur ulang hitungan kombo ke 0 (mis. saat jawaban salah atau dialog ditutup).
    pub fn reset_combo(&mut self) {
        self.combo_count = 0;
        self.combo_pop_at = None;
    }

    /// Ambil jumlah kombo beruntun saat ini.
    #[inline]
    pub fn combo_count(&self) -> u32 {
        self.combo_count
    }

    /// Hitung faktor skala pantulan Duolingo (`1.0` saat tenang) untuk pil kombo pada waktu `now`.
    pub fn combo_pop_scale(&self, now: f64) -> f32 {
        if self.last_quality.is_minimal() {
            return 1.0;
        }
        let Some(started) = self.combo_pop_at else {
            return 1.0;
        };
        let elapsed = (now - started).max(0.0) as f32;
        let dur = COMBO_POP_SECS as f32;
        if elapsed >= dur {
            return 1.0;
        }
        let t = clamp01(elapsed / dur);
        let boost = (1.0 - t) * (1.0 - t) * (t * std::f32::consts::PI).sin();
        0.85 + 0.15 * ease_out_back(t) + 0.28 * boost
    }

    /// Picu hujan konfeti piksel multi-titik di sepertiga atas layar (kemenangan/level-up).
    pub fn trigger_confetti_shower(&mut self) {
        if self.last_quality.is_minimal() {
            return;
        }
        let per_point = match self.last_quality {
            MotionQuality::Minimal => return,
            MotionQuality::Balanced => 8,
            MotionQuality::Full => 12,
        };
        let vp = self.last_viewport;
        let anchors = [
            pos2(vp.left() + vp.width() * 0.20, vp.top() + vp.height() * 0.18),
            pos2(vp.left() + vp.width() * 0.50, vp.top() + vp.height() * 0.14),
            pos2(vp.left() + vp.width() * 0.80, vp.top() + vp.height() * 0.18),
        ];
        for anchor in anchors {
            self.spawn_burst_particles(BurstKind::VictoryConfetti, anchor, per_point);
        }
    }

    /// True jika ada partikel, teks mengambang, getaran, kilatan tepi, transisi layar,
    /// atau pantulan kombo yang masih aktif.
    #[inline]
    pub fn has_active_effects(&self) -> bool {
        !self.particles.is_empty()
            || !self.popups.is_empty()
            || self.shake_duration > 0.0
            || self.edge_flash.is_some()
            || self.screen_changed_at.is_some()
            || self.combo_pop_at.is_some()
    }

    /// Jumlah partikel aktif saat ini (untuk diagnostik & uji unit).
    #[inline]
    pub fn particle_count(&self) -> usize {
        self.particles.len()
    }

    /// Jumlah teks mengambang aktif saat ini (untuk diagnostik & uji unit).
    #[inline]
    pub fn popup_count(&self) -> usize {
        self.popups.len()
    }

    /// Serap seluruh VFX yang diantrekan lewat [`queue_burst`], [`queue_popup`],
    /// [`queue_shake`], dan [`queue_confetti`] tepat sebelum [`Self::paint_overlay`].
    pub fn drain_queued(&mut self, ctx: &Context) {
        let pending = ctx.data_mut(|d| {
            let slot = d.get_temp_mut_or_default::<PendingVfx>(pending_vfx_id());
            if slot.is_empty() {
                None
            } else {
                Some(std::mem::take(slot))
            }
        });

        if let Some(p) = pending {
            for b in p.bursts {
                self.trigger_burst(b.kind, b.origin);
            }
            for pop in p.popups {
                self.trigger_popup(pop.text, pop.color, pop.origin);
            }
            for sh in p.shakes {
                self.trigger_shake(sh.amplitude, sh.duration, sh.flash);
            }
            if p.confetti {
                self.trigger_confetti_shower();
            }
        }

        if self.has_active_effects() {
            request_active_frame(ctx);
        }
    }

    /// Gambar seluruh partikel, teks mengambang, dan kilatan tepi pada lapisan
    /// `Order::Foreground` non-interaktif yang selalu berada di atas modal.
    pub fn paint_overlay(&self, ctx: &Context) {
        if self.particles.is_empty() && self.popups.is_empty() && self.edge_flash.is_none() {
            return;
        }

        let vp = resolve_viewport(ctx);
        if !vp.is_positive() {
            return;
        }

        let area_resp = egui::Area::new(egui::Id::unique("pixel_motion_vfx_overlay"))
            .order(egui::Order::Foreground)
            .fixed_pos(vp.min)
            .default_size(vp.size())
            .constrain(false)
            .movable(false)
            .interactable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_min_size(vp.size());
                ui.set_max_size(vp.size());
                let painter = ui.painter_at(vp);

                if let Some((kind, elapsed, duration)) = self.edge_flash {
                    paint_edge_flash(&painter, vp, kind, elapsed, duration);
                }

                for particle in &self.particles {
                    paint_particle(&painter, particle);
                }

                for popup in &self.popups {
                    paint_floating_popup(&painter, popup);
                }
            });

        ctx.move_to_top(area_resp.response.layer_id);
    }

    /// Hapus seluruh VFX aktif dan atur ulang kombo (untuk reset atau perpindahan sesi).
    pub fn clear(&mut self) {
        self.particles.clear();
        self.popups.clear();
        self.shake_elapsed = 0.0;
        self.shake_duration = 0.0;
        self.shake_amp = 0.0;
        self.edge_flash = None;
        self.screen_changed_at = None;
        self.combo_count = 0;
        self.combo_pop_at = None;
    }

    #[inline]
    fn default_origin(&self, y_frac: f32) -> Pos2 {
        pos2(
            self.last_viewport.center().x,
            self.last_viewport.top() + self.last_viewport.height() * y_frac,
        )
    }

    /// Xorshift64 deterministik cepat tanpa dependensi eksternal.
    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        if x == 0 {
            x = 0x9E37_79B9_7F4A_7C15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    /// Nilai acak seragam di rentang `0.0..1.0`.
    #[inline]
    fn next_f32(&mut self) -> f32 {
        // Ambil 24 bit atas untuk mantissa f32 penuh tanpa bias.
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }

    /// Nilai acak di rentang `min..=max`.
    #[inline]
    fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }

    fn spawn_burst_particles(&mut self, kind: BurstKind, origin: Pos2, count: usize) {
        if count == 0 {
            return;
        }
        let capped_count = count.min(MAX_PARTICLES);
        let projected = self.particles.len().saturating_add(capped_count);
        if projected > MAX_PARTICLES {
            let drop_n = projected - MAX_PARTICLES;
            let actual_drop = drop_n.min(self.particles.len());
            self.particles.drain(0..actual_drop);
        }

        for i in 0..capped_count {
            let angle = self.range_f32(0.0, std::f32::consts::TAU);
            let twinkle_phase = self.range_f32(0.0, std::f32::consts::TAU);

            let particle = match kind {
                BurstKind::CorrectSpark => {
                    let speed = self.range_f32(75.0, 210.0);
                    let palette = [color::GREEN, color::GOLD, color::CREAM, color::CYAN];
                    let color = palette[i % palette.len()];
                    let shape = if i % 3 == 0 {
                        ParticleShape::StarPlus
                    } else if i % 3 == 1 {
                        ParticleShape::Diamond
                    } else {
                        ParticleShape::PixelSquare
                    };
                    PixelParticle {
                        x: origin.x + self.range_f32(-8.0, 8.0),
                        y: origin.y + self.range_f32(-6.0, 6.0),
                        vx: angle.cos() * speed,
                        vy: angle.sin() * speed - self.range_f32(45.0, 105.0),
                        gravity: 240.0,
                        drag: 1.8,
                        size: self.range_f32(4.0, 7.0),
                        color,
                        shape,
                        age: 0.0,
                        max_age: self.range_f32(0.45, 0.78),
                        twinkle_phase,
                    }
                }
                BurstKind::HitImpact => {
                    let speed = self.range_f32(95.0, 250.0);
                    let palette = [color::RED, color::ORANGE, color::GOLD, color::CREAM];
                    let color = palette[i % palette.len()];
                    let shape = if i % 2 == 0 {
                        ParticleShape::PixelSquare
                    } else {
                        ParticleShape::Diamond
                    };
                    PixelParticle {
                        x: origin.x + self.range_f32(-6.0, 6.0),
                        y: origin.y + self.range_f32(-6.0, 6.0),
                        vx: angle.cos() * speed,
                        vy: angle.sin() * speed - 35.0,
                        gravity: 280.0,
                        drag: 2.4,
                        size: self.range_f32(4.0, 7.0),
                        color,
                        shape,
                        age: 0.0,
                        max_age: self.range_f32(0.32, 0.56),
                        twinkle_phase,
                    }
                }
                BurstKind::WrongSmoke => {
                    let speed = self.range_f32(28.0, 88.0);
                    let palette = [
                        color::RED,
                        color::MUTED,
                        color::PANEL_LIGHT,
                        color::BORDER_LIGHT,
                    ];
                    let color = palette[i % palette.len()];
                    PixelParticle {
                        x: origin.x + self.range_f32(-14.0, 14.0),
                        y: origin.y + self.range_f32(-6.0, 6.0),
                        vx: angle.cos() * speed,
                        vy: -self.range_f32(25.0, 72.0),
                        gravity: -28.0,
                        drag: 3.1,
                        size: self.range_f32(4.0, 8.0),
                        color,
                        shape: ParticleShape::PixelSquare,
                        age: 0.0,
                        max_age: self.range_f32(0.45, 0.72),
                        twinkle_phase,
                    }
                }
                BurstKind::GoldCoins => {
                    let vx = self.range_f32(-115.0, 115.0);
                    let vy = -self.range_f32(145.0, 255.0);
                    let palette = [color::GOLD, color::ORANGE, color::CREAM];
                    let color = palette[i % palette.len()];
                    let shape = if i % 4 == 0 {
                        ParticleShape::StarPlus
                    } else {
                        ParticleShape::Coin
                    };
                    PixelParticle {
                        x: origin.x + self.range_f32(-12.0, 12.0),
                        y: origin.y + self.range_f32(-4.0, 4.0),
                        vx,
                        vy,
                        gravity: 460.0,
                        drag: 0.9,
                        size: self.range_f32(5.0, 8.0),
                        color,
                        shape,
                        age: 0.0,
                        max_age: self.range_f32(0.58, 0.92),
                        twinkle_phase,
                    }
                }
                BurstKind::VictoryConfetti => {
                    let vx = self.range_f32(-145.0, 145.0);
                    let vy = -self.range_f32(60.0, 195.0);
                    let palette = [
                        color::GOLD,
                        color::GREEN,
                        color::CYAN,
                        color::PURPLE_LIGHT,
                        color::ORANGE,
                        color::CREAM,
                    ];
                    let color = palette[i % palette.len()];
                    let shape = match i % 3 {
                        0 => ParticleShape::PixelSquare,
                        1 => ParticleShape::Diamond,
                        _ => ParticleShape::StarPlus,
                    };
                    PixelParticle {
                        x: origin.x + self.range_f32(-18.0, 18.0),
                        y: origin.y + self.range_f32(-8.0, 8.0),
                        vx,
                        vy,
                        gravity: 165.0,
                        drag: 1.9,
                        size: self.range_f32(4.0, 7.0),
                        color,
                        shape,
                        age: 0.0,
                        max_age: self.range_f32(0.75, 1.15),
                        twinkle_phase,
                    }
                }
                BurstKind::MagicCast => {
                    let speed = self.range_f32(55.0, 165.0);
                    let palette = [
                        color::PURPLE,
                        color::PURPLE_LIGHT,
                        color::CYAN,
                        color::CREAM,
                    ];
                    let color = palette[i % palette.len()];
                    let shape = if i % 2 == 0 {
                        ParticleShape::StarPlus
                    } else {
                        ParticleShape::Diamond
                    };
                    PixelParticle {
                        x: origin.x + self.range_f32(-10.0, 10.0),
                        y: origin.y + self.range_f32(-10.0, 10.0),
                        vx: angle.cos() * speed,
                        vy: angle.sin() * speed - self.range_f32(20.0, 65.0),
                        gravity: 30.0,
                        drag: 2.1,
                        size: self.range_f32(4.0, 7.0),
                        color,
                        shape,
                        age: 0.0,
                        max_age: self.range_f32(0.55, 0.88),
                        twinkle_phase,
                    }
                }
            };

            self.particles.push(particle);
        }
    }
}

// ============================================================================
// HELPER RENDERING OVERLAY (PARTIKEL, POPUP, KILATAN VIGNETTE)
// ============================================================================

fn resolve_viewport(ctx: &Context) -> Rect {
    let raw_vp = ctx.viewport_rect();
    if raw_vp.width() > 1.0 && raw_vp.height() > 1.0 {
        raw_vp
    } else {
        ctx.content_rect()
    }
}

#[inline]
fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

#[inline]
fn scale_alpha(c: Color32, factor: f32) -> Color32 {
    let a = ((c.a() as f32) * clamp01(factor)).round().clamp(0.0, 255.0) as u8;
    with_alpha(c, a)
}

/// Pilih `PressStart2P` jika terdaftar di `ctx`, atau fallback aman ke `Proportional`
/// agar uji unit tanpa `theme::install_theme` tidak pernah panic.
fn safe_pixel_font(painter: &Painter, size: f32) -> FontId {
    let pixel_family = FontFamily::Name(theme::FONT_PIXEL.into());
    let has_pixel = painter
        .ctx()
        .fonts_mut(|fonts| fonts.families().contains(&pixel_family));
    if has_pixel {
        FontId::new(size, pixel_family)
    } else {
        FontId::proportional(size)
    }
}

fn paint_edge_flash(
    painter: &Painter,
    vp: Rect,
    kind: EdgeFlashKind,
    elapsed: f32,
    duration: f32,
) {
    if duration <= 0.0 || elapsed >= duration {
        return;
    }
    let remain = 1.0 - clamp01(elapsed / duration);
    let fade = remain * remain;
    let (base, max_alpha) = match kind {
        EdgeFlashKind::HitRed => (color::RED, 80.0_f32),
        EdgeFlashKind::VictoryGold => (color::GOLD, 64.0_f32),
        EdgeFlashKind::MagicPurple => (color::PURPLE_LIGHT, 68.0_f32),
    };

    // 3 lapisan bingkai piksel bertingkat di tepi layar (halus, tidak menutup teks tengah).
    let bands = [(6.0_f32, 1.0_f32), (12.0, 0.45), (20.0, 0.18)];
    for (thickness, weight) in bands {
        let a = (max_alpha * fade * weight).round().clamp(0.0, 255.0) as u8;
        if a == 0 {
            continue;
        }
        let tint = with_alpha(base, a);
        // Atas
        painter.rect_filled(
            Rect::from_min_max(vp.left_top(), pos2(vp.right(), vp.top() + thickness)),
            0.0,
            tint,
        );
        // Bawah
        painter.rect_filled(
            Rect::from_min_max(pos2(vp.left(), vp.bottom() - thickness), vp.right_bottom()),
            0.0,
            tint,
        );
        // Kiri (di antara atas & bawah agar sudut tidak bertumpuk ganda)
        let inner_top = vp.top() + thickness;
        let inner_bottom = (vp.bottom() - thickness).max(inner_top);
        painter.rect_filled(
            Rect::from_min_max(pos2(vp.left(), inner_top), pos2(vp.left() + thickness, inner_bottom)),
            0.0,
            tint,
        );
        // Kanan
        painter.rect_filled(
            Rect::from_min_max(
                pos2(vp.right() - thickness, inner_top),
                pos2(vp.right(), inner_bottom),
            ),
            0.0,
            tint,
        );
    }
}

fn paint_particle(painter: &Painter, p: &PixelParticle) {
    if p.max_age <= 0.0 || p.age >= p.max_age {
        return;
    }
    let life = clamp01(p.age / p.max_age);
    let fade = if life > 0.65 {
        1.0 - (life - 0.65) / 0.35
    } else {
        1.0
    };
    let twinkle = match p.shape {
        ParticleShape::StarPlus | ParticleShape::Diamond => {
            0.72 + 0.28 * ((p.age * 16.0 + p.twinkle_phase).sin() * 0.5 + 0.5)
        }
        _ => 1.0,
    };
    let alpha_factor = clamp01(fade * twinkle);
    if alpha_factor <= 0.02 {
        return;
    }

    let col = scale_alpha(p.color, alpha_factor);
    let cx = pixel_snap(p.x);
    let cy = pixel_snap(p.y);
    let sz = pixel_snap(p.size).max(2.0);

    match p.shape {
        ParticleShape::PixelSquare => {
            let r = Rect::from_center_size(pos2(cx, cy), vec2(sz, sz));
            painter.rect_filled(r, 0.0, col);
            if sz >= 5.0 {
                let hi = scale_alpha(color::CREAM, alpha_factor * 0.55);
                painter.rect_filled(Rect::from_min_size(r.min, vec2(2.0, 2.0)), 0.0, hi);
            }
        }
        ParticleShape::Diamond => {
            let u = (sz / 3.0).round().max(2.0);
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy), vec2(u * 3.0, u)),
                0.0,
                col,
            );
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy - u), vec2(u, u)),
                0.0,
                col,
            );
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy + u), vec2(u, u)),
                0.0,
                col,
            );
        }
        ParticleShape::StarPlus => {
            let arm = (sz * 0.45).round().max(2.0);
            let thick = (sz * 0.28).round().max(2.0);
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy), vec2(arm * 2.0 + thick, thick)),
                0.0,
                col,
            );
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy), vec2(thick, arm * 2.0 + thick)),
                0.0,
                col,
            );
            let core = scale_alpha(color::CREAM, alpha_factor);
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy), vec2(thick, thick)),
                0.0,
                core,
            );
        }
        ParticleShape::Coin => {
            let spin = (p.age * 11.0 + p.twinkle_phase).cos().abs().max(0.32);
            let w = (sz * spin).round().max(2.0);
            let h = sz.max(4.0);
            let rim = scale_alpha(color::GOLD_DARK, alpha_factor);
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy), vec2(w + 2.0, h + 2.0)),
                0.0,
                rim,
            );
            painter.rect_filled(
                Rect::from_center_size(pos2(cx, cy), vec2(w, h)),
                0.0,
                col,
            );
            if w >= 4.0 {
                let glint = scale_alpha(color::CREAM, alpha_factor * 0.85);
                painter.rect_filled(
                    Rect::from_center_size(pos2(cx - 1.0, cy - 1.0), vec2(2.0, 2.0)),
                    0.0,
                    glint,
                );
            }
        }
    }
}

fn paint_floating_popup(painter: &Painter, pop: &FloatingPopup) {
    if pop.max_age <= 0.0 || pop.age >= pop.max_age {
        return;
    }
    let life = clamp01(pop.age / pop.max_age);
    let fade = if life > 0.68 {
        1.0 - (life - 0.68) / 0.32
    } else {
        1.0
    };
    if fade <= 0.02 {
        return;
    }

    let pop_t = clamp01(pop.age / 0.18);
    let pop_anim = 0.72 + 0.28 * ease_out_back(pop_t);
    let font_size = (11.5 * pop.scale * pop_anim).clamp(8.5, 20.0);
    let font = safe_pixel_font(painter, font_size);

    let outline = scale_alpha(color::BORDER_DARK, fade);
    let fg = scale_alpha(pop.color, fade);
    let fg_galley = painter.layout_no_wrap(pop.text.clone(), font.clone(), fg);
    let outline_galley = painter.layout_no_wrap(pop.text.clone(), font, outline);
    let text_size = fg_galley.size();

    let pad_x = 6.0_f32;
    let pad_y = 3.0_f32;
    let badge_w = pixel_snap(text_size.x + pad_x * 2.0);
    let badge_h = pixel_snap(text_size.y + pad_y * 2.0);

    let mut cx = pixel_snap(pop.x);
    let cy = pixel_snap(pop.y);
    let clip = painter.clip_rect();
    if clip.width().is_finite() && clip.width() > badge_w + 8.0 {
        let half_w = badge_w * 0.5 + 4.0;
        cx = pixel_snap(cx.clamp(clip.left() + half_w, clip.right() - half_w));
    }

    // Lencana piksel gelap 16-bit ringkas (padding 6 dp X / 3 dp Y) + border 1.5 px
    // bertinta warna popup agar teks tetap 100% terbaca di atas bilah progres / judul modal.
    let badge_rect = Rect::from_center_size(pos2(cx, cy), vec2(badge_w, badge_h));
    let bg_alpha = (215.0 * fade).round().clamp(0.0, 255.0) as u8;
    let badge_bg = Color32::from_rgba_unmultiplied(0x0d, 0x0a, 0x1a, bg_alpha);
    painter.rect_filled(badge_rect, 0.0, badge_bg);
    painter.rect_stroke(
        badge_rect,
        0.0,
        egui::Stroke::new(1.5, fg),
        egui::StrokeKind::Outside,
    );

    let text_origin = pos2(
        pixel_snap(cx - text_size.x * 0.5),
        pixel_snap(cy - text_size.y * 0.5),
    );
    // Garis tepi piksel gelap 4-arah + bayangan bawah agar teks sangat kontras.
    for (ox, oy) in [(-1.5, 0.0), (1.5, 0.0), (0.0, -1.5), (0.0, 1.5), (0.0, 2.5)] {
        painter.galley(text_origin + vec2(ox, oy), outline_galley.clone(), outline);
    }
    painter.galley(text_origin, fg_galley, fg);
}

// ============================================================================
// 5. PELUKIS ATMOSFER PIKSEL 16-BIT (AMAN CLIP & HORMATI `MotionQuality`)
// ============================================================================

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7FEB_352D);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846C_A68B);
    x ^= x >> 16;
    x
}

#[inline]
fn hash_unit(seed: u32) -> f32 {
    (hash_u32(seed) & 0xFFFF) as f32 / 65535.0
}

/// Gambar sepasang obor dinding dungeon 16-bit simetris di sudut kiri/kanan atas `rect`
/// dengan api berkedip multi-langkah + 4 bara melayang (statis tajam di `Minimal`).
pub fn paint_dungeon_torches(painter: &Painter, rect: Rect, f: FrameMotionCtx) {
    if !rect.is_positive() || rect.width() < 48.0 || rect.height() < 28.0 {
        return;
    }
    let p = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let u = (rect.height() / 22.0).clamp(2.0, 3.0).round();
    let inset_x = (u * 5.0).min(rect.width() * 0.16);
    let top_y = rect.top() + (u * 6.5).min(rect.height() * 0.45);

    let anchors = [
        (pos2(pixel_snap(rect.left() + inset_x), pixel_snap(top_y)), 0u32),
        (pos2(pixel_snap(rect.right() - inset_x), pixel_snap(top_y)), 2u32),
    ];

    let base_step = if f.quality.is_minimal() {
        0u32
    } else {
        (f.now * 8.0).floor().max(0.0) as u32
    };

    let wood = Color32::from_rgb(0x7c, 0x4a, 0x24);
    let wood_dark = Color32::from_rgb(0x4b, 0x29, 0x14);
    let iron = Color32::from_rgb(0x4c, 0x43, 0x6b);

    for (idx, (anchor, phase_offset)) in anchors.into_iter().enumerate() {
        let step = (base_step + phase_offset) % 4;
        let tip_dx = match step {
            1 => u,
            3 => -u,
            _ => 0.0,
        };
        let surge = if step == 2 { u } else { 0.0 };

        // Halo cahaya hangat berundak di belakang api.
        let glow_alpha = if f.quality.is_minimal() {
            24u8
        } else {
            match step {
                2 => 34,
                0 => 28,
                _ => 22,
            }
        };
        p.rect_filled(
            Rect::from_center_size(
                pos2(anchor.x, anchor.y - u * 1.5),
                vec2(u * 9.0, u * 9.0),
            ),
            0.0,
            with_alpha(color::ORANGE, glow_alpha / 2),
        );
        p.rect_filled(
            Rect::from_center_size(
                pos2(anchor.x, anchor.y - u * 1.5),
                vec2(u * 5.0, u * 5.0),
            ),
            0.0,
            with_alpha(color::GOLD, glow_alpha),
        );

        // Dudukan besi & gagang kayu obor.
        p.rect_filled(
            Rect::from_center_size(pos2(anchor.x, anchor.y + u * 2.5), vec2(u * 3.0, u)),
            0.0,
            iron,
        );
        p.rect_filled(
            Rect::from_center_size(pos2(anchor.x, anchor.y + u * 3.5), vec2(u * 2.0, u * 4.0)),
            0.0,
            wood,
        );
        p.rect_filled(
            Rect::from_center_size(
                pos2(anchor.x + u * 0.5, anchor.y + u * 3.5),
                vec2(u, u * 4.0),
            ),
            0.0,
            wood_dark,
        );
        // Mangkuk bara.
        p.rect_filled(
            Rect::from_center_size(pos2(anchor.x, anchor.y + u), vec2(u * 3.0, u)),
            0.0,
            color::BORDER_DARK,
        );

        // Lidah api berlapis (merah -> oranye -> emas -> krem).
        p.rect_filled(
            Rect::from_center_size(pos2(anchor.x, anchor.y - u * 0.5), vec2(u * 3.0, u * 2.0)),
            0.0,
            color::RED,
        );
        p.rect_filled(
            Rect::from_center_size(
                pos2(anchor.x + tip_dx * 0.5, anchor.y - u * 2.0 - surge * 0.5),
                vec2(u * 2.0, u * 2.0 + surge),
            ),
            0.0,
            color::ORANGE,
        );
        p.rect_filled(
            Rect::from_center_size(pos2(anchor.x, anchor.y - u), vec2(u * 2.0, u * 1.5)),
            0.0,
            color::GOLD,
        );
        p.rect_filled(
            Rect::from_center_size(pos2(anchor.x, anchor.y - u * 0.5), vec2(u, u)),
            0.0,
            color::CREAM,
        );
        p.rect_filled(
            Rect::from_center_size(
                pos2(anchor.x + tip_dx, anchor.y - u * 3.5 - surge),
                vec2(u, u),
            ),
            0.0,
            color::GOLD,
        );

        // 2 bara oranye/emas naik per obor (total 4 bara) saat bukan Minimal.
        if !f.quality.is_minimal() {
            for e in 0..2u32 {
                let speed = 0.65 + (e as f64) * 0.25;
                let phase = ((idx as f64) * 0.37 + (e as f64) * 0.53) % 1.0;
                let frac = ((f.now * speed + phase) % 1.0) as f32;
                let ex = pixel_snap(anchor.x + ((frac * 6.0 + e as f32 * 2.0).sin() * u * 1.6));
                let ey = pixel_snap(anchor.y - u * 3.0 - frac * u * 7.0);
                let alpha = ((1.0 - frac) * 220.0).round().clamp(0.0, 255.0) as u8;
                let ember_col = if e == 0 { color::GOLD } else { color::ORANGE };
                p.rect_filled(
                    Rect::from_center_size(pos2(ex, ey), vec2(u, u)),
                    0.0,
                    with_alpha(ember_col, alpha),
                );
            }
        }
    }

    if !f.quality.is_minimal() {
        request_ambient_frame(painter.ctx());
    }
}

/// Gambar debu rune arcane 2–3 px yang melayang perlahan di dalam portal Lantai 7 DLC
/// & header boss (no-op di `Minimal`).
pub fn paint_arcane_motes(painter: &Painter, rect: Rect, accent: Color32, f: FrameMotionCtx) {
    if f.quality.is_minimal() || !rect.is_positive() || rect.width() < 24.0 || rect.height() < 16.0
    {
        return;
    }

    let p = painter.with_clip_rect(painter.clip_rect().intersect(rect));
    let count: u32 = match f.quality {
        MotionQuality::Minimal => return,
        MotionQuality::Balanced => 10,
        MotionQuality::Full => 16,
    };

    for i in 0..count {
        let h_x = hash_unit(i.wrapping_mul(31).wrapping_add(7));
        let h_phase = hash_unit(i.wrapping_mul(73).wrapping_add(19));
        let h_speed = 0.18 + 0.16 * hash_unit(i.wrapping_mul(97).wrapping_add(3));

        let frac = ((f.now * f64::from(h_speed) + f64::from(h_phase)) % 1.0) as f32;
        let base_x = rect.left() + 6.0 + h_x * (rect.width() - 12.0).max(1.0);
        let sway = ((f.now as f32) * 1.8 + h_phase * std::f32::consts::TAU).sin() * 4.0;
        let x = pixel_snap(base_x + sway);
        let y = pixel_snap(rect.bottom() - 4.0 - frac * (rect.height() - 8.0).max(1.0));

        let env = (frac * std::f32::consts::PI).sin();
        let twinkle = 0.65 + 0.35 * ((f.now as f32 * 4.5 + h_phase * 9.0).sin() * 0.5 + 0.5);
        let alpha = (env * twinkle * 195.0).round().clamp(0.0, 255.0) as u8;
        if alpha < 8 {
            continue;
        }

        let sz = if i % 2 == 0 { 3.0 } else { 2.0 };
        if i % 3 == 0 {
            // Rune silang kecil 3px dengan inti krem.
            let col = with_alpha(accent, alpha);
            p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(sz * 2.0, 2.0)), 0.0, col);
            p.rect_filled(Rect::from_center_size(pos2(x, y), vec2(2.0, sz * 2.0)), 0.0, col);
            p.rect_filled(
                Rect::from_center_size(pos2(x, y), vec2(2.0, 2.0)),
                0.0,
                with_alpha(color::CREAM, alpha),
            );
        } else {
            p.rect_filled(
                Rect::from_center_size(pos2(x, y), vec2(sz, sz)),
                0.0,
                with_alpha(accent, alpha),
            );
        }
    }

    request_ambient_frame(painter.ctx());
}

/// Gambar api unggun 16-bit hidup (kayu bersilang, bara berpendar, lidah api berlapis,
/// serta percikan bara naik yang tinggi & kecerahannya mengikuti `intensity: 0.0..=1.0`).
pub fn paint_living_campfire(
    painter: &Painter,
    center: Pos2,
    scale: f32,
    intensity: f32,
    f: FrameMotionCtx,
) {
    if !scale.is_finite() || scale <= 0.05 {
        return;
    }

    let k = clamp01(intensity);
    let px = (scale * 3.0).clamp(2.0, 8.0).round();
    let cx = pixel_snap(center.x);
    let cy = pixel_snap(center.y);

    let step = if f.quality.is_minimal() {
        0u32
    } else {
        (f.now * 10.0).floor().max(0.0) as u32
    };
    let phase = step % 4;

    // 1. Pendar tanah hangat di sekitar perapian.
    let glow_scale = 0.55 + 0.45 * k;
    let glow_pulse = if f.quality.is_minimal() {
        1.0
    } else {
        0.90 + 0.10 * ((f.now as f32 * 5.0).sin() * 0.5 + 0.5)
    };
    let outer_a = (28.0 * glow_scale * glow_pulse).round().clamp(0.0, 255.0) as u8;
    let inner_a = (46.0 * glow_scale * glow_pulse).round().clamp(0.0, 255.0) as u8;
    painter.rect_filled(
        Rect::from_center_size(pos2(cx, cy + px * 2.5), vec2(px * 13.0, px * 4.0)),
        0.0,
        with_alpha(color::ORANGE, outer_a),
    );
    painter.rect_filled(
        Rect::from_center_size(pos2(cx, cy + px * 2.0), vec2(px * 8.0, px * 3.0)),
        0.0,
        with_alpha(color::GOLD, inner_a),
    );

    // 2. Batu perapian + kayu bersilang 16-bit.
    let log_main = Color32::from_rgb(0x78, 0x45, 0x20);
    let log_dark = Color32::from_rgb(0x4a, 0x27, 0x10);
    let log_hi = Color32::from_rgb(0x9b, 0x5d, 0x2e);
    let stone = Color32::from_rgb(0x4d, 0x45, 0x6e);

    // Kayu miring kiri-bawah ke kanan-atas & kanan-bawah ke kiri-atas (terundak piksel).
    for step_i in -3..=3 {
        let sx = cx + (step_i as f32) * px;
        let y_a = cy + px * 2.5 - (step_i as f32) * (px * 0.35);
        let y_b = cy + px * 2.5 + (step_i as f32) * (px * 0.35);
        painter.rect_filled(
            Rect::from_center_size(pos2(pixel_snap(sx), pixel_snap(y_a)), vec2(px * 1.4, px * 1.2)),
            0.0,
            log_dark,
        );
        painter.rect_filled(
            Rect::from_center_size(pos2(pixel_snap(sx), pixel_snap(y_b)), vec2(px * 1.4, px * 1.2)),
            0.0,
            log_main,
        );
    }
    painter.rect_filled(
        Rect::from_center_size(pos2(cx - px * 2.0, cy + px * 1.5), vec2(px * 2.0, px)),
        0.0,
        log_hi,
    );
    for sx in [-4.5, -2.0, 2.0, 4.5] {
        painter.rect_filled(
            Rect::from_center_size(pos2(pixel_snap(cx + sx * px), cy + px * 3.5), vec2(px * 2.0, px * 1.2)),
            0.0,
            stone,
        );
    }

    // 3. Hamparan bara menyala di atas kayu.
    let ember_bright = if phase % 2 == 0 {
        color::ORANGE
    } else {
        color::RED
    };
    painter.rect_filled(
        Rect::from_center_size(pos2(cx, cy + px * 1.5), vec2(px * 6.0, px * 1.2)),
        0.0,
        color::RED_DARK,
    );
    painter.rect_filled(
        Rect::from_center_size(pos2(cx, cy + px), vec2(px * 5.0, px)),
        0.0,
        ember_bright,
    );

    // 4. Lidah api berlapis (tinggi skala sesuai `intensity`).
    let flame_h = (3.5 + k * 4.5).round(); // 4..8 baris piksel
    let sway = match phase {
        1 => px,
        3 => -px,
        _ => 0.0,
    };
    let flicker_h = if phase == 2 { px } else { 0.0 };

    // Lapisan merah luar
    painter.rect_filled(
        Rect::from_center_size(
            pos2(cx, cy - px * (flame_h * 0.25)),
            vec2(px * (5.0 + k), px * (flame_h * 0.65)),
        ),
        0.0,
        color::RED,
    );
    // Lidah kiri & kanan untuk intensitas tinggi
    if k > 0.35 {
        let side_h = px * (2.0 + k * 2.0);
        painter.rect_filled(
            Rect::from_center_size(pos2(cx - px * 2.0, cy - side_h * 0.35 - sway * 0.3), vec2(px * 2.0, side_h)),
            0.0,
            color::RED,
        );
        painter.rect_filled(
            Rect::from_center_size(pos2(cx + px * 2.0, cy - side_h * 0.35 + sway * 0.3), vec2(px * 2.0, side_h)),
            0.0,
            color::ORANGE,
        );
    }
    // Lapisan oranye tengah
    painter.rect_filled(
        Rect::from_center_size(
            pos2(cx + sway * 0.5, cy - px * (flame_h * 0.42) - flicker_h * 0.5),
            vec2(px * (3.5 + k * 0.5), px * (flame_h * 0.65) + flicker_h),
        ),
        0.0,
        color::ORANGE,
    );
    // Ujung api bergoyang
    painter.rect_filled(
        Rect::from_center_size(
            pos2(cx + sway, cy - px * (flame_h * 0.85) - flicker_h),
            vec2(px * 1.5, px * 1.5),
        ),
        0.0,
        color::GOLD,
    );
    // Lapisan emas dalam
    painter.rect_filled(
        Rect::from_center_size(
            pos2(cx, cy - px * (flame_h * 0.2)),
            vec2(px * 3.0, px * (flame_h * 0.45)),
        ),
        0.0,
        color::GOLD,
    );
    // Inti putih-krem panas
    painter.rect_filled(
        Rect::from_center_size(pos2(cx, cy), vec2(px * 1.5, px * 1.8)),
        0.0,
        color::CREAM,
    );

    // 5. Percikan bara melayang ke atas (tidak jalan saat Minimal).
    if !f.quality.is_minimal() {
        let base_sparks = 3u32 + (k * 3.0).round() as u32;
        let spark_count = if matches!(f.quality, MotionQuality::Full) {
            base_sparks + 2
        } else {
            base_sparks
        };
        let rise_span = px * (6.0 + k * 6.0);
        for s in 0..spark_count {
            let phase_off = hash_unit(s.wrapping_mul(53).wrapping_add(11));
            let speed = 0.55 + 0.45 * hash_unit(s.wrapping_mul(89).wrapping_add(5));
            let frac = ((f.now * f64::from(speed) + f64::from(phase_off)) % 1.0) as f32;
            let spread = (hash_unit(s.wrapping_mul(17).wrapping_add(29)) - 0.5) * px * 5.5;
            let sx = pixel_snap(cx + spread + ((frac * 5.0 + s as f32).sin() * px * 1.2));
            let sy = pixel_snap(cy - px * (flame_h * 0.5) - frac * rise_span);
            let alpha = ((1.0 - frac) * 235.0).round().clamp(0.0, 255.0) as u8;
            let tint = if s % 2 == 0 {
                color::GOLD
            } else {
                color::ORANGE
            };
            painter.rect_filled(
                Rect::from_center_size(pos2(sx, sy), vec2(px, px)),
                0.0,
                with_alpha(tint, alpha),
            );
        }
        request_ambient_frame(painter.ctx());
    }
}

/// Gambar bintang piksel 4-arah berkedip di sekeliling tepi `rect` (trofi, Level-Up, banner Kemenangan).
pub fn paint_celebration_stars(painter: &Painter, rect: Rect, f: FrameMotionCtx) {
    if !rect.is_positive() || rect.width() < 24.0 || rect.height() < 16.0 {
        return;
    }
    let p = painter.with_clip_rect(painter.clip_rect().intersect(rect));

    // Posisi strategis di sepanjang tepi/sudut agar teks tengah tetap bersih.
    const ANCHORS: [(f32, f32); 10] = [
        (0.06, 0.16),
        (0.94, 0.16),
        (0.10, 0.84),
        (0.90, 0.84),
        (0.50, 0.08),
        (0.24, 0.12),
        (0.76, 0.12),
        (0.04, 0.50),
        (0.96, 0.50),
        (0.50, 0.92),
    ];

    let count = match f.quality {
        MotionQuality::Minimal => 4,
        MotionQuality::Balanced => 6,
        MotionQuality::Full => 10,
    };

    let palette = [color::GOLD, color::CREAM, color::CYAN, color::GREEN];

    for (idx, &(fx, fy)) in ANCHORS.iter().take(count).enumerate() {
        let sx = pixel_snap(rect.left() + rect.width() * fx);
        let sy = pixel_snap(rect.top() + rect.height() * fy);
        let base_col = palette[idx % palette.len()];

        let level = if f.quality.is_minimal() {
            1u8 // statis tenang
        } else {
            let wave = ((f.now * 3.8 + idx as f64 * 1.15).sin() * 0.5 + 0.5) as f32;
            if wave > 0.72 {
                2
            } else if wave > 0.35 {
                1
            } else {
                0
            }
        };

        match level {
            0 => {
                p.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(2.0, 2.0)),
                    0.0,
                    with_alpha(base_col, 130),
                );
            }
            1 => {
                p.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(6.0, 2.0)),
                    0.0,
                    with_alpha(base_col, 210),
                );
                p.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(2.0, 6.0)),
                    0.0,
                    with_alpha(base_col, 210),
                );
                p.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(2.0, 2.0)),
                    0.0,
                    color::CREAM,
                );
            }
            _ => {
                p.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(10.0, 2.0)),
                    0.0,
                    base_col,
                );
                p.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(2.0, 10.0)),
                    0.0,
                    base_col,
                );
                p.rect_filled(
                    Rect::from_center_size(pos2(sx, sy), vec2(4.0, 4.0)),
                    0.0,
                    color::CREAM,
                );
            }
        }
    }

    if !f.quality.is_minimal() {
        request_ambient_frame(painter.ctx());
    }
}

/// Gambar lencana kombo piksel ringkas bergaya Duolingo (`[Api Piksel] KOMBO 3x!`)
/// dengan skala pantulan `pop_scale` tanpa menggeser tata letak sekitar.
pub fn paint_combo_pill(ui: &mut Ui, combo: u32, pop_scale: f32, f: FrameMotionCtx) {
    if combo < 2 {
        return;
    }

    let (bg, border, text_col) = if combo >= 7 {
        (color::RED_BOX_BG, color::ORANGE, color::GOLD)
    } else if combo >= 4 {
        (color::GOLD_BOX_BG, color::GOLD, color::GOLD)
    } else {
        (color::GREEN_BOX_BG, color::GREEN, color::CREAM)
    };

    let sc = if f.quality.is_minimal() || !pop_scale.is_finite() {
        1.0
    } else {
        pop_scale.clamp(0.75, 1.35)
    };

    let label = format!("KOMBO {combo}x!");
    let base_font_size = 9.5_f32;
    let icon_w = 14.0_f32;
    let est_text_w = (label.chars().count() as f32) * base_font_size * 0.92;
    let pill_w = (icon_w + est_text_w + 22.0).clamp(96.0, ui.available_width().max(96.0));
    let pill_h = 26.0_f32;

    let (base_rect, _) = ui.allocate_exact_size(vec2(pill_w, pill_h), egui::Sense::hover());
    let draw_rect = Rect::from_center_size(
        base_rect.center(),
        vec2(pixel_snap(base_rect.width() * sc), pixel_snap(base_rect.height() * sc)),
    );

    let painter = ui.painter();
    // Bingkai luar gelap 2px + bingkai warna aksen 2px + isi gelap.
    painter.rect_filled(draw_rect.expand(2.0), 0.0, color::BORDER_DARK);
    painter.rect_filled(draw_rect, 0.0, border);
    let inner = draw_rect.shrink(2.0);
    painter.rect_filled(inner, 0.0, bg);
    // Sorot atas tipis 2px (bevel piksel 16-bit).
    painter.rect_filled(
        Rect::from_min_max(inner.left_top(), pos2(inner.right(), (inner.top() + 2.0).min(inner.bottom()))),
        0.0,
        with_alpha(border, 70),
    );

    // Ikon api piksel berkedip di sisi kiri.
    let flame_size = (icon_w * sc).clamp(11.0, 20.0);
    let flame_rect = Rect::from_center_size(
        pos2(inner.left() + 6.0 + flame_size * 0.5, inner.center().y),
        vec2(flame_size, flame_size),
    );
    paint_streak_flame_badge(painter, flame_rect, true, f);

    // Teks kombo (`PressStart2P` + bayangan gelap 1px, 0 emoji).
    let text_font = safe_pixel_font(painter, (base_font_size * sc).clamp(8.0, 14.0));
    let text_x = pixel_snap(flame_rect.right() + 5.0);
    let text_y = pixel_snap(inner.center().y);
    painter.text(
        pos2(text_x + 1.0, text_y + 1.0),
        Align2::LEFT_CENTER,
        &label,
        text_font.clone(),
        color::BORDER_DARK,
    );
    painter.text(
        pos2(text_x, text_y),
        Align2::LEFT_CENTER,
        &label,
        text_font,
        text_col,
    );

    if !f.quality.is_minimal() {
        request_ambient_frame(ui.ctx());
    }
}

/// Gambar ikon api streak piksel 8×8 berkedip (untuk Bilah Atas & Layar Camp).
pub fn paint_streak_flame_badge(painter: &Painter, rect: Rect, active: bool, f: FrameMotionCtx) {
    if !rect.is_positive() {
        return;
    }
    let side = rect.width().min(rect.height()).max(8.0);
    let square = Rect::from_center_size(rect.center(), vec2(side, side));
    let cell = side / 8.0;

    const DORMANT: [&str; 8] = [
        "........",
        "...m....",
        "..mm....",
        ".mddm...",
        ".mddm...",
        ".mddm...",
        "..dd....",
        "........",
    ];

    const ACTIVE_FRAMES: [[&str; 8]; 4] = [
        [
            "...o....",
            "..oo....",
            "..ogo...",
            ".roggo..",
            ".rogwgo.",
            ".rogwgr.",
            "..rggor.",
            "...rr...",
        ],
        [
            "....o...",
            "...oo...",
            "..ogo...",
            ".ooggo..",
            ".rogwgo.",
            ".rogwgr.",
            "..oggor.",
            "...rr...",
        ],
        [
            "...g....",
            "..oo....",
            ".rogo...",
            ".rogwgo.",
            ".rogwgo.",
            ".oogwgr.",
            "..rggor.",
            "...rr...",
        ],
        [
            "..o.....",
            "..oo....",
            "..ogo...",
            ".roggo..",
            ".rogwgo.",
            ".rogwgr.",
            "..rggor.",
            "...rr...",
        ],
    ];

    let rows: &[&str; 8] = if !active {
        &DORMANT
    } else if f.quality.is_minimal() {
        &ACTIVE_FRAMES[0]
    } else {
        let idx = ((f.now * 9.0).floor().max(0.0) as usize) % ACTIVE_FRAMES.len();
        &ACTIVE_FRAMES[idx]
    };

    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let tint = match ch {
                'r' => Some(color::RED),
                'o' => Some(color::ORANGE),
                'g' => Some(color::GOLD),
                'w' => Some(color::CREAM),
                'm' => Some(color::MUTED),
                'd' => Some(color::PANEL_LIGHT),
                _ => None,
            };
            if let Some(c) = tint {
                let min = square.min + vec2(x as f32 * cell, y as f32 * cell);
                painter.rect_filled(Rect::from_min_size(min, vec2(cell, cell)), 0.0, c);
            }
        }
    }

    if active && !f.quality.is_minimal() {
        request_ambient_frame(painter.ctx());
    }
}

// ============================================================================
// 6. UJI UNIT
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn test_raw_input(time: f64) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(390.0, 844.0))),
            time: Some(time),
            ..Default::default()
        }
    }

    #[test]
    fn motion_quality_resolve_covers_full_matrix() {
        // reduce_motion selalu menang menjadi Minimal.
        assert_eq!(
            MotionQuality::resolve(true, PerformanceMode::Low),
            MotionQuality::Minimal
        );
        assert_eq!(
            MotionQuality::resolve(true, PerformanceMode::Auto),
            MotionQuality::Minimal
        );
        assert_eq!(
            MotionQuality::resolve(true, PerformanceMode::High),
            MotionQuality::Minimal
        );

        // Tanpa reduce_motion, ikuti PerformanceMode.
        assert_eq!(
            MotionQuality::resolve(false, PerformanceMode::Low),
            MotionQuality::Minimal
        );
        assert_eq!(
            MotionQuality::resolve(false, PerformanceMode::Auto),
            MotionQuality::Balanced
        );
        assert_eq!(
            MotionQuality::resolve(false, PerformanceMode::High),
            MotionQuality::Full
        );

        assert_eq!(MotionQuality::Minimal.ambient_interval(), None);
        assert_eq!(
            MotionQuality::Balanced.ambient_interval(),
            Some(Duration::from_millis(62))
        );
        assert_eq!(
            MotionQuality::Full.ambient_interval(),
            Some(Duration::from_millis(33))
        );
    }

    #[test]
    fn easing_and_pixel_math_curves_match_contract() {
        assert_eq!(clamp01(-0.5), 0.0);
        assert_eq!(clamp01(0.5), 0.5);
        assert_eq!(clamp01(1.8), 1.0);
        assert_eq!(clamp01(f32::NAN), 0.0);

        assert!((ease_out_cubic(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
        assert!(ease_out_cubic(0.5) > 0.5);

        // ease_out_back melampaui 1.0 di tengah perjalanan lalu mendarat tepat di 1.0.
        assert!((ease_out_back(0.0) - 0.0).abs() < 1e-6);
        assert!(ease_out_back(0.55) > 1.05);
        assert!((ease_out_back(1.0) - 1.0).abs() < 1e-6);

        assert!((ease_in_out_quad(0.0) - 0.0).abs() < 1e-6);
        assert!((ease_in_out_quad(0.5) - 0.5).abs() < 1e-6);
        assert!((ease_in_out_quad(1.0) - 1.0).abs() < 1e-6);

        // damped_shake berosilasi di awal dan tepat 0.0 saat elapsed >= duration.
        let peak = damped_shake(0.0125, 0.30, 8.0, 20.0);
        assert!(peak.abs() > 4.0, "expected strong initial shake, got {peak}");
        assert_eq!(damped_shake(0.30, 0.30, 8.0, 20.0), 0.0);
        assert_eq!(damped_shake(0.50, 0.30, 8.0, 20.0), 0.0);
        assert_eq!(damped_shake(-0.1, 0.30, 8.0, 20.0), 0.0);

        assert_eq!(pixel_snap(12.4), 12.0);
        assert_eq!(pixel_snap(12.6), 13.0);
        assert_eq!(pixel_snap(f32::NAN), 0.0);

        // card_flip_scale_x simetris dan >= 0.04 di tengah.
        assert!((card_flip_scale_x(0.0) - 1.0).abs() < 1e-6);
        assert!((card_flip_scale_x(1.0) - 1.0).abs() < 1e-6);
        assert!((card_flip_scale_x(0.5) - 0.04).abs() < 1e-6);
        assert!((card_flip_scale_x(0.25) - card_flip_scale_x(0.75)).abs() < 1e-6);

        // card_flip_glint_alpha memuncak tajam di 0.5 dan 0 di ujung.
        assert_eq!(card_flip_glint_alpha(0.0), 0.0);
        assert_eq!(card_flip_glint_alpha(1.0), 0.0);
        assert!((card_flip_glint_alpha(0.5) - 1.0).abs() < 1e-6);
        assert!(card_flip_glint_alpha(0.25) < 0.2);
    }

    #[test]
    fn frame_ctx_defaults_to_settled_balanced_when_absent() {
        let ctx = Context::default();
        let f = frame_ctx(&ctx);
        assert_eq!(f.quality, MotionQuality::Balanced);
        assert_eq!(f.active_shake_x, 0.0);
        assert_eq!(f.screen_enter_t, 1.0);
        assert_eq!(f.screen_slide_y, 0.0);
    }

    #[test]
    fn motion_engine_lifecycle_expires_all_effects_to_zero_idle_drain() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let mut engine = MotionEngine::new();

        // Frame awal untuk inisialisasi waktu & viewport.
        let mut out = ctx.run_ui(test_raw_input(1.0), |ui| {
            let f = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            assert_eq!(f.quality, MotionQuality::Balanced);
            assert!(!engine.has_active_effects());
            flush_schedule(ui.ctx());
        });
        out.textures_delta.clear();

        // Picu ledakan, popup, getaran, dan kombo.
        engine.trigger_burst(BurstKind::CorrectSpark, Some(pos2(195.0, 280.0)));
        engine.trigger_popup("+25 XP", color::GOLD, Some(pos2(195.0, 260.0)));
        engine.trigger_shake(7.0, 0.25, Some(EdgeFlashKind::HitRed));
        assert_eq!(engine.record_combo_hit(Some(pos2(195.0, 240.0))), 1);
        assert_eq!(engine.record_combo_hit(Some(pos2(195.0, 240.0))), 2);
        assert!(engine.has_active_effects());
        assert!(engine.particle_count() >= 12);
        assert!(engine.popup_count() >= 2);
        assert!(engine.combo_pop_scale(1.08) > 1.0);

        // Majukan waktu bertahap 0.05 dtk selama 2.0 dtk (40 frame): seluruh efek wajib habis.
        let mut t = 1.0;
        for _ in 0..40 {
            t += 0.05;
            let mut step_out = ctx.run_ui(test_raw_input(t), |ui| {
                let _f = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
                engine.drain_queued(ui.ctx());
                engine.paint_overlay(ui.ctx());
                flush_schedule(ui.ctx());
            });
            step_out.textures_delta.clear();
        }

        assert!(
            !engine.has_active_effects(),
            "all transient VFX must expire so idle CPU/GPU returns to 0%"
        );
        assert_eq!(engine.particle_count(), 0);
        assert_eq!(engine.popup_count(), 0);
        assert_eq!(engine.combo_pop_scale(t), 1.0);

        // Pastikan frame tenang berikutnya tidak menjadwalkan repaint (Duration::MAX).
        let mut idle_out = ctx.run_ui(test_raw_input(t + 0.05), |ui| {
            let _f = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            engine.drain_queued(ui.ctx());
            engine.paint_overlay(ui.ctx());
            flush_schedule(ui.ctx());
        });
        idle_out.textures_delta.clear();
        let delay = idle_out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.repaint_delay);
        assert_eq!(delay, Some(Duration::MAX));
    }

    #[test]
    fn particle_pool_is_strictly_capped_at_96() {
        let ctx = Context::default();
        let mut engine = MotionEngine::new();
        let mut out = ctx.run_ui(test_raw_input(0.0), |ui| {
            let _ = engine.begin_frame(ui.ctx(), 0, false, PerformanceMode::High);
        });
        out.textures_delta.clear();

        for _ in 0..10 {
            engine.trigger_burst(BurstKind::VictoryConfetti, None);
            engine.trigger_confetti_shower();
            assert!(
                engine.particle_count() <= MAX_PARTICLES,
                "particle count {} exceeded cap {}",
                engine.particle_count(),
                MAX_PARTICLES
            );
        }
        assert_eq!(engine.particle_count(), MAX_PARTICLES);
    }

    #[test]
    fn minimal_mode_suppresses_particles_popups_shakes_and_ambient_repaints() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let mut engine = MotionEngine::new();

        // Warmup 2 frame agar layout egui tenang.
        for i in 0..2 {
            let mut out = ctx.run_ui(test_raw_input(i as f64 * 0.05), |ui| {
                let f = engine.begin_frame(ui.ctx(), 1, true, PerformanceMode::High);
                assert_eq!(f.quality, MotionQuality::Minimal);
                flush_schedule(ui.ctx());
            });
            out.textures_delta.clear();
        }

        // Trigger seluruh VFX di mode Minimal -> semua diabaikan.
        engine.trigger_burst(BurstKind::GoldCoins, None);
        engine.trigger_popup("+50 XP", color::GOLD, None);
        engine.trigger_shake(10.0, 0.4, Some(EdgeFlashKind::VictoryGold));
        engine.trigger_confetti_shower();
        assert_eq!(engine.record_combo_hit(None), 1);
        assert_eq!(engine.record_combo_hit(None), 2);
        assert!(!engine.has_active_effects());
        assert_eq!(engine.particle_count(), 0);
        assert_eq!(engine.popup_count(), 0);

        // Perpindahan layar di Minimal harus langsung selesai (tanpa slide).
        let mut out = ctx.run_ui(test_raw_input(0.20), |ui| {
            let f = engine.begin_frame(ui.ctx(), 2, true, PerformanceMode::High);
            assert_eq!(f.screen_enter_t, 1.0);
            assert_eq!(f.screen_slide_y, 0.0);
            assert_eq!(f.active_shake_x, 0.0);

            egui::CentralPanel::default().show(ui, |ui| {
                let rect = ui.max_rect();
                paint_dungeon_torches(ui.painter(), rect, f);
                paint_arcane_motes(ui.painter(), rect, color::PURPLE_LIGHT, f);
                paint_living_campfire(ui.painter(), rect.center(), 1.5, 0.8, f);
                paint_celebration_stars(ui.painter(), rect, f);
                paint_combo_pill(ui, 3, 1.2, f);
                paint_streak_flame_badge(
                    ui.painter(),
                    Rect::from_min_size(rect.min, vec2(20.0, 20.0)),
                    true,
                    f,
                );
            });
            flush_schedule(ui.ctx());
        });
        out.textures_delta.clear();

        let delay = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.repaint_delay);
        assert_eq!(
            delay,
            Some(Duration::MAX),
            "Minimal mode must schedule zero ambient repaints"
        );
    }

    #[test]
    fn queued_vfx_and_ambient_painters_work_end_to_end() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let mut engine = MotionEngine::new();

        // Warmup frame 0.
        let mut out0 = ctx.run_ui(test_raw_input(0.0), |ui| {
            let _ = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            flush_schedule(ui.ctx());
        });
        out0.textures_delta.clear();

        // Antrekan VFX melalui helper kontekstual tanpa &mut MotionEngine di dalam UI.
        let mut out1 = ctx.run_ui(test_raw_input(0.05), |ui| {
            let f = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            queue_burst(ui.ctx(), BurstKind::MagicCast, Some(pos2(180.0, 220.0)));
            queue_popup(ui.ctx(), "MANTRA AKTIF!", color::CYAN, Some(pos2(180.0, 200.0)));
            queue_shake(ui.ctx(), 5.0, 0.20, Some(EdgeFlashKind::MagicPurple));
            queue_confetti(ui.ctx());

            egui::CentralPanel::default().show(ui, |ui| {
                let rect = ui.max_rect();
                paint_dungeon_torches(ui.painter(), rect, f);
                paint_arcane_motes(ui.painter(), rect, color::CYAN, f);
                paint_living_campfire(ui.painter(), rect.center(), 1.2, 0.9, f);
                paint_celebration_stars(ui.painter(), rect, f);
                paint_combo_pill(ui, 4, 1.15, f);
                paint_streak_flame_badge(
                    ui.painter(),
                    Rect::from_min_size(rect.min, vec2(18.0, 18.0)),
                    true,
                    f,
                );
            });

            engine.drain_queued(ui.ctx());
            engine.paint_overlay(ui.ctx());
            flush_schedule(ui.ctx());
        });
        out1.textures_delta.clear();

        assert!(engine.has_active_effects());
        assert!(engine.particle_count() > 0);
        assert_eq!(engine.popup_count(), 1);
        let active_delay = out1
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.repaint_delay);
        assert_eq!(active_delay, Some(Duration::ZERO));

        // Bersihkan VFX lalu biarkan 1 frame settle setelah Area overlay dihapus oleh egui.
        engine.clear();
        assert!(!engine.has_active_effects());
        let mut settle_out = ctx.run_ui(test_raw_input(0.10), |ui| {
            let _ = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            flush_schedule(ui.ctx());
        });
        settle_out.textures_delta.clear();

        // Uji jadwal ambient Balanced (62 ms) vs Full (33 ms).
        let mut balanced_out = ctx.run_ui(test_raw_input(0.15), |ui| {
            let f = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            request_ambient_frame(ui.ctx());
            assert_eq!(f.quality, MotionQuality::Balanced);
            flush_schedule(ui.ctx());
        });
        balanced_out.textures_delta.clear();
        assert_eq!(
            balanced_out
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay),
            Some(Duration::from_millis(62))
        );

        let mut full_out = ctx.run_ui(test_raw_input(0.25), |ui| {
            let f = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::High);
            request_ambient_frame(ui.ctx());
            assert_eq!(f.quality, MotionQuality::Full);
            flush_schedule(ui.ctx());
        });
        full_out.textures_delta.clear();
        assert_eq!(
            full_out
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map(|v| v.repaint_delay),
            Some(Duration::from_millis(33))
        );
    }

    #[test]
    fn screen_transition_slides_smoothly_and_settles() {
        let ctx = Context::default();
        let mut engine = MotionEngine::new();

        let mut out0 = ctx.run_ui(test_raw_input(2.0), |ui| {
            let f = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
            assert_eq!(f.screen_enter_t, 1.0);
            assert_eq!(f.screen_slide_y, 0.0);
        });
        out0.textures_delta.clear();

        // Pindah ke layar 2 -> mulai transisi dari +10 dp.
        let mut out1 = ctx.run_ui(test_raw_input(2.05), |ui| {
            let f = engine.begin_frame(ui.ctx(), 2, false, PerformanceMode::Auto);
            assert_eq!(f.screen_enter_t, 0.0);
            assert_eq!(f.screen_slide_y, 10.0);
            assert!(engine.has_active_effects());
        });
        out1.textures_delta.clear();

        // Di tengah transisi (80 ms) -> sudah bergeser sebagian.
        let mut out2 = ctx.run_ui(test_raw_input(2.13), |ui| {
            let f = engine.begin_frame(ui.ctx(), 2, false, PerformanceMode::Auto);
            assert!(f.screen_enter_t > 0.5 && f.screen_enter_t < 1.0);
            assert!(f.screen_slide_y >= 0.0 && f.screen_slide_y < 10.0);
        });
        out2.textures_delta.clear();

        // Setelah >= 160 ms -> selesai tepat di 1.0 / 0.0 dp dan tidak lagi aktif.
        let mut out3 = ctx.run_ui(test_raw_input(2.25), |ui| {
            let f = engine.begin_frame(ui.ctx(), 2, false, PerformanceMode::Auto);
            assert_eq!(f.screen_enter_t, 1.0);
            assert_eq!(f.screen_slide_y, 0.0);
            assert!(!engine.has_active_effects());
        });
        out3.textures_delta.clear();
    }

    #[test]
    fn floating_popup_uses_center_band_origin_and_paints_dark_pixel_badge() {
        let ctx = Context::default();
        theme::install_theme(&ctx);
        let mut engine = MotionEngine::new();

        let mut warm = ctx.run_ui(test_raw_input(1.0), |ui| {
            let _ = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
        });
        warm.textures_delta.clear();

        engine.trigger_popup("TEPAT!", color::GREEN, None);
        assert_eq!(engine.popup_count(), 1);
        let expected_y = 844.0 * 0.38;
        assert!(
            (engine.popups[0].y - expected_y).abs() < 0.5,
            "default popup origin should sit at 0.38*height ({expected_y}), got {}",
            engine.popups[0].y
        );

        // Frame pertama membuat egui::Area overlay (sizing_pass), frame kedua melukis bentuk penuh.
        let mut out = egui::FullOutput::default();
        for t in [1.02, 1.05] {
            out = ctx.run_ui(test_raw_input(t), |ui| {
                let _ = engine.begin_frame(ui.ctx(), 1, false, PerformanceMode::Auto);
                engine.paint_overlay(ui.ctx());
            });
            out.textures_delta.clear();
        }

        let mut saw_dark_badge = false;
        let mut saw_colored_border = false;
        let mut saw_text = false;
        let expected_bg = Color32::from_rgba_unmultiplied(0x0d, 0x0a, 0x1a, 215);
        fn visit(
            shape: &egui::Shape,
            expected_bg: Color32,
            saw_dark_badge: &mut bool,
            saw_colored_border: &mut bool,
            saw_text: &mut bool,
        ) {
            match shape {
                egui::Shape::Vec(v) => {
                    for s in v {
                        visit(s, expected_bg, saw_dark_badge, saw_colored_border, saw_text);
                    }
                }
                egui::Shape::Rect(rs) => {
                    if rs.fill == expected_bg && rs.rect.width() > 30.0 && rs.rect.height() >= 14.0
                    {
                        *saw_dark_badge = true;
                    }
                    if rs.stroke.color == color::GREEN && (rs.stroke.width - 1.5).abs() < 0.1 {
                        *saw_colored_border = true;
                    }
                }
                egui::Shape::Text(ts) if ts.galley.text() == "TEPAT!" => {
                    *saw_text = true;
                }
                _ => {}
            }
        }
        for cs in &out.shapes {
            visit(
                &cs.shape,
                expected_bg,
                &mut saw_dark_badge,
                &mut saw_colored_border,
                &mut saw_text,
            );
        }
        assert!(saw_dark_badge, "floating popup must paint dark #0d0a1a badge backdrop");
        assert!(saw_colored_border, "floating popup must paint 1.5px tinted border");
        assert!(saw_text, "floating popup must paint popup text");
    }
}
