use objc2_app_kit::NSWindow;
use objc2_foundation::{NSRect, NSSize};
use serde::Deserialize;
use tauri::WebviewWindow;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Edge {
    N,
    Ne,
    E,
    Se,
    S,
    Sw,
    W,
    Nw,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resize {
    edge: Edge,
    start_width: u32,
    start_height: u32,
    dx: f64,
    dy: f64,
}

// macOS does not implement Tao's drag_resize_window. Apply size and origin
// together so that the opposite edge remains stationary throughout the drag.
pub fn apply(popup: &WebviewWindow, request: Resize) -> tauri::Result<()> {
    dispatch2::run_on_main(|_| {
        let ptr = popup.ns_window()?.cast::<NSWindow>();
        // SAFETY: Tauri owns the live window. Borrow it on the AppKit main thread only.
        let window = unsafe { ptr.as_ref() }.ok_or(tauri::Error::WindowNotFound)?;
        if !window.isVisible() {
            return Ok(());
        }
        let screen = window.screen().ok_or(tauri::Error::WindowNotFound)?;
        let frame = window.frame();
        let next = request.bounds(frame, window.minSize(), screen.visibleFrame());
        if next != frame {
            window.setFrame_display(next, true);
        }
        Ok(())
    })
}

impl Resize {
    fn bounds(&self, mut frame: NSRect, min: NSSize, work: NSRect) -> NSRect {
        use Edge::*;
        let width = f64::from(self.start_width);
        let height = f64::from(self.start_height);
        let right = frame.origin.x + frame.size.width;
        // AppKit's origin is at bottom left, while pointer Y increases downwards.
        let top = frame.origin.y + frame.size.height;
        match self.edge {
            W | Nw | Sw => {
                frame.size.width = extent(
                    width - self.dx,
                    frame.size.width,
                    min.width,
                    right - work.origin.x,
                );
                frame.origin.x = right - frame.size.width;
            }
            E | Ne | Se => {
                let room = work.origin.x + work.size.width - frame.origin.x;
                frame.size.width = extent(width + self.dx, frame.size.width, min.width, room);
            }
            _ => {}
        }
        match self.edge {
            S | Sw | Se => {
                frame.size.height = extent(
                    height + self.dy,
                    frame.size.height,
                    min.height,
                    top - work.origin.y,
                );
                frame.origin.y = top - frame.size.height;
            }
            N | Nw | Ne => {
                let room = work.origin.y + work.size.height - frame.origin.y;
                frame.size.height = extent(height - self.dy, frame.size.height, min.height, room);
            }
            _ => {}
        }
        frame
    }
}

fn extent(requested: f64, current: f64, min: f64, room: f64) -> f64 {
    // A title-bar move can leave the card straddling displays. Never make
    // the first outward drag shrink it to the current screen's intersection.
    requested.round().clamp(min, room.max(current).max(min))
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_foundation::NSPoint;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    }

    fn resize(frame: NSRect, edge: Edge, dx: f64, dy: f64) -> NSRect {
        Resize {
            edge,
            start_width: 440,
            start_height: 340,
            dx,
            dy,
        }
        .bounds(
            frame,
            NSSize::new(360., 240.),
            rect(-1200., 24., 1200., 800.),
        )
    }

    #[test]
    fn all_eight_handles_keep_the_opposite_edges_fixed() {
        use Edge::*;
        let original = rect(-700., 300., 440., 340.);
        for (edge, expected) in [
            (N, rect(-700., 300., 440., 310.)),
            (Ne, rect(-700., 300., 460., 310.)),
            (E, rect(-700., 300., 460., 340.)),
            (Se, rect(-700., 270., 460., 370.)),
            (S, rect(-700., 270., 440., 370.)),
            (Sw, rect(-680., 270., 420., 370.)),
            (W, rect(-680., 300., 420., 340.)),
            (Nw, rect(-680., 300., 420., 310.)),
        ] {
            assert_eq!(resize(original, edge, 20., 30.), expected);
        }
    }

    #[test]
    fn straddling_displays_does_not_shrink_on_outward_drag() {
        let original = rect(-300., 300., 440., 340.);
        assert_eq!(resize(original, Edge::E, 1., 0.), original);
        assert_eq!(resize(original, Edge::E, -20., 0.).size.width, 420.);
    }

    #[test]
    fn limits_and_repeated_updates_do_not_accumulate_deltas() {
        let original = rect(-700., 300., 440., 340.);
        let big = resize(original, Edge::Se, 2000., 2000.);
        assert_eq!(big, rect(-700., 24., 700., 616.));
        assert_eq!(resize(big, Edge::Se, 0., 0.), original);
        assert_eq!(
            resize(original, Edge::Nw, -2000., -2000.),
            rect(-1200., 300., 940., 524.)
        );
        assert_eq!(
            resize(original, Edge::Sw, 2000., -2000.),
            rect(-620., 400., 360., 240.)
        );
    }
}
