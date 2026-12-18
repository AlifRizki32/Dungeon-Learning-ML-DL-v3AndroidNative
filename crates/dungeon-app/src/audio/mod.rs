//! Subsistem audio chiptune prosedural ringan (M5 — `SPEC.md` Bagian 4).
//!
//! - 100% sintesis PCM waktu-nyata murni Rust (nol berkas `.wav`/`.mp3` statis).
//! - 7 trek BGM 16-bar (256 langkah, 4 suara) + 11 efek suara dengan paritas v2.
//! - Bawaan MATI (`sound_enabled = false`, `music_enabled = false`) mengikuti v2;
//!   stream audio perangkat keras hanya dibuka secara malas (lazy) saat diaktifkan
//!   dan dilepas penuh saat `suspend()` (hemat baterai & rilis fokus audio Android).
//! - Backend `kira` (`#[cfg(feature = "kira-audio")]`) membungkus [`ChiptuneMixer`]
//!   sebagai `kira::sound::Sound` tunggal; saat fitur `kira-audio` mati, fallback
//!   no-op dipakai agar `cargo test` di host Linux tanpa ALSA selalu lulus.

pub mod synth;
pub mod tracks;

pub use synth::{
    AudioCommand, ChiptuneMixer, SfxKind, DEFAULT_MUSIC_VOLUME, DEFAULT_SAMPLE_RATE,
    DEFAULT_SFX_VOLUME,
};
pub use tracks::{
    count_tied_steps, midi_to_hz, MusicTrack, PercussionHit, TrackData, Waveform,
    BASS_LOWPASS_CUTOFF_HZ, NOTE_REST, NOTE_TIE, TRACK_COUNT, TRACK_STEPS,
};

use std::sync::{
    atomic::{AtomicU16, Ordering},
    Arc,
};

#[inline]
fn sanitize_volume_f64(value: f64, fallback: f32) -> f32 {
    if value.is_finite() {
        (value as f32).clamp(0.0, 1.0)
    } else {
        fallback
    }
}

