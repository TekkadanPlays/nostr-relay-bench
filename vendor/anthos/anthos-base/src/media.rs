//! Backend-agnostic media playback command & snapshot traits (`MediaBackend`, `MediaCommand`,
//! `MediaPlaybackSnapshot`) plus deterministic [`MockMediaBackend`] for headless testing.

use gpui::SharedString;

use crate::VideoFrameSink;

/// Playback transport command dispatched by UI controls or sync engines into any [`MediaBackend`].
#[derive(Clone, Debug, PartialEq)]
pub enum MediaCommand {
    Load(SharedString),
    Play,
    Pause,
    TogglePlay,
    SeekMs(u64),
    SetVolume(f32),
    SetMuted(bool),
    SetPlaybackRate(f32),
    Stop,
}

/// Serializable playback status snapshot read by `VideoSurface`, `MediaTimeline`, and transport bars.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaPlaybackSnapshot {
    pub source: Option<SharedString>,
    pub playing: bool,
    pub buffering: bool,
    pub live: bool,
    pub position_ms: u64,
    pub duration_ms: Option<u64>,
    pub volume: f32,
    pub muted: bool,
    pub playback_rate: f32,
    pub video_dimensions: Option<(u32, u32)>,
    pub error: Option<SharedString>,
}

impl Default for MediaPlaybackSnapshot {
    fn default() -> Self {
        Self {
            source: None,
            playing: false,
            buffering: false,
            live: false,
            position_ms: 0,
            duration_ms: None,
            volume: 1.0,
            muted: false,
            playback_rate: 1.0,
            video_dimensions: None,
            error: None,
        }
    }
}

/// Framework-level trait bridging pluggable native/WASM decoders (`MediaFoundation`, GStreamer,
/// `<video>` element, `threers-codec`) to `anthos-kit` media views.
pub trait MediaBackend: 'static {
    fn dispatch(&mut self, cmd: MediaCommand);
    fn snapshot(&self) -> MediaPlaybackSnapshot;
    fn video_sink(&self) -> Option<VideoFrameSink> {
        None
    }
}

/// Deterministic in-memory [`MediaBackend`] for unit/E2E tests and rapid prototyping.
#[derive(Clone)]
pub struct MockMediaBackend {
    snap: MediaPlaybackSnapshot,
    sink: VideoFrameSink,
}

impl Default for MockMediaBackend {
    fn default() -> Self {
        Self::new(Some(180_000))
    }
}

impl MockMediaBackend {
    pub fn new(duration_ms: Option<u64>) -> Self {
        Self {
            snap: MediaPlaybackSnapshot {
                duration_ms,
                ..Default::default()
            },
            sink: VideoFrameSink::new(),
        }
    }

    pub fn advance(&mut self, elapsed_ms: u64) {
        if self.snap.playing {
            let scaled = ((elapsed_ms as f32) * self.snap.playback_rate).round() as u64;
            let next = self.snap.position_ms.saturating_add(scaled);
            self.snap.position_ms = match self.snap.duration_ms {
                Some(dur) => next.min(dur),
                None => next,
            };
        }
    }
}

impl MediaBackend for MockMediaBackend {
    fn dispatch(&mut self, cmd: MediaCommand) {
        match cmd {
            MediaCommand::Load(src) => {
                self.snap.source = Some(src);
                self.snap.position_ms = 0;
                self.snap.error = None;
            }
            MediaCommand::Play => self.snap.playing = true,
            MediaCommand::Pause => self.snap.playing = false,
            MediaCommand::TogglePlay => self.snap.playing = !self.snap.playing,
            MediaCommand::SeekMs(ms) => {
                self.snap.position_ms = match self.snap.duration_ms {
                    Some(dur) => ms.min(dur),
                    None => ms,
                };
            }
            MediaCommand::SetVolume(vol) => self.snap.volume = vol.clamp(0.0, 1.0),
            MediaCommand::SetMuted(muted) => self.snap.muted = muted,
            MediaCommand::SetPlaybackRate(rate) => self.snap.playback_rate = rate.clamp(0.25, 4.0),
            MediaCommand::Stop => {
                self.snap.playing = false;
                self.snap.position_ms = 0;
                self.sink.clear();
            }
        }
    }

    fn snapshot(&self) -> MediaPlaybackSnapshot {
        self.snap.clone()
    }

    fn video_sink(&self) -> Option<VideoFrameSink> {
        Some(self.sink.clone())
    }
}
