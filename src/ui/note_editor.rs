//! Right panel: note content viewer / editor.
//!
//! Notes are read-only by default. `Edit` (or Ctrl+E) enables editing.
//! `Save` (or Ctrl+S) triggers atomic vault rewrite. A character counter
//! in the bottom-right shows `N / MAX_CONTENT_LEN` and turns red at the limit.
//!
//! **The limit refuses input; it never removes what is already in the note.**
//! Every route text can take into `app.edit_buffer` is capped before the write
//! rather than trimmed after it: the widget is given
//! [`egui::TextEdit::char_limit`], which caps a keystroke, a Ctrl+V, an IME
//! commit, a Tab and a newline inside `insert_text_at`, and the editor's own
//! paste goes through [`splice_within_limit`]. See [`render_edit_mode`] for the
//! defect that made this necessary.
//!
//! Both modes accept a selection and a right-click menu: view mode offers Copy,
//! edit mode Copy and Paste. Every copy goes through egui's own copy channel,
//! the same one Ctrl+C uses, so `App::ui` sees it and arms the 30-second
//! clipboard auto-clear in `security::clipboard`.
//!
//! Two things about that menu are not obvious and both have their own note
//! below: the selection it copies is snapped *before* the right-click reaches
//! egui (see [`snap_context_menu_selection`]), and Ctrl+C / Ctrl+V are
//! dispatched here on the physical key position as a fallback, for the case
//! egui does not recognise them itself (see [`handle_clipboard_shortcuts`]).

use std::ops::Range;

use eframe::egui;
use egui::{Color32, RichText, Vec2};

use crate::notes::model::MAX_CONTENT_LEN;
use crate::ui::theme;

/// Height reserved at the bottom of the panel for the character counter.
///
/// Sized for the 11 px counter in the 414 px window: enough that the counter is
/// never clipped, small enough that it takes nothing extra from the editor.
const COUNTER_H: f32 = 18.0;
/// Font size of the character counter.
const COUNTER_FONT: f32 = 11.0;
/// Space between the bottom of the counter's line and the bottom of the panel.
const COUNTER_BOTTOM_GAP: f32 = 4.0;
/// Font size of the note's own text, in read and in edit mode (D11).
///
/// 14.5 px: half a pixel under the 15 px `TextStyle::Body` the editor used to
/// inherit from the global style. Set on the two `TextEdit`s themselves rather
/// than by changing `TextStyle::Body`, because that style is also what every
/// other default-sized label in the application is drawn in, and nothing else
/// was to change size. [`visible_rows`] measures rows in this font, so the
/// editor's height in rows follows it.
pub(crate) const NOTE_FONT: f32 = 14.5;

/// How many rows of text fit in `height`, at the editor's own row height.
///
/// The `TextEdit` is given exactly this many rows as its *desired* size, so it
/// fills the panel for a short note and grows past it — bringing the scrollbar
/// with it — only once the note is genuinely longer than the panel.
///
/// BUG FIX: this was a hard-coded `desired_rows(20)`. Twenty rows at the body
/// text size is taller than the editor panel in a 414 px window, so the
/// `TextEdit` always overflowed its own scroll area and the scrollbar was
/// permanent — on an empty note as much as on a full one. Deriving it from the
/// height available means the bar appears exactly when there is something to
/// scroll.
///
/// At least one row: a panel too short to hold a line of text still needs a
/// `TextEdit` that can be clicked into.
fn visible_rows(ui: &egui::Ui, height: f32) -> usize {
    let row_h = ui.fonts_mut(|f| f.row_height(&note_font()));
    if row_h <= 0.0 {
        return 1;
    }
    // `TextEdit` adds its own vertical margin around the text, which comes out
    // of the same height.
    let text_h = height - ui.spacing().item_spacing.y - TEXT_EDIT_V_MARGIN;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let rows = (text_h / row_h).floor().max(1.0) as usize;
    rows
}

/// The font of the note's text: [`NOTE_FONT`], proportional.
fn note_font() -> egui::FontId {
    egui::FontId::proportional(NOTE_FONT)
}

/// `TextEdit`'s default vertical margin, both sides.
const TEXT_EDIT_V_MARGIN: f32 = 8.0;

/// Widget id of the editor's `TextEdit`, **for the note that is open, in the
/// edit session that is open**.
///
/// Keyed by two things, neither of them optional.
///
/// *The selected note.* egui stores a `TextEdit`'s state — the cursor, the
/// visible offset and the *undo history* — against its widget id, so a single
/// fixed id gave every note one shared undo stack: opening note B and pressing
/// Ctrl+Z (or the titlebar's undo button) replayed edits made to note A, into B.
/// Since the buffer is rebound on every switch, what came back was text from one
/// note applied to another.
///
/// *The edit session.* [`crate::app::App::edit_session_generation`] counts
/// entries into edit mode, so leaving edit mode and coming back — which is what
/// a save and a reopen are — addresses a widget egui has never seen and starts
/// it with an empty history. Without it the undo stack survived the save: a
/// user who reopened a note and pressed Ctrl+Z had the previous session's edits
/// taken back out from under them.
///
/// With no note selected the id is still well-defined, so the paste and copy
/// helpers can be called unconditionally.
fn editor_id(app: &crate::app::App) -> egui::Id {
    egui::Id::new((
        "note_editor_text",
        app.selected_note_id,
        app.edit_session_generation,
    ))
}

// ── Single-level undo / redo ─────────────────────────────────────────────────

/// How long the buffer has to sit still before the next keystroke starts a new
/// undo point.
///
/// One second, which is what egui's own `Undoer` uses for `stable_time`: the
/// editor's grouping was that before this module took the history over, and
/// keeping the number means the boundary a user has learned does not move under
/// them. The rule it implements is the one the contract asks for — contiguous
/// typing since the last non-typing event is one action — with "contiguous"
/// meaning "with no second-long pause in it".
const TYPING_GROUP_IDLE: f64 = 1.0;

/// One remembered state of the editor: the text, and where the caret was in it.
///
/// SECURITY: `text` is note plaintext, so the whole struct is zeroized on drop
/// as well as by [`crate::app::App::zeroize_secrets`]. The cursor is a pair of
/// character offsets and is skipped — it is not a secret, and it is not a
/// `Zeroize` type.
#[derive(Clone, Default, zeroize::Zeroize, zeroize::ZeroizeOnDrop)]
pub(crate) struct EditSnapshot {
    text: String,
    #[zeroize(skip)]
    cursor: Option<(usize, usize)>,
}

/// The note editor's undo history: exactly one step back, and one step forward.
///
/// ## Why there is one at all
///
/// egui's `TextEdit` builds its own history — a `crate::util::undoer::Undoer`
/// behind the widget's id, fed a snapshot of the buffer on every frame the
/// widget has focus — and this editor used to drive that and nothing else. It
/// is a *multi-level* history: `Settings::max_undos` is 100, so Ctrl+Z could be
/// held down and walk a note back through a hundred granules.
///
/// The contract this type implements is one granule in each direction and no
/// more. egui's `Undoer` cannot be configured into that shape: setting
/// `max_undos` to 1 does not give a one-deep history, it gives *no* history,
/// because `add_undo` pushes the new point and only then trims from the front —
/// so committing a granule discards the state it was supposed to be undoable
/// to, and `has_undo` goes false. `max_undos: 2` is closer and still not the
/// contract: with a granule committed and more typing on top of it, the buffer
/// is two steps from the oldest point and two Ctrl+Zs walk back to it.
///
/// Nothing in egui's public API can trim the stack either — `TextEditState`
/// exposes `undoer`, `set_undoer` and `clear_undoer`, and `Undoer` exposes no
/// way to read or drop individual points. So the editor keeps its own history,
/// takes the keystrokes out of the queue before the widget sees them (see
/// [`intercept_history_keys`]), and clears egui's undoer each frame so there is
/// no second history to disagree with this one.
///
/// SECURITY: clearing egui's undoer is worth having on its own. It was holding
/// up to a hundred copies of the decrypted note in egui's memory, none of them
/// reachable to wipe on lock. This holds at most two, and both are zeroized.
///
/// ## What counts as one action
///
/// * A **bulk** change — a paste, a cut, select-all-and-delete, anything that
///   is not one character — is one action on its own, and it closes the group,
///   so whatever comes next starts a new undo point.
/// * **Typing** — a single character inserted or deleted at one place — extends
///   the action in progress, until the buffer has been still for
///   [`TYPING_GROUP_IDLE`].
///
/// So "type a sentence, pause, type another" is two actions and Ctrl+Z takes
/// back the second; "select all, delete" is one and Ctrl+Z puts it all back.
#[derive(Default)]
pub(crate) struct EditHistory {
    /// The editor as it was before the action in progress, or the last one
    /// completed. `None` means there is nothing to undo.
    undo: Option<EditSnapshot>,
    /// The editor as it was before the undo that produced the state on screen.
    /// `None` means there is nothing to redo; set only by [`Self::undo`].
    redo: Option<EditSnapshot>,
    /// The buffer as this type last saw it. `None` until the first frame of an
    /// edit session, which establishes the baseline without recording an undo
    /// point — there is nothing to undo *to* yet.
    seen: Option<String>,
    /// Whether a run of typing is still open for the next keystroke to join.
    group_open: bool,
    /// egui's clock at the last change, for [`TYPING_GROUP_IDLE`].
    last_change_at: f64,
}

impl zeroize::Zeroize for EditHistory {
    fn zeroize(&mut self) {
        // `Option::zeroize` would need the payload to be `Zeroize` *and* would
        // leave the `Some` allocation behind; taking each snapshot out drops it,
        // and `ZeroizeOnDrop` wipes it on the way.
        self.undo = None;
        self.redo = None;
        if let Some(ref mut seen) = self.seen {
            seen.zeroize();
        }
        self.seen = None;
        self.group_open = false;
    }
}

impl EditHistory {
    /// Forgets everything. Called when an edit session begins.
    pub(crate) fn reset(&mut self) {
        use zeroize::Zeroize;
        self.zeroize();
        self.last_change_at = 0.0;
    }

    /// Whether Ctrl+Z — or the titlebar's `↩` — would do anything.
    ///
    /// Production, not test-only: `main_window::render_note_titlebar` reads it
    /// every frame to decide whether to paint the button enabled. It was
    /// `#[cfg(test)]` while the only thing that asked was the tests, and the two
    /// buttons were drawn identically whether or not there was anything to undo.
    ///
    /// **A button that has just become enabled ignores a press for one frame**,
    /// and that is egui, not this code — verified while giving Undo and Redo a
    /// disabled state, and deliberately left alone (`UI_AUDIT_01.md` §3, removed in #222). egui
    /// builds its interaction snapshot at the start of a frame from the previous
    /// frame's widget rectangles, so a control that was `Sense::hover` last frame
    /// does not capture a press this frame. It is one frame at 60 Hz, and a user
    /// cannot press a button in the same frame it lights up; the tests that click
    /// one of these buttons paint a settling frame first, which is the only thing
    /// it actually costs.
    #[must_use]
    pub(crate) fn can_undo(&self) -> bool {
        self.undo.is_some()
    }

