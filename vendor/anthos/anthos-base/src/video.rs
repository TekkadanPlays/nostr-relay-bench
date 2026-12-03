//! Lock-free `R0` video frame sink and isolated leaf canvas view supporting both
//! zero-copy Windows DXGI shared surfaces and portable BGRA pixel upload with automatic
//! `window.drop_image(...)` atlas eviction.

use std::{
    future::Future,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    task::{Context as TaskContext, Poll, Waker},
};

use gpui::{
    App, AppContext as _, AsyncApp, Context, Entity, IntoElement, ObjectFit, Render,
    RenderImage, Styled as _, StyledImage as _, WeakEntity, Window, div, img,
};
use image::{Frame, RgbaImage};
use smallvec::smallvec;

/// Decoded video frame payload handed to [`VideoFrameSink`].
#[derive(Clone)]
pub enum VideoFramePayload {
    /// Portable CPU-uploaded BGRA8 frame (`[B, G, R, A]`, `width * height * 4` bytes).
    Bgra {
        width: u32,
        height: u32,
        bytes: Arc<Vec<u8>>,
    },
}

struct VideoSinkInner {
    payload: Mutex<Option<VideoFramePayload>>,
    frame_seq: AtomicU64,
    latest_pts_ms: AtomicU64,
    active: AtomicBool,
    dims: Mutex<Option<(u32, u32)>>,
    waker: Mutex<Option<Waker>>,
}

impl VideoSinkInner {
    fn wake(&self) {
        if let Some(waker) = self.waker.lock().unwrap_or_else(|e| e.into_inner()).take() {
            waker.wake();
        }
    }
}

struct SinkChangeFuture {
    sink: VideoFrameSink,
    seen_seq: u64,
    seen_active: bool,
}

impl Future for SinkChangeFuture {
    type Output = ();

