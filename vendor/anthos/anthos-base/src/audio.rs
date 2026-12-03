//! Lock-free-friendly PCM audio ring buffer and cross-platform [`AudioOutputSink`]
//! backed by Windows WASAPI shared-mode `f32` speaker output natively on Windows
//! and a deterministic ring buffer in headless tests and `wasm32`.

use std::{
    collections::VecDeque,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
};
#[cfg(all(target_os = "windows", not(test)))]
use std::time::Duration;

const TARGET_SAMPLE_RATE: u32 = 48_000;
const TARGET_CHANNELS: usize = 2;

/// Resamples mono or multi-channel interleaved `f32` PCM (`src`) into stereo `[L, R]` `f32`
/// frames scaled by `gain`, advancing `cursor` by `step_ratio` source frames per output frame.
///
/// Returns `(interleaved_stereo_samples, consumed_source_frames)`.
pub fn resample_and_scale_stereo(
    src: &[f32],
    channels: u16,
    step_ratio: f64,
    gain: f32,
    out_frames: usize,
    cursor: &mut f64,
) -> (Vec<f32>, usize) {
    let ch = channels.max(1) as usize;
    let total_src_frames = src.len() / ch;
    if total_src_frames == 0 || out_frames == 0 {
        return (Vec::new(), 0);
    }

    let step = step_ratio.clamp(0.0625, 16.0);
    let safe_gain = gain.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(out_frames * TARGET_CHANNELS);

    for _ in 0..out_frames {
        let pos = *cursor;
        let idx0 = pos.floor() as usize;
        if idx0 >= total_src_frames {
            break;
        }
        let frac = (pos - idx0 as f64) as f32;
        let idx1 = (idx0 + 1).min(total_src_frames - 1);

        let base0 = idx0 * ch;
        let base1 = idx1 * ch;
        let l0 = src[base0];
        let r0 = if ch >= 2 { src[base0 + 1] } else { l0 };
        let l1 = src[base1];
        let r1 = if ch >= 2 { src[base1 + 1] } else { l1 };

        let l = (l0 + (l1 - l0) * frac) * safe_gain;
        let r = (r0 + (r1 - r0) * frac) * safe_gain;
        out.push(l);
        out.push(r);
        *cursor = pos + step;
    }

    let consumed = (*cursor).floor() as usize;
    let consumed_clamped = consumed.min(total_src_frames);
    *cursor -= consumed_clamped as f64;
    if *cursor < 0.0 {
        *cursor = 0.0;
    }
    (out, consumed_clamped)
}

struct AudioRingState {
    samples: VecDeque<f32>,
    sample_rate: u32,
    channels: u16,
    cursor: f64,
}

impl Default for AudioRingState {
    fn default() -> Self {
        Self {
            samples: VecDeque::with_capacity(TARGET_SAMPLE_RATE as usize * TARGET_CHANNELS),
            sample_rate: TARGET_SAMPLE_RATE,
            channels: TARGET_CHANNELS as u16,
            cursor: 0.0,
        }
    }
}

struct AudioSinkInner {
    ring: Mutex<AudioRingState>,
    volume_bits: AtomicU32,
    muted: AtomicBool,
    rate_bits: AtomicU32,
    shutdown: AtomicBool,
    flush_epoch: AtomicU64,
}

/// Shared framework audio output sink supporting native WASAPI shared-mode playback
/// on Windows desktop and deterministic ring-buffer inspection in tests / `wasm32`.
#[derive(Clone)]
pub struct AudioOutputSink {
    inner: Arc<AudioSinkInner>,
}

impl Default for AudioOutputSink {
    fn default() -> Self {
        Self::headless()
    }
}

impl AudioOutputSink {
    /// Creates an isolated ring-buffer-only [`AudioOutputSink`] suitable for unit/headless tests and `wasm32`.
    pub fn headless() -> Self {
        Self {
            inner: Arc::new(AudioSinkInner {
                ring: Mutex::new(AudioRingState::default()),
                volume_bits: AtomicU32::new(1.0_f32.to_bits()),
                muted: AtomicBool::new(false),
                rate_bits: AtomicU32::new(1.0_f32.to_bits()),
                shutdown: AtomicBool::new(false),
                flush_epoch: AtomicU64::new(0),
            }),
        }
    }

    /// Creates a real system audio output sink (WASAPI 48 kHz stereo on Windows outside tests),
    /// falling back cleanly to [`Self::headless`] when running in tests, non-Windows targets, or CI without hardware audio.
    pub fn system_default() -> Self {
        let sink = Self::headless();
        #[cfg(all(target_os = "windows", not(test)))]
        {
            if std::env::var_os("ANTHOS_HEADLESS_AUDIO").is_none() {
                let inner = sink.inner.clone();
                let _ = std::thread::Builder::new()
                    .name("anthos-wasapi-audio".into())
                    .spawn(move || wasapi_worker_loop(inner));
            }
        }
        sink
    }

