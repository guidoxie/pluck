use super::buttons::{Buttons, Hit};
use super::layout::{Anchor, Strip};
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, Message, define_class, msg_send, rc::Retained,
};
use objc2_app_kit::{
    NSBackingStoreType, NSEvent, NSEventType, NSPanel, NSTrackingArea,
    NSTrackingAreaOptions as Tracking, NSView, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect};
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub(super) struct State {
    strip: Cell<Option<Strip>>,
    gesture: RefCell<Gesture>,
    buttons: RefCell<Option<Buttons>>,
}

#[derive(Default)]
enum Gesture {
    #[default]
    Idle,
    Pending(Retained<NSEvent>),
    Native,
    Synthetic(NSPoint),
}

fn moved(start: NSPoint, point: NSPoint) -> bool {
    const THRESHOLD: f64 = 4.;
    (point.x - start.x).hypot(point.y - start.y) >= THRESHOLD
}

define_class!(
    // SAFETY: A main-thread-only NSPanel subclass with a matching sendEvent: signature.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "PluckToolbarPanel"]
    #[ivars = State]
    pub(super) struct ToolbarPanel;

    impl ToolbarPanel {
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.update_hover(Some(event.locationInWindow()));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.update_hover(Some(event.locationInWindow()));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.update_hover(None);
        }

        #[unsafe(method(sendEvent:))]
        fn send_event(&self, event: &NSEvent) {
            if !self.handle_drag(event) {
                self.forward(event);
            }
        }
    }
);

impl ToolbarPanel {
    pub(super) fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let panel = Self::alloc(mtm).set_ivars(State::default());
        // SAFETY: Initialize the newly allocated subclass using NSPanel's designated initializer.
        let panel: Retained<Self> = unsafe {
            msg_send![super(panel),
                initWithContentRect: frame,
                styleMask: NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
                backing: NSBackingStoreType::Buffered,
                defer: false,
            ]
        };
        // SAFETY: The host retains the panel; closing must not release it a second time.
        unsafe { panel.setReleasedWhenClosed(false) };
        panel.setMovable(true);
        panel.setMovableByWindowBackground(false);
        panel
    }

    pub(super) fn anchor(&self) -> Option<Anchor> {
        self.ivars()
            .strip
            .get()
            .map(|strip| strip.anchor(self.frame()))
    }

    pub(super) fn track_hover(&self, view: &NSView) {
        // The panel never becomes key. Track its visible content even while
        // the application containing the selection remains active.
        let options = Tracking::ActiveAlways
            | Tracking::InVisibleRect
            | Tracking::MouseEnteredAndExited
            | Tracking::MouseMoved;
        // SAFETY: The panel owns this content view and implements all three
        // tracking selectors. The area carries no user info.
        let area = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(),
                NSRect::ZERO,
                options,
                Some(self),
                None,
            )
        };
        view.addTrackingArea(&area);
    }

    pub(super) fn refresh_hover(&self) {
        self.update_hover(Some(self.mouseLocationOutsideOfEventStream()));
    }

    fn update_hover(&self, point: Option<NSPoint>) {
        let state = self.ivars();
        if let Some(buttons) = state.buttons.borrow().as_ref() {
            let hit = state
                .strip
                .get()
                .zip(point)
                .map(|(strip, p)| buttons.hit(strip, p));
            buttons.hover(hit.unwrap_or(Hit::Outside));
        }
    }

    pub(super) fn set_strip(&self, strip: Strip, buttons: Buttons) {
        self.ivars().strip.set(Some(strip));
        self.ivars().buttons.replace(Some(buttons));
    }

    pub(super) fn clear_strip(&self) {
        let state = self.ivars();
        state.gesture.take();
        state.strip.take();
        state.buttons.take();
    }

    pub(super) fn dragging_natively(&self) -> bool {
        matches!(*self.ivars().gesture.borrow(), Gesture::Native)
    }

    fn forward(&self, event: &NSEvent) {
        // SAFETY: Forward a live event unchanged to NSPanel on the main thread.
        unsafe {
            let _: () = msg_send![super(self), sendEvent: event];
        }
    }

    fn handle_drag(&self, event: &NSEvent) -> bool {
        let state = self.ivars();
        let Some(strip) = state.strip.get() else {
            return false;
        };
        let released = match event.r#type() {
            NSEventType::LeftMouseDown => {
                state.gesture.take();
                let point = event.locationInWindow();
                // A button press stays with WebKit even if the pointer later
                // crosses a gap. Only a press on the background can move us.
                if !state
                    .buttons
                    .borrow()
                    .as_ref()
                    .is_some_and(|buttons| buttons.hit(strip, point) == Hit::Background)
                {
                    return false;
                }
                state.gesture.replace(Gesture::Pending(event.retain()));
                return true;
            }
            NSEventType::LeftMouseDragged => false,
            NSEventType::LeftMouseUp => true,
            _ => return false,
        };

        let point = event.locationInWindow();
        let grab = match state.gesture.take() {
            Gesture::Idle => return false,
            Gesture::Native => {
                if !released {
                    state.gesture.replace(Gesture::Native);
                }
                return true;
            }
            Gesture::Pending(down) => {
                let start = down.locationInWindow();
                if !moved(start, point) {
                    if !released {
                        state.gesture.replace(Gesture::Pending(down));
                    }
                    return true;
                }
                if let Some(buttons) = state.buttons.borrow().as_ref() {
                    buttons.start_drag();
                }
                if !released && NSEvent::pressedMouseButtons() & 1 != 0 {
                    // The window server needs the original press and may consume mouse-up.
                    state.gesture.replace(Gesture::Native);
                    self.performWindowDragWithEvent(&down);
                    return true;
                }
                strip.offset(start)
            }
            Gesture::Synthetic(grab) => grab,
        };

        // Synthesized events may have no held system button. Keep the grab
        // fixed even when the menu closes and changes the panel frame.
        if !released {
            state.gesture.replace(Gesture::Synthetic(grab));
        }
        let origin = strip.dragged_origin(self.convertPointToScreen(point), grab);
        if origin != self.frame().origin {
            self.setFrameOrigin(origin);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tolerates_click_jitter_and_counts_diagonal_motion() {
        let start = NSPoint::new(40., 25.);
        assert!(!moved(start, start));
        assert!(!moved(start, NSPoint::new(43., 27.)));
        assert!(moved(start, NSPoint::new(36., 25.)));
        assert!(moved(start, NSPoint::new(40., 29.)));
        assert!(moved(start, NSPoint::new(37., 22.)));
    }
}
