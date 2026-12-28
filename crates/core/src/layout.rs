//! Where the wheel window goes and how much of it is clickable.

/// Wheel side in logical px.
pub const WHEEL: f64 = 520.0;
/// Inner ring radius.
pub const R: f64 = 172.19;
/// Outer ring radius.
pub const OUTER: f64 = 257.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub x: i32,
    pub y: i32,
    pub size: u32,
}

/// Square window centred on the cursor, kept inside the work area. Physical px.
pub fn wheel_bounds(cursor: (i32, i32), work: Rect, scale: f64) -> Bounds {
    let size = ((WHEEL * scale).round() as u32).min(work.w).min(work.h);
    let side = size as i32;
    let x = (cursor.0 - side / 2).clamp(work.x, work.x + work.w as i32 - side);
    let y = (cursor.1 - side / 2).clamp(work.y, work.y + work.h as i32 - side);
    Bounds { x, y, size }
}

/// Radius of the circular window region for a window of `size` px.
pub fn region_radius(size: u32, ring_open: bool) -> i32 {
    let r = if ring_open { OUTER + 2.0 } else { R + 4.0 };
    (r * f64::from(size) / WHEEL).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1040,
    };

    fn bounds(x: i32, y: i32, size: u32) -> Bounds {
        Bounds { x, y, size }
    }

    #[test]
    fn centres_and_clamps() {
        assert_eq!(wheel_bounds((960, 500), WORK, 1.0), bounds(700, 240, 520));
        assert_eq!(wheel_bounds((0, 0), WORK, 1.0), bounds(0, 0, 520));
        assert_eq!(
            wheel_bounds((1919, 1039), WORK, 1.0),
            bounds(1400, 520, 520)
        );
    }

    #[test]
    fn scales_and_shrinks() {
        assert_eq!(wheel_bounds((960, 500), WORK, 1.5).size, 780);
        let small = Rect {
            x: 0,
            y: 0,
            w: 800,
            h: 600,
        };
        assert_eq!(wheel_bounds((400, 300), small, 1.5).size, 600);
    }

    #[test]
    fn works_left_of_the_primary_monitor() {
        let left = Rect {
            x: -1920,
            y: 0,
            w: 1920,
            h: 1080,
        };
        assert_eq!(wheel_bounds((-1900, 10), left, 1.0), bounds(-1920, 0, 520));
    }

    #[test]
    fn region_follows_the_ring() {
        assert_eq!(region_radius(520, false), 176);
        assert_eq!(region_radius(520, true), 259);
    }
}
