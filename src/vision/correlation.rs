use std::sync::Arc;

use realfft::{ComplexToReal, RealFftPlanner, RealToComplex, num_complex::Complex32};
use rustfft::{Fft, FftPlanner};

use super::{Detection, DetectionMethod, Frame, luma};

pub(super) struct Kernel {
    width: usize,
    height: usize,
    gray: Vec<u8>,
    centered: Vec<f32>,
    mean: f64,
    variance: f64,
}

impl Kernel {
    pub(super) fn new(width: usize, height: usize, gray: &[u8]) -> Option<Self> {
        let mean = gray.iter().map(|&value| f64::from(value)).sum::<f64>() / gray.len() as f64;
        let deviations = gray.iter().map(|&value| f64::from(value) - mean);
        let variance = deviations.clone().map(|value| value * value).sum::<f64>();
        (variance > 0.0).then(|| Self {
            width,
            height,
            gray: gray.to_vec(),
            centered: deviations.map(|value| value as f32).collect(),
            mean,
            variance,
        })
    }

    pub(super) fn fits(&self, frame: Frame<'_>) -> bool {
        self.width <= frame.width && self.height <= frame.height
    }

    fn exact_score(&self, frame: &[u8], stride: usize, x: usize, y: usize, variance: f64) -> f32 {
        let mut dot = 0_u64;
        let mut sum = 0_u64;
        for (row, template_row) in self.gray.chunks_exact(self.width).enumerate() {
            let start = (y + row) * stride + x;
            for (&observed, &expected) in frame[start..start + self.width].iter().zip(template_row)
            {
                dot += u64::from(observed) * u64::from(expected);
                sum += u64::from(observed);
            }
        }
        let covariance = dot as f64 - sum as f64 * self.mean;
        (covariance / (self.variance * variance).sqrt()).clamp(-1.0, 1.0) as f32
    }
}

pub(super) struct Workspace {
    width: usize,
    height: usize,
    fft: Fft2d,
    templates: Vec<Option<Vec<Complex32>>>,
    spectrum: Vec<Complex32>,
    product: Vec<Complex32>,
    correlation: Vec<f32>,
    gray: Vec<u8>,
    // MAX_PIXELS * 255 fits in u32.
    sums: Vec<u32>,
    squares: Squares,
}

enum Squares {
    Compact(Vec<u32>),
    Wide(Vec<u64>),
}

impl Workspace {
    pub(super) fn new(frame: Frame<'_>, kernels: &[Kernel]) -> Self {
        // Only complete placements are scored; none wrap around the cyclic FFT.
        let mut fft = Fft2d::new(smooth_size(frame.width), smooth_size(frame.height));
        let spectrum_len = fft.frequency_width * fft.height;
        let templates = kernels
            .iter()
            .map(|kernel| {
                kernel.fits(frame).then(|| {
                    let mut spectrum = vec![Complex32::default(); spectrum_len];
                    fft.forward(
                        &kernel.centered,
                        kernel.width,
                        |&value| value,
                        &mut spectrum,
                    );
                    for value in &mut spectrum {
                        *value = value.conj();
                    }
                    spectrum
                })
            })
            .collect();
        let integral_len = (frame.width + 1) * (frame.height + 1);
        // Prefixes may wrap, but each queried rectangle must fit in u32.
        let compact = kernels
            .iter()
            .filter(|kernel| kernel.fits(frame))
            .all(|kernel| {
                (kernel.width as u64) * (kernel.height as u64) * 255 * 255 <= u64::from(u32::MAX)
            });
        let squares = if compact {
            Squares::Compact(vec![0; integral_len])
        } else {
            Squares::Wide(vec![0; integral_len])
        };
        Self {
            width: frame.width,
            height: frame.height,
            spectrum: vec![Complex32::default(); spectrum_len],
            product: vec![Complex32::default(); spectrum_len],
            correlation: vec![0.0; fft.width * fft.height],
            gray: Vec::with_capacity(frame.width * frame.height),
            sums: vec![0; integral_len],
            squares,
            fft,
            templates,
        }
    }

    pub(super) fn fits(&self, frame: Frame<'_>) -> bool {
        (self.width, self.height) == (frame.width, frame.height)
    }

