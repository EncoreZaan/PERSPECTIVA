//! Long work done beside the window, which goes on answering meanwhile. A browser gives a single thread:
//! there the window waits.

#[cfg(not(target_arch = "wasm32"))]
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::Duration;

/// What may be done beside the window.
#[cfg(not(target_arch = "wasm32"))]
pub trait Work<T>: FnOnce() -> T + Send + 'static {}
#[cfg(not(target_arch = "wasm32"))]
impl<T, F: FnOnce() -> T + Send + 'static> Work<T> for F {}
#[cfg(target_arch = "wasm32")]
pub trait Work<T>: FnOnce() -> T + 'static {}
#[cfg(target_arch = "wasm32")]
impl<T, F: FnOnce() -> T + 'static> Work<T> for F {}

/// Work begun, until what it gives is taken.
pub struct Aside<T> {
    #[cfg(not(target_arch = "wasm32"))]
    coming: Receiver<T>,
    #[cfg(target_arch = "wasm32")]
    done: Option<T>,
}

/// What there is of the work.
pub enum State<T> {
    // In a browser it is done as soon as it is begun.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    Working,
    Done(T),
    /// It stopped without giving anything.
    Lost,
}

impl<T: Send + 'static> Aside<T> {
    /// Begins it. The window is drawn again when it is done.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn begin(ctx: &egui::Context, work: impl Work<T>) -> Self {
        let (sender, coming) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let sent = sender.send(work());
            // Before the window is woken: were the work lost, it is to see that too.
            drop(sender);
            // No one waits for it any more when what was asked has changed.
            if sent.is_ok() {
                ctx.request_repaint();
            }
        });
        Self { coming }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn begin(_: &egui::Context, work: impl Work<T>) -> Self {
        Self { done: Some(work()) }
    }

    /// What it gave, waited for no longer than this.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn take(&self, wait: Duration) -> State<T> {
        match self.coming.recv_timeout(wait) {
            Ok(given) => State::Done(given),
            Err(RecvTimeoutError::Timeout) => State::Working,
            Err(RecvTimeoutError::Disconnected) => State::Lost,
        }
    }

    #[cfg(target_arch = "wasm32")]
    pub fn take(&mut self, _: Duration) -> State<T> {
        self.done.take().map_or(State::Lost, State::Done)
    }
}