/// Pengendali audio tingkat aplikasi yang dihubungkan dari `App` / `Engine`.
///
/// Seluruh metode aman dipanggil berulang setiap frame dari utas UI:
/// perubahan pengaturan dikirim ke utas audio melalui antrean `mpsc` bebas-kunci
/// hanya saat nilainya benar-benar berubah.
pub struct AudioEngine {
    sound_enabled: bool,
    sfx_volume: f32,
    music_enabled: bool,
    music_volume: f32,
    context_track: MusicTrack,
    preview_track: Option<MusicTrack>,
    suspended: bool,
    shared_steps: Arc<[AtomicU16; TRACK_COUNT]>,
    backend: AudioBackend,
    backend_init_failed: bool,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngine {
    /// Buat `AudioEngine` baru dalam keadaan MATI bawaan (tidak membuka perangkat audio).
    pub fn new() -> Self {
        Self {
            sound_enabled: false,
            sfx_volume: DEFAULT_SFX_VOLUME,
            music_enabled: false,
            music_volume: DEFAULT_MUSIC_VOLUME,
            context_track: MusicTrack::Title,
            preview_track: None,
            suspended: false,
            shared_steps: Arc::new(std::array::from_fn(|_| AtomicU16::new(0))),
            backend: AudioBackend::Inactive,
            backend_init_failed: false,
        }
    }

    /// Sinkronkan pengaturan audio dari `dungeon_core::state::GameState`.
    ///
    /// Membuka stream audio secara malas saat `sound_enabled || music_enabled`
    /// menjadi `true`, dan melepasnya saat keduanya `false` (kecuali pratinjau aktif).
    pub fn sync_settings(
        &mut self,
        sound_enabled: bool,
        sfx_volume: f64,
        music_enabled: bool,
        music_volume: f64,
    ) {
        let next_sfx_vol = sanitize_volume_f64(sfx_volume, DEFAULT_SFX_VOLUME);
        let next_music_vol = sanitize_volume_f64(music_volume, DEFAULT_MUSIC_VOLUME);

        let sound_changed = self.sound_enabled != sound_enabled;
        let sfx_vol_changed = (self.sfx_volume - next_sfx_vol).abs() > 0.0005;
        let music_changed = self.music_enabled != music_enabled;
        let music_vol_changed = (self.music_volume - next_music_vol).abs() > 0.0005;

        // Izinkan inisialisasi ulang backend bila pengguna menyalakan ulang audio.
        if (sound_changed && sound_enabled) || (music_changed && music_enabled) {
            self.backend_init_failed = false;
        }

        self.sound_enabled = sound_enabled;
        self.sfx_volume = next_sfx_vol;
        self.music_enabled = music_enabled;
        self.music_volume = next_music_vol;

        let was_running = self.backend.is_running();
        self.reconcile_backend();

        // Jika backend baru saja dibuat, `reconcile_backend` sudah mengirim state lengkap.
        if was_running && self.backend.is_running() {
            if sound_changed {
                self.backend.send(AudioCommand::SetSfxEnabled(sound_enabled));
            }
            if sfx_vol_changed {
                self.backend.send(AudioCommand::SetSfxVolume(next_sfx_vol));
            }
            if music_changed || music_vol_changed {
                self.push_effective_music_state();
            }
        }
    }

    /// Ganti tema BGM sesuai layar/konteks game saat ini.
    ///
    /// Bila tema konteks berubah saat pratinjau trek sedang diputar, pratinjau
    /// dihentikan otomatis (paritas `musicManager.ts`).
    pub fn set_track(&mut self, track: MusicTrack) {
        if self.context_track == track && self.preview_track.is_none() {
            return;
        }
        let context_changed = self.context_track != track;
        self.context_track = track;
        if context_changed && self.preview_track.is_some() {
            self.preview_track = None;
            self.reconcile_backend();
        }
        if self.backend.is_running() {
            self.backend
                .send(AudioCommand::SetTrack(self.effective_track()));
            self.push_effective_music_state();
        }
    }

    /// Putar salah satu dari 11 SFX prosedural v2 (no-op bila suara mati atau dijeda).
    pub fn play_sfx(&mut self, kind: SfxKind) {
        if !self.sound_enabled || self.suspended || self.sfx_volume <= 0.0 {
            return;
        }
        self.reconcile_backend();
        if self.backend.is_running() {
            self.backend.send(AudioCommand::PlaySfx(kind));
        }
    }

    /// Pratinjau satu trek dari kartu Pengaturan (klik trek yang sama menghentikan pratinjau).
    /// Mengembalikan `true` bila pratinjau mulai diputar, `false` bila dihentikan.
    pub fn preview_track(&mut self, track: MusicTrack) -> bool {
        if self.preview_track == Some(track) {
            self.stop_preview();
            return false;
        }
        self.backend_init_failed = false;
        self.preview_track = Some(track);
        // Pratinjau selalu mulai bersih di langkah 0 (paritas `musicManager.ts:530`).
        self.shared_steps[track.index()].store(0, Ordering::Relaxed);

        let was_running = self.backend.is_running();
        self.reconcile_backend();
        if was_running && self.backend.is_running() {
            self.backend.send(AudioCommand::SetTrack(track));
            self.push_effective_music_state();
        }
        true
    }

    /// Hentikan pratinjau trek dan kembali ke BGM konteks (atau diam bila musik mati).
    pub fn stop_preview(&mut self) {
        if self.preview_track.is_none() {
            return;
        }
        self.preview_track = None;
        self.reconcile_backend();
        if self.backend.is_running() {
            self.backend
                .send(AudioCommand::SetTrack(self.context_track));
            self.push_effective_music_state();
        }
    }

    /// Jeda audio dan lepas stream perangkat keras (panggil saat Android `Suspended` / background).
    pub fn suspend(&mut self) {
        if self.suspended {
            return;
        }
        self.suspended = true;
        if self.backend.is_running() {
            self.backend.send(AudioCommand::SetSuspended(true));
            self.backend.stop();
        }
    }

    /// Lanjutkan audio setelah aplikasi kembali ke latar depan (Android `Resumed`).
    pub fn resume(&mut self) {
        if !self.suspended {
            return;
        }
        self.suspended = false;
        self.backend_init_failed = false;
        self.reconcile_backend();
    }

    /// Apakah stream keluaran audio perangkat keras sedang aktif berjalan.
    ///
    /// Selalu `false` saat bawaan mati, saat `suspend()`, saat backend gagal dibuka,
    /// atau pada build fallback no-op tanpa fitur `kira-audio`.
    #[inline]
    pub fn is_active(&self) -> bool {
        self.backend.is_running()
    }

    /// Trek yang sedang aktif (pratinjau bila ada, jika tidak trek konteks).
    #[inline]
    pub fn current_track(&self) -> MusicTrack {
        self.effective_track()
    }

    /// Trek yang sedang dipratinjau di Pengaturan, bila ada.
    #[inline]
    pub fn previewing_track(&self) -> Option<MusicTrack> {
        self.preview_track
    }

    /// Apakah mesin audio sedang dalam status dijeda (`suspend()`).
    #[inline]
    pub fn is_suspended(&self) -> bool {
        self.suspended
    }

    /// Status logis pengaturan musik latar.
    #[inline]
    pub fn is_music_enabled(&self) -> bool {
        self.music_enabled
    }

    /// Status logis pengaturan efek suara.
    #[inline]
    pub fn is_sound_enabled(&self) -> bool {
        self.sound_enabled
    }

    #[inline]
    fn effective_track(&self) -> MusicTrack {
        self.preview_track.unwrap_or(self.context_track)
    }

    #[inline]
    fn effective_music_enabled(&self) -> bool {
        self.music_enabled || self.preview_track.is_some()
    }

    #[inline]
    fn effective_music_volume(&self) -> f32 {
        if self.preview_track.is_some() {
            if self.music_volume > 0.0 {
                self.music_volume
            } else {
                DEFAULT_MUSIC_VOLUME
            }
        } else {
            self.music_volume
        }
    }

    #[inline]
    fn wants_backend(&self) -> bool {
        !self.suspended && (self.music_enabled || self.sound_enabled || self.preview_track.is_some())
    }

    fn push_effective_music_state(&self) {
        self.backend
            .send(AudioCommand::SetMusicVolume(self.effective_music_volume()));
        self.backend
            .send(AudioCommand::SetMusicEnabled(self.effective_music_enabled()));
    }

    fn reconcile_backend(&mut self) {
        if !self.wants_backend() {
            if self.backend.is_running() {
                self.backend.send(AudioCommand::SetSuspended(true));
                self.backend.stop();
            }
            return;
        }

        if self.backend.is_running() || self.backend_init_failed {
            return;
        }

        match AudioBackend::start(Arc::clone(&self.shared_steps)) {
            Ok(backend) => {
                self.backend = backend;
                self.backend
                    .send(AudioCommand::SetTrack(self.effective_track()));
                self.backend
                    .send(AudioCommand::SetSfxVolume(self.sfx_volume));
                self.backend
                    .send(AudioCommand::SetSfxEnabled(self.sound_enabled));
                self.push_effective_music_state();
                self.backend.send(AudioCommand::SetSuspended(false));
            }
            Err(err) => {
                self.backend_init_failed = true;
                let _ = err;
                #[cfg(feature = "kira-audio")]
                log::warn!("audio backend (kira) tidak tersedia, lanjut mode senyap: {err}");
            }
        }
    }
}

// ============================================================================
// BACKEND KIRA (FEATURE `kira-audio`) VS FALLBACK NO-OP (HOST TEST TANPA ALSA)
// ============================================================================

#[cfg(feature = "kira-audio")]
mod backend_impl {
    use std::sync::{
        atomic::AtomicU16,
        mpsc::{self, Sender},
        Arc,
    };

