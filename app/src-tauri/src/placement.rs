//! Where the tray popover goes. Pure integer geometry in physical pixels so it can be tested
//! without a window system: the shell only feeds it the tray icon rectangle and the work area.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
}

/// Keeps `value` inside `[min, max]`; when the range is empty (popover larger than the area) the
/// start wins, so the top-left corner of the popover stays reachable.
fn clamp(value: i32, min: i32, max: i32) -> i32 {
    value.min(max).max(min)
}

/// Top-left corner of a `size` popover opened from the tray `icon`.
///
/// `work` is the monitor work area (screen minus taskbar), so its edges tell where the taskbar is:
/// an icon below, above, left of or right of it means a bottom, top, left or right taskbar. The
/// popover opens away from the taskbar, next to the icon, and never leaves the work area.
///
/// An icon inside the work area (Windows 11 overflow flyout, auto-hidden taskbar) still belongs to
/// the taskbar of its nearest screen edge, so the popover is docked to that edge, centered on the icon.
pub fn popover_position(icon: Rect, work: Rect, size: (i32, i32), margin: i32) -> (i32, i32) {
    let (w, h) = size;
    let (cx, cy) = icon.center();
    let (min_x, max_x) = (work.x + margin, work.right() - w - margin);
    let (min_y, max_y) = (work.y + margin, work.bottom() - h - margin);
    let centered_x = clamp(cx - w / 2, min_x, max_x);
    let centered_y = clamp(cy - h / 2, min_y, max_y);
    let inside = cx >= work.x && cx < work.right() && cy >= work.y && cy < work.bottom();
    let (x, y) = if inside {
        let (left, right) = (cx - work.x, work.right() - cx);
        let (top, bottom) = (cy - work.y, work.bottom() - cy);
        let nearest = left.min(right).min(top).min(bottom);
        if nearest == bottom {
            (centered_x, max_y)
        } else if nearest == top {
            (centered_x, min_y)
        } else if nearest == right {
            (max_x, centered_y)
        } else {
            (min_x, centered_y)
        }
    } else if cy >= work.bottom() {
        (centered_x, max_y)
    } else if cy < work.y {
        (centered_x, min_y)
    } else if cx >= work.right() {
        (max_x, centered_y)
    } else {
        (min_x, centered_y)
    };
    (clamp(x, min_x, max_x), clamp(y, min_y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1032,
    }; // 1080 px tall, 48 px taskbar at the bottom

    fn icon(x: i32, y: i32) -> Rect {
        Rect { x, y, w: 24, h: 40 }
    }

    #[test]
    fn bottom_taskbar_opens_above_the_icon() {
        let (x, y) = popover_position(icon(1700, 1036), WORK, (360, 300), 8);
        assert_eq!((x, y), (1700 + 12 - 180, 1032 - 300 - 8));
    }
    #[test]
    fn the_popover_never_leaves_the_work_area() {
        // Icon at the far right: shifted left, margin kept.
        let (x, _) = popover_position(icon(1896, 1036), WORK, (360, 300), 8);
        assert_eq!(x, 1920 - 360 - 8);
        // Icon at the far left.
        let (x, _) = popover_position(icon(0, 1036), WORK, (360, 300), 8);
        assert_eq!(x, 8);
        // Taller than the work area: the top-left corner stays visible.
        let (_, y) = popover_position(icon(900, 1036), WORK, (360, 2000), 8);
        assert_eq!(y, 8);
    }
    #[test]
    fn top_taskbar_opens_below() {
        let work = Rect {
            x: 0,
            y: 48,
            w: 1920,
            h: 1032,
        };
        let (_, y) = popover_position(icon(1700, 4), work, (360, 300), 8);
        assert_eq!(y, 48 + 8);
    }
    #[test]
    fn vertical_taskbars_open_beside_the_icon() {
        let right = Rect {
            x: 0,
            y: 0,
            w: 1872,
            h: 1080,
        };
        let (x, y) = popover_position(
            Rect {
                x: 1880,
                y: 1000,
                w: 40,
                h: 24,
            },
            right,
            (360, 300),
            8,
        );
        assert_eq!((x, y), (1872 - 360 - 8, 1080 - 300 - 8));
        let left = Rect {
            x: 48,
            y: 0,
            w: 1872,
            h: 1080,
        };
        let (x, y) = popover_position(
            Rect {
                x: 4,
                y: 500,
                w: 40,
                h: 24,
            },
            left,
            (360, 300),
            8,
        );
        assert_eq!((x, y), (48 + 8, 500 + 12 - 150));
    }
    #[test]
    fn secondary_monitors_with_negative_origin_and_other_scale() {
        // A 2560x1440 monitor left of the primary, 150 % scale: sizes arrive already in physical pixels.
        let work = Rect {
            x: -2560,
            y: 0,
            w: 2560,
            h: 1392,
        };
        let (x, y) = popover_position(
            Rect {
                x: -200,
                y: 1396,
                w: 36,
                h: 44,
            },
            work,
            (540, 450),
            12,
        );
        // Centered on the icon it would overflow the monitor's right edge (x = 0): it is pulled back inside.
        assert_eq!((x, y), (0 - 540 - 12, 1392 - 450 - 12));
        assert!(x >= work.x && x + 540 <= work.right());
    }
    #[test]
    fn an_icon_inside_the_work_area_docks_to_the_nearest_screen_edge() {
        // Overflow flyout or auto-hidden taskbar: the icon sits inside the work area, near the bottom.
        let (x, y) = popover_position(icon(1688, 960), WORK, (360, 300), 8);
        assert_eq!((x, y), (1688 + 12 - 180, 1032 - 300 - 8));
        // Near the top: docked to the top edge.
        let (_, y) = popover_position(icon(1000, 20), WORK, (360, 300), 8);
        assert_eq!(y, 8);
        // Near the right edge of a vertical layout.
        let (x, _) = popover_position(icon(1890, 500), WORK, (360, 300), 8);
        assert_eq!(x, 1920 - 360 - 8);
    }
}
