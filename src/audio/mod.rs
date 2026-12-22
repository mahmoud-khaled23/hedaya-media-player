pub mod engine;
pub mod events;
pub mod gapless;
pub mod playback;
pub mod queue;

pub use engine::AudioEngine;
pub use events::EngineEvent;
pub use playback::PlaybackController;
pub use queue::Queue;

pub fn iterate_main_context() {
    let ctx = glib::MainContext::default();
    while ctx.pending() {
        let _ = ctx.iteration(false);
    }
}
