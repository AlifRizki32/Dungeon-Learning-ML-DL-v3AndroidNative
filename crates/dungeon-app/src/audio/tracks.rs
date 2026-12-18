//! 7 trek musik latar chiptune 16-bar (256 langkah, 4 suara) — port langsung
//! dari `src/audio/musicTracks.ts` dan `src/audio/musicMeta.ts` v2.
//!
//! Seluruh data trek disimpan sebagai array statis kompak di `.rodata`
//! (7 trek × 4 kanal × 256 byte ≈ 7 KB) tanpa alokasi heap dan tanpa berkas
//! `.wav`/`.mp3` statis.

/// Jumlah langkah per loop trek (16 bar × 16 langkah not seperenambelas).
pub const TRACK_STEPS: usize = 256;

/// Jumlah total trek musik latar v2.
pub const TRACK_COUNT: usize = 7;

/// Nilai nada untuk istirahat (rest / `.` / `-`).
pub const NOTE_REST: u8 = 0;

/// Nilai nada untuk menahan/menyambung nada sebelumnya (tie / `~`).
pub const NOTE_TIE: u8 = 0xFF;

/// Frekuensi cutoff low-pass bus bass bawaan v2 (`musicSequencer.ts`).
pub const BASS_LOWPASS_CUTOFF_HZ: f32 = 950.0;

/// Alias ringkas untuk keterbacaan tabel pola statis di bawah.
const R: u8 = NOTE_REST;
const T: u8 = NOTE_TIE;

/// Bentuk gelombang osilator chiptune.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Waveform {
    /// Gelombang kotak 50% duty cycle (standar Web Audio `square`).
    Square,
    /// Gelombang pulsa 25% duty cycle (warna suara NES klasik).
    Pulse25,
    /// Gelombang segitiga hangat (NES triangle).
    Triangle,
    /// Gelombang gigi gergaji tajam (boss & SFX serangan).
    Sawtooth,
    /// Gelombang sinus lembut (harmoni Title & Campfire Focus).
    Sine,
}

/// Jenis pukulan perkusi 8-bit/16-bit per langkah.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PercussionHit {
    None = 0,
    Kick = 1,
    Snare = 2,
    Hat = 3,
    Tom = 4,
}

const P0: PercussionHit = PercussionHit::None;
const PK: PercussionHit = PercussionHit::Kick;
const PS: PercussionHit = PercussionHit::Snare;
const PH: PercussionHit = PercussionHit::Hat;
const PT: PercussionHit = PercussionHit::Tom;

/// Identitas 7 tema musik latar Dungeon Learning v2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MusicTrack {
    #[default]
    Title,
    DungeonExplore,
    GuildHall,
    BossBattle,
    MasterTower,
    CampfireFocus,
    BossVictory,
}

impl MusicTrack {
    /// Urutan tampilan 7 trek pada halaman Pengaturan (cocok `MUSIC_THEME_META_LIST` v2).
    pub const ALL: [MusicTrack; TRACK_COUNT] = [
        MusicTrack::Title,
        MusicTrack::DungeonExplore,
        MusicTrack::CampfireFocus,
        MusicTrack::GuildHall,
        MusicTrack::BossBattle,
        MusicTrack::BossVictory,
        MusicTrack::MasterTower,
    ];

    /// Indeks stabil `0..TRACK_COUNT` untuk array per-trek (mis. posisi langkah tersimpan).
    #[inline]
    pub const fn index(self) -> usize {
        match self {
            MusicTrack::Title => 0,
            MusicTrack::DungeonExplore => 1,
            MusicTrack::GuildHall => 2,
            MusicTrack::BossBattle => 3,
            MusicTrack::MasterTower => 4,
            MusicTrack::CampfireFocus => 5,
            MusicTrack::BossVictory => 6,
        }
    }

    /// Pengenal kanonis trek (sama seperti `MusicThemeId` v2).
    #[inline]
    pub const fn id(self) -> &'static str {
        self.data().id
    }

    /// Judul trek berbahasa Indonesia (sama seperti `titleId` v2).
    #[inline]
    pub const fn title(self) -> &'static str {
        self.data().title
    }

    /// Subjudul konteks trek berbahasa Indonesia (sama seperti `subtitleId` v2).
    #[inline]
    pub const fn subtitle(self) -> &'static str {
        self.data().subtitle
    }

    /// Tempo dalam ketukan per menit (BPM).
    #[inline]
    pub const fn bpm(self) -> u16 {
        self.data().bpm
    }

    /// Jumlah langkah per ketukan (selalu 4 = not seperenambelas).
    #[inline]
    pub const fn steps_per_beat(self) -> u8 {
        self.data().steps_per_beat
    }

    /// Apakah trek selalu dimulai ulang dari langkah 0 saat berpindah tema
    /// (paritas `musicManager.ts`: Boss Battle & Boss Victory selalu mulai bersih).
    #[inline]
    pub const fn resets_to_start(self) -> bool {
        matches!(self, MusicTrack::BossBattle | MusicTrack::BossVictory)
    }

    /// Ambil definisi lengkap statis untuk trek ini (tanpa alokasi).
    #[inline]
    pub const fn data(self) -> &'static TrackData {
        match self {
            MusicTrack::Title => &TRACK_TITLE,
            MusicTrack::DungeonExplore => &TRACK_DUNGEON_EXPLORE,
            MusicTrack::GuildHall => &TRACK_GUILD_HALL,
            MusicTrack::BossBattle => &TRACK_BOSS_BATTLE,
            MusicTrack::MasterTower => &TRACK_MASTER_TOWER,
            MusicTrack::CampfireFocus => &TRACK_CAMPFIRE_FOCUS,
            MusicTrack::BossVictory => &TRACK_BOSS_VICTORY,
        }
    }

    /// Konversi ID atau alias v2 (`normalizeMusicThemeId` di `musicMeta.ts`) ke [`MusicTrack`].
    pub fn from_id(id: &str) -> Option<MusicTrack> {
        match id.trim() {
            "title" => Some(MusicTrack::Title),
            "dungeon_explore" | "dungeon_map" => Some(MusicTrack::DungeonExplore),
            "guild_hall" | "battle" => Some(MusicTrack::GuildHall),
            "boss_battle" => Some(MusicTrack::BossBattle),
            "master_tower" | "tower_summit" => Some(MusicTrack::MasterTower),
            "campfire_focus" => Some(MusicTrack::CampfireFocus),
            "boss_victory" => Some(MusicTrack::BossVictory),
            _ => None,
        }
    }

    /// Tentukan tema musik yang sesuai dengan kondisi layar/dialog game saat ini
    /// (port murni `resolveMusicThemeForState` dari `musicMeta.ts` v2).
    pub fn resolve_for_state(
        current_view: &str,
        active_floor_id: u32,
        selected_boss_floor_id: Option<u32>,
        defeated_bosses: &[String],
        scroll_only_topic_id: Option<&str>,
        is_boss_victory: bool,
    ) -> MusicTrack {
        // 1. Dialog Boss menimpa layar/lantai apa pun saat terbuka.
        if let Some(boss_floor) = selected_boss_floor_id {
            let boss_id = format!("boss-{boss_floor}");
            let won = is_boss_victory || defeated_bosses.iter().any(|b| b == &boss_id);
            return if won {
                MusicTrack::BossVictory
            } else {
                MusicTrack::BossBattle
            };
        }

        // 2. Layar Judul / Menu Utama.
        if current_view == "title" {
            return MusicTrack::Title;
        }

        // 3. Membaca scroll materi mandiri -> musik fokus api unggun.
        if scroll_only_topic_id.is_some() {
            return MusicTrack::CampfireFocus;
        }

        // 4. Camp, Ulasan Harian, dan Grimoire -> lo-fi hangat.
        if matches!(current_view, "camp" | "review" | "grimoire") {
            return MusicTrack::CampfireFocus;
        }

        // 5. Menara Master (Lantai 6 atau layar Tower).
        if current_view == "tower" || active_floor_id == 6 {
            return MusicTrack::MasterTower;
        }

        // 6. Aula Guild (Lantai 5).
        if active_floor_id == 5 {
            return MusicTrack::GuildHall;
        }

        // 7. Sayap GenAI & Agen (Lantai 7 DLC Opsional) & Eksplorasi Dungeon (Lantai 1-4, Dashboard, Inventory, Settings).
        if active_floor_id == 7 {
            return MusicTrack::DungeonExplore;
        }

        MusicTrack::DungeonExplore
    }
}

