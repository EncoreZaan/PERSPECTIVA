//! Fingers and pens, told apart before egui sees them. egui turns the first touch into a mouse, whatever
//! it is: the palm that lands before the pen would then be the one that draws. Here
//!
//! - a pen leads as soon as it touches, and the hand that holds it is not heard;
//! - two fingers move the paper, and what the first one had begun is dropped, not clicked;
//! - two fingers tapped together undo, three do again, as in the drawing applications of an iPad;
//! - away from the drawings, a finger that slides up or down scrolls, whatever it landed on: a slider
//!   under it only moves when the finger goes sideways or has waited.
//!
//! Pens are known by the pressure they tell, which fingers do not.
//!
//! A trackpad is heard as egui does, but for an iPad: there, what it scrolls goes on by itself once let go
//! of, and a browser does not say it is one.

use egui::{
    Context, CursorIcon, Event, FullOutput, Modifiers, MouseWheelSource, MouseWheelUnit, Order, Plugin,
    PointerButton, Pos2, RawInput, Rect, TouchId, TouchPhase, Ui, Vec2,
};
use std::collections::{BTreeSet, VecDeque};
use std::time::Duration;

/// Longest a tap of several fingers lasts, seconds.
const TAP: f64 = 0.35;
/// How far a finger goes before it is more than a finger that landed, points.
const SLIP: f32 = 8.0;
/// How long a finger waits before what is under it is taken, seconds: as on an iPad.
const WAIT: f64 = 0.15;
/// Part of its speed a scroll let go of keeps after a second, that of an iPad.
const GLIDE: f64 = 0.135;

/// What fingers tapped together ask for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    Undo,
    Redo,
}

/// Two fingers moving a drawing: how much larger, how far, and around what.
#[derive(Clone, Copy)]
pub struct Pinch {
    pub zoom: f32,
    pub slide: Vec2,
    pub around: Pos2,
}

struct Finger {
    id: TouchId,
    from: Pos2,
}

/// Fingers that came together, as long as they may be a tap.
struct Tap {
    since: f64,
    most: usize,
}

/// What a finger alone is doing.
#[derive(Clone, Copy, Default, PartialEq)]
enum Lone {
    /// Nothing, or no more: another one came.
    #[default]
    Idle,
    /// It has landed, and may still scroll.
    Waits(f64),
    /// It works as the button of a mouse, last seen there.
    Holds(Pos2),
    Scrolls(Pos2),
}

#[derive(Default)]
pub struct Hands {
    pen: Option<TouchId>,
    fingers: Vec<Finger>,
    /// Touches that are not heard until they leave.
    palms: BTreeSet<TouchId>,
    tap: Option<Tap>,
    lone: Lone,
    /// The button was pressed in this frame: letting go of it waits for the next, which some widgets need.
    pressed: bool,
    later: Vec<Event>,
    /// Where the finger that scrolls was lately, and when.
    lately: VecDeque<(f64, Vec2)>,
    /// Speed of a scroll let go of, points a second.
    glide: Option<Vec2>,
    /// How much of the foot of the screen the keyboard covers, where the system tells it.
    covered: Option<f32>,
    /// The fingers together have left where they landed.
    moving: bool,
    now: f64,
    wish: Option<Wish>,
    /// Whether what leads, or led last, is a finger.
    finger: bool,
    pen_seen: bool,
    touched: bool,
    /// Whether what is under the pointer is written in. A browser only opens the keyboard of an iPad for
    /// a field that has it when the finger leaves.
    writes: bool,
    /// Where what leads went since the last frame, and how hard a pen pressed there.
    path: Vec<(Pos2, Option<f32>)>,
    /// Drawings shown at the last frame and at this one, where a finger works at once.
    sheets: [Vec<Rect>; 2],
}

impl Hands {
    /// Whether this screen has been touched, and not only pointed at.
    pub fn touched(&self) -> bool {
        self.touched
    }

