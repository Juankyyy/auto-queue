//! Frame-relative button detection and calibration without desktop dependencies.

mod correlation;
mod cyan;

use std::{fmt, io::Cursor};

use image::{DynamicImage, ImageDecoder, ImageResult, Limits, codecs::png::PngDecoder};

use correlation::{Kernel, Workspace};

const SCALES: [f64; 3] = [0.85, 1.0, 1.18];
const MAX_AXIS: u32 = 8192;
const MAX_PIXELS: u64 = 3840 * 2160;
// The correlation workspace stores integral pixel sums as u32.
const _: () = assert!(MAX_PIXELS * 255 <= u32::MAX as u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Rgb8,
    /// Little-endian 32-bit Windows DIB, with an unused fourth byte.
    Bgrx8,
}

impl PixelFormat {
    fn bytes_per_pixel(self) -> usize {
        match self {
            Self::Rgb8 => 3,
            Self::Bgrx8 => 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutError;

impl fmt::Display for LayoutError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("unsupported frame dimensions or pixel buffer length")
    }
}

impl std::error::Error for LayoutError {}

/// A tightly packed, top-down client image.
#[derive(Clone, Copy, Debug)]
pub struct Frame<'a> {
    width: usize,
    height: usize,
    format: PixelFormat,
    pixels: &'a [u8],
}

impl<'a> Frame<'a> {
    pub fn new(
        width: u32,
        height: u32,
        format: PixelFormat,
        pixels: &'a [u8],
    ) -> Result<Self, LayoutError> {
        let count = supported_pixels(width, height).ok_or(LayoutError)?;
        if count * format.bytes_per_pixel() != pixels.len() {
            return Err(LayoutError);
        }
        Ok(Self {
            width: width as usize,
            height: height as usize,
            format,
            pixels,
        })
    }

    pub fn dimensions(self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    pub fn format(self) -> PixelFormat {
        self.format
    }

    pub fn pixels(self) -> &'a [u8] {
        self.pixels
    }

    fn rgb(self) -> impl Iterator<Item = [u8; 3]> + 'a {
        self.pixels
            .chunks_exact(self.format.bytes_per_pixel())
            .map(move |pixel| self.channels(pixel))
    }

    fn rgb_at(self, x: usize, y: usize) -> [u8; 3] {
        let offset = (y * self.width + x) * self.format.bytes_per_pixel();
        self.channels(&self.pixels[offset..])
    }

    fn channels(self, pixel: &[u8]) -> [u8; 3] {
        match self.format {
            PixelFormat::Rgb8 => [pixel[0], pixel[1], pixel[2]],
            PixelFormat::Bgrx8 => [pixel[2], pixel[1], pixel[0]],
        }
    }
}

pub(crate) fn supported_pixels(width: u32, height: u32) -> Option<usize> {
    let count = u64::from(width) * u64::from(height);
    (width <= MAX_AXIS && height <= MAX_AXIS && (1..=MAX_PIXELS).contains(&count))
        .then_some(count as usize)
}

#[derive(Clone, Debug)]
pub struct RgbImage(image::RgbImage);

impl RgbImage {
    pub fn from_png(png: &[u8]) -> ImageResult<Self> {
        let mut decoder = PngDecoder::new(Cursor::new(png))?;
        let (width, height) = decoder.dimensions();
        if supported_pixels(width, height).is_none() {
            return Err(image::ImageError::Limits(
                image::error::LimitError::from_kind(image::error::LimitErrorKind::DimensionError),
            ));
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_AXIS);
        limits.max_image_height = Some(MAX_AXIS);
        limits.max_alloc = Some(MAX_PIXELS * 16);
        decoder.set_limits(limits)?;
        Ok(Self(DynamicImage::from_decoder(decoder)?.into_rgb8()))
    }