/// Definisi statis satu trek chiptune 4-kanal 16-bar (256 langkah).
#[derive(Debug, Clone, Copy)]
pub struct TrackData {
    pub track: MusicTrack,
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub bpm: u16,
    pub steps_per_beat: u8,
    pub lead_waveform: Waveform,
    pub harmony_waveform: Waveform,
    pub bass_waveform: Waveform,
    pub lead_volume: f32,
    pub harmony_volume: f32,
    pub bass_volume: f32,
    pub percussion_volume: f32,
    pub lead_cutoff_hz: f32,
    pub harmony_cutoff_hz: f32,
    /// Pola 256 langkah melodi utama (`0` = rest, `0xFF` = tie, `1..=127` = MIDI).
    pub lead: [u8; TRACK_STEPS],
    /// Pola 256 langkah harmoni/arpeggio.
    pub harmony: [u8; TRACK_STEPS],
    /// Pola 256 langkah bass.
    pub bass: [u8; TRACK_STEPS],
    /// Pola 256 langkah perkusi.
    pub percussion: [PercussionHit; TRACK_STEPS],
}

/// Konversi nomor nada MIDI (`1..=127`, A4 = 69 -> 440.0 Hz) menjadi frekuensi Hz.
/// Mengembalikan `0.0` untuk rest (`NOTE_REST`), tie (`NOTE_TIE`), atau di luar rentang MIDI.
#[inline]
pub fn midi_to_hz(note: u8) -> f32 {
    if note == NOTE_REST || note == NOTE_TIE || note > 127 {
        return 0.0;
    }
    440.0 * 2.0_f32.powf((note as f32 - 69.0) / 12.0)
}

/// Hitung berapa banyak langkah berturut-turut suatu nada ditahan lewat token tie (`NOTE_TIE`),
/// termasuk langkah pemicu awal (port `countTiedSteps` di `musicSequencer.ts`).
pub fn count_tied_steps(pattern: &[u8; TRACK_STEPS], step: usize) -> usize {
    let mut count = 1;
    let base = step % TRACK_STEPS;
    for offset in 1..TRACK_STEPS {
        if pattern[(base + offset) % TRACK_STEPS] == NOTE_TIE {
            count += 1;
        } else {
            break;
        }
    }
    count
}

pub static TRACK_TITLE: TrackData = TrackData {
    track: MusicTrack::Title,
    id: "title",
    title: "Gerbang Katakomba Kuno",
    subtitle: "Layar Judul & Menu Utama",
    bpm: 86,
    steps_per_beat: 4,
    lead_waveform: Waveform::Triangle,
    harmony_waveform: Waveform::Sine,
    bass_waveform: Waveform::Triangle,
    lead_volume: 0.135,
    harmony_volume: 0.085,
    bass_volume: 0.14,
    percussion_volume: 0.038,
    lead_cutoff_hz: 2500.0,
    harmony_cutoff_hz: 2200.0,
    lead: [
        74,  T,  T, 69, 65,  T, 67,  T, 69,  T,  T,  T, 74,  T, 76,  T,
        77,  T, 76,  T, 74,  T, 72,  T, 69,  T,  T,  T,  R,  R, 69, 72,
        70,  T, 69,  T, 67,  T, 70,  T, 74,  T, 72,  T, 67,  T, 69,  T,
        65,  T, 64,  T, 62,  T, 64,  T, 62,  T,  T,  T,  R,  R,  R,  R,
        77,  T,  T, 72, 69,  T, 70,  T, 72,  T,  T,  T, 77,  T, 79,  T,
        81,  T, 79,  T, 77,  T, 76,  T, 74,  T,  T,  T,  R,  R, 72, 74,
        70,  T, 74,  T, 77,  T, 76,  T, 74,  T, 72,  T, 70,  T, 69,  T,
        67,  T, 69,  T, 70,  T, 67,  T, 69,  T,  T,  T,  R,  R,  R,  R,
        74,  T, 76, 77, 69,  T, 67, 69, 74,  T,  T, 76, 77,  T, 79,  T,
        81,  T, 79, 77, 76,  T, 74, 72, 69,  T,  T,  T,  R,  R, 72, 74,
        70,  T, 72, 74, 67,  T, 70, 74, 77,  T, 76, 72, 67,  T, 69, 70,
        69,  T, 67,  T, 65,  T, 64,  T, 62,  T,  T,  T,  R,  R,  R,  R,
        69,  T,  T,  T,  R,  R, 67, 65, 64,  T,  T,  T,  R,  R, 65, 67,
        65,  T,  T,  T, 67,  T, 69,  T, 64,  T,  T,  T,  R,  R,  R,  R,
        67,  T,  T, 69, 70,  T, 69, 67, 69,  T,  T, 67, 65,  T, 64,  T,
        62,  T,  T,  T, 69,  T,  T,  T, 62,  T,  T,  T,  R,  R,  R,  R,
    ],
    harmony: [
        62, 65, 69, 74, 69, 65, 62, 65, 57, 62, 65, 69, 65, 62, 57, 62,
        58, 62, 65, 69, 65, 62, 58, 62, 57, 60, 64, 69, 64, 60, 57, 60,
        55, 58, 62, 67, 62, 58, 55, 58, 60, 64, 67, 70, 67, 64, 60, 64,
        53, 57, 60, 65, 57, 61, 64, 67, 62, 65, 69, 74, 69, 65, 62,  R,
        53, 57, 60, 65, 60, 57, 53, 57, 60, 64, 67, 72, 67, 64, 60, 64,
        62, 65, 69, 74, 69, 65, 62, 65, 60, 64, 67, 72, 67, 64, 60,  R,
        58, 62, 65, 70, 65, 62, 58, 62, 53, 57, 60, 65, 60, 57, 53, 57,
        55, 58, 62, 67, 62, 58, 55, 58, 57, 61, 64, 69, 64, 61, 57,  R,
        62, 65, 69, 74, 77, 74, 69, 65, 62, 65, 69, 74, 69, 65, 62, 65,
        58, 62, 65, 69, 74, 69, 65, 62, 57, 60, 64, 69, 72, 69, 64, 60,
        55, 58, 62, 67, 70, 67, 62, 58, 60, 64, 67, 72, 67, 64, 60, 64,
        53, 57, 60, 65, 57, 61, 64, 67, 62, 65, 69, 74, 69, 65, 62,  R,
        62,  T, 65,  T, 69,  T, 65,  T, 60,  T, 64,  T, 67,  T, 64,  T,
        58,  T, 62,  T, 65,  T, 62,  T, 57,  T, 61,  T, 64,  T, 61,  T,
        55,  T, 58,  T, 62,  T, 67,  T, 57,  T, 61,  T, 64,  T, 67,  T,
        62, 65, 69, 74, 69, 65, 62,  R, 62,  T,  T,  T,  R,  R,  R,  R,
    ],
    bass: [
        38,  T,  T,  T, 45,  T, 50,  T, 38,  T,  T,  T, 45,  T, 41,  T,
        34,  T,  T,  T, 41,  T, 46,  T, 33,  T,  T,  T, 40,  T, 45,  T,
        31,  T,  T,  T, 38,  T, 43,  T, 36,  T,  T,  T, 43,  T, 48,  T,
        41,  T, 38,  T, 33,  T, 45,  T, 38,  T,  T,  T, 38,  T,  R,  R,
        41,  T,  T,  T, 36,  T, 41,  T, 40,  T,  T,  T, 36,  T, 40,  T,
        38,  T,  T,  T, 45,  T, 38,  T, 36,  T,  T,  T, 43,  T, 36,  T,
        34,  T,  T,  T, 41,  T, 46,  T, 33,  T,  T,  T, 41,  T, 45,  T,
        31,  T,  T,  T, 38,  T, 43,  T, 33,  T,  T,  T, 40,  T, 45,  T,
        38,  T,  T, 45, 50,  T, 45,  T, 38,  T,  T, 41, 45,  T, 41,  T,
        34,  T,  T, 41, 46,  T, 41,  T, 33,  T,  T, 40, 45,  T, 43,  T,
        31,  T,  T, 38, 43,  T, 38,  T, 36,  T,  T, 43, 48,  T, 46,  T,
        41,  T, 38,  T, 33,  T, 37,  T, 38,  T,  T,  T, 38,  T,  R,  R,
        38,  T,  T,  T,  T,  T,  T,  T, 36,  T,  T,  T,  T,  T,  T,  T,
        34,  T,  T,  T,  T,  T,  T,  T, 33,  T,  T,  T,  T,  T,  T,  T,
        31,  T,  T,  T, 38,  T,  T,  T, 33,  T,  T,  T, 40,  T, 45,  T,
        38,  T,  T,  T, 33,  T,  T,  T, 38,  T,  T,  T,  R,  R,  R,  R,
    ],
    percussion: [
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, PH, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, PT, P0, PK, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, PT, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, PT, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, PH, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, PH, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, PH, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, PT, P0, PK, P0, P0, P0, P0, P0, P0, P0,
        P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, PT, P0,
        PK, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0,
    ],
};