    /// Whether Ctrl+Y — or the titlebar's `↪` — would do anything.
    ///
    /// Production, for the reason [`EditHistory::can_undo`] is.
    #[must_use]
    pub(crate) fn can_redo(&self) -> bool {
        self.redo.is_some()
    }

    /// Records whatever changed in `buffer` since the last call.
    ///
    /// Runs after the `TextEdit` has had the frame, so `buffer` is the result
    /// of this frame's keystroke, paste or menu action, and `self.seen` is what
    /// it was before.
    fn observe(&mut self, buffer: &str, cursor: Option<(usize, usize)>, now: f64) {
        let Some(seen) = self.seen.as_ref() else {
            // First frame of the session: baseline only.
            self.seen = Some(buffer.to_owned());
            return;
        };

        if seen == buffer {
            // Nothing happened. A run of typing that has been still long enough
            // is closed here, so the next keystroke opens a new action.
            if self.group_open && now - self.last_change_at >= TYPING_GROUP_IDLE {
                self.group_open = false;
            }
            return;
        }

        let typed = is_single_character_edit(seen, buffer);
        if !self.group_open || !typed {
            // A new logical action starts here, so the point to undo to is the
            // buffer as it stood *before* this change.
            self.undo = Some(EditSnapshot {
                text: seen.clone(),
                cursor: self.undo.as_ref().and_then(|s| s.cursor).or(cursor),
            });
            // Any forward history belonged to a branch the user has just left.
            self.redo = None;
        }
        // A bulk change is complete in itself; a keystroke may be joined by the
        // next one.
        self.group_open = typed;
        self.last_change_at = now;
        if let Some(mut previous) = self.seen.replace(buffer.to_owned()) {
            use zeroize::Zeroize;
            previous.zeroize();
        }
    }

    /// Steps one action back, returning the state to put on screen.
    ///
    /// Single level: the point that was undone becomes the redo point and
    /// nothing replaces it, so a second Ctrl+Z has nothing to do.
    fn undo(&mut self, buffer: &str, cursor: Option<(usize, usize)>) -> Option<EditSnapshot> {
        let point = self.undo.take()?;
        self.redo = Some(EditSnapshot {
            text: buffer.to_owned(),
            cursor,
        });
        self.after_step(&point.text);
        Some(point)
    }

    /// Steps one action forward, returning the state to put on screen.
    ///
    /// The state being left becomes the undo point, so undo and redo can be
    /// alternated indefinitely over the same one action — which is the whole of
    /// the history, not a way into a second level.
    fn redo(&mut self, buffer: &str, cursor: Option<(usize, usize)>) -> Option<EditSnapshot> {
        let point = self.redo.take()?;
        self.undo = Some(EditSnapshot {
            text: buffer.to_owned(),
            cursor,
        });
        self.after_step(&point.text);
        Some(point)
    }

    /// Re-baselines after a step so the restored text is not then read as an
    /// edit the user made, and closes any run of typing that was open — the
    /// keystroke after an undo starts its own action.
    fn after_step(&mut self, restored: &str) {
        use zeroize::Zeroize;
        if let Some(ref mut seen) = self.seen {
            seen.zeroize();
        }
        self.seen = Some(restored.to_owned());
        self.group_open = false;
    }
}

/// Whether `after` is `before` with exactly one character put in or taken out.
///
/// The boundary between "typing", which joins the action in progress, and a
/// bulk edit, which is an action of its own. Compares from both ends so that a
/// character inserted or deleted anywhere in the note counts, not only at the
/// end: the middle that differs has to be empty on one side and one character
/// on the other.
fn is_single_character_edit(before: &str, after: &str) -> bool {
    let b: Vec<char> = before.chars().collect();
    let a: Vec<char> = after.chars().collect();
    if a.len().abs_diff(b.len()) != 1 {
        return false;
    }
    let prefix = b.iter().zip(a.iter()).take_while(|(x, y)| x == y).count();
    let suffix = b[prefix..]
        .iter()
        .rev()
        .zip(a[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    // One side of the difference is empty and the other is a single character.
    (b.len() - prefix - suffix) + (a.len() - prefix - suffix) == 1
}

/// Takes Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z out of the queue and applies this
/// module's own single-level history to them.
///
/// **Before the `TextEdit` runs**, which is what makes it the history rather
/// than a second opinion on egui's: the widget matches exactly these three
/// combinations against its own `Undoer` (see `text_edit::builder`), so an
/// event left in the queue would be handled twice. Removing it is the whole
/// mechanism — the buffer this writes is the buffer the widget then renders, so
/// the step is on screen in the same frame the key was pressed.
///
/// Focus is required, and for egui's own reason: undo belongs to whichever
/// widget holds the keyboard, and a Ctrl+Z with the caret in the search box
/// must not quietly rewrite the note. The titlebar's [↩] and [↪] buttons
/// satisfy it by requesting focus in the same frame they push their event —
/// see [`request_undo`].
///
/// Returns `true` when it changed the buffer, which the caller uses to decide
/// whether the editor's stored cursor needs moving with it.
fn intercept_history_keys(ui: &mut egui::Ui, app: &mut crate::app::App) -> bool {
    if !app.edit_mode || app.active_dialog != crate::app::ActiveDialog::None {
        return false;
    }
    let id = editor_id(app);
    if !ui.memory(|m| m.has_focus(id)) {
        return false;
    }

    let command = egui::Modifiers::COMMAND;
    let shift_command = egui::Modifiers::COMMAND.plus(egui::Modifiers::SHIFT);
    // Redo is matched first and on both of its combinations, because
    // Ctrl+Shift+Z would otherwise be eaten by the undo arm.
    let redo = consume_logical(ui.ctx(), shift_command, egui::Key::Z)
        | consume_logical(ui.ctx(), command, egui::Key::Y);
    let undo = consume_logical(ui.ctx(), command, egui::Key::Z);

    let cursor = stored_char_range(ui.ctx(), app).map(|r| (r.start, r.end));
    let step = if redo {
        app.edit_history.redo(&app.edit_buffer, cursor)
    } else if undo {
        app.edit_history.undo(&app.edit_buffer, cursor)
    } else {
        None
    };

    let Some(step) = step else {
        return false;
    };
    // SECURITY: the buffer being replaced holds the note as it was; `clear()`
    // would drop only its length.
    zeroize::Zeroize::zeroize(&mut app.edit_buffer);
    app.edit_buffer.clone_from(&step.text);
    if let Some((start, end)) = step.cursor {
        let end_of_text = app.edit_buffer.chars().count();
        set_char_range(ui.ctx(), id, start.min(end_of_text)..end.min(end_of_text));
    }
    true
}

/// `main_window::consume_physical`, matched on the *logical* key instead.
///
/// The physical matcher is right for the application's own shortcuts, which
/// have to work on a layout that puts C somewhere else. It is wrong here: the
/// events these buttons push carry `physical_key: None` deliberately — see
/// [`request_history_step`] — precisely so that no dispatcher matching on the
/// physical position picks them up, and egui's `TextEdit` matches its undo keys
/// logically too. Matching the same way is what keeps the button and the
/// keystroke one path.
fn consume_logical(ctx: &egui::Context, modifiers: egui::Modifiers, key: egui::Key) -> bool {
    ctx.input_mut(|i| {
        let mut hit = false;
        i.events.retain(|event| {
            let is_match = matches!(
                event,
                egui::Event::Key {
                    key: ev_key,
                    modifiers: ev_mods,
                    pressed: true,
                    ..
                } if *ev_key == key && ev_mods.matches_logically(modifiers)
            );
            hit |= is_match;
            !is_match
        });
        hit
    })
}

/// Puts the caret back where the restored state had it.
fn set_char_range(ctx: &egui::Context, id: egui::Id, range: Range<usize>) {
    use egui::text::{CCursor, CCursorRange};
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state.cursor.set_char_range(Some(CCursorRange::two(
            CCursor::new(range.start),
            CCursor::new(range.end),
        )));
        state.store(ctx, id);
    }
}

/// Asks the note editor to undo its most recent change, exactly as Ctrl+Z does.
///
/// Pushes exactly **one** `Ctrl`/`Cmd` + `Z` key event rather than reaching
/// into [`EditHistory`] by hand, which is what makes the button's behaviour
/// identical to the keystroke — one path, one definition of how far one step
/// goes, and no way for the two to drift apart.
///
/// The event is read by [`intercept_history_keys`], which takes it out of the
/// queue before the `TextEdit` can match it against egui's own multi-level
/// undoer. That used to be the only history there was; [`EditHistory`] says why
/// it no longer is.
///
/// Two things it has to do for the event to land:
///
/// * **Focus.** Undo belongs to whichever widget holds the keyboard, and the
///   click that got here was on a button in the titlebar. Focus is requested
///   for the frame in progress, which `Memory::request_focus` grants
///   immediately.
/// * **Order.** The titlebar is drawn before the editor, so the event is in the
///   queue by the time the editor reads it. Nothing between the two matches it:
///   `handle_shortcuts` has already run, and every other dispatcher in the
///   application matches on `physical_key`, which this event deliberately does
///   not carry.
pub(crate) fn request_undo(ctx: &egui::Context, app: &crate::app::App) {
    request_history_step(ctx, app, egui::Key::Z);
}

/// Asks the note editor to put back the change [`request_undo`] took out,
/// exactly as Ctrl+Y does.
///
/// The same mechanism, one key along: [`intercept_history_keys`] accepts
/// `Ctrl`/`Cmd` + `Y` and `Ctrl+Shift+Z` for redo, so this pushes one of those.
/// Everything the note on [`request_undo`] says about focus and ordering
/// applies here unchanged.
pub(crate) fn request_redo(ctx: &egui::Context, app: &crate::app::App) {
    request_history_step(ctx, app, egui::Key::Y);
}

/// Focuses the editor and puts one `COMMAND + key` press in the input queue.
///
/// Shared by [`request_undo`] and [`request_redo`] so the two buttons cannot
/// drift apart in how they reach the widget — which is the half of this that is
/// easy to get subtly wrong.
fn request_history_step(ctx: &egui::Context, app: &crate::app::App, key: egui::Key) {
    let id = editor_id(app);
    ctx.memory_mut(|m| m.request_focus(id));
    ctx.input_mut(|i| {
        i.events.push(egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        });
    });
}

/// The editor's widget id, for tests in sibling modules.
///
/// `editor_id` is private because nothing outside this module should be
/// addressing the widget; the tests that check undo scoping need to compare two
/// ids, which is the one legitimate reason to ask.
#[cfg(test)]
pub(crate) fn editor_id_for_test(app: &crate::app::App) -> egui::Id {
    editor_id(app)
}

