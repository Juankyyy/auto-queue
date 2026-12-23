use super::{Detection, DetectionMethod, Frame};

pub(super) fn detect(frame: Frame<'_>) -> Option<Detection> {
    let mut mask: Vec<_> = frame.rgb().map(is_cyan).collect();
    let mut pixels = Vec::new();
    // OpenCV's external contours are normally returned bottom-first.
    for start in (0..mask.len()).rev() {
        if !mask[start] {
            continue;
        }
        pixels.clear();
        pixels.push(start);
        mask[start] = false;
        flood(&mut mask, frame.width, &mut pixels);
        let (mut left, mut top) = (start % frame.width, start / frame.width);
        let (mut right, mut bottom) = (left, top);
        for &index in &pixels {
            let (x, y) = (index % frame.width, index / frame.width);
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        let width = right - left + 1;
        let height = bottom - top + 1;
        let area = width * height;
        if height < 12
            || width * 2 <= height * 3
            || width > height * 8
            || !(501..50_000).contains(&area)
            || pixels.len() < width
            || pixels.len() * 5 > area * 3
        {
            continue;
        }

        // Exclude the corners so an elbow cannot count its long stroke as an end.
        let band = (height / 5).max(1);
        let mut columns = vec![[false; 2]; width];
        let mut rows = vec![[false; 2]; height];
        for &index in &pixels {
            let (x, y) = (index % frame.width - left, index / frame.width - top);
            if (band..width - band).contains(&x) {
                columns[x][0] |= y < band;
                columns[x][1] |= y >= height - band;
            }
            if (band..height - band).contains(&y) {
                rows[y][0] |= x < band;
                rows[y][1] |= x >= width - band;
            }
        }
        let [upper, lower] = coverage(&columns);
        let [left_end, right_end] = coverage(&rows);
        if upper.max(lower) < width / 2 || left_end.min(right_end) < height / 5 {
            continue;
        }
        // Restrict the opposite rim search to the far side so it cannot
        // connect around the bright long rim. It may curve beyond the bright
        // component (as on the factory image), but must link both short ends.
        let (rows, inward) = if upper >= lower {
            (
                bottom + 1 - band..(bottom + height + 1).min(frame.height),
                -(band as isize),
            )
        } else {
            (top.saturating_sub(height)..top + band, band as isize)
        };
        if closes_rim(frame, &pixels, left..=right, rows, inward) {
            return Some(Detection {
                center: [(left + width / 2) as u32, (top + height / 2) as u32],
                score: None,
                method: DetectionMethod::Cyan,
            });
        }
    }
    None
}

/// Extend a component from the already marked seed pixels.
fn flood(mask: &mut [bool], width: usize, pixels: &mut Vec<usize>) {
    let height = mask.len() / width;
    let mut cursor = 0;
    while cursor < pixels.len() {
        let index = pixels[cursor];
        cursor += 1;
        let (x, y) = (index % width, index / width);
        for row in y.saturating_sub(1)..=(y + 1).min(height - 1) {
            for column in x.saturating_sub(1)..=(x + 1).min(width - 1) {
                let neighbor = row * width + column;
                if mask[neighbor] {
                    mask[neighbor] = false;
                    pixels.push(neighbor);
                }
            }
        }
    }
}

fn closes_rim(
    frame: Frame<'_>,
    strong: &[usize],
    columns: std::ops::RangeInclusive<usize>,
    rows: std::ops::Range<usize>,
    inward: isize,
) -> bool {
    let left = *columns.start();
    let width = columns.end() - left + 1;
    let band = inward.unsigned_abs();
    let mut possible: Vec<_> = rows
        .clone()
        .flat_map(|y| {
            columns
                .clone()
                .map(move |x| is_blue_rim(frame.rgb_at(x, y)))
        })
        .collect();
    let mut connected = Vec::new();
    let mut right_end = Vec::new();
    for &index in strong {
        let x = index % frame.width - left;
        let y = index / frame.width;
        if rows.contains(&y) {
            let cell = (y - rows.start) * width + x;
            if x < band {
                possible[cell] = false;
                connected.push(cell);
            } else if x >= width - band {
                right_end.push(cell);
            }
        }
    }
    if connected.is_empty() || right_end.is_empty() {
        return false;
    }
    flood(&mut possible, width, &mut connected);
    if !right_end.into_iter().any(|cell| !possible[cell]) {
        return false;
    }
    // The connected strip must also differ from what is just inside across
    // the middle, so a plain bluish background does not count as the rim.
    let mut contrasted = vec![false; width];
    for cell in connected {
        let column = cell % width;
        if (band..width - band).contains(&column) {
            let x = left + column;
            let y = rows.start + cell / width;
            let inside_y = y.checked_add_signed(inward).expect("rim is inside frame");
            let interior = brightness(frame.rgb_at(x, inside_y));
            if brightness(frame.rgb_at(x, y)).abs_diff(interior) >= 15 {
                contrasted[column] = true;
            }
        }
    }
    contrasted.into_iter().filter(|&has_edge| has_edge).count() >= width / 2
}

fn brightness([r, g, b]: [u8; 3]) -> u8 {
    r.max(g).max(b)
}

fn is_blue_rim([r, g, b]: [u8; 3]) -> bool {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    let value = g.max(b);
    let chroma = value - r;
    value >= 55 && chroma * 255 >= value * 100 && (g - b) * 3 <= chroma && (b - g) * 4 <= chroma * 3
}

fn coverage(edges: &[[bool; 2]]) -> [usize; 2] {
    edges.iter().fold([0, 0], |[first, second], &[a, b]| {
        [first + usize::from(a), second + usize::from(b)]
    })
}

fn is_cyan([r, g, b]: [u8; 3]) -> bool {
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));
    let value = g.max(b);
    let chroma = value - r;
    value >= 150 && chroma * 255 >= value * 150 && (g - b) * 6 <= chroma && (b - g) * 3 <= chroma
}