    /// Enqueues interleaved `f32` PCM samples, clamping ring latency to ~2 seconds.
    pub fn push_interleaved_f32(&self, samples: &[f32], sample_rate: u32, channels: u16) {
        let ch = channels.max(1);
        let sr = sample_rate.max(8_000);
        let aligned_len = samples.len() - (samples.len() % ch as usize);
        if aligned_len == 0 {
            return;
        }
        let mut ring = self.inner.ring.lock().unwrap_or_else(|e| e.into_inner());
        if ring.sample_rate != sr || ring.channels != ch {
            ring.samples.clear();
            ring.sample_rate = sr;
            ring.channels = ch;
            ring.cursor = 0.0;
        }
        ring.samples.extend(samples[..aligned_len].iter().copied());
        let max_samples = (sr as usize).saturating_mul(ch as usize).saturating_mul(2);
        if ring.samples.len() > max_samples {
            let excess = ring.samples.len() - max_samples;
            let drop_aligned = excess - (excess % ch as usize);
            if drop_aligned > 0 {
                ring.samples.drain(..drop_aligned);
            }
        }
    }

    /// Drains up to `out_frames` resampled & volume/mute-scaled stereo (`[L, R]`) frames.
    pub fn drain_stereo_frames(&self, out_frames: usize) -> Vec<f32> {
        fill_stereo_block(&self.inner, out_frames)
    }

    pub fn queued_frames(&self) -> usize {
        let ring = self.inner.ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.samples.len() / ring.channels.max(1) as usize
    }

    pub fn set_volume(&self, volume: f32) {
        self.inner
            .volume_bits
            .store(volume.clamp(0.0, 1.0).to_bits(), Ordering::Release);
    }

    pub fn volume(&self) -> f32 {
        f32::from_bits(self.inner.volume_bits.load(Ordering::Acquire))
    }

    pub fn set_muted(&self, muted: bool) {
        self.inner.muted.store(muted, Ordering::Release);
    }

    pub fn is_muted(&self) -> bool {
        self.inner.muted.load(Ordering::Acquire)
    }

    pub fn set_playback_rate(&self, rate: f32) {
        self.inner
            .rate_bits
            .store(rate.clamp(0.25, 4.0).to_bits(), Ordering::Release);
    }

    pub fn playback_rate(&self) -> f32 {
        f32::from_bits(self.inner.rate_bits.load(Ordering::Acquire))
    }

    pub fn clear(&self) {
        let mut ring = self.inner.ring.lock().unwrap_or_else(|e| e.into_inner());
        ring.samples.clear();
        ring.cursor = 0.0;
        drop(ring);
        self.inner.flush_epoch.fetch_add(1, Ordering::Release);
    }

    pub fn shutdown(&self) {
        self.inner.shutdown.store(true, Ordering::Release);
        self.clear();
    }
}

impl Drop for AudioSinkInner {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
    }
}

fn fill_stereo_block(inner: &AudioSinkInner, frames_needed: usize) -> Vec<f32> {
    if frames_needed == 0 {
        return Vec::new();
    }
    let volume = f32::from_bits(inner.volume_bits.load(Ordering::Acquire));
    let muted = inner.muted.load(Ordering::Acquire);
    let gain = if muted { 0.0 } else { volume };
    let rate = f64::from(f32::from_bits(inner.rate_bits.load(Ordering::Acquire)).clamp(0.25, 4.0));

    let mut ring = inner.ring.lock().unwrap_or_else(|e| e.into_inner());
    let ch = ring.channels.max(1);
    let sr = ring.sample_rate.max(8_000);
    let step_ratio = (f64::from(sr) / f64::from(TARGET_SAMPLE_RATE)) * rate;

    if ring.samples.is_empty() {
        return Vec::new();
    }
    let mut cursor = ring.cursor;
    let contiguous = ring.samples.make_contiguous();
    let (out, consumed) =
        resample_and_scale_stereo(contiguous, ch, step_ratio, gain, frames_needed, &mut cursor);
    ring.cursor = cursor;
    if consumed > 0 {
        let drop_elems = consumed.saturating_mul(ch as usize).min(ring.samples.len());
        ring.samples.drain(..drop_elems);
    }
    out
}