/// Replaces the byte range `bytes` of `buffer` with as much of `incoming` as
/// [`MAX_CONTENT_LEN`] leaves room for, and reports how many characters went
/// in.
///
/// The one rule this exists to keep: **nothing already in `buffer` outside
/// `bytes` is touched.** The room an insertion has is what the limit leaves
/// once the replaced range is counted as given back, so a paste over a
/// selection may be as long as the selection plus the slack — and a paste
/// with no room at all inserts nothing rather than making room by deleting
/// from somewhere else.
///
/// This is the editor's own half of the rule. The widget's half is
/// [`egui::TextEdit::char_limit`], which `insert_text_at` enforces the same
/// way: it trims the *incoming* text to what fits and never looks at the rest
/// of the buffer. One rule, two enforcement points, because the two routes
/// into the buffer are genuinely separate — see [`paste_into_editor`].
///
/// It replaced `truncate_to_chars`, which cut from the end of the buffer after
/// the insertion had already happened. [`render_edit_mode`] records what that
/// cost.
///
/// `incoming` is sliced rather than copied, so no extra allocation of the
/// clipboard's plaintext is made just to shorten it.
fn splice_within_limit(buffer: &mut String, bytes: Range<usize>, incoming: &str) -> usize {
    let replaced = buffer[bytes.clone()].chars().count();
    // Cannot underflow: `replaced` counts characters of `buffer` itself.
    let room = MAX_CONTENT_LEN.saturating_sub(buffer.chars().count() - replaced);
    let fits = match incoming.char_indices().nth(room) {
        None => incoming,
        Some((at, _)) => &incoming[..at],
    };
    let inserted = fits.chars().count();
    buffer.replace_range(bytes, fits);
    inserted
}

/// Byte range of the character range `chars` within `s`.
///
/// egui reports cursors as character indices; `String` splices on byte indices.
/// A range that runs past the end is clamped to the end of the string, so a
/// stale cursor cannot panic the editor.
fn byte_range_of_chars(s: &str, chars: &Range<usize>) -> Range<usize> {
    let start = s
        .char_indices()
        .nth(chars.start)
        .map_or(s.len(), |(i, _)| i);
    let end = s.char_indices().nth(chars.end).map_or(s.len(), |(i, _)| i);
    start..end.max(start)
}

/// The editor's selection as it stood at the end of the previous frame.
///
/// Read out of the widget's stored `TextEditState` rather than off this frame's
/// `TextEditOutput`, because the two differ in exactly the cases that matter:
/// egui's `TextCursorState::pointer_interaction` collapses the selection to a
/// caret on `pointer.any_pressed()` — *any* button, the secondary one included —
/// so a `TextEditOutput` produced on a right-click frame reports no selection at
/// all.
///
/// `None` when the widget has never been focused, which is the same thing the
/// context menu already treats as "no selection, so copy the whole note".
fn stored_char_range(ctx: &egui::Context, app: &crate::app::App) -> Option<Range<usize>> {
    let state = egui::widgets::text_edit::TextEditState::load(ctx, editor_id(app))?;
    let range = state.cursor.char_range()?;
    // egui 0.36 made a cursor's `index` a `CharIndex` newtype rather than a bare
    // `usize`, so that a character offset can no longer be mistaken for a byte
    // offset. This module still works in plain character indices — see
    // [`byte_range_of_chars`], which is the one place the two are converted —
    // so the newtype is unwrapped here, at the boundary.
    let (a, b) = (
        usize::from(range.primary.index),
        usize::from(range.secondary.index),
    );
    Some(a.min(b)..a.max(b))
}

/// Snaps what Copy in the menu of the text should put on the clipboard, on the
/// frame the press that opens it goes *down*: the secondary button, or a finger on a
/// touch screen, which opens the same menu when it stays down.
///
/// `BUG-56`: a finger is a primary press to egui, and nothing was snapped for it, so
/// Copy in that menu copied nothing. The next touch is the tap on the menu itself,
/// which must not snap again: the selection is gone by then.
///
/// BUG FIX: the `context_menu` closure runs on the frames after the press — the
/// menu opens on the release — and by then egui has already collapsed the
/// selection to a caret at the pointer (see [`stored_char_range`]). So a user
/// who selected one password in a note, right-clicked it and chose Copy got the
/// *whole note* on their clipboard instead of the line they had picked out.
///
/// Taken here, before the `TextEdit` for this frame has run, and kept on `App`
/// until the menu closes. `text` is the buffer the menu will copy out of:
/// `edit_buffer` in both modes, since view mode's throwaway clone is a copy of
/// it.
///
/// SECURITY: the snapshot is decrypted note content and lives in a
/// `Zeroizing<String>` — see [`crate::app::App::context_menu_selection`].
fn snap_context_menu_selection(ui: &egui::Ui, app: &mut crate::app::App) {
    let (secondary, touched_at) = ui.input(|i| {
        let touched = i.any_touches() && i.pointer.primary_pressed();
        (
            i.pointer.button_pressed(egui::PointerButton::Secondary),
            i.pointer.interact_pos().filter(|_| touched),
        )
    });
    let finger = touched_at.is_some_and(|at| ui.ctx().layer_id_at(at) == Some(ui.layer_id()));
    if !secondary && !finger {
        return;
    }
    let range = stored_char_range(ui.ctx(), app);
    let snapped = selected_text(&app.edit_buffer, range.as_ref());
    app.context_menu_selection = snapped;
}

/// Ctrl+C and Ctrl+V, matched on the physical key position — a fallback that
/// egui 0.36 has made redundant, and that stays anyway.
///
/// BUG FIX, and the history matters because it is why this is written the way
/// it is: under `egui-winit` 0.27, egui never saw a Ctrl+C on a non-Latin
/// keyboard layout. It turned the combination into `Event::Copy` (and
/// `Event::Paste`) by testing the *logical* key — the character the active
/// layout produces — so on a Ukrainian or Greek layout the physical C position
/// produced something else, no `Copy` event was ever synthesised, and copying
/// out of a note simply did nothing until the user switched to English. For a
/// vault whose whole purpose is holding text you copy out of it, that was not a
/// rough edge.
///
/// **`egui-winit 0.36` fixed it upstream.** It resolves the key as
/// `logical_key.or(physical_key)`, so the physical C position is recognised as
/// C whatever the layout calls it, and `Event::Copy` is synthesised on every
/// layout — see `main_window::consume_physical`, which has the code.
///
/// Which means this function no longer fires in an ordinary session at all:
/// egui-winit `return`s after pushing `Event::Copy`, *without* pushing an
/// `Event::Key`, so there is no physical key event left to match. That was
/// already true on a Latin layout before the upgrade; it is now true on all of
/// them.
///
/// It stays for three reasons. It is the fallback if a platform, or a future
/// egui, delivers the key event instead of the clipboard event. Its tests are
/// the ones that state what the editor is supposed to do with a Ctrl+C whose
/// logical key is not C, which is the property the whole exercise was about.
/// And it costs one queue scan per frame with the editor focused.
///
/// Matched with `main_window::consume_physical`, the same matcher the
/// application shortcuts use, which reads `Event::Key::physical_key` — winit
/// derives that from the scancode, so it is the key's place on the board. An
/// event carrying no physical key (a synthetic one) matches nothing and is left
/// for egui to handle.
///
/// SECURITY: either route ends in the same place. This one calls
/// [`put_on_clipboard`], egui's own `Event::Copy` handling in `TextEdit` calls
/// `Ui::copy_text`, and both push `OutputCommand::CopyText` on to the output
/// egui-winit drains *after* `App::ui` has read it — so the 30-second
/// auto-clear is armed before anything reaches the OS clipboard, on every path.
///
/// Focus is required for the same reason egui requires it: `Event::Copy` is
/// consumed by whichever widget holds the keyboard, so a Ctrl+C with the caret
/// in the search box must not quietly copy the note instead.
fn handle_clipboard_shortcuts(ui: &mut egui::Ui, app: &mut crate::app::App) {
    if app.active_dialog != crate::app::ActiveDialog::None {
        return;
    }
    if !ui.memory(|m| m.has_focus(editor_id(app))) {
        return;
    }
    let ctrl = egui::Modifiers::CTRL;

    // Copy: the same operation the context menu performs, so the 30-second
    // clipboard auto-clear is armed by the same copy channel.
    if crate::ui::main_window::consume_physical(ui.ctx(), ctrl, egui::Key::C) {
        let range = stored_char_range(ui.ctx(), app);
        let selection = selected_text(&app.edit_buffer, range.as_ref());
        put_on_clipboard(ui, &selection);
    }

    // Paste: edit mode only — view mode's buffer is a throwaway and a paste into
    // it would vanish at the end of the frame with nothing on screen to say so.
    if app.edit_mode && crate::ui::main_window::consume_physical(ui.ctx(), ctrl, egui::Key::V) {
        let end = app.edit_buffer.chars().count();
        let range = stored_char_range(ui.ctx(), app).unwrap_or(end..end);
        // The same helper the menu's Paste uses, so the character limit and the
        // caret placement are enforced once.
        paste_into_editor(ui.ctx(), app, &range);
    }
}

/// The id salt of the editor's scroll area — one widget for every note; see
/// [`show`] for how a newly selected note is started at its top.
const EDITOR_SCROLL_SALT: &str = "note_editor_scroll";

const TEXT_COLOR: Color32 = theme::TEXT_PRIMARY;
/// Counter colour once the buffer is full.
const AT_LIMIT: Color32 = theme::DANGER;