pub static TRACK_DUNGEON_EXPLORE: TrackData = TrackData {
    track: MusicTrack::DungeonExplore,
    id: "dungeon_explore",
    title: "Lorong Rune & Algoritma",
    subtitle: "Eksplorasi Dungeon (Lantai 1–4 & DLC)",
    bpm: 108,
    steps_per_beat: 4,
    lead_waveform: Waveform::Square,
    harmony_waveform: Waveform::Triangle,
    bass_waveform: Waveform::Triangle,
    lead_volume: 0.105,
    harmony_volume: 0.08,
    bass_volume: 0.145,
    percussion_volume: 0.052,
    lead_cutoff_hz: 2400.0,
    harmony_cutoff_hz: 2100.0,
    lead: [
        69,  T, 72,  T, 76,  T, 74, 72, 71,  T, 67,  T, 71,  T, 74,  T,
        72,  T, 69,  T, 65,  T, 69, 72, 71,  T,  T,  T, 64,  T, 68, 71,
        74,  T, 77,  T, 76, 74, 72, 71, 72,  T, 69,  T, 64,  T, 69,  T,
        65,  T, 69,  T, 67,  T, 71,  T, 69,  T,  T,  T,  R,  R,  R,  R,
        72,  T, 76,  T, 79,  T,  T, 76, 74,  T, 71,  T, 67,  T,  T,  R,
        69,  T, 72,  T, 76,  T, 74, 72, 74,  T,  T,  T,  R,  R, 72, 74,
        76,  T, 79,  T, 77,  T, 76, 74, 72,  T, 71,  T, 69,  T, 67,  T,
        65,  T, 69,  T, 72,  T, 69,  T, 71,  T,  T,  T, 64,  T,  R,  R,
        69,  T, 72, 74, 76,  T, 79, 76, 74,  T, 71,  T, 67,  T, 71, 74,
        72,  T, 69, 72, 77,  T, 76, 72, 71,  T,  T,  T, 68,  T, 71, 76,
        74,  T, 77, 81, 79, 77, 76, 74, 72,  T, 76,  T, 69,  T, 72,  T,
        65,  T, 69, 72, 67,  T, 71, 74, 69,  T,  T,  T,  R,  R,  R,  R,
        74,  T,  T,  T,  R,  R, 72, 71, 69,  T,  T,  T,  R,  R, 67, 69,
        65,  T,  T, 67, 69,  T, 72,  T, 71,  T,  T,  T,  R,  R,  R,  R,
        74,  T, 72,  T, 71,  T, 69,  T, 68,  T, 71,  T, 76,  T, 74,  T,
        72,  T, 71,  T, 69,  T, 64,  T, 69,  T,  T,  T,  R,  R,  R,  R,
    ],
    harmony: [
        57, 60, 64, 60, 57, 60, 64, 60, 55, 59, 62, 59, 55, 59, 62, 59,
        53, 57, 60, 57, 53, 57, 60, 57, 52, 56, 59, 64, 59, 56, 52, 56,
        62, 65, 69, 65, 62, 65, 69, 65, 57, 60, 64, 60, 57, 60, 64, 60,
        53, 57, 60, 65, 55, 59, 62, 67, 57, 60, 64, 69, 64, 60, 57,  R,
        60, 64, 67, 64, 60, 64, 67, 64, 55, 59, 62, 59, 55, 59, 62, 59,
        57, 60, 64, 60, 57, 60, 64, 60, 55, 59, 62, 67, 62, 59, 55, 59,
        60, 64, 67, 72, 67, 64, 60, 64, 57, 60, 64, 69, 64, 60, 57, 60,
        53, 57, 60, 65, 60, 57, 53, 57, 52, 56, 59, 64, 59, 56, 52,  R,
        57, 60, 64, 69, 64, 60, 57, 60, 55, 59, 62, 67, 62, 59, 55, 59,
        53, 57, 60, 65, 60, 57, 53, 57, 52, 56, 59, 64, 68, 64, 59, 56,
        62, 65, 69, 74, 69, 65, 62, 65, 57, 60, 64, 69, 64, 60, 57, 60,
        53, 57, 60, 65, 55, 59, 62, 67, 57, 60, 64, 69, 64, 60, 57,  R,
        62,  T, 65,  T, 69,  T, 65,  T, 57,  T, 60,  T, 64,  T, 60,  T,
        53,  T, 57,  T, 60,  T, 57,  T, 52,  T, 55,  T, 59,  T, 55,  T,
        62,  T, 65,  T, 69,  T, 65,  T, 52,  T, 56,  T, 59,  T, 64,  T,
        57, 60, 64, 69, 64, 60, 57,  R, 57,  T,  T,  T,  R,  R,  R,  R,
    ],
    bass: [
        45,  T, 40,  T, 45,  T, 40,  T, 43,  T, 38,  T, 43,  T, 38,  T,
        41,  T, 36,  T, 41,  T, 36,  T, 40,  T, 35,  T, 40,  T, 44,  T,
        38,  T, 45,  T, 38,  T, 41,  T, 45,  T, 40,  T, 45,  T, 36,  T,
        41,  T, 36,  T, 43,  T, 38,  T, 45,  T, 40,  T, 45,  T,  R,  R,
        36,  T, 43,  T, 36,  T, 43,  T, 43,  T, 38,  T, 43,  T, 35,  T,
        33,  T, 40,  T, 45,  T, 40,  T, 43,  T, 38,  T, 43,  T, 38,  T,
        36,  T, 43,  T, 48,  T, 43,  T, 45,  T, 40,  T, 45,  T, 43,  T,
        41,  T, 36,  T, 41,  T, 38,  T, 40,  T, 35,  T, 40,  T,  R,  R,
        45,  T, 40,  T, 45,  T, 48,  T, 43,  T, 38,  T, 43,  T, 47,  T,
        41,  T, 36,  T, 41,  T, 45,  T, 40,  T, 35,  T, 40,  T, 44,  T,
        38,  T, 45,  T, 50,  T, 41,  T, 45,  T, 40,  T, 45,  T, 36,  T,
        41,  T, 36,  T, 43,  T, 38,  T, 45,  T, 40,  T, 45,  T,  R,  R,
        38,  T,  T,  T, 45,  T,  T,  T, 33,  T,  T,  T, 40,  T,  T,  T,
        41,  T,  T,  T, 36,  T,  T,  T, 40,  T,  T,  T, 35,  T,  T,  T,
        38,  T,  T,  T, 41,  T,  T,  T, 40,  T,  T,  T, 44,  T, 47,  T,
        45,  T, 40,  T, 33,  T,  T,  T, 45,  T,  T,  T,  R,  R,  R,  R,
    ],
    percussion: [
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, PH,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PS, P0, PK, PT, P0, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, P0, P0, PS, P0, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, PH,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PS, P0, PK, PT, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, PH, P0, P0, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, P0, P0, PS, P0, P0, P0, PK, P0, PT, P0, P0, P0, P0, P0,
    ],
};

