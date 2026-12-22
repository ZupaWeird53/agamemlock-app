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
//! At sixty frames a second nobody types that fast. A frame that lays a long
//! note out again, or one drawn by the processor because the graphics driver is
//! not there, is long enough: it was found on a Windows Server without one, where
//! the last character of a note was missing.
//!
//! So a frame holds typing, or something that acts on what was typed, and never
//! one after the other. At the first change from one to the other the input is
//! cut, and the rest waits for the next frame, which is asked for at once. The
//! order is kept and nothing is dropped. The same cut the other way round is what
//! gives the first letter typed after Ctrl+N or Tab to the field it was meant for:
//! a field has the focus from the frame after the one that gave it.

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
        Event::PointerButton { .. } | Event::AccessKitActionRequest(_) => Part::Acts,
        Event::Key {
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

/// How many of `events` one frame may hold.
fn cut_at(events: &[Event]) -> usize {
    let mut first = Part::Neither;
    for (i, event) in events.iter().enumerate() {
        match (first, part(event)) {
            (_, Part::Neither) => {}
            (Part::Neither, now) => first = now,
            (before, now) if before != now => return i,
            _ => {}
        }
    }
    events.len()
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
        self.events = input.events.split_off(cut_at(&input.events));
        self.undrawn = input.events.len();
    }

    /// This frame draws what it was given. Asks for another when more waits.
    pub(crate) fn drawn(&mut self, ctx: &egui::Context) {
        self.undrawn = 0;
        if !self.events.is_empty() {
            ctx.request_repaint();
        }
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{ImeEvent, Modifiers, PointerButton, Pos2};

    fn key(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat: false,
            modifiers,
        }
    }

    fn button(pressed: bool) -> Event {
        Event::PointerButton {
            pos: Pos2::new(100.0, 41.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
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
            let drawn = frames(events.clone());
            assert_eq!(
                drawn.iter().map(Vec::len).collect::<Vec<_>>(),
                lengths,
                "{what}"
            );
            assert_eq!(drawn.concat(), events, "{what}: the order changed");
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
            for step in 0..60 {
                let mut input = RawInput {
                    events: std::mem::take(&mut kept),
                    ..Default::default()
                };
                // The last steps bring nothing and draw what is left.
                let last = step >= 30;
                for i in 0..if last { 0 } else { rng.gen_range(0..5) } {
                    let event = match rng.gen_range(0..4) {
                        0 => text(&format!("{step}.{i}")),
                        1 => button(rng.gen_bool(0.5)),
                        2 => key(Key::L, Modifiers::CTRL, true),
                        _ => Event::PointerMoved(Pos2::new(f32::from(rng.gen_range(0..99u8)), 0.0)),
                    };
                    came.push(event.clone());
                    input.events.push(event);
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
