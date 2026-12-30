//! The keyboard, the trackpad and the mouse of an iPad, which `winit` 0.30 leaves out: it gives the text
//! typed in a field and takes a click for a finger, and says nothing of the arrows, the shortcuts, where
//! the pointer is, scrolling nor pinching. They are asked of the system here and given to egui as those
//! of a computer. A pencil held over the glass is a pointer too.
//!
//! No `unsafe` block: the macros of `objc2` declare to the system what it may call, and check the types.

use eframe::egui::{
    Context, Event, FullOutput, Key, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand, Plugin,
    PointerButton, Pos2, RawInput, TouchPhase, Vec2,
};
use objc2::rc::Retained;
use objc2::runtime::{NSObjectProtocol, ProtocolObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, extern_methods, sel};
use objc2_core_foundation::CGPoint;
use objc2_foundation::{NSData, NSSet, NSString};
use objc2_ui_kit::{
    UIApplication, UIEvent, UIEventButtonMask, UIGestureRecognizer, UIGestureRecognizerDelegate,
    UIGestureRecognizerState as State, UIHoverGestureRecognizer, UIKeyModifierFlags,
    UIKeyboardHIDUsage as Hid, UIPanGestureRecognizer, UIPasteboard, UIPinchGestureRecognizer, UIPress,
    UIPressesEvent, UIScrollTypeMask, UITouch, UITouchPhase, UITouchType, UIView, UIViewAutoresizing,
    UIViewController, UIWindowScene,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::time::Duration;

/// How long a key is held before it repeats, and how often it does then, seconds.
const REPEAT: (f64, f64) = (0.4, 0.05);

/// What the system has said and egui has not heard yet. All of it is on the main thread.
#[derive(Default)]
struct Said {
    ctx: Option<Context>,
    events: Vec<Event>,
    modifiers: Modifiers,
    /// Touches that are a pointer, named as `winit` does: by their address.
    pointers: BTreeSet<u64>,
    /// Whether the pointer is known to hover something.
    hovers: bool,
    /// The button of the last click.
    second: bool,
    /// Keys that are down and repeat, with when they last did.
    held: Option<(Key, f64)>,
    /// Whether the last scale of a pinch is known, and which.
    scale: f64,
}

thread_local! {
    static SAID: RefCell<Said> = RefCell::default();
    static DESK: RefCell<Option<(Retained<Desk>, Retained<UIView>)>> = const { RefCell::new(None) };
}

fn said<R>(f: impl FnOnce(&mut Said) -> R) -> R {
    SAID.with_borrow_mut(f)
}

impl Said {
    fn say(&mut self, event: Event) {
        self.events.push(event);
        if let Some(ctx) = &self.ctx {
            ctx.request_repaint();
        }
    }

    /// The pointer goes away when it has not moved for a while: a gesture brings it back.
    fn return_to(&mut self, p: CGPoint) {
        if !self.hovers {
            let at = self.at(p);
            self.say(Event::PointerMoved(at));
        }
    }

    fn at(&self, p: CGPoint) -> Pos2 {
        let zoom = self.ctx.as_ref().map_or(1.0, Context::zoom_factor);
        Pos2::new(p.x as f32, p.y as f32) / zoom
    }

    fn hold(&mut self, flags: UIKeyModifierFlags) {
        let command = flags.contains(UIKeyModifierFlags::Command);
        let modifiers = Modifiers {
            alt: flags.contains(UIKeyModifierFlags::Alternate),
            ctrl: flags.contains(UIKeyModifierFlags::Control),
            shift: flags.contains(UIKeyModifierFlags::Shift),
            mac_cmd: command,
            command,
        };
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            self.say(Event::ModifiersChanged(modifiers));
        }
    }

    fn wheel(&mut self, delta: Vec2, phase: TouchPhase, source: MouseWheelSource) {
        let zoom = self.ctx.as_ref().map_or(1.0, Context::zoom_factor);
        self.say(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: delta / zoom,
            phase,
            source,
            modifiers: self.modifiers,
        });
    }
}