pub static TRACK_GUILD_HALL: TrackData = TrackData {
    track: MusicTrack::GuildHall,
    id: "guild_hall",
    title: "Aula Guild Petualang",
    subtitle: "Aula Guild (Lantai 5) & Misi Proyek",
    bpm: 122,
    steps_per_beat: 4,
    lead_waveform: Waveform::Square,
    harmony_waveform: Waveform::Triangle,
    bass_waveform: Waveform::Triangle,
    lead_volume: 0.115,
    harmony_volume: 0.085,
    bass_volume: 0.145,
    percussion_volume: 0.06,
    lead_cutoff_hz: 3000.0,
    harmony_cutoff_hz: 2300.0,
    lead: [
        67,  T, 71, 72, 74,  T, 79,  T, 78,  T, 74,  T, 69,  T, 71, 72,
        71,  T, 76,  T, 74,  T, 71, 67, 72,  T, 76,  T, 74,  T,  R,  R,
        76,  T, 79,  T, 78, 76, 74, 71, 72,  T, 69,  T, 64,  T, 66, 67,
        69,  T, 71,  T, 72,  T, 74,  T, 67,  T, 74,  T, 79,  T,  R,  R,
        77,  T,  T, 76, 74,  T, 72,  T, 76,  T,  T, 74, 72,  T, 67,  T,
        71,  T, 74,  T, 79,  T, 78, 76, 74,  T,  T,  T,  R,  R, 71, 72,
        76,  T,  T, 74, 72,  T, 71,  T, 74,  T,  T, 72, 71,  T, 67,  T,
        69,  T, 72,  T, 76,  T, 78,  T, 74,  T,  T,  T,  R,  R,  R,  R,
        67,  T, 71, 72, 74,  T, 79, 81, 78,  T, 74,  T, 69,  T, 71, 72,
        71,  T, 76, 79, 78,  T, 74, 71, 72,  T, 76, 79, 74,  T,  R,  R,
        76,  T, 79, 81, 83, 81, 79, 74, 72,  T, 76,  T, 69,  T, 71, 72,
        74,  T, 72,  T, 71,  T, 69,  T, 67,  T, 71,  T, 74,  T,  R,  R,
        71,  T,  T,  T,  R,  R, 69, 67, 72,  T,  T,  T,  R,  R, 71, 69,
        67,  T,  T, 69, 71,  T, 74,  T, 69,  T,  T,  T,  R,  R,  R,  R,
        72,  T, 71,  T, 69,  T, 67,  T, 69,  T, 71,  T, 72,  T, 74,  T,
        67,  T,  T,  T, 74,  T,  T,  T, 67,  T,  T,  T,  R,  R,  R,  R,
    ],
    harmony: [
        55, 59, 62, 67, 59, 62, 67, 71, 54, 57, 62, 66, 57, 62, 66, 69,
        52, 55, 59, 64, 55, 59, 64, 67, 60, 64, 67, 72, 67, 64, 60, 64,
        60, 64, 67, 64, 59, 62, 67, 62, 57, 60, 64, 69, 64, 60, 57, 60,
        50, 54, 57, 60, 62, 66, 69, 72, 55, 59, 62, 67, 71, 67, 62,  R,
        53, 57, 60, 65, 60, 57, 53, 57, 60, 64, 67, 72, 67, 64, 60, 64,
        55, 59, 62, 67, 62, 59, 55, 59, 50, 54, 57, 62, 57, 54, 50,  R,
        52, 55, 59, 64, 59, 55, 52, 55, 59, 62, 67, 71, 67, 62, 59, 62,
        57, 60, 64, 69, 64, 60, 57, 60, 50, 54, 57, 62, 57, 54, 50,  R,
        55, 59, 62, 67, 71, 67, 62, 59, 54, 57, 62, 66, 69, 66, 62, 57,
        52, 55, 59, 64, 67, 64, 59, 55, 60, 64, 67, 72, 67, 64, 60, 64,
        60, 64, 67, 72, 59, 62, 67, 71, 57, 60, 64, 69, 64, 60, 57, 60,
        50, 54, 57, 60, 62, 66, 69, 72, 55, 59, 62, 67, 71, 67, 62,  R,
        52,  T, 55,  T, 59,  T, 55,  T, 60,  T, 64,  T, 67,  T, 64,  T,
        55,  T, 59,  T, 62,  T, 59,  T, 50,  T, 54,  T, 57,  T, 54,  T,
        57,  T, 60,  T, 64,  T, 60,  T, 50,  T, 54,  T, 57,  T, 60,  T,
        55, 59, 62, 67, 62, 59, 55,  R, 55,  T,  T,  T,  R,  R,  R,  R,
    ],
    bass: [
        43,  T, 38,  T, 43,  T, 47,  T, 38,  T, 45,  T, 38,  T, 42,  T,
        40,  T, 47,  T, 40,  T, 43,  T, 36,  T, 43,  T, 36,  T, 38,  T,
        36,  T, 43,  T, 35,  T, 43,  T, 33,  T, 40,  T, 45,  T, 43,  T,
        38,  T, 40,  T, 42,  T, 38,  T, 43,  T, 38,  T, 43,  T,  R,  R,
        41,  T, 36,  T, 41,  T, 45,  T, 36,  T, 43,  T, 36,  T, 40,  T,
        43,  T, 38,  T, 43,  T, 47,  T, 38,  T, 45,  T, 38,  T,  R,  R,
        40,  T, 47,  T, 40,  T, 43,  T, 35,  T, 43,  T, 35,  T, 38,  T,
        33,  T, 40,  T, 45,  T, 36,  T, 38,  T, 45,  T, 38,  T,  R,  R,
        43,  T, 38,  T, 43,  T, 47,  T, 42,  T, 45,  T, 38,  T, 42,  T,
        40,  T, 47,  T, 40,  T, 43,  T, 36,  T, 43,  T, 38,  T, 45,  T,
        36,  T, 43,  T, 35,  T, 43,  T, 33,  T, 40,  T, 45,  T, 48,  T,
        38,  T, 45,  T, 38,  T, 42,  T, 43,  T, 38,  T, 43,  T,  R,  R,
        40,  T,  T,  T, 47,  T,  T,  T, 36,  T,  T,  T, 43,  T,  T,  T,
        43,  T,  T,  T, 35,  T,  T,  T, 38,  T,  T,  T, 45,  T,  T,  T,
        33,  T, 40,  T, 36,  T, 43,  T, 38,  T, 42,  T, 45,  T, 38,  T,
        43,  T,  T,  T, 38,  T,  T,  T, 43,  T,  T,  T,  R,  R,  R,  R,
    ],
    percussion: [
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, PH, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, PK, PS, P0, PH, PS, PK, P0, PS, P0, PK, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, P0, P0, PS, PT, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, PH, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, PK, PS, P0, PH, PS, PK, P0, PS, P0, PK, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PT, P0,
        PK, P0, P0, P0, PS, P0, P0, P0, PK, P0, P0, P0, P0, P0, P0, P0,
    ],
};

