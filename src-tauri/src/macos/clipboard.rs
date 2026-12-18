mod evidence;
mod pasteboard;
mod vscode;

use std::time::Duration;

use core_graphics::{
    event::{CGEvent, CGEventFlags, KeyCode},
    event_source::{CGEventSource, CGEventSourceStateID},
};

use super::selection::{SelectionError, SelectionText};

pub(super) use evidence::Evidence;

trait Pasteboard {
    type Backup;

    fn version(&self) -> isize;
    fn backup(&self) -> Result<Self::Backup, SelectionError>;
    fn text(&self, evidence: Evidence) -> Result<SelectionText, SelectionError>;
    fn restore(&self, backup: Self::Backup, expected: isize) -> Result<(), SelectionError>;
}

pub(super) fn copy_selection(
    pid: i32,
    evidence: Evidence,
    check_focus: impl Fn() -> Result<(), SelectionError>,
) -> Result<SelectionText, SelectionError> {
    let board = pasteboard::general()?;
    read_copy(
        &board,
        evidence,
        check_focus,
        || send_copy(pid),
        std::thread::sleep,
    )
}

fn send_copy(pid: i32) -> Result<(), SelectionError> {
    let source = CGEventSource::new(CGEventSourceStateID::Private)
        .map_err(|_| SelectionError::Unavailable)?;
    let down = CGEvent::new_keyboard_event(source.clone(), KeyCode::ANSI_C, true)
        .map_err(|_| SelectionError::Unavailable)?;
    let up = CGEvent::new_keyboard_event(source, KeyCode::ANSI_C, false)
        .map_err(|_| SelectionError::Unavailable)?;
    for event in [down, up] {
        event.set_flags(CGEventFlags::CGEventFlagCommand);
        event.post_to_pid(pid);
    }
    Ok(())
}

