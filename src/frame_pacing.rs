//! Frame pacing: the app updates and draws when something happens, not continuously.
//!
//! Bevy's default redraws every frame at the display's refresh rate, which keeps a core
//! busy (and a laptop's fans running) through a whole session while the map sits still.
//! Instead, frames come:
//! - right away on input, plus a couple of follow-up frames so work passed on to the next
//!   frame (a message sent from a panel, say) finishes without waiting;
//! - every [`BUSY_WAIT`] while background tasks (see [`poll_task`]) or image loads are
//!   pending, so their results show promptly;
//! - when something animating asks for them with `RequestRedraw` (pings, arrow-key panning);
//! - otherwise every [`IDLE_WAIT`], which picks up file watcher changes and timers.
//!
//! Anything that changes on its own over time must send `RequestRedraw` while it does, and
//! must measure time with `Time<Real>`: the default `Time` caps each frame's step at a
//! quarter second, so it runs slow when frames are far apart.
//!
//! [`poll_task`]: crate::common::poll_task

use bevy::asset::LoadState;
use bevy::ecs::message::Message;
use bevy::ecs::system::SystemParam;
use bevy::input::gestures::PinchGesture;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseButtonInput, MouseWheel};
use bevy::prelude::*;
use bevy::window::{
    CursorMoved, FileDragAndDrop, Ime, RequestRedraw, WindowFocused, WindowResized,
};
use bevy::winit::{UpdateMode, WinitSettings};
use std::time::Duration;

use crate::common::take_task_pending;

/// Time between frames while nothing is happening
const IDLE_WAIT: Duration = Duration::from_secs(1);
/// Time between frames while waiting on background work (about 30 per second)
const BUSY_WAIT: Duration = Duration::from_millis(33);
/// Frames drawn after the last input
const FOLLOW_UP_FRAMES: u8 = 2;

pub struct FramePacingPlugin;

impl Plugin for FramePacingPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(winit_settings(false))
            .add_systems(Last, pace_frames);
    }
}

/// Redraw on input and every `wait` otherwise. Unfocused, raw mouse motion elsewhere on the
/// screen doesn't count as input (the cursor moving over a window still does).
fn winit_settings(busy: bool) -> WinitSettings {
    let wait = if busy { BUSY_WAIT } else { IDLE_WAIT };
    WinitSettings {
        focused_mode: UpdateMode::reactive(wait),
        unfocused_mode: UpdateMode::reactive_low_power(wait),
    }
}

/// Input that arrived this frame, in any window.
#[derive(SystemParam)]
struct InputActivity<'w, 's> {
    keys: MessageReader<'w, 's, KeyboardInput>,
    ime: MessageReader<'w, 's, Ime>,
    buttons: MessageReader<'w, 's, MouseButtonInput>,
    wheel: MessageReader<'w, 's, MouseWheel>,
    pinch: MessageReader<'w, 's, PinchGesture>,
    cursor: MessageReader<'w, 's, CursorMoved>,
    drops: MessageReader<'w, 's, FileDragAndDrop>,
    focus: MessageReader<'w, 's, WindowFocused>,
    resize: MessageReader<'w, 's, WindowResized>,
}

impl InputActivity<'_, '_> {
    fn any(&mut self) -> bool {
        // Read every reader (no short-circuit), so old input isn't seen again next frame
        [
            seen(&mut self.keys),
            seen(&mut self.ime),
            seen(&mut self.buttons),
            seen(&mut self.wheel),
            seen(&mut self.pinch),
            seen(&mut self.cursor),
            seen(&mut self.drops),
            seen(&mut self.focus),
            seen(&mut self.resize),
        ]
        .contains(&true)
    }
}

fn seen<M: Message>(reader: &mut MessageReader<M>) -> bool {
    let any = !reader.is_empty();
    reader.clear();
    any
}

/// Decides when the next frame comes; runs last, after every system has had its turn.
fn pace_frames(
    mut input: InputActivity,
    asset_server: Res<AssetServer>,
    sprites: Query<&Sprite>,
    mut settings: ResMut<WinitSettings>,
    mut follow_up: Local<u8>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    if input.any() {
        *follow_up = FOLLOW_UP_FRAMES;
    }
    if *follow_up > 0 {
        *follow_up -= 1;
        redraw.write(RequestRedraw);
    }

    let busy = take_task_pending()
        || sprites
            .iter()
            .any(|sprite| matches!(asset_server.load_state(&sprite.image), LoadState::Loading));
    let wanted = winit_settings(busy);
    if settings.focused_mode != wanted.focused_mode {
        *settings = wanted;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(settings: &WinitSettings) -> Duration {
        match settings.focused_mode {
            UpdateMode::Reactive { wait, .. } => wait,
            UpdateMode::Continuous => panic!("expected reactive updates"),
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .add_plugins(bevy::image::ImagePlugin::default())
            .add_message::<KeyboardInput>()
            .add_message::<Ime>()
            .add_message::<MouseButtonInput>()
            .add_message::<MouseWheel>()
            .add_message::<PinchGesture>()
            .add_message::<CursorMoved>()
            .add_message::<FileDragAndDrop>()
            .add_message::<WindowFocused>()
            .add_message::<WindowResized>()
            .add_message::<RequestRedraw>()
            .add_plugins(FramePacingPlugin);
        app
    }

    /// Redraws asked for since the cursor last looked
    fn redraws(app: &App, cursor: &mut bevy::ecs::message::MessageCursor<RequestRedraw>) -> usize {
        cursor
            .read(app.world().resource::<Messages<RequestRedraw>>())
            .count()
    }

    /// The pending-task flag is shared by the whole process: these tests take turns with it.
    /// (Other tests' tasks can only set it, so only "busy" is asserted.)
    static FLAG: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn test_pending_task_polls_faster() {
        let _turn = FLAG.lock().unwrap_or_else(|e| e.into_inner());
        bevy::tasks::IoTaskPool::get_or_init(bevy::tasks::TaskPool::new);
        let mut app = app();
        app.update();

        let (sender, receiver) = std::sync::mpsc::channel::<()>();
        let mut task = bevy::tasks::IoTaskPool::get().spawn(async move {
            // Blocks a pool thread until the test lets it finish
            let _ = receiver.recv();
        });
        assert!(crate::common::poll_task(&mut task).is_none());
        app.update();
        assert_eq!(wait(app.world().resource::<WinitSettings>()), BUSY_WAIT);

        sender.send(()).unwrap();
        futures_lite::future::block_on(task);
    }

    #[test]
    fn test_input_asks_for_follow_up_frames() {
        let _turn = FLAG.lock().unwrap_or_else(|e| e.into_inner());
        let mut app = app();
        let mut cursor = default();
        app.update();
        app.update();
        assert_eq!(redraws(&app, &mut cursor), 0);

        app.world_mut().write_message(MouseWheel {
            unit: bevy::input::mouse::MouseScrollUnit::Line,
            x: 0.0,
            y: 1.0,
            window: Entity::PLACEHOLDER,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(redraws(&app, &mut cursor), FOLLOW_UP_FRAMES as usize);
    }
}