pub static TRACK_BOSS_BATTLE: TrackData = TrackData {
    track: MusicTrack::BossBattle,
    id: "boss_battle",
    title: "Amarah Penjaga Segel",
    subtitle: "Pertarungan Boss Penjaga Lantai",
    bpm: 148,
    steps_per_beat: 4,
    lead_waveform: Waveform::Sawtooth,
    harmony_waveform: Waveform::Square,
    bass_waveform: Waveform::Square,
    lead_volume: 0.12,
    harmony_volume: 0.07,
    bass_volume: 0.135,
    percussion_volume: 0.08,
    lead_cutoff_hz: 3300.0,
    harmony_cutoff_hz: 2400.0,
    lead: [
        76,  T, 71, 76, 79,  T, 78, 76, 77,  T, 72, 77, 81,  T, 79, 77,
        76,  T, 75, 76, 78,  T, 79, 81, 83,  T,  T, 81, 79, 78, 75, 71,
        72,  T, 76,  T, 81,  T, 79, 78, 79,  T, 71,  T, 76,  T, 78, 79,
        81, 79, 78, 76, 75, 76, 78, 71, 76,  T,  T,  T, 76,  T,  R,  R,
        72,  T,  T, 79, 78,  T, 76, 74, 76,  T,  T, 71, 79,  T,  T,  R,
        81,  T, 79, 78, 76,  T, 74, 72, 71,  T,  T,  T,  R,  R, 71, 75,
        76,  T, 79,  T, 81,  T, 79, 78, 79,  T, 83,  T, 81,  T, 79, 78,
        78,  T,  T, 76, 75,  T, 78,  T, 83,  T,  T,  T,  R,  R,  R,  R,
        76,  T, 79, 83, 79,  T, 78, 76, 77,  T, 81, 84, 81,  T, 79, 77,
        76,  T, 78, 79, 81,  T, 79, 78, 83,  T,  T, 81, 79, 78, 75, 71,
        72,  T, 76, 81, 84,  T, 83, 81, 79,  T, 71, 76, 79,  T, 81, 83,
        81, 79, 78, 76, 75, 78, 83, 81, 76,  T,  T,  T,  R,  R,  R,  R,
        76,  T,  T,  T,  R,  R, 79, 78, 72,  T,  T,  T,  R,  R, 76, 74,
        69,  T,  T,  T, 72,  T, 76,  T, 71,  T,  T,  T,  R,  R,  R,  R,
        72,  T, 76,  T, 79,  T, 78, 76, 75,  T, 78,  T, 83,  T, 81, 79,
        78,  T, 79,  T, 81,  T, 83,  T, 76,  T,  T,  T,  R,  R,  R,  R,
    ],
    harmony: [
        64, 59, 64, 67, 64, 59, 64, 67, 65, 60, 65, 69, 65, 60, 65, 69,
        64, 59, 64, 67, 66, 63, 66, 69, 59, 63, 66, 71, 69, 66, 63, 59,
        57, 60, 64, 69, 64, 60, 57, 64, 55, 59, 64, 67, 64, 59, 55, 59,
        60, 64, 69, 72, 59, 63, 66, 71, 64, 67, 71, 76, 71, 67, 64,  R,
        60, 64, 67, 72, 62, 66, 69, 74, 64, 67, 71, 76, 67, 71, 64, 67,
        57, 60, 64, 69, 64, 60, 57, 60, 59, 63, 66, 71, 66, 63, 59,  R,
        60, 64, 67, 72, 62, 66, 69, 74, 64, 67, 71, 76, 71, 67, 64, 67,
        60, 64, 69, 72, 59, 63, 66, 71, 66, 63, 59, 63, 66, 71, 75,  R,
        64, 59, 64, 67, 71, 67, 64, 59, 65, 60, 65, 69, 72, 69, 65, 60,
        64, 59, 64, 67, 66, 63, 66, 69, 59, 63, 66, 71, 69, 66, 63, 59,
        57, 60, 64, 69, 72, 69, 64, 60, 55, 59, 64, 67, 71, 67, 64, 59,
        60, 64, 69, 72, 59, 63, 66, 71, 64, 67, 71, 76, 71, 67, 64,  R,
        64,  T,  T,  T, 59,  T,  T,  T, 60,  T,  T,  T, 55,  T,  T,  T,
        57,  T,  T,  T, 64,  T,  T,  T, 59,  T,  T,  T, 63,  T, 66,  T,
        60, 64, 67, 72, 60, 64, 67, 72, 59, 63, 66, 71, 59, 63, 66, 71,
        59, 63, 66, 71, 63, 66, 71, 75, 64,  T,  T,  T,  R,  R,  R,  R,
    ],
    bass: [
        40, 52, 40, 52, 40, 52, 40, 52, 41, 53, 41, 53, 41, 53, 41, 53,
        40, 52, 40, 52, 39, 51, 39, 51, 35, 47, 35, 47, 35, 47, 36, 39,
        33, 45, 33, 45, 33, 45, 33, 45, 31, 43, 31, 43, 40, 52, 42, 43,
        36, 48, 36, 48, 35, 47, 35, 47, 40, 52, 47, 43, 40,  T,  R,  R,
        36, 48, 36, 48, 38, 50, 38, 50, 40, 52, 40, 52, 43, 55, 42, 40,
        33, 45, 33, 45, 36, 48, 33, 45, 35, 47, 35, 47, 35,  T,  R,  R,
        36, 48, 36, 48, 38, 50, 38, 50, 40, 52, 40, 52, 43, 55, 42, 40,
        33, 45, 33, 45, 35, 47, 35, 47, 35, 47, 35, 47, 35,  T, 36, 39,
        40, 52, 40, 52, 40, 52, 43, 40, 41, 53, 41, 53, 41, 53, 45, 41,
        40, 52, 40, 52, 39, 51, 39, 51, 35, 47, 35, 47, 35, 47, 36, 39,
        33, 45, 33, 45, 33, 45, 48, 45, 31, 43, 31, 43, 40, 52, 42, 43,
        36, 48, 36, 48, 35, 47, 35, 47, 40, 52, 47, 43, 40,  T,  R,  R,
        40,  T,  T,  T, 40,  T, 43,  T, 36,  T,  T,  T, 36,  T, 43,  T,
        33,  T,  T,  T, 33,  T, 36,  T, 35,  T,  T,  T, 35,  T, 39,  T,
        36, 48, 36, 48, 36, 48, 36, 48, 35, 47, 35, 47, 35, 47, 35, 47,
        35, 47, 35, 47, 35, 47, 39, 42, 40,  T,  T,  T,  R,  R,  R,  R,
    ],
    percussion: [
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PK, PH, PS, PH, PK, PS,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PS, PH, PK, PS, PT, PT,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PK, PH, PS, PH, PK, PS,
        PK, PH, PS, PH, PK, PH, PS, PH, PK, PS, PK, PS, PK, PT, PS, P0,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PK, PH, PS, PH, PK, PH,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PS, PH, PK, P0, PT, PT,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PK, PH, PS, PH, PK, PS,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PS, PK, PS, PT, PT, PS, P0,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PK, PH, PS, PH, PK, PS,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PS, PH, PK, PS, PT, PT,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PK, PH, PS, PH, PK, PS,
        PK, PH, PS, PH, PK, PH, PS, PH, PK, PS, PK, PS, PK, PT, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PS, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PS, P0, P0, P0, P0, P0, PT, P0,
        PK, PH, PK, PH, PS, PH, PK, PH, PK, PH, PS, PH, PK, PH, PS, PH,
        PK, PS, PK, PS, PT, PT, PS, PS, PK, P0, P0, P0, P0, P0, P0, P0,
    ],
};