    pub fn frame(&self) -> Frame<'_> {
        Frame {
            width: self.0.width() as usize,
            height: self.0.height() as usize,
            format: PixelFormat::Rgb8,
            pixels: self.0.as_raw(),
        }
    }

    pub(crate) fn to_png(&self) -> ImageResult<Vec<u8>> {
        let mut png = Cursor::new(Vec::new());
        self.0.write_to(&mut png, image::ImageFormat::Png)?;
        Ok(png.into_inner())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetectionMethod {
    Template,
    Cyan,
}

#[derive(Clone, Copy, Debug)]
pub struct Detection {
    pub center: [u32; 2],
    /// Normalized zero-mean correlation. Cyan detection has no correlation score.
    pub score: Option<f32>,
    pub method: DetectionMethod,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Crop {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// The legacy 240 × 80 crop, clipped to the actual frame. Bounds are exclusive.
pub fn calibration_bounds(frame: Frame<'_>, center: [u32; 2]) -> Option<Crop> {
    let (width, height) = frame.dimensions();
    let [x, y] = center;
    (x < width && y < height).then(|| Crop {
        left: x.saturating_sub(120),
        top: y.saturating_sub(40),
        right: (x + 120).min(width),
        bottom: (y + 40).min(height),
    })
}

pub fn calibration_crop(frame: Frame<'_>, center: [u32; 2]) -> Option<RgbImage> {
    let bounds = calibration_bounds(frame, center)?;
    let stride = frame.width * frame.format.bytes_per_pixel();
    let start = bounds.left as usize * frame.format.bytes_per_pixel();
    let end = bounds.right as usize * frame.format.bytes_per_pixel();
    let width = bounds.right - bounds.left;
    let height = bounds.bottom - bounds.top;
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
    for row in frame
        .pixels
        .chunks_exact(stride)
        .skip(bounds.top as usize)
        .take(height as usize)
    {
        let row = Frame::new(width, 1, frame.format, &row[start..end]).ok()?;
        pixels.extend(row.rgb().flatten());
    }
    image::RgbImage::from_raw(width, height, pixels).map(RgbImage)
}

pub struct Template {
    kernels: Vec<Kernel>,
}

impl Template {
    /// Decode a PNG once. A flat image or an image whose resized variants are flat is unusable.
    pub fn from_png(png: &[u8]) -> ImageResult<Option<Self>> {
        let image = RgbImage::from_png(png)?;
        let frame = image.frame();
        let gray: Vec<_> = frame.rgb().map(luma).collect();
        let kernels: Vec<_> = SCALES
            .into_iter()
            .filter_map(|scale| {
                let width = ((frame.width as f64 * scale) as usize).max(8);
                let height = ((frame.height as f64 * scale) as usize).max(8);
                supported_pixels(width as u32, height as u32)?;
                let resized = area_resize(&gray, frame.width, frame.height, width, height);
                Kernel::new(width, height, &resized)
            })
            .collect();
        Ok((!kernels.is_empty()).then_some(Self { kernels }))
    }

    /// Match another validated appearance at the same configured threshold.
    pub fn add_alternative(&mut self, other: Self) {
        self.kernels.extend(other.kernels);
    }
}

#[derive(Default)]
pub struct Detector {
    template: Option<Template>,
    workspace: Option<Workspace>,
}

impl Detector {
    pub fn new(template: Option<Template>) -> Self {
        Self {
            template,
            workspace: None,
        }
    }

    pub fn set_template(&mut self, template: Option<Template>) {
        self.template = template;
        self.workspace = None;
    }

    /// Release frame-sized caches while retaining the recognition template.
    pub fn release_workspace(&mut self) {
        self.workspace = None;
    }

    pub fn detect(&mut self, frame: Frame<'_>, threshold: f32) -> Option<Detection> {
        if !(0.0..=1.0).contains(&threshold) {
            return None;
        }
        if self.has_fitting_template(frame) {
            return self
                .best_template_match(frame)
                .filter(|detection| detection.score.is_some_and(|score| score >= threshold));
        }
        cyan::detect(frame)
    }

    /// Best template location regardless of the detection threshold, for diagnostics.
    pub fn best_template_match(&mut self, frame: Frame<'_>) -> Option<Detection> {
        if !self.has_fitting_template(frame) {
            return None;
        }
        let template = self.template.as_ref()?;
        if self
            .workspace
            .as_ref()
            .is_none_or(|workspace| !workspace.fits(frame))
        {
            self.workspace = Some(Workspace::new(frame, &template.kernels));
        }
        self.workspace
            .as_mut()?
            .best_match(frame, &template.kernels)
    }

    fn has_fitting_template(&self, frame: Frame<'_>) -> bool {
        self.template
            .as_ref()
            .is_some_and(|template| template.kernels.iter().any(|kernel| kernel.fits(frame)))
    }
}

/// Detect the button border for calibration, irrespective of the active template.
pub fn detect_cyan(frame: Frame<'_>) -> Option<Detection> {
    cyan::detect(frame)
}

fn luma([r, g, b]: [u8; 3]) -> u8 {
    let value = u32::from(r) * 9798 + u32::from(g) * 19235 + u32::from(b) * 3735;
    ((value + (1 << 14)) >> 15) as u8
}

fn area_resize(input: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    // Integrate source pixel coverage over each destination pixel in source coordinates.
    let sx = sw as f64 / dw as f64;
    let sy = sh as f64 / dh as f64;
    let mut result = Vec::with_capacity(dw * dh);
    for y in 0..dh {
        let top = y as f64 * sy;
        let bottom = (y + 1) as f64 * sy;
        for x in 0..dw {
            let left = x as f64 * sx;
            let right = (x + 1) as f64 * sx;
            let mut weighted = 0.0;
            for row in top as usize..(bottom.ceil() as usize).min(sh) {
                let dy = (row + 1).min(sh) as f64;
                let vertical = bottom.min(dy) - top.max(row as f64);
                for column in left as usize..(right.ceil() as usize).min(sw) {
                    let dx = (column + 1).min(sw) as f64;
                    let horizontal = right.min(dx) - left.max(column as f64);
                    weighted += f64::from(input[row * sw + column]) * vertical * horizontal;
                }
            }
            result.push((weighted / (sx * sy)).round() as u8);
        }
    }
    result
}
