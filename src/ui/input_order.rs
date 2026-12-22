//! What was typed is in its field before anything acts on it (`BUG-47`).
//!
//! A frame hands the interface everything that has happened since the last one,
//! and the interface does not read it in the order it happened. The shortcuts
//! are looked for before anything is drawn, the note list with its `[Save]` is
//! drawn before the editor, and egui takes the focus from a field on Escape
//! before that field has read its text. So a letter and the Ctrl+S after it,
//! come in one frame, were answered the wrong way round: the note was written
//! without the letter, the editor closed over it, and the status bar said
//! "Saved". Ctrl+L locked the vault without it, and Ctrl+Q or another note
//! picked in the list saw nothing unsaved to ask about.
//!
//! At sixty frames a second nobody types that fast. On a busy machine, or one
//! without a graphics driver, where the processor draws the window, a frame lasts
//! long enough: it was found on such a Windows, where the last character of a note
//! was missing.
//!
//! So a frame holds typing, or one thing that acts on what was typed: a click, a
//! shortcut, Escape or Tab. Where the next one begins the input is cut, and the
//! rest waits for the next frame, which is asked for at once. The order is kept and
//! nothing is dropped. The cut after a Ctrl+N or a Tab is also what gives the first
//! letter typed next to the field it was meant for: a field has the focus from the
//! frame after the one that gave it.
//!
//! A click acts where it was made (`BUG-54`). egui answers for a whole frame from
//! where the pointer is at its end. A click on a note and the way on to `Settings`,
//! come in one frame, opened the settings; of two clicks only the second counted; and
//! text drawn over with the mouse was not selected. So the pointer goes on in the
//! next frame, and a button is let go in a frame of its own when the pointer moved
//! before it.
//!
//! egui also drops a click that took more than 0.8 seconds, and goes by the frames
//! again: one long frame between the two halves of a click was enough. That was seen
//! on a real Windows. [`let_clicks_take_their_time`] has a click count for as long as
//! the button is held, as every window of Windows does.

use crate::ui::main_window::is_shortcut;
use egui::{Event, Key, RawInput};
use zeroize::Zeroize;

/// The input that waits for its turn.
#[derive(Default)]
pub(crate) struct WaitingInput {
    /// What came after the cut.
    events: Vec<Event>,
    /// How many events the last frame was given and has not drawn. A minimised
    /// window runs `App::logic` alone, and eframe then puts the same events in
    /// front of the next frame's: what waits here belongs between the two.
    undrawn: usize,
    /// Whether something typed is among either.
    typing: bool,
}

/// What an event is to the ones beside it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    /// Is for the field with the focus: changes what is in it, moves its cursor,
    /// or copies from it.
    Types,
    /// Acts on what the fields hold, or moves the focus between them.
    Acts,
    Neither,
}

fn part(event: &Event) -> Part {
    match event {
        // Both halves of a click: a button acts when it is let go.
        Event::PointerButton { .. }
        | Event::AccessKitActionRequest(_)
        | Event::Key {
            key: Key::Escape | Key::Tab,
            pressed: true,
            ..
        } => Part::Acts,
        _ if is_shortcut(event) => Part::Acts,
        Event::Key {
            key:
                Key::ShiftLeft
                | Key::ShiftRight
                | Key::ControlLeft
                | Key::ControlRight
                | Key::AltLeft
                | Key::AltRight
                | Key::SuperLeft
                | Key::SuperRight,
            ..
        } => Part::Neither,
        Event::Key { pressed: true, .. }
        | Event::Text(_)
        | Event::Paste(_)
        | Event::Copy
        | Event::Cut
        | Event::Ime(_) => Part::Types,
        _ => Part::Neither,
    }
}

/// Whether something was typed among `events`.
fn types(events: &[Event]) -> bool {
    events.iter().any(|event| part(event) == Part::Types)
}

/// How many of `events` one frame may hold.
fn cut_at(events: &[Event]) -> usize {
    let mut typing = false;
    let mut moved = false;
    let mut act: Option<&Event> = None;
    // Whether the key that acted is still down.
    let mut held = false;
    for (i, event) in events.iter().enumerate() {
        let part = part(event);
        let waits = match (act, part) {
            // A drag ends where the pointer went, so that has to be drawn first.
            (None, Part::Acts) => typing || (moved && lets_go(event)),
            (None, _) => false,
            (Some(act), Part::Acts) => !(is_a_click(act, event) || (held && act == event)),
            (Some(_), Part::Types) => true,
            (Some(act), Part::Neither) => leaves(act, event),
        };
        if waits {
            // What a finger does comes right before what it makes the pointer do.
            let touches = events[..i]
                .iter()
                .rev()
                .take_while(|event| matches!(event, Event::Touch { .. }))
                .count();
            return i - touches;
        }
        match part {
            Part::Types => typing = true,
            Part::Acts => {
                act = Some(event);
                held = matches!(event, Event::Key { .. });
            }
            Part::Neither => {
                moved |= matches!(event, Event::PointerMoved(_));
                held &= !matches!(event, Event::Key { pressed: false, .. });
            }
        }
    }
    events.len()
}