pub fn show(ui: &mut egui::Ui, app: &mut crate::app::App) {
    // B5: this function used to open by narrowing the clip rectangle to
    // `ui.max_rect()`, to keep a long unbroken line from painting past the
    // right edge of the panel. It bought nothing and cost the editor: the
    // `ScrollArea` below already clips its own viewport, and a `TextEdit`
    // laid out to a bounded `desired_width` breaks an over-long word rather
    // than running past it — while egui takes the clip rectangle into account
    // when it decides what the pointer is over, so the moment anything
    // upstream mis-sized this `Ui` the override turned a layout slip into a
    // `TextEdit` that could not be clicked at all. Clipping is left to the
    // widgets that own it.
    if app.selected_note_id.is_none() {
        // Placeholder when nothing is selected
        ui.with_layout(
            egui::Layout::centered_and_justified(egui::Direction::TopDown),
            |ui| {
                ui.label(
                    RichText::new(crate::i18n::t().editor_select_note)
                        .color(theme::DISABLED)
                        .size(13.0),
                );
            },
        );
        return;
    }

    // ── Editor area ───────────────────────────────────────────────────────────
    // Reserve space at the bottom for the char counter.
    let editor_height = ui.available_height() - COUNTER_H;

    // Keep edit_buffer in sync with the selected note while not editing, so the
    // read-only view can render straight from it. `sync_edit_buffer` compares
    // before copying, so an unchanged note costs no allocation at all.
    if !app.edit_mode {
        app.sync_edit_buffer();
    }

    // All three run *before* the `TextEdit` for this frame: one has to read the
    // selection egui is about to collapse, and the other two have to take their
    // events out of the queue before egui processes them.
    snap_context_menu_selection(ui, app);
    handle_clipboard_shortcuts(ui, app);
    let stepped = intercept_history_keys(ui, app);

    // B5: capture width before entering ScrollArea so we can subtract 8 px right padding.
    let text_area_width = ui.available_width() - 8.0;
    let rows = visible_rows(ui, editor_height);
    // Decision 28: while a window is open, the rows of the note left visible
    // above it are inert — no click, selection, focus, scroll or typing reaches
    // the editor. An edit in progress is left exactly as it is in memory, and
    // the editor is live again the moment the window closes.
    let inert = app.window_open();
    if inert {
        ui.memory_mut(|m| m.surrender_focus(editor_id(app)));
    }

    // A note is opened at its top. The scroll area is one widget for every
    // note, so its offset is the previous note's until something resets it —
    // and it used to be reset by nothing: the first frame of a newly selected
    // note was drawn at the old note's offset (or clamped to the new note's
    // end). The note this scroll area last laid out is remembered, and a
    // different one starts at offset zero on its very first pass.
    let shown_key = egui::Id::new("note_editor_scroll_shown_note");
    let fresh_note =
        ui.memory(|m| m.data.get_temp::<Option<[u8; 16]>>(shown_key)) != Some(app.selected_note_id);
    if fresh_note {
        ui.memory_mut(|m| m.data.insert_temp(shown_key, app.selected_note_id));
    }

    ui.allocate_ui(Vec2::new(ui.available_width(), editor_height), |ui| {
        let scroll = egui::ScrollArea::vertical().id_salt(EDITOR_SCROLL_SALT);
        let scroll = if fresh_note {
            scroll.vertical_scroll_offset(0.0)
        } else {
            scroll
        };
        scroll
            .auto_shrink([false; 2])
            .scroll_source(if inert {
                egui::scroll_area::ScrollSource::NONE
            } else {
                egui::scroll_area::ScrollSource::default()
            })
            // Only once the note is longer than the panel. This is egui's
            // default, and it was the `desired_rows(20)` below — not the scroll
            // area — that made the bar permanent: twenty rows is taller than the
            // panel, so the `TextEdit` overflowed its own viewport whatever the
            // note held, and an empty note showed a full-height scrollbar.
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                if app.edit_mode {
                    render_edit_mode(ui, app, text_area_width, rows, inert);
                } else {
                    render_view_mode(ui, app, text_area_width, rows, inert);
                }
            });
    });

    // …and this runs *after* it, because what it records is the change the
    // frame just made. An undo or redo is not one of those: it re-baselined the
    // history itself, and observing its own result would read the step back as
    // an edit the user had made and offer to undo it.
    if app.edit_mode && !stepped {
        let cursor = stored_char_range(ui.ctx(), app).map(|r| (r.start, r.end));
        let now = ui.input(|i| i.time);
        app.edit_history.observe(&app.edit_buffer, cursor, now);
    }
    // There is one history, and it is not egui's. egui's is emptied every frame,
    // in **both** modes, for two reasons:
    //
    // * In edit mode the widget's own Ctrl+Z becomes a no-op, so if an event
    //   ever reaches it that [`intercept_history_keys`] did not take — a
    //   platform delivering the key differently, a future egui matching another
    //   combination — the result is nothing rather than a second, deeper
    //   history acting on the same buffer.
    // * SECURITY (`SEC-01`): egui clones the whole buffer into that history on
    //   every frame the box has the focus, up to a hundred copies of the
    //   decrypted note in its memory. View mode is a focusable widget under the
    //   same id — clicking into a note to select a line is enough — and it used
    //   to be left out, so a note only ever *read* left its full text there,
    //   past the lock. See `ui::clear_undo_history`.
    crate::ui::clear_undo_history(ui.ctx(), editor_id(app));

    // ── Character counter ─────────────────────────────────────────────────────
    // BUG FIX: the counter used to be sampled *before* the TextEdit ran, so it
    // rendered the previous frame's length and lagged one keystroke behind —
    // including at the limit, where it stayed grey for one frame after the
    // buffer was already full.
    // One scan, not two: `edit_at_limit` calls `edit_char_count` internally, so
    // reading both walked up to 9999 characters twice on every rendered frame.
    let char_count = app.edit_char_count();
    let at_limit = char_count >= MAX_CONTENT_LEN;

    // Right-aligned, its bottom `COUNTER_BOTTOM_GAP` above the panel's bottom.
    // Behind an in-scope window it is not drawn at all (D1).
    let rest = ui.available_rect_before_wrap();
    let counter_color = if at_limit { AT_LIMIT } else { theme::TEXT_DIM };
    ui.painter().text(
        egui::pos2(rest.right(), rest.bottom() - COUNTER_BOTTOM_GAP),
        egui::Align2::RIGHT_BOTTOM,
        format!("{char_count} / {MAX_CONTENT_LEN}"),
        egui::FontId::proportional(COUNTER_FONT),
        counter_color,
    );
}

/// The editable note body, bound directly to `app.edit_buffer`.
///
/// SECURITY: bound directly, not through a scratch copy.
///
/// # The character limit refuses input rather than eating the note
///
/// BUG FIX, and it was silent data loss. The limit used to be enforced *after*
/// this function had handed the frame to the widget: the `TextEdit` inserted
/// whatever the user typed, and a buffer that came back longer than
/// [`MAX_CONTENT_LEN`] was then truncated from its **end**. So with the note
/// full, one character typed in the middle of it took the last character of
/// the note away to pay for itself — and nothing on screen said so. Held down,
/// that walked the end of a full note off into nothing, one character per
/// keystroke.
///
/// [`egui::TextEdit::char_limit`] is the fix, and it is the right shape rather
/// than merely a different place to cut: `TextBuffer::insert_text_at`
/// (`vendor/egui-0.36.2/src/widgets/text_edit/text_buffer.rs`) computes
/// `char_limit - current length` and trims the **incoming** text to that, so
/// the excess input is refused and the buffer is never shortened. Every write
/// the widget makes goes through that one function — a keystroke
/// (`Event::Text`), egui's own paste (`Event::Paste`), an IME preedit and its
/// commit, Tab, and the newline Enter inserts — so one builder call covers all
/// of them. The editor's own paste path does not go through the widget at all
/// and is capped separately; see [`paste_into_editor`].
///
/// Its doc comment in the vendored builder says "This only works for singleline
/// `TextEdit`", and in 0.36.2 that is **not true**: `events` passes `char_limit`
/// to `insert_text_at` on every one of those arms, with the multiline branch of
/// `Event::Paste` written out explicitly. The behaviour is read off the code
/// rather than the sentence above it.
///
/// This used to `clone()` the buffer into a scratch `String` every frame, hand
/// that to the TextEdit, then copy it back. At 60 fps that is sixty fresh heap
/// allocations a second, each holding the note's plaintext and none of them
/// zeroized before the allocator reused the memory — the decrypted content
/// ended up smeared across the heap. Editing in place keeps exactly one copy.
fn render_edit_mode(
    ui: &mut egui::Ui,
    app: &mut crate::app::App,
    text_area_width: f32,
    rows: usize,
    inert: bool,
) {
    let id = editor_id(app);
    // `hint_visuals` rather than `dialogs::text_edit_with_hint`: this call site
    // needs the `TextEditOutput` (`show`), not the plain `Response` `ui.add`
    // returns, so the visuals are scoped by hand around the same two overrides.
    // See `dialogs::text_edit_with_hint` for why they are what they are.
    let output = crate::ui::dialogs::with_hint_visuals(ui, |ui| {
        egui::TextEdit::multiline(&mut app.edit_buffer)
            .id(id)
            .font(note_font())
            .desired_width(text_area_width) // B5: 8 px right padding
            .desired_rows(rows)
            .hint_text(crate::i18n::t().editor_hint)
            .text_color(TEXT_COLOR)
            // Refuses the excess keystroke, paste, IME commit or newline
            // instead of letting it in and then cutting the end off the note.
            // See this function's doc comment.
            .char_limit(MAX_CONTENT_LEN)
            // `TextEdit::frame` took a `bool` before egui 0.31 and now takes the
            // `Frame` itself; `Frame::NONE` is what `false` meant.
            .frame(egui::Frame::NONE)
            .interactive(!inert)
            .show(ui)
    });
    // `BUG-52`: the suggestions of an input method go next to the word.
    crate::ui::input_method_at_the_word(ui, &output);

    // `as_sorted_char_range` now yields a `Range<CharIndex>`; unwrapped here to
    // the plain character range the rest of this module speaks in.
    let char_range = output.cursor_range.map(|range| {
        let range = range.as_sorted_char_range();
        usize::from(range.start)..usize::from(range.end)
    });

    let mut paste_at: Option<Range<usize>> = None;
    // Copy reads the snapshot taken on the secondary *press*, not this frame's
    // cursor range: the press is what collapsed the selection. Paste still uses
    // the live range, because a caret at the pointer is exactly where a paste
    // should land.
    let snapped: &str = app.context_menu_selection.as_str();
    let end = app.edit_buffer.chars().count();
    let open = output
        .response
        .context_menu(|ui| {
            if menu_entry(ui, crate::i18n::t().menu_copy) {
                put_on_clipboard(ui, snapped);
            }
            if menu_entry(ui, crate::i18n::t().menu_paste) {
                // With no cursor of its own (the widget has never had focus), the
                // paste goes to the end rather than silently doing nothing.
                paste_at = Some(char_range.clone().unwrap_or(end..end));
            }
        })
        .is_some();
    forget_selection_without_a_menu(ui, app, open);

    if let Some(range) = paste_at {
        paste_into_editor(ui.ctx(), app, &range);
    }
}

/// Wipes the snapshot once there is no menu to copy it from: it has closed, or none
/// came of the press, as when a finger only taps the text.
///
/// Not while a button or a finger is still down: the snapshot is taken on the *press*
/// and the menu opens on the *release*, or when the finger has been down for long
/// enough, so a frame in between would wipe the answer before the menu that needs it
/// exists.
fn forget_selection_without_a_menu(ui: &egui::Ui, app: &mut crate::app::App, open: bool) {
    if !open && !ui.input(|i| i.pointer.any_down()) {
        clear_context_menu_selection(app);
    }
}

/// Wipes the snapshot of [`snap_context_menu_selection`].
///
/// SECURITY: `zeroize`, not `clear` — the snapshot is decrypted note content and
/// `clear()` drops only the length. Called when there is no menu to copy it from, and
/// by `main_window::select_note_now` when the selection moves to another note;
/// `App::zeroize_secrets` covers the lock and the drop.
pub(crate) fn clear_context_menu_selection(app: &mut crate::app::App) {
    use zeroize::Zeroize;
    if !app.context_menu_selection.is_empty() {
        app.context_menu_selection.zeroize();
    }
}

/// Runs `add` with the text caret styled out of existence, and puts the style
/// back afterwards.
///
/// Scoped to the one widget, in place, the way
/// [`crate::ui::dialogs::with_hint_visuals`] scopes its own two overrides and
/// for the same reason: **the application's global visuals must not be
/// touched.** `Visuals::text_cursor` is read by every text widget in the
/// process, so setting it globally would hide the caret in edit mode — where the
/// user is typing and needs to see where — and in the search box, every password
/// field and every dialog.
///
/// All three fields of [`egui::style::TextCursorStyle`] that can paint something
/// are answered, because two of them paint on paths the first does not cover:
///
/// * `stroke` — `Stroke::NONE`. `paint_cursor_end` draws the caret as a line
///   segment in this stroke, and `Tessellator::tessellate_line_segment` returns
///   immediately on an empty one, so nothing reaches the mesh.
/// * `blink` — `false`. Not cosmetic: with blinking on, `paint_text_cursor`
///   calls `request_repaint_after_secs` on every frame the widget has focus, so
///   a caret nobody can see would still have this application asking for frames
///   on a window that is not changing (§3.2's repaint discipline).
/// * `preview` — `false`. The separate "where the caret *would* go" line egui
///   paints under a moving pointer, which is drawn through `paint_cursor_end`
///   too but gated on its own flag rather than on focus.
///
/// Restored by assignment from a saved clone rather than by setting the three
/// fields back, so a field added to `TextCursorStyle` by a future egui cannot be
/// left behind in the override.
fn without_a_caret<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let saved = ui.visuals().text_cursor.clone();
    {
        let cursor = &mut ui.visuals_mut().text_cursor;
        cursor.stroke = egui::Stroke::NONE;
        cursor.blink = false;
        cursor.preview = false;
    }
    let out = add(ui);
    ui.visuals_mut().text_cursor = saved;
    out
}

