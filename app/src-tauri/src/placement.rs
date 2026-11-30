//! Where the tray popover goes. Pure integer geometry in physical pixels so it can be tested
//! without a window system: the shell only feeds it the tray icon rectangle and the work area.
// The panel helpers only run on Linux; elsewhere they stay compiled for their tests.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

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

/// One monitor, in physical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub bounds: Rect,
    pub work: Rect,
    pub scale: f64,
}

fn contains(r: &Rect, (x, y): (i32, i32)) -> bool {
    x >= r.x && x < r.right() && y >= r.y && y < r.bottom()
}

/// The click point a StatusNotifierItem host sends with `Activate`, in physical pixels.
///
/// Hosts send physical coordinates or logical ones (Plasma on Wayland), without saying which. The
/// icon sits on a panel, so the right reading is the one that lands on a screen but outside its work
/// area; failing that, any reading that lands on a screen; failing that, the point as sent.
pub fn tray_point(hint: (i32, i32), screens: &[Screen]) -> (i32, i32) {
    let scaled = screens.iter().map(|s| {
        (
            (f64::from(hint.0) * s.scale).round() as i32,
            (f64::from(hint.1) * s.scale).round() as i32,
        )
    });
    let candidates: Vec<(i32, i32)> = std::iter::once(hint).chain(scaled).collect();
    let on_panel = |p: &(i32, i32)| {
        screens
            .iter()
            .any(|s| contains(&s.bounds, *p) && !contains(&s.work, *p))
    };
    let on_screen = |p: &(i32, i32)| screens.iter().any(|s| contains(&s.bounds, *p));
    candidates
        .iter()
        .find(|p| on_panel(p))
        .or_else(|| candidates.iter().find(|p| on_screen(p)))
        .copied()
        .unwrap_or(hint)
}

/// The strip of panel around an icon whose center is `point`, for hosts that only send that point.
///
/// The icon is centered across its panel, so its distance to the nearest screen edge is half the
/// panel thickness, plus the gap of a floating panel. The strip runs along that edge, twice that
/// deep. A point too far from every edge to be on a panel gives a bare 1 px rectangle.
pub fn panel_strip((x, y): (i32, i32), bounds: Rect) -> Rect {
    let point = Rect { x, y, w: 1, h: 1 };
    if !contains(&bounds, (x, y)) {
        return point;
    }
    let (left, right) = (x - bounds.x, bounds.right() - 1 - x);
    let (top, bottom) = (y - bounds.y, bounds.bottom() - 1 - y);
    let nearest = left.min(right).min(top).min(bottom);
    let depth = 2 * nearest + 1;
    let horizontal = nearest == top || nearest == bottom;
    // A panel is never a quarter of the screen deep: that point is not on one.
    let span = if horizontal { bounds.h } else { bounds.w };
    if depth > span / 4 {
        return point;
    }
    if nearest == bottom {
        Rect { x, y: bounds.bottom() - depth, w: 1, h: depth }
    } else if nearest == top {
        Rect { x, y: bounds.y, w: 1, h: depth }
    } else if nearest == right {
        Rect { x: bounds.right() - depth, y, w: depth, h: 1 }
    } else {
        Rect { x: bounds.x, y, w: depth, h: 1 }
    }
}

