//! The interface, the same on the desktop and in the browser. It shows a session and turns gestures
//! into changes of its document; it calculates no geometry.

mod app;
mod labels;
mod panels;
mod paper;
mod plan;
mod space;

pub use app::App;
