use crate::{DevicePixels, Pixels, Result, SharedString, Size, size};
use smallvec::SmallVec;
use std::sync::Arc;

use image::{Delay, Frame};
use std::{
    borrow::Cow,
    fmt,
    hash::Hash,
    sync::atomic::{AtomicUsize, Ordering::SeqCst},
};

/// A source of assets for this app to use.
pub trait AssetSource: 'static + Send + Sync {
    /// Load the given asset from the source path.
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>>;

    /// List the assets at the given path.
    fn list(&self, path: &str) -> Result<Vec<SharedString>>;
}

impl AssetSource for () {
    fn load(&self, _path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(None)
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

/// A unique identifier for the image cache
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct ImageId(pub usize);

#[derive(PartialEq, Eq, Hash, Clone)]
pub(crate) struct RenderImageParams {
    pub(crate) image_id: ImageId,
    pub(crate) frame_index: usize,
}

/// A cached and processed image, in BGRA format
pub struct RenderImage {
    /// The ID associated with this image
    pub id: ImageId,
    /// The scale factor of this image on render.
    pub(crate) scale_factor: f32,
    data: SmallVec<[Frame; 1]>,
    stream: Option<std::sync::Weak<dyn ImageStream>>,
    planar: Option<PlanarFrame>,
    planar_bytes: std::sync::OnceLock<Vec<u8>>,
}

/// Immutable I420 planes. The producer retains the decoded buffer until the last paint releases it.
/// BGRA is requested only by renderers without a planar pipeline or explicit pixel consumers.
pub trait PlanarImage: Send + Sync + fmt::Debug {
    /// Limited-range BT.709 screen content. Legacy camera sources use BT.601.
    fn bt709(&self) -> bool { false }
    /// Width and height of the luma plane.
    fn dimensions(&self) -> (u32, u32);
    /// Y, U and V planes, with their row strides in bytes.
    fn planes(&self) -> [(&[u8], u32); 3];
    /// Convert to BGRA for software consumers.
    fn to_bgra(&self) -> Vec<u8>;
}

#[derive(Clone, Debug)]
// `stream_id` and `content_id` are read by the Windows renderer only.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct PlanarFrame {
    pub stream_id: u64,
    pub content_id: ImageId,
    pub image: Arc<dyn PlanarImage>,
    pub mirrored: bool,
}

/// Display time for an animated image frame. Match the browser image path
/// (Blink DeferredImageDecoder::FrameDurationAtIndex and Gecko FrameTimeout).
/// A short or missing delay means 100 ms, including exactly 10 ms.
pub fn image_frame_duration(delay: Delay) -> std::time::Duration {
    use std::time::Duration;
    let duration = Duration::from(delay);
    if duration <= Duration::from_millis(10) {
        Duration::from_millis(100)
    } else {
        duration
    }
}

/// An externally decoded, bounded animation. Layout uses a stable poster; only visible paint
/// requests advance playback and wake its producer.
pub trait ImageStream: Send + Sync {
    /// Sample playback during visible paint and return its next wake-up deadline.
    fn frame(&self, now: std::time::Instant, playing: bool) -> StreamFrame;
}
/// A decoded frame and the time until another sample is needed.
pub struct StreamFrame {
    /// A single-frame image in the same dimensions as the stream's poster.
    pub image: Arc<RenderImage>,
    /// None when no further repaint is necessary.
    pub repaint_after: Option<std::time::Duration>,
}

impl PartialEq for RenderImage {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for RenderImage {}

impl RenderImage {
    /// Create a new image from the given data.
    pub fn new(data: impl Into<SmallVec<[Frame; 1]>>) -> Self {
        static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

        Self {
            id: ImageId(NEXT_ID.fetch_add(1, SeqCst)),
            scale_factor: 1.0,
            data: data.into(),
            stream: None,
            planar: None,
            planar_bytes: std::sync::OnceLock::new(),
        }
    }

    /// Retain video planes without expanding them to four bytes per pixel on the CPU.
    pub fn from_planar(stream_id: u64, image: Arc<dyn PlanarImage>) -> Self {
        let mut result = Self::new(SmallVec::<[Frame; 1]>::new());
        result.planar = Some(PlanarFrame { stream_id, content_id: result.id, image, mirrored: false });
        result
    }

    /// Mirror a planar frame by changing texture coordinates, without copying its pixels.
    pub fn mirrored_planar(&self) -> Option<Self> {
        let mut planar = self.planar.clone()?;
        planar.mirrored = !planar.mirrored;
        let mut result = Self::new(SmallVec::<[Frame; 1]>::new());
        result.planar = Some(planar);
        result.stream = self.stream.clone();
        Some(result)
    }

    pub(crate) fn planar(&self) -> Option<&PlanarFrame> { self.planar.as_ref() }

    /// Borrow the original I420 planes for consumers that can avoid a BGRA conversion.
    pub fn planar_image(&self) -> Option<&dyn PlanarImage> {
        self.planar.as_ref().map(|frame| frame.image.as_ref())
    }

    /// Attach a weak playback source; the caller owns its lifetime.
    pub fn with_stream(mut self,stream:std::sync::Weak<dyn ImageStream>)->Self {self.stream=Some(stream);self}
    /// Upgrade the playback source while its owner is alive.
    pub fn stream(&self)->Option<Arc<dyn ImageStream>> {self.stream.as_ref()?.upgrade()}

    /// Convert this image into a byte slice.
    pub fn as_bytes(&self, frame_index: usize) -> Option<&[u8]> {
        if let Some(planar) = &self.planar {
            return (frame_index == 0).then(|| self.planar_bytes.get_or_init(|| {
                let mut pixels = planar.image.to_bgra();
                if planar.mirrored {
                    let row_bytes = planar.image.dimensions().0 as usize * 4;
                    for row in pixels.chunks_exact_mut(row_bytes) {
                        let width = row.len() / 4;
                        for x in 0..width / 2 {
                            for c in 0..4 { row.swap(x * 4 + c, (width - 1 - x) * 4 + c); }
                        }
                    }
                }
                pixels
            }).as_slice());
        }
        self.data
            .get(frame_index)
            .map(|frame| frame.buffer().as_raw().as_slice())
    }

    /// Get the size of this image, in pixels.
    pub fn size(&self, frame_index: usize) -> Size<DevicePixels> {
        if let Some(planar) = &self.planar {
            let (width, height) = planar.image.dimensions();
            return size(width.into(), height.into());
        }
        let (width, height) = self.data[frame_index].buffer().dimensions();
        size(width.into(), height.into())
    }

    /// Get the size of this image, in pixels for display, adjusted for the scale factor.
    pub(crate) fn render_size(&self, frame_index: usize) -> Size<Pixels> {
        self.size(frame_index)
            .map(|v| (v.0 as f32 / self.scale_factor).into())
    }

    /// Get the delay of this frame from the previous
    pub fn delay(&self, frame_index: usize) -> Delay {
        if self.planar.is_some() { return Delay::from_numer_denom_ms(0, 1); }
        self.data[frame_index].delay()
    }

    /// Get the number of frames for this image.
    pub fn frame_count(&self) -> usize {
        if self.planar.is_some() { return 1; }
        self.data.len()
    }
}

impl fmt::Debug for RenderImage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ImageData")
            .field("id", &self.id)
            .field("size", &self.size(0))
            .finish()
    }
}