    use kira::{
        info::Info,
        sound::{Sound, SoundData},
        track::MainTrackBuilder,
        AudioManager, AudioManagerSettings, Capacities, DefaultBackend, Frame,
    };

    use super::{AudioCommand, ChiptuneMixer, DEFAULT_SAMPLE_RATE, TRACK_COUNT};

    struct ChiptuneSoundData {
        mixer: ChiptuneMixer,
    }

    impl SoundData for ChiptuneSoundData {
        type Error = std::convert::Infallible;
        type Handle = ();

        fn into_sound(self) -> Result<(Box<dyn Sound>, Self::Handle), Self::Error> {
            Ok((Box::new(ChiptuneSound { mixer: self.mixer }), ()))
        }
    }

    struct ChiptuneSound {
        mixer: ChiptuneMixer,
    }

    impl Sound for ChiptuneSound {
        fn on_start_processing(&mut self) {
            self.mixer.poll_commands();
        }

        fn process(&mut self, out: &mut [Frame], dt: f64, _info: &Info) {
            if dt > 0.0 && dt.is_finite() {
                let sr = (1.0 / dt).round() as u32;
                if (8_000..=192_000).contains(&sr) {
                    self.mixer.set_sample_rate(sr);
                }
            }
            for frame in out.iter_mut() {
                let [left, right] = self.mixer.render_stereo_frame();
                *frame = Frame::new(left, right);
            }
        }