/// Where the state of a gesture stands for egui.
fn phase(state: State) -> TouchPhase {
    match state {
        State::Began => TouchPhase::Start,
        State::Changed => TouchPhase::Move,
        State::Ended => TouchPhase::End,
        _ => TouchPhase::Cancel,
    }
}

/// The key of a computer that a key of the keyboard is.
fn named(code: Hid) -> Option<Key> {
    Some(match code {
        Hid::KeyboardLeftArrow => Key::ArrowLeft,
        Hid::KeyboardRightArrow => Key::ArrowRight,
        Hid::KeyboardUpArrow => Key::ArrowUp,
        Hid::KeyboardDownArrow => Key::ArrowDown,
        Hid::KeyboardEscape => Key::Escape,
        Hid::KeyboardTab => Key::Tab,
        Hid::KeyboardReturnOrEnter | Hid::KeypadEnter => Key::Enter,
        Hid::KeyboardDeleteOrBackspace => Key::Backspace,
        Hid::KeyboardDeleteForward => Key::Delete,
        Hid::KeyboardHome => Key::Home,
        Hid::KeyboardEnd => Key::End,
        Hid::KeyboardPageUp => Key::PageUp,
        Hid::KeyboardPageDown => Key::PageDown,
        Hid::KeyboardSpacebar => Key::Space,
        _ => return None,
    })
}

/// Which modifier a key is.
fn modifier(code: Hid) -> Option<UIKeyModifierFlags> {
    Some(match code {
        Hid::KeyboardLeftShift | Hid::KeyboardRightShift => UIKeyModifierFlags::Shift,
        Hid::KeyboardLeftControl | Hid::KeyboardRightControl => UIKeyModifierFlags::Control,
        Hid::KeyboardLeftAlt | Hid::KeyboardRightAlt => UIKeyModifierFlags::Alternate,
        Hid::KeyboardLeftGUI | Hid::KeyboardRightGUI => UIKeyModifierFlags::Command,
        _ => return None,
    })
}

/// What was copied, here or in another application.
fn pasted() -> Option<String> {
    let kind = NSString::from_str("public.utf8-plain-text");
    let value = UIPasteboard::generalPasteboard().valueForPasteboardType(&kind)?;
    let text = value.downcast::<NSString>().ok()?.to_string();
    (!text.is_empty()).then(|| text.replace("\r\n", "\n"))
}

fn copy(text: &str) {
    let kind = NSString::from_str("public.utf8-plain-text");
    let data = NSData::with_bytes(text.as_bytes());
    UIPasteboard::generalPasteboard().setData_forPasteboardType(&data, &kind);
}

/// The gestures of the system, which tell a [`Desk`]. `addTarget:action:` keeps no hold of who it tells:
/// the desk stays as long as the window.
macro_rules! gesture {
    ($name:ident, $kind:ty) => {
        define_class!(
            #[unsafe(super($kind))]
            #[thread_kind = MainThreadOnly]
            struct $name;

            unsafe impl NSObjectProtocol for $name {}
        );

        impl $name {
            extern_methods!(
                #[unsafe(method(new))]
                #[unsafe(method_family = new)]
                fn new(mtm: MainThreadMarker) -> Retained<Self>;

                #[unsafe(method(addTarget:action:))]
                #[unsafe(method_family = none)]
                fn tell(&self, desk: &Desk, action: Sel);
            );
        }
    };
}
gesture!(Hover, UIHoverGestureRecognizer);
gesture!(Slide, UIPanGestureRecognizer);
gesture!(Pinch, UIPinchGestureRecognizer);