fn read_copy(
    board: &impl Pasteboard,
    evidence: Evidence,
    check_focus: impl Fn() -> Result<(), SelectionError>,
    copy: impl FnOnce() -> Result<(), SelectionError>,
    sleep: impl Fn(Duration),
) -> Result<SelectionText, SelectionError> {
    let initial = board.version();
    // A changed owner invalidates previously fetched items, even if the
    // failure looked like a missing representation. Never retry a new owner.
    let snapshot = || {
        let backup = board.backup();
        if board.version() != initial {
            return Err(SelectionError::ClipboardChanged);
        }
        backup
    };
    let backup = match snapshot() {
        Err(SelectionError::Backup) => {
            sleep(Duration::from_millis(25));
            check_focus()?;
            if board.version() != initial {
                return Err(SelectionError::ClipboardChanged);
            }
            snapshot()?
        }
        result => result?,
    };
    check_focus()?;
    if board.version() != initial {
        return Err(SelectionError::ClipboardChanged);
    }
    copy()?;

    for _ in 0..30 {
        sleep(Duration::from_millis(10));
        if board.version() == initial {
            continue;
        }
        // Allow the owner to finish publishing all representations. A second
        // ownership change could be a user copy, so do not consume or undo it.
        sleep(Duration::from_millis(25));
        check_focus()?;
        let expected = initial.wrapping_add(1);
        if board.version() != expected {
            return Err(SelectionError::ClipboardChanged);
        }
        let result = board.text(evidence);
        if board.version() != expected {
            return Err(SelectionError::ClipboardChanged);
        }
        // Restore even if the copy produced only an image or an empty string.
        board.restore(backup, expected)?;
        return result;
    }
    Err(SelectionError::Empty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct Board {
        count: Cell<isize>,
        failed_attempts: Cell<usize>,
        backup_calls: Cell<usize>,
        changed_on_failure: bool,
        busy: bool,
        non_text: bool,
        read: Cell<bool>,
        restored: Cell<bool>,
    }

    impl Pasteboard for Board {
        type Backup = ();

        fn version(&self) -> isize {
            self.count.get()
        }

        fn backup(&self) -> Result<(), SelectionError> {
            let attempt = self.backup_calls.get() + 1;
            self.backup_calls.set(attempt);
            if attempt <= self.failed_attempts.get() {
                if self.changed_on_failure {
                    self.count.set(self.version() + 1);
                }
                return Err(SelectionError::Backup);
            }
            Ok(())
        }

        fn text(&self, _: Evidence) -> Result<SelectionText, SelectionError> {
            self.read.set(true);
            if self.busy {
                self.count.set(self.version() + 1);
            }
            if self.non_text {
                return Err(SelectionError::Empty);
            }
            Ok(SelectionText::selected("selection".into()))
        }

        fn restore(&self, (): (), expected: isize) -> Result<(), SelectionError> {
            assert_eq!(self.version(), expected);
            self.restored.set(true);
            Ok(())
        }
    }

    impl Board {
        fn copy(&self, changes: isize) -> Result<String, SelectionError> {
            read_copy(
                self,
                Evidence::Unknown,
                || Ok(()),
                || {
                    self.count.set(self.version() + changes);
                    Ok(())
                },
                |_| {},
            )
            .map(|content| content.text)
        }
    }

    #[test]
    fn refuses_copy_after_failed_backup_or_focus_change() {
        let board = Board {
            failed_attempts: Cell::new(2),
            ..Board::default()
        };
        assert_eq!(board.copy(1), Err(SelectionError::Backup));
        assert_eq!(board.backup_calls.get(), 2);
        assert_eq!(board.version(), 0);
        let board = Board::default();
        let result = read_copy(
            &board,
            Evidence::Unknown,
            || Err(SelectionError::FocusChanged),
            || unreachable!(),
            |_| {},
        );
        assert_eq!(result, Err(SelectionError::FocusChanged));
    }

    #[test]
    fn retries_a_delayed_format_only_for_the_same_owner() {
        let board = Board::default();
        board.failed_attempts.set(1);
        assert_eq!(board.copy(1).unwrap(), "selection");
        assert_eq!(board.backup_calls.get(), 2);
        assert!(board.restored.get());

        let board = Board {
            changed_on_failure: true,
            ..Board::default()
        };
        board.failed_attempts.set(1);
        assert_eq!(board.copy(1), Err(SelectionError::ClipboardChanged));
        assert_eq!(board.backup_calls.get(), 1);
        assert!(!board.read.get() && !board.restored.get());
    }

    #[test]
    fn never_overwrites_a_change_while_backing_up() {
        let board = Board::default();
        let result = read_copy(
            &board,
            Evidence::Unknown,
            || {
                board.count.set(1);
                Ok(())
            },
            || unreachable!(),
            |_| {},
        );
        assert_eq!(result, Err(SelectionError::ClipboardChanged));
        assert!(!board.restored.get());
    }

    #[test]
    fn loses_focus_while_waiting_for_a_copy() {
        let board = Board::default();
        let result = read_copy(
            &board,
            Evidence::Unknown,
            || {
                if board.version() == 0 {
                    Ok(())
                } else {
                    Err(SelectionError::FocusChanged)
                }
            },
            || Ok(()),
            |_| board.count.set(1),
        );
        assert_eq!(result, Err(SelectionError::FocusChanged));
        assert!(!board.read.get());
        assert!(!board.restored.get());
    }

    #[test]
    fn no_change_never_reads_or_replaces_previous_contents() {
        let board = Board::default();
        assert_eq!(board.copy(0), Err(SelectionError::Empty));
        assert!(!board.read.get());
        assert!(!board.restored.get());
    }

    #[test]
    fn restores_after_both_text_and_non_text_copies() {
        let board = Board::default();
        assert_eq!(board.copy(1).unwrap(), "selection");
        assert!(board.restored.get());
        let board = Board {
            non_text: true,
            ..Board::default()
        };
        assert_eq!(board.copy(1), Err(SelectionError::Empty));
        assert!(board.restored.get());
    }

    #[test]
    fn leaves_concurrent_updates_untouched_during_wait_and_read() {
        let board = Board::default();
        assert_eq!(board.copy(2), Err(SelectionError::ClipboardChanged));
        assert!(!board.read.get());
        assert!(!board.restored.get());
        let board = Board {
            busy: true,
            ..Board::default()
        };
        assert_eq!(board.copy(1), Err(SelectionError::ClipboardChanged));
        assert!(!board.restored.get());
    }
}
