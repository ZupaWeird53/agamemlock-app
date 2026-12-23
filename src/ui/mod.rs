//! GUI sub-modules rendered by eframe/egui.
//!
//! Each module is responsible for one logical screen or reusable dialog.
//! All modules receive a mutable reference to `App` so they can drive
//! state transitions (e.g. unlock → main, main → lock).

#[cfg(test)]
mod device_loss;
pub mod dialogs;
pub(crate) mod file_window;
pub(crate) mod frame;
#[cfg(feature = "frame-trace")]
pub(crate) mod frame_trace;
pub mod identity_dialog;
pub mod info_screen;
pub(crate) mod input_order;
pub mod lock_screen;
pub mod main_window;
pub mod note_editor;
pub mod note_list;
pub mod theme;
pub mod window;

// ── egui's own copies of what a text box holds ────────────────────────────────

/// Empties the undo history egui's `TextEdit` keeps behind `id`.
///
/// SECURITY (`SEC-01`). `Undoer::feed_state` clones the whole buffer into that
/// history on every frame the box has the focus, and a state that stands still
/// for a second becomes an undo point — up to a hundred of them, living in the
/// context's memory where no `App` field reaches them and `App::zeroize_secrets`
/// cannot wipe them. In a password box that history *is* the password, and
/// Ctrl+Z puts it back after the buffer itself has been wiped; in a note it is
/// up to a hundred copies of the decrypted text.
///
/// Called after the widget has run, every frame it is drawn. The next frame's
/// first `feed_state` then sees an empty history and records the current state
/// as the only point, so Ctrl+Z has nothing different to go back to and does
/// nothing. The cleared states are dropped rather than overwritten: egui gives no
/// mutable access to them, so this is the only handle the public API offers.
pub(crate) fn clear_undo_history(ctx: &egui::Context, id: egui::Id) {
    if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
        state.clear_undoer();
        state.store(ctx, id);
    }
}

/// Keeps an input method, which is what Japanese, Chinese and Korean are typed
/// with, away from the box that drew `field` while that box has the keyboard.
///
/// SECURITY (`SEC-04`). An input method gets each key before the application does.
/// It shows what was typed in a window of its own, in clear text, remembers it to
/// suggest it again, and may ask a server for suggestions. Windows switches it off
/// in its own password boxes. egui only says that the box holds a password, and
/// `winit` does nothing with that on Windows: a master password typed right after a
/// note in Japanese went into the input method, and nothing of it appeared in the
/// box, which takes ASCII only. A note that is not open for editing refuses it as
/// well: what is typed there goes nowhere.
///
/// Called after the widget has run. A pass whose output has no place for an input
/// method makes `egui-winit` take it off the window, until another box asks for it.
pub(crate) fn refuse_input_method(ui: &egui::Ui, field: &egui::Response) {
    if field.has_focus() {
        ui.output_mut(|o| o.ime = None);
    }
}

/// Tells an input method where the word being typed is, for the box that drew
/// `output`, while that box has the keyboard.
///
/// `BUG-52`. An input method puts its suggestions next to the place it is told to
/// keep clear of. egui names the whole box, which is right for one line of text. A
/// note's box is most of the window: the suggestions were always in the same place
/// over its upper lines, on top of the word being typed there, or outside the
/// window. So the place is the line of the caret, from where the word starts.
///
/// Called after the widget has run, as [`refuse_input_method`] is.
pub(crate) fn input_method_at_the_word(ui: &egui::Ui, output: &egui::text_edit::TextEditOutput) {
    let Some(range) = output.cursor_range else {
        return;
    };
    let [start, _] = range.sorted_cursors();
    let start = output
        .galley
        .pos_from_cursor(start)
        .translate(output.galley_pos.to_vec2());
    ui.output_mut(|o| {
        if let Some(ime) = &mut o.ime {
            ime.rect = ime.cursor_rect.union(start);
        }
    });
}

/// Drops every `TextEdit` state egui holds — caret, selection and undo history
/// of every text box the application has drawn.
///
/// SECURITY (`SEC-01`). Run on the first frame after a lock (see
/// `App::show_current_screen`), so that nothing typed in the session — a note's
/// title, a search query, a contact name — is still in the context's memory
/// once the vault is locked, and none of it can be brought back by Ctrl+Z in a
/// box the next session draws under the same id.
pub(crate) fn forget_every_text_edit_state(ctx: &egui::Context) {
    ctx.data_mut(egui::util::IdTypeMap::remove_by_type::<egui::widgets::text_edit::TextEditState>);
}

// ── Reserved layout slots ─────────────────────────────────────────────────────