define_class!(
    /// What holds the view of `winit`: keys nobody took come up to it.
    #[unsafe(super(UIViewController))]
    #[thread_kind = MainThreadOnly]
    struct Desk;

    impl Desk {
        #[unsafe(method(canBecomeFirstResponder))]
        fn can_become_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(pressesBegan:withEvent:))]
        fn presses_began(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            self.press(presses, true);
            if let Some(next) = self.nextResponder() {
                next.pressesBegan_withEvent(presses, event);
            }
        }

        #[unsafe(method(pressesEnded:withEvent:))]
        fn presses_ended(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            self.press(presses, false);
            if let Some(next) = self.nextResponder() {
                next.pressesEnded_withEvent(presses, event);
            }
        }

        #[unsafe(method(pressesCancelled:withEvent:))]
        fn presses_cancelled(&self, presses: &NSSet<UIPress>, event: Option<&UIPressesEvent>) {
            self.press(presses, false);
            if let Some(next) = self.nextResponder() {
                next.pressesCancelled_withEvent(presses, event);
            }
        }

        #[unsafe(method(hovered:))]
        fn hovered(&self, g: &UIHoverGestureRecognizer) {
            let place = g.locationInView(g.view().as_deref());
            said(|s| {
                s.hold(g.modifierFlags());
                if !s.pointers.is_empty() {
                    // It is clicking: the touch tells where.
                    return;
                }
                s.hovers = matches!(g.state(), State::Began | State::Changed);
                let at = s.at(place);
                s.say(if s.hovers { Event::PointerMoved(at) } else { Event::PointerGone });
            });
        }

        #[unsafe(method(slid:))]
        fn slid(&self, g: &UIPanGestureRecognizer) {
            let view = g.view();
            let (place, by) = (g.locationInView(view.as_deref()), g.translationInView(view.as_deref()));
            g.setTranslation_inView(CGPoint { x: 0.0, y: 0.0 }, view.as_deref());
            let wheel = g.allowedScrollTypesMask() == UIScrollTypeMask::Discrete;
            let source = if wheel { MouseWheelSource::Wheel } else { MouseWheelSource::Trackpad };
            said(|s| {
                s.hold(g.modifierFlags());
                if g.state() == State::Began {
                    // The place moves with what is slid, though the pointer does not.
                    s.return_to(CGPoint { x: place.x - by.x, y: place.y - by.y });
                }
                let by = Vec2::new(by.x as f32, by.y as f32);
                // egui moves nothing by the messages that begin and end, which carry some of the way here.
                let phase = phase(g.state());
                if phase == TouchPhase::Start {
                    s.wheel(Vec2::ZERO, phase, source);
                }
                if phase != TouchPhase::Cancel && by != Vec2::ZERO {
                    s.wheel(by, TouchPhase::Move, source);
                }
                if matches!(phase, TouchPhase::End | TouchPhase::Cancel) {
                    s.wheel(Vec2::ZERO, phase, source);
                }
            });
        }

        #[unsafe(method(pinched:))]
        fn pinched(&self, g: &UIPinchGestureRecognizer) {
            let place = g.locationInView(g.view().as_deref());
            said(|s| match g.state() {
                State::Began => {
                    s.scale = g.scale();
                    s.return_to(place);
                }
                State::Changed if s.scale > 0.0 => {
                    let by = g.scale() / s.scale;
                    s.scale = g.scale();
                    s.say(Event::Zoom(by as f32));
                }
                _ => {}
            });
        }
    }

    unsafe impl NSObjectProtocol for Desk {}

    unsafe impl UIGestureRecognizerDelegate for Desk {
        #[unsafe(method(gestureRecognizer:shouldRecognizeSimultaneouslyWithGestureRecognizer:))]
        fn together(&self, _: &UIGestureRecognizer, _: &UIGestureRecognizer) -> bool {
            true
        }

        #[unsafe(method(gestureRecognizer:shouldReceiveEvent:))]
        fn receives_event(&self, _: &UIGestureRecognizer, event: &UIEvent) -> bool {
            let second = event.buttonMask().contains(UIEventButtonMask::Secondary);
            said(|s| s.second = second);
            true
        }

        /// Fingers and pens are for `winit`; this only notes which touches are clicks. A pointer that
        /// hovers is told as a touch too, of another phase.
        #[unsafe(method(gestureRecognizer:shouldReceiveTouch:))]
        fn receives_touch(&self, g: &UIGestureRecognizer, touch: &UITouch) -> bool {
            if touch.phase() == UITouchPhase::Began {
                let id = std::ptr::from_ref(touch) as u64;
                let click = touch.r#type() == UITouchType::IndirectPointer;
                said(|s| if click { s.pointers.insert(id) } else { s.pointers.remove(&id) });
            }
            g.downcast_ref::<UIHoverGestureRecognizer>().is_some()
        }
    }
);

