use windows::Win32::Foundation::{POINT, RECT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysicalRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PhysicalRect {
    pub(super) fn from_origin_size(x: i32, y: i32, width: i32, height: i32) -> Option<Self> {
        let rect = Self {
            left: x,
            top: y,
            right: x.checked_add(width)?,
            bottom: y.checked_add(height)?,
        };
        rect.dimensions().map(|_| rect)
    }

    pub(super) fn dimensions(self) -> Option<(u32, u32)> {
        let width = self.right.checked_sub(self.left)?;
        let height = self.bottom.checked_sub(self.top)?;
        (width > 0 && height > 0).then_some((width as u32, height as u32))
    }

    pub(super) fn contains(self, rect: Self) -> bool {
        self.left <= rect.left
            && self.top <= rect.top
            && self.right >= rect.right
            && self.bottom >= rect.bottom
    }

    pub(super) fn contains_point(self, point: POINT) -> bool {
        (self.left..self.right).contains(&point.x) && (self.top..self.bottom).contains(&point.y)
    }

    pub(super) fn overlaps(self, rect: Self) -> bool {
        self.left < rect.right
            && rect.left < self.right
            && self.top < rect.bottom
            && rect.top < self.bottom
    }

    pub(super) fn point(self, [x, y]: [u32; 2]) -> Option<POINT> {
        let (width, height) = self.dimensions()?;
        (x < width && y < height).then(|| POINT {
            x: self.left + x as i32,
            y: self.top + y as i32,
        })
    }

    pub(super) fn absolute_mouse(self, point: POINT) -> Option<[i32; 2]> {
        if !self.contains_point(point) {
            return None;
        }
        let (width, height) = self.dimensions()?;
        Some([
            absolute_axis(point.x - self.left, width)?,
            absolute_axis(point.y - self.top, height)?,
        ])
    }
}

fn absolute_axis(pixel: i32, size: u32) -> Option<i32> {
    if size > 65_536 {
        // Some pixels no longer have a unique representable absolute position.
        return None;
    }
    // Win32 maps floor(absolute * size / 65536) to a physical pixel.
    // The first integer in that pixel's interval maps back to it exactly.
    Some((pixel as u64 * 65_536).div_ceil(u64::from(size)) as i32)
}

impl From<RECT> for PhysicalRect {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

impl From<PhysicalRect> for RECT {
    fn from(rect: PhysicalRect) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_physical_client_coordinates_at_three_dpi_scales() {
        let desktop = PhysicalRect::from_origin_size(-1920, -300, 4480, 1740).unwrap();
        // 240×120 logical client: physical capture and detection are already
        // scaled by Windows, so converting the detection must not scale it again.
        for (dpi, dimensions, center) in [
            (96, [240, 120], [120, 60]),
            (120, [300, 150], [150, 75]),
            (144, [360, 180], [180, 90]),
        ] {
            let client =
                PhysicalRect::from_origin_size(-1500, -120, dimensions[0], dimensions[1]).unwrap();
            let point = client.point(center).unwrap();
            assert_eq!(
                (point.x, point.y),
                (-1500 + 120 * dpi / 96, -120 + 60 * dpi / 96)
            );
            let [x, y] = desktop.absolute_mouse(point).unwrap();
            assert_eq!(x * 4480 / 65_536 - 1920, point.x);
            assert_eq!(y * 1740 / 65_536 - 300, point.y);
            assert!(client.point([dimensions[0] as u32, 0]).is_none());
            assert!(client.point([0, dimensions[1] as u32]).is_none());
        }
    }

    #[test]
    fn normalizes_every_pixel_in_a_virtual_screen_axis() {
        for width in [1, 1920, 3840, 5120, 65_536] {
            for pixel in 0..width {
                let absolute = absolute_axis(pixel as i32, width).unwrap() as u64;
                assert_eq!(absolute * u64::from(width) / 65_536, u64::from(pixel));
            }
        }
        assert!(absolute_axis(200, 65_537).is_none());
        assert!(PhysicalRect::from_origin_size(i32::MAX, 0, 1, 2).is_none());
    }
}