/// Lays `add_contents` out inside a box of exactly `size`, whatever it draws.
///
/// This is not what [`egui::Ui::allocate_ui_with_layout`] does, and the
/// difference is the whole reason this exists. That function treats its
/// `desired_size` as a *hint*: it asks the placer for that much room, but then
/// advances the cursor by `child_ui.min_rect()` — the size the content actually
/// took. A block that draws nothing therefore costs nothing, and a block that
/// draws one more line pushes everything below it down by one line.
///
/// On a fixed 599 × 414 window with no scrollbar, that is how the bottom of a
/// screen ends up off the bottom of the window. The conditional parts of the
/// lock screen and of the restore dialog — an error line, a lockout warning, a
/// strength meter that only exists once the password box is not empty — each
/// moved every control beneath them the moment they appeared. Reserving their
/// space means the layout has one height rather than a height per state, so the
/// buttons at the bottom are always in the same place and always on screen.
///
/// The space is claimed with [`egui::Ui::allocate_space`], which takes the size
/// literally, and the content is then drawn into that rectangle through a child
/// `Ui`. The child is clipped to the rectangle, so a slot that is asked to hold
/// more than it was sized for cannot escape it and push the layout around. What
/// stops that from silently truncating a message is
/// `lock_screen::tests::every_message_fits_the_slot_reserved_for_it`, which lays
/// out every string of ours these slots can be given and fails if one does not
/// fit, and [`message`] for the ones that carry somebody else's words.
pub(crate) fn reserved<R>(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    layout: egui::Layout,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let (_, rect) = ui.allocate_space(size);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    // Belt and braces against a slot asked to hold more than it was sized for:
    // it is painted short rather than over its neighbour.
    child.shrink_clip_rect(rect);
    add_contents(&mut child)
}

/// `text` in the height `ui` has left, less `keep` for what is drawn under it.
///
/// What a [`reserved`] slot draws a message with when the message can carry
/// words this application did not write: an operating-system error can be any
/// length, and is in the language Windows is in. The fit tests cannot vouch for
/// those. The slot used to cut them off, with nothing to show that there was
/// more (`BUG-37`) — and the part cut off a failed TPM change was the sentence
/// saying whether the vault is bound now. This is the status bar's rule
/// (`main_window::render_status_row`): a message that does not fit is ended with
/// `…`, and the whole of it is shown while the pointer is over it.
pub(crate) fn message(
    ui: &mut egui::Ui,
    text: &str,
    size: f32,
    color: egui::Color32,
    keep: f32,
) -> egui::Response {
    let font = egui::FontId::proportional(size);
    // The height a row really takes: egui rounds it to whole pixels, so the
    // font's own row height is off by a fraction for each one.
    let row = ui
        .fonts_mut(|f| f.layout_no_wrap("M".to_owned(), font.clone(), color))
        .rect
        .height();
    // Half a pixel of tolerance, for a height that is a sum of fractions. One
    // row whatever the height: a slot is never empty while there is an error.
    let rows = ((ui.available_height() - keep + 0.5) / row)
        .floor()
        .max(1.0);
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, f32::INFINITY);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // whole and at least one; a window is a few dozen rows tall
    {
        job.wrap.max_rows = rows as usize;
    }
    // `Label` shows the whole text on hover when the layout ended it early.
    ui.add(egui::Label::new(job).wrap())
}

/// Height of `rows` lines of text whose font reports `row_height`.
///
/// Rounded **up** per row, because that is the direction a reserved slot has to
/// err in. egui lays a galley out on a whole number of pixels per row, so a
/// font reporting 15.625 renders rows 16 px tall; a budget of `15.625 * rows`
/// would be a fraction of a pixel short of the text it was sized for, and the
/// slot clips rather than stretches. A row of slack costs nothing on a screen
/// that has already been measured against the window.
pub(crate) fn row_budget(row_height: f32, rows: usize) -> f32 {
    #[allow(clippy::cast_precision_loss)] // row counts here are single digits
    let rows = rows as f32;
    row_height.ceil() * rows
}

/// Height of `rows` lines of proportional text at `font_size`.
///
/// The reserved slots are sized in rows of the font they hold rather than in
/// pixels, so that a change to the type scale moves the slot with the text
/// instead of leaving a gap or a clip behind.
pub(crate) fn reserved_rows(ui: &egui::Ui, font_size: f32, rows: usize) -> f32 {
    row_budget(
        ui.fonts_mut(|f| f.row_height(&egui::FontId::proportional(font_size))),
        rows,
    )
}

/// Moves `ui`'s cursor down to the next whole pixel — less than one pixel of
/// space.
///
/// A label is as tall as its font's row, which is rarely a whole number of
/// pixels, so everything laid out under a few labels starts on a fraction of
/// one. Called before a bordered control that would otherwise inherit that
/// fraction (Part 1.3 of pre-release prompt 1, deviation table: Replace
/// existing vault).
pub(crate) fn snap_cursor_to_pixel(ui: &mut egui::Ui) {
    let y = ui.cursor().min.y;
    let gap = y.ceil() - y;
    if gap > 0.0 {
        ui.add_space(gap);
    }
}

