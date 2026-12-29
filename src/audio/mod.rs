pub mod engine;
pub mod events;
pub mod gapless;
pub mod playback;
pub mod queue;
pub mod restore_position;

pub use engine::AudioEngine;
pub use events::EngineEvent;
pub use playback::PlaybackController;
pub use queue::Queue;
pub use restore_position::{
    decide_seek, engine_can_seek, mpris_can_seek, pending_from_saved, persisted_position_ms,
    previous_action, relative_seek_target, restored_after_previous, PendingRestore, PreviousAction,
};

pub fn iterate_main_context() {
    let ctx = glib::MainContext::default();
    while ctx.pending() {
        let _ = ctx.iteration(false);
    }
}