/// `work` without the side `icon` sits on, when the icon touches a screen edge yet the work area
/// still covers it: the desktop did not report that panel (Plasma panels seen from XWayland, panels
/// that auto-hide). An icon outside the work area, or away from every edge, leaves it unchanged.
pub fn clear_of(work: Rect, bounds: Rect, icon: Rect) -> Rect {
    let overlaps = icon.x < work.right()
        && icon.right() > work.x
        && icon.y < work.bottom()
        && icon.bottom() > work.y;
    if !overlaps {
        return work;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (work.x, work.y, work.right(), work.bottom());
    if icon.bottom() >= bounds.bottom() {
        y1 = y1.min(icon.y);
    } else if icon.y <= bounds.y {
        y0 = y0.max(icon.bottom());
    } else if icon.right() >= bounds.right() {
        x1 = x1.min(icon.x);
    } else if icon.x <= bounds.x {
        x0 = x0.max(icon.right());
    } else {
        return work;
    }
    Rect {
        x: x0,
        y: y0,
        w: x1 - x0,
        h: y1 - y0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tray_point_is_read_as_physical_or_logical_whichever_lands_on_the_panel() {
        let screen = |w: i32, h: i32, panel: i32, scale: f64| Screen {
            bounds: Rect { x: 0, y: 0, w, h },
            work: Rect {
                x: 0,
                y: 0,
                w,
                h: h - panel,
            },
            scale,
        };
        // Scale 1: the point is used as sent.
        assert_eq!(
            tray_point((1800, 1060), &[screen(1920, 1080, 48, 1.0)]),
            (1800, 1060)
        );
        // Scale 2, logical point: inside the work area as sent, on the panel once scaled.
        assert_eq!(
            tray_point((1800, 1060), &[screen(3840, 2160, 96, 2.0)]),
            (3600, 2120)
        );
        // Scale 2, physical point already on the panel: kept.
        assert_eq!(
            tray_point((3600, 2120), &[screen(3840, 2160, 96, 2.0)]),
            (3600, 2120)
        );
        // Off every screen: kept, placement clamps it.
        assert_eq!(tray_point((-50, -50), &[screen(1920, 1080, 48, 1.0)]), (-50, -50));
    }

    const SCREEN: Rect = Rect {
        x: 0,
        y: 0,
        w: 1920,
        h: 1200,
    };

    #[test]
    fn a_popover_clears_a_panel_the_work_area_does_not_report() {
        // Floating 38 px bottom panel with an 8 px gap: icon center 27 px above the edge.
        let strip = panel_strip((1800, 1200 - 27), SCREEN);
        assert_eq!(strip.bottom(), 1200);
        assert!(strip.y <= 1200 - 38 - 8);
        let work = clear_of(SCREEN, SCREEN, strip);
        assert_eq!(work.bottom(), strip.y);
        let (_, y) = popover_position(strip, work, (360, 300), 8);
        assert!(y + 300 <= 1200 - 38 - 8);
    }

    #[test]
    fn a_panel_strip_follows_the_edge_the_panel_is_on() {
        let top = panel_strip((900, 15), SCREEN);
        assert_eq!((top.y, top.h), (0, 31));
        let (_, y) = popover_position(top, clear_of(SCREEN, SCREEN, top), (360, 300), 8);
        assert_eq!(y, 31 + 8);

        let left = panel_strip((20, 600), SCREEN);
        assert_eq!((left.x, left.w), (0, 41));
        let (x, _) = popover_position(left, clear_of(SCREEN, SCREEN, left), (360, 300), 8);
        assert_eq!(x, 41 + 8);

        let right = panel_strip((1900, 600), SCREEN);
        assert_eq!(right.right(), 1920);
        let (x, _) = popover_position(right, clear_of(SCREEN, SCREEN, right), (360, 300), 8);
        assert_eq!(x + 360, right.x - 8);
    }

    #[test]
    fn a_point_in_the_middle_of_the_screen_is_not_a_panel() {
        assert_eq!(panel_strip((960, 600), SCREEN).h, 1);
    }

    #[test]
    fn a_reported_work_area_is_left_alone() {
        // Windows: taskbar icons sit below the work area, overflow icons away from every edge.
        let work = Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1032,
        };
        let bounds = Rect { h: 1080, ..work };
        let taskbar = Rect {
            x: 1700,
            y: 1036,
            w: 40,
            h: 40,
        };
        assert_eq!(clear_of(work, bounds, taskbar), work);
        let overflow = Rect { y: 900, ..taskbar };
        assert_eq!(clear_of(work, bounds, overflow), work);
    }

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