pub static TRACK_MASTER_TOWER: TrackData = TrackData {
    track: MusicTrack::MasterTower,
    id: "master_tower",
    title: "Puncak Menara Master",
    subtitle: "Menara Master (Lantai 6)",
    bpm: 98,
    steps_per_beat: 4,
    lead_waveform: Waveform::Square,
    harmony_waveform: Waveform::Triangle,
    bass_waveform: Waveform::Triangle,
    lead_volume: 0.125,
    harmony_volume: 0.09,
    bass_volume: 0.145,
    percussion_volume: 0.055,
    lead_cutoff_hz: 2800.0,
    harmony_cutoff_hz: 2300.0,
    lead: [
        66,  T, 69, 71, 73,  T,  T, 78, 76,  T, 73,  T, 69,  T,  T,  T,
        74,  T, 76, 78, 81,  T, 80, 78, 80,  T, 76,  T, 71,  T, 73, 74,
        78,  T, 76, 74, 73,  T, 74, 76, 78,  T, 73,  T, 69,  T, 66,  T,
        71,  T, 74,  T, 73,  T, 77,  T, 78,  T,  T,  T,  R,  R,  R,  R,
        81,  T,  T, 80, 78,  T, 76,  T, 76,  T,  T,  T,  R,  R, 73, 76,
        78,  T,  T, 76, 74,  T, 73,  T, 71,  T,  T,  T,  R,  R, 73, 74,
        76,  T, 78, 80, 81,  T, 76,  T, 74,  T, 73, 71, 69,  T, 73,  T,
        71,  T, 74,  T, 78,  T, 74,  T, 73,  T,  T,  T,  R,  R,  R,  R,
        66,  T, 69, 71, 73,  T, 78, 80, 81,  T, 76,  T, 73,  T, 69,  T,
        74,  T, 76, 78, 81,  T, 83, 81, 80,  T, 76,  T, 71,  T, 73, 74,
        78,  T, 80, 81, 80, 78, 76, 74, 73,  T, 76,  T, 69,  T, 66,  T,
        71,  T, 74, 78, 77,  T, 73, 80, 78,  T,  T,  T,  R,  R,  R,  R,
        74,  T,  T,  T,  R,  R, 73, 71, 76,  T,  T,  T,  R,  R, 74, 73,
        78,  T,  T,  T, 76,  T, 73,  T, 69,  T,  T,  T,  R,  R,  R,  R,
        71,  T,  T, 73, 74,  T, 73, 71, 73,  T,  T, 74, 77,  T, 80,  T,
        78,  T,  T,  T, 73,  T,  T,  T, 78,  T,  T,  T,  R,  R,  R,  R,
    ],
    harmony: [
        54, 57, 61, 66, 61, 57, 54, 57, 52, 57, 61, 64, 61, 57, 52, 57,
        50, 54, 57, 62, 66, 62, 57, 54, 52, 56, 59, 64, 68, 64, 59, 56,
        59, 62, 66, 71, 66, 62, 59, 62, 54, 57, 61, 66, 61, 57, 54, 57,
        50, 54, 57, 62, 49, 53, 56, 61, 54, 57, 61, 66, 69, 66, 61,  R,
        57, 61, 64, 69, 64, 61, 57, 61, 52, 56, 59, 64, 59, 56, 52, 56,
        50, 54, 57, 62, 57, 54, 50, 54, 52, 56, 59, 64, 59, 56, 52,  R,
        61, 64, 68, 73, 68, 64, 61, 64, 54, 57, 61, 66, 61, 57, 54, 57,
        59, 62, 66, 71, 66, 62, 59, 62, 49, 53, 56, 61, 56, 53, 49,  R,
        54, 57, 61, 66, 69, 66, 61, 57, 52, 57, 61, 64, 69, 64, 61, 57,
        50, 54, 57, 62, 66, 62, 57, 54, 52, 56, 59, 64, 68, 64, 59, 56,
        59, 62, 66, 71, 66, 62, 59, 62, 54, 57, 61, 66, 61, 57, 54, 57,
        50, 54, 57, 62, 49, 53, 56, 61, 54, 57, 61, 66, 69, 66, 61,  R,
        50,  T, 54,  T, 57,  T, 54,  T, 52,  T, 56,  T, 59,  T, 56,  T,
        54,  T, 57,  T, 61,  T, 57,  T, 49,  T, 52,  T, 56,  T, 52,  T,
        59,  T, 62,  T, 66,  T, 62,  T, 49,  T, 53,  T, 56,  T, 61,  T,
        54, 57, 61, 66, 61, 57, 54,  R, 54,  T,  T,  T,  R,  R,  R,  R,
    ],
    bass: [
        42,  T,  T, 37, 42,  T, 40,  T, 33,  T,  T, 40, 45,  T, 40,  T,
        38,  T,  T, 45, 38,  T, 45,  T, 40,  T,  T, 47, 40,  T, 44,  T,
        35,  T,  T, 42, 47,  T, 38,  T, 42,  T,  T, 37, 42,  T, 45,  T,
        38,  T, 35,  T, 37,  T, 37,  T, 42,  T, 37,  T, 42,  T,  R,  R,
        33,  T,  T, 40, 45,  T, 40,  T, 40,  T,  T, 47, 40,  T, 44,  T,
        38,  T,  T, 45, 38,  T, 45,  T, 40,  T,  T, 47, 40,  T,  R,  R,
        37,  T,  T, 44, 37,  T, 40,  T, 42,  T,  T, 37, 42,  T, 45,  T,
        35,  T,  T, 42, 47,  T, 38,  T, 37,  T,  T, 44, 37,  T,  R,  R,
        42,  T,  T, 37, 42,  T, 40,  T, 33,  T,  T, 40, 45,  T, 44,  T,
        38,  T,  T, 45, 50,  T, 45,  T, 40,  T,  T, 47, 52,  T, 44,  T,
        35,  T,  T, 42, 47,  T, 38,  T, 42,  T,  T, 37, 42,  T, 45,  T,
        38,  T, 35,  T, 37,  T, 41,  T, 42,  T, 37,  T, 42,  T,  R,  R,
        38,  T,  T,  T, 45,  T,  T,  T, 40,  T,  T,  T, 47,  T,  T,  T,
        42,  T,  T,  T, 37,  T,  T,  T, 37,  T,  T,  T, 44,  T,  T,  T,
        35,  T,  T,  T, 38,  T,  T,  T, 37,  T,  T,  T, 41,  T, 44,  T,
        42,  T,  T,  T, 37,  T,  T,  T, 42,  T,  T,  T,  R,  R,  R,  R,
    ],
    percussion: [
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PT, PH,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PS, P0, PK, P0, PS, P0, PK, P0, PH, P0, PK, P0, P0, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, P0, P0, PS, P0, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, P0, P0, PT, P0, PS, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PT, PH,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PS, P0, PK, P0, PS, P0, PK, P0, PH, P0, PK, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, PH, P0, P0, P0, PH, P0, PK, P0, PH, P0, PS, P0, PT, P0,
        PK, P0, P0, P0, P0, P0, P0, P0, PK, P0, P0, P0, P0, P0, P0, P0,
    ],
};

pub static TRACK_CAMPFIRE_FOCUS: TrackData = TrackData {
    track: MusicTrack::CampfireFocus,
    id: "campfire_focus",
    title: "Api Unggun Fokus",
    subtitle: "Camp, Ulasan Harian, Grimoire & Baca Materi",
    bpm: 76,
    steps_per_beat: 4,
    lead_waveform: Waveform::Triangle,
    harmony_waveform: Waveform::Sine,
    bass_waveform: Waveform::Sine,
    lead_volume: 0.1,
    harmony_volume: 0.08,
    bass_volume: 0.115,
    percussion_volume: 0.024,
    lead_cutoff_hz: 1750.0,
    harmony_cutoff_hz: 1500.0,
    lead: [
        76,  T,  T,  T, 74,  T, 72,  T, 71,  T,  T,  T,  R,  R, 67, 69,
        72,  T,  T,  T, 71,  T, 69,  T, 64,  T,  T,  T,  R,  R,  R,  R,
        69,  T,  T,  T, 72,  T, 76,  T, 74,  T,  T,  T,  R,  R, 72, 71,
        74,  T,  T,  T, 71,  T, 67,  T, 67,  T,  T,  T,  R,  R,  R,  R,
        79,  T,  T,  T, 76,  T, 74,  T, 71,  T,  T,  T,  R,  R, 69, 71,
        72,  T,  T,  T, 76,  T, 74,  T, 69,  T,  T,  T,  R,  R,  R,  R,
        65,  T,  T, 67, 69,  T, 72,  T, 76,  T, 74,  T, 72,  T, 69,  T,
        71,  T,  T,  T, 69,  T, 67,  T, 67,  T,  T,  T,  R,  R,  R,  R,
        76,  T,  T, 79, 74,  T, 72,  T, 71,  T,  T, 69, 67,  T,  R,  R,
        72,  T,  T, 74, 76,  T, 72,  T, 69,  T,  T,  T,  R,  R, 67, 69,
        72,  T,  T, 76, 79,  T, 77, 76, 74,  T,  T,  T,  R,  R, 72, 71,
        69,  T,  T, 71, 72,  T, 74,  T, 71,  T,  T,  T,  R,  R,  R,  R,
        69,  T,  T,  T,  R,  R, 72, 71, 67,  T,  T,  T,  R,  R,  R,  R,
        65,  T,  T,  T, 67,  T, 69,  T, 64,  T,  T,  T,  R,  R,  R,  R,
        69,  T,  T, 67, 65,  T, 69,  T, 71,  T,  T, 69, 67,  T, 74,  T,
        72,  T,  T,  T,  T,  T,  T,  T,  R,  R,  R,  R,  R,  R,  R,  R,
    ],
    harmony: [
        60,  T, 64,  T, 67,  T, 71,  T, 67,  T, 64,  T, 60,  T, 64,  T,
        57,  T, 60,  T, 64,  T, 71,  T, 64,  T, 60,  T, 57,  T, 60,  T,
        53,  T, 57,  T, 60,  T, 64,  T, 60,  T, 57,  T, 53,  T, 57,  T,
        55,  T, 59,  T, 62,  T, 64,  T, 62,  T, 59,  T, 55,  T,  R,  R,
        52,  T, 55,  T, 59,  T, 62,  T, 59,  T, 55,  T, 52,  T, 55,  T,
        57,  T, 60,  T, 64,  T, 67,  T, 64,  T, 60,  T, 57,  T, 60,  T,
        50,  T, 53,  T, 57,  T, 64,  T, 60,  T, 57,  T, 53,  T, 57,  T,
        55,  T, 59,  T, 62,  T, 65,  T, 62,  T, 59,  T, 55,  T,  R,  R,
        60,  T, 64, 67, 71,  T, 67,  T, 64,  T, 62,  T, 60,  T, 64,  T,
        57,  T, 60, 64, 67,  T, 64,  T, 60,  T, 59,  T, 57,  T, 60,  T,
        53,  T, 57, 60, 64,  T, 60,  T, 57,  T, 55,  T, 53,  T, 57,  T,
        55,  T, 59, 62, 64,  T, 62,  T, 59,  T, 55,  T, 62,  T,  R,  R,
        53,  T, 57,  T, 60,  T, 64,  T, 52,  T, 55,  T, 59,  T, 62,  T,
        50,  T, 53,  T, 57,  T, 60,  T, 60,  T, 64,  T, 67,  T, 64,  T,
        53,  T, 57,  T, 60,  T, 64,  T, 55,  T, 59,  T, 62,  T, 64,  T,
        60,  T, 64,  T, 67,  T, 71,  T, 60,  T,  T,  T,  R,  R,  R,  R,
    ],
    bass: [
        36,  T,  T,  T,  T,  T, 43,  T, 36,  T,  T,  T,  T,  T,  R,  R,
        33,  T,  T,  T,  T,  T, 40,  T, 33,  T,  T,  T,  T,  T,  R,  R,
        41,  T,  T,  T,  T,  T, 36,  T, 41,  T,  T,  T,  T,  T,  R,  R,
        31,  T,  T,  T,  T,  T, 38,  T, 31,  T,  T,  T,  T,  T,  R,  R,
        40,  T,  T,  T,  T,  T, 35,  T, 40,  T,  T,  T,  T,  T,  R,  R,
        33,  T,  T,  T,  T,  T, 40,  T, 33,  T,  T,  T,  T,  T,  R,  R,
        38,  T,  T,  T,  T,  T, 45,  T, 38,  T,  T,  T,  T,  T,  R,  R,
        31,  T,  T,  T,  T,  T, 38,  T, 31,  T,  T,  T,  T,  T,  R,  R,
        36,  T,  T,  T, 43,  T,  T,  T, 36,  T,  T,  T, 43,  T,  R,  R,
        33,  T,  T,  T, 40,  T,  T,  T, 33,  T,  T,  T, 40,  T,  R,  R,
        41,  T,  T,  T, 36,  T,  T,  T, 41,  T,  T,  T, 36,  T,  R,  R,
        31,  T,  T,  T, 38,  T,  T,  T, 31,  T,  T,  T, 38,  T,  R,  R,
        41,  T,  T,  T,  T,  T,  T,  T, 40,  T,  T,  T,  T,  T,  T,  T,
        38,  T,  T,  T,  T,  T,  T,  T, 36,  T,  T,  T,  T,  T,  T,  T,
        41,  T,  T,  T, 36,  T,  T,  T, 31,  T,  T,  T, 38,  T,  T,  T,
        36,  T,  T,  T,  T,  T,  T,  T,  R,  R,  R,  R,  R,  R,  R,  R,
    ],
    percussion: [
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0,
        P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0,
        P0, P0, P0, P0, PH, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, PH, P0, P0, P0,
        P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0, P0,
    ],
};