impl Desk {
    extern_methods!(
        #[unsafe(method(new))]
        #[unsafe(method_family = new)]
        fn new(mtm: MainThreadMarker) -> Retained<Self>;
    );

    fn press(&self, presses: &NSSet<UIPress>, down: bool) {
        // In a field, the system gives the text and the keys that change it, repeated as set.
        let writes = !self.isFirstResponder();
        for press in presses {
            let Some(key) = press.key(self.mtm()) else {
                continue;
            };
            let (code, mut flags) = (key.keyCode(), key.modifierFlags());
            if let Some(m) = modifier(code) {
                flags.set(m, down);
                said(|s| s.hold(flags));
                continue;
            }
            // By what is written on it: on a French keyboard, Z is where W is on others.
            let letter = key.charactersIgnoringModifiers().to_string().to_uppercase();
            let Some(name) = named(code).or_else(|| Key::from_name(&letter)) else {
                continue;
            };
            if writes && matches!(name, Key::Enter | Key::Backspace) {
                continue;
            }
            // Not all keyboards of an iPad have the key.
            let command = flags.contains(UIKeyModifierFlags::Command);
            let name = if command && name == Key::Period {
                Key::Escape
            } else {
                name
            };
            let paste = if command && down && name == Key::V {
                pasted()
            } else {
                None
            };
            said(|s| {
                s.hold(flags);
                if down && command {
                    match (name, paste) {
                        (Key::C, _) => return s.say(Event::Copy),
                        (Key::X, _) => return s.say(Event::Cut),
                        (Key::V, Some(text)) => return s.say(Event::Paste(text)),
                        _ => {}
                    }
                }
                let modifiers = if name == Key::Escape {
                    Modifiers::NONE
                } else {
                    s.modifiers
                };
                let repeats = matches!(
                    name,
                    Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Delete
                );
                s.held = (down && repeats).then_some((name, f64::INFINITY));
                s.say(Event::Key {
                    key: name,
                    physical_key: None,
                    pressed: down,
                    repeat: false,
                    modifiers,
                });
            });
        }
    }

    /// Puts itself between the window and what `winit` shows in it. None until there is a window.
    fn set(mtm: MainThreadMarker) -> Option<(Retained<Self>, Retained<UIView>)> {
        let scenes = UIApplication::sharedApplication(mtm).connectedScenes();
        let windows = scenes.iter().filter_map(|s| s.downcast::<UIWindowScene>().ok());
        let (window, shown) = windows.flat_map(|s| s.windows().to_vec()).find_map(|w| {
            let shown = w.rootViewController()?;
            (shown.class().name().to_bytes() == b"WinitUIViewController").then_some((w, shown))
        })?;
        let (desk, view) = (Self::new(mtm), shown.view()?);
        let under = desk.view()?;
        window.setRootViewController(Some(&desk));
        desk.addChildViewController(&shown);
        view.setFrame(under.bounds());
        view.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
        under.addSubview(&view);
        shown.didMoveToParentViewController(Some(&desk));

        let delegate = ProtocolObject::from_ref(&*desk);
        let hover = Hover::new(mtm);
        hover.tell(&desk, sel!(hovered:));
        hover.setCancelsTouchesInView(false);
        hover.setDelegate(Some(delegate));
        view.addGestureRecognizer(&hover);
        for kind in [UIScrollTypeMask::Continuous, UIScrollTypeMask::Discrete] {
            let slide = Slide::new(mtm);
            slide.setAllowedScrollTypesMask(kind);
            slide.tell(&desk, sel!(slid:));
            slide.setDelegate(Some(delegate));
            view.addGestureRecognizer(&slide);
        }
        let pinch = Pinch::new(mtm);
        pinch.tell(&desk, sel!(pinched:));
        pinch.setDelegate(Some(delegate));
        view.addGestureRecognizer(&pinch);
        Some((desk, view))
    }
}

