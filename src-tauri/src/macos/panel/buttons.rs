use super::layout::Strip;
use objc2_foundation::NSPoint;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use tauri::ipc::Channel;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ButtonBounds {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Interaction {
    Hover { index: Option<usize> },
    MenuHover { x: f64, y: f64 },
    Drag,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Hit {
    Outside,
    Background,
    Button(usize),
    Menu(NSPoint),
}

pub struct Buttons {
    bounds: Vec<ButtonBounds>,
    hovered: Cell<Hit>,
    channel: Channel<Interaction>,
}

impl Buttons {
    pub fn new(bounds: Vec<ButtonBounds>, channel: Channel<Interaction>) -> Self {
        Self {
            bounds,
            hovered: Cell::new(Hit::Outside),
            channel,
        }
    }

    pub(super) fn hit(&self, strip: Strip, point: NSPoint) -> Hit {
        if let Some(local) = strip.menu_point(point) {
            return Hit::Menu(local);
        }
        if !strip.contains(point) {
            return Hit::Outside;
        }
        let point = strip.web_point(point);
        self.bounds
            .iter()
            .position(|rect| {
                (rect.x..rect.x + rect.width).contains(&point.x)
                    && (rect.y..rect.y + rect.height).contains(&point.y)
            })
            .map_or(Hit::Background, Hit::Button)
    }

    pub(super) fn hover(&self, hit: Hit) {
        let hit = if hit == Hit::Background {
            Hit::Outside
        } else {
            hit
        };
        if self.hovered.replace(hit) == hit {
            return;
        }
        self.send(match hit {
            Hit::Button(index) => Interaction::Hover { index: Some(index) },
            Hit::Menu(p) => Interaction::MenuHover { x: p.x, y: p.y },
            _ => Interaction::Hover { index: None },
        });
    }

    pub(super) fn start_drag(&self) {
        self.hover(Hit::Outside);
        self.send(Interaction::Drag);
    }

    fn send(&self, message: Interaction) {
        if let Err(error) = self.channel.send(message) {
            eprintln!("Failed to update toolbar interaction: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::layout::{Anchor, layout};
    use super::*;
    use objc2_foundation::{NSRect, NSSize};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    #[test]
    fn only_gaps_and_padding_in_the_strip_start_drags() {
        let screen = NSRect::new(NSPoint::new(0., 0.), NSSize::new(1200., 900.));
        let (frame, offsets, strip) = layout(
            Anchor::Cursor(NSPoint::new(200., 600.)),
            screen,
            107,
            42,
            None,
        );
        let rect = |x, width| ButtonBounds {
            x,
            y: 9.,
            width,
            height: 24.,
        };
        let buttons = Buttons::new(
            vec![rect(9., 56.5), rect(73.5, 24.)],
            Channel::new(|_| Ok(())),
        );
        let hit = |x, y| {
            buttons.hit(
                strip,
                NSPoint::new(offsets.bar_x + x, frame.size.height - offsets.bar_y - y),
            )
        };
        assert_eq!(hit(9., 9.), Hit::Button(0));
        assert_eq!(hit(65.25, 32.), Hit::Button(0));
        assert_eq!(hit(65.5, 21.), Hit::Background);
        assert_eq!(hit(73.5, 21.), Hit::Button(1));
        assert_eq!(hit(40., 8.), Hit::Background);
        assert_eq!(hit(40., 33.), Hit::Background);
        assert_eq!(hit(105., 21.), Hit::Background);
        assert_eq!(hit(110., 21.), Hit::Outside);
    }

    #[test]
    fn moving_within_a_button_does_not_resend_hover() {
        let messages = Arc::new(AtomicUsize::new(0));
        let count = messages.clone();
        let buttons = Buttons::new(
            vec![],
            Channel::new(move |_| {
                count.fetch_add(1, Ordering::Relaxed);
                Ok(())
            }),
        );
        for hit in [
            Hit::Outside,
            Hit::Button(0),
            Hit::Button(0),
            Hit::Button(1),
            Hit::Background,
            Hit::Outside,
        ] {
            buttons.hover(hit);
        }
        assert_eq!(messages.load(Ordering::Relaxed), 3);
    }
}