    /// Whether a pen has been used here.
    pub fn has_pen(&self) -> bool {
        self.pen_seen
    }

    /// Whether nothing touches the screen.
    pub fn rests(&self) -> bool {
        self.fingers.is_empty() && self.pen.is_none()
    }

    /// Whether several fingers are down, which no tool answers to.
    pub fn gathered(&self) -> bool {
        self.fingers.len() > 1
    }

    /// Whether what works now is a finger, not a pen nor a mouse.
    pub fn by_finger(&self) -> bool {
        self.finger
    }

    /// Where the finger or the pen that leads went since the last frame; empty for a mouse.
    pub fn path(&self) -> &[(Pos2, Option<f32>)] {
        &self.path
    }

    pub fn wish(&mut self) -> Option<Wish> {
        self.wish.take()
    }

    fn button(at: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn scroll(by: Vec2, phase: TouchPhase, source: MouseWheelSource) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: by,
            phase,
            source,
            modifiers: Modifiers::NONE,
        }
    }

    /// Drops what the lone finger does without it being a click: egui takes for one only what stayed in
    /// place.
    fn drop_it(&mut self, out: &mut Vec<Event>) {
        match std::mem::take(&mut self.lone) {
            Lone::Holds(at) => out.extend([
                Event::PointerMoved(at + Vec2::splat(1000.0)),
                Event::PointerMoved(at),
                Self::button(at, false),
            ]),
            Lone::Scrolls(_) => out.push(Self::scroll(
                Vec2::ZERO,
                TouchPhase::End,
                MouseWheelSource::Trackpad,
            )),
            Lone::Idle | Lone::Waits(_) => {}
        }
    }

    fn press(&mut self, at: Pos2, out: &mut Vec<Event>) {
        self.lone = Lone::Holds(at);
        self.pressed = true;
        out.push(Self::button(at, true));
    }

    /// A pen has come down: the fingers there are those of the hand that holds it.
    fn take_pen(&mut self, id: TouchId, touch: &Event, out: &mut Vec<Event>) {
        self.drop_it(out);
        for f in std::mem::take(&mut self.fingers) {
            if f.id != id {
                self.palms.insert(f.id);
            }
            if let Event::Touch { device_id, .. } = touch {
                out.push(Event::Touch {
                    device_id: *device_id,
                    id: f.id,
                    phase: TouchPhase::Cancel,
                    pos: f.from,
                    force: None,
                });
            }
        }
        self.tap = None;
        self.pen = Some(id);
        (self.finger, self.pen_seen) = (false, true);
    }

    /// Hears a touch. `at_once` tells where a finger works without waiting to be known.
    fn hear(&mut self, event: Event, at_once: &dyn Fn(Pos2) -> bool, out: &mut Vec<Event>) {
        let Event::Touch {
            device_id,
            id,
            phase,
            pos,
            force,
        } = event
        else {
            return;
        };
        let over = matches!(phase, TouchPhase::End | TouchPhase::Cancel);
        if self.palms.contains(&id) {
            if over {
                self.palms.remove(&id);
            }
            return;
        }
        // An iPad tells a pressure for its pen only; Safari tells zero for a finger.
        let presses = force.is_some_and(|f| cfg!(target_os = "ios") || f > 0.0);
        if presses && !over && self.pen.is_none() && perspectiva_platform::pens_press() {
            self.take_pen(id, &event, out);
            if phase == TouchPhase::Move {
                // It was taken for a finger until it pressed: it begins now.
                out.push(Event::Touch {
                    device_id,
                    id,
                    phase: TouchPhase::Start,
                    pos,
                    force,
                });
            }
        }
        if self.pen == Some(id) {
            self.lead(phase, pos, force, event, out);
            if over && self.later.is_empty() {
                self.pen = None;
            }
            return;
        }
        match phase {
            TouchPhase::Start if self.pen.is_some() => {
                self.palms.insert(id);
            }
            TouchPhase::Start => {
                self.fingers.push(Finger { id, from: pos });
                out.push(event);
                if self.fingers.len() > 1 {
                    if let Some(t) = &mut self.tap {
                        t.most = t.most.max(self.fingers.len());
                    }
                    self.drop_it(out);
                    return;
                }
                self.finger = true;
                self.moving = false;
                self.tap = Some(Tap {
                    since: self.now,
                    most: 1,
                });
                self.path.push((pos, None));
                out.push(Event::PointerMoved(pos));
                if self.glide.take().is_some() {
                    // A finger put on what still scrolls holds it.
                    self.lone = Lone::Scrolls(pos);
                    self.lately.clear();
                    out.push(Self::scroll(
                        Vec2::ZERO,
                        TouchPhase::Start,
                        MouseWheelSource::Trackpad,
                    ));
                } else if at_once(pos) {
                    self.press(pos, out);
                } else {
                    self.lone = Lone::Waits(self.now);
                }
            }
            _ => {
                let Some(rank) = self.fingers.iter().position(|f| f.id == id) else {
                    return;
                };
                let slid = self.fingers.get(rank).map_or(Vec2::ZERO, |f| pos - f.from);
                self.slide(phase, pos, slid, event, out);
                if over && self.later.is_empty() {
                    self.fingers.remove(rank);
                    self.leave(phase, out);
                }
            }
        }
    }

    /// A pen moved, or left. It never waits nor scrolls: it points better than a finger.
    fn lead(&mut self, phase: TouchPhase, pos: Pos2, force: Option<f32>, event: Event, out: &mut Vec<Event>) {
        match phase {
            TouchPhase::Start | TouchPhase::Move => {
                out.push(event);
                self.path.push((pos, force));
                out.push(Event::PointerMoved(pos));
                if matches!(self.lone, Lone::Holds(_)) {
                    self.lone = Lone::Holds(pos);
                } else {
                    self.glide = None;
                    self.press(pos, out);
                }
            }
            TouchPhase::End if self.pressed => self.later.push(event),
            TouchPhase::End => {
                self.lone = Lone::Idle;
                out.extend([event, Self::button(pos, false), Event::PointerGone]);
            }
            TouchPhase::Cancel => {
                out.push(event);
                self.drop_it(out);
                out.push(Event::PointerGone);
            }
        }
    }

    /// A finger moved `slid` from where it landed, or left.
    fn slide(&mut self, phase: TouchPhase, pos: Pos2, slid: Vec2, event: Event, out: &mut Vec<Event>) {
        if slid.length() > SLIP {
            self.moving = true;
        }
        if self.moving {
            self.tap = None;
        }
        if phase == TouchPhase::Cancel {
            out.push(event);
            self.tap = None;
            self.drop_it(out);
            return;
        }
        let end = phase == TouchPhase::End;
        match self.lone {
            Lone::Waits(_) if end => {
                // A tap: it is known only now.
                self.press(pos, out);
            }
            Lone::Waits(_) if self.moving && slid.y.abs() > slid.x.abs() => {
                self.lone = Lone::Scrolls(pos);
                self.lately.clear();
                out.push(Self::scroll(
                    Vec2::ZERO,
                    TouchPhase::Start,
                    MouseWheelSource::Trackpad,
                ));
            }
            Lone::Waits(_) if self.moving => {
                self.press(pos - slid, out);
                self.lone = Lone::Holds(pos);
            }
            _ => {}
        }
        if end && self.pressed {
            self.later.push(event);
            return;
        }
        out.push(event);
        match self.lone {
            Lone::Holds(_) if end => {
                out.push(Self::button(pos, false));
                self.lone = Lone::Idle;
            }
            Lone::Holds(_) => {
                self.path.push((pos, None));
                out.push(Event::PointerMoved(pos));
                self.lone = Lone::Holds(pos);
            }
            Lone::Scrolls(from) => {
                let by = Vec2::new(0.0, pos.y - from.y);
                self.note(by);
                if !end {
                    out.push(Self::scroll(by, TouchPhase::Move, MouseWheelSource::Trackpad));
                    self.lone = Lone::Scrolls(pos);
                    return;
                }
                self.lone = Lone::Idle;
                if !self.let_go() {
                    out.push(Self::scroll(
                        Vec2::ZERO,
                        TouchPhase::End,
                        MouseWheelSource::Trackpad,
                    ));
                }
            }
            Lone::Idle | Lone::Waits(_) => {}
        }
    }

    /// A finger has left; the last one tells what they did together.
    fn leave(&mut self, phase: TouchPhase, out: &mut Vec<Event>) {
        if !self.fingers.is_empty() {
            return;
        }
        if self.glide.is_none() {
            out.push(Event::PointerGone);
        }
        let tap = self.tap.take().filter(|t| self.now - t.since < TAP);
        self.wish = match tap.map(|t| t.most) {
            Some(2) if phase == TouchPhase::End => Some(Wish::Undo),
            Some(3) if phase == TouchPhase::End => Some(Wish::Redo),
            _ => self.wish,
        };
    }

    fn note(&mut self, by: Vec2) {
        self.lately.push_back((self.now, by));
        while self.lately.front().is_some_and(|l| self.now - l.0 > 0.1) {
            self.lately.pop_front();
        }
    }

    /// What scrolled is let go of: whether it was fast enough to go on.
    fn let_go(&mut self) -> bool {
        self.note(Vec2::ZERO);
        let speed = self.lately.iter().fold(Vec2::ZERO, |all, l| all + l.1) / 0.1;
        let fast = speed.length() > 60.0;
        self.glide = fast.then_some(speed);
        fast
    }

    /// The trackpad of an iPad: hears whether it is let go of, and holds what goes on when it is used again.
    fn trackpad(&mut self, event: Event, out: &mut Vec<Event>) {
        if let Event::PointerButton { .. } | Event::Key { .. } | Event::Zoom(_) = &event {
            self.glide = None;
        }
        let Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta,
            phase,
            source: MouseWheelSource::Trackpad,
            ..
        } = &event
        else {
            out.push(event);
            return;
        };
        match phase {
            TouchPhase::Start => {
                self.glide = None;
                self.lately.clear();
            }
            TouchPhase::Move => self.note(*delta),
            TouchPhase::End if self.let_go() => return,
            TouchPhase::End | TouchPhase::Cancel => {}
        }
        out.push(event);
    }

    /// Goes on with what does not wait for a touch: a finger that stays, a scroll that was let go of.
    fn go_on(&mut self, since: f64, ctx: &Context, out: &mut Vec<Event>) {
        if let Lone::Waits(from) = self.lone
            && let Some(at) = self.fingers.first().map(|f| f.from)
        {
            if self.now - from >= WAIT || self.writes {
                self.press(at, out);
            } else {
                ctx.request_repaint_after(Duration::from_secs_f64(WAIT / 5.0));
            }
        }
        if let Some(speed) = self.glide {
            let slower: Vec2 = speed * GLIDE.powf(since) as f32;
            // How far it goes while slowing down.
            let by = (slower - speed) / GLIDE.ln() as f32;
            if slower.length() < 10.0 {
                self.glide = None;
                out.push(Self::scroll(
                    Vec2::ZERO,
                    TouchPhase::End,
                    MouseWheelSource::Momentum,
                ));
                if self.finger {
                    out.push(Event::PointerGone);
                }
            } else {
                self.glide = Some(slower);
                out.push(Self::scroll(by, TouchPhase::Move, MouseWheelSource::Momentum));
            }
            ctx.request_repaint();
        }
    }
}