/// A plain `egui::Button` with `label` at `size` in `color`, a **whole number of
/// pixels** wide.
///
/// What `ui.button(RichText::new(label)…)` drew, except the width: a button is
/// as wide as its text plus its padding, text is almost never a whole number of
/// pixels wide, and every button laid out after one such started on a fraction
/// of a pixel with its 1 px border smeared across two (Part 1.3 of pre-release
/// prompt 1, deviation table). The width is rounded up — at most one pixel.
pub(crate) fn button(
    ui: &mut egui::Ui,
    label: &str,
    size: f32,
    color: egui::Color32,
) -> egui::Response {
    let text_w = ui
        .fonts_mut(|f| {
            f.layout_no_wrap(
                label.to_owned(),
                egui::FontId::proportional(size),
                egui::Color32::PLACEHOLDER,
            )
        })
        .size()
        .x;
    let w = (text_w + 2.0 * ui.spacing().button_padding.x).ceil();
    ui.add(
        egui::Button::new(egui::RichText::new(label).size(size).color(color))
            .min_size(egui::Vec2::new(w, 0.0)),
    )
}

// ── The small dialogs with a ✕ ────────────────────────────────────────────────

/// Draws a border just inside `rect`, `points` thick, the same on all four sides.
///
/// Used for every border that marks a state of a control: the tabs, the held
/// `[+]` and `[Edit]`, and the ring that points at a control. A line drawn
/// across the edge of its box, as these were, has its outer half cut off
/// wherever the strip around the control ends at that edge, so some sides were
/// thin or missing and others thick (`BUG-66`). Here the box is put on whole
/// pixels and the line is a whole number of them, so no display scale can make
/// two sides differ. The box itself is neither grown nor moved.
pub(crate) fn even_border(
    painter: &egui::Painter,
    rect: egui::Rect,
    corner_radius: f32,
    points: f32,
    color: egui::Color32,
) {
    let scale = painter.pixels_per_point();
    painter.rect_stroke(
        egui::emath::GuiRounding::round_to_pixels(rect, scale),
        corner_radius,
        egui::Stroke::new(whole_pixels(points, scale), color),
        egui::StrokeKind::Inside,
    );
}

/// `points` rounded to a whole number of pixels, at least one, in points.
fn whole_pixels(points: f32, pixels_per_point: f32) -> f32 {
    (points * pixels_per_point).round().max(1.0) / pixels_per_point
}

/// A small centred dialog that can be closed from its title bar: the `✕`, the
/// title beside it, and `body` underneath — New note, the delete confirmation,
/// Send Note and the lock screen's Replace dialog. Returns `true` when the `✕`
/// was pressed this frame.
///
/// `configure` sets the dialog's width; everything else — centred, neither
/// resizable nor collapsible — is the same in all of them.
///
/// The title bar is drawn here rather than by `egui::Window` because egui puts
/// its `✕` at the right-hand end, where it cannot be moved from. The rest of the
/// bar is what egui draws: the same height, the same band and rule in the same
/// colours. The `✕` is [`window::close_button`], the one every other window
/// has, so the two kinds of window cannot drift apart. The title is still the
/// `Area`'s id, so `app::window_rect` finds the dialog by it.
pub(crate) fn closable_dialog(
    ctx: &egui::Context,
    title: &str,
    configure: impl FnOnce(egui::Window<'_>) -> egui::Window<'_>,
    body: impl FnOnce(&mut egui::Ui),
) -> bool {
    let mut close = false;
    let mut band = None;
    let shown = configure(egui::Window::new(title))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            let slot = ui.painter().add(egui::Shape::Noop);
            let galley = ui.painter().layout_no_wrap(
                title.to_owned(),
                egui::TextStyle::Heading.resolve(ui.style()),
                theme::TEXT_PRIMARY,
            );
            // As wide as its contents and no wider: the body may be wider, and a
            // dialog must never be stretched by its own title bar.
            let start = window::title_pos(egui::Rect::ZERO).x;
            let (bar, _) = ui.allocate_exact_size(
                egui::vec2(start + galley.size().x, galley.size().y),
                egui::Sense::hover(),
            );
            close = window::close_button(ui, bar, false);
            let at = window::title_pos(bar);
            ui.painter().galley(
                egui::pos2(at.x, at.y - galley.size().y / 2.0),
                galley,
                theme::TEXT_PRIMARY,
            );
            // Below the title: the band's bottom margin and its rule, then the
            // body's top margin.
            let margin = f32::from(ui.style().spacing.window_margin.top);
            let below = margin + ui.visuals().window_stroke().width;
            ui.add_space((below + margin - ui.spacing().item_spacing.y).max(0.0));
            band = Some((slot, bar.bottom() + below));
            body(ui);
        });
    // The band spans the dialog, whose width is known only once it is laid out,
    // so it goes into the slot kept for it under the title.
    if let (Some(shown), Some((slot, bottom))) = (shown.as_ref(), band) {
        let visuals = ctx.global_style().visuals.clone();
        let mut corners = visuals.window_corner_radius;
        corners.sw = 0;
        corners.se = 0;
        let outer = shown.response.rect;
        ctx.layer_painter(shown.response.layer_id).set(
            slot,
            egui::epaint::RectShape::new(
                egui::Rect::from_min_max(outer.min, egui::pos2(outer.right(), bottom)),
                corners,
                visuals.widgets.open.weak_bg_fill,
                visuals.window_stroke(),
                egui::StrokeKind::Inside,
            ),
        );
    }
    close
}