#[cfg(all(target_os = "windows", not(test)))]
fn wasapi_worker_loop(inner: Arc<AudioSinkInner>) {
    use std::mem::ManuallyDrop;

    use windows::Win32::{
        Media::Audio::{
            AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, IAudioClient, IAudioRenderClient, IMMDevice,
            IMMDeviceEnumerator, MMDeviceEnumerator, WAVEFORMATEX, eConsole, eRender,
        },
        System::Com::{
            CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
    };

    const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;

    let com_hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let com_inited = com_hr.is_ok();

    let init_wasapi = || -> Option<(IAudioClient, IAudioRenderClient, u32)> {
        let enumerator: IMMDeviceEnumerator =
            unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.ok()?;
        let device: IMMDevice =
            unsafe { enumerator.GetDefaultAudioEndpoint(eRender, eConsole) }.ok()?;
        let audio_client: IAudioClient = unsafe { device.Activate(CLSCTX_ALL, None) }.ok()?;

        let wfx = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
            nChannels: TARGET_CHANNELS as u16,
            nSamplesPerSec: TARGET_SAMPLE_RATE,
            nAvgBytesPerSec: TARGET_SAMPLE_RATE * (TARGET_CHANNELS as u32) * 4,
            nBlockAlign: (TARGET_CHANNELS as u16) * 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };

        let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        unsafe {
            audio_client.Initialize(
                AUDCLNT_SHAREMODE_SHARED,
                flags,
                1_000_000,
                0,
                &wfx,
                None,
            )
        }
        .ok()?;

        let buffer_frames = unsafe { audio_client.GetBufferSize() }.ok()?;
        let render_client: IAudioRenderClient = unsafe { audio_client.GetService() }.ok()?;
        unsafe { audio_client.Start() }.ok()?;
        Some((audio_client, render_client, buffer_frames))
    };

    let Some((audio_client_raw, render_client_raw, buffer_frames)) = init_wasapi() else {
        if com_inited {
            unsafe { CoUninitialize() };
        }
        return;
    };

    let audio_client = ManuallyDrop::new(audio_client_raw);
    let render_client = ManuallyDrop::new(render_client_raw);
    let mut seen_flush = inner.flush_epoch.load(Ordering::Acquire);

    while !inner.shutdown.load(Ordering::Acquire) {
        let cur_flush = inner.flush_epoch.load(Ordering::Acquire);
        if cur_flush != seen_flush {
            seen_flush = cur_flush;
            let _ = unsafe { audio_client.Stop() };
            let _ = unsafe { audio_client.Reset() };
            let _ = unsafe { audio_client.Start() };
        }

        let padding = unsafe { audio_client.GetCurrentPadding() }.unwrap_or(buffer_frames);
        let available = buffer_frames.saturating_sub(padding) as usize;
        if available > 0 {
            let mut block = fill_stereo_block(&inner, available);
            block.resize(available * TARGET_CHANNELS, 0.0);
            if let Ok(dst_ptr) = unsafe { render_client.GetBuffer(available as u32) } {
                // SAFETY: `GetBuffer(available)` returns `available * TARGET_CHANNELS` writable `f32` samples.
                unsafe {
                    let dst = std::slice::from_raw_parts_mut(
                        dst_ptr.cast::<f32>(),
                        available * TARGET_CHANNELS,
                    );
                    dst.copy_from_slice(&block);
                    let _ = render_client.ReleaseBuffer(available as u32, 0);
                }
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let _ = unsafe { audio_client.Stop() };
    let _ = ManuallyDrop::into_inner(render_client);
    let _ = ManuallyDrop::into_inner(audio_client);
    if com_inited {
        unsafe { CoUninitialize() };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_sink_resamples_scales_volume_mutes_and_caps_buffer() {
        let sink = AudioOutputSink::headless();
        // 4800 mono samples at 0.5 amplitude (100ms at 48kHz)
        let samples = vec![0.5_f32; 4800];
        sink.push_interleaved_f32(&samples, 48_000, 1);
        assert_eq!(sink.queued_frames(), 4800);

        sink.set_volume(0.5);
        let out = sink.drain_stereo_frames(4);
        assert_eq!(out.len(), 8);
        assert!((out[0] - 0.25).abs() < 1e-4);
        assert!((out[1] - 0.25).abs() < 1e-4);

        sink.set_muted(true);
        let muted_out = sink.drain_stereo_frames(4);
        assert!(muted_out.iter().all(|s| *s == 0.0));

        // Capped at 2 seconds max latency (96,000 frames at 48kHz).
        sink.push_interleaved_f32(&vec![0.1_f32; 48_000 * 5], 48_000, 1);
        assert!(sink.queued_frames() <= 48_000 * 2);
    }
}