impl Plugin for Hands {
    fn debug_name(&self) -> &'static str {
        "hands"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        self.path.clear();
        self.pressed = false;
        let before = self.now;
        self.now = input.time.unwrap_or(before + f64::from(input.predicted_dt));
        self.sheets.swap(0, 1);
        self.sheets[1].clear();
        let mut out = Vec::new();
        self.go_on((self.now - before).clamp(0.0, 0.1), ctx, &mut out);
        let heard = input.events.iter().any(|e| matches!(e, Event::Touch { .. }));
        if !heard && self.later.is_empty() {
            let pointed = |e: &Event| matches!(e, Event::PointerMoved(_) | Event::PointerButton { .. });
            if input.events.iter().any(pointed) {
                // A mouse, or the trackpad of a keyboard.
                self.finger = false;
            }
            for mut event in std::mem::take(&mut input.events) {
                if let Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    source: source @ MouseWheelSource::Unknown,
                    ..
                } = &mut event
                    && cfg!(target_arch = "wasm32")
                    && perspectiva_platform::is_touched()
                {
                    *source = MouseWheelSource::Trackpad;
                }
                if cfg!(target_os = "ios") {
                    self.trackpad(event, &mut out);
                } else {
                    out.push(event);
                }
            }
            if self.glide.is_some() {
                ctx.request_repaint();
            }
            input.events = out;
            return;
        }
        self.touched = true;
        let sheets = std::mem::take(&mut self.sheets[0]);
        let at_once = |p: Pos2| {
            let behind = |p| ctx.layer_id_at(p).is_none_or(|l| l.order == Order::Background);
            sheets.iter().any(|r| r.contains(p)) && behind(p)
        };
        let waiting = std::mem::take(&mut self.later);
        for event in waiting.into_iter().chain(std::mem::take(&mut input.events)) {
            match event {
                // What comes after a touch put off is put off too.
                Event::Touch { .. } if !self.later.is_empty() => self.later.push(event),
                Event::Touch { .. } => self.hear(event, &at_once, &mut out),
                // The mouse the first touch was turned into.
                Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone if heard => {}
                other => out.push(other),
            }
        }
        if !self.later.is_empty() || matches!(self.lone, Lone::Waits(_)) || self.glide.is_some() {
            ctx.request_repaint();
        }
        input.events = out;
    }

    fn output_hook(&mut self, _: &Context, output: &mut FullOutput) {
        let icon = output.platform_output.cursor_icon;
        self.writes = matches!(icon, CursorIcon::Text | CursorIcon::VerticalText);
    }
}