        fn finished(&self) -> bool {
            self.mixer.is_disconnected()
        }
    }

    pub enum AudioBackend {
        Inactive,
        Active {
            _manager: Box<AudioManager<DefaultBackend>>,
            tx: Sender<AudioCommand>,
        },
    }

    impl AudioBackend {
        pub fn start(
            shared_steps: Arc<[AtomicU16; TRACK_COUNT]>,
        ) -> Result<Self, String> {
            // Kapasitas minimal karena kita hanya memutar 1 Sound mixer prosedural tunggal.
            let settings = AudioManagerSettings {
                capacities: Capacities {
                    sub_track_capacity: 1,
                    send_track_capacity: 1,
                    clock_capacity: 1,
                    modulator_capacity: 1,
                    listener_capacity: 1,
                },
                main_track_builder: MainTrackBuilder::new().sound_capacity(2),
                internal_buffer_size: 256,
                ..Default::default()
            };

            let mut manager = AudioManager::<DefaultBackend>::new(settings)
                .map_err(|e| format!("AudioManager::new gagal: {e:?}"))?;

            let (tx, rx) = mpsc::channel();
            let mixer = ChiptuneMixer::with_commands(DEFAULT_SAMPLE_RATE, rx, Some(shared_steps));
            manager
                .play(ChiptuneSoundData { mixer })
                .map_err(|e| format!("AudioManager::play gagal: {e:?}"))?;

            Ok(AudioBackend::Active {
                _manager: Box::new(manager),
                tx,
            })
        }

        #[inline]
        pub fn is_running(&self) -> bool {
            matches!(self, AudioBackend::Active { .. })
        }

        #[inline]
        pub fn send(&self, cmd: AudioCommand) {
            if let AudioBackend::Active { tx, .. } = self {
                let _ = tx.send(cmd);
            }
        }

        pub fn stop(&mut self) {
            // Melepas `tx` + `AudioManager` menutup stream cpal/AAudio secara bersih.
            *self = AudioBackend::Inactive;
        }
    }

    #[cfg(test)]
    mod kira_tests {
        use super::*;
        use super::super::{AudioEngine, MusicTrack, SfxKind};
        use kira::info::MockInfoBuilder;

        #[test]
        fn kira_sound_wrapper_renders_frames_and_adapts_sample_rate() {
            let (tx, rx) = mpsc::channel();
            let mixer = ChiptuneMixer::with_commands(DEFAULT_SAMPLE_RATE, rx, None);
            let (mut sound, ()) = ChiptuneSoundData { mixer }.into_sound().unwrap();

            tx.send(AudioCommand::SetTrack(MusicTrack::BossVictory))
                .unwrap();
            tx.send(AudioCommand::SetMusicVolume(0.7)).unwrap();
            tx.send(AudioCommand::SetMusicEnabled(true)).unwrap();

            sound.on_start_processing();
            assert!(!sound.finished());

            let info = MockInfoBuilder::new().build();
            let mut buf = [Frame::ZERO; 4096];
            // Simulasikan perangkat Android 48 kHz.
            sound.process(&mut buf, 1.0 / 48_000.0, &info);

            let peak = buf
                .iter()
                .fold(0.0_f32, |acc, f| acc.max(f.left.abs()).max(f.right.abs()));
            assert!(peak > 0.02 && peak <= 1.0, "Kira Sound peak={peak}");

            drop(tx);
            sound.on_start_processing();
            assert!(sound.finished());
        }

