use objc2_foundation::{NSPoint, NSRect, NSSize};
use serde::{Deserialize, Serialize};
use tauri::{LogicalPosition, LogicalSize};

// All measurements are logical points. Leave room for the webview's shadow.
const SHADOW: f64 = 12.0;
const OVERLAP: f64 = 7.0;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MenuSize {
    trigger_x: u32,
    width: u32,
    height: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offsets {
    bar_x: f64,
    bar_y: f64,
    menu_x: f64,
    menu_y: f64,
    menu_height: f64,
}

// Position the bar independently. Expanding the panel to enclose both surfaces
// must not change the screen coordinates of the button underneath the pointer.
pub(super) fn layout(
    anchor: NSPoint,
    screen: NSRect,
    width: u32,
    height: u32,
    menu: Option<MenuSize>,
) -> (NSRect, Offsets) {
    // Reflect AppKit coordinates so Y increases downwards, as in the webview.
    let start = LogicalPosition::new(screen.origin.x, -screen.origin.y - screen.size.height);
    let area = LogicalSize::new(screen.size.width, screen.size.height);
    let bar = LogicalSize::new(
        f64::from(width.clamp(1, 640)) + SHADOW * 2.0,
        f64::from(height.clamp(1, 600)) + SHADOW * 2.0,
    );
    let pos = crate::windows::place(LogicalPosition::new(anchor.x, -anchor.y), start, area, bar);
    let (mut left, mut top) = (pos.x, pos.y);
    let (mut right, mut bottom) = (left + bar.width, top + bar.height);
    let (mut x, mut y, mut h) = (left, top, 0.0);
    if let Some(menu) = menu {
        let w = (f64::from(menu.width.min(320)) + SHADOW * 2.0).min(area.width);
        x = (left + f64::from(menu.trigger_x.min(width))).clamp(start.x, start.x + area.width - w);
        let down = bottom - SHADOW * 2.0 - OVERLAP;
        let up = top + SHADOW * 2.0 + OVERLAP;
        let below = start.y + area.height - down;
        let above = up - start.y;
        let desired = f64::from(menu.height.min(500)) + SHADOW * 2.0;
        h = desired.min(below.max(above));
        y = if desired <= below || below >= above {
            down
        } else {
            up - h
        };
        left = left.min(x);
        right = right.max(x + w);
        top = top.min(y);
        bottom = bottom.max(y + h);
    }

    let frame = NSRect::new(
        NSPoint::new(left, -bottom),
        NSSize::new(right - left, bottom - top),
    );
    let offsets = Offsets {
        bar_x: pos.x - left + SHADOW,
        bar_y: pos.y - top + SHADOW,
        menu_x: x - left + SHADOW,
        menu_y: y - top + SHADOW,
        menu_height: (h - SHADOW * 2.0).max(0.0),
    };
    (frame, offsets)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(frame: NSRect, offsets: &Offsets) -> (f64, f64) {
        (
            frame.origin.x + offsets.bar_x,
            frame.origin.y + frame.size.height - offsets.bar_y,
        )
    }

    #[test]
    fn menu_opens_at_the_trigger_without_moving_the_bar() {
        let screen = NSRect::new(NSPoint::new(0., 24.), NSSize::new(1440., 876.));
        let menu = MenuSize {
            trigger_x: 350,
            width: 135,
            height: 170,
        };
        let cursor = NSPoint::new(250., 600.);
        let (small, closed) = layout(cursor, screen, 380, 42, None);
        let (large, open) = layout(cursor, screen, 380, 42, Some(menu));
        assert_eq!(origin(small, &closed), origin(large, &open));
        assert_eq!(open.menu_x - open.bar_x, 350.);
        assert_eq!(open.menu_y - open.bar_y, 35.);
        assert_eq!(open.menu_height, 170.);
        assert_eq!(large.size.width, 509.);
    }

    #[test]
    fn clamped_and_flipped_menus_stay_inside_an_offset_work_area() {
        let screen = NSRect::new(NSPoint::new(-1024., -400.), NSSize::new(1024., 740.));
        let menu = MenuSize {
            trigger_x: 350,
            width: 156,
            height: 212,
        };
        let cursor = NSPoint::new(-4., -396.);
        let (small, closed) = layout(cursor, screen, 380, 42, None);
        let (large, open) = layout(cursor, screen, 380, 42, Some(menu));
        assert_eq!(origin(small, &closed), origin(large, &open));
        assert!(open.menu_y < open.bar_y);
        assert!(open.menu_x < open.bar_x + 350.);
        assert!(large.origin.x + large.size.width <= 0.);
        assert!(large.origin.y >= -400.);
    }

    #[test]
    fn wide_long_menu_can_extend_left_and_scroll_in_limited_space() {
        let screen = NSRect::new(NSPoint::new(0., 0.), NSSize::new(720., 480.));
        let menu = MenuSize {
            trigger_x: 65,
            width: 210,
            height: 400,
        };
        let cursor = NSPoint::new(710., 330.);
        let (small, closed) = layout(cursor, screen, 100, 140, None);
        let (large, open) = layout(cursor, screen, 100, 140, Some(menu));
        assert_eq!(origin(small, &closed), origin(large, &open));
        assert!(open.bar_x > open.menu_x);
        assert!(open.menu_height > 0. && open.menu_height < 400.);
        assert!(large.origin.y >= 0. && large.origin.y + large.size.height <= 480.);
    }
}