    pub(super) fn best_match(&mut self, frame: Frame<'_>, kernels: &[Kernel]) -> Option<Detection> {
        self.gray.clear();
        self.gray.extend(frame.rgb().map(luma));
        self.update_integral();
        let sum = u64::from(*self.sums.last()?);
        let count = self.gray.len() as u64;
        if self.gray.iter().all(|&pixel| pixel == self.gray[0]) {
            return None;
        }
        let mean = sum as f32 / count as f32;
        self.fft.forward(
            &self.gray,
            self.width,
            |&value| f32::from(value) - mean,
            &mut self.spectrum,
        );

        let mut best: Option<Detection> = None;
        for (index, kernel) in kernels.iter().enumerate() {
            let Some(template) = &self.templates[index] else {
                continue;
            };
            for ((product, frame), template) in
                self.product.iter_mut().zip(&self.spectrum).zip(template)
            {
                *product = frame * template;
            }
            self.fft.inverse(&mut self.product, &mut self.correlation);
            if let Some((x, y, variance)) = self.best_location(kernel) {
                let score = kernel.exact_score(&self.gray, self.width, x, y, variance);
                if best.is_none_or(|best| best.score.is_some_and(|current| score > current)) {
                    best = Some(Detection {
                        center: [
                            (x + kernel.width / 2) as u32,
                            (y + kernel.height / 2) as u32,
                        ],
                        score: Some(score),
                        method: DetectionMethod::Template,
                    });
                }
            }
        }
        best
    }

    fn update_integral(&mut self) {
        let stride = self.width + 1;
        macro_rules! fill {
            ($cells:expr, $square_type:ty) => {
                for (y, pixels) in self.gray.chunks_exact(self.width).enumerate() {
                    let (prior_sums, rest_sums) = self.sums.split_at_mut((y + 1) * stride);
                    let (prior_squares, rest_squares) = $cells.split_at_mut((y + 1) * stride);
                    let previous_sums = &prior_sums[y * stride + 1..];
                    let previous_squares = &prior_squares[y * stride + 1..];
                    let current_sums = &mut rest_sums[1..stride];
                    let current_squares = &mut rest_squares[1..stride];
                    let (mut sum, mut squares) = (0_u32, 0 as $square_type);
                    for ((((&pixel, &above_sum), &above_squares), cell_sum), cell_squares) in pixels
                        .iter()
                        .zip(previous_sums)
                        .zip(previous_squares)
                        .zip(current_sums)
                        .zip(current_squares)
                    {
                        let pixel = u32::from(pixel);
                        sum += pixel;
                        squares = squares.wrapping_add((pixel * pixel) as $square_type);
                        *cell_sum = above_sum + sum;
                        *cell_squares = above_squares.wrapping_add(squares);
                    }
                }
            };
        }
        match &mut self.squares {
            Squares::Compact(cells) => fill!(cells, u32),
            Squares::Wide(cells) => fill!(cells, u64),
        }
    }

    fn rectangle_squares(&self, top: usize, bottom: usize, left: usize, right: usize) -> u64 {
        match &self.squares {
            Squares::Compact(cells) => u64::from(
                cells[bottom + right]
                    .wrapping_add(cells[top + left])
                    .wrapping_sub(cells[bottom + left])
                    .wrapping_sub(cells[top + right]),
            ),
            Squares::Wide(cells) => {
                cells[bottom + right] + cells[top + left]
                    - cells[bottom + left]
                    - cells[top + right]
            }
        }
    }

    fn best_location(&self, kernel: &Kernel) -> Option<(usize, usize, f64)> {
        let stride = self.width + 1;
        let regions = self.width - kernel.width + 1;
        let count = (kernel.width * kernel.height) as u64;
        let mut best_score = f64::NEG_INFINITY;
        let mut location = None;
        for y in 0..=self.height - kernel.height {
            let top_sums = &self.sums[y * stride..(y + 1) * stride];
            let bottom_sums = &self.sums[(y + kernel.height) * stride..][..stride];
            let scores = &self.correlation[y * self.fft.width..][..regions];
            for (x, &covariance) in scores.iter().enumerate() {
                let right = x + kernel.width;
                let sum = u64::from(bottom_sums[right]) + u64::from(top_sums[x])
                    - u64::from(bottom_sums[x])
                    - u64::from(top_sums[right]);
                let squares =
                    self.rectangle_squares(y * stride, (y + kernel.height) * stride, x, right);
                // The integer form avoids cancellation in nearly flat windows.
                let variance = squares * count - sum * sum;
                if variance > 0 {
                    let score = f64::from(covariance) / (variance as f64).sqrt();
                    if score.is_finite() && score > best_score {
                        best_score = score;
                        location = Some((x, y, variance as f64 / count as f64));
                    }
                }
            }
        }
        location
    }
}

fn smooth_size(mut length: usize) -> usize {
    loop {
        let mut remaining = length;
        for factor in [2, 3, 5] {
            while remaining.is_multiple_of(factor) {
                remaining /= factor;
            }
        }
        if remaining == 1 {
            return length;
        }
        length += 1;
    }
}

struct Fft2d {
    width: usize,
    height: usize,
    frequency_width: usize,
    row_forward: Arc<dyn RealToComplex<f32>>,
    row_inverse: Arc<dyn ComplexToReal<f32>>,
    column_forward: Arc<dyn Fft<f32>>,
    column_inverse: Arc<dyn Fft<f32>>,
    row: Vec<f32>,
    horizontal: Vec<Complex32>,
    scratch: Vec<Complex32>,
}