/// The read-only note body: no caret, and the selection intact.
///
/// ## Two separate mechanisms, and neither is `interactive(false)`
///
/// **The note cannot be edited** because the `TextEdit` is bound to a per-frame
/// copy of the buffer rather than to `app.edit_buffer` itself. Keystrokes land
/// in the throwaway clone, which is dropped at the end of the frame, so nothing
/// typed here reaches the note. That is the property this function exists to
/// hold, and it is the only thing holding it.
///
/// **No caret appears** because [`without_a_caret`] zeroes
/// `Visuals::text_cursor` for this one widget. The caret is painted from that
/// style — `text_selection::visuals::paint_cursor_end` reads
/// `visuals.text_cursor.stroke` and the tessellator drops an empty stroke
/// (`Stroke::is_empty`) — so an empty stroke is a caret that is never drawn,
/// and `blink: false` stops egui asking for the frames it would have blinked
/// in. Nothing about the selection is touched: the highlight comes from
/// `visuals.selection`, which this does not go near.
///
/// `interactive(false)` is the move this does **not** make, and the reason is
/// worth keeping written down because it is the obvious one. In egui 0.36 it
/// takes the caret and the selection away together — the widget stops sensing
/// drags at all — so the user could no longer select a line of a note to copy
/// it, which is most of what a password vault is *for*. Hiding the caret by
/// style keeps the selection, the right-click Copy and Ctrl+C exactly as they
/// were; the previous design simply left the caret visible and accepted it.
///
/// Why the caret mattered enough to remove: a blinking caret in a note that
/// cannot be edited is the interface telling the user they may type. They then
/// do, and nothing happens. The `[Edit]` flash below answers that once it has
/// happened; this stops it being invited.
///
/// The limit is not applied to this widget. It has no need of one — the buffer
/// it grows is thrown away — and `char_limit` here would be a second statement
/// of a rule that only `app.edit_buffer` can break.
///
/// SECURITY / COST: the trade is one clone of the note's plaintext per rendered
/// frame in view mode. `Zeroizing` is what makes that acceptable: each copy is
/// wiped when it is dropped at the end of the frame instead of being freed
/// intact, which is the same reasoning that took the *edit* path off a per-frame
/// clone.
fn render_view_mode(
    ui: &mut egui::Ui,
    app: &mut crate::app::App,
    text_area_width: f32,
    rows: usize,
    inert: bool,
) {
    let id = editor_id(app);
    let mut view_copy = zeroize::Zeroizing::new(app.edit_buffer.clone());

    let output = without_a_caret(ui, |ui| {
        egui::TextEdit::multiline(&mut *view_copy)
            .id(id)
            .font(note_font())
            .desired_width(text_area_width) // B5: 8 px right padding
            .desired_rows(rows)
            .text_color(TEXT_COLOR)
            // As in edit mode: `Frame::NONE` is the old `frame(false)`.
            .frame(egui::Frame::NONE)
            .interactive(!inert)
            .show(ui)
    });
    // Nothing typed here goes anywhere, so no input method is asked for (`SEC-04`):
    // with one on, its window came up over the note, and the hint below did not.
    crate::ui::refuse_input_method(ui, &output.response);

    // The user typed into a note that is not open for editing.
    //
    // View mode binds the widget to `view_copy`, a throwaway wiped at the end of
    // the frame, so the caret lands and text can be selected but keystrokes go
    // nowhere. Nothing on screen says why. Rather than leave someone typing into
    // a void, light up the one control that would let them through — see
    // `note_list`'s `[Edit]` button.
    //
    // Conditions: the editor has focus (so this is text aimed at the note, not
    // at the search box), a note is selected, and no dialog is open — a modal
    // owns the keyboard, and a flash behind it would point at a button the user
    // cannot reach.
    if output.response.has_focus()
        && app.selected_note_id.is_some()
        && app.active_dialog == crate::app::ActiveDialog::None
        && ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_))))
    {
        app.flash_edit_hint();
        // The highlight fades on a timer, so frames have to keep coming for it
        // to fade rather than stick until the next unrelated repaint.
        ui.ctx().request_repaint_after(crate::app::App::EDIT_HINT);
    }

    // As in edit mode: the snapshot taken on the secondary press, because the
    // press itself is what collapsed the selection this menu is about.
    let snapped: &str = app.context_menu_selection.as_str();
    let open = output
        .response
        .context_menu(|ui| {
            if menu_entry(ui, crate::i18n::t().menu_copy) {
                put_on_clipboard(ui, snapped);
            }
        })
        .is_some();
    forget_selection_without_a_menu(ui, app, open);
}

