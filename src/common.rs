//! Common types shared across multiple modules.
//!
//! This module contains types that are used by both the editor and session modules
//! to avoid code duplication.

use bevy::tasks::Task;
use bevy::window::{CursorIcon, SystemCursorIcon};
use std::sync::atomic::{AtomicBool, Ordering};

/// Drag mode for selection and viewport interaction.
///
/// Used by both the selection system (editor) and viewport indicator (session).
/// Not all modes may be applicable in all contexts (e.g., Rotate is only used
/// for selection, not viewport).
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragMode {
    #[default]
    None,
    Move,
    Rotate,
    ResizeN,
    ResizeS,
    ResizeE,
    ResizeW,
    ResizeNE,
    ResizeNW,
    ResizeSE,
    ResizeSW,
}

impl DragMode {
    /// Get the appropriate cursor icon for this drag mode.
    pub fn cursor_icon(&self) -> Option<CursorIcon> {
        match self {
            DragMode::None => None,
            DragMode::Move => Some(CursorIcon::System(SystemCursorIcon::Move)),
            DragMode::Rotate => Some(CursorIcon::System(SystemCursorIcon::Grab)),
            DragMode::ResizeN | DragMode::ResizeS => {
                Some(CursorIcon::System(SystemCursorIcon::NsResize))
            }
            DragMode::ResizeE | DragMode::ResizeW => {
                Some(CursorIcon::System(SystemCursorIcon::EwResize))
            }
            DragMode::ResizeNE | DragMode::ResizeSW => {
                Some(CursorIcon::System(SystemCursorIcon::NeswResize))
            }
            DragMode::ResizeNW | DragMode::ResizeSE => {
                Some(CursorIcon::System(SystemCursorIcon::NwseResize))
            }
        }
    }
}

/// Set when a poll finds a task still running; [`take_task_pending`] reads and clears it.
static TASK_PENDING: AtomicBool = AtomicBool::new(false);

/// The task's result if it has finished, without waiting. For background tasks polled once
/// a frame by the system that started them.
///
/// A task that hasn't finished keeps frames coming (see `frame_pacing`), so its result is
/// picked up promptly even when the app is otherwise idle.
pub fn poll_task<T>(task: &mut Task<T>) -> Option<T> {
    let result = futures_lite::future::block_on(futures_lite::future::poll_once(task));
    if result.is_none() {
        TASK_PENDING.store(true, Ordering::Relaxed);
    }
    result
}

/// Whether any [`poll_task`] call found its task still running since the last call to this.
pub fn take_task_pending() -> bool {
    TASK_PENDING.swap(false, Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_drag_mode_default() {
        assert_eq!(DragMode::default(), DragMode::None);
    }

    #[test]
    fn test_cursor_icon_none() {
        assert!(DragMode::None.cursor_icon().is_none());
    }

    #[test]
    fn test_cursor_icon_move() {
        assert!(DragMode::Move.cursor_icon().is_some());
    }
}