impl Fft2d {
    fn new(width: usize, height: usize) -> Self {
        let mut real = RealFftPlanner::new();
        let mut complex = FftPlanner::new();
        let row_forward = real.plan_fft_forward(width);
        let row_inverse = real.plan_fft_inverse(width);
        let column_forward = complex.plan_fft_forward(height);
        let column_inverse = complex.plan_fft_inverse(height);
        let scratch_len = [
            row_forward.get_scratch_len(),
            row_inverse.get_scratch_len(),
            column_forward.get_inplace_scratch_len(),
            column_inverse.get_inplace_scratch_len(),
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        let frequency_width = width / 2 + 1;
        Self {
            width,
            height,
            frequency_width,
            row_forward,
            row_inverse,
            column_forward,
            column_inverse,
            row: vec![0.0; width],
            horizontal: vec![Complex32::default(); frequency_width * height],
            scratch: vec![Complex32::default(); scratch_len],
        }
    }

    fn forward<T>(
        &mut self,
        source: &[T],
        source_width: usize,
        convert: impl Fn(&T) -> f32,
        output: &mut [Complex32],
    ) {
        let source_height = source.len() / source_width;
        let mut freqs = self.horizontal.chunks_exact_mut(self.frequency_width);
        for (pixels, row) in source.chunks_exact(source_width).zip(&mut freqs) {
            for (value, pixel) in self.row.iter_mut().zip(pixels) {
                *value = convert(pixel);
            }
            self.row[source_width..].fill(0.0);
            self.row_forward
                .process_with_scratch(&mut self.row, row, &mut self.scratch)
                .expect("FFT workspace has the planned lengths");
        }
        self.horizontal[source_height * self.frequency_width..].fill(Complex32::default());
        transpose(&self.horizontal, output, self.frequency_width, self.height);
        self.column_forward
            .process_with_scratch(output, &mut self.scratch);
    }

    fn inverse(&mut self, spectrum: &mut [Complex32], output: &mut [f32]) {
        self.column_inverse
            .process_with_scratch(spectrum, &mut self.scratch);
        transpose(
            spectrum,
            &mut self.horizontal,
            self.height,
            self.frequency_width,
        );
        for (frequencies, pixels) in self
            .horizontal
            .chunks_exact_mut(self.frequency_width)
            .zip(output.chunks_exact_mut(self.width))
        {
            // These two terms are real; the column FFT can leave roundoff in im.
            frequencies[0].im = 0.0;
            if self.width.is_multiple_of(2) {
                frequencies[self.frequency_width - 1].im = 0.0;
            }
            self.row_inverse
                .process_with_scratch(frequencies, pixels, &mut self.scratch)
                .expect("valid real spectrum and planned workspace lengths");
        }
    }
}

fn transpose(input: &[Complex32], output: &mut [Complex32], width: usize, height: usize) {
    const TILE: usize = 32;
    for top in (0..height).step_by(TILE) {
        for left in (0..width).step_by(TILE) {
            for x in left..(left + TILE).min(width) {
                for y in top..(top + TILE).min(height) {
                    output[x * height + y] = input[y * width + x];
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::PixelFormat;

    #[test]
    fn squared_integrals_handle_wrapping_and_large_kernels() {
        let (width, height) = (512_usize, 512_usize);
        let mut pixels = vec![255_u8; width * height * 3];
        for pixel in pixels.as_chunks_mut::<3>().0.iter_mut().step_by(97) {
            pixel.fill(201);
        }
        let frame = Frame::new(width as u32, height as u32, PixelFormat::Rgb8, &pixels).unwrap();
        for (kernel_width, kernel_height, compact) in [(20, 20, true), (260, 260, false)] {
            let mut template = vec![0; kernel_width * kernel_height];
            template[0] = 255;
            let kernel = Kernel::new(kernel_width, kernel_height, &template).unwrap();
            let mut workspace = Workspace::new(frame, &[kernel]);
            assert_eq!(matches!(workspace.squares, Squares::Compact(_)), compact);
            workspace.gray.extend(frame.rgb().map(luma));
            workspace.update_integral();
            let (left, top) = (width - kernel_width, height - kernel_height);
            let expected: u64 = workspace
                .gray
                .chunks_exact(width)
                .skip(top)
                .take(kernel_height)
                .flat_map(|row| &row[left..left + kernel_width])
                .map(|&pixel| u64::from(pixel) * u64::from(pixel))
                .sum();
            assert_eq!(
                workspace.rectangle_squares(top * (width + 1), height * (width + 1), left, width),
                expected
            );
        }
    }
}