/// Whether `event` is a button of the mouse being let go.
fn lets_go(event: &Event) -> bool {
    matches!(event, Event::PointerButton { pressed: false, .. })
}

/// Whether the button that went down in `before` is let go in `event`. The pointer
/// has not moved in between, or the frame would have ended there.
fn is_a_click(before: &Event, event: &Event) -> bool {
    match (before, event) {
        (
            Event::PointerButton {
                button: down,
                pressed: true,
                ..
            },
            Event::PointerButton {
                button: up,
                pressed: false,
                ..
            },
        ) => down == up,
        _ => false,
    }
}

/// Whether `event` would change where a button was pressed or let go in `before`, or
/// what was held down with it.
fn leaves(before: &Event, event: &Event) -> bool {
    match (before, event) {
        (Event::PointerButton { pos, .. }, Event::PointerMoved(to)) => to != pos,
        (Event::PointerButton { .. }, Event::ModifiersChanged(_)) => true,
        _ => false,
    }
}

/// Lets a click count however long the button was held, and however long the frames
/// in between took (`BUG-54`).
///
/// On a touch screen a finger held down for egui's 0.8 seconds opens the menu a right
/// click opens, so there the limit stays while the finger is down. Once that has
/// opened the menu, lifting the finger is not a click.
pub(crate) fn let_clicks_take_their_time(ctx: &egui::Context, input: &RawInput) {
    let (touched, too_long) = ctx.input(|i| (i.any_touches(), i.pointer.is_decidedly_dragging()));
    let touched = touched
        || input
            .events
            .iter()
            .any(|e| matches!(e, Event::Touch { .. }));
    let lifted = input.events.iter().any(lets_go);
    let limit = if touched && (too_long || !lifted) {
        egui::InputOptions::default().max_click_duration
    } else {
        f64::INFINITY
    };
    ctx.options_mut(|options| options.input_options.max_click_duration = limit);
}

/// Whether `event` only ends something: a key or a button let go, the pointer
/// leaving, the window losing its focus. Such an event is never thrown away, or
/// what it ends would stay held down.
pub(crate) fn only_ends_something(event: &Event) -> bool {
    matches!(
        event,
        Event::Key { pressed: false, .. }
            | Event::PointerButton { pressed: false, .. }
            | Event::PointerMoved(_)
            | Event::PointerGone
            | Event::ModifiersChanged(_)
            | Event::WindowFocused(_)
    )
}

impl WaitingInput {
    /// Puts what waited back where it belongs: behind what no frame has drawn
    /// yet, in front of what is new.
    pub(crate) fn put_back(&mut self, input: &mut RawInput) {
        let at = self.undrawn.min(input.events.len());
        drop(input.events.splice(at..at, self.events.drain(..)));
    }

    /// Leaves `input` what one frame may hold and keeps the rest.
    pub(crate) fn hold_the_rest(&mut self, input: &mut RawInput) {
        self.typing = types(&input.events);
        self.events = input.events.split_off(cut_at(&input.events));
        self.undrawn = input.events.len();
    }

    /// This frame draws what it was given. Asks for another when more waits.
    pub(crate) fn drawn(&mut self, ctx: &egui::Context) {
        self.undrawn = 0;
        self.typing = types(&self.events);
        if !self.events.is_empty() {
            ctx.request_repaint();
        }
    }

    /// Whether something typed is still on its way to its field. `App::logic` runs
    /// before the frame that draws it.
    pub(crate) fn has_typing(&self) -> bool {
        self.typing
    }

    /// SECURITY: what waits can be a piece of a password or of a note. Wiped with
    /// the buffers it was on its way to.
    pub(crate) fn forget(&mut self) {
        for event in &mut self.events {
            match event {
                Event::Text(text)
                | Event::Paste(text)
                | Event::Ime(egui::ImeEvent::Commit(text) | egui::ImeEvent::Preedit { text, .. }) =>
                {
                    text.zeroize();
                }
                _ => {}
            }
        }
        self.events.retain(only_ends_something);
        self.typing = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{ImeEvent, Modifiers, PointerButton, Pos2, TouchDeviceId, TouchId, TouchPhase};

    fn key(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }
    }