pub static TRACK_BOSS_VICTORY: TrackData = TrackData {
    track: MusicTrack::BossVictory,
    id: "boss_victory",
    title: "Fanfare Kemenangan Penjaga",
    subtitle: "Selebrasi Kemenangan Boss & Relik",
    bpm: 116,
    steps_per_beat: 4,
    lead_waveform: Waveform::Square,
    harmony_waveform: Waveform::Triangle,
    bass_waveform: Waveform::Triangle,
    lead_volume: 0.125,
    harmony_volume: 0.09,
    bass_volume: 0.145,
    percussion_volume: 0.062,
    lead_cutoff_hz: 3200.0,
    harmony_cutoff_hz: 2500.0,
    lead: [
        74,  T, 74, 74, 78,  T, 81,  T, 79,  T, 78, 76, 78,  T,  T,  R,
        71,  T, 74, 78, 81,  T, 79, 78, 76,  T,  T,  T,  R,  R, 69, 71,
        74,  T, 76, 78, 79,  T, 83,  T, 81,  T, 78,  T, 74,  T, 76, 78,
        76,  T, 78, 79, 81,  T, 76,  T, 74,  T,  T,  T,  R,  R,  R,  R,
        83,  T,  T, 81, 79,  T, 78,  T, 81,  T,  T, 79, 78,  T, 76,  T,
        78,  T,  T, 76, 74,  T, 71,  T, 74,  T,  T,  T,  R,  R, 76, 78,
        79,  T, 83,  T, 81,  T, 79, 78, 76,  T, 81,  T, 79,  T, 78, 76,
        78,  T,  T,  T, 81,  T,  T,  T, 74,  T,  T,  T,  R,  R,  R,  R,
        74,  T, 74, 76, 78,  T, 81, 83, 79,  T, 78, 76, 78,  T, 81,  T,
        83,  T, 81, 79, 78,  T, 76, 74, 76,  T,  T,  T,  R,  R, 69, 73,
        74,  T, 78, 81, 83,  T, 81, 79, 78,  T, 81,  T, 74,  T, 76, 78,
        79,  T, 78, 76, 81,  T, 73, 76, 74,  T,  T,  T,  R,  R,  R,  R,
        78,  T,  T,  T,  R,  R, 76, 74, 79,  T,  T,  T,  R,  R, 78, 76,
        74,  T,  T, 76, 78,  T, 81,  T, 76,  T,  T,  T,  R,  R,  R,  R,
        79,  T, 78,  T, 76,  T, 74,  T, 76,  T, 78,  T, 79,  T, 81,  T,
        74,  T,  T,  T, 81,  T,  T,  T, 74,  T,  T,  T,  R,  R,  R,  R,
    ],
    harmony: [
        62, 66, 69, 74, 69, 66, 62, 66, 55, 59, 62, 67, 62, 59, 55, 59,
        59, 62, 66, 71, 66, 62, 59, 62, 57, 61, 64, 69, 64, 61, 57, 61,
        62, 66, 69, 74, 55, 59, 62, 67, 62, 66, 69, 74, 69, 66, 62, 66,
        52, 55, 59, 64, 57, 61, 64, 69, 62, 66, 69, 74, 69, 66, 62,  R,
        55, 59, 62, 67, 62, 59, 55, 59, 57, 61, 64, 69, 64, 61, 57, 61,
        54, 57, 61, 66, 59, 62, 66, 71, 66, 62, 59, 62, 66, 71, 62,  R,
        52, 55, 59, 64, 67, 64, 59, 55, 57, 61, 64, 69, 64, 61, 57, 61,
        62, 66, 69, 74, 69, 66, 62, 66, 62, 66, 69, 74, 69, 66, 62,  R,
        62, 66, 69, 74, 78, 74, 69, 66, 55, 59, 62, 67, 71, 67, 62, 59,
        59, 62, 66, 71, 66, 62, 59, 62, 57, 61, 64, 69, 73, 69, 64, 61,
        62, 66, 69, 74, 55, 59, 62, 67, 62, 66, 69, 74, 69, 66, 62, 66,
        52, 55, 59, 64, 57, 61, 64, 69, 62, 66, 69, 74, 69, 66, 62,  R,
        59,  T, 62,  T, 66,  T, 62,  T, 55,  T, 59,  T, 62,  T, 59,  T,
        62,  T, 66,  T, 69,  T, 66,  T, 57,  T, 61,  T, 64,  T, 61,  T,
        55,  T, 59,  T, 62,  T, 67,  T, 57,  T, 61,  T, 64,  T, 67,  T,
        62, 66, 69, 74, 69, 66, 62,  R, 62,  T,  T,  T,  R,  R,  R,  R,
    ],
    bass: [
        38,  T, 38, 38, 45,  T, 38,  T, 43,  T, 38,  T, 38,  T, 45,  T,
        35,  T, 42,  T, 47,  T, 42,  T, 33,  T, 40,  T, 45,  T, 40,  T,
        38,  T, 45,  T, 43,  T, 38,  T, 38,  T, 45,  T, 42,  T, 38,  T,
        40,  T, 47,  T, 45,  T, 40,  T, 38,  T, 45,  T, 38,  T,  R,  R,
        43,  T, 38,  T, 43,  T, 47,  T, 45,  T, 40,  T, 45,  T, 37,  T,
        42,  T, 37,  T, 35,  T, 42,  T, 35,  T, 42,  T, 35,  T,  R,  R,
        40,  T, 47,  T, 40,  T, 43,  T, 33,  T, 40,  T, 45,  T, 37,  T,
        38,  T, 45,  T, 42,  T, 45,  T, 38,  T, 45,  T, 38,  T,  R,  R,
        38,  T, 38, 40, 42,  T, 45,  T, 43,  T, 38,  T, 38,  T, 45,  T,
        35,  T, 42,  T, 47,  T, 42,  T, 33,  T, 40,  T, 45,  T, 37,  T,
        38,  T, 45,  T, 43,  T, 47,  T, 38,  T, 45,  T, 42,  T, 38,  T,
        40,  T, 47,  T, 33,  T, 40,  T, 38,  T, 45,  T, 38,  T,  R,  R,
        35,  T,  T,  T, 42,  T,  T,  T, 43,  T,  T,  T, 38,  T,  T,  T,
        38,  T,  T,  T, 45,  T,  T,  T, 33,  T,  T,  T, 40,  T,  T,  T,
        43,  T, 38,  T, 40,  T, 35,  T, 33,  T, 37,  T, 40,  T, 45,  T,
        38,  T,  T,  T, 45,  T,  T,  T, 38,  T,  T,  T,  R,  R,  R,  R,
    ],
    percussion: [
        PK, P0, PK, PK, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, PK, PS, P0, PH, PS, PK, P0, PS, P0, PK, P0, P0, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, P0, P0, PS, P0, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PS, P0, PK, P0, P0, P0,
        PK, P0, PK, PK, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, P0, PS, P0, PH, PK, PK, P0, PH, P0, PS, PH, PT, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, PK, PS, P0, PH, P0,
        PK, P0, PH, PK, PS, P0, PH, PS, PK, P0, PS, P0, PK, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, PH, P0, P0, P0,
        PK, P0, P0, P0, PH, P0, P0, P0, PK, P0, P0, P0, P0, P0, P0, P0,
        PK, P0, PH, P0, PS, P0, PH, P0, PK, P0, PH, P0, PS, P0, PT, P0,
        PK, P0, P0, P0, PS, P0, P0, P0, PK, P0, P0, P0, P0, P0, P0, P0,
    ],
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn midi_to_hz_matches_v2_reference_pitches() {
        assert!((midi_to_hz(69) - 440.0).abs() < 0.001); // A4
        assert!((midi_to_hz(57) - 220.0).abs() < 0.001); // A3
        assert!((midi_to_hz(81) - 880.0).abs() < 0.001); // A5
        assert!((midi_to_hz(60) - 261.626).abs() < 0.01); // C4
        assert!((midi_to_hz(66) - 369.994).abs() < 0.01); // F#4
        assert!((midi_to_hz(58) - 233.082).abs() < 0.01); // Bb3
        assert_eq!(midi_to_hz(NOTE_REST), 0.0);
        assert_eq!(midi_to_hz(NOTE_TIE), 0.0);
        assert_eq!(midi_to_hz(128), 0.0);
    }

    #[test]
    fn count_tied_steps_counts_consecutive_ties() {
        let mut pat = [NOTE_REST; TRACK_STEPS];
        pat[0] = 74; // D5
        pat[1] = NOTE_TIE;
        pat[2] = NOTE_TIE;
        pat[3] = 69; // A4
        pat[4] = 65; // F4
        pat[5] = NOTE_TIE;
        assert_eq!(count_tied_steps(&pat, 0), 3);
        assert_eq!(count_tied_steps(&pat, 3), 1);
        assert_eq!(count_tied_steps(&pat, 4), 2);
    }

    #[test]
    fn all_seven_tracks_match_v2_structure_and_bpms() {
        assert_eq!(MusicTrack::ALL.len(), 7);
        let expected_bpms = [
            (MusicTrack::Title, 86),
            (MusicTrack::DungeonExplore, 108),
            (MusicTrack::GuildHall, 122),
            (MusicTrack::BossBattle, 148),
            (MusicTrack::MasterTower, 98),
            (MusicTrack::CampfireFocus, 76),
            (MusicTrack::BossVictory, 116),
        ];

        for (track, bpm) in expected_bpms {
            let d = track.data();
            assert_eq!(d.track, track);
            assert_eq!(d.bpm, bpm, "BPM mismatch for {:?}", track);
            assert_eq!(d.steps_per_beat, 4);
            assert_eq!(d.lead.len(), TRACK_STEPS);
            assert_eq!(d.harmony.len(), TRACK_STEPS);
            assert_eq!(d.bass.len(), TRACK_STEPS);
            assert_eq!(d.percussion.len(), TRACK_STEPS);

            // Verifikasi rentang MIDI valid & tidak ada tie yatim di semua kanal bernada.
            for (cname, channel) in [
                ("lead", &d.lead),
                ("harmony", &d.harmony),
                ("bass", &d.bass),
            ] {
                let mut note_count = 0usize;
                let mut has_active = false;
                for (step, &val) in channel.iter().enumerate() {
                    if val == NOTE_TIE {
                        assert!(
                            has_active,
                            "Orphaned tie at step {step} in {:?}.{cname}",
                            track
                        );
                    } else if val != NOTE_REST {
                        let hz = midi_to_hz(val);
                        assert!(
                            hz > 20.0 && hz < 4000.0,
                            "Out-of-range pitch {val} ({hz} Hz) at step {step} in {:?}.{cname}",
                            track
                        );
                        note_count += 1;
                        has_active = true;
                    } else {
                        has_active = false;
                    }
                }
                assert!(
                    note_count >= 24,
                    "{:?}.{cname} terlalu sedikit nada ({note_count})",
                    track
                );
            }

            // Pastikan variasi seksi A-B-A'-C (minimal 3 dari 4 bagian 64-langkah unik).
            let mut unique_sections: HashSet<&[u8]> = HashSet::new();
            for sec in 0..4 {
                unique_sections.insert(&d.lead[sec * 64..(sec + 1) * 64]);
            }
            assert!(
                unique_sections.len() >= 3,
                "{:?} harus punya variasi A-B-A'-C",
                track
            );
        }
    }

    #[test]
    fn resolve_for_state_and_aliases_match_v2() {
        assert_eq!(MusicTrack::from_id("title"), Some(MusicTrack::Title));
        assert_eq!(
            MusicTrack::from_id("dungeon_map"),
            Some(MusicTrack::DungeonExplore)
        );
        assert_eq!(MusicTrack::from_id("battle"), Some(MusicTrack::GuildHall));
        assert_eq!(
            MusicTrack::from_id("tower_summit"),
            Some(MusicTrack::MasterTower)
        );
        assert_eq!(MusicTrack::from_id("unknown"), None);

        // Boss overrides everything
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 1, Some(2), &[], None, false),
            MusicTrack::BossBattle
        );
        assert_eq!(
            MusicTrack::resolve_for_state(
                "dungeon",
                1,
                Some(2),
                &["boss-2".to_string()],
                None,
                false
            ),
            MusicTrack::BossVictory
        );
        assert_eq!(
            MusicTrack::resolve_for_state("title", 1, None, &[], None, false),
            MusicTrack::Title
        );
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 1, None, &[], Some("topic-1"), false),
            MusicTrack::CampfireFocus
        );
        assert_eq!(
            MusicTrack::resolve_for_state("camp", 1, None, &[], None, false),
            MusicTrack::CampfireFocus
        );
        assert_eq!(
            MusicTrack::resolve_for_state("tower", 1, None, &[], None, false),
            MusicTrack::MasterTower
        );
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 5, None, &[], None, false),
            MusicTrack::GuildHall
        );
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 2, None, &[], None, false),
            MusicTrack::DungeonExplore
        );
    }

    #[test]
    fn resolve_for_state_handles_floor7_dlc_explore_and_boss() {
        // Eksplorasi normal di Lantai 7 DLC (Sayap GenAI & Agen) -> DungeonExplore.
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 7, None, &[], None, false),
            MusicTrack::DungeonExplore
        );
        // Membaca scroll materi topik DLC (topic-29..34) -> CampfireFocus.
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 7, None, &[], Some("topic-29"), false),
            MusicTrack::CampfireFocus
        );
        // Pertarungan Boss 7 (Ilusionis Halusinasi Agung) aktif -> BossBattle.
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 7, Some(7), &[], None, false),
            MusicTrack::BossBattle
        );
        // Kemenangan Boss 7 (flag is_boss_victory = true) -> BossVictory.
        assert_eq!(
            MusicTrack::resolve_for_state("dungeon", 7, Some(7), &[], None, true),
            MusicTrack::BossVictory
        );
        // Boss 7 sudah ada di defeated_bosses -> BossVictory.
        assert_eq!(
            MusicTrack::resolve_for_state(
                "dungeon",
                7,
                Some(7),
                &["boss-7".to_string()],
                None,
                false
            ),
            MusicTrack::BossVictory
        );
    }
}
