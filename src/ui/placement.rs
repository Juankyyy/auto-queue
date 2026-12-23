use winit::{dpi::PhysicalPosition, window::Window};

pub fn restore(window: &Window, position: [i32; 2]) {
    let visible = window.available_monitors().any(|monitor| {
        let origin = monitor.position();
        let size = monitor.size();
        let header = (40.0 * monitor.scale_factor()).ceil() as i64;
        contains_header(
            position,
            [origin.x, origin.y],
            [size.width, size.height],
            header,
        )
    });
    if visible {
        window.set_outer_position(PhysicalPosition::new(position[0], position[1]));
    }
}

// Keep a usable drag area on a connected monitor. Work entirely in physical
// pixels: converting desktop origins to points with one monitor's DPI is lossy.
fn contains_header(position: [i32; 2], origin: [i32; 2], size: [u32; 2], header: i64) -> bool {
    let x = i64::from(position[0]) - i64::from(origin[0]);
    let y = i64::from(position[1]) - i64::from(origin[1]);
    x >= 0 && y >= 0 && x + header <= i64::from(size[0]) && y + header <= i64::from(size[1])
}

#[cfg(test)]
mod tests {
    use super::contains_header;

    #[test]
    fn accepts_negative_origins_and_rejects_disconnected_positions() {
        let position = [-1840, 60];
        assert!(contains_header(position, [-1920, 0], [1920, 1080], 60));
        assert!(!contains_header(position, [0, 0], [1920, 1080], 40));
    }

    #[test]
    fn scales_the_visible_header_at_monitor_edges() {
        assert!(contains_header([-50, 0], [-1920, 0], [1920, 1080], 50));
        assert!(!contains_header([-50, 0], [-1920, 0], [1920, 1080], 60));
        assert!(!contains_header([0, -5], [0, 0], [1920, 1080], 40));
    }
}
