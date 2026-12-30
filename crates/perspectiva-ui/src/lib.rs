//! The interface, the same on the desktop and in the browser. It shows a session and turns gestures
//! into changes of its document; it calculates no geometry.

mod app;
mod aside;
mod hands;
mod labels;
mod layers;
mod panels;
mod paper;
mod plan;
mod space;
mod strokes;
mod tools;
mod walk;

pub use app::App;
pub use hands::covered;