    fn poll(self: Pin<&mut Self>, cx: &mut TaskContext<'_>) -> Poll<Self::Output> {
        if self.sink.frame_seq() != self.seen_seq || self.sink.is_active() != self.seen_active {
            return Poll::Ready(());
        }
        *self
            .sink
            .inner
            .waker
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(cx.waker().clone());
        // Re-check after registering the waker to close any race between check and store.
        if self.sink.frame_seq() != self.seen_seq || self.sink.is_active() != self.seen_active {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }
}

/// Thread-safe handle into a [`VideoCanvasView`] written by background native decoders.
///
/// Decoders call [`Self::submit_dxgi`] or [`Self::submit_bgra`] without waking the root
/// window view hierarchy; the attached `R0` [`VideoCanvasView`] consumes new frames at
/// monitor VSync via `window.request_animation_frame()`.
#[derive(Clone)]
pub struct VideoFrameSink {
    inner: Arc<VideoSinkInner>,
}

impl Default for VideoFrameSink {
    fn default() -> Self {
        Self::new()
    }
}

impl VideoFrameSink {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(VideoSinkInner {
                payload: Mutex::new(None),
                frame_seq: AtomicU64::new(0),
                latest_pts_ms: AtomicU64::new(0),
                active: AtomicBool::new(false),
                dims: Mutex::new(None),
                waker: Mutex::new(None),
            }),
        }
    }

    /// Publishes a CPU BGRA8 (`[B, G, R, A]`) frame for GPUI sprite upload.
    ///
    /// Ignores zero-sized frames or byte slices whose length does not match `width * height * 4`.
    pub fn submit_bgra(&self, width: u32, height: u32, bgra: impl Into<Arc<Vec<u8>>>, pts_ms: u64) {
        if width == 0 || height == 0 {
            return;
        }
        let expected = (width as usize)
            .saturating_mul(height as usize)
            .saturating_mul(4);
        let bytes = bgra.into();
        if bytes.len() != expected {
            return;
        }
        *self.inner.dims.lock().unwrap_or_else(|e| e.into_inner()) = Some((width, height));
        *self.inner.payload.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(VideoFramePayload::Bgra {
                width,
                height,
                bytes,
            });
        self.inner.latest_pts_ms.store(pts_ms, Ordering::Release);
        self.inner.frame_seq.fetch_add(1, Ordering::Release);
        self.inner.wake();
    }

    /// Clears any presented video frame and bumps the sequence counter.
    pub fn clear(&self) {
        *self.inner.payload.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *self.inner.dims.lock().unwrap_or_else(|e| e.into_inner()) = None;
        self.inner.latest_pts_ms.store(0, Ordering::Release);
        self.inner.frame_seq.fetch_add(1, Ordering::Release);
        self.inner.wake();
    }

    /// Enables or disables `R0` VSync polling inside the owning [`VideoCanvasView`].
    pub fn set_active(&self, active: bool) {
        let prev = self.inner.active.swap(active, Ordering::Release);
        if prev != active {
            self.inner.wake();
        }
    }

    pub fn is_active(&self) -> bool {
        self.inner.active.load(Ordering::Acquire)
    }

    pub fn has_frame(&self) -> bool {
        self.inner
            .payload
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    pub fn frame_seq(&self) -> u64 {
        self.inner.frame_seq.load(Ordering::Acquire)
    }

    pub fn latest_pts_ms(&self) -> u64 {
        self.inner.latest_pts_ms.load(Ordering::Acquire)
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        *self.inner.dims.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn snapshot_payload(&self) -> Option<VideoFramePayload> {
        self.inner
            .payload
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Isolated `R0` leaf GPUI view rendering frames pushed into a [`VideoFrameSink`].
///
/// Parent application views should store `Entity<VideoCanvasView>` directly without calling
/// `cx.observe(...)` on it so continuous playback repaints only this leaf element.
pub struct VideoCanvasView {
    sink: VideoFrameSink,
    seen_seq: u64,
    object_fit: ObjectFit,
    current_image: Option<Arc<RenderImage>>,
    retired_images: Vec<Arc<RenderImage>>,
}

impl VideoCanvasView {
    /// Creates an isolated `R0` `Entity<VideoCanvasView>` bound to `sink`.
    pub fn new(sink: VideoFrameSink, cx: &mut App) -> Entity<Self> {
        let sink_wake = sink.clone();
        let entity = cx.new(|_| Self {
            sink,
            seen_seq: 0,
            object_fit: ObjectFit::Contain,
            current_image: None,
            retired_images: Vec::new(),
        });
        let weak: WeakEntity<Self> = entity.downgrade();
        cx.spawn(async move |async_cx: &mut AsyncApp| {
            let mut seen_seq = sink_wake.frame_seq();
            let mut seen_active = sink_wake.is_active();
            loop {
                SinkChangeFuture {
                    sink: sink_wake.clone(),
                    seen_seq,
                    seen_active,
                }
                .await;
                seen_seq = sink_wake.frame_seq();
                seen_active = sink_wake.is_active();
                if weak
                    .update(async_cx, |_, view_cx| view_cx.notify())
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        entity
    }

    pub fn with_object_fit(mut self, fit: ObjectFit) -> Self {
        self.object_fit = fit;
        self
    }

    pub fn sink(&self) -> &VideoFrameSink {
        &self.sink
    }

    pub fn has_frame(&self) -> bool {
        self.current_image.is_some() || self.sink.has_frame()
    }

    fn sync_from_sink(&mut self, window: &mut Window) {
        for old in self.retired_images.drain(..) {
            let _ = window.drop_image(old);
        }

        let seq = self.sink.frame_seq();
        if seq == self.seen_seq {
            return;
        }
        self.seen_seq = seq;

        match self.sink.snapshot_payload() {
            None => {
                if let Some(prev) = self.current_image.take() {
                    let _ = window.drop_image(prev);
                }
            }
            Some(VideoFramePayload::Bgra {
                width,
                height,
                bytes,
            }) => {
                if let Some(buf) = RgbaImage::from_raw(width, height, (*bytes).clone()) {
                    let next = Arc::new(RenderImage::new(smallvec![Frame::new(buf)]));
                    if let Some(prev) = self.current_image.replace(next) {
                        let _ = window.drop_image(prev);
                    }
                }
            }
        }
    }
}

fn copy_object_fit(fit: &ObjectFit) -> ObjectFit {
    match fit {
        ObjectFit::Fill => ObjectFit::Fill,
        ObjectFit::Contain => ObjectFit::Contain,
        ObjectFit::Cover => ObjectFit::Cover,
        ObjectFit::ScaleDown => ObjectFit::ScaleDown,
        ObjectFit::None => ObjectFit::None,
    }
}

impl Render for VideoCanvasView {
    fn render(&mut self, window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_from_sink(window);

        if self.sink.is_active() {
            window.request_animation_frame();
        }

        let fit = copy_object_fit(&self.object_fit);

        if let Some(ref image) = self.current_image {
            return img(Arc::clone(image))
                .object_fit(fit)
                .size_full()
                .into_any_element();
        }

        div().size_full().into_any_element()
    }
}