/// One row of the editor's right-click menu. Returns `true` when clicked, and
/// closes the menu on the way out so a click never needs a second one.
fn menu_entry(ui: &mut egui::Ui, label: &str) -> bool {
    let clicked = ui
        .button(RichText::new(label).size(12.5).color(theme::TEXT_PRIMARY))
        .clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// The text a Copy should put on the clipboard: the selection if there is one,
/// otherwise the whole note.
///
/// SECURITY: `Zeroizing` — this is a second copy of decrypted note content,
/// held for as long as the frame that built it.
fn selected_text(text: &str, char_range: Option<&Range<usize>>) -> zeroize::Zeroizing<String> {
    let Some(range) = char_range.filter(|r| r.start < r.end) else {
        return zeroize::Zeroizing::new(text.to_owned());
    };
    let bytes = byte_range_of_chars(text, range);
    zeroize::Zeroizing::new(text[bytes].to_owned())
}

/// Hands `text` to egui's own copy channel.
///
/// SECURITY: this is deliberately the same channel Ctrl+C writes to. `App`
/// watches egui's output commands at the end of every frame and arms the
/// 30-second clipboard auto-clear from them, so a menu copy that talked to
/// `arboard` directly would put decrypted note content on the clipboard with no
/// timer attached to it.
///
/// `Context::copy_text` is that channel: egui 0.29 replaced the
/// `PlatformOutput::copied_text` field this used to write with a queue of
/// `OutputCommand`s, and `copy_text` pushes `OutputCommand::CopyText` on to it.
/// Pushing rather than overwriting is the better shape for the invariant — two
/// copies in one frame used to mean the first was silently dropped — and
/// `App::ui` reads every command in the queue.
fn put_on_clipboard(ui: &egui::Ui, text: &str) {
    if text.is_empty() {
        return;
    }
    ui.ctx().copy_text(text.to_owned());
}

/// Replaces the character range `range` of the edit buffer with the clipboard's
/// text and leaves the caret after the insertion.
///
/// The right-click **Paste** and the physical-key Ctrl+V fallback, which are
/// the two routes into the buffer that do **not** go through the `TextEdit` —
/// so [`egui::TextEdit::char_limit`] cannot see them and the limit is applied
/// here instead, by [`splice_within_limit`]. The rule is the same one:
/// whatever does not fit is left on the clipboard, and nothing already in the
/// note is removed to make room. A paste into a full note therefore inserts
/// nothing at all unless it is replacing a selection.
///
/// SECURITY: the clipboard text is `Zeroizing` — it is very often another note's
/// secret on its way into this one.
fn paste_into_editor(ctx: &egui::Context, app: &mut crate::app::App, range: &Range<usize>) {
    let Ok(pasted) = crate::security::clipboard::read_clipboard() else {
        return;
    };
    let pasted = zeroize::Zeroizing::new(pasted);
    if pasted.is_empty() {
        return;
    }

    let bytes = byte_range_of_chars(&app.edit_buffer, range);
    let inserted = splice_within_limit(&mut app.edit_buffer, bytes, &pasted);

    // Put the caret after what actually went in, clamped to the buffer in case
    // the limit took the paste short — or refused it outright.
    let caret = (range.start + inserted).min(app.edit_buffer.chars().count());
    let id = editor_id(app);
    if let Some(mut state) = egui::widgets::text_edit::TextEditState::load(ctx, id) {
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(caret),
            )));
        state.store(ctx, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Renders one steady-state frame of the main window holding a note with
    /// `content`, and reports whether the editor painted a vertical scrollbar.
    ///
    /// The bar is the only tall, narrow rectangle drawn in the editor column:
    /// egui paints a background and a handle for it, both a few pixels wide and
    /// most of the panel high.
    fn editor_shows_a_scrollbar(content: &str) -> bool {
        use crate::app::{App, AppScreen};
        const WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", content, 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        // Two frames: the first settles the scroll area, the second is the
        // steady state that gets measured.
        let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
            crate::ui::main_window::show(ui, &mut app);
        }));
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)));

        let panel_left = crate::ui::main_window::LEFT_PANEL_W;
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r) => {
                r.rect.left() > panel_left
                    && r.rect.width() > 0.0
                    && r.rect.width() <= 12.0
                    && r.rect.height() > 100.0
            }
            _ => false,
        })
    }

    /// Clicks into the open note, so that it has the keyboard, and then runs one
    /// frame of the main window for each of `events`.
    fn in_a_note(
        edit_mode: bool,
        events: Vec<egui::Event>,
    ) -> (crate::app::App, Vec<egui::PlatformOutput>) {
        use crate::app::{App, AppScreen};
        const WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app.edit_mode = edit_mode;

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, WIN);
        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)))
                .platform_output
        };

        frame(&mut app, Vec::new());
        frame(&mut app, Vec::new());

        let pos = egui::pos2(300.0, 200.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        frame(
            &mut app,
            vec![egui::Event::PointerMoved(pos), button(true), button(false)],
        );
        let outputs = events
            .into_iter()
            .map(|event| frame(&mut app, vec![event]))
            .collect();
        (app, outputs)
    }

    /// Types into the open note, and reports whether the `[Edit]` hint was armed
    /// and whether the frame asked for an input method.
    fn typing_in_a_note(edit_mode: bool) -> (bool, bool) {
        let (app, outputs) = in_a_note(edit_mode, vec![egui::Event::Text("X".to_owned())]);
        (app.edit_hint_active(), outputs[0].ime.is_some())
    }

    /// Typing into a read-only note goes nowhere — view mode binds the widget to
    /// a throwaway copy — so the button that would let the keystroke through
    /// lights up instead of leaving the user typing into a void.
    #[test]
    fn typing_into_a_read_only_note_arms_the_edit_hint() {
        assert!(typing_in_a_note(false).0);
    }

    /// In edit mode the keystroke lands in the note, so there is nothing to
    /// hint at.
    #[test]
    fn typing_in_edit_mode_does_not_arm_the_hint() {
        assert!(!typing_in_a_note(true).0);
    }

    /// An input method is for a note that is open for editing (`SEC-04`). With one
    /// on in view mode its window came up, no key arrived here as text, and the
    /// hint above stayed dark.
    #[test]
    fn only_a_note_open_for_editing_asks_for_an_input_method() {
        assert!(!typing_in_a_note(false).1);
        assert!(typing_in_a_note(true).1);
    }

    /// `BUG-52`: an input method keeps its suggestions off the place it is given,
    /// and that is the line of the word being typed. It was the whole box, so they
    /// were always in the same place over the note's upper lines.
    #[test]
    fn an_input_method_is_told_where_the_word_being_typed_is() {
        let word = |text: &str| {
            egui::Event::Ime(egui::ImeEvent::Preedit {
                text: text.to_owned(),
                active_range_chars: None,
            })
        };
        let (_, outputs) = in_a_note(
            true,
            vec![
                egui::Event::Text("X".to_owned()),
                egui::Event::Text("\nsecond\nthird ".to_owned()),
                word("a"),
                word("a long one"),
            ],
        );
        let place = |i: usize| outputs[i].ime.expect("the note asks for one").rect;
        let row = place(0).height();
        assert!((8.0..30.0).contains(&row), "one line, not the box: {row}");

        let down = place(1).top() - place(0).top();
        assert!(down > row, "two lines further down, not {down}");

        for i in [2, 3] {
            assert!(
                (place(i).top() - place(1).top()).abs() < 1.0,
                "the word is on the same line"
            );
            assert!(
                (place(i).left() - place(1).left()).abs() < 3.0,
                "and the place starts with it: {} and {}",
                place(i).left(),
                place(1).left()
            );
        }
        assert!(
            place(3).width() > place(2).width() + 20.0,
            "and grows with it"
        );
    }

    /// A note that fits the panel must not reserve or draw a scrollbar.
    ///
    /// BUG FIX: `desired_rows(20)` made the `TextEdit` taller than the editor
    /// panel whatever the note held, so the bar was permanent — an empty note
    /// showed a full-height scrollbar with nothing to scroll.
    #[test]
    fn a_short_note_shows_no_scrollbar() {
        assert!(!editor_shows_a_scrollbar(""));
        assert!(!editor_shows_a_scrollbar("one line"));
        assert!(!editor_shows_a_scrollbar(&"a line\n".repeat(4)));
    }

    /// …and a note longer than the panel still gets one, or there is no way to
    /// see the rest of it.
    #[test]
    fn a_note_longer_than_the_panel_shows_a_scrollbar() {
        assert!(editor_shows_a_scrollbar(&"a line\n".repeat(80)));
    }

    /// The row count follows the height it is given, and never falls to zero on
    /// a panel too short to hold a line.
    #[test]
    fn the_row_count_follows_the_available_height() {
        let ctx = crate::app::test_context();
        let _ = crate::app::App::with_context(&ctx, None);
        let (tall, short, none) = {
            let mut measured = (0, 0, 0);
            let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    measured = (
                        visible_rows(ui, 300.0),
                        visible_rows(ui, 60.0),
                        visible_rows(ui, 0.0),
                    );
                });
            }));
            measured
        };
        assert!(tall > short, "{tall} rows in 300 px, {short} in 60");
        assert!(none >= 1, "a zero-height panel still needs one row");
    }

    #[test]
    fn byte_range_maps_multibyte_characters() {
        // Four bytes per codepoint, so char indices and byte indices differ.
        let text = "\u{10348}\u{10348}\u{10348}";
        assert_eq!(byte_range_of_chars(text, &(1..3)), 4..12);
        assert_eq!(byte_range_of_chars(text, &(0..0)), 0..0);
    }

    #[test]
    fn byte_range_clamps_a_stale_cursor_to_the_end() {
        let text = "abc";
        assert_eq!(byte_range_of_chars(text, &(2..99)), 2..3);
        assert_eq!(byte_range_of_chars(text, &(99..99)), 3..3);
    }

    #[test]
    fn copy_takes_the_selection_when_there_is_one() {
        let text = "alpha beta";
        assert_eq!(*selected_text(text, Some(&(6..10))), "beta");
    }

    #[test]
    fn copy_takes_the_whole_note_when_nothing_is_selected() {
        let text = "alpha beta";
        assert_eq!(*selected_text(text, None), text);
        // An empty range is a caret, not a selection.
        assert_eq!(*selected_text(text, Some(&(3..3))), text);
    }

    // ── Right-click Copy: the selection has to survive the right-click ───────

    /// A main-window `App` with one note open in `edit_mode`, plus a driver
    /// that runs one frame carrying `events`.
    fn editor_harness(content: &str, edit_mode: bool) -> (egui::Context, crate::app::App) {
        use crate::app::{App, AppScreen};
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", content, 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app.edit_mode = edit_mode;
        if edit_mode {
            // What `cmd_edit` does: the editor binds straight to this buffer in
            // edit mode and nothing syncs it there.
            app.edit_buffer = content.to_owned();
        }
        (ctx, app)
    }

    const HARNESS_WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

    /// Runs one frame and hands back whatever it staged on egui's copy channel.
    ///
    /// Read off the frame's own output: `Context::end_frame` moves the platform
    /// output out, so asking the context for it afterwards always answers with
    /// an empty string.
    fn run_frame(
        ctx: &egui::Context,
        app: &mut crate::app::App,
        events: Vec<egui::Event>,
    ) -> String {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, HARNESS_WIN)),
            events,
            ..Default::default()
        };
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)));
        crate::app::copied_text_of(&out.platform_output)
    }

    /// Puts a selection over `range` in the editor's stored cursor state, the
    /// way dragging across the text would.
    fn select(ctx: &egui::Context, app: &crate::app::App, range: std::ops::Range<usize>) {
        let id = editor_id(app);
        let mut state = egui::widgets::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(range.start),
                egui::text::CCursor::new(range.end),
            )));
        state.store(ctx, id);
    }

    /// A point well inside the editor panel, below the titlebar and above the
    /// character counter.
    const IN_EDITOR: egui::Pos2 = egui::pos2(300.0, 200.0);

    fn secondary_press(pos: egui::Pos2) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed: true,
                modifiers: egui::Modifiers::default(),
            },
        ]
    }

    /// BUG FIX: right-clicking a selection lost it before the menu could act on
    /// it. egui collapses the cursor to a caret at the pointer on
    /// `pointer.any_pressed()` — which includes the secondary button — and the
    /// `context_menu` closure runs a frame later, so Copy took the whole note
    /// instead of the line the user had picked out.
    fn the_snapshot_after_a_right_click(edit_mode: bool) -> String {
        let (ctx, mut app) = editor_harness("alpha beta", edit_mode);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());

        // Focus the editor and select "beta", then right-click it.
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, 6..10);
        let _ = run_frame(&ctx, &mut app, secondary_press(IN_EDITOR));

        app.context_menu_selection.to_string()
    }

    #[test]
    fn a_right_click_keeps_the_selection_in_view_mode() {
        assert_eq!(the_snapshot_after_a_right_click(false), "beta");
    }

    #[test]
    fn a_right_click_keeps_the_selection_in_edit_mode() {
        assert_eq!(the_snapshot_after_a_right_click(true), "beta");
    }

    /// With nothing selected, Copy still means "the whole note" — the snapshot
    /// records the answer, not the raw range.
    #[test]
    fn a_right_click_with_no_selection_snaps_the_whole_note() {
        let (ctx, mut app) = editor_harness("alpha beta", false);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, 3..3); // a caret, not a selection
        let _ = run_frame(&ctx, &mut app, secondary_press(IN_EDITOR));
        assert_eq!(app.context_menu_selection.as_str(), "alpha beta");
    }

    /// The snapshot holds decrypted note content, so moving to another note
    /// wipes it rather than leaving it behind for the next menu.
    #[test]
    fn selecting_another_note_forgets_the_snapshot() {
        let (ctx, mut app) = editor_harness("alpha beta", false);
        if let Some(vault) = app.vault.as_mut() {
            vault.add_note([2u8; 16], "Other", "second", 0).unwrap();
        }
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, 6..10);
        let _ = run_frame(&ctx, &mut app, secondary_press(IN_EDITOR));
        assert_eq!(app.context_menu_selection.as_str(), "beta");

        crate::ui::main_window::select_note_now(&mut app, [2u8; 16]);
        assert!(app.context_menu_selection.is_empty());
    }

    /// …and so does a press that no menu comes of: a right button that moved before it
    /// was let go, and a finger that only tapped the text.
    #[test]
    fn a_press_without_a_menu_leaves_no_snapshot() {
        let away = IN_EDITOR + egui::vec2(60.0, 0.0);
        let button = |pos, button, pressed| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let touch = |phase| egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos: IN_EDITOR,
            force: None,
        };
        let primary = egui::PointerButton::Primary;
        for (what, press, release) in [
            (
                "a right button",
                secondary_press(IN_EDITOR),
                vec![
                    egui::Event::PointerMoved(away),
                    button(away, egui::PointerButton::Secondary, false),
                ],
            ),
            (
                "a finger",
                vec![
                    touch(egui::TouchPhase::Start),
                    egui::Event::PointerMoved(IN_EDITOR),
                    button(IN_EDITOR, primary, true),
                ],
                vec![
                    touch(egui::TouchPhase::End),
                    button(IN_EDITOR, primary, false),
                    egui::Event::PointerGone,
                ],
            ),
        ] {
            for edit_mode in [false, true] {
                let (ctx, mut app) = editor_harness("alpha beta", edit_mode);
                let _ = run_frame(&ctx, &mut app, Vec::new());
                let _ = run_frame(&ctx, &mut app, Vec::new());
                let _ = run_frame(&ctx, &mut app, press.clone());
                assert_eq!(app.context_menu_selection.as_str(), "alpha beta", "{what}");
                let _ = run_frame(&ctx, &mut app, release.clone());
                assert!(!egui::Popup::is_any_open(&ctx), "{what} opened a menu");
                assert!(app.context_menu_selection.is_empty(), "{what}");
            }
        }
    }

    /// …and so does locking the vault.
    #[test]
    fn locking_forgets_the_snapshot() {
        let (ctx, mut app) = editor_harness("alpha beta", false);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, 6..10);
        let _ = run_frame(&ctx, &mut app, secondary_press(IN_EDITOR));
        assert_eq!(app.context_menu_selection.as_str(), "beta");

        app.lock();
        assert!(app.context_menu_selection.is_empty());
    }

    // ── Ctrl+C / Ctrl+V on any keyboard layout ───────────────────────────────

    /// One Ctrl-modified key press as winit reports it on a non-Latin layout:
    /// the logical key is whatever the layout produces, the physical key is the
    /// position on the board.
    fn ctrl_key(logical: egui::Key, physical: Option<egui::Key>) -> egui::Event {
        egui::Event::Key {
            key: logical,
            physical_key: physical,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        }
    }

    /// Ctrl+C from the physical C position copies, whatever character the
    /// layout puts there.
    ///
    /// BUG FIX: `egui-winit` 0.27 synthesised `Event::Copy` from the *logical*
    /// key, so on a Ukrainian layout the editor never saw a copy at all and the
    /// user had to switch to English to get text out of their own vault.
    /// `egui-winit 0.36` resolves it as `logical_key.or(physical_key)` and
    /// handles this itself; these events are synthetic and go straight to
    /// `handle_clipboard_shortcuts`, which is what keeps the fallback honest.
    fn copies_with(logical: egui::Key, physical: Option<egui::Key>, edit_mode: bool) -> String {
        let (ctx, mut app) = editor_harness("alpha beta", edit_mode);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, 6..10);
        run_frame(&ctx, &mut app, vec![ctrl_key(logical, physical)])
    }

    #[test]
    fn ctrl_c_copies_the_selection_from_the_physical_key_position() {
        // Key::Z stands in for "whatever a Cyrillic layout produces there":
        // what matters is that it is not Key::C.
        assert_eq!(copies_with(egui::Key::Z, Some(egui::Key::C), false), "beta");
        assert_eq!(copies_with(egui::Key::Z, Some(egui::Key::C), true), "beta");
        // …and the ordinary Latin case, where the two agree.
        assert_eq!(copies_with(egui::Key::C, Some(egui::Key::C), false), "beta");
    }

    /// A layout that produces "c" from some *other* key position must not copy,
    /// and an event with no physical key is left for egui.
    #[test]
    fn ctrl_c_ignores_the_logical_key_it_never_matched() {
        assert!(copies_with(egui::Key::C, Some(egui::Key::Z), false).is_empty());
        assert!(copies_with(egui::Key::C, None, false).is_empty());
    }

    /// The copy is armed through egui's own copy channel, which is what
    /// `App::ui` watches to start the 30-second clipboard auto-clear. A copy
    /// that talked to the clipboard directly would have no timer on it.
    #[test]
    fn a_physical_ctrl_c_arms_the_clipboard_auto_clear() {
        let (ctx, mut app) = editor_harness("alpha beta", false);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, 6..10);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, HARNESS_WIN)),
            events: vec![ctrl_key(egui::Key::Z, Some(egui::Key::C))],
            ..Default::default()
        };
        // Through the same channel `eframe::App::ui` observes.
        let mut visited = false;
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            crate::ui::main_window::show(ui, &mut app);
            visited = ui
                .ctx()
                .output(|o| !crate::app::copied_text_of(o).is_empty());
        }));
        assert!(visited, "nothing reached egui's copy channel");
    }

    /// Ctrl+V is edit mode only: view mode binds the widget to a throwaway copy,
    /// so a paste into it would vanish at the end of the frame.
    #[test]
    fn ctrl_v_is_ignored_in_view_mode() {
        let (ctx, mut app) = editor_harness("alpha beta", false);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        let _ = run_frame(
            &ctx,
            &mut app,
            vec![ctrl_key(egui::Key::Z, Some(egui::Key::V))],
        );
        assert_eq!(app.edit_buffer, "alpha beta");
    }

    // ── View mode: no caret, and the selection still works ──────────────────

    /// Lays out one frame of the editor with a selection over the first word
    /// and reports what it painted: whether a **visible** caret was drawn in
    /// the editor column, whether the selection highlight was, and what the
    /// stored selection came out as afterwards.
    ///
    /// The selection is established through [`select`] — egui's own stored
    /// cursor state, which is what a drag leaves behind — rather than by
    /// synthesising a press, a move and a release. That is how every other test
    /// in this module establishes one, and it keeps the question this test asks
    /// narrow: given a selection, what does the frame draw.
    ///
    /// **The caret is a `Shape::LineSegment` whose stroke would paint.**
    /// `Painter::line_segment` pushes the shape whatever the stroke is, and
    /// epaint's `tessellate_line_segment` returns on `Stroke::is_empty` without
    /// emitting a triangle — so the question is not "was a line segment added"
    /// but "would one be drawn". Scoped to the editor column, because the
    /// window's own chrome paints line segments of its own: the selected note
    /// row's accent bar and separator, and the rule down the right-hand edge of
    /// the note panel.
    ///
    /// The bound is [`crate::ui::main_window::LEFT_PANEL_OUTER_W`] and not
    /// `LEFT_PANEL_W`, which is the panel's *content* width and 8 px short of
    /// where the editor starts. The difference used to be a band with nothing
    /// in it; the note panel's divider is painted there now, and a 1 px line
    /// segment at x = 151.5 is not a caret in the editor.
    ///
    /// **The selection highlight is inside the galley**, not a shape of its
    /// own: `paint_text_selection` inserts it into each selected row's mesh, so
    /// it is found as a vertex in [`theme::SELECTION_BG`] rather than as a
    /// rectangle.
    fn caret_and_selection(edit_mode: bool) -> (bool, bool, Option<std::ops::Range<usize>>) {
        let left_of_the_editor = crate::ui::main_window::LEFT_PANEL_OUTER_W;
        let (ctx, mut app) = editor_harness("alpha beta gamma", edit_mode);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, 0..5);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, HARNESS_WIN)),
            ..Default::default()
        };
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)));

        let caret = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::LineSegment { points, stroke } => {
                !stroke.is_empty() && points.iter().all(|p| p.x > left_of_the_editor)
            }
            _ => false,
        });
        let highlight = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) if t.pos.x > left_of_the_editor => {
                t.galley.rows.iter().any(|placed| {
                    placed
                        .row
                        .visuals
                        .mesh
                        .vertices
                        .iter()
                        .any(|v| v.color == theme::SELECTION_BG)
                })
            }
            _ => false,
        });
        let selection = stored_char_range(&ctx, &app).filter(|r| r.start < r.end);
        (caret, highlight, selection)
    }

    /// View mode paints **no caret**, and the drag still selects.
    ///
    /// A blinking caret in a note that cannot be edited is the interface saying
    /// "type here" about a widget that discards everything typed into it. It is
    /// hidden by styling `Visuals::text_cursor` for this one widget, which is
    /// what keeps the selection: `interactive(false)` would have taken both
    /// away, and selecting a line of a note to copy it is most of what the
    /// application is for. See [`render_view_mode`].
    #[test]
    fn view_mode_paints_no_caret_and_still_selects() {
        let (caret, highlight, selection) = caret_and_selection(false);
        assert!(!caret, "view mode painted a text caret");
        assert!(
            highlight,
            "view mode stopped painting the selection highlight"
        );
        assert_eq!(
            selection,
            Some(0..5),
            "view mode lost the selection it was given"
        );
    }

    /// …and edit mode still has one, which is the half the fix must not cost.
    ///
    /// The override is scoped to the view-mode widget alone. A global one would
    /// have hidden the caret everywhere — in edit mode, in the search box, in
    /// every password field — and this is the test that fails if it ever
    /// becomes global.
    #[test]
    fn edit_mode_still_paints_a_caret() {
        let (caret, highlight, selection) = caret_and_selection(true);
        assert!(caret, "edit mode lost its text caret");
        assert!(highlight, "edit mode lost its selection highlight");
        assert_eq!(selection, Some(0..5));
    }

    /// The caret style is put back, so the widget after the note body is laid
    /// out with the application's own visuals rather than the override.
    #[test]
    fn hiding_the_caret_does_not_leak_out_of_the_widget() {
        let ctx = crate::app::test_context();
        let _ = crate::app::App::with_context(&ctx, None);
        let mut leaked = None;
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let before = ui.visuals().text_cursor.clone();
                without_a_caret(ui, |ui| {
                    assert!(
                        ui.visuals().text_cursor.stroke.is_empty(),
                        "the override did not take"
                    );
                    assert!(!ui.visuals().text_cursor.blink);
                    assert!(!ui.visuals().text_cursor.preview);
                });
                leaked = Some((before, ui.visuals().text_cursor.clone()));
            });
        }));
        let (before, after) = leaked.expect("the panel was never laid out");
        assert_eq!(before, after, "the caret override outlived its widget");
        assert!(
            !after.stroke.is_empty(),
            "the application's own caret is invisible"
        );
    }

    /// View mode cannot reach `app.edit_buffer` — which is the property the
    /// module exists to protect, and the one the caret change must not weaken.
    ///
    /// The widget is bound to a per-frame `Zeroizing` clone; hiding the caret
    /// is a style override and goes nowhere near that binding. Asserted on the
    /// buffer rather than on the clone, because the buffer is the note.
    #[test]
    fn a_keystroke_in_view_mode_still_reaches_nothing() {
        let (ctx, mut app) = editor_harness("alpha beta", false);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        for text in ["X", "Y", "\n"] {
            let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text(text.to_owned())]);
        }
        assert_eq!(
            app.edit_buffer, "alpha beta",
            "a keystroke in view mode reached the note"
        );
        // …and the note in the vault is untouched with it.
        assert_eq!(app.selected_note_content(), "alpha beta");
    }

    // ── The character limit refuses input; it never eats the note ───────────

    /// A buffer of exactly `len` characters in which **every position is
    /// identifiable**, so a rotation, a shift or a cut at either end is visible
    /// in a content comparison.
    ///
    /// A run of one repeated character would not do: `"x" * 9999` with its last
    /// character deleted and one inserted in the middle is `"x" * 9999` again,
    /// which is exactly the defect these tests exist to catch passing a length
    /// assertion. The pattern here repeats every 26 characters, so any shift
    /// that is not a multiple of 26 moves every character after it, and the
    /// markers below pin the two ends outright.
    fn identifiable(len: usize) -> String {
        (0..len)
            .map(|i| {
                #[allow(clippy::cast_possible_truncation)] // i % 26 is 0..26
                char::from(b'a' + (i % 26) as u8)
            })
            .collect()
    }

    /// Types one character into a full note with the caret at character `at`,
    /// and hands back the buffer afterwards.
    ///
    /// Driven through a real main-window frame rather than by calling a helper,
    /// because the thing under test is the widget's own enforcement — the
    /// `char_limit` the `TextEdit` is built with. A test that spliced the
    /// string itself would not touch it.
    fn after_typing_at(at: usize) -> (String, String) {
        let before = identifiable(MAX_CONTENT_LEN);
        let (ctx, mut app) = editor_harness(&before, true);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        select(&ctx, &app, at..at);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("Z".to_owned())]);
        (before, app.edit_buffer.clone())
    }

    /// A note at the limit is **unchanged, character for character**, by a
    /// keystroke in the middle of it.
    ///
    /// BUG FIX, and the defect was silent data loss: the limit was enforced by
    /// truncating the buffer *after* the widget had inserted the character, so
    /// typing into a full note deleted the last character of the note to pay
    /// for the one that had just gone in. Held down, that walked the end of the
    /// note away a character at a time with nothing on screen to say so.
    ///
    /// The assertion is on the content and not on the length, because a buffer
    /// that lost its last character and gained one in the middle is still
    /// [`MAX_CONTENT_LEN`] long.
    #[test]
    fn typing_in_the_middle_of_a_full_note_changes_nothing() {
        let (before, after) = after_typing_at(MAX_CONTENT_LEN / 2);
        assert_eq!(after, before, "a keystroke rewrote a note that was full");
    }

    /// …and the same at the very front, where an insertion shifts every
    /// character in the note.
    #[test]
    fn typing_at_the_start_of_a_full_note_changes_nothing() {
        let (before, after) = after_typing_at(0);
        assert_eq!(after, before, "a keystroke rewrote a note that was full");
    }

    /// …and at the end, which is where the old truncation cut and so is the one
    /// position at which the defect used to look like correct behaviour.
    #[test]
    fn typing_at_the_end_of_a_full_note_changes_nothing() {
        let (before, after) = after_typing_at(MAX_CONTENT_LEN);
        assert_eq!(after, before, "a keystroke rewrote a note that was full");
    }

    /// A note one character short of the limit takes exactly one more
    /// character, in the place the caret was, and nothing else moves.
    ///
    /// The other half of the contract: refusing input at the limit must not
    /// turn into refusing input below it.
    #[test]
    fn the_last_character_before_the_limit_still_goes_in() {
        let before = identifiable(MAX_CONTENT_LEN - 1);
        let (ctx, mut app) = editor_harness(&before, true);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        let at = (MAX_CONTENT_LEN - 1) / 2;
        select(&ctx, &app, at..at);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Text("Z".to_owned())]);

        let mut expected = before.clone();
        expected.insert(at, 'Z');
        assert_eq!(app.edit_buffer, expected);
        assert_eq!(app.edit_buffer.chars().count(), MAX_CONTENT_LEN);
    }

    /// egui's own paste — the `Event::Paste` a Ctrl+V becomes — inserts what
    /// fits and no more, and removes nothing.
    ///
    /// This is the widget's route rather than the editor's: it reaches
    /// `insert_text_at` with the `char_limit` the builder carries. The editor's
    /// own paste path is [`splice_within_limit`], tested below, because
    /// `read_clipboard` talks to the OS clipboard and cannot run headless.
    #[test]
    fn an_over_long_paste_inserts_what_fits_and_removes_nothing() {
        let room = 10;
        let before = identifiable(MAX_CONTENT_LEN - room);
        let (ctx, mut app) = editor_harness(&before, true);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        let at = (MAX_CONTENT_LEN - room) / 2;
        select(&ctx, &app, at..at);
        let _ = run_frame(
            &ctx,
            &mut app,
            vec![egui::Event::Paste("Z".repeat(room * 10))],
        );

        let mut expected = before.clone();
        expected.insert_str(at, &"Z".repeat(room));
        assert_eq!(
            app.edit_buffer, expected,
            "the paste did not stop at the limit, or it took something out to fit"
        );
        assert_eq!(app.edit_buffer.chars().count(), MAX_CONTENT_LEN);
    }

    /// …and a paste into a note that is already full inserts nothing at all,
    /// rather than making room.
    #[test]
    fn a_paste_into_a_full_note_changes_nothing() {
        let before = identifiable(MAX_CONTENT_LEN);
        let (ctx, mut app) = editor_harness(&before, true);
        let _ = run_frame(&ctx, &mut app, Vec::new());
        let _ = run_frame(&ctx, &mut app, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor_id(&app)));
        let at = MAX_CONTENT_LEN / 2;
        select(&ctx, &app, at..at);
        let _ = run_frame(&ctx, &mut app, vec![egui::Event::Paste("ZZZZ".to_owned())]);
        assert_eq!(app.edit_buffer, before);
    }

    /// The editor's own paste path, at the limit and below it.
    ///
    /// `paste_into_editor` cannot be driven in a test — `read_clipboard` opens
    /// the OS clipboard — so the rule it enforces is tested at the function
    /// that enforces it.
    #[test]
    fn the_editors_own_paste_inserts_what_fits_and_removes_nothing() {
        // Full note, caret in the middle: nothing goes in and nothing goes out.
        let before = identifiable(MAX_CONTENT_LEN);
        let mut buffer = before.clone();
        let at = MAX_CONTENT_LEN / 2;
        let bytes = byte_range_of_chars(&buffer, &(at..at));
        assert_eq!(splice_within_limit(&mut buffer, bytes, "ZZZZ"), 0);
        assert_eq!(buffer, before, "a refused paste still moved the note");

        // Ten characters of room, a hundred offered: ten go in, in place.
        let room = 10;
        let before = identifiable(MAX_CONTENT_LEN - room);
        let mut buffer = before.clone();
        let at = 3;
        let bytes = byte_range_of_chars(&buffer, &(at..at));
        assert_eq!(
            splice_within_limit(&mut buffer, bytes, &"Z".repeat(100)),
            room
        );
        let mut expected = before.clone();
        expected.insert_str(at, &"Z".repeat(room));
        assert_eq!(buffer, expected);

        // A paste over a selection may be as long as the selection plus the
        // slack: the replaced range is room the insertion gets back.
        let before = identifiable(MAX_CONTENT_LEN);
        let mut buffer = before.clone();
        let bytes = byte_range_of_chars(&buffer, &(0..5));
        assert_eq!(splice_within_limit(&mut buffer, bytes, &"Z".repeat(50)), 5);
        let mut expected = before.clone();
        expected.replace_range(0..5, "ZZZZZ");
        assert_eq!(buffer, expected);
        assert_eq!(buffer.chars().count(), MAX_CONTENT_LEN);
    }

    /// The limit counts characters, not bytes — the property the helper this
    /// replaced was tested for, kept at the function that took its place.
    #[test]
    fn the_limit_counts_characters_not_bytes() {
        let wide = "\u{10348}"; // four bytes, one character
        let before: String = wide.repeat(MAX_CONTENT_LEN - 2);
        let mut buffer = before.clone();
        let bytes = byte_range_of_chars(&buffer, &(1..1));
        // Two characters of room, offered four wide ones.
        assert_eq!(splice_within_limit(&mut buffer, bytes, &wide.repeat(4)), 2);
        assert_eq!(buffer.chars().count(), MAX_CONTENT_LEN);
        assert_eq!(buffer.len(), MAX_CONTENT_LEN * 4);
        let mut expected = before.clone();
        expected.insert_str(wide.len(), &wide.repeat(2));
        assert_eq!(buffer, expected);
    }

    // ── Single-level history ─────────────────────────────────────────────────

    /// The boundary between "typing", which joins the action in progress, and a
    /// bulk edit, which is an action of its own.
    #[test]
    fn one_character_in_or_out_is_typing_and_anything_else_is_not() {
        // Insertions, at the end, in the middle and at the front.
        assert!(is_single_character_edit("ab", "abc"));
        assert!(is_single_character_edit("ac", "abc"));
        assert!(is_single_character_edit("bc", "abc"));
        // Deletions, likewise — backspace is typing too.
        assert!(is_single_character_edit("abc", "ab"));
        assert!(is_single_character_edit("abc", "ac"));
        assert!(is_single_character_edit("abc", "bc"));
        // …and into and out of an empty buffer.
        assert!(is_single_character_edit("", "a"));
        assert!(is_single_character_edit("a", ""));

        // A paste, a cut, select-all-and-delete: not typing, whatever the
        // length difference works out to.
        assert!(!is_single_character_edit("abc", "abcde"));
        assert!(!is_single_character_edit("the whole note", ""));
        assert!(!is_single_character_edit("", "pasted text"));
        // A one-character *replacement* is two edits in one and so is bulk:
        // the lengths match, and nothing about it is a keystroke.
        assert!(!is_single_character_edit("abc", "axc"));
        // No change is not an edit at all.
        assert!(!is_single_character_edit("abc", "abc"));
        // Multi-byte characters are counted as characters, not bytes.
        assert!(is_single_character_edit("ab", "a\u{e9}b"));
        assert!(!is_single_character_edit("ab", "a\u{e9}\u{e8}b"));
    }

    /// Typing runs together until the buffer has been still, and then starts a
    /// new action — so a pause is the boundary and there is still only ever one
    /// step to take back.
    #[test]
    fn a_pause_closes_the_run_of_typing() {
        let mut h = EditHistory::default();
        // Baseline: the note as it was opened.
        h.observe("a", None, 0.0);
        assert!(!h.can_undo(), "a baseline is not an action");

        // Three keystrokes in quick succession are one action.
        h.observe("ab", None, 0.1);
        h.observe("abc", None, 0.2);
        h.observe("abcd", None, 0.3);
        let step = h.undo("abcd", None).expect("there is one action to undo");
        assert_eq!(step.text, "a", "the whole run did not come back at once");
        assert!(!h.can_undo(), "the run left a second level behind it");

        // Now with a pause in the middle: two actions, and undo takes the
        // second only.
        let mut h = EditHistory::default();
        h.observe("a", None, 0.0);
        h.observe("ab", None, 0.1);
        // Still, long enough to close the run…
        h.observe("ab", None, 0.1 + TYPING_GROUP_IDLE);
        // …and the next keystroke opens a new one.
        h.observe("abc", None, 0.2 + TYPING_GROUP_IDLE);
        let step = h.undo("abc", None).expect("there is an action to undo");
        assert_eq!(step.text, "ab", "the pause was not a boundary");
        assert!(!h.can_undo(), "two actions were reachable from one undo");
    }

    /// A bulk change is one action and closes the run, so the keystroke after a
    /// paste does not join it.
    #[test]
    fn a_bulk_change_stands_alone() {
        let mut h = EditHistory::default();
        h.observe("a", None, 0.0);
        h.observe("a and a whole pasted paragraph", None, 0.1);
        // No pause: the very next keystroke is still a new action, because the
        // paste closed the group.
        h.observe("a and a whole pasted paragraph!", None, 0.2);

        let step = h.undo("a and a whole pasted paragraph!", None).unwrap();
        assert_eq!(
            step.text, "a and a whole pasted paragraph",
            "the keystroke was folded into the paste"
        );
    }

    /// Redo is available only after an undo, and a fresh edit drops it: there
    /// is no forward history into a branch the user has left.
    #[test]
    fn an_edit_after_an_undo_drops_the_redo() {
        let mut h = EditHistory::default();
        h.observe("a", None, 0.0);
        h.observe("ab", None, 0.1);

        let step = h.undo("ab", None).expect("one action to undo");
        assert_eq!(step.text, "a");
        assert!(h.can_redo(), "the undone action cannot be put back");

        // Type something else instead of redoing.
        h.observe("ax", None, 2.0);
        assert!(
            !h.can_redo(),
            "redo still points into the branch the user left"
        );
        assert!(h.can_undo(), "the new edit is not undoable");
    }

    /// `reset` is what `App::begin_edit_session` calls, and it has to leave
    /// nothing behind — including the copy of the note in `seen`.
    #[test]
    fn a_reset_leaves_no_history_and_no_plaintext() {
        let mut h = EditHistory::default();
        h.observe("a secret note", None, 0.0);
        h.observe("a secret note!", None, 0.1);
        let _ = h.undo("a secret note!", None);
        assert!(h.can_redo());

        h.reset();
        assert!(!h.can_undo(), "undo survived the reset");
        assert!(!h.can_redo(), "redo survived the reset");
        assert!(h.seen.is_none(), "a copy of the note survived the reset");

        // …and the first observe after a reset is a baseline, not an action.
        h.observe("another note", None, 5.0);
        assert!(!h.can_undo());
    }
}