        #[test]
        fn kira_audio_engine_lifecycle_lazy_starts_and_releases_on_suspend() {
            let mut engine = AudioEngine::new();
            assert!(!engine.is_active(), "default OFF must not open AudioManager");

            engine.sync_settings(true, 0.75, true, 0.35);
            // Pada MockBackend pasti aktif; pada cpal headless mungkin fallback aman.
            let started = engine.is_active();
            engine.set_track(MusicTrack::DungeonExplore);
            engine.play_sfx(SfxKind::Click);

            engine.suspend();
            assert!(!engine.is_active(), "suspend must stop AudioManager");

            engine.resume();
            assert_eq!(engine.is_active(), started);

            engine.sync_settings(false, 0.75, false, 0.35);
            assert!(!engine.is_active(), "disabling audio must release AudioManager");
        }
    }
}

#[cfg(not(feature = "kira-audio"))]
mod backend_impl {
    use std::sync::{atomic::AtomicU16, Arc};

    use super::{AudioCommand, TRACK_COUNT};

    /// Fallback no-op ketika fitur `kira-audio` tidak diaktifkan (mis. `cargo test` host).
    pub enum AudioBackend {
        Inactive,
    }

    impl AudioBackend {
        pub fn start(_shared_steps: Arc<[AtomicU16; TRACK_COUNT]>) -> Result<Self, String> {
            Ok(AudioBackend::Inactive)
        }

        #[inline]
        pub fn is_running(&self) -> bool {
            false
        }

        #[inline]
        pub fn send(&self, _cmd: AudioCommand) {}

        pub fn stop(&mut self) {
            *self = AudioBackend::Inactive;
        }
    }
}

use backend_impl::AudioBackend;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_engine_defaults_off_and_tracks_state_safely() {
        let mut engine = AudioEngine::new();
        assert!(!engine.is_active());
        assert!(!engine.is_music_enabled());
        assert!(!engine.is_sound_enabled());
        assert!(!engine.is_suspended());
        assert_eq!(engine.current_track(), MusicTrack::Title);
        assert_eq!(engine.previewing_track(), None);

        // Sinkronisasi pengaturan dengan nilai valid & NaN/out-of-range.
        engine.sync_settings(true, 1.5, true, f64::NAN);
        assert!(engine.is_sound_enabled());
        assert!(engine.is_music_enabled());
        assert!((engine.sfx_volume - 1.0).abs() < 1e-6);
        assert!((engine.music_volume - DEFAULT_MUSIC_VOLUME).abs() < 1e-6);

        // Pergantian trek & pratinjau.
        engine.set_track(MusicTrack::GuildHall);
        assert_eq!(engine.current_track(), MusicTrack::GuildHall);

        assert!(engine.preview_track(MusicTrack::BossBattle));
        assert_eq!(engine.previewing_track(), Some(MusicTrack::BossBattle));
        assert_eq!(engine.current_track(), MusicTrack::BossBattle);

        // Klik trek pratinjau yang sama mematikan pratinjau.
        assert!(!engine.preview_track(MusicTrack::BossBattle));
        assert_eq!(engine.previewing_track(), None);
        assert_eq!(engine.current_track(), MusicTrack::GuildHall);

        // Pindah trek konteks saat pratinjau aktif menghentikan pratinjau.
        assert!(engine.preview_track(MusicTrack::CampfireFocus));
        engine.set_track(MusicTrack::MasterTower);
        assert_eq!(engine.previewing_track(), None);
        assert_eq!(engine.current_track(), MusicTrack::MasterTower);

        // Siklus suspend/resume & SFX aman tanpa panic pada build no-op.
        engine.play_sfx(SfxKind::LevelUp);
        engine.suspend();
        assert!(engine.is_suspended());
        assert!(!engine.is_active());
        engine.play_sfx(SfxKind::Click);
        engine.resume();
        assert!(!engine.is_suspended());
    }
}