    fn button_at(x: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: Pos2::new(x, 41.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn button(pressed: bool) -> Event {
        button_at(100.0, pressed)
    }

    fn moved(x: f32) -> Event {
        Event::PointerMoved(Pos2::new(x, 41.0))
    }

    /// A finger, and what `egui-winit` makes the pointer do with it.
    fn finger(phase: TouchPhase, x: f32) -> Vec<Event> {
        let mut events = vec![Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(0),
            phase,
            pos: Pos2::new(x, 41.0),
            force: None,
        }];
        match phase {
            TouchPhase::Start => events.extend([moved(x), button_at(x, true)]),
            TouchPhase::Move => events.push(moved(x)),
            TouchPhase::End => events.extend([button_at(x, false), Event::PointerGone]),
            TouchPhase::Cancel => events.push(Event::PointerGone),
        }
        events
    }

    fn text(text: &str) -> Event {
        Event::Text(text.to_owned())
    }

    /// The frames `events` are drawn in when they all come at once.
    fn frames(events: Vec<Event>) -> Vec<Vec<Event>> {
        let ctx = egui::Context::default();
        let mut waiting = WaitingInput::default();
        let mut input = RawInput {
            events,
            ..Default::default()
        };
        let mut drawn = Vec::new();
        loop {
            waiting.put_back(&mut input);
            waiting.hold_the_rest(&mut input);
            waiting.drawn(&ctx);
            drawn.push(std::mem::take(&mut input.events));
            if waiting.events.is_empty() {
                return drawn;
            }
        }
    }

    #[test]
    fn a_frame_ends_where_typing_and_acting_meet() {
        let ctrl = Modifiers::CTRL;
        let none = Modifiers::NONE;
        let save = key(Key::S, ctrl, true);
        let let_go = key(Key::S, ctrl, false);
        for (what, events, lengths) in [
            ("nothing", vec![], vec![0]),
            ("typing alone", vec![text("a"), text("b")], vec![2]),
            (
                "a shortcut alone",
                vec![save.clone(), let_go.clone()],
                vec![2],
            ),
            ("a shortcut held down", vec![save.clone(); 40], vec![40]),
            (
                "a letter, then Ctrl+S",
                vec![
                    key(Key::Num0, none, true),
                    text("0"),
                    key(Key::Num0, none, false),
                    key(Key::ControlLeft, none, true),
                    Event::ModifiersChanged(ctrl),
                    save.clone(),
                    let_go,
                ],
                vec![5, 2],
            ),
            (
                "Ctrl+N, then a title",
                vec![key(Key::N, ctrl, true), text("t")],
                vec![1, 1],
            ),
            (
                "one field, Tab, the next field",
                vec![text("one"), key(Key::Tab, none, true), text("two")],
                vec![1, 1, 1],
            ),
            (
                "a letter, then Escape",
                vec![text("a"), key(Key::Escape, none, true)],
                vec![1, 1],
            ),
            (
                "a letter, then a click that began before it",
                vec![text("a"), button(false)],
                vec![1, 1],
            ),
            (
                "a click, then a letter",
                vec![button(true), button(false), text("a")],
                vec![2, 1],
            ),
            (
                "what else is for a field",
                vec![
                    Event::Paste("p".to_owned()),
                    Event::Copy,
                    Event::Cut,
                    Event::Ime(ImeEvent::Commit("\u{65E5}".to_owned())),
                    key(Key::Backspace, none, true),
                    key(Key::Enter, none, true),
                    key(Key::A, ctrl, true),
                    save,
                ],
                vec![7, 1],
            ),
            (
                "what neither types nor acts",
                vec![
                    Event::PointerMoved(Pos2::ZERO),
                    text("a"),
                    Event::WindowFocused(false),
                    Event::PointerGone,
                    button(true),
                ],
                vec![4, 1],
            ),
        ] {
            comes_in_frames(what, &events, &lengths);
        }
    }

    /// `events`, come all at once, are drawn in frames of `lengths`, in their order.
    fn comes_in_frames(what: &str, events: &[Event], lengths: &[usize]) {
        let drawn = frames(events.to_vec());
        assert_eq!(
            drawn.iter().map(Vec::len).collect::<Vec<_>>(),
            lengths,
            "{what}"
        );
        assert_eq!(drawn.concat(), events, "{what}: the order changed");
    }

    /// `BUG-54`: one thing that acts in a frame, and the pointer where it was done.
    #[test]
    fn a_frame_holds_one_click_and_the_pointer_stays_there() {
        let (down, up) = (|x| button_at(x, true), |x| button_at(x, false));
        let tab = |pressed| key(Key::Tab, Modifiers::NONE, pressed);
        let right = |pressed| Event::PointerButton {
            pos: Pos2::new(1.0, 41.0),
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        for (what, events, lengths) in [
            (
                "a click",
                vec![moved(0.0), moved(1.0), down(1.0), up(1.0)],
                vec![4],
            ),
            (
                "a click, and the pointer goes on",
                vec![moved(1.0), down(1.0), up(1.0), moved(2.0), moved(3.0)],
                vec![3, 2],
            ),
            (
                "a click, and the pointer is told to be where it is, or leaves",
                vec![
                    down(1.0),
                    moved(1.0),
                    up(1.0),
                    moved(1.0),
                    Event::PointerGone,
                ],
                vec![5],
            ),
            (
                "two clicks, and a double click",
                vec![
                    down(1.0),
                    up(1.0),
                    moved(9.0),
                    down(9.0),
                    up(9.0),
                    down(9.0),
                    up(9.0),
                ],
                vec![2, 3, 2],
            ),
            (
                "a drag",
                vec![
                    moved(1.0),
                    down(1.0),
                    moved(5.0),
                    moved(9.0),
                    up(9.0),
                    moved(20.0),
                ],
                vec![2, 2, 1, 1],
            ),
            (
                "Shift with a click",
                vec![
                    Event::ModifiersChanged(Modifiers::SHIFT),
                    down(1.0),
                    up(1.0),
                    Event::ModifiersChanged(Modifiers::NONE),
                ],
                vec![3, 1],
            ),
            (
                "two buttons",
                vec![down(1.0), right(true), up(1.0), right(false)],
                vec![1, 1, 1, 1],
            ),
            (
                "a click, then a shortcut",
                vec![down(1.0), up(1.0), key(Key::D, Modifiers::CTRL, true)],
                vec![2, 1],
            ),
            (
                "Tab pressed twice, then held down",
                vec![tab(true), tab(false), tab(true), tab(true), tab(true)],
                vec![2, 3],
            ),
        ] {
            comes_in_frames(what, &events, &lengths);
        }
    }

    /// …and what a finger does stays with what it makes the pointer do.
    #[test]
    fn a_frame_holds_one_tap_and_the_finger_stays_there() {
        use TouchPhase::{End, Move, Start};

        let tap = [finger(Start, 1.0), finger(End, 1.0)].concat();
        comes_in_frames("a tap", &tap, &[6]);
        let mut wipe = [(Start, 1.0), (Move, 5.0), (Move, 9.0), (End, 9.0)]
            .map(|(phase, x)| finger(phase, x))
            .concat();
        wipe.extend(tap);
        comes_in_frames("a finger that wipes, then a tap", &wipe, &[3, 4, 3, 6]);
    }

    /// `BUG-54`: how long the button of a mouse is down does not matter, and neither
    /// does how long a tap took to be drawn. A finger that stays down has egui's time.
    #[test]
    fn only_a_finger_that_stays_down_has_a_time_limit() {
        let ctx = egui::Context::default();
        let limit = |now: f64, events: Vec<Event>| {
            let input = RawInput {
                time: Some(now),
                events,
                ..Default::default()
            };
            let_clicks_take_their_time(&ctx, &input);
            let _ = crate::app::settled(ctx.run_ui(input, |_| {}));
            ctx.options(|options| options.input_options.max_click_duration)
        };
        let egui_s = egui::InputOptions::default().max_click_duration;
        assert!(egui_s.is_finite());
        for (what, now, events, wanted) in [
            ("nothing", 0.0, vec![], f64::INFINITY),
            (
                "the mouse",
                1.0,
                vec![moved(1.0), button(true)],
                f64::INFINITY,
            ),
            ("held down", 9.0, vec![], f64::INFINITY),
            ("let go", 10.0, vec![button(false)], f64::INFINITY),
            ("a finger", 20.0, finger(TouchPhase::Start, 1.0), egui_s),
            (
                "up at once",
                20.1,
                finger(TouchPhase::End, 1.0),
                f64::INFINITY,
            ),
            ("a finger", 30.0, finger(TouchPhase::Start, 1.0), egui_s),
            (
                "up, but drawn late",
                33.0,
                finger(TouchPhase::End, 1.0),
                f64::INFINITY,
            ),
            ("a finger", 40.0, finger(TouchPhase::Start, 1.0), egui_s),
            ("that stays", 40.5, vec![], egui_s),
            ("until its time is up", 41.0, vec![], egui_s),
            ("and stays", 42.0, vec![], egui_s),
            ("and goes up", 43.0, finger(TouchPhase::End, 1.0), egui_s),
            ("nothing", 44.0, vec![], f64::INFINITY),
        ] {
            let got = limit(now, events);
            assert!(
                (got.is_infinite() && wanted.is_infinite()) || (got - wanted).abs() < 1e-9,
                "{what} at {now}: {got}"
            );
        }
    }

    /// Every shortcut the window has waits for the text in front of it, on any
    /// layout: the key's position decides, as it does for the dispatcher.
    #[test]
    fn every_shortcut_waits_for_the_text_before_it() {
        for (names, what) in crate::ui::main_window::shortcuts() {
            let mut modifiers = Modifiers::NONE;
            let mut pressed = None;
            for name in names.split('+') {
                match name {
                    "Ctrl" => modifiers.ctrl = true,
                    "Shift" => modifiers.shift = true,
                    _ => pressed = Key::from_name(name),
                }
            }
            let physical = pressed.unwrap_or_else(|| panic!("no key is named in {names}"));
            modifiers.command = modifiers.ctrl;
            let event = Event::Key {
                key: if physical == Key::Escape {
                    physical
                } else {
                    Key::F20
                },
                physical_key: Some(physical),
                pressed: true,
                repeat: false,
                modifiers,
            };
            assert_eq!(part(&event), Part::Acts, "{names} ({what})");
        }
    }

    /// Whatever comes, in whatever portions, with frames in between that a
    /// minimised window does not draw: it all comes out once, in its order.
    #[test]
    fn nothing_is_lost_and_nothing_overtakes() {
        use rand::{rngs::StdRng, Rng, SeedableRng};

        let ctx = egui::Context::default();
        for seed in 0..200 {
            let mut rng = StdRng::seed_from_u64(seed);
            let mut waiting = WaitingInput::default();
            // What eframe keeps for the next frame when none was drawn.
            let mut kept = Vec::new();
            let mut came = Vec::new();
            let mut drawn: Vec<Event> = Vec::new();
            for step in 0..300 {
                let mut input = RawInput {
                    events: std::mem::take(&mut kept),
                    ..Default::default()
                };
                // The last steps bring nothing and draw what is left.
                let last = step >= 30;
                for i in 0..if last { 0 } else { rng.gen_range(0..5) } {
                    let x = f32::from(rng.gen_range(0..3u8));
                    let events = match rng.gen_range(0..6) {
                        0 => vec![text(&format!("{step}.{i}"))],
                        1 => vec![button_at(x, rng.gen_bool(0.5))],
                        2 => vec![key(Key::L, Modifiers::CTRL, rng.gen_bool(0.7))],
                        3 => finger(TouchPhase::Start, x),
                        4 => finger(TouchPhase::End, x),
                        _ => vec![moved(x)],
                    };
                    came.extend(events.clone());
                    input.events.extend(events);
                }
                waiting.put_back(&mut input);
                waiting.hold_the_rest(&mut input);
                assert_eq!(cut_at(&input.events), input.events.len());
                if last || rng.gen_bool(0.7) {
                    waiting.drawn(&ctx);
                    drawn.append(&mut input.events);
                } else {
                    kept = input.events;
                }
            }
            assert!(waiting.events.is_empty(), "seed {seed}");
            assert_eq!(drawn, came, "seed {seed}");
        }
    }

    /// SECURITY: a lock takes the text that waits, and leaves what lets go of a
    /// key or a button.
    #[test]
    fn a_lock_leaves_no_text_waiting() {
        let let_go = [button(false), key(Key::A, Modifiers::NONE, false)];
        let mut waiting = WaitingInput::default();
        let mut input = RawInput {
            events: vec![
                button(true),
                text("half a passw"),
                Event::Paste("ord".to_owned()),
                Event::Ime(ImeEvent::Commit("\u{65E5}".to_owned())),
                key(Key::A, Modifiers::NONE, true),
            ],
            ..Default::default()
        };
        input.events.extend(let_go.clone());
        waiting.hold_the_rest(&mut input);
        assert_eq!(input.events, [button(true)]);
        waiting.forget();
        assert_eq!(waiting.events, let_go);
    }
}