/// How much of the foot of the screen the keyboard of the system covers, points.
pub fn covered(ctx: &Context, height: f32) {
    ask(ctx, |h| h.covered = Some(height));
}

/// The lowest that can be seen over the keyboard of a tablet, when one writes there with a finger. Where
/// nothing tells how high it is, it covers the lower half of the screen.
pub fn clear_of_keyboard(ctx: &Context) -> Option<f32> {
    let foot = ctx.content_rect().bottom();
    let covered = ask(ctx, |h| h.covered.or(h.touched().then_some(foot / 2.0)))?;
    Some(foot.min(ctx.viewport_rect().bottom() - covered))
}

/// Two fingers on a trackpad, or a wheel, over a drawing: how far it slides, and how much larger. A wheel
/// only makes it larger; fingers slide it, and pinch to do so.
pub fn wheel(ui: &Ui) -> (Vec2, f32) {
    ui.input(|i| {
        let (scroll, pinch) = (i.smooth_scroll_delta(), i.zoom_delta());
        match i.scroll_source() {
            Some(MouseWheelSource::Trackpad | MouseWheelSource::Momentum) => (scroll, pinch),
            _ => (Vec2::ZERO, pinch * (scroll.y * 0.003).exp()),
        }
    })
}

/// Asks something of the hands on this screen, which are none where nobody added them.
pub fn ask<R: Default>(ctx: &Context, question: impl FnOnce(&mut Hands) -> R) -> R {
    ctx.plugin_opt::<Hands>()
        .map_or_else(R::default, |h| question(&mut h.lock()))
}

