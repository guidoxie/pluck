use objc2_foundation::{NSPoint, NSRect, NSSize};
use serde::{Deserialize, Serialize};
use tauri::{LogicalPosition, LogicalSize};

// All measurements are logical points. Leave room for the webview's shadow.
const SHADOW: f64 = 12.0;
const OVERLAP: f64 = 7.0;

#[derive(Clone, Copy)]
pub(super) enum Anchor {
    Cursor(NSPoint),
    Bar(NSPoint),
}

// Hit testing uses panel coordinates, excluding shadows and the portion
// of the strip covered by the open menu.
#[derive(Clone, Copy)]
pub(super) struct Strip {
    bar: NSRect,
    menu: Option<NSRect>,
}

impl Strip {
    pub(super) fn anchor(self, frame: NSRect) -> Anchor {
        Anchor::Bar(NSPoint::new(
            frame.origin.x + self.bar.origin.x,
            frame.origin.y + self.bar.max().y,
        ))
    }

    pub(super) fn web_point(self, point: NSPoint) -> NSPoint {
        NSPoint::new(point.x - self.bar.origin.x, self.bar.max().y - point.y)
    }

    pub(super) fn menu_point(self, point: NSPoint) -> Option<NSPoint> {
        let menu = self.menu?;
        let local = NSPoint::new(point.x - menu.origin.x, menu.max().y - point.y);
        inside(local, menu.size).then_some(local)
    }

    pub(super) fn contains(self, point: NSPoint) -> bool {
        inside(self.web_point(point), self.bar.size) && self.menu_point(point).is_none()
    }

    // Express the grab relative to the strip, so closing the menu mid-drag
    // can change the panel origin without displacing the pointer.
    pub(super) fn offset(self, point: NSPoint) -> NSPoint {
        NSPoint::new(point.x - self.bar.origin.x, point.y - self.bar.origin.y)
    }

    pub(super) fn dragged_origin(self, screen: NSPoint, offset: NSPoint) -> NSPoint {
        let relative = self.offset(screen);
        NSPoint::new(relative.x - offset.x, relative.y - offset.y)
    }
}

fn inside(point: NSPoint, size: NSSize) -> bool {
    (0.0..size.width).contains(&point.x) && (0.0..size.height).contains(&point.y)
}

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
    pub(super) bar_x: f64,
    pub(super) bar_y: f64,
    menu_x: f64,
    menu_y: f64,
    menu_height: f64,
}