/// Gives egui what the desk has heard. To be added before the interface, which tells fingers from the rest.
pub struct Hears;

impl Hears {
    /// The touches that are clicks become those of a mouse, and what egui had made of them is dropped.
    fn clicks(events: Vec<Event>) -> Vec<Event> {
        said(|s| {
            let mut out = Vec::with_capacity(events.len());
            let mut mine = false;
            for event in events {
                match event {
                    Event::Touch { id, phase, pos, .. } if s.pointers.contains(&id.0) => {
                        mine = true;
                        out.push(Event::PointerMoved(pos));
                        let pressed = phase == TouchPhase::Start;
                        if phase == TouchPhase::Move {
                            continue;
                        }
                        if !pressed {
                            s.pointers.remove(&id.0);
                        }
                        let button = if s.second {
                            PointerButton::Secondary
                        } else {
                            PointerButton::Primary
                        };
                        out.push(Event::PointerButton {
                            pos,
                            button,
                            pressed,
                            modifiers: s.modifiers,
                        });
                    }
                    Event::Touch { .. } => {
                        mine = false;
                        out.push(event);
                    }
                    Event::PointerMoved(_) | Event::PointerButton { .. } | Event::PointerGone if mine => {}
                    other => out.push(other),
                }
            }
            out
        })
    }

    /// Keys held down go on.
    fn repeat(ctx: &Context, now: f64, out: &mut Vec<Event>) {
        said(|s| {
            let Some((key, next)) = s.held else {
                return;
            };
            let next = if next == f64::INFINITY {
                now + REPEAT.0
            } else {
                next
            };
            let due = now >= next;
            if due {
                out.push(Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: true,
                    modifiers: s.modifiers,
                });
            }
            let next = if due { now + REPEAT.1 } else { next };
            s.held = Some((key, next));
            ctx.request_repaint_after(Duration::from_secs_f64((next - now).max(0.0)));
        });
    }
}

impl Plugin for Hears {
    fn debug_name(&self) -> &'static str {
        "desk"
    }

    fn input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let set = DESK.with_borrow(Clone::clone);
        let desk = set.or_else(|| {
            said(|s| s.ctx = Some(ctx.clone()));
            let desk = Desk::set(mtm);
            DESK.set(desk.clone());
            desk
        });
        if let Some((desk, view)) = desk {
            // Keys go to who answers first: the field being written in, else the desk. Not while a window
            // of the system is open over it.
            let free = !view.isFirstResponder() && !desk.isFirstResponder();
            if free && desk.presentedViewController().is_none() {
                desk.becomeFirstResponder();
            }
            let covered = view.bounds().size.height - view.keyboardLayoutGuide().layoutFrame().origin.y;
            perspectiva_ui::covered(ctx, covered as f32 / ctx.zoom_factor());
        }
        if !input.focused {
            // It will not be told of the keys let go of elsewhere.
            said(|s| {
                s.held = None;
                s.hold(UIKeyModifierFlags::empty());
            });
        }
        let mut out = said(|s| std::mem::take(&mut s.events));
        Self::repeat(ctx, input.time.unwrap_or_default(), &mut out);
        out.extend(Self::clicks(std::mem::take(&mut input.events)));
        input.events = out;
    }

    fn output_hook(&mut self, _: &Context, output: &mut FullOutput) {
        for command in &output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                copy(text);
            }
        }
    }
}