/// Several fingers on a drawing that takes up `sheet`. None when there are not two; they do not move it
/// until they have slid, so that a tap leaves it in place.
pub fn pinch(ui: &Ui, sheet: Rect) -> Option<Pinch> {
    let moving = ask(ui.ctx(), |h| {
        h.sheets[1].push(sheet);
        h.moving
    });
    let t = ui.input(|i| i.multi_touch())?;
    if !sheet.contains(t.center_pos) {
        return None;
    }
    let still = Pinch {
        zoom: 1.0,
        slide: Vec2::ZERO,
        around: t.center_pos,
    };
    Some(if moving {
        Pinch {
            zoom: t.zoom_delta,
            slide: t.translation_delta,
            ..still
        }
    } else {
        still
    })
}

/// At the foot of a panel that scrolls: brings what is being written out from under the keyboard of a
/// tablet, which covers the lower half of the screen without a word.
pub fn clear_keyboard(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if !ctx.egui_wants_keyboard_input() {
        return;
    }
    let Some(foot) = clear_of_keyboard(&ctx) else {
        return;
    };
    let hidden = ctx.content_rect().bottom() - foot;
    if hidden <= 0.0 {
        return;
    }
    ui.add_space(hidden);
    let written = ctx.memory(|m| m.focused()).and_then(|id| ctx.read_response(id));
    if let Some(r) = written.map(|r| r.rect).filter(|r| r.bottom() > foot)
        && ui.max_rect().x_range().contains(r.center().x)
    {
        ui.scroll_to_rect(r, Some(egui::Align::TOP));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Slides two fingers on a trackpad by `by` every frame for a tenth of a second, lets go, and tells
    /// how far it goes on.
    fn thrown(by: Vec2) -> (Vec2, usize) {
        let (ctx, mut hands) = (Context::default(), Hands::default());
        let mut out = Vec::new();
        let mut send = |h: &mut Hands, by, phase| {
            h.now += 1.0 / 60.0;
            h.trackpad(Hands::scroll(by, phase, MouseWheelSource::Trackpad), &mut out);
        };
        send(&mut hands, Vec2::ZERO, TouchPhase::Start);
        for _ in 0..8 {
            send(&mut hands, by, TouchPhase::Move);
        }
        send(&mut hands, Vec2::ZERO, TouchPhase::End);
        let mut after = Vec::new();
        let mut frames = 0;
        while hands.glide.is_some() && frames < 1000 {
            frames += 1;
            hands.go_on(1.0 / 60.0, &ctx, &mut after);
        }
        let went = after.iter().fold(Vec2::ZERO, |all, e| match e {
            Event::MouseWheel { delta, .. } => all + *delta,
            _ => all,
        });
        (went, frames)
    }

    #[test]
    fn what_a_trackpad_throws_goes_on_the_same_way_then_stops() {
        let (went, frames) = thrown(Vec2::new(3.0, -10.0));
        assert!(went.y < -50.0 && went.y > -1000.0, "{went:?}");
        assert!((went.x / went.y + 0.3).abs() < 0.01, "{went:?}");
        assert!((30..300).contains(&frames), "{frames}");
        // Laid down gently, it stays.
        assert_eq!(thrown(Vec2::new(0.0, 0.2)), (Vec2::ZERO, 0));
    }

    #[test]
    fn what_goes_on_is_held_by_the_next_gesture() {
        for next in [
            Hands::scroll(Vec2::ZERO, TouchPhase::Start, MouseWheelSource::Trackpad),
            Hands::button(Pos2::ZERO, true),
        ] {
            let mut hands = Hands {
                glide: Some(Vec2::new(0.0, 500.0)),
                ..Hands::default()
            };
            hands.trackpad(next, &mut Vec::new());
            assert!(hands.glide.is_none());
        }
    }
}