// Position the bar independently. Expanding the panel to enclose both surfaces
// must not change the screen coordinates of the button underneath the pointer.
pub(super) fn layout(
    anchor: Anchor,
    screen: NSRect,
    width: u32,
    height: u32,
    menu: Option<MenuSize>,
) -> (NSRect, Offsets, Strip) {
    // Reflect AppKit coordinates so Y increases downwards, as in the webview.
    let start = LogicalPosition::new(screen.origin.x, -screen.origin.y - screen.size.height);
    let area = LogicalSize::new(screen.size.width, screen.size.height);
    let bar = LogicalSize::new(
        f64::from(width.clamp(1, 640)) + SHADOW * 2.0,
        f64::from(height.clamp(1, 600)) + SHADOW * 2.0,
    );
    let pos = match anchor {
        Anchor::Cursor(p) => {
            crate::windows::place(LogicalPosition::new(p.x, -p.y), start, area, bar)
        }
        Anchor::Bar(p) => LogicalPosition::new(
            (p.x - SHADOW).clamp(start.x, start.x + (area.width - bar.width).max(0.0)),
            (-p.y - SHADOW).clamp(start.y, start.y + (area.height - bar.height).max(0.0)),
        ),
    };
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
    let surface = |x, y, width, height| {
        NSRect::new(
            NSPoint::new(x, frame.size.height - y - height),
            NSSize::new(width, height),
        )
    };
    let strip = Strip {
        bar: surface(
            offsets.bar_x,
            offsets.bar_y,
            bar.width - 2. * SHADOW,
            bar.height - 2. * SHADOW,
        ),
        menu: menu.map(|m| {
            surface(
                offsets.menu_x,
                offsets.menu_y,
                f64::from(m.width),
                offsets.menu_height,
            )
        }),
    };
    (frame, offsets, strip)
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
        let cursor = Anchor::Cursor(NSPoint::new(250., 600.));
        let (small, closed, _) = layout(cursor, screen, 380, 42, None);
        let (large, open, _) = layout(cursor, screen, 380, 42, Some(menu));
        assert_eq!(origin(small, &closed), origin(large, &open));
        assert_eq!(open.menu_x - open.bar_x, 350.);
        assert_eq!(open.menu_y - open.bar_y, 35.);
        assert_eq!(open.menu_height, 170.);
        assert_eq!(large.size.width, 509.);
    }

    #[test]
    fn dragging_before_and_during_a_flipped_menu_preserves_the_strip_position() {
        let screen = NSRect::new(NSPoint::new(-1024., -400.), NSSize::new(1024., 740.));
        let cursor = Anchor::Cursor(NSPoint::new(-900., 200.));
        let (mut frame, closed, strip) = layout(cursor, screen, 100, 42, None);
        frame.origin = NSPoint::new(-132., -380.);
        let menu = MenuSize {
            trigger_x: 65,
            width: 210,
            height: 180,
        };
        let (mut large, open, strip) = layout(strip.anchor(frame), screen, 100, 42, Some(menu));
        assert_eq!(origin(large, &open), origin(frame, &closed));
        assert!(open.menu_x < open.bar_x && open.menu_y < open.bar_y);
        let item = NSPoint::new(open.menu_x + 11., large.size.height - open.menu_y - 19.);
        assert_eq!(strip.menu_point(item), Some(NSPoint::new(11., 19.)));

        large.origin.x -= 120.;
        large.origin.y += 80.;
        let (small, closed, collapsed) = layout(strip.anchor(large), screen, 100, 42, None);
        assert_eq!(origin(small, &closed), origin(large, &open));
        assert_eq!(origin(small, &closed), (-240., -246.));
        let grab = strip.offset(NSPoint::new(
            open.bar_x + 20.,
            large.size.height - open.bar_y - 16.,
        ));
        let pointer = NSPoint::new(-220., -262.);
        assert_eq!(strip.dragged_origin(pointer, grab), large.origin);
        assert_eq!(collapsed.dragged_origin(pointer, grab), small.origin);
    }

    #[test]
    fn strip_excludes_shadows_and_menu_overlap() {
        let screen = NSRect::new(NSPoint::new(0., 0.), NSSize::new(1440., 900.));
        let cursor = Anchor::Cursor(NSPoint::new(120., 700.));
        let menu = MenuSize {
            trigger_x: 350,
            width: 135,
            height: 170,
        };
        let (frame, open, strip) = layout(cursor, screen, 380, 42, Some(menu));
        let point = |x, y| NSPoint::new(open.bar_x + x, frame.size.height - open.bar_y - y);
        for x in [1., 15., 180., 350., 379.] {
            assert!(strip.contains(point(x, 21.)));
        }
        assert!(strip.contains(point(15., 41.)));
        assert!(!strip.contains(point(-1., 21.)));
        assert!(!strip.contains(point(360., 38.)));
        assert_eq!(
            strip.menu_point(point(360., 38.)),
            Some(NSPoint::new(10., 3.))
        );
        assert!(strip.menu_point(point(360., 21.)).is_none());
        assert!(!strip.contains(point(360., 120.)));
        assert!(!strip.contains(point(15., 120.)));
    }

    #[test]
    fn clamped_and_flipped_menus_stay_inside_an_offset_work_area() {
        let screen = NSRect::new(NSPoint::new(-1024., -400.), NSSize::new(1024., 740.));
        let menu = MenuSize {
            trigger_x: 350,
            width: 156,
            height: 212,
        };
        let cursor = Anchor::Cursor(NSPoint::new(-4., -396.));
        let (small, closed, _) = layout(cursor, screen, 380, 42, None);
        let (large, open, _) = layout(cursor, screen, 380, 42, Some(menu));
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
        let cursor = Anchor::Cursor(NSPoint::new(710., 330.));
        let (small, closed, _) = layout(cursor, screen, 100, 140, None);
        let (large, open, _) = layout(cursor, screen, 100, 140, Some(menu));
        assert_eq!(origin(small, &closed), origin(large, &open));
        assert!(open.bar_x > open.menu_x);
        assert!(open.menu_height > 0. && open.menu_height < 400.);
        assert!(large.origin.y >= 0. && large.origin.y + large.size.height <= 480.);
    }
}
