//! Main vault window: 144 px note-list panel + the editor panel filling the
//! rest of the 599×414 window.
//!
//! Renders the top bar — Exchange's dropdown menu and the Settings trigger,
//! which opens its window on one click — the
//! slim bar over the editor carrying the note title (editable in edit mode) and
//! its last-modified time, the status bar with the auto-lock
//! countdown, dispatches the keyboard shortcuts listed by [`shortcuts`], and
//! coordinates note selection between the two panels. Every per-note action
//! ([+] [🔍] [⇅] [Edit/Save] [🗑]) lives in the left panel's header row, in
//! `ui::note_list`.

use eframe::egui;
use egui::{Color32, RichText, Stroke, Vec2};

use crate::app::ActiveDialog;
use crate::i18n::{core_message, fill, t};
use crate::notes::model::{MAX_CONTENT_LEN, MAX_TITLE_LEN};
use crate::ui::file_window::Purpose;

// Sourced from `ui::theme` so the toolbar cannot drift away from the palette
// the global visuals apply.
use crate::ui::theme;
const BG: Color32 = theme::BACKGROUND;
const TEXT: Color32 = theme::TEXT_PRIMARY;
const SEPARATOR: Color32 = theme::BORDER;
/// Height of the top bar's **content area** — the box the three triggers are
/// laid out in, not the near-black strip the user sees.
///
/// The strip is this plus [`TOPBAR_MARGIN_Y`]: the frame's vertical inner
/// margins are painted in the fill, so the visible bar is 6 px taller than the
/// number here. Both are needed and they are deliberately separate — see the
/// note on the panel in [`show`].
///
/// `pub(crate)`, like [`LEFT_PANEL_W`], so the layout tests can measure the
/// content area against the bars that bound it rather than against a copy of
/// their heights.
///
/// **21, not 26, and the five pixels went to the content area.** The strip was
/// 32 px tall carrying a 16 px label, which is more chrome than a three-item
/// menu bar needs on a 414 px window; it is 27 px now. Nothing about the labels
/// changed with it — the font is still [`TOPBAR_FONT_SIZE`] and the triggers are
/// *taller* than they were, because [`TRIGGER_H`] is this constant and the row
/// therefore fills the bar instead of sitting at the top of it. See
/// `the_top_bar_labels_sit_on_the_strips_centre_line`, which is what the old
/// 26 px bar failed.
pub(crate) const TOPBAR_H: f32 = 21.0;
/// Height of the status bar's content, under its 1 px rule
/// ([`STATUS_RULE_H`]): the bar's whole height is the top bar's
/// ([`STATUS_BAR_OUTER_H`]), and this is what is left of it for the one line it
/// carries.
///
/// **One line, one height, in every state (D10).** The bar used to be three
/// lines tall (an indicator over a two-line notice) and to carry its text at
/// the top of that. It is now exactly as tall as the top bar, every message and
/// indicator is one line ([`render_status_row`]), and that line is centred on
/// the bar's centre line.
pub(crate) const STATUS_BAR_H: f32 = STATUS_BAR_OUTER_H - STATUS_RULE_H;
/// The 1 px rule along the top of the status bar, inside its height.
///
/// `pub(crate)` because a window's bottom edge sits **on** it
/// (`ui::window::full_area_rect`): the window's border and the rule are one
/// pixel row, not two.
pub(crate) const STATUS_RULE_H: f32 = 1.0;
/// Font size of the status message and the indicators.
///
/// 11 px, down from 11.5, so that every message fits one line beside the
/// countdown and the padlock in the 599 px window (D10). Above the 10.5 px
/// floor secondary text keeps everywhere else.
pub(crate) const STATUS_FONT: f32 = 11.0;
/// Font size of the auto-lock countdown.
const COUNTDOWN_FONT: f32 = 11.0;
/// Padding to the right of the auto-lock countdown.
const COUNTDOWN_PAD_X: f32 = 6.0;
/// Padding to the left of the first thing on the line.
const STATUS_PAD_X: f32 = 6.0;
/// Minimum gap between two things on the line: the indicator and the message,
/// the message and the padlock.
const STATUS_GAP: f32 = 8.0;
/// Fixed width of the note-list panel: 24 % of the 599 px window.
///
/// This is the width of the panel's *content* area, which is what a row inside
/// it is laid out against — `SidePanel::exact_width` forces the content ui to
/// this minimum, so the frame's 3 px margins sit outside it and the panel
/// occupies `LEFT_PANEL_W + 6` px of the window.
///
/// `pub(crate)` so `note_list`'s geometry tests can measure their own row
/// against the width the panel actually gives them.
pub(crate) const LEFT_PANEL_W: f32 = 144.0;
/// The left panel frame's horizontal inner margin, both sides together.
///
/// `Panel::exact_size` is the panel's *outer* size, so the margin has to be
/// added to [`LEFT_PANEL_W`] to leave that much content — see `render_content`.
///
/// 8, not 6, and the two extra pixels are the ones the frame's stroke used to
/// take. The divider is painted over the panel's right edge now rather than
/// stroked around all four of them (see `render_content`), so the panel's
/// footprint and the x its content starts at are both unchanged — what went is
/// the pixel the stroke took off the *top*, between the top bar and the
/// toolbar.
const LEFT_PANEL_MARGIN_X: f32 = 8.0;
/// The left panel's whole footprint: its content plus the margins either side.
///
/// What `Panel::exact_size` is given — that call wants the panel's *outer* size
/// — and the x the editor column therefore starts at, which is what a test
/// scoped to "the editor" has to measure against. [`LEFT_PANEL_W`] is the
/// panel's content width and is 8 px short of it: a gap that held nothing until
/// the panel's divider was painted into it rather than stroked by its frame
/// (see `render_content`), at which point a line segment in that band started
/// reading as a caret to `note_editor`'s `caret_and_selection`.
pub(crate) const LEFT_PANEL_OUTER_W: f32 = LEFT_PANEL_W + LEFT_PANEL_MARGIN_X;
/// Width of the rule down the right-hand edge of the left panel.
///
/// One pixel, in [`SEPARATOR`] — exactly what the frame's stroke drew before it
/// was painted by hand. It is painted *over* the panel's own margin rather than
/// allocated beside it, so it costs the layout nothing.
///
/// `pub(crate)` because an in-scope window's left edge sits **on** it
/// (`ui::window::full_area_rect`), so the window's border and this divider are
/// one line rather than two side by side.
pub(crate) const LEFT_PANEL_DIVIDER_W: f32 = 1.0;
/// The top bar frame's vertical inner margin on **one** side.
///
/// The number the frame itself is given, and it is given the same one twice.
/// That is load-bearing rather than tidy: the triggers are centred in the bar's
/// *content* box, so the content box's centre line is the strip's centre line
/// only while the margin above it equals the margin below it. A frame built
/// from two literals is a frame in which one of them can be changed on its own,
/// and the label would then be painted off-centre again in a way nothing but a
/// screenshot would show. `the_top_bar_labels_sit_on_the_strips_centre_line`
/// measures the result, and this constant is what stops it being wrong in the
/// first place.
const TOPBAR_MARGIN_HALF: i8 = 3;
/// The top bar frame's vertical inner margin, top and bottom together.
///
/// Derived from [`TOPBAR_MARGIN_HALF`] rather than written out, so the pixels
/// the layout reserves and the pixels the frame paints cannot disagree.
const TOPBAR_MARGIN_Y: f32 = TOPBAR_MARGIN_HALF as f32 * 2.0;
/// The top bar's whole height: its content area and both margins.
///
/// What `Panel::exact_size` is given, and where the note area starts — which is
/// why `ui::window::full_area_rect` reads it rather than adding the two up again.
pub(crate) const TOPBAR_OUTER_H: f32 = TOPBAR_H + TOPBAR_MARGIN_Y;
/// The status bar's whole height, its 1 px rule included: what
/// `Panel::exact_size` is given, in every state — **the top bar's whole height**
/// (27 px), by decision D10.
///
/// One fixed height is what lets nothing outside the bar move when a message,
/// an indicator or the countdown changes
/// (`ui::frame::tests::status_changes_move_nothing_outside_the_status_bar`), and
/// it is where `ui::window::full_area_rect` measures a window's bottom edge
/// from.
pub(crate) const STATUS_BAR_OUTER_H: f32 = TOPBAR_OUTER_H;

/// Renders the main vault window into `ui`.
///
/// Takes the root [`egui::Ui`] rather than the [`egui::Context`], for the
/// reason given on [`crate::ui::lock_screen::show`]: egui 0.34 replaced
/// `SidePanel`/`TopBottomPanel` with one `Panel` type and moved every panel on
/// to `show(ui, ..)`. The dialogs and the shortcut dispatcher still take the
/// context, which `ui.ctx()` supplies.
/// Whether the rest of this frame must not be drawn because Lock was just
/// pressed with a job out (`App::request_lock`).
///
/// The press is handled part-way through a frame — by a shortcut, a menu item
/// or a dialog button — and everything this function would draw after that
/// point is the vault. Stopping here, and asking for the next frame at once,
/// means the frame that handled the press is the last one with the vault in
/// it, and it is not finished: the note list and the editor are never painted
/// in it.
///
/// # Why [`show`] calls this four times, and why the second call matters
///
/// Verified, and deliberately left as it is (`UI_AUDIT_01.md` §3, removed in #222). The question
/// was whether the top bar can be painted on a frame in which the lock has
/// already been deferred — with the Exchange items, which are not gated on a
/// vault being open, looking live while the vault is gone. It cannot, and the
/// calls are each load-bearing for a different entry point:
///
/// * **A shortcut** (`Ctrl+L`) defers the lock inside `handle_shortcuts`, and
///   the **first** call returns before anything at all is drawn.
/// * **A dialog** defers it inside `render_dialogs` — the
///   `SaveFailedLockConfirm` arm, through `App::request_lock` — and the
///   **second** call sits between `render_dialogs` and the top bar, so `show`
///   returns before the bar is built. This is the one an audit is likely to
///   miss: reading the first call alone makes the bar look reachable.
/// * **A top-bar item** cannot reach it by a different mechanism:
///   `render_topbar` collects the pressed item into a local and calls
///   `apply_topbar_action` only *after* the whole bar has been drawn, so every
///   item in that bar was painted while the vault was still open. The **third**
///   call then stops the status bar and everything under it.
/// * **The status bar's padlock** — where the Security menu's Lock went — is the
///   **fourth**, and it is the same shape as the third one layer down:
///   `render_status_row` reports the click and `show` runs
///   `cmd_lock_with_save` after the panel closure has returned, so the bar that
///   carries the padlock is painted while the vault is still open, and this call
///   stops the note list and the editor being painted after it.
///
/// So there is no frame in which the bar is painted with the vault already gone.
/// egui's interaction snapshot — a press lands from the *previous* frame's
/// widget state — would also make such a frame harmless, but nothing here needs
/// that argument, and an earlier draft of this conclusion rested on it while
/// getting the guard count wrong.
///
/// # The pass it stops is never presented
///
/// Stopping keeps vault content out of the pass, but on its own it made that
/// pass a **blank frame**: the first call returns before any panel is drawn, so
/// what reached the screen was the bare background for the whole window, and
/// the Locking screen only appeared on the frame after (symptom: the window
/// "blinks" on a lock). The same was true of a lock with nothing running —
/// `App::lock` sets [`crate::app::AppScreen::Lock`] at once, this function did
/// not stop for it, and the rest of the pass drew a main window with the vault
/// already wiped (an empty list, "Select a note") before the lock screen.
///
/// So it stops for any screen that is not the main window, and the pass it
/// stops is discarded: egui runs the pass again at once, the screen is now
/// Locking (or Lock), and that pass — complete, with no vault content in it —
/// is the one presented. Both properties hold together: no pass draws vault
/// content after the vault is gone, and no presented frame is blank. See
/// `ui::frame`, which would discard the pass on the screen change anyway; the
/// call here says so at the place it matters.
fn stop_drawing_for_a_deferred_lock(ctx: &egui::Context, app: &crate::app::App) -> bool {
    if app.screen != crate::app::AppScreen::Main {
        ctx.request_discard("the vault locked part-way through the pass");
        return true;
    }
    false
}

pub fn show(ui: &mut egui::Ui, app: &mut crate::app::App) {
    let ctx = ui.ctx().clone();
    let ctx = &ctx;
    app.clear_status_if_expired();
    // One frame, when the message is due to go — not four a second for as long
    // as it is up. The string does not change while it is on screen, so every
    // frame between now and its expiry would repaint the whole window to no
    // effect. See `App::status_expires_in`.
    if !app.status_message.is_empty() {
        if let Some(left) = app.status_expires_in() {
            ctx.request_repaint_after(left);
        }
    }
    handle_shortcuts(ctx, app);
    if stop_drawing_for_a_deferred_lock(ctx, app) {
        return;
    }
    render_dialogs(ctx, app);
    if stop_drawing_for_a_deferred_lock(ctx, app) {
        return;
    }

    // ── Top bar (replaces separate title + toolbar) ───────────────────────────
    //
    // `Panel::top(..).exact_size(..)` replaces `TopBottomPanel::top(..)
    // .exact_height(..)`: egui 0.34 unified the four panel builders into one
    // `Panel`, and `exact_width`/`exact_height` into one `exact_size` measured
    // along whichever axis the panel grows on — the vertical one here.
    //
    // The margins are added on top, because the two spell the size from
    // opposite ends. `exact_height` forced the *content* to that height and let
    // the frame's margins grow the footprint outside it; `exact_size` is the
    // *outer* size, out of which the frame's margins (and its border) come. So
    // `TOPBAR_H + TOPBAR_MARGIN_Y` is what keeps this bar's content the
    // `TOPBAR_H` its labels are laid out for, inside the 27 px strip the user
    // sees. The strip was 32 px: see `TOPBAR_H` for where the five pixels went.
    egui::Panel::top("agamemlock_topbar")
        .exact_size(TOPBAR_OUTER_H)
        // No separator line under the bar. A panel paints one by default, in
        // `widgets.noninteractive.bg_stroke` — [`theme::BORDER`] — and it comes
        // out of the `exact_size` this bar reserves: the near-black strip was
        // painted 31 px tall in its own 32 px, with the missing pixel a light
        // grey rule under it. Together with the note panel's own 1 px top
        // border that was a two-pixel pale seam between the bar and the toolbar
        // under it, which is the gap the toolbar was reported to float below.
        // The bar does not need a rule: it is near-black against a white page
        // and against the note panel's grey. `the_header_row_sits_under_the_top_bar`
        // measures what is left between the two, which is nothing.
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(theme::TOPBAR_FILL)
                .inner_margin(egui::Margin {
                    left: 4,
                    right: 4,
                    // The same number twice, from one constant: see
                    // [`TOPBAR_MARGIN_HALF`].
                    top: TOPBAR_MARGIN_HALF,
                    bottom: TOPBAR_MARGIN_HALF,
                }),
        )
        .show(ui, |ui| {
            render_topbar(ui, app);
        });

    if stop_drawing_for_a_deferred_lock(ctx, app) {
        return;
    }

    // ── Status bar ────────────────────────────────────────────────────────────
    //
    // Collected out of the panel closure rather than acted on inside it: see
    // below, and `stop_drawing_for_a_deferred_lock`.
    let mut lock_pressed = false;
    // One height, always: [`STATUS_BAR_OUTER_H`]. The bar used to be 21 px and
    // open to 47 px for a security notice or an indicator, and every switch
    // between the two re-laid-out the note list and the editor 26 px taller or
    // shorter — a whole-window jump each time a notice came or went.
    egui::Panel::bottom("agamemlock_status")
        .exact_size(STATUS_BAR_OUTER_H)
        // A panel now paints a separator line on its inner edge by default.
        // This bar draws its own rule, one pixel of the height it reserves for
        // it, and two lines a pixel apart is not what the design asks for.
        .show_separator_line(false)
        .frame(egui::Frame::NONE.fill(BG))
        .show(ui, |ui| {
            // Measured off the panel's own rectangle, not allocated through
            // the layout: an allocation is followed by the item spacing, and
            // the line would be centred in a row a few pixels short of the
            // bar.
            let bar = ui.max_rect();
            let (rule, row) = bar.split_top_bottom_at_y(bar.top() + STATUS_RULE_H);
            ui.painter().rect_filled(rule, 0.0, SEPARATOR);
            lock_pressed = render_status_row(ui, app, row);
        });

    // The bar's padlock — where Security → Lock went. Collected while the bar is
    // drawn and run **after** it, the way `render_topbar` runs a menu item after
    // the whole bar has been painted: a lock applied part-way through building
    // the bar would leave the rest of it painted with the vault already gone.
    if lock_pressed {
        cmd_lock_with_save(app);
    }
    if stop_drawing_for_a_deferred_lock(ctx, app) {
        return;
    }

    // ── Content ───────────────────────────────────────────────────────────────
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(BG))
        .show(ui, |ui| {
            render_content(ui, app);
        });
}

#[allow(clippy::too_many_lines)]
fn render_content(ui: &mut egui::Ui, app: &mut crate::app::App) {
    // `exact_size` on a left panel is the width — see the note on the top bar
    // above for why the margins are added rather than assumed.
    //
    // The divider is painted after the panel rather than drawn as the frame's
    // stroke, and the reason is the row at the top of it. egui 0.31 put a
    // frame's stroke width into `Frame::total_margin`, so an all-round 1 px
    // stroke cost a pixel on *every* side — including the top, where it put a
    // pale line between the top bar and the note toolbar that no margin could
    // close: `inner_margin.top` was already 0 and the gap was the border
    // itself. A `Frame` has one stroke for all four sides, so the only way to
    // keep the divider and lose the top edge is to stop asking the frame for
    // it. [`LEFT_PANEL_MARGIN_X`] absorbed the two pixels the stroke used to
    // take, so the panel is the same width it was, its content starts at the
    // same x, and the five header buttons — whose widths sum to exactly
    // [`LEFT_PANEL_W`] — still fit the row they are asserted against.
    let panel = egui::Panel::left("note_list_panel")
        .exact_size(LEFT_PANEL_OUTER_W)
        .resizable(false)
        // The panel's own separator would be a second rule beside the one
        // painted below, which is what has always drawn this divider.
        .show_separator_line(false)
        .frame(
            egui::Frame::NONE
                .fill(theme::PANEL_LEFT)
                // `top: 0`, and now with nothing above it: the note toolbar
                // sits flush against the bottom of the top bar. It was 4, so
                // the five buttons floated five pixels below the chrome with
                // the page showing through the gap; then 0, which left the
                // frame's own border and the bar's separator line — two pixels
                // of pale grey — and a toolbar separated from the bar above it
                // by a band of anything reads as neither part of the chrome nor
                // part of the list. `the_header_row_sits_under_the_top_bar`
                // measures what is left, which is nothing.
                //
                // `bottom: 1` is the pixel the stroke used to take at the
                // bottom of the panel, kept so that the note list is the same
                // height it has always been.
                .inner_margin(egui::Margin {
                    left: 4,
                    right: 4,
                    top: 0,
                    bottom: 1,
                }),
        )
        .show(ui, |ui| {
            crate::ui::note_list::show(ui, app);
        });

    // The divider: [`LEFT_PANEL_DIVIDER_W`] down the panel's right edge, in the
    // same [`SEPARATOR`] the frame's stroke drew it in.
    //
    // A `vline` rather than a filled rectangle, which is both how egui paints
    // its own panel separators and what keeps this line out of the way of the
    // tests. Four of them identify a scrollbar as the only tall, narrow
    // *rectangle* in a screen — `a_short_note_shows_no_scrollbar` and its three
    // siblings — and a 1 px rectangle 361 px tall is exactly that shape. A line
    // segment is not a `Shape::Rect` at all, so the divider cannot be mistaken
    // for a scrollbar by a heuristic that was right about everything else.
    //
    // The clip rectangle is its own because the parent `Ui`'s no longer covers
    // the panel once the panel has claimed it.
    let edge = egui::Rect::from_min_max(
        egui::pos2(
            panel.response.rect.right() - LEFT_PANEL_DIVIDER_W,
            panel.response.rect.top(),
        ),
        panel.response.rect.max,
    );
    ui.painter().with_clip_rect(edge).vline(
        edge.right() - LEFT_PANEL_DIVIDER_W / 2.0,
        edge.y_range(),
        Stroke::new(LEFT_PANEL_DIVIDER_W, SEPARATOR),
    );

    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(BG).inner_margin(egui::Margin::ZERO))
        .show(ui, |ui| {
            // D1: an in-scope window covers this whole column — the titlebar,
            // the editor and its counter — so behind one nothing of the note
            // is drawn at all. Not drawn rather than drawn and covered: a note
            // that is not on screen cannot be clicked, selected, scrolled or
            // read through the window, and the frame that opens a window does
            // not lay out a 9,999-character note nobody can see. The editor's
            // state (its buffer, caret, scroll offset and undo history) lives
            // in `App` and in egui's memory, not in the drawing, so it is
            // exactly where it was the moment the window closes.
            if app.window_open() {
                return;
            }
            render_note_titlebar(ui, app);
            egui::Frame::NONE
                .fill(BG)
                .inner_margin(egui::Margin {
                    left: 6,
                    right: 6,
                    top: EDITOR_MARGIN_TOP_PX,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    crate::ui::note_editor::show(ui, app);
                });
        });
}

// ── Note titlebar ────────────────────────────────────────────────────────────

/// Slim bar above the editor: the note title, and when it was last modified.
///
/// The Edit, Save and Delete buttons that used to live here moved into the left
/// panel's header row, so this bar carries only what says *which* note is open
/// and *how current* it is — which is why it is still a 20 px bar — 26 px with its separator and the
/// spacing around it: in a 414 px window every row that carries nothing has to
/// give its height back to the editor.
///
/// BUG FIX: the row was laid out with a bare
/// `ui.with_layout(Layout::left_to_right(Align::Center), ..)`, and that claims
/// the whole editor panel. egui fills the cross axis of a centre-aligned
/// layout — `Layout::next_frame_ignore_wrap` raises the frame to
/// `available_rect.height()` when a horizontal layout is `Align::Center`
/// vertically — so this "slim" bar allocated all 342 px below the top bar. The
/// title ended up painted half-way down the editor panel on a slab of
/// [`theme::PANEL_LEFT`], the editor itself was left with a max rect of zero
/// height, and `note_editor`'s clip rectangle — which is derived from that max
/// rect — collapsed with it, so the `TextEdit` could not even be clicked.
/// `allocate_ui_with_layout` gives the row a bounded rectangle to centre
/// within, which is what `Ui::horizontal` does internally and what the dialog
/// button rows already switched to for the same reason.
fn render_note_titlebar(ui: &mut egui::Ui, app: &mut crate::app::App) {
    if app.selected_note_id.is_none() {
        return;
    }
    let title = selected_title(app).unwrap_or_default();
    let stamp = selected_note_modified_stamp(app);
    let in_edit = app.edit_mode;

    // Zeroed for the bar and the rule under it, and restored once both are
    // painted. `Frame::end` advances the cursor past its own rectangle *by*
    // `item_spacing.y`, so the gap this closes is one the frame adds on the way
    // out — which is why it has to be zero before `show`, not merely before the
    // rule is allocated.
    let previous_gap = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;

    egui::Frame::NONE
        .fill(theme::PANEL_LEFT)
        .inner_margin(egui::Margin::symmetric(6, TITLEBAR_MARGIN_Y))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), TITLEBAR_H),
                // Right-to-left on the outside so the timestamp is measured and
                // reserved *first*: laid out after the title it would be the
                // element that loses its space to a long one, and the fact the
                // bar exists to report would be the fact that fell off it.
                egui::Layout::right_to_left(egui::Align::Center),
                |ui| {
                    if let Some(stamp) = stamp {
                        ui.label(
                            RichText::new(stamp)
                                .size(TITLEBAR_STAMP_FONT)
                                .color(theme::TEXT_DIM),
                        );
                    }
                    // The tag, immediately left of the timestamp — reserved
                    // before the title for the same reason the stamp is.
                    section_indicator(ui, app, in_edit);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        if in_edit {
                            // The title is editable exactly while the body is:
                            // one Save writes both. `char_limit` is the model's
                            // own `MAX_TITLE_LEN`, so an over-long title cannot
                            // even be typed, let alone submitted.
                            //
                            // SECURITY (`SEC-01`): one id per edit session, as
                            // the body's `editor_id` has, so egui's undo history
                            // for this box starts empty on every note. Under a
                            // fixed id, Ctrl+Z in one note's title brought back
                            // the title typed into another, and Save wrote it.
                            ui.add(
                                egui::TextEdit::singleline(&mut app.edit_title_buffer)
                                    .id(egui::Id::new((
                                        "note_title_edit",
                                        app.selected_note_id,
                                        app.edit_session_generation,
                                    )))
                                    .font(egui::FontId::proportional(TITLEBAR_TITLE_FONT))
                                    .text_color(TEXT)
                                    .char_limit(MAX_TITLE_LEN)
                                    .margin(Vec2::new(3.0, 0.0))
                                    .desired_width(TITLEBAR_EDIT_W),
                            );
                            // Undo, immediately right of the title box, so it
                            // reads as belonging to the note that is open for
                            // editing. Edit mode only: in view mode nothing the
                            // user does reaches the note, so there is nothing
                            // to take back.
                            //
                            // Enabled from the history itself, so the glyph says
                            // whether there is anything to take back. Disabled it
                            // is grey and reports no click, so the call below
                            // does not run at all.
                            if undo_button(ui, app.edit_history.can_undo()) {
                                crate::ui::note_editor::request_undo(ui.ctx(), app);
                            }
                            // Redo sits immediately right of Undo, on the same
                            // terms: edit mode only, the same exact box so the
                            // pair cannot grow the bar between them, and the same
                            // enabled rule read from the other end of the
                            // history.
                            if redo_button(ui, app.edit_history.can_redo()) {
                                crate::ui::note_editor::request_redo(ui.ctx(), app);
                            }
                            if !app.edit_title_error.is_empty() {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&app.edit_title_error)
                                            .size(TITLEBAR_STAMP_FONT)
                                            .color(theme::DANGER),
                                    )
                                    .truncate(),
                                );
                            }
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(&title)
                                        .size(TITLEBAR_TITLE_FONT)
                                        .color(TEXT)
                                        .strong(),
                                )
                                .truncate(),
                            );
                        }
                    });
                },
            );
        });

    // The rule sits **flush** against the bottom edge of the grey titlebar
    // frame. It is a 1 px strip filled with `SEPARATOR`, allocated with the
    // item spacing zeroed, which is the technique the status bar already uses
    // for its own rule.
    //
    // It was `ui.add(Separator::default().horizontal().spacing(0.0))`. A
    // `Separator` allocates no height at `spacing(0.0)` but the `Ui` still puts
    // its `item_spacing.y` — egui's default 3 px — above it, so the order down
    // the panel was: grey bar, 3 px of white, the rule. A white band between a
    // bar and the rule that is supposed to close it reads as a gap in the
    // chrome, not as spacing.
    //
    // The note body keeps a white margin above it — the editor frame's own 3 px
    // top inner margin — so what goes is the chrome gap, not the text's breathing
    // room. The editor and everything below it come up by 5 px:
    // `the_rule_gave_its_spacing_to_the_editor` records the number.
    let rule = ui
        .allocate_space(Vec2::new(ui.available_width(), TITLEBAR_RULE_H))
        .1;
    ui.painter().rect_filled(rule, 0.0, SEPARATOR);
    ui.spacing_mut().item_spacing.y = previous_gap;
}

/// The note's tag, in the titlebar, immediately left of the timestamp.
///
/// Four states, and what each one draws:
///
/// * **read mode, a tag set** — `#` and the tag's name, both in the tag's
///   colour, at [`TITLEBAR_TITLE_FONT`] — the title's size, not the smaller
///   stamp's. Not a control: it says which tag, and nothing happens on a click.
/// * **read mode, no tag** — nothing at all. No slot is allocated, so the title
///   and the stamp sit exactly where they sat before tags existed.
/// * **edit mode, no tag** — `t().section_add_label`, dim, as a control.
/// * **edit mode, a tag set** — the same `#Name` as read mode, as a control.
///
/// In edit mode one click opens [`section_picker`], which lists the seven and,
/// when a tag is set, "No tag" — so adding, changing and removing a tag are all
/// the same two clicks. What is picked goes into [`crate::app::App::edit_section`],
/// staged; Save commits it with the title and the body (`apply_pending_section`).
///
/// The name is always written out beside the colour: blue, indigo and violet are
/// hard to tell apart at this size, and the name is what tells them apart.
///
/// Painted into an exact rectangle, as the undo and redo buttons are, so it
/// cannot grow the bar; at most [`SECTION_TAG_MAX_W`] wide, eliding a long name
/// rather than pushing the title box off the row.
fn section_indicator(ui: &mut egui::Ui, app: &mut crate::app::App, in_edit: bool) {
    let shown = if in_edit {
        app.edit_section
    } else {
        app.selected_note_section()
    };
    if !in_edit && shown.is_none() {
        return;
    }
    let (text, color) = match shown {
        Some(section) => (
            zeroize::Zeroizing::new(format!("#{}", section_name(app, section))),
            theme::section_color(section),
        ),
        None => (
            zeroize::Zeroizing::new(t().section_add_label.to_owned()),
            theme::TEXT_DIM,
        ),
    };
    let galley = section_galley(
        ui,
        &text,
        TITLEBAR_TITLE_FONT,
        color,
        SECTION_TAG_MAX_W - 2.0 * SECTION_TAG_PAD_X,
    );
    let size = Vec2::new(galley.size().x + 2.0 * SECTION_TAG_PAD_X, TITLEBAR_H);
    let live = in_edit;
    let sense = if live {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    if live && resp.hovered() {
        ui.painter().rect_filled(rect, 2.0, theme::NOTE_HOVER_BG);
    }
    let pos = egui::pos2(
        rect.left() + SECTION_TAG_PAD_X,
        rect.center().y - galley.size().y / 2.0,
    );
    ui.painter().galley(pos, galley, color);
    if !live {
        return;
    }
    let resp = resp.on_hover_text(if shown.is_some() {
        t().tag_change_or_remove
    } else {
        t().tag_add
    });
    if let Some(picked) = section_picker(ui, app, &resp, "note_section_picker", shown, t().tag_none)
    {
        app.edit_section = picked.0;
    }
}

/// The name the open vault shows for `section` — its own, or the default.
fn section_name(app: &crate::app::App, section: crate::notes::model::Section) -> String {
    app.vault.as_ref().map_or_else(
        || section.default_name().to_owned(),
        |v| v.section_names.name(section).to_owned(),
    )
}

/// `text` laid out on one line, elided with `…` past `max_width`.
pub(crate) fn section_galley(
    ui: &egui::Ui,
    text: &str,
    font_size: f32,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        text.to_owned(),
        egui::FontId::proportional(font_size),
        color,
    );
    job.wrap = egui::text::TextWrapping {
        max_width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('\u{2026}'),
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The tag menu, below `anchor`, shared by the titlebar and the search bar's
/// filter so the two cannot list the tags differently.
///
/// The seven tags in their fixed order, each as `#Name` in its own colour, the
/// current one underlined; and, when one is current, an entry that takes it
/// away — "No tag" in the titlebar, "All tags" for the filter, both meaning
/// `None`. Returns a [`SectionPick`] on the frame an entry is clicked.
///
/// Built on the top bar's dropdown mechanics ([`egui::Popup`], toggled by the
/// anchor, closed by a click outside or by a pick) and its menu style.
pub(crate) fn section_picker(
    ui: &mut egui::Ui,
    app: &crate::app::App,
    anchor: &egui::Response,
    id_source: &str,
    current: Option<crate::notes::model::Section>,
    none_label: &str,
) -> Option<SectionPick> {
    use crate::notes::model::Section;
    let popup_id = ui.make_persistent_id(id_source);
    let mut picked: Option<SectionPick> = None;
    egui::Popup::from_toggle_button_response(anchor)
        .id(popup_id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(SECTION_MENU_W);
            style_menu(ui);
            for section in Section::ALL {
                let name = zeroize::Zeroizing::new(format!("#{}", section_name(app, section)));
                let mut text = RichText::new(name.as_str())
                    .size(MENU_FONT)
                    .color(theme::section_color(section));
                if current == Some(section) {
                    text = text.underline();
                }
                if ui
                    .add(egui::Button::new(text).min_size(Vec2::new(SECTION_MENU_W, 17.0)))
                    .clicked()
                {
                    picked = Some(SectionPick(Some(section)));
                }
            }
            if current.is_some() && menu_item(ui, none_label, true, TEXT) {
                picked = Some(SectionPick(None));
            }
        });
    if picked.is_some() {
        egui::Popup::close_id(ui.ctx(), popup_id);
    }
    picked
}

/// What a click in [`section_picker`] chose: a tag, or none.
///
/// A named wrapper rather than `Option<Option<Section>>`, where "nothing was
/// clicked" and "no tag was clicked" are two `None`s a reader has to count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SectionPick(pub Option<crate::notes::model::Section>);

/// Padding either side of the titlebar's tag text, inside its rectangle.
const SECTION_TAG_PAD_X: f32 = 3.0;
/// Widest the titlebar's tag may be. A twelve-character name of wide letters
/// is elided rather than allowed to push the title box off the row — see the
/// compile-time check below and `the_tag_indicator_fits_beside_the_title_editor`.
pub(crate) const SECTION_TAG_MAX_W: f32 = 110.0;
/// Width of a row of the tag menu.
const SECTION_MENU_W: f32 = 120.0;

/// The titlebar's undo button. Returns `true` when clicked.
///
/// Painted into an exact rectangle rather than built from `egui::Button`, for
/// the reason the note list's header row does the same: the bar is
/// [`TITLEBAR_H`] tall and a widget that sized itself to its own text and
/// padding would grow it, pushing the editor down the panel. An exact
/// [`UNDO_W`] × [`UNDO_H`] box cannot.
///
/// Frameless at rest, so it does not compete with the title box beside it; the
/// hover fill is what says it is a control.
///
/// `enabled` is `app.edit_history.can_undo()`. Disabled the glyph is
/// [`theme::DISABLED`], there is no hover fill, and the rectangle is allocated
/// with [`egui::Sense::hover`] so no click is ever reported — the state was
/// already in `EditHistory` and the button used to be drawn identically either
/// way, which left the one control in the window whose appearance said nothing
/// about whether pressing it would do anything.
/// The tooltip is the same in both states: it names the control, not whether
/// pressing it would do anything. `Sense::hover` still reports a hover, so a
/// disabled button explains itself as readily as a live one.
fn undo_button(ui: &mut egui::Ui, enabled: bool) -> bool {
    glyph_button(
        ui,
        UNDO_GLYPH,
        Vec2::new(UNDO_W, UNDO_H),
        UNDO_FONT,
        enabled,
    )
    .on_hover_text(t().undo_tooltip)
    .clicked()
}

/// The titlebar's redo button. Returns `true` when clicked.
///
/// Drawn exactly as [`undo_button`] is, and for the same reasons — an exact
/// [`REDO_W`] × [`REDO_H`] box, frameless at rest, hover fill to say it is a
/// control, and the same `enabled` rule. The two stay separate functions rather
/// than becoming one taking a glyph because each names its own tooltip and its
/// own constants; what they do share — the painting — is [`glyph_button`].
fn redo_button(ui: &mut egui::Ui, enabled: bool) -> bool {
    glyph_button(
        ui,
        REDO_GLYPH,
        Vec2::new(REDO_W, REDO_H),
        REDO_FONT,
        enabled,
    )
    .on_hover_text(t().redo_tooltip)
    .clicked()
}

/// The painting both titlebar glyph buttons share.
///
/// Painted into an exact rectangle rather than built from `egui::Button` for the
/// reason [`undo_button`] gives. Three states, and the enabled two are exactly
/// what the pair did before this took them over:
///
/// * **disabled** — [`theme::DISABLED`], no hover fill, [`egui::Sense::hover`] so
///   the click is never reported and the caller's `if` never runs.
/// * **enabled, at rest** — [`theme::TEXT_DIM`], no fill.
/// * **enabled, hovered** — [`theme::TEXT_PRIMARY`] over [`theme::NOTE_HOVER_BG`].
///
/// The rectangle is the same size in every state, so nothing in the bar moves as
/// a history appears or empties.
fn glyph_button(
    ui: &mut egui::Ui,
    glyph: &str,
    size: Vec2,
    font_size: f32,
    enabled: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let hovered = enabled && resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 2.0, theme::NOTE_HOVER_BG);
    }
    let color = if !enabled {
        theme::DISABLED
    } else if hovered {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_DIM
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        egui::FontId::proportional(font_size),
        color,
    );
    resp
}

/// Glyph of the undo button: U+21A9, a leftwards arrow with a hook.
///
/// Named rather than inlined so the geometry test measures the same glyph the
/// bar paints. Like the note list's `[⇅]`, it lives in the arrows block that
/// IBM Plex does not cover, so on Windows it resolves through the system
/// fallback face `app::install_fonts` registers behind the bundled ones.
pub(crate) const UNDO_GLYPH: &str = "\u{21A9}";
/// Width of the undo button.
pub(crate) const UNDO_W: f32 = 18.0;
/// Height of the undo button.
///
/// It has to fit inside [`TITLEBAR_H`] without growing the bar, which is what
/// `the_undo_button_fits_the_titlebar` checks.
pub(crate) const UNDO_H: f32 = TITLEBAR_H;
/// Font size of the undo glyph.
pub(crate) const UNDO_FONT: f32 = 12.0;

/// Glyph of the redo button: U+21AA, a rightwards arrow with a hook.
///
/// [`UNDO_GLYPH`]'s mirror image, and in the same arrows block, so everything
/// the note there says about the font fallback applies to this one too — which
/// is what `the_redo_glyph_is_one_the_bundled_faces_can_draw` checks.
pub(crate) const REDO_GLYPH: &str = "\u{21AA}";
/// Width of the redo button, matching [`UNDO_W`].
pub(crate) const REDO_W: f32 = UNDO_W;
/// Height of the redo button.
///
/// Like [`UNDO_H`], it has to fit inside [`TITLEBAR_H`] without growing the
/// bar — see `the_redo_button_fits_the_titlebar`.
pub(crate) const REDO_H: f32 = TITLEBAR_H;
/// Font size of the redo glyph, matching [`UNDO_FONT`].
pub(crate) const REDO_FONT: f32 = UNDO_FONT;

const _: () = {
    assert!(UNDO_H <= TITLEBAR_H);
    assert!(REDO_H <= TITLEBAR_H);
    // Comfortably inside the space the title editor leaves on a 449 px panel,
    // so the last-modified stamp on the right keeps its place — both buttons
    // included, since they sit side by side.
    assert!(TITLEBAR_EDIT_W + UNDO_W + REDO_W < 300.0);
    // …and with the tag at its widest beside them. The bar's content box is
    // 435 px (447 less two 6 px margins); the stamp takes about 65 of it and the
    // item gaps a few more, which leaves 360. The runtime half of this check —
    // with real glyphs — is `the_tag_indicator_fits_beside_the_title_editor`.
    assert!(TITLEBAR_EDIT_W + UNDO_W + REDO_W + SECTION_TAG_MAX_W < 350.0);
};

/// Inner height of the note titlebar, before its 2 px margins and the 1 px
/// separator under it.
///
/// This is the height the row is *allocated*, not a floor it may grow past: a
/// taller line of text expands it, nothing else does — which is why the
/// last-modified stamp is set smaller than the title rather than beside it at
/// the same size.
const TITLEBAR_H: f32 = 16.0;
/// The titlebar frame's vertical inner margin, on one side.
const TITLEBAR_MARGIN_Y: i8 = 2;
/// The rule under the titlebar.
const TITLEBAR_RULE_H: f32 = 1.0;
/// The editor frame's top inner margin, in the integer `egui::Margin` takes.
const EDITOR_MARGIN_TOP_PX: i8 = 3;
/// Font size of the note title in the titlebar.
const TITLEBAR_TITLE_FONT: f32 = 12.0;
/// Font size of the right-aligned last-modified stamp, and of the inline rename
/// error next to the title editor.
///
/// Smaller than [`TITLEBAR_TITLE_FONT`]: the stamp is secondary information and
/// has to sit inside [`TITLEBAR_H`] without growing the bar.
const TITLEBAR_STAMP_FONT: f32 = 10.0;
/// Width of the title editor shown in the titlebar in edit mode.
///
/// Comfortably over the widest 20-character title and well short of the panel,
/// so the timestamp on the right keeps its place.
const TITLEBAR_EDIT_W: f32 = 190.0;

/// The selected note's last-modified time, formatted `DD/MM/YY HH:MM` in this
/// machine's own timezone.
///
/// Falls back to `created_at` when `modified_at` is zero — a note written by a
/// build that did not set it — and returns `None` when neither carries a usable
/// timestamp, because "01/01/70" says less than an empty corner of the bar.
///
/// Rendered through [`crate::ui::dialogs::display_time`], like every other date
/// the application shows, so this stamp and the two in Vault Info cannot
/// disagree about what timezone a date is in. That is this machine's own local
/// time, and nothing chooses otherwise.
fn selected_note_modified_stamp(app: &crate::app::App) -> Option<String> {
    let note = app.selected_note()?;
    let ts = if note.modified_at == 0 {
        note.created_at
    } else {
        note.modified_at
    };
    crate::ui::dialogs::local_stamp(ts)
}

// ── B2 / F17: status message and auto-lock countdown ─────────────────────────

/// Draws the status row — one line, vertically centred in the bar — and
/// reports whether the padlock was clicked.
///
/// # What shares the line, and in what order (D10)
///
/// Everything is laid out from explicit rectangles, measured before anything is
/// painted, in this order of precedence:
///
/// 1. **The countdown**, right-aligned. One short fixed string; never loses its
///    space.
/// 2. **The padlock**, immediately left of it. A control a message could push
///    off the bar would not be a control.
/// 3. **The persistent indicator**, if one holds, at the left edge, in
///    [`theme::DANGER`] and **never shortened or hidden**: it is a condition that
///    lasts until something ends it, and the line is arranged around it rather
///    than the other way round.
/// 4. **The message**, in whatever is left between the indicator and the
///    padlock. Every message the application writes is worded to fit that space
///    with the countdown, the padlock *and* the longest indicator on the line
///    (`every_status_message_fits_one_line`); a message carrying text the
///    application did not write — an operating-system error — that still does
///    not fit is ended with `…` on its one line, and the whole of it is shown
///    while the pointer is over it. It never wraps and never grows the bar.
///
/// # Centred on the glyphs, not on the line box
///
/// The line is placed so that the **ink** of its letters — from the top of the
/// tallest ascender to the baseline, measured off the font (`ink_band`) — is
/// equidistant from the bar's rule and its bottom edge. A line box centred the
/// way `Align2::LEFT_CENTER` centres it sits visibly low, because a font's
/// ascent and descent are not equal; that, and the three-line bar it used to
/// sit at the top of, is what "the text is not centred" was.
fn render_status_row(ui: &mut egui::Ui, app: &crate::app::App, row: egui::Rect) -> bool {
    if row.width() <= 0.0 || row.height() <= 0.0 {
        return false;
    }
    debug_assert!(
        (row.height() - STATUS_BAR_H).abs() < 0.5,
        "the status row is one fixed height"
    );
    let clip = row.intersect(ui.clip_rect());
    let painter = ui.painter().with_clip_rect(clip);
    let centre_y = row.center().y;

    // ── 1. The countdown ──────────────────────────────────────────────────
    let countdown = autolock_countdown(app);
    let mut right = row.right() - COUNTDOWN_PAD_X;
    let rest_color = countdown
        .as_ref()
        .map_or(theme::TEXT_DIM, |(_, color)| *color);
    if let Some((text, color)) = countdown {
        let galley = status_galley(ui, text, COUNTDOWN_FONT, color, f32::INFINITY);
        let pos = egui::pos2(
            right - galley.size().x,
            centre_y - ink_centre(ui, COUNTDOWN_FONT),
        );
        right = pos.x;
        painter.galley(pos, galley, color);
    }

    // ── 2. The padlock ────────────────────────────────────────────────────
    let lock_w = lock_glyph_width(ui) + LOCK_PAD_X * 2.0;
    let lock_rect = egui::Rect::from_min_max(
        egui::pos2(right - LOCK_GAP - lock_w, row.top()),
        egui::pos2(right - LOCK_GAP, row.bottom()),
    );
    let locked = app.vault.is_some() && lock_glyph_button(ui, lock_rect, rest_color);
    let line_right = lock_rect.left() - STATUS_GAP;

    // ── 3. The indicator ──────────────────────────────────────────────────
    let mut left = row.left() + STATUS_PAD_X;
    if let Some(indicator) = app.indicator_text() {
        let galley = status_galley(ui, indicator, STATUS_FONT, theme::DANGER, f32::INFINITY);
        let pos = egui::pos2(left, centre_y - ink_centre(ui, STATUS_FONT));
        left += galley.size().x + STATUS_GAP;
        painter.galley(pos, galley, theme::DANGER);
    }

    // ── 4. The message ────────────────────────────────────────────────────
    if !app.status_message.is_empty() && line_right > left {
        let is_notice = app.status_message_secs > crate::app::DEFAULT_STATUS_SECS;
        let color = if is_notice {
            theme::WARNING
        } else {
            theme::SUCCESS
        };
        let width = line_right - left;
        let galley = status_galley(ui, app.status_message.clone(), STATUS_FONT, color, width);
        let pos = egui::pos2(left, centre_y - ink_centre(ui, STATUS_FONT));
        let elided = galley.elided;
        let rect = egui::Rect::from_min_size(pos, galley.size());
        painter.galley(pos, galley, color);
        if elided {
            // A message the application did not word — an operating-system
            // error — that did not fit: the whole of it, under the pointer.
            ui.interact(rect, ui.id().with("status_message"), egui::Sense::hover())
                .on_hover_text(app.status_message.as_str());
        }
    }

    locked
}

/// One line of status text at `size`, ended with `…` if it is wider than
/// `max_width` — never wrapped onto a second row.
fn status_galley(
    ui: &egui::Ui,
    text: String,
    size: f32,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job =
        egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_width);
    ui.fonts_mut(|f| f.layout_job(job))
}

/// The vertical centre of the ink of a line of proportional text at `size`,
/// measured from the top of its galley: halfway between the top of the tallest
/// letter (an ascender, or a capital) and the baseline.
///
/// Measured off the font rather than written down, because the faces are
/// files this repository ships and their metrics are theirs. `Hd` is the
/// reference: `H` is the cap height and `d` the ascender, and whichever is
/// taller is the top of every line of status text that has either.
pub(crate) fn ink_centre(ui: &egui::Ui, size: f32) -> f32 {
    let (top, bottom) = ink_band(ui, size);
    f32::midpoint(top, bottom)
}

/// The top of the tallest letter and the baseline of a line of proportional
/// text at `size`, measured from the top of its galley.
pub(crate) fn ink_band(ui: &egui::Ui, size: f32) -> (f32, f32) {
    let galley = ui.fonts_mut(|f| {
        f.layout_no_wrap(
            "Hd".to_owned(),
            egui::FontId::proportional(size),
            theme::TEXT_DIM,
        )
    });
    let mut top = f32::INFINITY;
    let mut bottom = f32::NEG_INFINITY;
    for row in &galley.rows {
        for g in &row.glyphs {
            let y = row.pos.y + g.pos.y + g.uv_rect.offset.y;
            top = top.min(y);
            bottom = bottom.max(y + g.uv_rect.size.y);
        }
    }
    if top.is_finite() && bottom.is_finite() {
        (top, bottom)
    } else {
        (0.0, galley.size().y)
    }
}

/// The bottom bar's padlock: the one control that locks the vault by hand.
///
/// It is where **Security → Lock** went. The menu item is gone; `Ctrl+L` is
/// unchanged, and both the key and this glyph run the same
/// [`cmd_lock_with_save`] — one function, so the two cannot come to mean
/// different things.
///
/// The glyph itself is exactly what the bar already carried: [`LOCK_GLYPH`] at
/// [`COUNTDOWN_FONT`], in the colour the countdown beside it is painted in, so
/// it goes red with the countdown inside the final minute. It used to be the
/// first character of the countdown *string*; it is now painted separately, one
/// [`LOCK_GAP`] to its left, which is the only thing about it that moved.
///
/// **Hovered it goes [`theme::GOLD`]** — the accent the application already uses
/// for the one hovered primary button, not a new colour. A glyph that is
/// identical in both states says nothing about being pressable, and this one now
/// is; the accent and the hand cursor are both answers to the same question,
/// because an 11 px glyph on a white bar has little room for one.
///
/// **There is no tooltip.** It used to carry "Lock the vault (Ctrl+L)", which is
/// a third answer to a question the other two have already answered, and an
/// 11 px control at the bottom edge of the window is one a pointer crosses on
/// the way to somewhere else — so the panel that popped up over the bar was
/// mostly shown to people who were not asking for it. The control is documented
/// where a user goes to be told what things are: Settings → Features Wiki names it
/// and the shortcut table carries `Ctrl+L`.
///
/// `ui.interact` rather than an allocated widget: the status row is laid out
/// from explicit rectangles — see [`render_status_row`] — so there is no cursor
/// here to allocate from, and the countdown's own place in the bar must not
/// depend on the order the two are built in.
///
/// Returns `true` when clicked. The caller runs the lock **after** the bar is
/// painted; [`stop_drawing_for_a_deferred_lock`] says why that matters.
fn lock_glyph_button(ui: &mut egui::Ui, rect: egui::Rect, rest_color: Color32) -> bool {
    let response = ui
        .interact(rect, ui.id().with("status_lock"), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let color = if response.hovered() {
        theme::GOLD
    } else {
        rest_color
    };
    // On the countdown's baseline — the line's own centre line (D10) — and
    // centred across the hit rectangle.
    let galley = status_galley(
        ui,
        LOCK_GLYPH.to_owned(),
        COUNTDOWN_FONT,
        color,
        f32::INFINITY,
    );
    let pos = egui::pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.center().y - ink_centre(ui, COUNTDOWN_FONT),
    );
    ui.painter()
        .with_clip_rect(rect.intersect(ui.clip_rect()))
        .galley(pos, galley, color);
    response.clicked()
}

/// Width [`LOCK_GLYPH`] lays out to at [`COUNTDOWN_FONT`].
///
/// Measured rather than written down: the glyph resolves through the system
/// fallback face on Windows (`app::install_fonts`), so its advance is not a
/// number this repository owns.
fn lock_glyph_width(ui: &egui::Ui) -> f32 {
    ui.fonts_mut(|f| {
        f.layout_no_wrap(
            LOCK_GLYPH.to_owned(),
            egui::FontId::proportional(COUNTDOWN_FONT),
            theme::TEXT_DIM,
        )
    })
    .size()
    .x
}

/// The padlock: U+1F512. The glyph the countdown has always been prefixed with,
/// named so that [`lock_glyph_button`] and the tests that find it on the bar are
/// looking at the same character.
pub(crate) const LOCK_GLYPH: &str = "\u{1F512}";
/// Padding either side of the padlock glyph inside its hit rectangle.
///
/// The glyph is unchanged; this is the room around it that makes an 11 px
/// character something a pointer can land on.
const LOCK_PAD_X: f32 = 4.0;
/// Gap between the padlock and the countdown it sits in front of.
const LOCK_GAP: f32 = 3.0;

/// The auto-lock countdown text and its colour, or `None` when the vault is
/// already locking.
///
/// Grey while more than a minute remains, red inside the final minute so the
/// user gets a clear warning before the vault locks itself.
///
/// **The padlock is no longer part of the string.** It used to be its first
/// character; it is now a control painted beside it — [`lock_glyph_button`] —
/// and a glyph inside a label cannot be clicked. The colour this returns is
/// what that glyph is painted in at rest, so the two still go red together.
/// How long until [`autolock_countdown`]'s label next changes, for a countdown
/// with `remaining` left: to the next whole minute while it reads in minutes,
/// to the next whole second inside the last one. The frame loop asks for one
/// frame then and none before it (`App::logic`).
///
/// A few milliseconds past the boundary, so the frame it asks for is on the far
/// side of it — a frame that lands a hair early would find the label unchanged
/// and have to ask again.
#[must_use]
pub(crate) fn countdown_label_changes_in(remaining: std::time::Duration) -> std::time::Duration {
    const PAST_THE_BOUNDARY: std::time::Duration = std::time::Duration::from_millis(5);
    let secs = remaining.as_secs();
    let boundary = if secs >= 60 {
        std::time::Duration::from_secs(secs / 60 * 60)
    } else {
        std::time::Duration::from_secs(secs)
    };
    remaining.saturating_sub(boundary) + PAST_THE_BOUNDARY
}

fn autolock_countdown(app: &crate::app::App) -> Option<(String, Color32)> {
    countdown_label(app.autolock.time_until_lock())
}

/// The countdown's label and colour for `remaining`, or `None` once it is up.
pub(crate) fn countdown_label(remaining: std::time::Duration) -> Option<(String, Color32)> {
    let secs = remaining.as_secs();
    let mins = secs / 60;
    if mins > 0 {
        Some((
            fill(t().autolock_countdown_min, &[("m", &mins)]),
            theme::TEXT_DIM,
        ))
    } else if secs > 0 {
        // Inside the last minute the countdown goes red: the vault is about to
        // lock and anything unsaved in the editor is one keystroke from being
        // saved instead.
        Some((
            fill(t().autolock_countdown_sec, &[("s", &secs)]),
            theme::DANGER,
        ))
    } else {
        None
    }
}

// ── Top bar ───────────────────────────────────────────────────────────────────

/// Font size shared by the three dropdown triggers.
const TOPBAR_FONT_SIZE: f32 = 12.5;
/// Horizontal padding inside a trigger's hit rectangle, each side.
///
/// Measured from the **resting** label, which is the one the user sees at rest
/// and therefore the one the spacing is read off — see [`dropdown_trigger`].
/// Two of these plus [`TRIGGER_GAP_X`] is the whole of the gap between one
/// painted label and the next, in every pair, whatever the labels are.
const TRIGGER_PAD_X: f32 = 7.0;
/// Horizontal gap between one trigger's hit rectangle and the next.
///
/// 2 px rather than the 1 it was, which is not a change to the spacing: the hit
/// rectangles used to be measured with the heavier font and the labels painted
/// in the lighter one, so a trigger's rectangle stood ~0.6 px proud of its own
/// label on each side and the visible gaps came out 16.2 px and 15.9 px. They
/// are 16.0 px each now — `TRIGGER_PAD_X * 2 + TRIGGER_GAP_X` — which is what
/// both of them were rounding to. See `the_two_gaps_between_the_top_bar_labels_are_equal`.
const TRIGGER_GAP_X: f32 = 2.0;
/// Height of a trigger's hit rectangle.
///
/// [`TOPBAR_H`] itself, so the row of triggers fills the bar's content box
/// rather than sitting at the top of it, and the label's centre line is
/// therefore the strip's centre line.
///
/// It was 19 px in a 26 px content box, and that is the whole of what made the
/// bar look wrong: `ui.horizontal` lays its row out at the top of the space it
/// is given, so the label was centred in the first 19 px of a 32 px strip and
/// sat 4.5 px from the top edge against 11.5 px from the bottom. Pinning this
/// to the content height is the fix, and it buys a *larger* click target than
/// the thinner bar started with.
const TRIGGER_H: f32 = TOPBAR_H;
/// Font size of a dropdown menu item.
const MENU_FONT: f32 = 12.5;
/// Width of the dropdown panels.
const MENU_W: f32 = 158.0;

/// Everything the top bar can ask for.
///
/// The menus collect one of these while they are drawn and hand it back, so an
/// item closure never has to hold a mutable borrow of `App` across the popup.
/// The two triggers that are no longer menus collect one the same way, and for
/// a second reason: `render_topbar` runs the action only after the whole bar has
/// been painted, which is what keeps a deferred lock from being applied
/// half-way through building it — see [`stop_drawing_for_a_deferred_lock`].
#[derive(Clone, Copy)]
enum TopbarAction {
    // Exchange
    Send,
    Get,
    Identity(crate::app::IdentityTab),
    /// Exchange → Add Contact: the Contacts tab with the form already open.
    AddContact,
    /// Settings: the whole window, straight from the trigger.
    ///
    /// The trigger was named Security; it was renamed Settings when it absorbed
    /// the Info trigger (UI pass 3, D2), whose Vault Info, Shortcuts, Features
    /// Wiki and About are now all reached from the Settings window. Ctrl+P
    /// opens the same window.
    Settings,
}

fn render_topbar(ui: &mut egui::Ui, app: &mut crate::app::App) {
    use crate::app::IdentityTab;

    let has_note = app.selected_note_id.is_some();
    let unlocked = app.vault.is_some();

    let mut action: Option<TopbarAction> = None;

    ui.horizontal(|ui| {
        // Minimal horizontal spacing: the three triggers read as one group.
        ui.spacing_mut().item_spacing.x = TRIGGER_GAP_X;

        if let Some(a) = dropdown(ui, "topbar_exchange", t().topbar_exchange, |ui| {
            // Send needs a note to send; the rest stand alone.
            if menu_item(ui, t().exchange_send, has_note, TEXT) {
                return Some(TopbarAction::Send);
            }
            if menu_item(ui, t().exchange_get, true, TEXT) {
                return Some(TopbarAction::Get);
            }
            if menu_item(ui, t().exchange_my_identity, true, TEXT) {
                return Some(TopbarAction::Identity(IdentityTab::MyIdentity));
            }
            if menu_item(ui, t().exchange_contacts, true, TEXT) {
                return Some(TopbarAction::Identity(IdentityTab::Contacts));
            }
            if menu_item(ui, t().exchange_add_contact, true, TEXT) {
                return Some(TopbarAction::AddContact);
            }
            None
        }) {
            action = Some(a);
        }

        // Settings is a trigger, not a menu: a click opens the Settings window
        // itself, which carries everything the old Security and Info triggers
        // reached — the four Security rows, the help row (Shortcuts, Features
        // Wiki, About) and the Vault Info block. `is_open` is `false` because
        // there is no popup to be open: the heavier label is the hover state
        // alone. See [`dropdown_trigger`].
        //
        // Gated on a vault being open: every row in the window acts on the
        // open vault or reports on it.
        if dropdown_trigger(ui, t().settings_title, false).clicked() && unlocked {
            action = Some(TopbarAction::Settings);
        }
    });

    if let Some(action) = action {
        apply_topbar_action(app, action);
    }
}

/// Draws one trigger label and, while it is open, its dropdown panel.
///
/// The popup closes when an item is picked, when the user clicks anywhere else,
/// or on Escape.
///
/// egui 0.32 replaced `popup::popup_below_widget` and the `Memory`
/// open/toggle/close calls beside it — all of which are now private — with the
/// [`egui::Popup`] builder. The three behaviours this function depended on are
/// each still spelled out, rather than inherited:
///
/// * **Toggled by the trigger.** `from_toggle_button_response` keeps the open
///   state in egui's memory and flips it on a click of `response`, which is
///   exactly what the `toggle_popup` call did.
/// * **Below the trigger, left-aligned.** `RectAlign::BOTTOM_START` is the
///   builder's default and is where `popup_below_widget` put it.
/// * **A click inside does not close it.** `CloseOnClickOutside` matches the
///   old function; the default for the new builder is `CloseOnClick`, which
///   would close the menu under a click that a `menu_item` is about to report,
///   before this function had a chance to read it. Picking an item still closes
///   the menu — explicitly, below, as before.
fn dropdown<T>(
    ui: &mut egui::Ui,
    id_source: &str,
    label: &str,
    add_items: impl FnOnce(&mut egui::Ui) -> Option<T>,
) -> Option<T> {
    // Read before the trigger is drawn: the label is laid out in the heavier
    // font while its menu is open, so the trigger needs this frame's answer.
    let popup_id = ui.make_persistent_id(id_source);
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);

    let response = dropdown_trigger(ui, label, is_open);

    let mut picked: Option<T> = None;
    egui::Popup::from_toggle_button_response(&response)
        .id(popup_id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            ui.set_min_width(MENU_W);
            style_menu(ui);
            picked = add_items(ui);
        });
    if picked.is_some() {
        egui::Popup::close_id(ui.ctx(), popup_id);
    }
    picked
}

/// The trigger label itself: no frame, no ring, no stroke.
///
/// The bar is a near-black strip ([`theme::TOPBAR_FILL`]), so the label is white
/// ([`theme::TEXT_ON_DARK`]) in every state. Hovering — or an open menu — is
/// answered by weight alone: the label switches to the medium cut of the font,
/// because egui has no synthetic bold and the heavier weight has to come from a
/// real family.
///
/// # Why the rectangle is measured with the *resting* font
///
/// It used to be measured with the heavier one, on the argument that the label
/// must not shift under the pointer. The rectangle cannot make it shift either
/// way: the label is painted at `rect.center()` with `Align2::CENTER_CENTER`,
/// and the rectangle is built from one font in both states, so neither the
/// label nor its neighbours move when the weight changes. What the choice of
/// font *does* decide is the gap the user sees, because the gap runs between
/// painted labels and not between hit rectangles. Measured with the heavier
/// font, each rectangle stood half of `strong − rest` proud of its own label on
/// each side — 0.58 px for `Exchange`, 0.64 for `Security`, 0.30 for `Info` —
/// so the two gaps came out 16.2 px and 15.9 px. Measured with the resting
/// font, every gap is `TRIGGER_PAD_X * 2 + TRIGGER_GAP_X` exactly, whatever the
/// labels happen to be.
///
/// The heavier label still has to fit inside the rectangle, or the pressed wash
/// would be narrower than the text on it: `TRIGGER_PAD_X` is 7 px a side and
/// the three labels grow by at most 1.3 px in total, so there is better than
/// 6 px of slack each side. `a_hovered_trigger_label_stays_inside_its_hit_rectangle`
/// is what holds that rather than the arithmetic in this sentence.
fn dropdown_trigger(ui: &mut egui::Ui, label: &str, is_open: bool) -> egui::Response {
    let rest_font = egui::FontId::proportional(TOPBAR_FONT_SIZE);
    let strong_font = egui::FontId::new(
        TOPBAR_FONT_SIZE,
        egui::FontFamily::Name(theme::FONT_MEDIUM.into()),
    );

    let text_w = ui
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), rest_font.clone(), theme::TEXT_ON_DARK))
        .size()
        .x;
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(text_w + TRIGGER_PAD_X * 2.0, TRIGGER_H),
        egui::Sense::click(),
    );

    let hovered = response.hovered() || is_open;
    if response.is_pointer_button_down_on() {
        ui.painter()
            .rect_filled(rect, 2.0, theme::TRIGGER_PRESSED_BG);
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        if hovered { strong_font } else { rest_font },
        theme::TEXT_ON_DARK,
    );
    response
}

/// Strips the button frames inside a dropdown so the items read as menu rows:
/// no border, transparent until hovered.
fn style_menu(ui: &mut egui::Ui) {
    {
        let widgets = &mut ui.style_mut().visuals.widgets;
        widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        widgets.inactive.bg_stroke = Stroke::NONE;
        widgets.hovered.weak_bg_fill = theme::NOTE_HOVER_BG;
        widgets.hovered.bg_stroke = Stroke::NONE;
        widgets.active.weak_bg_fill = theme::NOTE_SELECTED_BG;
        widgets.active.bg_stroke = Stroke::NONE;
    }
    let spacing = &mut ui.style_mut().spacing;
    spacing.item_spacing.y = 1.0;
    spacing.button_padding = Vec2::new(6.0, 3.0);
}

/// One row of a dropdown. Returns `true` when clicked.
fn menu_item(ui: &mut egui::Ui, label: &str, enabled: bool, color: Color32) -> bool {
    let text =
        RichText::new(label)
            .size(MENU_FONT)
            .color(if enabled { color } else { theme::DISABLED });
    ui.add_enabled(
        enabled,
        egui::Button::new(text).min_size(Vec2::new(MENU_W, 17.0)),
    )
    .clicked()
}

impl TopbarAction {
    /// The trigger this action belongs to, and the flow it opens if it opens an
    /// in-scope window.
    fn target(self) -> (crate::app::WindowFamily, Option<crate::app::WindowFlow>) {
        use crate::app::{WindowFamily, WindowFlow};
        match self {
            // Neither opens an in-scope window: Send opens its own dialog and
            // Get a native picker (`IMP-01`: no password window behind it).
            Self::Send | Self::Get => (WindowFamily::Exchange, None),
            Self::Identity(_) | Self::AddContact => {
                (WindowFamily::Exchange, Some(WindowFlow::Identity))
            }
            Self::Settings => (WindowFamily::Settings, Some(WindowFlow::Settings)),
        }
    }
}

/// Runs the command behind a menu item.
///
/// # With a window open (decision 30)
///
/// The window is closed first, with its full cleanup, and the action runs into
/// the same rectangle. When the action is the trigger of the window already on
/// screen — Settings over anything the Settings window opened (its help pages
/// included), an Exchange item over the window it opens — closing it is all it does.
/// While the window's job runs nothing happens but the status-bar hint
/// (decision 33).
fn apply_topbar_action(app: &mut crate::app::App, action: TopbarAction) {
    if let Some(open) = app.active_dialog.flow() {
        if app.refuse_while_busy() {
            return;
        }
        // D7: the recovery-code screen is held until its box is ticked.
        if app.backup_code_unacknowledged() {
            app.refuse_behind_window();
            return;
        }
        let (family, flow) = action.target();
        let own_trigger = match family {
            crate::app::WindowFamily::Exchange => flow == Some(open),
            crate::app::WindowFamily::Settings => family == open.family(),
        };
        app.close_dialog();
        if own_trigger {
            return;
        }
    }
    match action {
        TopbarAction::Send => cmd_secure_send_prompt(app),
        TopbarAction::Get => cmd_import(app),
        TopbarAction::Identity(tab) => {
            app.identity_initial_tab = Some(tab);
            app.open_dialog(ActiveDialog::IdentityDialog);
        }
        // Straight to the Add Contact tab, so the menu item lands the user on
        // the field rather than on a tab they then have to find a button in.
        TopbarAction::AddContact => {
            app.identity_initial_tab = Some(crate::app::IdentityTab::AddContact);
            crate::ui::identity_dialog::clear_add_contact_form(app);
            app.open_dialog(ActiveDialog::IdentityDialog);
        }
        // The Settings window, which is what the trigger opens. It goes through
        // `cmd_open_settings` — the same function Ctrl+P runs — so the staged
        // auto-lock value, the spent acknowledgement, the one-per-open scan of
        // the vault directory and the vault folder are set up exactly once, by
        // one function, however the window was reached.
        TopbarAction::Settings => cmd_open_settings(app),
    }
}

// ── Command handlers ──────────────────────────────────────────────────────────

/// Moves the selection to `id`, or asks first when the editor holds unsaved work.
///
/// Returns `true` when the switch happened. When it did not, the
/// [`ActiveDialog::UnsavedChangesConfirm`] modal is open carrying `id`, and the
/// switch happens once the user has answered it — see the dialog's arm in
/// `render_dialogs`.
///
/// BUG FIX: every path that changed the selected note used to overwrite the
/// editor's buffers on the spot. Clicking a second note while editing a first
/// discarded the first note's edit with nothing on screen to say so, and notes
/// are only ever written on an explicit Save, so what was discarded was the
/// user's actual work. Every such path now goes through here.
///
/// # With a window open (decision 27)
///
/// With nothing unsaved the switch happens and the window stays. With unsaved
/// edits the window is closed exactly as its `✕` closes it — cleanup and all —
/// and then the Unsaved Changes question is asked; the window does not come
/// back afterwards. While the window's job is running neither happens
/// (decision 33): the click is refused with the status-bar hint.
pub(crate) fn switch_to_note(app: &mut crate::app::App, id: [u8; 16]) -> bool {
    // D7: the note list is refused while the recovery-code screen is held.
    if app.backup_code_unacknowledged() {
        app.refuse_behind_window();
        return false;
    }
    if app.selected_note_id != Some(id) && app.edit_mode && app.has_unsaved_changes() {
        if app.window_open() {
            if app.refuse_while_busy() {
                return false;
            }
            app.close_dialog();
        }
        app.open_dialog(ActiveDialog::UnsavedChangesConfirm {
            pending_note_id: id,
        });
        return false;
    }
    select_note_now(app, id);
    true
}

/// Selects `id` unconditionally, leaving edit mode and reloading the buffers.
///
/// The unguarded half of [`switch_to_note`]: used by it once there is nothing
/// to lose, and by the unsaved-changes dialog once the user has decided.
///
/// SECURITY: both buffers hold the previously selected note in the clear.
/// Assigning over them frees those allocations untouched, so they are wiped
/// first — the same thing `App::sync_edit_buffer` does.
pub(crate) fn select_note_now(app: &mut crate::app::App, id: [u8; 16]) {
    use zeroize::Zeroize;
    if app.selected_note_id != Some(id) {
        // `BUG-11`: "Delete permanently?" was asked about the note that was
        // selected when it opened, and `do_delete` deletes whichever is selected
        // when it is answered. The prompt is a small confirmation, not a window,
        // so the note list stays live behind it: a click on another note used to
        // retarget the [Delete] the user was about to press. The question goes
        // with the note it was about.
        if app.active_dialog == ActiveDialog::DeleteConfirm {
            app.close_dialog();
        }
        app.edit_mode = false;
        let (title, content) = app
            .vault
            .as_ref()
            .and_then(|v| v.notes.iter().find(|n| n.id == id))
            .map_or_else(
                || (String::new(), String::new()),
                |n| (n.title.clone(), n.content.clone()),
            );
        app.edit_buffer.zeroize();
        app.edit_buffer = content;
        app.edit_title_buffer.zeroize();
        app.edit_title_buffer = title;
        app.edit_title_error.clear();
        app.edit_section = app
            .vault
            .as_ref()
            .and_then(|v| v.notes.iter().find(|n| n.id == id))
            .and_then(|n| n.section);
        // The right-click Copy snapshot belongs to the note it was taken from.
        crate::ui::note_editor::clear_context_menu_selection(app);
    }
    app.selected_note_id = Some(id);
}

/// Opens the new-note dialog. Also the left panel's `[+]` button.
pub(crate) fn cmd_new_note(app: &mut crate::app::App) {
    app.close_search();
    app.new_note_title.clear();
    app.dialog_error.clear();
    app.open_dialog(ActiveDialog::NewNote);
}

/// Enters edit mode. Also the left panel's `[Edit]` button.
///
/// Loads every editable field from the selected note: the body into
/// `edit_buffer`, the title into `edit_title_buffer` and the tag into
/// `edit_section`, which the titlebar binds to while edit mode is on.
pub(crate) fn cmd_edit(app: &mut crate::app::App) {
    use zeroize::Zeroize;
    app.close_search();
    // A new edit session gets a new editor widget id, and therefore an empty
    // undo history: see `App::begin_edit_session`.
    app.begin_edit_session();
    let content = app.selected_note_content().to_owned();
    let title = app.selected_note_title().to_owned();
    // SECURITY: wipe the outgoing buffers before replacing them — see
    // `App::sync_edit_buffer`. Both hold the previously selected note.
    app.edit_buffer.zeroize();
    app.edit_buffer = content;
    app.edit_title_buffer.zeroize();
    app.edit_title_buffer = title;
    app.edit_title_error.clear();
    app.edit_section = app.selected_note_section();
}

/// Re-encrypts and atomically saves the in-memory vault to disk using the
/// master password held since unlock. Returns `true` on success; on failure
/// it sets `app.status_message` to an error and returns `false`.
///
/// BUG FIX: the three "nothing to save" guards below used to `return true`,
/// which reported success to the caller — so a save that never touched the disk
/// still showed "Saved" and the user believed their note was persisted. Missing
/// session state at this point means the vault is open but unsavable, which is
/// a real error and is now reported as one.
///
pub(crate) fn persist_vault(app: &mut crate::app::App) -> bool {
    if app.session_key.is_none() || app.vault.is_none() || app.vault_uuid.is_none() {
        app.set_status_for(
            t().save_session_incomplete,
            crate::app::SECURITY_NOTICE_SECS,
        );
        return false;
    }
    // Release file lock before taking any borrows on app — the borrow checker
    // requires no active borrows of `app` when calling `take_vault_file_lock`.
    //
    // The vault file is **unlocked for** one encrypt-and-rename on the UI
    // thread: milliseconds, and no key derivation — a save re-uses the session
    // key. This is the short window the three job sites are measured against.
    let _ = app.take_vault_file_lock();
    let Some(vault) = &app.vault else {
        return false;
    };
    let Some(uuid) = app.vault_uuid else {
        return false;
    };
    // `save_vault` carries the vault's optional protections forward: the
    // the TPM supplement cannot be re-sealed without orphaning the old key (the
    // application does not keep it), and re-sealing a
    // fresh TPM supplement on every save would orphan the previous key.
    let Some(key) = app.session_key.as_ref() else {
        return false;
    };
    let result = crate::vault::storage::save_vault(key, uuid, app.vault_name.as_deref(), vault);
    app.set_vault_file_lock(crate::vault::storage::acquire_vault_file_lock());
    match result {
        Ok(()) => {
            // The disk now holds what memory holds, so whatever an earlier
            // failure recorded is answered — `R-01`. A successful save is the
            // only thing that clears the flag while a session is open: this one,
            // or the Exchange's own (`ui::identity_dialog::persist_vault`,
            // `BUG-13`), which writes the same payload.
            app.unsaved_on_disk = false;
            true
        }
        Err(e) => {
            // R-01: nothing reached the file, and the caller has already
            // mutated the in-memory vault — `apply_and_persist` writes the
            // editor buffer into the payload before it gets here, which is
            // what left the two buffers agreeing about work that existed
            // nowhere else. Record it, because the buffers no longer can.
            app.unsaved_on_disk = true;
            // `R-04` — one of these two failures is permanent for the session
            // and the other is not, and they must not be shown for the same
            // time. A write that failed on the filesystem is worth retrying,
            // and `storage::write_vault_bytes` has already asked
            // `vault::recovery` whether it can be recovered from. The salt
            // refusal is the one no retry can answer: the vault file was
            // rewritten by something that is not this session, so **no** later
            // save in this session can ever succeed, and a sentence that goes
            // away after five seconds is how the user ends up editing for an
            // hour into a vault that cannot take it. That one stays up.
            //
            // Not the persistent *indicator* — that is `R-03` option B and
            // belongs to Phase 4 together with `M-04`. This is the existing
            // status line with no expiry, through the duration the status
            // mechanism already takes.
            let secs = if e == crate::vault::storage::ERR_VAULT_REWRITTEN_SINCE_OPENED {
                f32::INFINITY
            } else {
                // R-03: for the same duration the incomplete-session refusal
                // thirty lines above this one already uses. Both are a save
                // that did not happen; this one is the more serious of the two,
                // and it was the one shown for two seconds.
                crate::app::SECURITY_NOTICE_SECS
            };
            app.set_status_for(
                fill(t().status_save_error, &[("error", &core_message(&e))]),
                secs,
            );
            false
        }
    }
}

/// Applies a pending title change from `edit_title_buffer` to the note `id`.
///
/// Returns `true` when there was nothing to rename or the rename succeeded, and
/// `false` — with `edit_title_error` set for the titlebar to show — when the
/// model refused it. A refused title must not be saved around: the caller
/// stops, leaving the user in edit mode with the error next to the box.
///
/// The buffer is trimmed before it is submitted, the same way the new-note
/// dialog trims what it is given, so a title of nothing but spaces is reported
/// as empty rather than stored.
fn apply_pending_rename(app: &mut crate::app::App, id: &[u8; 16], now: i64) -> bool {
    let new_title = app.edit_title_buffer.trim().to_owned();
    if new_title == app.selected_note_title() {
        app.edit_title_error.clear();
        return true;
    }
    match app
        .vault
        .as_mut()
        .map(|v| v.rename_note(id, &new_title, now))
    {
        Some(Ok(())) => {
            app.edit_title_error.clear();
            true
        }
        Some(Err(e)) => {
            app.edit_title_error = core_message(&e);
            false
        }
        None => false,
    }
}

/// Applies the tag staged in `edit_section` to the note `id`.
///
/// The section's half of what [`apply_pending_rename`] is for the title: called
/// by both save paths after the rename and before the content write, inside the
/// `R-01` bracket each of them opens with `note_snapshot` — so a write that
/// lands nowhere is rolled back by the same `restore_note` that puts the title
/// and body back, and there is one rollback mechanism, not two.
///
/// Returns `true` when the staged tag is the note's own (nothing to do) or was
/// applied, and `false` only when there is no such note to apply it to.
fn apply_pending_section(app: &mut crate::app::App, id: &[u8; 16], now: i64) -> bool {
    let staged = app.edit_section;
    if staged == app.selected_note_section() {
        return true;
    }
    matches!(
        app.vault
            .as_mut()
            .map(|v| v.set_note_section(id, staged, now)),
        Some(Ok(()))
    )
}

/// Saves the current edit and persists. Returns `true` on success.
///
/// Used by `cmd_lock_with_save`, the SaveFailedLockConfirm flow, and the
/// auto-lock save in `App::logic`, so a pending rename is written by every
/// path that saves on the user's behalf rather than only by [Save].
pub(crate) fn apply_and_persist(app: &mut crate::app::App) -> bool {
    let Some(id) = app.selected_note_id else {
        return persist_vault(app);
    };
    // SECURITY: `Zeroizing` — a plain clone of the editor buffer is a full copy
    // of the note's decrypted content, and it was freed with its plaintext
    // intact once the save finished.
    let content = zeroize::Zeroizing::new(app.edit_buffer.clone());
    if content.chars().count() > MAX_CONTENT_LEN {
        return false;
    }
    let now = chrono::Utc::now().timestamp();
    // `R-01` option B — write-then-commit. The note as the file still has it,
    // taken before either mutation below, so a write that lands nowhere can put
    // it back. See `VaultPayload::note_snapshot`.
    let staged = app.vault.as_ref().and_then(|v| v.note_snapshot(&id));
    // The title first: a rename the model refuses stops the save outright, so
    // the note never ends up with the new body under the old name.
    if app.edit_mode && !apply_pending_rename(app, &id, now) {
        roll_back_a_save_that_did_not_land(app, staged.as_ref());
        return false;
    }
    // The tag next, inside the same bracket: staged in the edit session and
    // committed only by a write that lands.
    if app.edit_mode && !apply_pending_section(app, &id, now) {
        roll_back_a_save_that_did_not_land(app, staged.as_ref());
        return false;
    }
    if let Some(Ok(())) = app
        .vault
        .as_mut()
        .map(|v| v.edit_note_content(&id, &content, now))
    {
        if persist_vault(app) {
            // Committed: the disk holds the mutation, so the staged copy is
            // dropped — and dropping it wipes it.
            app.edit_mode = false;
            return true;
        }
    }
    roll_back_a_save_that_did_not_land(app, staged.as_ref());
    false
}

/// `R-01` option B — undoes the staged mutation of a save whose write did not
/// reach the disk.
///
/// After this the in-memory note holds exactly what the vault file holds, which
/// is the structural property the finding is about: `App::has_unsaved_changes`
/// compares the editor buffer against the note, so with the note back as the
/// file has it the comparison *is* the question "is there work the disk does not
/// have", and cannot answer it wrongly. Before this it was answering a different
/// question — "is there work the in-memory payload does not have" — and a failed
/// save made those two questions disagree.
///
/// `App::unsaved_on_disk` is still set by the failure path in
/// [`persist_vault`], and deliberately: see the field's own documentation for
/// which save paths this rollback does **not** cover and why the flag is still
/// load-bearing for them.
///
/// `None` when the note was gone before the save started, in which case nothing
/// was staged and there is nothing to undo.
fn roll_back_a_save_that_did_not_land(
    app: &mut crate::app::App,
    staged: Option<&crate::notes::model::NoteSnapshot>,
) {
    if let (Some(vault), Some(staged)) = (app.vault.as_mut(), staged) {
        vault.restore_note(staged);
    }
}

/// Saves current unsaved changes then locks. On save failure opens the
/// SaveFailedLockConfirm dialog so the user can choose to lock anyway.
///
/// With a background job out, nothing is saved yet and nothing is torn down:
/// the vault leaves the screen at once and the lock completes when the job has
/// landed, saving the edits then — under the key the job's outcome leaves the
/// session holding. See `App::request_lock` for why (F-01).
fn cmd_lock_with_save(app: &mut crate::app::App) {
    if app.pending.is_some() {
        app.request_lock(true);
        return;
    }
    if app.has_unsaved_changes() && !apply_and_persist(app) {
        app.open_dialog(crate::app::ActiveDialog::SaveFailedLockConfirm);
        return;
    }
    app.lock();
}

/// Writes the editor buffer back to the vault. Also the left panel's
/// `[Save]` button.
pub(crate) fn cmd_save(app: &mut crate::app::App) {
    let Some(id) = app.selected_note_id else {
        return;
    };
    // SECURITY: `Zeroizing` — see `apply_and_persist`.
    let content = zeroize::Zeroizing::new(app.edit_buffer.clone());

    // Validate content length
    if content.chars().count() > MAX_CONTENT_LEN {
        app.set_status(fill(t().status_content_limit, &[("max", &MAX_CONTENT_LEN)]));
        return;
    }

    let now = chrono::Utc::now().timestamp();
    // `R-01` option B — write-then-commit, as `apply_and_persist` does it and
    // for the same reason: [Save] is the other path that mutates the note the
    // unsaved-work predicate compares against.
    let staged = app.vault.as_ref().and_then(|v| v.note_snapshot(&id));
    // The titlebar is editable in edit mode, so Save writes the title first. A
    // refused rename leaves the editor exactly where it is — still in edit mode,
    // with the reason shown beside the title box — and saves no content: a note
    // must never end up carrying the new body under the old name.
    if !apply_pending_rename(app, &id, now) {
        roll_back_a_save_that_did_not_land(app, staged.as_ref());
        return;
    }
    // The staged tag, inside the same bracket as the title and body — see
    // `apply_pending_section`. Edit mode only: outside it nothing has been
    // staged, and `edit_section` is not the editor's.
    if app.edit_mode && !apply_pending_section(app, &id, now) {
        roll_back_a_save_that_did_not_land(app, staged.as_ref());
        return;
    }
    let result = app
        .vault
        .as_mut()
        .map(|v| v.edit_note_content(&id, &content, now));

    // `clippy::collapsible_match` wants `Some(Ok(())) if persist_vault(app) =>`.
    // It must not have it. A match guard runs as part of *matching*, so the save
    // — which writes the vault file — would become a side effect of deciding
    // which arm to take, and a failed one would fall through to whatever arm
    // came next rather than to the retry path the comment below describes.
    #[allow(clippy::collapsible_match)]
    match result {
        Some(Ok(())) => {
            // BUG FIX: edit mode was left *before* the save was attempted, so a
            // failed save dropped the user out of the editor while their work
            // existed only in memory — and the toolbar then offered [Edit], not
            // [Save], with no way to retry the write. `apply_and_persist`
            // already only leaves edit mode on success; this now matches.
            if persist_vault(app) {
                app.edit_mode = false;
                app.set_status(t().status_saved);
            } else {
                roll_back_a_save_that_did_not_land(app, staged.as_ref());
            }
        }
        Some(Err(e)) => {
            roll_back_a_save_that_did_not_land(app, staged.as_ref());
            app.set_status(fill(t().status_error, &[("error", &core_message(&e))]));
        }
        None => {}
    }
}

/// Opens the Tag Names dialog, loaded with the names the vault shows now.
///
/// Reached from Settings only; there is no shortcut.
pub(crate) fn cmd_section_names(app: &mut crate::app::App) {
    use zeroize::Zeroize;
    // Every entry into a flow writes this — see `cmd_change_password`. The
    // Settings handler sets it again afterwards.
    app.opened_from_settings = false;
    let Some(vault) = app.vault.as_ref() else {
        return;
    };
    let shown = vault.section_names.all();
    for (buf, name) in app.section_names_buf.iter_mut().zip(shown) {
        buf.zeroize();
        buf.push_str(name);
    }
    app.dialog_error.clear();
    app.open_dialog(ActiveDialog::SectionNames);
}

/// Commits the Tag Names dialog: all seven names through
/// `VaultPayload::rename_sections`, then the vault to disk.
///
/// A name the model refuses — a duplicate — changes none of the seven and keeps
/// the dialog open with the reason. A write that fails is reported the way every
/// other non-editor save reports one (`persist_vault` sets
/// `App::unsaved_on_disk`), as the auto-lock row's own Save does.
fn apply_section_names(app: &mut crate::app::App) {
    let now = chrono::Utc::now().timestamp();
    let renamed = app
        .vault
        .as_mut()
        .map(|v| v.rename_sections(&app.section_names_buf, now));
    match renamed {
        Some(Ok(())) => {
            forget_section_names_buf(app);
            app.dialog_error.clear();
            app.close_dialog();
            app.opened_from_settings = false;
            if persist_vault(app) {
                app.set_status(t().status_tag_names_saved);
            }
        }
        Some(Err(e)) => app.dialog_error = core_message(&e),
        None => app.close_dialog(),
    }
}

/// SECURITY: the dialog's seven boxes hold owner-chosen names — vault content —
/// so they are wiped, not cleared, whichever way the dialog is left.
fn forget_section_names_buf(app: &mut crate::app::App) {
    use zeroize::Zeroize;
    app.section_names_buf.zeroize();
    app.dialog_error.clear();
}

/// Opens the delete confirmation. Also the left panel's `[🗑]` button.
pub(crate) fn cmd_delete_prompt(app: &mut crate::app::App) {
    app.close_search();
    app.open_dialog(ActiveDialog::DeleteConfirm);
}

fn do_delete(app: &mut crate::app::App) {
    use zeroize::Zeroize;
    if let Some(id) = app.selected_note_id {
        let now = chrono::Utc::now().timestamp();
        let result = app.vault.as_mut().map(|v| v.delete_note(&id, now));
        app.selected_note_id = None;
        app.edit_mode = false;
        // SECURITY: `clear()` only drops the length; the deleted note's plaintext
        // stays readable in the buffer's allocation. Wipe both — the title
        // buffer holds the deleted note's title just as the body buffer holds
        // its content.
        app.edit_buffer.zeroize();
        app.edit_title_buffer.zeroize();
        app.edit_title_error.clear();
        app.edit_section = None;
        if let Some(Err(e)) = result {
            // Previously dropped on the floor: the dialog closed and the note
            // stayed, with nothing on screen to say the delete had not happened.
            app.set_status(fill(
                t().status_delete_failed,
                &[("error", &core_message(&e))],
            ));
            app.close_dialog();
            return;
        }
        if matches!(result, Some(Ok(()))) && persist_vault(app) {
            // F12: the vault has just been rewritten with the note removed and
            // the previous ciphertext zeroed. Tell the user what that does and
            // does not guarantee, and hold it long enough to actually read.
            app.set_status_for(t().note_deleted_notice, crate::app::SECURITY_NOTICE_SECS);
        }
    }
    app.close_dialog();
}

fn cmd_backup(app: &mut crate::app::App) {
    use zeroize::Zeroize;

    // See `cmd_change_password`. Backup is also reachable from Ctrl+Shift+B,
    // where there is no panel to go back to, so this is the entry that decides
    // whether the flow's dialogs offer `\u{2190} Back` at all.
    app.opened_from_settings = false;

    // The backup is written from the payload held in memory, and the editor's
    // buffer is not in it until it is saved. Refuse rather than hand the user a
    // backup that silently lacks their most recent edit.
    //
    // Deliberately *not* widened to fold the editor buffer in on their behalf.
    // A backup has to be a copy of something that exists; writing one from a
    // state that was never saved would produce a file whose contents match no
    // vault the user has ever had, and the moment they discovered the
    // difference would be a restore.
    if app.has_unsaved_changes() {
        app.set_status_for(
            t().status_unsaved_before_backup,
            crate::app::SECURITY_NOTICE_SECS,
        );
        return;
    }
    // One job at a time, said at the door, and this is now the **only** place
    // it is said before the dialog: the gate used to be a greyed-out
    // **Security → Backup Vault** menu item with this check behind it for the
    // other way in, and that menu item is gone. Both routes that remain —
    // Settings → [Backup vault] and Ctrl+Shift+B — arrive here, so this
    // is what refuses a backup started while another job is out, **before** the
    // password dialog and therefore before the file picker. Refusing here rather
    // than at the spawn is what stops the user choosing a password and a
    // destination for a backup that was never going to start; `start_backup`
    // refuses too, as every spawn site does (G-03 in `STRESS_REPORT_02.md`, removed in #222).
    if app.busy().is_some() {
        app.set_status_for(
            t().err_backup_job_out_status,
            crate::app::SECURITY_NOTICE_SECS,
        );
        return;
    }
    // The password comes first and the file picker second. The dialog is what
    // explains what the password is for and that reusing the master password is
    // allowed; asking for a destination before any of that is explained gets
    // the order of the decisions backwards.
    //
    // SECURITY: `zeroize`, not `clear` — an abandoned backup attempt earlier in
    // this session leaves a password in these buffers, and `clear` would drop
    // only their length.
    app.backup_pw_buf.zeroize();
    app.backup_pw_confirm.zeroize();
    app.backup_pw_error.clear();
    app.open_dialog(ActiveDialog::BackupPassword);
}

/// Opens the Master Password dialog, or refuses at the door while a job is out.
///
/// D-18. The three Settings sub-dialogs used to open regardless, let the user
/// type a password into a window that could not act on it, and refuse at
/// submit — and refuse *silently*, because `apply_password_change` and
/// `start_tpm_job` both return without a word when `pending` is occupied, and
/// each dialog's submit button is disabled only for its **own** job kind. The
/// user pressed a live button and nothing happened at all.
///
/// So the refusal moves to the door, where `cmd_backup` already puts it: the
/// dialog does not open, and the status bar says why. The submit-side checks
/// stay exactly where they are — they are the backstop for a click that lands
/// in the same frame a job starts, which is how `start_backup` is guarded too.
///
/// **Both routes run this.** The top bar's **Master Password** item and
/// Settings → Security → [Master Password] are two live ways in — the dialogs
/// are not modal, so the top bar is reachable behind an open one — and a gate
/// on one of them is not a gate.
fn cmd_change_password(app: &mut crate::app::App) {
    // Every entry into a flow writes this, so a flag left by a previous visit
    // cannot survive. The Settings handler sets it again afterwards.
    app.opened_from_settings = false;
    // SECURITY: scrub first, check second. The fields may still hold a password
    // from an attempt abandoned earlier in this session, and a refusal is no
    // reason to leave it sitting there until the next successful open.
    app.clear_change_password_fields();
    if app.busy().is_some() {
        app.set_status_for(
            t().err_change_password_job_out_status,
            crate::app::SECURITY_NOTICE_SECS,
        );
        return;
    }
    app.open_dialog(ActiveDialog::ChangePassword);
}

/// Opens the Enable or Disable TPM dialog, or refuses at the door while a job
/// is out.
///
/// The other half of D-18; see `cmd_change_password` for the reasoning. One
/// function for both because the two dialogs share the password buffer, the
/// error field and the refusal — only the direction differs, and the top bar
/// picks it from `app.tpm_enabled` while Settings has a row for each.
fn cmd_tpm_protection(app: &mut crate::app::App, enable: bool) {
    use zeroize::Zeroize;

    // See `cmd_change_password`.
    app.opened_from_settings = false;

    // SECURITY: scrub first, check second — as in `cmd_change_password`.
    app.tpm_dialog_password.zeroize();
    app.tpm_dialog_error.clear();
    if app.busy().is_some() {
        app.set_status_for(
            if enable {
                t().err_enable_tpm_job_out_status
            } else {
                t().err_disable_tpm_job_out_status
            },
            crate::app::SECURITY_NOTICE_SECS,
        );
        return;
    }
    app.open_dialog(if enable {
        ActiveDialog::EnableTpm
    } else {
        ActiveDialog::DisableTpm
    });
}

/// Opens the Block or Allow Screen Capture dialog (`REL-04`), or refuses at
/// the door while a job is out — `cmd_tpm_protection`'s shape, with the
/// capture dialogs' own password buffer and error field.
fn cmd_capture_protection(app: &mut crate::app::App, enable: bool) {
    use zeroize::Zeroize;

    // See `cmd_change_password`.
    app.opened_from_settings = false;

    // SECURITY: scrub first, check second — as in `cmd_change_password`.
    app.capture_dialog_password.zeroize();
    app.capture_dialog_error.clear();
    if app.busy().is_some() {
        app.set_status_for(
            if enable {
                t().err_enable_capture_job_out_status
            } else {
                t().err_disable_capture_job_out_status
            },
            crate::app::SECURITY_NOTICE_SECS,
        );
        return;
    }
    app.open_dialog(if enable {
        ActiveDialog::EnableCapture
    } else {
        ActiveDialog::DisableCapture
    });
}

/// Acts on what the backup-password dialog returned.
///
/// A free function rather than an arm body so the cancel path can `return`
/// without that meaning "return from `render_dialogs`" — which is what it would
/// have meant inline, and which would have quietly started skipping any code a
/// later edit put after the dialog match.
fn apply_backup_password(
    app: &mut crate::app::App,
    outcome: Result<(String, String), crate::ui::dialogs::Leave>,
) {
    use zeroize::Zeroize;

    // SECURITY: both halves hold a password that will encrypt the whole vault.
    // `Zeroizing` wipes them on every exit path below, the validation failures
    // included.
    let outcome = match outcome {
        Ok(pair) => pair,
        Err(leave) => {
            app.backup_pw_buf.zeroize();
            app.backup_pw_confirm.zeroize();
            app.backup_pw_error.clear();
            leave_flow(app, leave);
            return;
        }
    };
    let (password, confirm) = outcome;
    let password = zeroize::Zeroizing::new(password);
    let confirm = zeroize::Zeroizing::new(confirm);

    if password != confirm {
        app.backup_pw_error = t().common_passwords_mismatch.to_string();
        return;
    }
    // Belt and braces: the dialog's submit button is already gated on the same
    // checklist, but nothing guarantees a caller came through it.
    if let Some(err) = crate::ui::dialogs::validate_password(&password) {
        app.backup_pw_error = err;
        return;
    }

    // Closing the file window leaves the dialog open, and the outcome of a
    // started job is reported by `finish_backup`.
    if let Err(e) = start_backup(app, password) {
        app.backup_pw_error = crate::i18n::fill(t().backup_error, &[("error", &core_message(&e))]);
    }
}

/// Applies the outcome of a [`crate::jobs::Job::OpenBackup`] — restore step 1.
pub(crate) fn finish_open_backup(
    app: &mut crate::app::App,
    result: Result<Box<crate::notes::model::VaultPayload>, crate::vault::error::UnlockFailure>,
) {
    use zeroize::Zeroize;

    app.open_dialog(ActiveDialog::RestorePassword);

    match result {
        Ok(payload) => {
            app.restore_password_buf.zeroize();
            app.restore_password_error.clear();
            // This backup's counter is cleared — the password that opened it
            // was right, so the guesses standing against it are spent. The
            // *live vault's* counter is deliberately left alone: a correct
            // backup password proves nothing about the vault this machine
            // holds, which may be a different vault entirely. Its own reset
            // comes with the restore itself, whose job writes the new vault
            // through `atomic_write` — and a freshly written file carries no
            // trailer.
            clear_restore_counter(app);
            app.restore_payload = Some(*payload);
            app.limit_the_wait_on_the_lock_screen();
            app.restore_new_pw_buf.zeroize();
            app.restore_new_pw_confirm.zeroize();
            app.restore_new_pw_error.clear();
            app.restore_new_pw_confirmed = false;
            app.open_dialog(ActiveDialog::RestoreNewPassword);
        }
        // SECURITY: this dialog used to discard the error entirely, print
        // "Wrong password." for every failure, and charge the live vault's
        // throttle for it. Restoring a hardware-bound backup on a new machine —
        // the exact situation a backup exists for — therefore cost the user an
        // eight-hour lockout of their *working* vault, seven correct passwords
        // in a row. A corrupt or truncated backup did the same.
        //
        // The category decides. Only `Auth` is a guess, and the charge for one
        // was already taken before the derivation started; everything else is
        // reported in the same words the lock screen uses and is refunded here.
        Err(e) if e.charges_attempt() => {
            // Already charged in `render_restore_dialogs`, against this
            // backup's own counter and not the live vault's. Nothing to do here
            // but say so.
            if app.restore_delay_until.is_some() {
                // The countdown on the button is the message, as on the lock
                // screen; a "Wrong password" line under it just competes for
                // attention.
                app.restore_password_error.clear();
                app.lock_error.clear();
            } else {
                // SECURITY: on a two-secret backup the message names **both**
                // secrets and neither verdict. `Auth` is one outcome for a
                // wrong password, a wrong code and two wrong secrets — one key
                // is derived from both — so `ERR_WRONG_PASSWORD` would be a
                // false statement half the time it appeared, and anything more
                // specific than "or" would be an oracle made of words.
                //
                // Every other category keeps the wording the lock screen uses:
                // none of them is about a guess.
                app.restore_password_error = if app.restore_needs_recovery_code
                    && e == crate::vault::error::UnlockFailure::Auth
                {
                    core_message(crate::vault::error::ERR_WRONG_PASSWORD_OR_CODE)
                } else {
                    core_message(&e.prompt_message())
                };
            }
        }
        Err(e) => {
            // SECURITY: the charge was taken before the password was verified,
            // so it is given back for every failure that is not a guess —
            // exactly the rule `finish_unlock` follows, and load-bearing for
            // the same case: a hardware-bound backup this machine cannot unseal
            // is reached only *after* the header HMAC has verified, which
            // proves the password was right. Charging for it would lock a user
            // out of the backup they are entitled to restore.
            refund_restore_attempt(app);
            if let crate::vault::error::UnlockFailure::Hardware(h) = &e {
                let detail = h.detail();
                if !detail.is_empty() {
                    eprintln!("[debug] backup refused by the hardware binding: {detail}");
                }
            }
            app.restore_password_error = core_message(&e.prompt_message());
        }
    }
}

/// Applies the outcome of a [`crate::jobs::Job::RestoreVault`] — restore step 2.
pub(crate) fn finish_restore_vault(
    app: &mut crate::app::App,
    result: Result<std::path::PathBuf, crate::jobs::RestoreFailed>,
) {
    use zeroize::Zeroize;

    match result {
        Ok(safety_path) => {
            app.restore_new_pw_buf.zeroize();
            app.restore_new_pw_confirm.zeroize();
            app.restore_new_pw_error.clear();
            app.restore_new_pw_confirmed = false;
            app.restore_vault_name.clear();
            app.restore_file_date.clear();
            app.restore_bytes.clear();
            app.restore_backup_uuid = [0u8; 16];
            // The attempt counter goes with the replaced file: the restore
            // writes a new vault through `atomic_write`, which carries no
            // trailer.
            app.failed_attempts = 0;
            app.delay_until = None;
            app.close_dialog();
            // vault_file_lock stays None — `lock()` resets everything.
            app.lock();
            app.lock_error = t().restore_done_enter_new.to_string();
            // …and only *after* the lock, which clears every transient dialog
            // field this one included. The safety copy is a second complete
            // vault under the old password; offering to destroy it is the last
            // step of the restore, not an aside. It renders over the lock
            // screen, which calls the same dialog function.
            app.restore_safety_path = Some(safety_path);
            app.open_dialog(ActiveDialog::RestoreSafetyCopy);
        }
        Err(failed) => {
            // Restore failed — vault.agamemlock unchanged; reacquire the lock.
            app.set_vault_file_lock(crate::vault::storage::acquire_vault_file_lock());
            // `BUG-02`: the backup comes back with the failure, so the dialog
            // reopened below can be submitted again. Without it the retry found
            // `restore_payload` empty and did nothing at all.
            let crate::jobs::RestoreFailed { message, payload } = failed;
            app.restore_payload = Some(*payload);
            app.limit_the_wait_on_the_lock_screen();
            app.open_dialog(ActiveDialog::RestoreNewPassword);
            app.restore_new_pw_error =
                fill(t().restore_error, &[("error", &core_message(&message))]);
        }
    }
}

/// Starts the backup once the password dialog has produced one: asks where it
/// goes, in a file window that runs beside the application
/// (`ui::file_window`).
///
/// [`stage_backup`] goes on from the answer. A window the user closes instead
/// leaves the dialog open, so they can choose again without retyping the
/// password.
///
/// Refuses, before the window, while another background job is out: see the
/// comment on that check.
fn start_backup(
    app: &mut crate::app::App,
    password: zeroize::Zeroizing<String>,
) -> Result<(), String> {
    // ONE JOB AT A TIME, AND CHECKED BEFORE THE PICKER. `App::pending` holds a
    // single job; every other spawn site checks it before writing that slot, and
    // this one did not. A backup started over a running password change, TPM
    // toggle, restore or import replaced that job's `Pending`, and with it the
    // receiver its outcome comes back on: the operation still finished and still
    // wrote the vault, but nothing applied its result, so the session kept the
    // key for the old password, the user was told neither that it had worked nor
    // that anything had gone wrong, and every save for the rest of the session
    // was refused by the #182 salt check until they locked and unlocked
    // (G-03 in `STRESS_REPORT_02.md`, removed in #222).
    //
    // The refusal is not silent — `apply_backup_password` puts it in the dialog
    // the user is looking at — and the job is **not** queued. One slot is the
    // design; making the backup the one operation that waits its turn would be
    // a new mechanism rather than a fix for this one.
    //
    // In front of the picker, deliberately: after it, the user would have chosen
    // a destination for a backup that cannot start.
    if app.pending.is_some() {
        return Err(t().err_backup_job_out.to_string());
    }

    crate::ui::file_window::ask(app, Purpose::Backup { password });
    Ok(())
}

/// Goes on with the backup now that the user has chosen where it goes.
///
/// It does not spawn the job itself. It draws the recovery code, stages
/// everything the job needs, and opens the dialog that shows the code;
/// [`start_staged_backup`] is what hands the work to the worker once the user
/// has dismissed it — the derivation, the encryption and the write are one job.
pub(crate) fn stage_backup(
    app: &mut crate::app::App,
    password: zeroize::Zeroizing<String>,
    dest: std::path::PathBuf,
) {
    if let Err(e) = try_stage_backup(app, password, dest) {
        app.backup_pw_error = crate::i18n::fill(t().backup_error, &[("error", &core_message(&e))]);
    }
}

/// [`stage_backup`], with what went wrong left to say.
fn try_stage_backup(
    app: &mut crate::app::App,
    password: zeroize::Zeroizing<String>,
    dest: std::path::PathBuf,
) -> Result<(), String> {
    // SECURITY: the one place this program makes a second plaintext copy of the
    // whole vault. The worker has to own its payload while the session keeps
    // editing the original; `clone_for_backup` is the only route to one, because
    // `VaultPayload` has no `Clone` impl; and the copy is wiped by that type's
    // `Drop` when the job ends, including when nobody is left waiting for it.
    // The full argument is recorded on the method.
    let payload = app
        .vault
        .as_ref()
        .map(crate::notes::model::VaultPayload::clone_for_backup)
        .ok_or_else(|| t().err_no_vault_open.to_string())?;
    let vault_uuid = app
        .vault_uuid
        .ok_or_else(|| t().err_no_identity.to_string())?;

    // SECURITY: the second secret, drawn here — once, for this one file.
    //
    // `OsRng`, never derived from the vault and never reused: a code belongs to
    // the file it was generated for, and there is deliberately no way to
    // re-issue one, because a different code is a different key. See
    // `crypto::recovery_code`.
    //
    // Drawn *before* the job and shown to the user before the job starts. The
    // other order has a window in which the file exists and the code does not —
    // auto-lock firing mid-encryption wipes every secret, including a code
    // nobody had seen yet, for a backup that had just been written. See
    // `dialogs::show_backup_recovery_code_dialog`.
    let code = crate::crypto::recovery_code::RecoveryCode::generate()?;

    // Everything the job needs, parked until the user has ticked the box and
    // pressed [Create backup]. The payload and the password go with it, so
    // nothing is re-read or re-typed between the two screens.
    // SECURITY: a fresh code is a code nobody has saved yet, whatever was
    // ticked for an earlier one.
    app.backup_code_saved = false;
    app.backup_recovery_code = Some(code);
    app.backup_staged = Some(Box::new(crate::app::StagedBackup {
        payload: Box::new(payload),
        vault_uuid,
        vault_name: app.vault_name.clone(),
        password,
        dest,
    }));
    app.open_dialog(ActiveDialog::BackupRecoveryCode);
    Ok(())
}

/// Starts the backup the user has now seen the recovery code for.
///
/// The second half of `start_backup`: everything the job needs was staged
/// there, including the code, so this only has to hand it over. Split because
/// the code has to be on screen — and dismissed — between the two, which is
/// what makes a backup whose code nobody saw impossible.
fn start_staged_backup(ctx: &egui::Context, app: &mut crate::app::App) {
    use zeroize::Zeroize;

    let (Some(staged), Some(code)) = (app.backup_staged.take(), app.backup_recovery_code.take())
    else {
        // Nothing staged: the dialog was reached without a backup behind it.
        app.close_flow(crate::app::WindowFlow::Backup);
        return;
    };
    let crate::app::StagedBackup {
        payload,
        vault_uuid,
        vault_name,
        password,
        dest,
    } = *staged;

    // The acknowledgement is spent with the code it was given for.
    app.backup_code_saved = false;

    // The same one-slot rule `start_backup` applies, re-checked because a job
    // can have started while the code was on screen.
    if app.pending.is_some() {
        app.backup_pw_buf.zeroize();
        app.backup_pw_confirm.zeroize();
        app.open_dialog(ActiveDialog::BackupPassword);
        app.backup_pw_error =
            crate::i18n::fill(t().backup_error, &[("error", &t().err_backup_job_out)]);
        return;
    }

    // The vault UUID and name are carried into the backup so that restoring it
    // leaves the vault's identity unchanged. The hardware binding is not: see
    // `backup::restore::backup_vault`.
    app.pending = Some(crate::jobs::spawn(
        ctx,
        crate::jobs::Job::Backup {
            payload,
            vault_uuid,
            vault_name,
            password,
            recovery_code: code,
            dest,
        },
        None,
    ));
}

/// Drops everything a staged backup was holding, without writing anything.
///
/// SECURITY: the code goes first and goes by drop, which is what wipes it —
/// `RecoveryCode` zeroizes its bytes and releases its locked pages there. The
/// staged password and the staged payload are wiped by their own types for the
/// same reason. A cancelled backup leaves no file and no secret.
fn cancel_staged_backup(app: &mut crate::app::App, leave: crate::ui::dialogs::Leave) {
    use zeroize::Zeroize;

    app.backup_recovery_code = None;
    app.backup_staged = None;
    app.backup_code_saved = false;
    app.backup_pw_buf.zeroize();
    app.backup_pw_confirm.zeroize();
    app.backup_pw_error.clear();
    leave_flow(app, leave);
}

/// `← Back` on the recovery-code screen, once its box is ticked: back to the
/// password screen, with nothing written.
///
/// SECURITY: the code and the staged backup — its payload copy and its
/// password copy — are dropped, which is their wipe; the next
/// [Choose location…] draws a new code for a new file. The two password fields
/// stay as the user left them on screen 1, which is where Back goes: the same
/// flow, so `open_dialog` wipes nothing else.
fn back_to_backup_password(app: &mut crate::app::App) {
    app.backup_recovery_code = None;
    app.backup_staged = None;
    app.backup_code_saved = false;
    app.open_dialog(ActiveDialog::BackupPassword);
}

/// Applies the outcome of a [`crate::jobs::Job::Backup`].
pub(crate) fn finish_backup(app: &mut crate::app::App, result: Result<(), String>) {
    use zeroize::Zeroize;

    match result {
        Ok(()) => {
            app.backup_pw_buf.zeroize();
            app.backup_pw_confirm.zeroize();
            app.backup_pw_error.clear();
            // Both were consumed by the job that just finished; `None` here is
            // belt and braces for the paths that did not reach it.
            app.backup_recovery_code = None;
            app.backup_staged = None;
            app.backup_code_saved = false;
            app.close_flow(crate::app::WindowFlow::Backup);
            app.set_status_for(t().backup_created_notice, crate::app::SECURITY_NOTICE_SECS);
        }
        Err(e) => {
            // SECURITY: the code this failed backup was generated under is
            // dropped — and so wiped — rather than carried into the next
            // attempt. Every backup gets its own, and a retry is a new backup,
            // so the code typed back for this one goes with it.
            app.backup_recovery_code = None;
            app.backup_staged = None;
            app.backup_code_saved = false;
            let backup_failed =
                crate::i18n::fill(t().backup_error, &[("error", &core_message(&e))]);
            // `BUG-17`: if a window other than the backup's own is open by now —
            // Tag Names with half-typed names, Identity, Settings — reopening the
            // backup window here would replace it, and `open_dialog`'s clean-up
            // of the window it replaced would wipe what was typed there. The
            // failure goes to the status line instead, for as long as a failed
            // save is, and the user starts the backup again. Since `DEC-11` the
            // backup's window stays up for the whole job, so this is the
            // safeguard, not the ordinary path; it used to close at the spawn.
            let something_else_is_open = app.active_dialog != ActiveDialog::None
                && app.active_dialog.flow() != Some(crate::app::WindowFlow::Backup);
            if something_else_is_open {
                app.set_status_for(backup_failed, crate::app::SECURITY_NOTICE_SECS);
            } else {
                app.open_dialog(ActiveDialog::BackupPassword);
                app.backup_pw_error = backup_failed;
            }
        }
    }
}

/// Exchange → Send: opens the window that asks for the recipient.
///
/// `BUG-62`: refused over unsaved edits, as a backup and a restore are. The file is
/// made from the vault, so it held the note as it was saved last: the sender read one
/// text in the editor, and the recipient got another.
fn cmd_secure_send_prompt(app: &mut crate::app::App) {
    if app.has_unsaved_changes() {
        app.set_status_for(
            t().status_unsaved_before_send,
            crate::app::SECURITY_NOTICE_SECS,
        );
        return;
    }
    app.secure_send_contact_idx = 0;
    app.open_dialog(ActiveDialog::SecureSend);
}

/// Opens the restore flow: pick a backup file, read its header, and hand off
/// to the backup-password dialog. Shared with the lock screen (B10/F13), which
/// offers Restore before the vault is ever unlocked.
pub(crate) fn cmd_restore(app: &mut crate::app::App) {
    // See `cmd_backup`. Restore is reachable from Ctrl+Shift+R *and* from the
    // unlock screen, where there is no open vault at all.
    app.opened_from_settings = false;

    // `DEC-1` (owner's decision, 2026-12-21): refused with unsaved edits, as a
    // backup is. A completed restore locks the session, and the lock does not
    // save: the edits were simply gone, and the safety copy the restore keeps
    // holds only what was on disk. Said before the file picker, so no file is
    // chosen for a restore that cannot start. The lock screen has no editor, so
    // this never fires there.
    if app.has_unsaved_changes() {
        app.set_status_for(
            t().status_unsaved_before_restore,
            crate::app::SECURITY_NOTICE_SECS,
        );
        return;
    }
    crate::ui::file_window::ask(app, Purpose::Restore);
}

/// `BUG-18`: says a Restore refusal where the user is looking.
///
/// [`begin_restore_from`] reports its refusals — the live vault picked as a
/// backup, a file too large, unreadable, too old or not a vault — on the status
/// line, and the lock screen, which offers **Restore from backup** too, draws no
/// status line: picked there, a wrong file did nothing visible at all. On the
/// lock screen the same sentence goes to its error line, as a restore's own
/// outcome already does (`set_restore_outcome`).
pub(crate) fn mirror_on_the_lock_screen(app: &mut crate::app::App) {
    if app.screen == crate::app::AppScreen::Lock {
        app.lock_error.clone_from(&app.status_message);
    }
}

/// Goes on with the restore now that the user has chosen a file.
pub(crate) fn begin_restore_from(app: &mut crate::app::App, path: &std::path::Path) {
    use zeroize::Zeroize;
    let path = path.to_path_buf();

    // SECURITY: the live vault is not a backup (F-02). Picked as one, its
    // trailer — the lock screen's counter — would become the Restore counter:
    // a failed Restore would write into `vault.agamemlock`, and on a TPM-bound
    // vault the two flows' differently keyed trailers each failed the other's
    // tag and read as zero. Refused here, before the file is read and before
    // any counter is seeded, so every entry point — the main window's menu,
    // shortcut and Settings row, and the lock screen's two buttons — is covered
    // by one check. The comparison is by file identity, not by string: see
    // `storage::is_live_vault_file`. Safety copies and any other backup in the
    // vault directory are different files and stay valid sources.
    if crate::vault::storage::is_live_vault_file(&path) {
        app.set_status_for(
            t().err_restore_from_live_vault,
            crate::app::SECURITY_NOTICE_SECS,
        );
        mirror_on_the_lock_screen(app);
        return;
    }

    if let Err(e) = crate::vault::storage::reject_oversized_file(&path) {
        app.set_status(core_message(&e));
        mirror_on_the_lock_screen(app);
        return;
    }

    // Read raw bytes
    let backup_bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            app.set_status(fill(
                t().status_cannot_read_backup,
                &[("error", &core_message(&e))],
            ));
            mirror_on_the_lock_screen(app);
            return;
        }
    };

    // Parse header to extract vault name and UUID (no password required).
    // A backup an older AgamemLock wrote is refused by name rather than as
    // "invalid": the user picked the right file, it is simply too old. Both
    // answers come from the header's own category now, not from comparing the
    // message against a constant.
    let header = match crate::vault::format::parse_header(&backup_bytes) {
        Ok(h) => h,
        Err(crate::vault::error::HeaderError::Legacy) => {
            app.set_status_for(t().status_legacy_file, crate::app::SECURITY_NOTICE_SECS);
            mirror_on_the_lock_screen(app);
            return;
        }
        Err(crate::vault::error::HeaderError::Malformed) => {
            app.set_status_for(t().status_malformed_file, crate::app::SECURITY_NOTICE_SECS);
            mirror_on_the_lock_screen(app);
            return;
        }
    };

    // Read file modification date from filesystem metadata
    let file_date = std::fs::metadata(&path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let secs = i64::try_from(
                t.duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs(),
            )
            .unwrap_or(i64::MAX);
            chrono::DateTime::<chrono::Utc>::from_timestamp(secs, 0)
                .map(|dt| dt.format(UTC_STAMP_FORMAT).to_string())
                .unwrap_or_default()
        })
        .unwrap_or_default();

    // The key this file's trailer is tagged under, from this file's header, by
    // the helper the lock screen uses — `None` for every unbound file, which is
    // every real backup. See `restore_trailer_key`.
    app.restore_tpm_supplement = crate::vault::storage::counter_trailer_supplement(&header);
    app.restore_backup_path = path.to_string_lossy().into_owned();
    app.restore_vault_name = header
        .vault_name
        .unwrap_or_else(|| t().common_unknown.to_string());
    app.restore_file_date = file_date;
    app.restore_backup_uuid = header.vault_uuid;
    // What this file needs, taken from the file. The whole purpose of the
    // header flag: a backup written years ago says for itself that it takes two
    // secrets, so the user does not have to remember which kind it was — and a
    // safety copy or an older unbound vault, which carries no code, still opens
    // with a password alone.
    app.restore_needs_recovery_code = header.recovery_code_required;
    app.restore_bytes = backup_bytes;
    // SECURITY: `zeroize`, not `clear` — a previous restore attempt in this
    // session leaves a backup password in this buffer, and `clear` would drop
    // only its length.
    app.restore_password_buf.zeroize();
    // SECURITY: `zeroize` for the same reason — a previous restore attempt in
    // this session leaves a recovery code in this buffer.
    app.restore_recovery_code_buf.zeroize();
    app.restore_password_error.clear();
    // SECURITY: seed this backup's own counter from disk.
    //
    // This is what makes cancelling the restore and starting it again cost
    // something. The count is keyed by the UUID just read out of *this backup's*
    // header, so it is specific to the vault being guessed at; it is read here,
    // on every entry to the flow, so a count written by a previous attempt —
    // in this session or in one before the application was last closed — is
    // picked straight back up. The outstanding wait comes from the persisted
    // time of that last failure rather than from an `Instant` that dies with
    // the process, exactly as `App::new` seeds the lock screen's.
    //
    // It is emphatically *not* `app.failed_attempts`: that is the live vault's
    // count, and a guess at a backup is not a guess at it.
    seed_restore_counter(app);
    app.open_dialog(ActiveDialog::RestorePassword);
}

/// Opens the Settings dialog, staging what the vault currently holds.
///
/// One staging value, for the one row that commits something: the auto-lock
/// timeout. It reaches the vault only when that row's own inline [Save] is
/// pressed, so closing Settings discards it.
/// Opens the panic wipe's first confirmation — the one that has to be typed.
///
/// A function of its own rather than two lines inside the Settings
/// match arm, for the reason every other door in this module is one: the row
/// that opens it is not the only thing that has to be able to, and a test
/// driving the door should drive the same code the row does. It is the one
/// control the panel carries that destroys rather than opens, and it carries no
/// check of its own on purpose — `security::wipe` records why ("No open vault is
/// required"), and the typed confirmation behind this is the gate.
/// Closes a flow the user abandoned, and puts them where they asked to be.
///
/// The one place the difference between the two ways out is spelled: `Back`
/// re-opens Settings, `Cancel` goes back to the vault. Everything
/// *else* about abandoning a flow — zeroizing its buffers, clearing its errors,
/// forgetting a staged backup — is the caller's, and is the same for both,
/// which is why the cleanup is never written here.
///
/// Back goes through `cmd_open_settings`, the one function `Ctrl+P` and the
/// Security trigger also use, so the staged auto-lock value, the leftover-file
/// scan and the spent acknowledgement are set up exactly as they are on any
/// other open of the panel.
///
/// SECURITY, for the panic-wipe flow in particular: the only thing in this
/// application that destroys the vault is
/// `security::wipe::execute_vault_wipe`, reached from the second
/// confirmation's own button. `\u{2715}`, Escape and `\u{2190} Back` all arrive
/// here instead, from either step, and none of them destroys anything.
fn leave_flow(app: &mut crate::app::App, leave: crate::ui::dialogs::Leave) {
    match leave {
        crate::ui::dialogs::Leave::Back => cmd_open_settings(app),
        crate::ui::dialogs::Leave::Cancel => app.close_dialog(),
    }
}

fn cmd_wipe_prompt(app: &mut crate::app::App) {
    // See `cmd_change_password`.
    app.opened_from_settings = false;
    app.wipe_confirm_input.clear();
    app.open_dialog(ActiveDialog::WipeConfirm);
}

pub(crate) fn cmd_open_settings(app: &mut crate::app::App) {
    // No `close_search` here any more (decision 29). It was the convention
    // every command that changed what the left panel was doing followed, and
    // what it bought was the search box giving up the keyboard and its query
    // being wiped. With a window open the search bar is no longer interactive
    // and the editor takes no focus (`note_list::show`, `note_editor::show`),
    // so neither is needed; a search or tag filter that was active stays
    // active and goes on filtering the list.
    app.settings_autolock = app.vault.as_ref().map_or(15, |v| v.autolock_minutes);
    // The Vault Info block's Vault folder button copies this. Resolved once
    // per opening rather than on each frame the window is redrawn: it is a
    // `current_exe`-relative path and cannot change while the window is up.
    app.vault_folder = vault_folder_display();
    app.open_dialog(ActiveDialog::Settings);
}

/// Opens Settings → Delete leftover files.
///
/// The acknowledgement that arms [Delete All] is false on every opening:
/// it is an acknowledgement of this visit, not a setting, and carrying one in
/// from a previous open would put a live destructive button in front of a user
/// who has not read the sentence beside it. One `read_dir` per opening, never
/// per frame; the delete itself rescans.
fn cmd_open_delete_leftovers(app: &mut crate::app::App) {
    app.delete_leftovers_confirmed = false;
    app.leftover_files = Some(crate::backup::restore::leftover_vault_files());
    app.open_dialog(ActiveDialog::DeleteLeftovers);
}

/// Securely deletes every safety copy Settings found, then rescans.
///
/// SECURITY: each file is a complete encrypted vault under an old password, so
/// they go through `security::wipe::secure_delete` — three overwrite passes and
/// then the unlink — rather than `remove_file`, exactly as a wiped vault does.
///
/// Every file is attempted even after one fails: the failure is usually
/// per-file (another process holding a handle, a read-only attribute), and
/// stopping at the first would leave copies behind that could have gone. The
/// message names the first failure and the rescan afterwards is what actually
/// says how many are left.
///
/// # It does not reach the machine-local Restore attempt entries, deliberately
///
/// Those entries (§3.8) are the other state this application keeps about a
/// vault, and they are not files — so when they were added, whether this
/// button's scope should grow to include them was a real question. It should
/// not, and the reason is not that they are inconvenient to reach:
///
/// * **They are not leftovers.** A safety copy is leftover because the restore
///   it belonged to is over. A Restore attempt entry has a job it is still
///   doing: the vault is still here, the backups are still out there, and the
///   lockouts they carry are still owed. They are cleared by the one thing that
///   proves they were paid — a correct backup password — not by housekeeping.
/// * **Clearing them here would be a one-click throttle reset.** This button
///   sits in Settings, which needs an *unlocked* vault. Anyone at an unlocked
///   session could wipe the Restore lockout for every backup of every vault
///   this account has ever been guessed at, from a control whose stated purpose
///   is deleting leftover *files*. A security control that can be undone by a
///   button nobody would expect to undo it is not one.
///
/// The panic wipe is the opposite case and removes them (`security::wipe`), and
/// the asymmetry is the whole argument: a wipe destroys the vault, so the
/// throttle has no job left and the only thing that matters is the UUID trace.
/// Here the vault survives, so the throttle still matters and the trace does
/// not dominate.
///
/// Nothing in the row needs rewording for this. Its label is "Leftover vault
/// files", its count line says how many *files* were found, and the
/// acknowledgement is about what deleting them cannot undo — the feature scopes
/// itself to files in its own words and has never claimed to reach anything
/// else. `the_leftover_delete_does_not_touch_machine_local_counters` holds it
/// to that.
fn cmd_delete_leftover_files(app: &mut crate::app::App) {
    let paths = app.leftover_files.clone().unwrap_or_default();
    let mut deleted = 0_usize;
    let mut first_error: Option<String> = None;
    for path in &paths {
        match crate::security::wipe::secure_delete(path) {
            Ok(()) => deleted += 1,
            Err(e) => {
                if first_error.is_none() {
                    let name = path
                        .file_name()
                        .map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy());
                    first_error = Some(fill(
                        t().file_and_error,
                        &[("name", &name), ("error", &core_message(&e))],
                    ));
                }
            }
        }
    }

    if let Some(e) = first_error {
        app.set_status_for(
            fill(t().status_leftovers_not_all, &[("error", &e)]),
            crate::app::SECURITY_NOTICE_SECS,
        );
    } else {
        app.set_status(crate::i18n::plural(
            &t().status_leftovers_deleted,
            deleted as u64,
        ));
    }
    app.leftover_files = Some(crate::backup::restore::leftover_vault_files());
}

/// F15: starts the re-encryption of the open vault under a new master password.
///
/// The cheap local checks happen here, on the UI thread; everything from the
/// first derivation onwards happens in one job. That is three Argon2id runs —
/// decode under the current password, encode under the new one, then adopt the
/// key the session must carry — with the file write between them, and the user
/// sees **one** busy state from submit to outcome rather than three freezes.
///
/// A TPM binding survives the change: it is a pair of fields in the one
/// container format, and only the body is re-encrypted.
///
/// Returns an error message suitable for display inside the dialog when the
/// operation could not even be started.
fn apply_password_change(ctx: &egui::Context, app: &mut crate::app::App) -> Result<(), String> {
    if app.pending.is_some() {
        return Ok(());
    }

    // The cheap local checks first, before spending an Argon2id derivation.
    if app.change_pwd_new != app.change_pwd_confirm {
        return Err(t().common_passwords_mismatch.to_string());
    }
    // The validator's own message, not a second copy of the policy: the two
    // used to disagree the moment either changed.
    if let Some(err) = crate::ui::dialogs::validate_password(&app.change_pwd_new) {
        return Err(fill(t().chpw_rejected, &[("reason", &err)]));
    }
    // Belt and braces: the dialog already refuses to submit an unchanged
    // password, but nothing else guarantees a caller went through it.
    if app.change_pwd_new == app.change_pwd_current {
        return Err(t().chpw_must_differ.to_string());
    }

    // Prove the user knows the current password by decrypting the vault on
    // disk with it — never by comparing against the copy held in memory. The
    // bytes are read here; the decryption is the job's first act.
    let bytes = crate::vault::storage::read_vault_bytes()
        .map_err(|e| fill(t().err_cannot_read_vault, &[("error", &core_message(&e))]))?;

    // WINDOWS: release the vault file lock before the job starts. The handle
    // `App` holds while unlocked is opened without `FILE_SHARE_DELETE`, so the
    // atomic rename inside the job would fail with "Access is denied" (os error
    // 5) while it is open. It is re-acquired in `finish_change_password`.
    //
    // THE NEW WINDOW. The vault file is **unlocked for the whole job**, not for
    // the duration of a rename as it was when this ran inline. That is three
    // Argon2id derivations — decode under the old password, encode under the
    // new one, adopt the key the session must carry — with a file write between
    // them. At the 0.6 s per derivation `Cargo.toml` records for an optimised
    // build, roughly **two seconds**, and several times that on an older CPU or
    // a slow disk. Against a rename, call it two seconds instead of two
    // milliseconds: a thousandfold widening, and it is worth saying in those
    // terms rather than calling it "slightly longer".
    //
    // WHY THAT IS ACCEPTABLE HERE. The handle was never a security boundary —
    // `vault::storage::acquire_vault_file_lock` sets out what it is and is not.
    // It is a best-effort barrier against an accidental delete *while the
    // application is running*, and it is absent entirely whenever it is not,
    // which is almost always. A two-second gap inside a session is a smaller
    // hole than the hours between sessions that the design already accepts.
    // What makes a *second AgamemLock* unlikely is the single-instance mutex:
    // a courtesy, not a boundary, and absent if Windows refuses it (D-07).
    //
    // And the alternative is worse, not better: holding the handle across the
    // job would make the job's own rename fail, so the choice is not "short
    // window or long window" but "long window or no atomic save".
    let _ = app.take_vault_file_lock();

    app.change_pwd_error = None;
    app.pending = Some(crate::jobs::spawn(
        ctx,
        crate::jobs::Job::ChangePassword {
            current: zeroize::Zeroizing::new(app.change_pwd_current.clone()),
            new: zeroize::Zeroizing::new(app.change_pwd_new.clone()),
            vault_bytes: bytes,
        },
        None,
    ));
    // SECURITY: both passwords are now the job's, which wipes them on the
    // worker. The UI buffers are wiped rather than left holding copies for the
    // seconds the job takes. The visible cost is that a wrong current password
    // has to be retyped — which is what the lock screen already asks for, and
    // what it asked for here too before the fields were kept across a failure.
    app.clear_change_password_fields();
    Ok(())
}

/// Starts the enable- or disable-TPM job.
///
/// Both toggles are three derivations with a file write and NCrypt calls
/// between them — decode, encode, adopt — so each runs end to end on the worker
/// and the user sees one busy state rather than three. The sweep on the disable
/// path keeps its position relative to the key deletion; see
/// `jobs::disable_tpm`, which is where that ordering now lives.
fn start_tpm_job(ctx: &egui::Context, app: &mut crate::app::App, enable: bool) {
    use zeroize::Zeroize;

    if app.pending.is_some() {
        return;
    }
    let bytes = match crate::vault::storage::read_vault_bytes() {
        Ok(bytes) => bytes,
        Err(e) => {
            app.tpm_dialog_error = fill(t().err_failed_read_vault, &[("error", &core_message(&e))]);
            return;
        }
    };

    // WINDOWS: release the vault file lock before the job starts, or the atomic
    // rename inside it fails with os error 5 — see `apply_password_change`.
    //
    // Same window, same reasoning: the vault file is **unlocked for the whole
    // job** — two Argon2id derivations, a file write, and on the disable path
    // an NCrypt key deletion and an orphan sweep — roughly two seconds, against
    // the milliseconds a rename took. `apply_password_change` carries the
    // argument for why that is acceptable; it applies here unchanged, and the
    // NCrypt calls add no exposure of the vault *file* at all.
    let _ = app.take_vault_file_lock();

    let password = zeroize::Zeroizing::new(app.tpm_dialog_password.clone());
    let job = if enable {
        crate::jobs::Job::EnableTpm {
            password,
            vault_bytes: bytes,
        }
    } else {
        crate::jobs::Job::DisableTpm {
            password,
            vault_bytes: bytes,
        }
    };

    app.tpm_dialog_error.clear();
    app.pending = Some(crate::jobs::spawn(ctx, job, None));
    // SECURITY: the master password has been moved into the job, which wipes it
    // on the worker. The UI buffer is wiped here rather than being left holding
    // a copy for the seconds the job takes — the same discipline the lock
    // screen applies. The visible cost is that a wrong password has to be
    // retyped, which is what the lock screen already asks for.
    app.tpm_dialog_password.zeroize();
}

/// Applies the outcome of a [`crate::jobs::Job::EnableTpm`].
pub(crate) fn finish_enable_tpm(
    app: &mut crate::app::App,
    result: Result<crate::jobs::Rewritten, crate::vault::error::UnlockFailure>,
) {
    finish_tpm_toggle(app, result, true);
}

/// Applies the outcome of a [`crate::jobs::Job::DisableTpm`].
pub(crate) fn finish_disable_tpm(
    app: &mut crate::app::App,
    result: Result<crate::jobs::Rewritten, crate::vault::error::UnlockFailure>,
) {
    finish_tpm_toggle(app, result, false);
}

/// Starts the job that proves the master password before screen-capture
/// protection is turned on or off (`REL-04`).
///
/// `start_tpm_job`'s path: the live vault's bytes are read, the typed password
/// is moved into the job — which wipes it on the worker — and the dialog's
/// buffer is wiped at once, so a wrong password is retyped exactly as in the
/// TPM dialogs. The job only decodes, so the vault file lock is kept: nothing
/// is renamed while it runs.
fn start_capture_job(ctx: &egui::Context, app: &mut crate::app::App, enable: bool) {
    use zeroize::Zeroize;

    if app.pending.is_some() {
        return;
    }
    let bytes = match crate::vault::storage::read_vault_bytes() {
        Ok(bytes) => bytes,
        Err(e) => {
            app.capture_dialog_error =
                fill(t().err_failed_read_vault, &[("error", &core_message(&e))]);
            return;
        }
    };
    let password = zeroize::Zeroizing::new(app.capture_dialog_password.clone());
    let job = if enable {
        crate::jobs::Job::EnableCapture {
            password,
            vault_bytes: bytes,
        }
    } else {
        crate::jobs::Job::DisableCapture {
            password,
            vault_bytes: bytes,
        }
    };
    app.capture_dialog_error.clear();
    app.pending = Some(crate::jobs::spawn(ctx, job, None));
    // SECURITY: as in `start_tpm_job`.
    app.capture_dialog_password.zeroize();
}

/// Applies the outcome of a [`crate::jobs::Job::EnableCapture`] or
/// [`crate::jobs::Job::DisableCapture`] (`REL-04`).
///
/// **A wrong password behaves as in the TPM dialogs**: the dialog reopens with
/// the decoder category's own sentence, nothing is charged, nothing changes.
///
/// **The setting is saved like the auto-lock timeout** — written into the open
/// payload and saved through [`persist_vault`] — and **a save that did not land
/// changes nothing**: the payload is put back as it was, the dialog reopens and
/// says the setting is unchanged, and `persist_vault` has already put the
/// reason on the status bar. The protection itself follows the payload at the
/// end of this frame (`App::sync_capture_protection`), so it can never be in
/// effect for a setting the file does not hold — and never missing for one it
/// does.
pub(crate) fn finish_capture_toggle(
    app: &mut crate::app::App,
    result: Result<(), crate::vault::error::UnlockFailure>,
    enable: bool,
) {
    use zeroize::Zeroize;

    let dialog = if enable {
        ActiveDialog::EnableCapture
    } else {
        ActiveDialog::DisableCapture
    };
    if let Err(e) = result {
        app.open_dialog(dialog);
        app.capture_dialog_error = core_message(&e.prompt_message());
        return;
    }
    let Some(before) = app.vault.as_ref().map(|v| v.screen_capture_protection) else {
        // The vault was locked while the job was out: nothing to change.
        return;
    };
    let unsaved_before = app.unsaved_on_disk;
    if let Some(vault) = app.vault.as_mut() {
        vault.screen_capture_protection = enable;
    }
    if persist_vault(app) {
        app.capture_dialog_password.zeroize();
        app.capture_dialog_error.clear();
        app.close_flow(crate::app::WindowFlow::Capture);
        app.set_status_for(
            if enable {
                t().capture_state_on
            } else {
                t().capture_state_off
            },
            crate::app::SECURITY_NOTICE_SECS,
        );
    } else {
        // Unchanged: memory goes back to what the file holds, and the flag
        // `persist_vault` raised for this one field is put back with it.
        if let Some(vault) = app.vault.as_mut() {
            vault.screen_capture_protection = before;
        }
        app.unsaved_on_disk = unsaved_before;
        app.open_dialog(dialog);
        t().capture_not_saved
            .clone_into(&mut app.capture_dialog_error);
    }
}

/// `T-08` — what to tell the user about the binding, from the file rather than
/// from the attempt.
///
/// `wanted` is what the operation was *for*; `on_disk` is what the vault file
/// says now. The sentence describes `on_disk`, always, and adds a clause only
/// when the two disagree — because a user who is told "enabled" when the file is
/// unbound, or "that failed" when the file is bound, goes on to act on it: §5.4
/// of ARCHITECTURE.md tells them to turn binding off before moving the vault to
/// another machine, and a vault they believe is unbound is one they will not
/// think to unbind.
fn tpm_binding_report(on_disk: &crate::vault::storage::BindingOnDisk, wanted: bool) -> String {
    use crate::vault::storage::BindingOnDisk;
    match on_disk {
        BindingOnDisk::Bound | BindingOnDisk::Unbound => {
            let bound = *on_disk == BindingOnDisk::Bound;
            let c = t();
            match (bound, bound == wanted) {
                (true, true) => c.tpm_state_on,
                (false, true) => c.tpm_state_off,
                (true, false) => c.tpm_state_on_unchanged,
                (false, false) => c.tpm_state_off_unchanged,
            }
            .to_owned()
        }
        // The live file cannot say, and nothing will pretend otherwise. By this
        // point `storage::write_vault_bytes` has already offered the state to
        // `vault::recovery`, so this is the case where recovery could not put a
        // vault in place either.
        BindingOnDisk::Unreadable(why) => {
            fill(t().tpm_state_unreadable, &[("error", &core_message(why))])
        }
    }
}

/// `T-08` — whether a failed toggle's own error needs the binding state said
/// alongside it.
///
/// It does **only** when the operation could have reached the write. Everything
/// but [`UnlockFailure::Internal`] is a refusal taken before a byte was written
/// — a wrong master password, a vault this machine cannot unseal, a container
/// that will not parse, a legacy file — and for those the user's own conclusion
/// ("nothing changed") is correct, so adding a sentence about the file would be
/// noise on the one screen where the next thing to do is retype a password.
///
/// `Internal` is the category [`crate::jobs`] maps a failed **write** into, and
/// the one where "that failed" is only half an answer: the write may have
/// landed and a step after it may not, or the rename may have failed and left
/// the live file unreadable with a bound temp file beside it. That is the state
/// `T-08` is about, and there the file has to speak for itself.
fn a_failed_toggle_needs_the_binding_state(e: &crate::vault::error::UnlockFailure) -> bool {
    matches!(e, crate::vault::error::UnlockFailure::Internal(_))
}

fn finish_tpm_toggle(
    app: &mut crate::app::App,
    result: Result<crate::jobs::Rewritten, crate::vault::error::UnlockFailure>,
    enabled: bool,
) {
    use zeroize::Zeroize;

    // `T-08` — read the binding back **before** anything is reported, and
    // before the file lock is re-taken: this is a read of the live vault's
    // header, and the lock the main window holds is the one every write site
    // releases around a file access for exactly this reason.
    let on_disk = crate::vault::storage::binding_on_disk();

    app.set_vault_file_lock(crate::vault::storage::acquire_vault_file_lock());

    // The field that mirrors the file is set from the file. When the file could
    // not say, it is left exactly as it was rather than moved on a guess — the
    // sentence below says so, and `tpm_enabled` drives the Settings control the
    // user would act on next.
    if let Some(bound) = on_disk.bound() {
        app.tpm_enabled = bound;
    }

    match result {
        Ok(rewritten) => {
            // The rewrite landed a fresh salt; take the key that matches it.
            app.session_key = Some(rewritten.key);
            app.tpm_key_name = rewritten.tpm_key_name;
            app.tpm_dialog_password.zeroize();
            app.tpm_dialog_error.clear();
            app.close_flow(crate::app::WindowFlow::Tpm);
            // `T-08`: the sentence describes the binding as the file has it,
            // never as the operation intended it. "TPM Protection enabled." was
            // printed on the strength of the job returning `Ok`, which is not
            // the same fact.
            app.set_status_for(
                tpm_binding_report(&on_disk, enabled),
                crate::app::SECURITY_NOTICE_SECS,
            );
        }
        Err(e) => {
            // The category's own words, from the same source the lock screen
            // uses: a wrong master password reads as one, a vault this machine
            // cannot unseal reads as that, and neither is dressed up as the
            // other. The binding state read back is said alongside it, because
            // "that failed" on its own is the half of the answer that cost a
            // vault: it says nothing about what the file now carries.
            app.open_dialog(if enabled {
                ActiveDialog::EnableTpm
            } else {
                ActiveDialog::DisableTpm
            });
            // `BUG-16`: back on the step that has the password box and the
            // error line. `open_dialog` starts every dialog on its first step,
            // and Enable TPM's first is the explanation, which draws no error:
            // a failure used to land there with nothing on screen — the `T-08`
            // sentence about what the file now carries included — and the ✕
            // that followed wiped it unread.
            if enabled {
                app.dialog_step = crate::ui::dialogs::ENABLE_TPM_STEPS - 1;
            }
            app.tpm_dialog_error = if a_failed_toggle_needs_the_binding_state(&e) {
                fill(
                    t().two_sentences,
                    &[
                        ("first", &core_message(&e.prompt_message())),
                        ("second", &tpm_binding_report(&on_disk, enabled)),
                    ],
                )
            } else {
                core_message(&e.prompt_message())
            };
        }
    }
}

/// Applies the outcome of a [`crate::jobs::Job::ChangePassword`].
pub(crate) fn finish_change_password(
    app: &mut crate::app::App,
    result: Result<crate::jobs::Rewritten, crate::vault::error::UnlockFailure>,
) {
    app.set_vault_file_lock(crate::vault::storage::acquire_vault_file_lock());

    match result {
        Ok(rewritten) => {
            // SECURITY: adopt the key the new vault is actually encrypted
            // under. Left holding the old one, the next note save would
            // re-encrypt the vault under the *previous* password — silently
            // undoing the change the user just made.
            app.session_key = Some(rewritten.key);
            // A successful change also clears any pending unlock penalty.
            // Nothing has to remove the counter trailer: the job wrote the
            // vault through a freshly written temp file, which carries none.
            app.failed_attempts = 0;
            app.delay_until = None;
            app.clear_change_password_fields();
            app.close_flow(crate::app::WindowFlow::ChangePassword);
            app.set_status_for(
                t().status_password_changed,
                crate::app::SECURITY_NOTICE_SECS,
            );
        }
        Err(e) => {
            app.open_dialog(ActiveDialog::ChangePassword);
            let why = match e {
                // The only failure the user can act on by retyping.
                crate::vault::error::UnlockFailure::Auth => t().chpw_wrong_current.to_string(),
                // Everything else used to be reported as a wrong current
                // password, which sent a user whose vault this machine cannot
                // unseal — or whose vault file is damaged — round a retype loop
                // for a password that was right.
                other => core_message(&other.prompt_message()),
            };
            // The dialog's three fields were wiped when the job was spawned, so
            // the user is looking at three empty boxes and has to be told why —
            // on every category, not only the retypeable one. See
            // `t().cleared_on_failure`.
            app.change_pwd_error = Some(fill(
                t().two_sentences,
                &[("first", &why), ("second", &t().cleared_on_failure)],
            ));
        }
    }
}

fn cmd_import(app: &mut crate::app::App) {
    // Fail fast if vault is already full
    let vault_full = app
        .vault
        .as_ref()
        .is_some_and(|v| v.notes.len() >= crate::notes::model::MAX_NOTES);
    if vault_full {
        app.set_status(fill(
            t().status_vault_full_import,
            &[("max", &crate::notes::model::MAX_NOTES)],
        ));
        return;
    }

    crate::ui::file_window::ask(app, Purpose::Get);
}

/// The Get picker's work once a file has been chosen: read it under its own
/// kind's size cap, then route an `.agasec` to the secure-import preview and
/// refuse everything else.
///
/// **`IMP-01`: Get takes only `.agasec`.** A vault-format file — the live vault,
/// a backup, a safety copy — is refused here, before any password is asked
/// for: nothing in this version writes a single-note `.agamemlock`, and a
/// password typed for one charged the *live* vault's counter, so a wrong guess
/// at another file delayed the user's own vault. A backup is opened by
/// Restore, which charges the backup's own record.
///
/// SECURITY (F-06): the read goes through
/// `backup::secure_exchange::read_file_under_its_cap`, the same reader the
/// command-line route in `ui::lock_screen` uses. It decides the file's kind by
/// its magic and refuses an `.agasec` over 1 MiB on metadata, before reading
/// it; this used to be the vault cap and a whole-file `fs::read`.
pub(crate) fn import_file_at(app: &mut crate::app::App, path: &std::path::Path) {
    use crate::backup::secure_exchange::{read_file_under_its_cap, ReadRefused};

    let import_bytes = match read_file_under_its_cap(path) {
        Ok(b) => b,
        Err(ReadRefused::Io(e)) => {
            app.set_status(fill(
                t().status_cannot_read_file,
                &[("error", &core_message(&e))],
            ));
            return;
        }
        Err(refused) => {
            app.set_status(core_message(&refused));
            return;
        }
    };

    // .agasec file (AGAMSEC1 or legacy ZELDASEC)? Route to secure import preview.
    if crate::backup::secure_exchange::is_agasec_file(&import_bytes) {
        cmd_import_agasec(app, &import_bytes);
        return;
    }

    // Not an exchange file: say what it is, and open nothing.
    let status = if crate::vault::format::is_vault_container(&import_bytes) {
        t().status_get_vault_file
    } else if crate::vault::format::is_legacy_container(&import_bytes) {
        t().status_legacy_file
    } else {
        t().status_malformed_file
    };
    app.set_status_for(status, crate::app::SECURITY_NOTICE_SECS);
}

pub(crate) fn cmd_import_agasec(app: &mut crate::app::App, bytes: &[u8]) {
    let has_identity = app
        .vault
        .as_ref()
        .and_then(|v| v.identity.as_ref())
        .is_some();
    if !has_identity {
        app.set_status(t().status_no_identity_found);
        return;
    }
    let identity = app
        .vault
        .as_ref()
        .and_then(|v| v.identity.as_ref())
        .expect("checked above")
        .clone();
    let contacts = app
        .vault
        .as_ref()
        .map(|v| v.contacts.clone())
        .unwrap_or_default();

    match crate::backup::secure_exchange::secure_import(&identity, &contacts, bytes) {
        Ok(received) => app.offer_received(received),
        Err(e) => {
            app.set_status(fill(
                t().status_secure_import_failed,
                &[("error", &core_message(&e))],
            ));
        }
    }
}

// ── Shared failed-attempt accounting ──────────────────────────────────────────
//
// SECURITY: every dialog that verifies a password against a vault-format file
// charges the one counter trailer inside `vault.agamemlock`. Restore
// (Ctrl+Shift+R) and Import (Ctrl+I) used to keep their own in-memory tallies,
// which made either of them an unmetered oracle: an attacker holding the vault
// file could hand it to Restore and guess as fast as Argon2id allows while the
// lock screen's persisted counter never moved. One vault file, one counter,
// one delay.

/// Full path to `vault.agamemlock`, or `None` if the vault directory is unknown.
///
/// `pub(crate)` because the lock screen resolves the same path for the same
/// reason — one counter trailer, one file to find it in.
pub(crate) fn vault_file_path() -> Option<std::path::PathBuf> {
    crate::vault::storage::vault_dir()
        .ok()
        .map(|d| d.join(crate::vault::storage::VAULT_FILE))
}

/// The vault's containing directory, as the Vault Info row prints and copies it.
///
/// Straight from [`crate::platform::vault_dir`], which is the one thing that
/// knows whether this process is a packaged (MSIX / Microsoft Store) build
/// writing to its own `LocalState` folder or an unpackaged one writing to
/// `%APPDATA%\AgamemLock`. A trailing separator so it reads as a folder rather
/// than as a file the user then goes looking for.
pub(crate) fn vault_folder_display() -> Option<String> {
    let dir = crate::platform::vault_dir()?;
    let mut text = dir.to_string_lossy().into_owned();
    if !text.ends_with(std::path::MAIN_SEPARATOR) {
        text.push(std::path::MAIN_SEPARATOR);
    }
    Some(text)
}

/// Asks for one frame at the moment a countdown label would next change.
///
/// Shared by the two dialogs that show one so that neither can drift back into
/// a fixed short interval. See [`crate::ui::dialogs::wait_label_refresh`] for
/// why the interval is not a constant.
fn request_countdown_frame(ctx: &egui::Context, until: Option<std::time::Instant>) {
    if let Some(until) = until {
        let remaining = until.saturating_duration_since(std::time::Instant::now());
        ctx.request_repaint_after(crate::ui::dialogs::wait_label_refresh(remaining));
    }
}

/// Reads the Restore attempt counter and puts the wait it has earned back on
/// the clock.
///
/// Called on every entry to the Restore flow, which is what makes the counter
/// survive a cancellation. Both halves matter: the *count* decides which tier
/// the next failure is priced at, and `remaining_delay` turns the persisted
/// time of the last failure into how much of that tier is still outstanding
/// now — so a relaunch mid-wait resumes the wait rather than clearing it.
///
/// # The counter is in two places, and neither one is redundant
///
/// **In the backup file**, as a 44-byte trailer identical in layout and tagging
/// to the live vault's (§3.8 of the reference). It was briefly a separate file
/// in the vault directory, which was wrong twice over: the file could be
/// deleted on its own, so resetting the throttle cost one `del` and left the
/// backup intact; and it stayed behind when the backup was copied to another
/// machine, so the guesses already spent against that backup were forgotten by
/// the one place a stolen backup is actually attacked from. In the trailer the
/// count is inseparable from the ciphertext it prices guesses at.
///
/// **And in this machine's registry**, keyed by the backup's vault UUID —
/// `security::attempts::read_machine_state`. Putting the count in the file
/// fixed carrying the file away and broke copying it: every copy of
/// `backup.agamemlock` carries its own trailer, so an attacker who makes ten
/// copies before making any attempt has ten independent attempt budgets and
/// pays nothing for the first nine lockouts. The UUID is the same in all ten,
/// and the registry entry no copy carries is what collapses them into one.
///
/// So the trailer is the record that **travels** and the registry entry is the
/// record that **cannot be duplicated**, and an attacker who defeats either one
/// is still held by the other.
fn seed_restore_counter(app: &mut crate::app::App) {
    let Some(path) = restore_backup_file(app) else {
        app.restore_failed_attempts = 0;
        app.restore_delay_until = None;
        return;
    };
    // Never fails: a backup with no trailer, or one whose tag does not verify,
    // both read as the zero state. That is the same failing-open rule the live
    // vault's trailer follows, and for the same reason — a damaged counter must
    // not be able to lock someone out of a backup that is theirs.
    let in_file =
        crate::security::attempts::read_state(&path, &restore_trailer_key(app)).unwrap_or_default();
    // The machine-local half, keyed by the UUID alone, which is what every copy
    // of this backup shares. Its own failing rule is the opposite of the
    // trailer's and is argued in `MachineState::as_state`: a damaged entry
    // there is priced at the ceiling rather than read as zero.
    let on_machine =
        crate::security::attempts::read_machine_state(&app.restore_backup_uuid).as_state();

    // SECURITY — the stricter of the two, field by field, and not "whichever
    // record is newer". The two are not competing copies of one fact: they
    // record guesses the other cannot see. The trailer knows what was spent
    // against *this file* on machines this one has never met; the registry
    // entry knows what was spent against *this vault* here, through every copy
    // of the backup the attacker has made. Taking either alone is a bypass, and
    // taking the lower of the two is both bypasses at once.
    let now = chrono::Utc::now().timestamp();
    app.restore_failed_attempts = in_file.count.max(on_machine.count);
    let remaining = in_file
        .remaining_delay(now)
        .max(on_machine.remaining_delay(now));
    app.restore_delay_until = (!remaining.is_zero()).then(|| std::time::Instant::now() + remaining);
}

/// The backup file the Restore flow is working on, if there is one.
///
/// Half the counter lives **inside** this file, so the path addresses that
/// half; the other half is addressed by `app.restore_backup_uuid` alone, which
/// is read out of this file's header when it is picked. Either way there is no
/// sibling file and no directory to resolve — this feature creates no files.
fn restore_backup_file(app: &crate::app::App) -> Option<std::path::PathBuf> {
    (!app.restore_backup_path.is_empty())
        .then(|| std::path::PathBuf::from(&app.restore_backup_path))
}

/// The key the picked file's trailer is tagged under: its own vault UUID, and
/// the TPM supplement **its own header** calls for.
///
/// For a real backup that is the UUID alone, exactly as before, and for the
/// same reason: a backup is re-encrypted unbound, so there is nothing sealed to
/// mix in — and mixing one in would tie the counter to the machine that wrote
/// the backup, which is precisely the machine a backup is carried away from.
/// `storage::counter_trailer_supplement` returns `None` for an unbound header,
/// so for every such file this key is byte-for-byte the one it always was.
///
/// The supplement comes from the file rather than from a constant `None`
/// because the file is not always unbound. A bound file — the live vault, which
/// `begin_restore_from` now refuses, or a copy of a bound vault — has a trailer
/// the lock screen keys *with* the supplement; keying it here *without* made
/// each flow's trailer fail the other's tag, and both fail open, so one Restore
/// guess reset the lock screen's count to zero (F-02). Taking the supplement
/// from the header, through the same helper the lock screen uses, keys one
/// trailer one way whichever flow touches it. It is read once, when the file
/// is picked, into `App::restore_tpm_supplement`.
fn restore_trailer_key(app: &crate::app::App) -> crate::security::attempts::TrailerKey<'_> {
    crate::security::attempts::TrailerKey {
        vault_uuid: &app.restore_backup_uuid,
        tpm_supplement: app.restore_tpm_supplement.as_deref(),
    }
}

/// The picked file, unless it is the live vault.
///
/// SECURITY: defence in depth behind `begin_restore_from`'s refusal (F-02).
/// The Restore counter's two writes — the charge and the reset — go through
/// this, so even a `restore_backup_path` that reached the live vault by some
/// route the picker check does not see can never have a Restore trailer
/// written into, or truncated off, `vault.agamemlock`.
fn restore_backup_file_to_write(app: &crate::app::App) -> Option<std::path::PathBuf> {
    restore_backup_file(app).filter(|path| !crate::vault::storage::is_live_vault_file(path))
}

/// How much of the *restore* delay is still outstanding, in whole seconds.
///
/// Not the live vault's delay: a guess at a backup is a guess at the vault *in
/// the backup*, which is very often not the one this machine holds. See
/// [`crate::app::App::restore_failed_attempts`].
fn restore_delay_remaining(app: &crate::app::App) -> Option<u64> {
    app.restore_delay_until.map(|until| {
        until
            .saturating_duration_since(std::time::Instant::now())
            .as_secs()
    })
}

/// Charges one rejected backup password to the backup's own counter and starts
/// the delay the new count earns.
///
/// What it does differently from the lock screen's charge is deliberate:
///
/// * It writes the trailer **inside the backup file**, not the live vault's,
///   and a registry entry keyed by the backup's own vault UUID. A wrong backup
///   password used to move the trailer inside `vault.agamemlock`, which meant a
///   failed restore locked the working vault the user could still open. Nothing
///   on this path touches that file, and nothing on it can name it: the
///   machine-local half takes a UUID and has no file argument at all.
/// * The trailer it writes is tagged with *this backup's* vault UUID, so the
///   count is the number of guesses at this vault and nothing else. It used to
///   be the live vault's count, which is why a user who had spent attempts on
///   the lock screen met the eight-hour tier on their first backup password
///   instead of the three-second one.
/// * There is no vault file lock to take. That handle is over
///   `vault.agamemlock`, and this writes a file the user chose in a picker.
///
/// What is the *same* is the rule a charge that did not land is priced by: an
/// attempt that could not be recorded is not a free one, so it is charged at
/// [`crate::security::attempts::MAX_DELAY_TIER`] for this session rather than
/// waved through. A charge refused because the picked file is the live vault
/// (`restore_backup_file_to_write`) is priced the same way.
pub(crate) fn charge_failed_restore(app: &mut crate::app::App) {
    use crate::security::attempts::{Charge, MachineCharge, MAX_DELAY_TIER};

    // One decision, both halves. `restore_backup_file_to_write` is the F-02
    // guard: a picked file that is the live vault charges neither half and is
    // priced at the ceiling, exactly as before.
    let target = restore_backup_file_to_write(app);

    // Half one — the trailer inside the picked file. It travels with the file,
    // so a backup carried to a machine that has never seen it still arrives
    // carrying what was spent against it elsewhere.
    let in_file = target.as_ref().and_then(|path| {
        match crate::security::attempts::charge(path, &restore_trailer_key(app)) {
            Charge::Persisted(state) => Some(state.count),
            Charge::Unwritable(why) => {
                eprintln!("[debug] restore attempt not charged to the backup: {why}");
                None
            }
            Charge::NotAContainer | Charge::NoVaultFile => None,
        }
    });

    // Half two — the machine-local entry, keyed by the vault UUID alone. It
    // does *not* travel with the file, which is the point: every copy of this
    // backup on this Windows account resolves to this one entry, so making
    // copies buys no extra attempts.
    let on_machine =
        target.as_ref().and_then(|_| {
            match crate::security::attempts::charge_machine(&app.restore_backup_uuid) {
                MachineCharge::Persisted(state) => Some(state.count),
                MachineCharge::Unwritable(why) => {
                    eprintln!("[debug] restore attempt not charged to this machine: {why}");
                    None
                }
            }
        });

    // SECURITY: an attempt that could not be recorded **in full** is not a
    // cheap one. Either half failing to land prices this session at the
    // schedule's ceiling — the same rule, and the same ceiling, the lock screen
    // applies to its one half. `max` rather than a plain assignment so a count
    // that did land above the ceiling is not quietly reduced by the failure of
    // the other half.
    app.restore_failed_attempts = match (in_file, on_machine) {
        (Some(file), Some(machine)) => file.max(machine),
        (file, machine) => MAX_DELAY_TIER
            .max(file.unwrap_or(0))
            .max(machine.unwrap_or(0)),
    };

    let delay = crate::security::attempts::delay_secs(app.restore_failed_attempts);
    app.restore_delay_until =
        (delay > 0).then(|| std::time::Instant::now() + std::time::Duration::from_secs(delay));
}

/// Gives back a charge taken for a failure that turned out not to be a guess.
///
/// The restore path's twin of the `attempts::reset` call in
/// `lock_screen::finish_unlock`, and it drops the record for the same reason
/// that one drops the trailer: reaching a non-`Auth` failure proves the
/// password was not the problem. `UnlockFailure::charges_attempt` is the single
/// place that judgement is made, so the two paths cannot drift apart on it.
///
/// The case it exists for is `Hardware`. The decoder consults the TPM only
/// inside the branch where the header HMAC has already verified, so a
/// hardware-bound backup carried to a machine that cannot unseal it fails
/// *after* proving the password right — and that is precisely the situation a
/// backup exists for. Charging it would be charging someone for owning their
/// own vault.
fn refund_restore_attempt(app: &mut crate::app::App) {
    clear_restore_counter(app);
}

/// Clears the backup's counter after a password that opened it.
///
/// **This is the refund of the charge taken before the derivation, not an
/// optional courtesy.** `render_restore_dialogs` charges the trailer *before*
/// spawning the job, so that killing the process mid-Argon2id cannot buy a free
/// guess — which means a password that turns out to be right has already been
/// charged for, and the charge has to come back. `finish_unlock` does exactly
/// this to the live vault on its own `Ok` path, for exactly this reason.
///
/// Without it a backup would accumulate a count across successful restores, and
/// a user restoring from the same USB stick months later would meet a tier they
/// had already paid off by proving, twice, that the backup was theirs.
///
/// Only this backup's trailer: another backup's count is another set of guesses
/// and is none of this one's business — which is automatic now that the count
/// lives in the file it is about.
pub(crate) fn clear_restore_counter(app: &mut crate::app::App) {
    // Truncates the trailer off the backup, exactly as `finish_unlock` does to
    // the live vault after a password that opened it. A backup that cannot be
    // written — read-only media, a file the user has no write access to — is
    // left as it is: the reset is a courtesy to the owner, and failing it costs
    // nothing but a count that was already paid for. Never the live vault's
    // trailer: that is the lock screen's count (F-02).
    if let Some(path) = restore_backup_file_to_write(app) {
        let _ = crate::security::attempts::reset(&path);
        // The machine-local half of the same refund. Both or neither: leaving
        // this one behind would mean a backup proven to be the user's own went
        // on carrying a count here, and the next legitimate restore of it would
        // meet a tier already paid off.
        //
        // Keyed by the vault UUID and nothing else, so it removes the entry the
        // charge wrote and cannot reach any other vault's — and cannot reach
        // the live vault's trailer, which is a file and not an entry at all.
        let _ = crate::security::attempts::reset_machine(&app.restore_backup_uuid);
    }
    app.restore_failed_attempts = 0;
    app.restore_delay_until = None;
}

// ── Dialog rendering ──────────────────────────────────────────────────────────

/// Draws whichever dialog `app.active_dialog` names.
///
/// **Every `ActiveDialog` variant has a renderer, and no dialog can be opened
/// into a blank screen** — verified, and recorded here because it looks like a
/// gap from the outside (`UI_AUDIT_01.md` §3, removed in #222). The `match` below is exhaustive
/// over the enum, so the compiler is what keeps it so; the one variant that
/// renders nothing *here* is `PromoteInterruptedSave`, which is a lock-screen
/// dialog drawn by `lock_screen::confirm_the_promotion` and reached on a screen
/// this function is not running on.
#[allow(clippy::too_many_lines)]
fn render_dialogs(ctx: &egui::Context, app: &mut crate::app::App) {
    use zeroize::Zeroize;

    // Decision 34: an incoming secure note that arrived while a window was open
    // waited for it; the first frame with nothing on screen shows it.
    if app.incoming_note_waiting && app.active_dialog == ActiveDialog::None {
        app.incoming_note_waiting = false;
        app.open_dialog(ActiveDialog::SecureImportPreview);
    }
    let placement = crate::ui::window::Placement::for_screen(app.screen);

    match &app.active_dialog {
        // Nothing for this screen to draw. The promotion confirmation is the
        // lock screen's: it is asked before a vault is open and `App::lock`
        // clears it, so the main window can never be the screen that has it. It
        // is named rather than swept into a wildcard, because this match is
        // exhaustive on purpose — a new dialog has to be placed by somebody.
        ActiveDialog::None | ActiveDialog::PromoteInterruptedSave => {}

        ActiveDialog::DeleteConfirm => {
            if let Some(confirmed) = crate::ui::dialogs::show_delete_confirm(ctx) {
                if confirmed {
                    do_delete(app);
                } else {
                    app.close_dialog();
                }
            }
        }

        ActiveDialog::NewNote => {
            use crate::ui::dialogs::NewNoteOutcome;
            if let Some(outcome) = crate::ui::dialogs::show_new_note_dialog(
                ctx,
                &mut app.new_note_title,
                &mut app.dialog_error,
            ) {
                if let NewNoteOutcome::Create(title) = outcome {
                    // A blank title never gets here: the dialog refuses it in
                    // place, with the focus kept in the field (1.2).
                    if app.vault.as_ref().is_some_and(|v| {
                        let lower = title.to_lowercase();
                        v.notes.iter().any(|n| n.title.to_lowercase() == lower)
                    }) {
                        crate::i18n::t()
                            .note_name_exists
                            .clone_into(&mut app.dialog_error);
                    } else if let Ok(id) = new_uuid() {
                        let now = chrono::Utc::now().timestamp();
                        let vault = app
                            .vault
                            .get_or_insert_with(|| crate::notes::model::VaultPayload::new(now));
                        let add_result = vault.add_note(id, &title, "", now);
                        match add_result {
                            Ok(()) => {
                                app.close_dialog();
                                app.new_note_title.clear();
                                app.dialog_error.clear();
                                // The new note exists now, so persist it before
                                // anything else: the unsaved-changes dialog below
                                // may hold the *selection* back, but the note the
                                // user just created is not in question.
                                let created = persist_vault(app);
                                // Ctrl+N is not blocked in edit mode, so creating
                                // a note is one more way to leave one behind
                                // unsaved. `switch_to_note` asks first.
                                if switch_to_note(app, id) {
                                    // Through the same door `cmd_edit` uses, so
                                    // this note opens with an undo history of
                                    // its own — see `App::begin_edit_session`.
                                    app.begin_edit_session();
                                    // Wipe rather than `clear()`: the buffer may
                                    // still hold the previously selected note's
                                    // plaintext.
                                    app.edit_buffer.zeroize();
                                    // The titlebar edits this buffer while edit
                                    // mode is on, so it starts as the title just
                                    // created — left empty, the first Save would
                                    // report an empty title for a note the user
                                    // has only just named.
                                    app.edit_title_buffer.zeroize();
                                    app.edit_title_buffer.clone_from(&title);
                                    app.edit_title_error.clear();
                                    // A new note is in no section until one is
                                    // picked and saved.
                                    app.edit_section = None;
                                }
                                if created {
                                    app.set_status(t().status_note_created);
                                }
                            }
                            Err(e) => {
                                app.dialog_error = core_message(&e);
                            }
                        }
                    } else {
                        // `M-18`: Windows supplied no randomness for the note's
                        // id. Nothing was created; the dialog stays open.
                        crate::i18n::t().job_lost.clone_into(&mut app.dialog_error);
                    }
                } else {
                    // Escape or the `\u{2715}`: closed, with no error.
                    app.close_dialog();
                    app.new_note_title.clear();
                    app.dialog_error.clear();
                }
            }
        }

        ActiveDialog::WipeConfirm => {
            if let Some(outcome) = crate::ui::dialogs::show_wipe_confirm_dialog(
                ctx,
                placement,
                &mut app.wipe_confirm_input,
                app.opened_from_settings,
            ) {
                match outcome {
                    // Typing "WIPE" only arms the wipe; the destructive click
                    // is the separate one in the final-confirmation dialog.
                    Ok(()) => app.open_dialog(ActiveDialog::WipeFinalConfirm),
                    // Every abandon route clears the typed word and leaves the
                    // vault alone; the only difference is where the user lands.
                    Err(leave) => leave_flow(app, leave),
                }
            }
        }

        ActiveDialog::WipeFinalConfirm => {
            // `BUG-10`: the clock starts when this dialog is opened
            // (`App::open_dialog`); `get_or_insert` only covers a dialog put up
            // some other way, and starts it now rather than arming at once.
            let shown_at = *app
                .wipe_final_shown_at
                .get_or_insert_with(std::time::Instant::now);
            let armed_in =
                crate::ui::dialogs::WIPE_FINAL_ARM_DELAY.saturating_sub(shown_at.elapsed());
            if let Some(outcome) = crate::ui::dialogs::show_wipe_final_confirm_dialog(
                ctx,
                placement,
                app.opened_from_settings,
                armed_in,
            ) {
                match outcome {
                    Ok(()) => {
                        crate::security::wipe::execute_vault_wipe(app);
                        // execute_vault_wipe calls std::process::exit — should not reach here
                    }
                    Err(leave) => leave_flow(app, leave),
                }
            }
        }

        ActiveDialog::IdentityDialog => {
            // The Exchange menu picks the tab; `take` means the user can still
            // switch tabs by hand once the dialog is open. The index mapping
            // lives on `IdentityTab` itself, so a fourth tab cannot be added
            // here and forgotten in the dialog.
            if let Some(tab) = app.identity_initial_tab.take() {
                app.identity_dialog_tab = tab.index();
            }
            if crate::ui::identity_dialog::show_identity_dialog(ctx, app) {
                app.close_dialog();
            }
        }

        ActiveDialog::SecureSend => {
            if crate::ui::identity_dialog::show_secure_send_dialog(ctx, app) {
                app.close_dialog();
            }
        }

        ActiveDialog::SecureImportPreview => {
            // `BUG-21`: closed only if it is still what is open. An import made
            // while a note has unsaved edits selects the imported note through
            // `switch_to_note`, which puts the Unsaved Changes question up in
            // the preview's place; closing "the dialog" here used to close that
            // question in the frame it opened, leaving the user on the old note
            // with the imported one never selected.
            if crate::ui::identity_dialog::show_secure_import_preview(ctx, app)
                && app.active_dialog == ActiveDialog::SecureImportPreview
            {
                app.close_dialog();
            }
        }

        // B10/F13: the restore flow is reachable from the lock screen too, so
        // all three of its dialogs live in one shared renderer.
        ActiveDialog::RestorePassword
        | ActiveDialog::RestoreNewPassword
        | ActiveDialog::RestoreSafetyCopy => {
            render_restore_dialogs(ctx, app);
        }
        ActiveDialog::BackupPassword => {
            let busy = app
                .busy_with(crate::jobs::Kind::Backup)
                .then_some(crate::jobs::Kind::Backup);
            if let Some(outcome) = crate::ui::dialogs::show_backup_password_dialog(
                ctx,
                placement,
                &mut app.backup_pw_buf,
                &mut app.backup_pw_confirm,
                &mut app.backup_pw_error,
                busy,
                app.opened_from_settings,
            ) {
                apply_backup_password(app, outcome);
            }
        }

        ActiveDialog::BackupRecoveryCode => {
            // The dialog is drawn first and acted on after, so that the
            // immutable borrow of the code and the mutable borrow of the
            // checkbox — two different fields of `app` — end before the
            // handlers below take the whole of it.
            use crate::ui::dialogs::RecoveryCodeAction;
            let busy = app
                .busy_with(crate::jobs::Kind::Backup)
                .then_some(crate::jobs::Kind::Backup);
            let code = app.backup_recovery_code.as_ref();
            let action = if code.is_some() || busy.is_some() {
                // `DEC-11`: with the code handed to the running job, the window
                // stays up as the job's own — "Encrypting…", nothing live —
                // until `finish_backup` closes it or reopens the password
                // screen with the error.
                crate::ui::dialogs::show_backup_recovery_code_dialog(
                    ctx,
                    placement,
                    code,
                    &mut app.backup_code_saved,
                    busy,
                )
            } else {
                // Nothing staged and nothing running means nothing to show,
                // and nothing to confirm: `start_staged_backup` closes the
                // dialog rather than leaving an empty window up.
                Some(RecoveryCodeAction::Create)
            };
            match action {
                Some(RecoveryCodeAction::Copy) => app.copy_recovery_code(),
                // SECURITY: the one route to the backup job, and the dialog
                // reports it only with the box ticked.
                Some(RecoveryCodeAction::Create) => start_staged_backup(ctx, app),
                Some(RecoveryCodeAction::Back) => back_to_backup_password(app),
                Some(RecoveryCodeAction::Cancel) => {
                    cancel_staged_backup(app, crate::ui::dialogs::Leave::Cancel);
                }
                None => {}
            }
        }

        ActiveDialog::Settings => {
            let tpm_available = crate::security::tpm::is_tpm_available();
            // What the vault currently holds, which is what the inline Save
            // button compares the staged value against. `persist_vault` stays
            // the one authority on whether a save actually happened — this only
            // decides whether the button is offered at all.
            let saved_autolock = app.vault.as_ref().map_or(15, |v| v.autolock_minutes);
            let tpm_enabled = app.tpm_enabled;
            let capture_enabled = app.capture_protection_wanted();
            // Built first, and owning everything it reports, so the mutable
            // borrow of `settings_autolock` below does not overlap it.
            let info = crate::ui::info_screen::VaultInfo {
                notes_used: app.vault.as_ref().map_or(0, |v| v.notes.len()),
                notes_limit: crate::notes::model::MAX_NOTES,
                contacts: app.vault.as_ref().map_or(0, |v| v.contacts.len()),
                contacts_limit: crate::notes::model::MAX_CONTACTS,
                uuid: app.vault_uuid,
                // From inside the vault, never from the file system (1.7).
                created_at: app.vault.as_ref().map_or(0, |v| v.created_at),
                tpm_enabled,
                // Sampled when Settings opened (`cmd_open_settings`), not
                // re-resolved per frame.
                folder: app.vault_folder.clone(),
            };
            if let Some(action) = crate::ui::dialogs::show_settings_dialog(
                ctx,
                crate::ui::dialogs::SettingsView {
                    autolock: &mut app.settings_autolock,
                    saved_autolock,
                    tpm_enabled,
                    tpm_available,
                    capture_enabled,
                    info: &info,
                    placement,
                },
            ) {
                use crate::ui::dialogs::SettingsAction;
                // Every row but Auto-lock leaves Settings for a sub-window. The
                // panel is closed — and so cleaned up — before the command runs
                // rather than after it decides: the command may refuse at the
                // door (D-18), and the status bar it refuses into is behind this
                // window. The flow it opens offers `\u{2190} Back` to the panel,
                // which is set *after* the command, because the command clears
                // it: see `App::opened_from_settings`.
                let open_from_settings =
                    |app: &mut crate::app::App, cmd: fn(&mut crate::app::App)| {
                        app.close_dialog();
                        cmd(app);
                        app.opened_from_settings = true;
                    };
                match action {
                    SettingsAction::SetLanguage(lang) => app.set_language(lang),
                    SettingsAction::SaveAutolock => {
                        let new_al = app.settings_autolock;
                        if let Some(vault) = app.vault.as_mut() {
                            vault.autolock_minutes = new_al;
                        }
                        app.autolock =
                            crate::security::autolock::AutoLockTimer::new_with_minutes(new_al);
                        // Settings stays open, and `persist_vault` reports its
                        // own failure, so "saved" is only claimed when it was.
                        if persist_vault(app) {
                            app.set_status(t().status_settings_saved);
                        }
                    }
                    SettingsAction::Backup => open_from_settings(app, cmd_backup),
                    SettingsAction::Restore => open_from_settings(app, cmd_restore),
                    SettingsAction::OpenSectionNames => open_from_settings(app, cmd_section_names),
                    SettingsAction::OpenChangePassword => {
                        open_from_settings(app, cmd_change_password);
                    }
                    SettingsAction::OpenEnableTpm => {
                        open_from_settings(app, |app| cmd_tpm_protection(app, true));
                    }
                    SettingsAction::OpenDisableTpm => {
                        open_from_settings(app, |app| cmd_tpm_protection(app, false));
                    }
                    SettingsAction::OpenEnableCapture => {
                        open_from_settings(app, |app| cmd_capture_protection(app, true));
                    }
                    SettingsAction::OpenDisableCapture => {
                        open_from_settings(app, |app| cmd_capture_protection(app, false));
                    }
                    SettingsAction::OpenDeleteLeftovers => {
                        open_from_settings(app, cmd_open_delete_leftovers);
                    }
                    SettingsAction::Wipe => open_from_settings(app, cmd_wipe_prompt),
                    // A help page, in the same window and the same flow: no
                    // cleanup runs between the two, and `← Back` on the page
                    // returns here through `cmd_open_settings`.
                    SettingsAction::Help(page) => {
                        app.help_page = page;
                        app.open_dialog(ActiveDialog::Help);
                    }
                    // The path is already on egui's copy channel, which is
                    // what arms the 30-second clipboard auto-clear; the status
                    // line is all that is left to say.
                    SettingsAction::CopiedVaultFolder => {
                        app.set_status(t().vault_folder_copied);
                    }
                    SettingsAction::Close => app.close_dialog(),
                }
            }
        }

        ActiveDialog::DeleteLeftovers => {
            use crate::ui::dialogs::LeftoversAction;
            let action = crate::ui::dialogs::show_delete_leftovers_dialog(
                ctx,
                placement,
                app.leftover_files.as_deref().unwrap_or(&[]),
                &mut app.delete_leftovers_confirmed,
                app.dialog_page,
            );
            match action {
                Some(LeftoversAction::Delete) => {
                    cmd_delete_leftover_files(app);
                    // …and the acknowledgement is spent. A tick that survived
                    // its own delete would leave the button armed for whatever
                    // lands in that folder next.
                    app.delete_leftovers_confirmed = false;
                    app.dialog_page = 0;
                }
                Some(LeftoversAction::Back) => cmd_open_settings(app),
                Some(LeftoversAction::Close) => app.close_dialog(),
                Some(LeftoversAction::Page(p)) => app.dialog_page = p,
                None => {}
            }
        }

        ActiveDialog::SectionNames => {
            if let Some(outcome) = crate::ui::dialogs::show_section_names_dialog(
                ctx,
                placement,
                &mut app.section_names_buf,
                &app.dialog_error,
                app.opened_from_settings,
            ) {
                match outcome {
                    Ok(()) => apply_section_names(app),
                    Err(leave) => {
                        forget_section_names_buf(app);
                        leave_flow(app, leave);
                    }
                }
            }
        }

        ActiveDialog::ChangePassword => {
            let error = app.change_pwd_error.clone();
            let busy = app
                .busy_with(crate::jobs::Kind::ChangePassword)
                .then_some(crate::jobs::Kind::ChangePassword);
            if let Some(action) = crate::ui::dialogs::show_change_password_dialog(
                ctx,
                placement,
                &mut app.change_pwd_current,
                &mut app.change_pwd_new,
                &mut app.change_pwd_confirm,
                error.as_deref(),
                busy,
                app.opened_from_settings,
            ) {
                use crate::ui::dialogs::SubDialogAction;
                match action {
                    SubDialogAction::Submit => {
                        // A password change keeps the TPM binding: it is a
                        // field, not a file version, so there is nothing here
                        // to report as lost. The outcome is reported by
                        // `finish_change_password` once the job returns.
                        if let Err(e) = apply_password_change(ctx, app) {
                            app.change_pwd_error = Some(e);
                        }
                    }
                    // Caught before the derivation: re-encrypting the vault
                    // under the password it already has costs an Argon2id run
                    // and a full rewrite to change nothing.
                    SubDialogAction::SameAsCurrent => {
                        app.change_pwd_error = Some(t().chpw_must_differ.to_string());
                    }
                    SubDialogAction::Back => cmd_open_settings(app),
                    SubDialogAction::Cancel => app.close_dialog(),
                }
            }
        }

        ActiveDialog::EnableTpm | ActiveDialog::DisableTpm => {
            let enable = app.active_dialog == ActiveDialog::EnableTpm;
            let kind = if enable {
                crate::jobs::Kind::EnableTpm
            } else {
                crate::jobs::Kind::DisableTpm
            };
            let error = if app.tpm_dialog_error.is_empty() {
                None
            } else {
                Some(app.tpm_dialog_error.clone())
            };
            let busy = app.busy_with(kind).then_some(kind);
            let action = if enable {
                crate::ui::dialogs::show_enable_tpm_dialog(
                    ctx,
                    placement,
                    &mut app.dialog_step,
                    &mut app.tpm_dialog_password,
                    error.as_deref(),
                    busy,
                    app.opened_from_settings,
                )
            } else {
                crate::ui::dialogs::show_disable_tpm_dialog(
                    ctx,
                    placement,
                    &mut app.dialog_step,
                    &mut app.tpm_dialog_password,
                    error.as_deref(),
                    busy,
                    app.opened_from_settings,
                )
            };
            if let Some(action) = action {
                use crate::ui::dialogs::SubDialogAction;
                match action {
                    SubDialogAction::Submit => start_tpm_job(ctx, app, enable),
                    SubDialogAction::Back => cmd_open_settings(app),
                    SubDialogAction::Cancel | SubDialogAction::SameAsCurrent => {
                        app.close_dialog();
                    }
                }
            }
        }

        ActiveDialog::EnableCapture | ActiveDialog::DisableCapture => {
            let enable = app.active_dialog == ActiveDialog::EnableCapture;
            let kind = if enable {
                crate::jobs::Kind::EnableCapture
            } else {
                crate::jobs::Kind::DisableCapture
            };
            let error = if app.capture_dialog_error.is_empty() {
                None
            } else {
                Some(app.capture_dialog_error.clone())
            };
            let busy = app.busy_with(kind).then_some(kind);
            let action = crate::ui::dialogs::show_capture_dialog(
                ctx,
                placement,
                enable,
                &mut app.capture_dialog_password,
                error.as_deref(),
                busy,
                app.opened_from_settings,
            );
            if let Some(action) = action {
                use crate::ui::dialogs::SubDialogAction;
                match action {
                    SubDialogAction::Submit => start_capture_job(ctx, app, enable),
                    SubDialogAction::Back => cmd_open_settings(app),
                    SubDialogAction::Cancel | SubDialogAction::SameAsCurrent => {
                        app.close_dialog();
                    }
                }
            }
        }

        ActiveDialog::UnsavedChangesConfirm { pending_note_id } => {
            let pending = *pending_note_id;
            if let Some(answer) = crate::ui::dialogs::show_unsaved_changes_dialog(ctx) {
                use crate::ui::dialogs::UnsavedAnswer;
                app.close_dialog();
                match answer {
                    // `DEC-2`: no switch, and the edit is left exactly as it is.
                    UnsavedAnswer::Stay => {}
                    UnsavedAnswer::Save => {
                        // A save that fails — a rename the model refuses, or a
                        // write error — must not be followed by the switch: that
                        // would discard exactly the work the dialog exists to
                        // protect. The editor stays where it is, with the reason
                        // on screen.
                        if apply_and_persist(app) {
                            select_note_now(app, pending);
                        }
                    }
                    UnsavedAnswer::Discard => {
                        // Wipe the buffers rather than letting the next
                        // selection assign over them — they hold this note's
                        // plaintext, title included.
                        app.edit_buffer.zeroize();
                        app.edit_title_buffer.zeroize();
                        app.edit_title_error.clear();
                        app.edit_mode = false;
                        select_note_now(app, pending);
                    }
                }
            }
        }

        ActiveDialog::SaveFailedLockConfirm => {
            if let Some(lock_anyway) = crate::ui::dialogs::show_save_failed_lock_dialog(ctx) {
                app.close_dialog();
                if lock_anyway {
                    // "Anyway" means without the edits: nothing to save when
                    // the lock completes.
                    app.request_lock(false);
                }
            }
        }

        ActiveDialog::Help => {
            let page = app.help_page;
            match crate::ui::info_screen::show_help_page(ctx, placement, page, &mut app.dialog_page)
            {
                Some(crate::ui::info_screen::HelpAction::Close) => app.close_dialog(),
                // Back to Settings, in the same flow: `open_dialog` wipes
                // nothing between two windows of one flow, and Settings is
                // re-entered through the one function that sets it up.
                Some(crate::ui::info_screen::HelpAction::Back) => cmd_open_settings(app),
                // About's Licences button, and Back from the licence pages to
                // About: the same window drawing another page, from its first.
                Some(crate::ui::info_screen::HelpAction::ToLicences) => {
                    app.help_page = crate::app::HelpPage::Licences;
                    app.dialog_page = 0;
                }
                Some(crate::ui::info_screen::HelpAction::ToAbout) => {
                    app.help_page = crate::app::HelpPage::About;
                    app.dialog_page = 0;
                }
                None => {}
            }
        }

        ActiveDialog::NameMigration => {
            let error = app.vault_name_error.clone();
            if let Some(outcome) = crate::ui::dialogs::show_name_migration_dialog(
                ctx,
                &mut app.vault_name_input,
                &error,
            ) {
                if let Ok(name) = outcome {
                    let name = name.trim().to_owned();
                    if name.is_empty() {
                        crate::i18n::t()
                            .name_empty
                            .clone_into(&mut app.vault_name_error);
                    } else if !crate::vault::format::validate_vault_name(&name) {
                        crate::i18n::t()
                            .name_invalid
                            .clone_into(&mut app.vault_name_error);
                    } else {
                        app.vault_name = Some(name.clone());
                        app.vault_name_input.clear();
                        app.vault_name_error.clear();
                        app.close_dialog();
                        if persist_vault(app) {
                            app.set_status(fill(t().status_vault_named, &[("name", &name)]));
                        }
                    }
                } else {
                    // User skipped naming — leave vault_name as None (v1 stays v1 until next save)
                    app.vault_name_input.clear();
                    app.vault_name_error.clear();
                    app.close_dialog();
                }
            }
        }
    }

    report_refusal(ctx, app);
}

/// Puts decision 33's hint in the status bar when a window refused to close or
/// to be left this frame because its job is still running.
pub(crate) fn report_refusal(ctx: &egui::Context, app: &mut crate::app::App) {
    if let Some(kind) = crate::ui::window::take_refusal(ctx) {
        app.set_status(crate::ui::window::wait_hint(kind));
        app.flash_close_hint();
    }
    // D7: the recovery-code screen's `✕`, `← Back` or Escape, before its box
    // is ticked.
    if crate::ui::window::take_held_refusal(ctx) {
        app.refuse_behind_window();
    }
}

// ── Keyboard shortcuts ────────────────────────────────────────────────────────

/// Every shortcut but `Ctrl+L` is blocked behind a window, and says so (I1):
/// the keystroke is taken off the queue and answered with
/// `App::refuse_behind_window`. Escape is not one of them: it is the window's
/// own way out.
fn refuse_blocked_shortcuts(ctx: &egui::Context, app: &mut crate::app::App) {
    let mut blocked = false;
    for (modifiers, key) in BLOCKED_BEHIND_A_WINDOW {
        blocked |= consume_physical(ctx, modifiers, key);
    }
    if blocked {
        app.refuse_behind_window();
    }
}

/// The shortcuts that do nothing while an in-scope window is open but answer
/// with "Close this window first." and the lit `✕` (I1): every binding in
/// [`shortcuts`] but `Ctrl+L`, which always locks, and Escape, which closes the
/// window. `Ctrl+F` is here too; its own arm lives in `note_list`.
/// `every_blocked_shortcut_says_close_the_window_first` presses each one.
const BLOCKED_BEHIND_A_WINDOW: [(egui::Modifiers, egui::Key); 10] = {
    const CTRL: egui::Modifiers = egui::Modifiers::CTRL;
    const CTRL_SHIFT: egui::Modifiers = egui::Modifiers {
        ctrl: true,
        shift: true,
        ..egui::Modifiers::NONE
    };
    [
        (CTRL, egui::Key::N),
        (CTRL, egui::Key::E),
        (CTRL, egui::Key::S),
        (CTRL, egui::Key::D),
        (CTRL, egui::Key::F),
        (CTRL_SHIFT, egui::Key::B),
        (CTRL, egui::Key::I),
        (CTRL_SHIFT, egui::Key::R),
        (CTRL, egui::Key::P),
        (CTRL, egui::Key::Q),
    ]
};

/// Whether `event` is one of the shortcuts below being pressed: the bindings
/// above, `Ctrl+L`, and nothing that types.
///
/// `ui::input_order` asks. What was typed before a shortcut has to be in its
/// field when the shortcut is dispatched, and the dispatcher runs first.
pub(crate) fn is_shortcut(event: &egui::Event) -> bool {
    let egui::Event::Key {
        physical_key: Some(physical),
        modifiers: held,
        pressed: true,
        ..
    } = event
    else {
        return false;
    };
    BLOCKED_BEHIND_A_WINDOW
        .into_iter()
        .chain([(egui::Modifiers::CTRL, egui::Key::L)])
        .any(|(modifiers, key)| *physical == key && held.matches_logically(modifiers))
}

/// Every shortcut `handle_shortcuts` dispatches, as `(keys, description)`.
///
/// The Info screen renders this list rather than keeping its own copy, so the
/// help cannot drift away from the dispatcher underneath it. Each entry below
/// has exactly one `consume_physical` arm in `handle_shortcuts` (Ctrl+F lives in
/// `note_list::handle_search_toggle`, and Escape is handled per dialog).
///
/// There is no Ctrl+B: per-note backup is gone, and the one backup binding left
/// is Ctrl+Shift+B, which copies the whole encrypted vault file to a location
/// the user picks. Restore is Ctrl+Shift+R for the same reason the two backup
/// bindings differ by Shift: both replace the whole vault, and neither should
/// sit one unshifted keystroke away.
///
/// Every binding here is dispatched on the **physical** key position — see
/// [`consume_physical`] — so the "any keyboard layout" line the help screen
/// prints under this table is true rather than aspirational.
/// The date and time format of a backup file's date: ISO order, which reads
/// the same in every language the interface has.
const UTC_STAMP_FORMAT: &str = "%Y-%m-%d %H:%M UTC";

/// Every keyboard shortcut and what it does, in the language in use. The keys
/// are key names and are not translated.
pub fn shortcuts() -> [(&'static str, &'static str); 12] {
    let c = t();
    [
        ("Ctrl+N", c.shortcut_new_note),
        ("Ctrl+E", c.shortcut_edit_note),
        ("Ctrl+S", c.shortcut_save_note),
        ("Ctrl+D", c.shortcut_delete_note),
        ("Ctrl+F", c.shortcut_search),
        ("Ctrl+Shift+B", c.shortcut_backup),
        ("Ctrl+I", c.shortcut_import),
        ("Ctrl+Shift+R", c.shortcut_restore),
        ("Ctrl+P", c.shortcut_settings),
        ("Ctrl+L", c.shortcut_lock),
        ("Ctrl+Q", c.shortcut_quit),
        ("Escape", c.shortcut_escape),
    ]
}

/// Consumes a shortcut matched on the **physical** key position.
///
/// BUG FIX: this used egui's own `InputState::consume_key`, whose parameter is
/// literally named `logical_key` — it matches `Event::Key::key`, which
/// egui-winit fills from winit's *logical* key, i.e. the character the active
/// keyboard layout produces. On any non-Latin layout (Cyrillic, Greek, and the
/// like) Ctrl+N arrives as Ctrl+Т and every binding in [`shortcuts`] silently
/// stopped working — while the help screen went on telling the user they follow
/// physical key positions. Matching `physical_key` instead makes that claim
/// true: winit derives it from the scancode, so it is the position on the
/// board, whatever the layout maps it to.
///
/// Consumption is preserved exactly as `count_and_consume_key` does it — the
/// matched event is retained out of the queue — so a shortcut cannot also reach
/// a focused widget. Modifier matching is `matches_logically`, the same
/// comparison egui uses, which ignores *extra* Shift and Alt; that is why a
/// `Ctrl+Shift+…` binding must be tested before a plain `Ctrl+…` one on the
/// same key.
///
/// An event with no `physical_key` (a synthetic event, or a platform that does
/// not report a scancode) matches nothing here. That is deliberate: falling back
/// to the logical key would quietly restore the layout dependence this exists to
/// remove.
///
/// # The limit that used to be here, and how the upgrade removed it
///
/// Matching the physical key has always made a shortcut independent of *where*
/// a layout puts a character — Dvorak, AZERTY, QWERTZ. Until eframe 0.36 it did
/// **not** make it work on a layout whose letters egui cannot name, and the
/// reason was upstream rather than here. `egui-winit` 0.27 built the event like
/// this:
///
/// ```ignore
/// let logical_key = key_from_winit_key(logical_key);   // Key::from_name(..)
/// if let Some(logical_key) = logical_key {
///     ...
///     self.egui_input.events.push(egui::Event::Key { key: logical_key, physical_key, .. });
/// }
/// ```
///
/// There was no `else`. `Key::from_name` maps `"a"`/`"A"` and the rest of ASCII
/// and nothing else, so on a Cyrillic, Ukrainian or Greek layout the letter keys
/// produced `None` and **no `Event::Key` was pushed at all** — the physical key
/// rode on an event that was never created. Nothing downstream of that, in this
/// function or anywhere else in the process, could match what was not delivered.
///
/// `egui-winit 0.36` resolves the key the other way round
/// (`vendor/egui-winit-0.36.2/src/lib.rs`, `on_keyboard_input`):
///
/// ```ignore
/// // "Logical OR physical key" is a fallback mechanism for keyboard layouts
/// // without Latin characters …
/// if let Some(active_key) = logical_key.or(physical_key) {
///     ...
///     self.egui_input.events.push(egui::Event::Key { key: active_key, physical_key, .. });
/// }
/// ```
///
/// A layout egui cannot name now falls back to the scancode, so the event is
/// delivered, it carries `physical_key`, and every binding in [`shortcuts`]
/// fires on a Ukrainian or Greek layout exactly as it does on US QWERTY. **This
/// function did not have to change for that**: it already read the field that
/// was always correct and was simply never delivered. What changed is that
/// [`crate::ui::info_screen`]'s footnote may say "any keyboard layout" again,
/// and it does.
///
/// One consequence worth knowing, because it makes a sibling look dead. The
/// same `logical_key.or(physical_key)` now feeds egui-winit's own clipboard
/// detection, which `return`s before pushing a key event — so a Ctrl+C is
/// turned into `Event::Copy` on *every* layout now, not only a Latin one, and
/// `note_editor::handle_clipboard_shortcuts` no longer sees a physical key event
/// to match. That path stays: it is the fallback if egui-winit ever stops doing
/// this, its tests drive it with synthetic events, and either way the copy lands
/// on the same `OutputCommand::CopyText` channel `App::ui` watches.
///
/// `pub(crate)` because two other modules dispatch on a key position for the
/// same reason: `note_list`'s search toggle, and `note_editor`'s Ctrl+C / Ctrl+V
/// (egui-winit only synthesises `Event::Copy` and `Event::Paste` when the
/// *logical* key is C or V, so on a Cyrillic layout the editor never saw
/// either). One matcher, so there is one definition of what "the C key" means.
pub(crate) fn consume_physical(
    ctx: &egui::Context,
    modifiers: egui::Modifiers,
    key: egui::Key,
) -> bool {
    ctx.input_mut(|i| {
        let mut hit = false;
        i.events.retain(|event| {
            let is_match = matches!(
                event,
                egui::Event::Key {
                    physical_key: Some(physical),
                    modifiers: ev_mods,
                    pressed: true,
                    ..
                } if *physical == key && ev_mods.matches_logically(modifiers)
            );
            hit |= is_match;
            !is_match
        });
        hit
    })
}

fn handle_shortcuts(ctx: &egui::Context, app: &mut crate::app::App) {
    // Decision 31: with an in-scope window open every shortcut stays disabled
    // except Ctrl+L, which always locks — closing the window with the rest of
    // the session (`App::lock` wipes everything it holds).
    if app.window_open() {
        if consume_physical(ctx, egui::Modifiers::CTRL, egui::Key::L) {
            cmd_lock_with_save(app);
        }
        refuse_blocked_shortcuts(ctx, app);
        return;
    }
    // Every other shortcut acts only when no dialog is open. Ctrl+L is the
    // exception here too (`BUG-12`): behind a small confirmation — New note,
    // Delete, Unsaved Changes, Save Failed, Send Note, Name your vault, Incoming
    // Secure Note, which shows decrypted text — it did nothing, although §12 and
    // §16 promise it locks from anywhere in the main window, immediately.
    if app.active_dialog != ActiveDialog::None {
        if consume_physical(ctx, egui::Modifiers::CTRL, egui::Key::L) {
            cmd_lock_with_save(app);
        }
        return;
    }

    let ctrl = egui::Modifiers::CTRL;
    let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;

    // The Ctrl+Shift bindings come first: `matches_logically` ignores an extra
    // Shift, so a plain-Ctrl check on the same key would swallow them.
    if consume_physical(ctx, ctrl_shift, egui::Key::B) {
        cmd_backup(app);
    }
    if consume_physical(ctx, ctrl_shift, egui::Key::R) {
        cmd_restore(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::N) {
        cmd_new_note(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::E) && app.selected_note_id.is_some() && !app.edit_mode
    {
        cmd_edit(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::S) && app.edit_mode {
        cmd_save(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::D) && app.selected_note_id.is_some() && !app.edit_mode
    {
        cmd_delete_prompt(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::I) {
        cmd_import(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::P) && app.vault.is_some() {
        cmd_open_settings(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::L) {
        cmd_lock_with_save(app);
    }
    if consume_physical(ctx, ctrl, egui::Key::Q) {
        cmd_quit(ctx, app);
    }
}

/// How long the question about unsaved edits can be answered, once it is on the
/// screen.
const QUIT_CONFIRM_WINDOW: std::time::Duration = std::time::Duration::from_secs(5);

/// How long nobody may have pressed anything before a press is the answer
/// (`BUG-55`).
///
/// Windows takes two clicks within half a second for a double click, and a key held
/// down that long goes on pressing itself. Both times can be set to about twice that.
const QUIT_QUESTION_READ: std::time::Duration = std::time::Duration::from_secs(1);

/// How long an operation on the vault may keep a window open that somebody wants to
/// close, with edits waiting to be saved after it (`BUG-61`). Every one of them ends
/// in seconds. One that has not by now hangs, in a TPM driver or in a folder on a
/// network that is gone, and the edits cannot be saved while it does.
const OPERATION_HANGS: std::time::Duration = std::time::Duration::from_secs(30);

/// The question a first `✕` or Ctrl+Q asks over unsaved edits ([`may_quit_now`]),
/// or a first `✕` over an operation on the vault ([`may_leave_the_operation`]).
pub(crate) struct QuitQuestion {
    /// The frame that draws it, by [`egui::Context::cumulative_frame_nr`].
    asked_in: u64,
    /// Since when it is on the screen. `None` until the frame after that one: a
    /// minimised window draws none, and a frame can take long.
    shown: Option<std::time::Instant>,
    /// Whether the keys that asked it have been held down ever since.
    held: bool,
}

impl QuitQuestion {
    /// Asked in the frame that is being worked out.
    fn asked_now(ctx: &egui::Context) -> Self {
        // The frame after the one that draws it starts the clock.
        ctx.request_repaint();
        Self {
            asked_in: ctx.cumulative_frame_nr(),
            shown: None,
            held: the_keys_are_down(ctx),
        }
    }

    /// How long it could be read by now, or `None` when a press cannot be the answer
    /// to it: it has not been up for [`QUIT_QUESTION_READ`], or the keys that asked it
    /// are still down (`BUG-55`).
    fn read_for(&self) -> Option<std::time::Duration> {
        let read = self.shown?.elapsed();
        (!self.held && read >= QUIT_QUESTION_READ).then_some(read)
    }
}

/// The one decision behind both ways out of this window, and the only place
/// the two-press rule is written down.
///
/// Returns `true` when the window may go now: either there is nothing to lose,
/// or this press answers the question the first one asked. Returns `false` having
/// asked it, in the status bar.
///
/// Both callers share the question, so the two routes are one confirmation rather
/// than two that happen to look alike: a `✕` after a Ctrl+Q, or the reverse, is the
/// second press.
///
/// **A press answers only what could be read** (`BUG-55`). Any second one within five
/// seconds used to do. Ctrl+Q held down for half a second, a double click on `✕`, a
/// second click while the first frame was still being drawn, and `Close window` twice
/// on the taskbar button of a minimised window all threw the edits away, and nobody
/// had seen the question. Now it has to have been on the screen for a second
/// ([`QUIT_QUESTION_READ`]) since the last press, and the keys that asked it have to
/// have been let go. A press before that asks again.
///
/// **And only while it is there** (`BUG-60`). Ctrl+S is what the question names first,
/// and a save can fail: the status bar then says why, in the question's place. The
/// next Ctrl+Q still counted as the answer to a question that was gone, and the edits
/// that had just failed to be saved went with the window.
///
/// The answer holds from then on ([`crate::app::App::quit_confirmed`]): a
/// Ctrl+Q that may go comes back here a frame later, as the close it asked for.
fn may_quit_now(ctx: &egui::Context, app: &mut crate::app::App) -> bool {
    if app.quit_confirmed || !app.has_unsaved_changes() {
        return true;
    }

    let answered = the_status_bar_asks(app)
        && app
            .quit_question
            .as_ref()
            .and_then(QuitQuestion::read_for)
            .is_some_and(|read| read < QUIT_CONFIRM_WINDOW);
    if answered {
        app.quit_question = None;
        app.quit_confirmed = true;
        return true;
    }

    app.quit_question = Some(QuitQuestion::asked_now(ctx));
    app.set_status_for(t().status_unsaved_quit, crate::app::SECURITY_NOTICE_SECS);
    false
}

/// Whether the status bar shows the question about unsaved edits.
fn the_status_bar_asks(app: &crate::app::App) -> bool {
    app.status_message == t().status_unsaved_quit
}

/// Whether the window may go while an operation on the vault is still running.
///
/// `BUG-61`. The `✕` ended the program in the middle of it, so a backup somebody had
/// just made, or a new master password, was not there, and nothing had said so. Now it
/// does what every lock does with an operation out: the vault leaves the screen
/// ([`crate::app::App::request_lock`]), and the window closes when the operation has
/// ended — or stays, in front, with what went wrong
/// ([`crate::app::App::close_when_locked`]).
///
/// That screen says what the window waits for, and has a [Quit]. So a press after it
/// could be read, by the rule of [`may_quit_now`], is the answer: the window goes at
/// once. Unless edits would go with it: the lock saves them after the operation, and
/// nothing on that screen says that they are at stake. Those it leaves behind only
/// once the operation cannot be expected to end ([`OPERATION_HANGS`]).
fn may_leave_the_operation(ctx: &egui::Context, app: &mut crate::app::App) -> bool {
    let long_enough = if app.lock_saves_edits && app.has_unsaved_changes() {
        OPERATION_HANGS
    } else {
        QUIT_QUESTION_READ
    };
    let read = app.quit_question.as_ref().and_then(QuitQuestion::read_for);
    if read.is_some_and(|read| read >= long_enough) {
        app.quit_question = None;
        app.quit_confirmed = true;
        return true;
    }
    app.close_when_locked = true;
    app.quit_question = Some(QuitQuestion::asked_now(ctx));
    false
}

/// Whether the keys that ask to leave, Ctrl+Q or Alt+F4, are down. Windows presses
/// them again for as long as they are held, and a user can slow that down to once in
/// two seconds.
///
/// Of Alt+F4 egui hears only that F4 was let go. Windows makes a close of the press.
fn the_keys_are_down(ctx: &egui::Context) -> bool {
    use egui::Key;

    ctx.input(|i| {
        let let_go = i.raw.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key { key, physical_key, pressed: false, .. }
                    if matches!(physical_key.unwrap_or(*key), Key::Q | Key::F4)
            )
        });
        (i.modifiers.ctrl || i.modifiers.alt) && !let_go
    })
}

/// Notes when the question about leaving came onto the screen and when the keys that
/// asked it were let go.
///
/// Forgets it once the edits are saved, because later ones are not those it was asked
/// about, once something else stands in its place (`BUG-60`), and in a window
/// minimised since, where nobody can read it any more. Its text goes with it.
fn follow_the_quit_question(ctx: &egui::Context, app: &mut crate::app::App) {
    let Some(mut question) = app.quit_question.take() else {
        return;
    };
    // Over an operation the whole screen is the question.
    let asked = app.screen == crate::app::AppScreen::Locking
        || (app.has_unsaved_changes() && the_status_bar_asks(app));
    if !asked || (question.shown.is_some() && !is_drawn(ctx)) {
        if the_status_bar_asks(app) {
            app.clear_status();
        }
        return;
    }
    question.held &= the_keys_are_down(ctx);
    if question.shown.is_none() {
        if ctx.cumulative_frame_nr() > question.asked_in {
            question.shown = Some(std::time::Instant::now());
        } else if is_drawn(ctx) {
            ctx.request_repaint();
        }
    }
    app.quit_question = Some(question);
}

/// Whether the frame being worked out is drawn. A minimised window runs `App::logic`
/// alone.
fn is_drawn(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().visible()) != Some(false)
}

/// Puts the window where the user sees it: it has something to say to somebody who
/// has just closed it, perhaps from the taskbar.
pub(crate) fn come_to_the_front(ctx: &egui::Context) {
    if !is_drawn(ctx) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
}

/// Quits, but not on top of unsaved edits.
///
/// BUG FIX: Ctrl+Q closed the window immediately, discarding whatever was in
/// the editor. Because notes are only written on an explicit Save, that silently
/// threw away the user's in-progress work with no warning at all. The first
/// Ctrl+Q now says so; a second within the confirmation window quits anyway, so
/// the escape hatch is still one keystroke away.
fn cmd_quit(ctx: &egui::Context, app: &mut crate::app::App) {
    if may_quit_now(ctx, app) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }
}

/// The title-bar `✕`, routed into the confirmation Ctrl+Q already had.
///
/// `R-02`. The window manager's close arrives as a viewport event rather than
/// as a key, so nothing in [`handle_shortcuts`] could ever have seen it: the
/// most ordinary way to close the window was the one way out that asked
/// nothing, while the keyboard route five lines above asked. Pressing `✕` and
/// pressing Ctrl+Q are the same intent, and the project had already decided
/// what that intent costs over unsaved work.
///
/// The decision is [`may_quit_now`]'s, not a second copy of it. The difference
/// is only in the mechanics of refusing: a shortcut refuses by not sending
/// [`egui::ViewportCommand::Close`], while this close is already happening and
/// has to be taken back with [`egui::ViewportCommand::CancelClose`] — eframe
/// ends the process after this frame otherwise.
///
/// **`✕` is not a keyboard shortcut and gets no row in the shortcut table.**
/// That table is dispatched from `shortcuts()` and pinned against
/// ARCHITECTURE.md §12 by `docs::the_architecture_shortcut_table_matches_the_application`;
/// a row for something the dispatcher does not contain would make the pin
/// false. §12 says where the `✕` is guarded instead, in prose.
///
/// Called from `App::logic`, which runs on every screen — including a hidden
/// or minimised window, where no egui pass happens at all. On the lock screen
/// there is no open editor and no failed write, so
/// [`crate::app::App::has_unsaved_changes`] is false and the close goes
/// through untouched.
///
/// `BUG-55`: the question is in the window, so a window that is minimised or behind
/// another one comes to the front with it. And what was typed right before the close is
/// not in the note until a frame has drawn it, so the close waits for the one after.
///
/// `BUG-61`: and it waits for an operation on the open vault that is still running
/// ([`may_leave_the_operation`]). One started on the lock screen — an unlock, a new
/// vault, a restore — it does not wait for: what that has not finished by then can be
/// asked for again, and the file it writes is there whole or not at all.
pub(crate) fn handle_close_requested(ctx: &egui::Context, app: &mut crate::app::App) {
    use crate::app::AppScreen;

    follow_the_quit_question(ctx, app);
    if !ctx.input(|i| i.viewport().close_requested()) {
        return;
    }
    if app.screen == AppScreen::Locking {
        if !may_leave_the_operation(ctx, app) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        return;
    }
    let wait = app.edit_mode && app.waiting_input.has_typing() && !app.has_unsaved_changes();
    if !wait && may_quit_now(ctx, app) {
        if app.screen == AppScreen::Main && app.pending.is_some() {
            // Edits there may be are the ones just given up.
            app.request_lock(false);
            if !may_leave_the_operation(ctx, app) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        return;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    if wait {
        if !is_drawn(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    } else {
        come_to_the_front(ctx);
    }
}

// ── Misc helpers ──────────────────────────────────────────────────────────────

fn selected_title(app: &crate::app::App) -> Option<String> {
    app.selected_note().map(|n| n.title.clone())
}

/// A version-4 UUID for a new note, from the one fallible randomness source
/// (`M-18`): an entropy failure is an error the caller shows, not a panic.
fn new_uuid() -> Result<[u8; 16], String> {
    let mut bytes = [0u8; 16];
    crate::crypto::random::fill_random(&mut bytes)?;
    // Set version (4) and variant bits
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    Ok(bytes)
}

// ── Restore flow (shared with the lock screen) ────────────────────────────────

/// Renders the three dialogs of the restore flow: backup password, the new
/// device password, and the offer to destroy the safety copy the restore wrote.
///
/// Lives here rather than inline in `render_dialogs` because the lock screen
/// offers [Restore from Backup] before any vault has been unlocked (B10/F13)
/// and drives exactly the same two steps.
#[allow(clippy::too_many_lines)]
pub(crate) fn render_restore_dialogs(ctx: &egui::Context, app: &mut crate::app::App) {
    // In the note area over the main window; the same size, centred, over the
    // lock screen (decision 2).
    let placement = crate::ui::window::Placement::for_screen(app.screen);
    match &app.active_dialog {
        ActiveDialog::RestorePassword => {
            let vault_name = app.restore_vault_name.clone();
            let file_date = app.restore_file_date.clone();
            let error = app.restore_password_error.clone();

            // The delay remaining on *this backup's* counter (None = none
            // outstanding). Not the lock screen's: a wrong backup password is a
            // guess at the vault inside the backup, which is very often not the
            // vault this machine holds — and charging one to the other is what
            // made a single wrong password here cost eight hours.
            let delay_remaining = restore_delay_remaining(app);
            if delay_remaining.is_some_and(|s| s > 0) {
                request_countdown_frame(ctx, app.restore_delay_until);
            }

            let busy = app
                .busy_with(crate::jobs::Kind::OpenBackup)
                .then_some(crate::jobs::Kind::OpenBackup);
            let needs_code = app.restore_needs_recovery_code;
            let view = crate::ui::dialogs::RestorePasswordView {
                vault_name: &vault_name,
                file_date: &file_date,
                needs_recovery_code: needs_code,
                error: &error,
                delay_remaining,
                failed_attempts: app.restore_failed_attempts,
                busy,
                from_settings: app.opened_from_settings,
                placement,
            };
            if let Some(outcome) = crate::ui::dialogs::show_restore_password_dialog(
                ctx,
                &view,
                &mut app.restore_password_buf,
                &mut app.restore_recovery_code_buf,
            ) {
                use zeroize::Zeroize;
                // Copied out before the `if let` consumes `outcome`, so the
                // abandon branch can say *which* way out was taken without
                // unwrapping a value it already knows the shape of.
                let abandoned = outcome.as_ref().err().copied();
                if let Ok((password, typed_code)) = outcome {
                    // SECURITY: wiped on every exit path, the delay-active
                    // early exit included. On the path that starts a job it is
                    // moved into the job, which wipes it on the worker.
                    let password = zeroize::Zeroizing::new(password);
                    let mut typed_code = zeroize::Zeroizing::new(typed_code);
                    let delay_active = delay_remaining.is_some_and(|s| s > 0);

                    // An empty password is not a guess at the backup: it costs
                    // no attempt and no derivation, and says what is missing
                    // (pre-release prompt 1, 1.2). It used to be charged,
                    // derived and answered as a wrong password after the delay.
                    if password.is_empty() {
                        typed_code.zeroize();
                        crate::i18n::t()
                            .restore_empty_password
                            .clone_into(&mut app.restore_password_error);
                        return;
                    }

                    // SECURITY — the code is parsed HERE, before the attempt is
                    // charged and before any job is spawned.
                    //
                    // A mistyped code is a typing mistake, not a guess at the
                    // vault, so it must cost nothing: no derivation, no charge
                    // against the throttle, and a message that says only what is
                    // wrong with the characters. `RecoveryCode::parse` decides
                    // that from the typed text alone — the check character is
                    // what catches it — and because a `RecoveryCode` is the only
                    // thing the decoder will accept, a code that fails here
                    // cannot reach a derivation by any route.
                    let parsed_code = if needs_code {
                        match crate::crypto::recovery_code::RecoveryCode::parse(&typed_code) {
                            Ok(code) => Some(code),
                            Err(e) => {
                                typed_code.zeroize();
                                app.restore_password_error = core_message(&e.message());
                                return;
                            }
                        }
                    } else {
                        None
                    };
                    typed_code.zeroize();

                    if !delay_active && app.pending.is_none() {
                        // SECURITY: charge the attempt BEFORE the derivation,
                        // as the lock screen does and for the same reason —
                        // killing the process mid-Argon2id must not be a way to
                        // take a free guess. `finish_open_backup` gives it back
                        // for every failure that turns out not to be a guess,
                        // on the UI thread, where it cannot race this.
                        charge_failed_restore(app);
                        app.restore_password_error.clear();
                        app.lock_error.clear();
                        app.pending = Some(crate::jobs::spawn(
                            ctx,
                            crate::jobs::Job::OpenBackup {
                                password,
                                recovery_code: parsed_code,
                                backup_bytes: app.restore_bytes.clone(),
                            },
                            None,
                        ));
                    }
                } else if let Some(leave) = abandoned {
                    // Cancelling refunds nothing: the delay follows the backup,
                    // not the dialog. Both ways out run `App::clean_up_window`, which zeroizes the
                    // password and the recovery code — half of what opens a
                    // backup — and drops the file's bytes.
                    leave_flow(app, leave);
                }
            }
        }

        ActiveDialog::RestoreNewPassword => {
            let vault_name = app.restore_vault_name.clone();

            let busy = app
                .busy_with(crate::jobs::Kind::RestoreVault)
                .then_some(crate::jobs::Kind::RestoreVault);
            if let Some(outcome) = crate::ui::dialogs::show_restore_new_password_dialog(
                ctx,
                placement,
                &vault_name,
                &mut app.restore_new_pw_buf,
                &mut app.restore_new_pw_confirm,
                &mut app.restore_new_pw_error,
                &mut app.restore_new_pw_confirmed,
                busy,
                app.opened_from_settings,
            ) {
                // See the dialog before this one.
                let abandoned = outcome.as_ref().err().copied();
                if let Ok((new_pw, confirm_pw)) = outcome {
                    // SECURITY: both buffers are new master passwords; wipe them
                    // on every exit path, not only the two that did it by hand.
                    let new_pw = zeroize::Zeroizing::new(new_pw);
                    let confirm_pw = zeroize::Zeroizing::new(confirm_pw);
                    if app.pending.is_some() {
                        // A job is already out; the dialog is disabled and this
                        // cannot normally be reached.
                    } else if new_pw.is_empty() {
                        app.restore_new_pw_error = t().common_password_empty.to_string();
                    } else if new_pw != confirm_pw {
                        app.restore_new_pw_error = t().common_passwords_mismatch.to_string();
                    } else if let Some(err) = crate::ui::dialogs::validate_password(&new_pw) {
                        app.restore_new_pw_error = err;
                    } else if let Some(payload) = app.restore_payload.take() {
                        let vault_name_owned: Option<String> = if app.restore_vault_name.is_empty()
                            || app.restore_vault_name == t().common_unknown
                        {
                            None
                        } else {
                            Some(app.restore_vault_name.clone())
                        };

                        // Release the file lock before the job runs: the atomic
                        // rename inside it needs no open handle without
                        // FILE_SHARE_DELETE on the destination.
                        //
                        // The vault file is **unlocked for the whole job**: one
                        // Argon2id derivation under the new device password, the
                        // safety copy of whatever is being replaced, and the
                        // write — so roughly a second, against the milliseconds
                        // a rename took. See `apply_password_change` for why a
                        // window of that size is acceptable for a handle that
                        // was never a security boundary. Re-acquired on the
                        // error path in `finish_restore_vault`; a successful
                        // restore ends on the lock screen, where the handle is
                        // `None` by design until `post_real_unlock`.
                        let _ = app.take_vault_file_lock();

                        app.restore_new_pw_error.clear();
                        app.pending = Some(crate::jobs::spawn(
                            ctx,
                            crate::jobs::Job::RestoreVault {
                                payload: Box::new(payload),
                                vault_uuid: app.restore_backup_uuid,
                                vault_name: vault_name_owned,
                                new_password: new_pw,
                            },
                            None,
                        ));
                    }
                } else if let Some(leave) = abandoned {
                    // Cancel — `App::clean_up_window` zeroizes the decrypted
                    // payload and both new-password buffers.
                    leave_flow(app, leave);
                }
            }
        }

        ActiveDialog::RestoreSafetyCopy => {
            // Nothing to offer without a path — treat it as already answered
            // rather than leaving a modal with no subject on screen.
            let Some(path) = app.restore_safety_path.clone() else {
                app.close_dialog();
                return;
            };
            if let Some(action) = crate::ui::dialogs::show_restore_safety_copy_dialog(
                ctx,
                placement,
                &path.to_string_lossy(),
            ) {
                use crate::ui::dialogs::SafetyCopyAction;
                if action == SafetyCopyAction::CopiedPath {
                    // On egui's copy channel already, which arms the clipboard
                    // auto-clear; the window stays.
                    set_restore_outcome(app, t().status_safety_path_copied);
                    return;
                }
                if action == SafetyCopyAction::SecureDelete {
                    // The file is left exactly where it was on failure:
                    // `secure_delete` reports the first step that failed, and
                    // the user needs the reason to know whether to retry or
                    // remove it by hand.
                    let outcome = match crate::security::wipe::secure_delete(&path) {
                        Ok(()) => t().status_safety_deleted.to_owned(),
                        Err(e) => fill(
                            t().status_safety_not_deleted,
                            &[("error", &core_message(&e))],
                        ),
                    };
                    set_restore_outcome(app, &outcome);
                }
                app.close_dialog();
            }
        }

        _ => {}
    }
}

/// Reports the outcome of the safety-copy step.
///
/// Through the status bar *and* the lock screen's message line, because the
/// restore that opened this dialog has already locked the vault: the status bar
/// belongs to the main window and is not on screen, and the lock screen's line
/// is the one place the user is actually looking. It already carries "Vault
/// restored. Enter your new password."; this appends to it rather than replacing
/// it, so the instruction that matters most does not disappear behind a note
/// about a backup file.
fn set_restore_outcome(app: &mut crate::app::App, message: &str) {
    app.set_status_for(message.to_owned(), crate::app::SECURITY_NOTICE_SECS);
    if app.lock_error.is_empty() {
        message.clone_into(&mut app.lock_error);
    } else {
        app.lock_error = fill(
            t().two_sentences,
            &[("first", &app.lock_error), ("second", &message)],
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Strips the `mod tests` tail and every whole-line comment from a source
    /// file, leaving the production code a scanner should look at.
    ///
    /// Comments are prose *about* the wording — several of them quote the exact
    /// message they explain — and a scanner that could not tell the two apart
    /// would force the explanations out of the code, which is the opposite of
    /// what this repository wants.
    ///
    /// Everything in `source` before the first `#[cfg(test)]` at column 0.
    ///
    /// Built from `str::lines()` rather than by splitting on a literal containing
    /// `\n`, and that is not a style choice. `.gitattributes` exempts only
    /// `vendor/**` from end-of-line translation, so Git checks this file out with
    /// CRLF on Windows and `include_str!` hands a Windows build a string whose line
    /// endings are `\r\n`. A needle written with `\n` never matches there, the
    /// scanner silently falls back to searching the *whole* file, and it finds its
    /// own needles in its own test module. That is exactly what happened: these
    /// scanners passed on Linux and failed on Windows CI.
    ///
    /// `str::lines()` splits on both endings and strips the `\r`, and the panic
    /// below makes the fallback impossible — a scanner that cannot find the
    /// boundary must fail loudly rather than quietly scan everything.
    fn production_half(source: &str) -> String {
        let mut code: Vec<&str> = Vec::new();
        let mut found_boundary = false;
        for line in source.lines() {
            if line == "#[cfg(test)]" {
                found_boundary = true;
                break;
            }
            code.push(line);
        }
        assert!(
            found_boundary,
            "no `#[cfg(test)]` at column 0: this scanner would have searched its own tests"
        );
        code.into_iter()
            .filter(|line| {
                let t = line.trim_start();
                !(t.starts_with("//") || t.starts_with("/*") || t.starts_with('*'))
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The scanners above must see the same thing on every platform.
    ///
    /// Windows CI checks `src/` out with CRLF, and the first version of
    /// `production_half` split on a literal containing `\n`. It matched nothing
    /// there, returned the whole file including the test module, and the two
    /// scanners promptly found the needles they themselves declare. Both tests
    /// passed here and failed on Windows.
    #[test]
    fn the_source_scanners_do_not_depend_on_line_endings() {
        let source = include_str!("main_window.rs");
        // Normalise first: on a Windows checkout this file already *is* CRLF,
        // and a naive replace would produce `\r\r\n` and prove nothing.
        let lf = source.replace("\r\n", "\n");
        let crlf = lf.replace('\n', "\r\n");
        assert_ne!(lf, crlf, "the fixture must actually differ");
        assert_eq!(
            production_half(&lf),
            production_half(&crlf),
            "the production half must not depend on how the file was checked out"
        );
        // …and it really is a strict prefix of the file, not the whole of it.
        assert!(production_half(&lf).len() < lf.len());
        assert!(!production_half(&lf).contains("fn the_source_scanners_do_not"));
    }

    /// A failed password change says the fields were emptied, whatever failed.
    ///
    /// `apply_password_change` wipes all three fields — current, new and
    /// confirm — the moment it spawns the job, so every failure reported
    /// afterwards lands on an empty dialog. Without the notice the user reads
    /// "Wrong current password." over three blank boxes and concludes the
    /// dialog ate their input; a dialog that seems to eat input is one people
    /// stop giving long passwords to.
    ///
    /// Asserted for **every** category, not just the retypeable one: a
    /// hardware failure or a damaged vault empties the fields exactly the same
    /// way, and saying nothing there would be the same bug in a rarer case.
    /// The invariant under test is "the fields are empty **and** the message
    /// says so", so both halves are checked together — a message that claims a
    /// clearing that did not happen is no better.
    #[test]
    fn every_failed_password_change_says_the_fields_were_cleared() {
        use crate::vault::error::{HardwareFailure, UnlockFailure};

        for failure in [
            UnlockFailure::Auth,
            UnlockFailure::Hardware(HardwareFailure::KeyNotFound),
            UnlockFailure::Hardware(HardwareFailure::NotThisMachine("0x80090016".into())),
            UnlockFailure::Hardware(HardwareFailure::Unavailable("0x80090030".into())),
            UnlockFailure::Legacy,
            UnlockFailure::Malformed,
            UnlockFailure::Internal("disk on fire".into()),
        ] {
            let ctx = crate::app::test_context();
            let mut app = crate::app::App::with_context(&ctx, None);
            // The state the dialog is actually in when a job comes back: the
            // buffers were wiped at spawn time.
            app.clear_change_password_fields();

            finish_change_password(&mut app, Err(failure));

            let shown = app
                .change_pwd_error
                .as_deref()
                .expect("a failed change must report something");
            assert!(
                shown.ends_with(crate::i18n::t().cleared_on_failure),
                "a failed change does not say the fields were cleared: {shown:?}"
            );
            // …and it is still a message about what went wrong, not only the
            // housekeeping sentence.
            assert!(
                shown.len() > crate::i18n::t().cleared_on_failure.len(),
                "the failure lost its own wording: {shown:?}"
            );
            assert!(
                app.change_pwd_current.is_empty()
                    && app.change_pwd_new.is_empty()
                    && app.change_pwd_confirm.is_empty(),
                "the message claims a clearing that did not happen"
            );
            assert_eq!(app.active_dialog, ActiveDialog::ChangePassword);
        }
    }

    /// The checks that run *before* the job do not claim a clearing.
    ///
    /// `apply_password_change` rejects a mismatch, a weak new password and an
    /// unchanged password without spending a derivation — and therefore without
    /// wiping anything. Telling that user their fields were cleared, while the
    /// text they typed is still on screen in front of them, would be a plain
    /// lie and would teach them to disbelieve the notice when it is true.
    #[test]
    fn the_pre_flight_rejections_do_not_claim_a_clearing() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);

        // Mismatch, weak, and unchanged: the three that return before spawning.
        for (current, new, confirm) in [
            ("Correct-Horse-9", "Correct-Horse-8", "Correct-Horse-7"),
            ("Correct-Horse-9", "short", "short"),
            ("Correct-Horse-9", "Correct-Horse-9", "Correct-Horse-9"),
        ] {
            app.change_pwd_current = current.to_owned();
            app.change_pwd_new = new.to_owned();
            app.change_pwd_confirm = confirm.to_owned();

            let err = apply_password_change(&ctx, &mut app)
                .expect_err("this input must be rejected before the job starts");
            assert!(
                !err.contains("were cleared"),
                "a pre-flight rejection claims a clearing that did not happen: {err:?}"
            );
            // The typed text really is still there.
            assert_eq!(app.change_pwd_new, new);
            assert!(app.pending.is_none(), "no job should have been spawned");
        }
    }

    // ── The window's ✕, and how long a failed save is shown ─────────────────

    /// One frame carrying the close the window manager sends when `✕` is
    /// clicked, and the viewport commands that frame sent back.
    ///
    /// This is the real event — `ViewportEvent::Close` on the root viewport, as
    /// `egui-winit` delivers it — read through the real
    /// [`handle_close_requested`], which is what `App::logic` calls. `logic`
    /// itself takes an `eframe::Frame`, which cannot be constructed outside
    /// eframe; this is the part a test can drive.
    fn close_requested_frame(
        ctx: &egui::Context,
        app: &mut crate::app::App,
    ) -> Vec<egui::ViewportCommand> {
        let viewport = egui::ViewportInfo {
            events: vec![egui::ViewportEvent::Close],
            ..Default::default()
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(599.0, 414.0),
            )),
            viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
            ..Default::default()
        };
        let output = crate::app::settled(ctx.run_ui(input, |ui| {
            handle_close_requested(ui.ctx(), app);
        }));
        output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map(|v| v.commands.clone())
            .unwrap_or_default()
    }

    /// A note open in the editor with an edit that has not been saved.
    fn app_with_an_unsaved_edit(ctx: &egui::Context) -> crate::app::App {
        let mut app = crate::app::App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([1u8; 16], "Note", "saved content", 0)
            .unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.vault_uuid = Some([7u8; 16]);
        app.screen = crate::app::AppScreen::Main;
        cmd_edit(&mut app);
        app.edit_buffer.push_str(" and more");
        assert!(app.has_unsaved_changes());
        app
    }

    /// `R-02` — the title-bar `✕` asks the same question Ctrl+Q asks.
    ///
    /// The close button was the one way out of this window that asked nothing:
    /// it arrives as a viewport event rather than as a key, so
    /// [`handle_shortcuts`] never saw it, and the most ordinary way to close an
    /// application discarded whatever was in the editor. Ctrl+Q had already
    /// been decided — two presses within five seconds — and this is that same
    /// decision, reached through the same function.
    ///
    /// A close already under way cannot be declined by staying quiet, so the
    /// refusal is an explicit `CancelClose`: without it eframe ends the process
    /// at the end of this frame.
    #[test]
    fn a_close_request_with_unsaved_edits_routes_into_the_confirmation() {
        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);

        let commands = close_requested_frame(&ctx, &mut app);
        assert!(
            commands.contains(&egui::ViewportCommand::CancelClose),
            "R-02: the ✕ closed the window over unsaved edits: {commands:?}"
        );
        assert!(
            app.status_message.contains("Unsaved changes"),
            "{}",
            app.status_message
        );
        assert!(
            (app.status_message_secs - crate::app::SECURITY_NOTICE_SECS).abs() < f32::EPSILON,
            "the confirmation must be readable for as long as Ctrl+Q's: {}",
            app.status_message_secs
        );
        assert!(app.quit_question.is_some(), "the question was not kept");
        // Nothing was torn down: the edit is still there to be saved.
        assert!(app.edit_mode);
        assert_eq!(app.edit_buffer, "saved content and more");

        // The second press — through either route, because both answer the one
        // question — goes through.
        the_question_stands_for(&ctx, &mut app, 2.0);
        let commands = close_requested_frame(&ctx, &mut app);
        assert!(
            !commands.contains(&egui::ViewportCommand::CancelClose),
            "the second ✕ inside the window was refused as well: {commands:?}"
        );
        assert!(app.quit_question.is_none(), "the question must be spent");
    }

    /// Draws a frame, as egui asks for once the question is drawn, and lets `secs`
    /// seconds pass in which nobody presses anything.
    fn the_question_stands_for(ctx: &egui::Context, app: &mut crate::app::App, secs: f32) {
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            handle_close_requested(ui.ctx(), app);
        }));
        let question = app.quit_question.as_mut().expect("nothing was asked");
        let shown = question
            .shown
            .as_mut()
            .expect("the question is not on the screen");
        *shown = shown
            .checked_sub(std::time::Duration::from_secs_f32(secs))
            .expect("this machine has been up for longer than that");
    }

    /// `BUG-38` — two presses of Ctrl+Q close the window over unsaved edits.
    ///
    /// The second press only asks for the close; what decides it is the frame
    /// after, where that request reaches the `✕` guard. The guard found the
    /// arming spent, took the request for a first press and cancelled it, so the
    /// window stayed however often Ctrl+Q was pressed. The two halves were each
    /// tested, and never one after the other.
    #[test]
    fn a_second_ctrl_q_closes_the_window_over_unsaved_edits() {
        fn ctrl_q_frame(
            ctx: &egui::Context,
            app: &mut crate::app::App,
        ) -> Vec<egui::ViewportCommand> {
            let output = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
                cmd_quit(ui.ctx(), app);
            }));
            output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone()
        }

        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);
        assert!(!ctrl_q_frame(&ctx, &mut app).contains(&egui::ViewportCommand::Close));
        assert!(app.status_message.contains("Unsaved changes"));
        the_question_stands_for(&ctx, &mut app, 2.0);
        assert!(ctrl_q_frame(&ctx, &mut app).contains(&egui::ViewportCommand::Close));

        let commands = close_requested_frame(&ctx, &mut app);
        assert!(
            !commands.contains(&egui::ViewportCommand::CancelClose),
            "BUG-38: the close the second Ctrl+Q asked for was refused: {commands:?}"
        );
    }

    /// …and with nothing unsaved, `✕` closes immediately. The guard is a guard,
    /// not a toll booth — the same thing `cmd_quit` does on an empty editor.
    #[test]
    fn a_close_request_with_nothing_unsaved_closes_immediately() {
        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);
        // Back to what the note holds: nothing pending anywhere.
        app.edit_buffer = "saved content".to_owned();
        assert!(!app.has_unsaved_changes());

        let commands = close_requested_frame(&ctx, &mut app);
        assert!(
            !commands.contains(&egui::ViewportCommand::CancelClose),
            "a close with nothing to lose was cancelled: {commands:?}"
        );
        assert!(app.status_message.is_empty(), "{}", app.status_message);
        assert!(app.quit_question.is_none());
    }

    /// `BUG-55` — a press nobody can have meant as the answer is not one. A double
    /// click on `✕` and Ctrl+Q held down closed the window with the edits before the
    /// question could be read.
    #[test]
    fn a_press_answers_only_a_question_that_could_be_read() {
        let refused = |ctx: &egui::Context, app: &mut crate::app::App| {
            close_requested_frame(ctx, app).contains(&egui::ViewportCommand::CancelClose)
        };
        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);

        // The second click of a double click, and the second one while the first frame
        // is still being drawn: the question is not on the screen yet.
        assert!(refused(&ctx, &mut app));
        assert!(refused(&ctx, &mut app));
        // Too soon after it came. That asks again, so a button pressed over and over
        // never gets through.
        for _ in 0..5 {
            the_question_stands_for(&ctx, &mut app, 0.6);
            assert!(refused(&ctx, &mut app), "closed after 0.6 seconds");
        }
        // Too late: the question has gone from the status bar.
        the_question_stands_for(&ctx, &mut app, 5.1);
        assert!(refused(&ctx, &mut app), "closed after 5.1 seconds");
        assert!(!app.quit_confirmed && app.has_unsaved_changes());
        the_question_stands_for(&ctx, &mut app, 1.1);
        assert!(!refused(&ctx, &mut app));
    }

    /// …nor is a key that is held down, however slowly the keyboard repeats it. The
    /// second press counts with the Ctrl or the Alt of the first still down.
    #[test]
    fn keys_held_down_answer_nothing() {
        use egui::{Key, Modifiers};

        // What Windows sends for the keys, and whether the window may go.
        type Keys = fn(&egui::Context, &mut crate::app::App, bool) -> bool;
        fn frame(
            ctx: &egui::Context,
            app: &mut crate::app::App,
            events: Vec<egui::Event>,
            close: bool,
        ) -> Vec<egui::ViewportCommand> {
            let viewport = egui::ViewportInfo {
                events: close
                    .then_some(egui::ViewportEvent::Close)
                    .into_iter()
                    .collect(),
                ..Default::default()
            };
            let input = egui::RawInput {
                viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
                events,
                ..Default::default()
            };
            let output = crate::app::settled(ctx.run_ui(input, |ui| {
                handle_close_requested(ui.ctx(), app);
                handle_shortcuts(ui.ctx(), app);
            }));
            output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .clone()
        }
        fn key(key: Key, pressed: bool, modifiers: Modifiers) -> egui::Event {
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            }
        }
        let ctrl_q: Keys = |ctx, app, pressed| {
            let ctrl = Modifiers::CTRL;
            let events = vec![
                egui::Event::ModifiersChanged(ctrl),
                key(Key::Q, pressed, ctrl),
            ];
            frame(ctx, app, events, false).contains(&egui::ViewportCommand::Close)
        };
        let alt_f4: Keys = |ctx, app, pressed| {
            let alt = Modifiers::ALT;
            let mut events = vec![egui::Event::ModifiersChanged(alt)];
            if !pressed {
                events.push(key(Key::F4, false, alt));
            }
            let commands = frame(ctx, app, events, pressed);
            pressed && !commands.contains(&egui::ViewportCommand::CancelClose)
        };

        for (what, keys) in [("Ctrl+Q", ctrl_q), ("Alt+F4", alt_f4)] {
            let ctx = crate::app::test_context();
            let mut app = app_with_an_unsaved_edit(&ctx);
            for _ in 0..5 {
                assert!(
                    !keys(&ctx, &mut app, true),
                    "{what} held down closed the window"
                );
                the_question_stands_for(&ctx, &mut app, 2.0);
            }
            assert!(!keys(&ctx, &mut app, false));
            assert!(
                keys(&ctx, &mut app, true),
                "the second press of {what} was refused"
            );
        }
    }

    /// `BUG-55` — a window closed from the taskbar can be minimised, and draws nothing.
    /// It comes to the front with the question, and until it has shown it no press is
    /// an answer. Nor is one after it was minimised again.
    #[test]
    fn a_minimised_window_comes_up_to_ask() {
        fn logic(ctx: &egui::Context, app: &mut crate::app::App) -> Vec<egui::ViewportCommand> {
            let viewport = egui::ViewportInfo {
                events: vec![egui::ViewportEvent::Close],
                minimized: Some(true),
                ..Default::default()
            };
            let input = egui::RawInput {
                viewports: std::iter::once((egui::ViewportId::ROOT, viewport)).collect(),
                ..Default::default()
            };
            ctx.run_logic(&input, |ctx| handle_close_requested(ctx, app))
                .viewport_commands
                .remove(&egui::ViewportId::ROOT)
                .unwrap_or_default()
        }
        /// Up again, and drawn: a window like any other.
        fn up_and_read(ctx: &egui::Context, app: &mut crate::app::App) {
            let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
                handle_close_requested(ui.ctx(), app);
            }));
            the_question_stands_for(ctx, app, 2.0);
        }

        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |_| {}));
        for _ in 0..5 {
            assert_eq!(
                logic(&ctx, &mut app),
                [
                    egui::ViewportCommand::CancelClose,
                    egui::ViewportCommand::Minimized(false),
                    egui::ViewportCommand::Focus,
                ]
            );
            let question = app.quit_question.as_ref().expect("nothing was asked");
            assert!(question.shown.is_none(), "nothing has been drawn");
        }
        up_and_read(&ctx, &mut app);
        assert!(logic(&ctx, &mut app).contains(&egui::ViewportCommand::CancelClose));
        up_and_read(&ctx, &mut app);
        assert!(
            !close_requested_frame(&ctx, &mut app).contains(&egui::ViewportCommand::CancelClose)
        );
    }

    /// The answer is about the edits the question was asked over. What is typed after
    /// they were saved is asked about anew.
    #[test]
    fn a_save_takes_the_question_back() {
        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);
        close_requested_frame(&ctx, &mut app);
        the_question_stands_for(&ctx, &mut app, 2.0);

        app.edit_buffer = "saved content".to_owned();
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            handle_close_requested(ui.ctx(), &mut app);
        }));
        app.edit_buffer.push_str(", and more");
        assert!(
            close_requested_frame(&ctx, &mut app).contains(&egui::ViewportCommand::CancelClose),
            "the window closed over edits nobody was asked about"
        );
    }

    /// A session that can reach the write and cannot complete it: a key, a
    /// vault and a UUID, pointed at a directory with no vault file in it, so
    /// `save_vault` fails on the live file it has to read first.
    ///
    /// The cheapest cost a container may legally declare. This key never opens
    /// anything — it exists so that [`persist_vault`] gets past its pre-flight
    /// and reaches the branch under test.
    fn a_session_that_cannot_save(ctx: &egui::Context, label: &str) -> crate::app::App {
        use crate::crypto::kdf::{KdfAlgorithm, KdfParams, SessionKey};

        crate::platform::redirect_vault_dir(label);
        let mut app = app_with_an_unsaved_edit(ctx);
        let kdf = KdfParams {
            algorithm: KdfAlgorithm::Argon2id,
            m_cost: KdfParams::MIN_M_COST,
            t_cost: KdfParams::MIN_T_COST,
            p_cost: KdfParams::MIN_P_COST,
        };
        app.session_key =
            Some(SessionKey::for_salt(b"save-failure-test", [0x5A; 32], &kdf).expect("a key"));
        app
    }

    /// `R-03` — a failed save is shown for the same time as the refusal thirty
    /// lines above it in this file.
    ///
    /// Both messages say a save did not happen. One was the incomplete-session
    /// refusal, which the user can act on by locking and unlocking; the other
    /// is a write that failed, which is the more serious of the two and the one
    /// signal that work is not on disk. That one was the one shown for two
    /// seconds.
    ///
    /// Asserted as **equality with its neighbour**, not against the number
    /// five: the finding is an inconsistency between two lines, and this test
    /// fails the day they diverge again, whichever of them moves.
    #[test]
    fn a_failed_save_is_shown_for_as_long_as_the_refusal_above_it() {
        let ctx = crate::app::test_context();
        let mut app = a_session_that_cannot_save(&ctx, "main_window_save_error_duration");

        assert!(!persist_vault(&mut app), "the save was supposed to fail");
        assert!(
            app.status_message.starts_with("Save error:"),
            "a different failure branch ran: {}",
            app.status_message
        );
        let write_failure_secs = app.status_message_secs;
        assert!(
            write_failure_secs > crate::app::DEFAULT_STATUS_SECS,
            "R-03: a failed write is still shown for the default toast duration"
        );

        // The neighbour: the same function's pre-flight refusal.
        app.session_key = None;
        assert!(!persist_vault(&mut app));
        assert!(
            app.status_message.starts_with("Save failed:"),
            "{}",
            app.status_message
        );
        assert!(
            (write_failure_secs - app.status_message_secs).abs() < f32::EPSILON,
            "R-03: the two save failures in this function are shown for different times: \
             {write_failure_secs} against {}",
            app.status_message_secs
        );

        let _ = std::fs::remove_dir_all(
            crate::platform::vault_dir_override()
                .expect("the test override")
                .parent()
                .expect("a parent"),
        );
    }

    /// Backing up with unsaved editor changes refuses, and does not quietly
    /// fold the editor buffer in instead.
    ///
    /// A backup has to be a copy of something that exists. Writing one from a
    /// state that was never saved would produce a file matching no vault the
    /// user has ever had, and the moment they found out would be a restore.
    #[test]
    fn a_backup_with_unsaved_changes_is_refused() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);

        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([1u8; 16], "Note", "saved content", 0)
            .unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.vault_uuid = Some([7u8; 16]);
        app.screen = crate::app::AppScreen::Main;

        // An open editor whose buffer differs from what is stored.
        app.edit_mode = true;
        app.edit_buffer = "edited but not saved".to_string();
        app.edit_title_buffer = "Note".to_string();
        assert!(app.has_unsaved_changes());

        cmd_backup(&mut app);

        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "the backup password dialog must not open with unsaved changes"
        );
        assert!(
            app.status_message.contains("Unsaved changes"),
            "{}",
            app.status_message
        );

        // With the edit saved, the dialog opens.
        app.edit_buffer = "saved content".to_string();
        assert!(!app.has_unsaved_changes());
        cmd_backup(&mut app);
        assert_eq!(app.active_dialog, ActiveDialog::BackupPassword);
    }

    // ── The recovery code: tick the box, then Create backup ────────────────

    /// Stages a backup to `dest` exactly as `start_backup` does once the
    /// destination has been chosen, and returns the code it generated.
    ///
    /// Done here rather than through `start_backup`, for a payload, an identity
    /// and a code the test knows. Everything after it — the dialog, the gate, the
    /// job — is the real thing.
    fn stage_a_backup(
        app: &mut crate::app::App,
        dest: &std::path::Path,
    ) -> crate::crypto::recovery_code::RecoveryCode {
        let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], "A note", "content", 1_700_000_000)
            .unwrap();
        let code = crate::crypto::recovery_code::RecoveryCode::generate().unwrap();
        let rendered = code.render().to_string();
        app.backup_staged = Some(Box::new(crate::app::StagedBackup {
            payload: Box::new(payload),
            vault_uuid: [0x5Au8; 16],
            vault_name: Some("Backup".to_owned()),
            password: zeroize::Zeroizing::new("BackupPass1!Safe".to_owned()),
            dest: dest.to_path_buf(),
        }));
        app.backup_recovery_code = Some(code);
        app.backup_code_saved = false;
        app.open_dialog(ActiveDialog::BackupRecoveryCode);
        // Hand the caller a second handle on the same value, parsed from the
        // rendering the window shows — which is what a user writes down.
        crate::crypto::recovery_code::RecoveryCode::parse(&rendered).unwrap()
    }

    /// One frame of the dialog dispatch with Enter pressed.
    fn press_enter_on_the_dialog(ctx: &egui::Context, app: &mut crate::app::App) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_dialogs(ui.ctx(), app);
        }));
    }

    /// **No backup file is written until the box is ticked and Create backup
    /// is pressed** (D7).
    ///
    /// SECURITY: showing a code is not evidence that anybody wrote it down. A
    /// user who clicks past that window gets a file no password, no decryptor
    /// and nobody at all can ever open. The gate is an explicit statement —
    /// the checkbox — and then the button; this drives the real dialog through
    /// the real dispatch to prove it.
    #[test]
    fn no_backup_is_written_until_the_box_is_ticked_and_create_is_pressed() {
        let dir = crate::platform::redirect_vault_dir("backup_ticked");
        let dest = dir.join("backup.agamemlock");
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let code = stage_a_backup(&mut app, &dest);

        // Unticked: Enter, a few times, does nothing.
        for _ in 0..3 {
            press_enter_on_the_dialog(&ctx, &mut app);
            assert!(app.pending.is_none(), "an unticked box started the job");
            assert!(!dest.exists(), "an unticked box wrote a backup file");
            assert_eq!(app.active_dialog, ActiveDialog::BackupRecoveryCode);
        }
        // Copy is not a substitute for the box.
        app.copy_recovery_code();
        press_enter_on_the_dialog(&ctx, &mut app);
        assert!(app.pending.is_none(), "Copy opened the gate");
        assert!(!dest.exists());

        // Ticked: the button opens the gate.
        app.backup_code_saved = true;
        press_enter_on_the_dialog(&ctx, &mut app);
        assert!(
            app.pending.is_some(),
            "a ticked box and Create backup did not start the backup job"
        );
        app.settle_pending_job(&ctx);
        assert!(dest.exists(), "the backup file was never written");

        // The file that was written is the two-secret container…
        let bytes = std::fs::read(&dest).unwrap();
        let header = crate::vault::format::parse_header(&bytes).unwrap();
        assert!(
            header.recovery_code_required,
            "the file the gate let through does not declare its second secret"
        );

        // …and it opens under the code the window showed, which is the
        // property the whole window exists for.
        //
        // Driven back in through the *restore* dispatch rather than handed
        // straight to the decoder: this file is not in
        // `AUTHORIZED_DECODE_CALL_SITES`, and `jobs.rs` is.
        app.restore_bytes = bytes;
        app.restore_backup_uuid = [0x5Au8; 16];
        app.restore_backup_path = dest.to_string_lossy().into_owned();
        app.restore_vault_name = "Backup".to_owned();
        app.restore_needs_recovery_code = header.recovery_code_required;
        app.restore_password_buf = "BackupPass1!Safe".to_owned();
        app.restore_recovery_code_buf = code.render().to_string();
        app.open_dialog(ActiveDialog::RestorePassword);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_restore_dialogs(ui.ctx(), &mut app);
        }));
        assert!(
            app.pending.is_some(),
            "the two secrets the backup was written with did not start the job"
        );
        app.settle_pending_job(&ctx);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::RestoreNewPassword,
            "the backup did not open under the code the window showed: {}",
            app.restore_password_error
        );
        assert_eq!(
            app.restore_payload.as_ref().map(|p| p.notes.len()),
            Some(1),
            "the note that was backed up did not come back"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// While the box is unticked, Escape is inert (D7): the window stays, the
    /// code stays, nothing is written, and the status bar says why.
    #[test]
    fn escape_is_inert_until_the_box_is_ticked() {
        let dir = crate::platform::redirect_vault_dir("backup_escape_held");
        let dest = dir.join("backup.agamemlock");
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let _ = stage_a_backup(&mut app, &dest);
        let escape = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(escape(), |ui| {
            render_dialogs(ui.ctx(), &mut app);
            report_refusal(ui.ctx(), &mut app);
        }));
        assert_eq!(app.active_dialog, ActiveDialog::BackupRecoveryCode);
        assert!(app.backup_recovery_code.is_some(), "the code was dropped");
        assert!(app.backup_staged.is_some(), "the staged backup was dropped");
        assert!(app.pending.is_none());
        assert!(!dest.exists());
        assert_eq!(app.status_message, crate::i18n::t().save_the_code_first);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Abandoning the window once the box is ticked writes no file, and
    /// leaves no secret behind.
    #[test]
    fn abandoning_the_recovery_code_dialog_writes_nothing() {
        let dir = crate::platform::redirect_vault_dir("backup_abandoned");
        let dest = dir.join("backup.agamemlock");
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let _ = stage_a_backup(&mut app, &dest);
        app.backup_code_saved = true;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_dialogs(ui.ctx(), &mut app);
        }));

        assert!(app.pending.is_none(), "cancelling started a job");
        assert!(!dest.exists(), "cancelling wrote a backup file");
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(
            app.backup_recovery_code.is_none(),
            "the generated code survived the window closing"
        );
        assert!(!app.backup_code_saved, "the tick survived the window");
        assert!(app.backup_staged.is_none());
        assert!(app.backup_pw_buf.is_empty());

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Every production mention of the code either drops it, takes it into
    /// the job, sets it once at generation, or lends it to the window — and
    /// `App::lock` drops it too. `RecoveryCode` wipes itself on drop.
    #[test]
    fn the_recovery_code_is_dropped_at_every_exit() {
        let source = include_str!("main_window.rs");
        let production = source
            .lines()
            .take_while(|line| *line != "#[cfg(test)]")
            .collect::<Vec<_>>()
            .join("\n");
        let mentions: Vec<&str> = production
            .lines()
            .filter(|l| l.contains("app.backup_recovery_code"))
            .collect();
        assert!(mentions.len() >= 5, "{mentions:?}");
        for line in &mentions {
            let t = line.trim_start();
            assert!(
                t.contains("= None")
                    || t.contains(".take()")
                    || t.contains("= Some(code)")
                    || t.contains(".as_ref()"),
                "a mention of the recovery code neither drops it, takes it, \
                 sets it nor lends it: {line}"
            );
        }
        let app_source = include_str!("../app.rs");
        assert!(
            app_source.contains("self.backup_recovery_code = None;"),
            "App::lock must drop the recovery code"
        );
    }

    /// The backup dialog wipes its buffers when it opens, so an abandoned
    /// attempt earlier in the session leaves nothing behind.
    #[test]
    fn opening_the_backup_dialog_clears_a_previous_password() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.vault_uuid = Some([7u8; 16]);
        app.screen = crate::app::AppScreen::Main;

        app.backup_pw_buf = "LeftOverPass1!".to_string();
        app.backup_pw_confirm = "LeftOverPass1!".to_string();
        app.backup_pw_error = "stale error".to_string();

        cmd_backup(&mut app);

        assert!(app.backup_pw_buf.is_empty());
        assert!(app.backup_pw_confirm.is_empty());
        assert!(app.backup_pw_error.is_empty());
    }

    /// The three password prompts take their failure wording from one place.
    ///
    /// SECURITY — this is the invariant behind the whole of the typed-error
    /// work, stated where it can fail the build. The lock screen showed the
    /// hardware-binding message verbatim and refunded the attempt charge;
    /// Restore and Import printed a *hardcoded* "Wrong password." for the same
    /// file and charged for it. A user restoring a hardware-bound backup on a
    /// new machine therefore earned an eight-hour lockout of their working
    /// vault for seven correct passwords.
    ///
    /// Fixing that is not enough on its own: the way it comes back is somebody
    /// writing the sentence out again in a fourth place. So no production line
    /// in either screen may spell any of these messages itself — they come from
    /// `vault::error`, through `UnlockFailure::prompt_message`, or they do not
    /// appear at all.
    #[test]
    fn no_screen_spells_out_a_failure_message_of_its_own() {
        for (name, source) in [
            ("ui/main_window.rs", include_str!("main_window.rs")),
            ("ui/lock_screen.rs", include_str!("lock_screen.rs")),
        ] {
            let code = production_half(source);
            for phrase in [
                crate::vault::error::ERR_WRONG_PASSWORD,
                "hardware-bound to a different machine",
                "TPM key not found",
                crate::vault::error::ERR_AUTH,
                "Invalid file format.",
            ] {
                assert!(
                    !code.contains(phrase),
                    "{name} writes {phrase:?} itself instead of taking it from vault::error"
                );
            }
        }
    }

    // ── Restore counter: the flow, end to end ────────────────────────────────

    /// The UUID of the backup these tests restore from.
    const BACKUP_UUID: [u8; 16] = [0x77u8; 16];
    /// …and of the vault this machine already holds. Different on purpose:
    /// telling them apart is the whole point.
    const LIVE_UUID: [u8; 16] = [0x42u8; 16];

    const BACKUP_PASS: &[u8] = b"BackupPass1!Correct";
    const LIVE_PASS: &[u8] = b"LivePass1!Correct";

    /// A complete encrypted vault under `pass`, carrying `uuid`.
    fn a_vault_with(uuid: [u8; 16], pass: &[u8], name: &str) -> Vec<u8> {
        use crate::vault::storage::{encode_vault_with_password, EncodeOptions};
        let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], "A note", "content", 1_700_000_000)
            .unwrap();
        encode_vault_with_password(pass, &payload, &EncodeOptions::plain(uuid, Some(name))).unwrap()
    }

    /// What `app_in_restore` hands back.
    struct RestoreFixture {
        ctx: egui::Context,
        app: crate::app::App,
        /// The redirected vault directory — the live vault's home.
        dir: std::path::PathBuf,
        /// The live vault, so a test can check its trailer has not moved.
        live: std::path::PathBuf,
        /// The backup file. **Deliberately outside the vault directory**: it
        /// stands for the USB stick a backup actually lives on, and a counter
        /// that only worked while the backup sat beside the vault would pass a
        /// test that put it there.
        backup: std::path::PathBuf,
        /// The recovery code that backup was written under — the second of the
        /// two secrets that open it.
        ///
        /// Handed back because a real backup now takes two, and a fixture that
        /// kept the code to itself could only be driven to an authentication
        /// failure. The tests that drive the dialog type
        /// `code.render()` into `app.restore_recovery_code_buf`, which is what a
        /// user does.
        code: crate::crypto::recovery_code::RecoveryCode,
    }

    /// An app sitting in the Restore flow, with a backup written to its own
    /// directory and a live vault on disk.
    fn app_in_restore(label: &str) -> RestoreFixture {
        let dir = crate::platform::redirect_vault_dir(label);
        let live = dir.join(crate::vault::storage::VAULT_FILE);
        std::fs::write(&live, a_vault_with(LIVE_UUID, LIVE_PASS, "Live")).unwrap();

        // Somewhere else entirely, as a backup is.
        let elsewhere = std::env::temp_dir().join(format!("agamemlock_backup_{label}"));
        let _ = std::fs::remove_dir_all(&elsewhere);
        std::fs::create_dir_all(&elsewhere).unwrap();
        let backup = elsewhere.join("agamemlock-backup-2026-01-01.agamemlock");
        let code = write_backup(&backup);

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.restore_bytes = std::fs::read(&backup).unwrap();
        app.restore_backup_uuid = BACKUP_UUID;
        app.restore_backup_path = backup.to_string_lossy().into_owned();
        app.restore_vault_name = "Backup".to_owned();
        // Read out of the file's own header, exactly as `begin_restore_from`
        // does: the fixture stands in for that function, so it has to set the
        // same field from the same place. A real backup sets the flag.
        app.restore_needs_recovery_code = crate::vault::format::parse_header(&app.restore_bytes)
            .expect("the fixture backup must parse")
            .recovery_code_required;
        assert!(
            app.restore_needs_recovery_code,
            "a backup this build writes must declare that it needs a recovery code"
        );
        // One screen (D9): the charge and the derivation are its submit's,
        // which is what these tests drive with Enter.
        app.active_dialog = ActiveDialog::RestorePassword;
        seed_restore_counter(&mut app);
        RestoreFixture {
            ctx,
            app,
            dir,
            live,
            backup,
            code,
        }
    }

    /// Writes a real backup — through the one function that writes them, so the
    /// trailer these tests read is the trailer `backup_vault` actually appends.
    ///
    /// The recovery code it was written under comes back, because a backup now
    /// takes two secrets and a test that only has one can only reach an
    /// authentication failure.
    fn write_backup(dest: &std::path::Path) -> crate::crypto::recovery_code::RecoveryCode {
        let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], "A note", "content", 1_700_000_000)
            .unwrap();
        let code = crate::crypto::recovery_code::RecoveryCode::generate().unwrap();
        crate::backup::restore::backup_vault(
            dest,
            &payload,
            BACKUP_UUID,
            Some("Backup"),
            BACKUP_PASS,
            &code,
        )
        .unwrap();
        code
    }

    /// The live vault's recorded failure count.
    fn live_count(path: &std::path::Path) -> u32 {
        count_in(path, &LIVE_UUID)
    }

    /// The failure count recorded in the trailer of the file at `path`.
    fn backup_count(path: &std::path::Path) -> u32 {
        count_in(path, &BACKUP_UUID)
    }

    /// The count a container's trailer carries under `uuid`, or zero.
    fn count_in(path: &std::path::Path, uuid: &[u8; 16]) -> u32 {
        crate::security::attempts::read_state(
            path,
            &crate::security::attempts::TrailerKey {
                vault_uuid: uuid,
                tpm_supplement: None,
            },
        )
        .unwrap()
        .count
    }

    /// SECURITY — P6-1: the first wrong backup password costs the *first* tier,
    /// not the last one.
    ///
    /// The setup is the one that produced the report: the user has already
    /// spent attempts on the lock screen, gives up, and reaches for their
    /// backup. Under the shared counter their first guess here was the
    /// seventh overall and cost eight hours. It is now this backup's first.
    #[test]
    fn a_first_wrong_backup_password_costs_the_first_tier() {
        let RestoreFixture {
            mut app,
            dir,
            live: live_path,
            backup,
            ..
        } = app_in_restore("restore_first_tier");

        // Six failures already spent on the lock screen, on the live vault.
        let live_key = crate::security::attempts::TrailerKey {
            vault_uuid: &LIVE_UUID,
            tpm_supplement: None,
        };
        for _ in 0..6 {
            let _ = crate::security::attempts::charge(&live_path, &live_key);
        }
        app.failed_attempts = live_count(&live_path);
        assert_eq!(app.failed_attempts, 6, "the fixture did not take");

        // One wrong password in the Restore flow.
        charge_failed_restore(&mut app);

        assert_eq!(
            app.restore_failed_attempts, 1,
            "the restore counter inherited the lock screen's count"
        );
        assert_eq!(
            crate::security::attempts::delay_secs(app.restore_failed_attempts),
            2,
            "a single wrong backup password did not cost the first tier"
        );
        let owed = restore_delay_remaining(&app).expect("a delay was started");
        assert!(owed <= 2, "the delay is not the first tier's: {owed}s");
        assert_eq!(
            backup_count(&backup),
            1,
            "the guess was not recorded in the backup's own trailer"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// …and the tiers advance in order from there, reaching the ceiling only
    /// where the schedule puts it.
    #[test]
    fn the_restore_tiers_advance_in_order() {
        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_tiers");

        let mut seen = Vec::new();
        for _ in 1..=17 {
            charge_failed_restore(&mut app);
            seen.push((
                app.restore_failed_attempts,
                crate::security::attempts::delay_secs(app.restore_failed_attempts),
            ));
        }

        // The owner's schedule of 2026-12-19, written out rather than derived
        // from `delay_secs`, so a change to it has to change this list too.
        assert_eq!(
            seen,
            vec![
                (1, 2),
                (2, 3),
                (3, 4),
                (4, 5),
                (5, 6),
                (6, 7),
                (7, 8),
                (8, 9),
                (9, 10),
                (10, 11),
                (11, 600),
                (12, 600),
                (13, 600),
                (14, 600),
                (15, 600),
                (16, 28_800),
                (17, 28_800),
            ],
            "the restore path does not follow the lock screen's schedule"
        );
        assert_eq!(
            backup_count(&backup),
            17,
            "the seventeen guesses are not all in the backup's trailer"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// SECURITY — P6-2: cancelling the Restore flow and starting it again does
    /// not hand back the attempts already spent.
    #[test]
    fn restarting_the_restore_flow_keeps_the_count() {
        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_restart");

        charge_failed_restore(&mut app);
        charge_failed_restore(&mut app);
        assert_eq!(app.restore_failed_attempts, 2);

        // Cancel: exactly what the dialog's Cancel arm does.
        app.restore_bytes.clear();
        app.restore_vault_name.clear();
        app.restore_password_error.clear();
        app.active_dialog = ActiveDialog::None;

        // …and start again with the same backup.
        app.restore_backup_uuid = BACKUP_UUID;
        seed_restore_counter(&mut app);

        assert_eq!(
            app.restore_failed_attempts, 2,
            "cancelling and restarting the restore reset the counter"
        );
        // The next failure continues the schedule rather than restarting it.
        charge_failed_restore(&mut app);
        assert_eq!(app.restore_failed_attempts, 3);
        assert_eq!(
            backup_count(&backup),
            3,
            "the count that survived the restart is not the one in the file"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// …and neither does relaunching the application mid-restore.
    ///
    /// The second `App` is built from nothing but the vault directory, which is
    /// all a fresh process has.
    #[test]
    fn a_restart_mid_restore_keeps_the_count() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_relaunch");

        // Eleven failures: the first of the ten-minute tier.
        for _ in 0..11 {
            charge_failed_restore(&mut app);
        }
        assert_eq!(app.restore_failed_attempts, 11);
        drop(app);

        // A fresh process: a new App, and the flow reopened on the same backup.
        let mut relaunched = crate::app::App::with_context(&ctx, None);
        assert_eq!(
            relaunched.restore_failed_attempts, 0,
            "a fresh App starts with nothing in memory"
        );
        // `cmd_restore` sets both when the user picks the file again: the UUID
        // out of the backup's header, and the path of the file itself. The path
        // is what addresses the counter now — it is *in* that file.
        relaunched.restore_backup_uuid = BACKUP_UUID;
        relaunched.restore_backup_path = backup.to_string_lossy().into_owned();
        seed_restore_counter(&mut relaunched);

        assert_eq!(
            relaunched.restore_failed_attempts, 11,
            "the count did not survive the relaunch"
        );
        assert_eq!(
            backup_count(&backup),
            11,
            "the count is not in the backup file, where a relaunch can find it"
        );
        assert_eq!(
            crate::security::attempts::delay_secs(relaunched.restore_failed_attempts),
            600,
            "the tier did not survive the relaunch"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// SECURITY: the counter travels with the backup.
    ///
    /// This is the property the external file could not have. A backup is a
    /// file someone copies to a USB stick and carries to another machine — so a
    /// throttle kept in the vault directory of the machine that *wrote* the
    /// backup guards the one place the backup will not be attacked from. Copy
    /// the file and the guesses already spent against it come too, because they
    /// are bytes inside it.
    #[test]
    fn the_count_follows_the_backup_when_it_is_copied() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_travels");

        for _ in 0..3 {
            charge_failed_restore(&mut app);
        }
        assert_eq!(backup_count(&backup), 3);

        // Copy the backup somewhere else entirely — a different directory, a
        // different name, nothing of this machine's beside it.
        let far = std::env::temp_dir().join("agamemlock_backup_travelled");
        let _ = std::fs::remove_dir_all(&far);
        std::fs::create_dir_all(&far).unwrap();
        let copied = far.join("carried-on-a-usb-stick.agamemlock");
        std::fs::copy(&backup, &copied).unwrap();

        assert_eq!(
            backup_count(&copied),
            3,
            "the copy started fresh: the count did not travel with the file"
        );

        // …and a Restore driven from the copy picks that count up and prices
        // the next guess from it, rather than from tier one.
        let mut moved = crate::app::App::with_context(&ctx, None);
        moved.restore_backup_uuid = BACKUP_UUID;
        moved.restore_backup_path = copied.to_string_lossy().into_owned();
        seed_restore_counter(&mut moved);
        assert_eq!(moved.restore_failed_attempts, 3);

        charge_failed_restore(&mut moved);
        assert_eq!(moved.restore_failed_attempts, 4);
        assert_eq!(
            backup_count(&copied),
            4,
            "the charge did not land in the copy"
        );
        // The original is untouched by guesses made against the copy: they are
        // two files, and each carries its own count.
        assert_eq!(backup_count(&backup), 3);

        let _ = std::fs::remove_dir_all(&far);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A damaged trailer is still read as zero — and no longer buys a reset.
    ///
    /// Two rules meet here and neither one moved:
    ///
    /// * **The trailer still fails open.** A tag that will not verify reads as
    ///   the zero state rather than as a permanent lockout, exactly as the live
    ///   vault's does. Failing open on the *counter* is acceptable; failing
    ///   open on decryption is not, and nothing here touches that.
    /// * **The throttle no longer goes with it.** The trailer was always
    ///   forgeable by anyone holding the file — its key is a UUID stored in the
    ///   clear in the same file, and `ARCHITECTURE.md` §9 has never claimed
    ///   otherwise — so "damage the last 44 bytes" was a reset of the Restore
    ///   throttle for the price of one hex editor. The machine-local entry is
    ///   not in the file, is keyed by something the file does not carry, and is
    ///   what holds the count now.
    ///
    /// The owner is not locked out of a backup that is theirs: the entry that
    /// holds them is in their own `HKCU`, the last part of this test removes it
    /// the way they could, and a correct password removes it through
    /// `clear_restore_counter` without their having to.
    #[test]
    fn a_damaged_counter_trailer_does_not_lock_the_backup() {
        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_damaged_trailer");

        // Walk it up to the ceiling, then corrupt the tag.
        for _ in 0..crate::security::attempts::MAX_DELAY_TIER {
            charge_failed_restore(&mut app);
        }
        assert_eq!(
            crate::security::attempts::delay_secs(app.restore_failed_attempts),
            28_800,
            "the fixture did not reach the ceiling"
        );

        let mut bytes = std::fs::read(&backup).unwrap();
        let tag = bytes.len() - crate::vault::format::COUNTER_TRAILER_LEN + 12;
        bytes[tag] ^= 0x01;
        std::fs::write(&backup, &bytes).unwrap();

        // The trailer's own rule is unchanged: read on its own it is zero.
        assert_eq!(
            backup_count(&backup),
            0,
            "the trailer stopped failing open on a damaged tag"
        );

        // The flow as a whole does not forget, because the count that decides
        // is the one the file does not carry.
        seed_restore_counter(&mut app);
        assert_eq!(
            app.restore_failed_attempts,
            crate::security::attempts::MAX_DELAY_TIER,
            "damaging 44 bytes of the backup reset the Restore throttle"
        );
        assert!(
            app.restore_delay_until
                .is_some_and(|until| until > std::time::Instant::now()),
            "damaging the trailer cleared the outstanding wait"
        );

        // And with the machine-local entry gone too — which is what the owner
        // can do, and what a correct password does for them — nothing locks a
        // backup that is theirs.
        crate::security::attempts::reset_machine(&BACKUP_UUID).unwrap();
        seed_restore_counter(&mut app);
        assert_eq!(
            app.restore_failed_attempts, 0,
            "a damaged counter left the backup throttled"
        );
        assert!(
            app.restore_delay_until.is_none(),
            "a damaged counter left a delay standing"
        );

        // That the backup still *decrypts* with a damaged trailer is asserted
        // where the decryptor may be called: `backup::restore::tests::
        // a_damaged_trailer_does_not_stop_a_backup_opening`. This file is not
        // in `AUTHORIZED_DECODE_CALL_SITES` and must not become one — the
        // closed set of password-verifying files is a security invariant, not
        // a list to extend for a test's convenience.

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The counter is nowhere but inside the backup.
    ///
    /// It was briefly a file of its own in the vault directory, which could be
    /// deleted on its own — resetting the throttle for the price of one `del`,
    /// with the backup left intact. Nothing a failed Restore does may create a
    /// file beside the vault.
    #[test]
    fn charging_a_restore_writes_nothing_into_the_vault_directory() {
        let RestoreFixture {
            mut app,
            dir,
            live,
            backup,
            ..
        } = app_in_restore("restore_no_sidecar");

        let before: Vec<std::ffi::OsString> = {
            let mut names: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name())
                .collect();
            names.sort();
            names
        };
        let live_bytes = std::fs::read(&live).unwrap();

        for _ in 0..4 {
            charge_failed_restore(&mut app);
        }

        let after: Vec<std::ffi::OsString> = {
            let mut names: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .map(|e| e.file_name())
                .collect();
            names.sort();
            names
        };
        assert_eq!(
            before, after,
            "a failed restore created or removed a file in the vault directory"
        );
        assert_eq!(
            std::fs::read(&live).unwrap(),
            live_bytes,
            "a failed restore rewrote the live vault"
        );
        // The count went into the backup, which is not in that directory.
        assert_eq!(backup_count(&backup), 4);
        assert!(!backup.starts_with(&dir));

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// **The anti-copy property, stated as the test that proves it.**
    ///
    /// Two distinct files, each a complete backup of the same vault, reached by
    /// two different paths. They share one thing: the vault UUID in their
    /// headers. Exhausting the schedule through one of them must leave the
    /// other locked.
    ///
    /// This is the defect the machine-local counter exists to close, and it
    /// used to be a test asserting the opposite — `each_backup_carries_its_own
    /// _count`, which pinned "trivially true now that each count is inside the
    /// file it is about" and was right about the trailer and wrong about the
    /// threat. An attacker does not need two *backups*; `copy backup.agamemlock
    /// backup2.agamemlock` gives two files with identical UUIDs, and under the
    /// old rule ten copies made before the first guess were ten full attempt
    /// budgets for the price of one command. The count in the file cannot see
    /// that, because every copy carries its own; the entry keyed on the UUID
    /// can, because every copy resolves to it.
    ///
    /// The fixture writes a genuinely separate second backup rather than
    /// byte-copying the first, which is the *harder* case: the two files differ
    /// in salt, nonce and ciphertext and share only the UUID. A plain copy is
    /// covered by `the_count_follows_the_backup_when_it_is_copied`.
    #[test]
    fn copies_of_one_backup_share_one_counter() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_two_backups");

        // A second backup of the same vault, written separately: different
        // bytes throughout, same UUID in the header.
        let second = dir.parent().unwrap().join("second-backup.agamemlock");
        drop(write_backup(&second));
        assert_ne!(
            std::fs::read(&backup).unwrap(),
            std::fs::read(&second).unwrap(),
            "the fixture wrote the same bytes twice, so this proves nothing"
        );

        // Spend the whole schedule against the first file.
        for _ in 0..crate::security::attempts::MAX_DELAY_TIER {
            charge_failed_restore(&mut app);
        }
        assert_eq!(
            crate::security::attempts::delay_secs(app.restore_failed_attempts),
            28_800,
            "the fixture did not reach the ceiling"
        );

        // The second file's own trailer is untouched — it is a different file
        // and the trailer is still per-file.
        assert_eq!(
            backup_count(&second),
            0,
            "the second file's trailer must be its own"
        );

        // …and it is locked anyway, because the count that matters is keyed on
        // the vault, not on the file.
        let mut other = crate::app::App::with_context(&ctx, None);
        other.restore_backup_uuid = BACKUP_UUID;
        other.restore_backup_path = second.to_string_lossy().into_owned();
        seed_restore_counter(&mut other);
        assert_eq!(
            other.restore_failed_attempts,
            crate::security::attempts::MAX_DELAY_TIER,
            "switching to a second copy of the same backup bought a fresh \
             attempt budget — the copy-duplication bypass is open"
        );
        assert_eq!(
            crate::security::attempts::delay_secs(other.restore_failed_attempts),
            28_800,
            "the second copy is not serving the lockout the first one earned"
        );
        assert!(
            other
                .restore_delay_until
                .is_some_and(|until| until > std::time::Instant::now()),
            "the second copy has no outstanding wait"
        );

        let _ = std::fs::remove_file(&second);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Two *different* vaults keep separate counters.
    ///
    /// The other half of the property above, and the one it would be easy to
    /// break while fixing the first: keying on the vault UUID must collapse
    /// copies of one backup together **and** must not collapse unrelated
    /// backups together. A user who has spent the schedule restoring one vault
    /// still meets tier one on the first password for another.
    #[test]
    fn different_vaults_do_not_share_a_counter() {
        const OTHER_UUID: [u8; 16] = [0x7Eu8; 16];

        let RestoreFixture {
            ctx, mut app, dir, ..
        } = app_in_restore("restore_two_vaults");

        for _ in 0..crate::security::attempts::MAX_DELAY_TIER {
            charge_failed_restore(&mut app);
        }

        // A backup of a different vault: a different UUID, everywhere it is
        // read from.
        let other_file = dir.parent().unwrap().join("other-vault.agamemlock");
        let mut payload = crate::notes::model::VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x02u8; 16], "Another", "content", 1_700_000_000)
            .unwrap();
        crate::backup::restore::backup_vault(
            &other_file,
            &payload,
            OTHER_UUID,
            Some("Other"),
            BACKUP_PASS,
            &crate::crypto::recovery_code::RecoveryCode::generate().unwrap(),
        )
        .unwrap();

        let mut other = crate::app::App::with_context(&ctx, None);
        other.restore_backup_uuid = OTHER_UUID;
        other.restore_backup_path = other_file.to_string_lossy().into_owned();
        seed_restore_counter(&mut other);
        assert_eq!(
            other.restore_failed_attempts, 0,
            "a different vault inherited another vault's guesses"
        );
        assert!(other.restore_delay_until.is_none());

        charge_failed_restore(&mut other);
        assert_eq!(
            crate::security::attempts::delay_secs(other.restore_failed_attempts),
            2,
            "the first guess at a different vault must cost the first tier"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A vault this machine has never seen starts at zero and is not locked.
    ///
    /// The rule that keeps the machine-local counter from punishing the case a
    /// backup exists for: a new PC, or the same PC after a Windows reinstall,
    /// has no entry for this vault, and the restore that follows is the whole
    /// point of having made the backup. An absent entry is **not** suspicious
    /// and must never be priced as though it were.
    #[test]
    fn a_vault_this_machine_has_never_seen_is_not_locked() {
        use crate::security::attempts::{read_machine_state, MachineState};

        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_never_seen");

        // Nothing has been charged. The store holds no entry for this vault…
        assert!(
            matches!(read_machine_state(&BACKUP_UUID), MachineState::Fresh),
            "the fixture was not starting from an empty store"
        );
        // …and a backup that carries no failures of its own reads as zero.
        assert_eq!(backup_count(&backup), 0);

        seed_restore_counter(&mut app);
        assert_eq!(app.restore_failed_attempts, 0);
        assert!(
            app.restore_delay_until.is_none(),
            "a vault this machine has never seen was locked out"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The outstanding wait is computed from the failure time recorded in the
    /// backup, so a relaunch mid-wait resumes it rather than clearing it.
    #[test]
    fn the_restore_delay_resumes_from_the_recorded_time() {
        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_delay_resumes");

        // Eleven failures: the first of the 600-second tier.
        for _ in 0..11 {
            charge_failed_restore(&mut app);
        }
        let state =
            crate::security::attempts::read_state(&backup, &restore_trailer_key(&app)).unwrap();
        assert_eq!(state.count, 11);
        assert_eq!(crate::security::attempts::delay_secs(state.count), 600);

        // Nothing elapsed: the whole tier is owed.
        assert_eq!(state.remaining_delay(state.last_fail_at).as_secs(), 600);
        // A hundred seconds later, five hundred remain — the relaunch case.
        assert_eq!(
            state.remaining_delay(state.last_fail_at + 100).as_secs(),
            500
        );
        // Past the end, nothing is owed and the flow opens again.
        assert_eq!(state.remaining_delay(state.last_fail_at + 600).as_secs(), 0);

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The tiers come from the backup's own trailer, read back off disk each
    /// time rather than counted in memory.
    #[test]
    fn the_tier_is_read_back_from_the_backup_each_time() {
        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_tier_from_disk");

        for expected in 1..=6_u32 {
            charge_failed_restore(&mut app);
            assert_eq!(
                backup_count(&backup),
                expected,
                "the {expected}th guess is not in the file"
            );
            // The in-memory figure is the file's, not a local tally: wipe it and
            // re-seed, and the same number comes back.
            app.restore_failed_attempts = 0;
            seed_restore_counter(&mut app);
            assert_eq!(app.restore_failed_attempts, expected);
        }

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// SECURITY: a guess that cannot be charged is priced at the ceiling, never
    /// waved through.
    ///
    /// The realistic case is the stick being pulled out mid-flow: the backup is
    /// staged in memory and the file it came from is gone, so there is nothing
    /// to write the count to. Handing out an uncounted guess there would make
    /// "unplug the drive" a throttle bypass.
    #[test]
    fn a_guess_that_cannot_be_charged_costs_the_ceiling() {
        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_unchargeable");

        charge_failed_restore(&mut app);
        assert_eq!(app.restore_failed_attempts, 1);

        // The drive goes away.
        std::fs::remove_file(&backup).unwrap();

        charge_failed_restore(&mut app);
        assert_eq!(
            app.restore_failed_attempts,
            crate::security::attempts::MAX_DELAY_TIER,
            "a guess that could not be recorded was priced as a cheap one"
        );
        assert_eq!(
            crate::security::attempts::delay_secs(app.restore_failed_attempts),
            28_800
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The charge taken before the derivation comes back when the password
    /// turns out to be right.
    ///
    /// Not a courtesy: `render_restore_dialogs` charges before spawning the
    /// job, so a correct password has already been charged for by the time it
    /// is known to be correct. Without the refund a backup would accumulate a
    /// count across successful restores, and the same stick months later would
    /// open into a tier its owner had already paid off.
    #[test]
    fn a_correct_password_gives_back_the_charge_taken_before_it() {
        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_success_refund");

        for _ in 0..4 {
            charge_failed_restore(&mut app);
        }
        assert_eq!(backup_count(&backup), 4);

        clear_restore_counter(&mut app);

        assert_eq!(
            backup_count(&backup),
            0,
            "the backup kept a count after the password that opened it"
        );
        assert_eq!(app.restore_failed_attempts, 0);
        assert!(app.restore_delay_until.is_none());

        // …and the backup is intact: the reset truncates the trailer, nothing
        // more.
        let bytes = std::fs::read(&backup).unwrap();
        let header = crate::vault::format::parse_header(&bytes).unwrap();
        assert_eq!(
            bytes.len(),
            crate::vault::format::HEADER_LEN + header.body_len(),
            "the reset took more than the trailer"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Settings' [Delete All] deletes files, and leaves the
    /// machine-local Restore counters where they are.
    ///
    /// A deliberate scope decision, argued at `cmd_delete_leftover_files`: those
    /// entries are not leftovers — they are live throttle state against backups
    /// that still exist — and clearing them from a control that needs only an
    /// unlocked session would be a one-click Restore-lockout reset behind a
    /// button whose stated purpose is deleting leftover *files*.
    ///
    /// Pinned rather than left to the reading, because the natural "tidy up
    /// everything associated with this vault" instinct is exactly what would
    /// quietly widen it. The panic wipe's opposite choice is pinned by
    /// `security::wipe::coverage_tests::
    /// the_wipe_removes_every_machine_local_restore_entry`; between them the two
    /// tests say the asymmetry is intended rather than an oversight in one of
    /// them.
    #[test]
    fn the_leftover_delete_does_not_touch_machine_local_counters() {
        use crate::security::attempts::{read_machine_state, MachineState};

        let RestoreFixture {
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_leftover_delete");

        // A leftover for the button to actually have work to do, and a Restore
        // lockout standing against the backup.
        let safety = dir.join("vault-safety-2026-01-01-000000.agamemlock");
        std::fs::copy(&backup, &safety).unwrap();
        for _ in 0..crate::security::attempts::MAX_DELAY_TIER {
            charge_failed_restore(&mut app);
        }
        match read_machine_state(&BACKUP_UUID) {
            MachineState::Counted(state) => {
                assert_eq!(state.count, crate::security::attempts::MAX_DELAY_TIER);
            }
            other => panic!("the fixture recorded no lockout: {other:?}"),
        }

        app.leftover_files = Some(crate::backup::restore::leftover_vault_files());
        assert!(
            app.leftover_files.as_ref().is_some_and(|f| !f.is_empty()),
            "the fixture gave the button nothing to delete"
        );
        cmd_delete_leftover_files(&mut app);

        // The files went…
        assert!(!safety.exists(), "the leftover file survived the delete");
        // …and the throttle did not.
        match read_machine_state(&BACKUP_UUID) {
            MachineState::Counted(state) => assert_eq!(
                state.count,
                crate::security::attempts::MAX_DELAY_TIER,
                "Delete All moved the Restore lockout"
            ),
            other => panic!(
                "Delete All cleared the machine-local Restore counter: \
                 {other:?}"
            ),
        }

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// `IMP-01`: Get takes only `.agasec`. A vault-format file picked there —
    /// here a real backup — opens no password dialog, starts no job and charges
    /// nothing: not the live vault's trailer, not the backup's, not the
    /// machine-local record. The user is told what the file is and where a
    /// backup is opened.
    #[test]
    fn imp_01_get_refuses_a_vault_file_without_asking_for_a_password() {
        let RestoreFixture {
            mut app,
            dir,
            live: live_path,
            backup,
            ..
        } = app_in_restore("imp_01_get_vault_file");
        app.close_dialog();
        let before_live = std::fs::read(&live_path).unwrap();
        let before_backup = std::fs::read(&backup).unwrap();

        for picked in [&backup, &live_path] {
            app.status_message.clear();
            cmd_import(&mut app);
            assert!(matches!(
                crate::ui::file_window::asked_for(&app),
                Some(Purpose::Get)
            ));
            crate::ui::file_window::answer_for_test(&mut app, Some(picked));
            assert_eq!(app.status_message, t().status_get_vault_file);
        }

        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.pending.is_none(), "Get started a job for a vault file");
        assert_eq!(std::fs::read(&live_path).unwrap(), before_live);
        assert_eq!(std::fs::read(&backup).unwrap(), before_backup);
        assert_eq!((app.failed_attempts, app.restore_failed_attempts), (0, 0));
        assert!(app.delay_until.is_none() && app.restore_delay_until.is_none());
        for uuid in [LIVE_UUID, BACKUP_UUID] {
            assert!(matches!(
                crate::security::attempts::read_machine_state(&uuid),
                crate::security::attempts::MachineState::Fresh
            ));
        }

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The lockout survives cancelling the dialog and relaunching the
    /// application — in **both** halves of the counter, separately.
    ///
    /// Existing behaviour (§3.8), and this asserts it of each record on its own
    /// rather than of the pair, because "the maximum of the two" would go on
    /// reading correctly with one of them silently broken.
    #[test]
    fn the_lockout_survives_a_cancel_and_a_relaunch_in_both_halves() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            backup,
            ..
        } = app_in_restore("restore_survives_both");

        // Eleven failures: the first of the ten-minute tier.
        for _ in 0..11 {
            charge_failed_restore(&mut app);
        }
        assert_eq!(app.restore_failed_attempts, 11);
        assert_eq!(
            crate::security::attempts::delay_secs(app.restore_failed_attempts),
            600
        );

        // Cancel: the dialog closes and the buffers are dropped.
        app.active_dialog = ActiveDialog::None;
        app.restore_bytes.clear();

        // Relaunch: a brand-new `App`, as `App::with_context` builds at start-up.
        let mut relaunched = crate::app::App::with_context(&ctx, None);
        relaunched.restore_backup_uuid = BACKUP_UUID;
        relaunched.restore_backup_path = backup.to_string_lossy().into_owned();
        seed_restore_counter(&mut relaunched);
        assert_eq!(relaunched.restore_failed_attempts, 11);
        assert!(
            relaunched
                .restore_delay_until
                .is_some_and(|until| until > std::time::Instant::now()),
            "the relaunch cleared the outstanding wait"
        );

        // Each half carries it on its own.
        assert_eq!(
            backup_count(&backup),
            11,
            "the in-file half did not survive the relaunch"
        );
        match crate::security::attempts::read_machine_state(&BACKUP_UUID) {
            crate::security::attempts::MachineState::Counted(state) => {
                assert_eq!(
                    state.count, 11,
                    "the machine-local half did not survive the relaunch"
                );
            }
            other => panic!("the machine-local half is gone: {other:?}"),
        }

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// SECURITY — P6-3: a failed restore leaves the live vault exactly as it
    /// was, on disk and in memory.
    #[test]
    fn a_failed_restore_leaves_the_live_vault_alone() {
        let RestoreFixture {
            mut app,
            dir,
            live: live_path,
            backup,
            ..
        } = app_in_restore("restore_isolation");
        let before = std::fs::read(&live_path).unwrap();

        for _ in 0..7 {
            charge_failed_restore(&mut app);
        }
        assert_eq!(app.restore_failed_attempts, 7);

        assert_eq!(
            std::fs::read(&live_path).unwrap(),
            before,
            "a failed restore rewrote the live vault file"
        );
        assert_eq!(
            live_count(&live_path),
            0,
            "a failed restore charged the live vault's counter"
        );
        assert_eq!(
            app.failed_attempts, 0,
            "a failed restore moved the live vault's in-memory count"
        );
        assert!(
            app.delay_until.is_none(),
            "a failed restore put the lock screen into a delay"
        );
        // …and the seven guesses are where they belong: in the backup, and in
        // this machine's entry for the *backup's* vault.
        assert_eq!(backup_count(&backup), 7);
        match crate::security::attempts::read_machine_state(&BACKUP_UUID) {
            crate::security::attempts::MachineState::Counted(state) => {
                assert_eq!(state.count, 7);
            }
            other => panic!("the machine-local half did not record them: {other:?}"),
        }

        // SECURITY: the live vault's *machine-local* entry is untouched too.
        // The boundary F-02 drew is between two counters, and this feature adds
        // a second place each of them could have been reached from.
        assert!(
            matches!(
                crate::security::attempts::read_machine_state(&LIVE_UUID),
                crate::security::attempts::MachineState::Fresh
            ),
            "a failed restore charged the live vault in the machine-local store"
        );

        // …and the vault directory holds exactly the files it held before. No
        // counter file, no sibling, nothing: the machine-local half is not a
        // file, and this is what says so.
        let mut after: Vec<std::ffi::OsString> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        after.sort();
        assert_eq!(
            after,
            vec![std::ffi::OsString::from(crate::vault::storage::VAULT_FILE)],
            "the restore path created a file in the vault directory"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// …and the converse: guessing on the lock screen does not move the
    /// restore counter.
    #[test]
    fn a_failed_unlock_leaves_the_restore_counter_alone() {
        let RestoreFixture {
            mut app,
            dir,
            live: live_path,
            backup,
            ..
        } = app_in_restore("restore_converse");

        charge_failed_restore(&mut app);
        assert_eq!(app.restore_failed_attempts, 1);

        let live_key = crate::security::attempts::TrailerKey {
            vault_uuid: &LIVE_UUID,
            tpm_supplement: None,
        };
        for _ in 0..4 {
            let _ = crate::security::attempts::charge(&live_path, &live_key);
        }
        assert_eq!(live_count(&live_path), 4);

        seed_restore_counter(&mut app);
        assert_eq!(
            app.restore_failed_attempts, 1,
            "the lock screen's guesses were charged to the restore counter"
        );
        assert_eq!(
            backup_count(&backup),
            1,
            "a wrong password on the lock screen reached the backup's trailer"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A backup password that opens the file clears that backup's counter, and
    /// still leaves the live vault's alone.
    #[test]
    fn a_correct_backup_password_clears_only_the_backup_counter() {
        let RestoreFixture {
            mut app,
            dir,
            live: live_path,
            backup,
            ..
        } = app_in_restore("restore_cleared");

        let live_key = crate::security::attempts::TrailerKey {
            vault_uuid: &LIVE_UUID,
            tpm_supplement: None,
        };
        for _ in 0..3 {
            let _ = crate::security::attempts::charge(&live_path, &live_key);
        }
        for _ in 0..3 {
            charge_failed_restore(&mut app);
        }
        assert_eq!(app.restore_failed_attempts, 3);

        clear_restore_counter(&mut app);

        assert_eq!(app.restore_failed_attempts, 0);
        assert!(app.restore_delay_until.is_none());
        assert_eq!(
            backup_count(&backup),
            0,
            "the backup's record is still on disk"
        );
        assert_eq!(
            live_count(&live_path),
            3,
            "a successful restore password cleared the live vault's counter"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// SECURITY: the charge lands before the derivation that tests it, as on
    /// the lock screen.
    ///
    /// The job is still out when the assertion runs, so reading the counter
    /// file at that moment answers "was the guess recorded before the work
    /// began?" — deterministically, because nothing the worker does touches
    /// that file.
    #[test]
    fn a_restore_attempt_is_charged_before_the_derivation_starts() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            live: live_path,
            backup,
            code,
        } = app_in_restore("restore_charge_first");
        assert_eq!(backup_count(&backup), 0, "the fixture starts unthrottled");

        // Drive the dialog the way a user does: type a wrong password and
        // submit. `render_restore_dialogs` is what charges.
        app.restore_password_buf = "WrongBackupPass1!".to_owned();
        // The code is right; the password is not. The charge under test is for
        // the guess, and a wrong *code* is the same single failure — see
        // `a_wrong_password_and_a_wrong_recovery_code_are_indistinguishable`.
        app.restore_recovery_code_buf = code.render().to_string();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_restore_dialogs(ui.ctx(), &mut app);
        }));

        assert!(
            app.pending.is_some(),
            "the job must still be out for this test to mean anything"
        );
        assert_eq!(
            backup_count(&backup),
            1,
            "the attempt must be on disk before the derivation that tests it"
        );

        app.settle_pending_job(&ctx);
        assert_eq!(
            app.restore_failed_attempts, 1,
            "the wrong password was not charged"
        );
        assert_eq!(
            live_count(&live_path),
            0,
            "the wrong backup password reached the live vault's trailer"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// 1.2: an empty password field is not a guess. [Restore] or Enter over it
    /// costs no attempt, starts no derivation, keeps the window open and says
    /// what is missing.
    #[test]
    fn an_empty_restore_password_is_refused_in_place_and_costs_nothing() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            backup,
            code,
            ..
        } = app_in_restore("restore_empty_password");
        app.restore_password_buf.clear();
        app.restore_recovery_code_buf = code.render().to_string();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_restore_dialogs(ui.ctx(), &mut app);
        }));
        assert!(
            app.pending.is_none(),
            "an empty password started a derivation"
        );
        assert_eq!(backup_count(&backup), 0, "an empty password was charged");
        assert_eq!(app.restore_failed_attempts, 0);
        assert_eq!(app.active_dialog, ActiveDialog::RestorePassword);
        assert_eq!(
            app.restore_password_error,
            crate::i18n::t().restore_empty_password
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A mistyped recovery code costs nothing: no job, no derivation, no charge.
    ///
    /// SECURITY — this is where the guarantee has to be proved, because this is
    /// where the charge happens. `render_restore_dialogs` charges the attempt
    /// *before* spawning the job, deliberately, so that killing the process
    /// mid-Argon2id cannot buy a free guess. A mistyped code must therefore be
    /// caught **in front of** that charge, and it is: the dialog's submit path
    /// parses the typed code and returns on failure before
    /// `charge_failed_restore` is reached.
    ///
    /// The password here is the **right** one, so nothing about this attempt is
    /// a guess at anything. Charging it would walk a user who fumbled one
    /// character of a 27-character code towards an eight-hour lockout on a
    /// backup whose password they already know.
    #[test]
    fn a_mistyped_recovery_code_costs_no_attempt() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            backup,
            code,
            ..
        } = app_in_restore("restore_bad_code");
        assert_eq!(backup_count(&backup), 0, "the fixture starts unthrottled");

        // The right password, and a code with its check character corrupted.
        app.restore_password_buf = String::from_utf8(BACKUP_PASS.to_vec()).unwrap();
        let rendered = code.render().to_string();
        let mut typed = rendered.clone();
        let last = typed.len() - 1;
        let wrong = if typed.as_bytes()[last] == b'0' {
            '1'
        } else {
            '0'
        };
        typed.replace_range(last.., &wrong.to_string());
        assert_ne!(typed, rendered);
        app.restore_recovery_code_buf = typed;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_restore_dialogs(ui.ctx(), &mut app);
        }));

        // No job: nothing was derived, and nothing read the vault.
        assert!(
            app.pending.is_none(),
            "a mistyped recovery code started a derivation"
        );
        // Nothing charged, on disk or in this session's mirror of it.
        assert_eq!(
            backup_count(&backup),
            0,
            "a mistyped recovery code was charged against the backup"
        );
        assert_eq!(
            app.restore_failed_attempts, 0,
            "a mistyped recovery code was charged against this session"
        );
        // The dialog is still open, saying what is wrong with the characters —
        // and saying nothing about the password, which was never checked.
        assert_eq!(app.active_dialog, ActiveDialog::RestorePassword);
        let shown = app.restore_password_error.to_lowercase();
        assert!(!shown.is_empty(), "the user was told nothing");
        assert!(
            shown.contains("recovery code"),
            "the message does not name the recovery code: {shown}"
        );
        assert!(
            !shown.contains("password"),
            "a mistyped code must not be reported as anything about the \
             password: {shown}"
        );

        // …and the right code still opens it, so the refusal was about the
        // typing and nothing was damaged.
        app.restore_recovery_code_buf = rendered;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_restore_dialogs(ui.ctx(), &mut app);
        }));
        app.settle_pending_job(&ctx);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::RestoreNewPassword,
            "the backup did not open with the right code: {:?}",
            app.restore_password_error
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// …and the right password goes through, clearing the count it had.
    #[test]
    fn a_correct_backup_password_opens_the_backup_and_clears_the_count() {
        let RestoreFixture {
            ctx,
            mut app,
            dir,
            backup,
            code,
            ..
        } = app_in_restore("restore_correct");
        charge_failed_restore(&mut app);
        assert_eq!(app.restore_failed_attempts, 1);
        // Take the delay off the clock so the button is live.
        app.restore_delay_until = None;

        app.restore_password_buf = String::from_utf8(BACKUP_PASS.to_vec()).unwrap();
        app.restore_recovery_code_buf = code.render().to_string();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            render_restore_dialogs(ui.ctx(), &mut app);
        }));
        app.settle_pending_job(&ctx);

        assert_eq!(
            app.active_dialog,
            ActiveDialog::RestoreNewPassword,
            "the backup did not open: {:?}",
            app.restore_password_error
        );
        assert_eq!(app.restore_failed_attempts, 0);
        assert_eq!(
            backup_count(&backup),
            0,
            "the backup's record outlived the password that opened it"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// SECURITY-adjacent, and a liveness property: no screen asks for frames
    /// on a fixed sub-second interval.
    ///
    /// Read off the source, because what is checked is the *absence* of a
    /// pattern rather than the behaviour of one that is there. Four of these
    /// existed: 250 ms while a status message was up, 200 ms on the lock
    /// screen's countdown, 500 ms on each of two password dialogs'.
    /// Each ran for as long as its state lasted — eight hours, at the attempt
    /// schedule's ceiling — repainting the entire window several times a second
    /// to render a string that had not changed. That is what a "periodic forced
    /// repaint" looks like from the inside, and it is what the micro-freezes
    /// and the whole-window flicker were.
    ///
    /// What is allowed is a deadline computed from the thing that is actually
    /// going to change: a countdown's next tick
    /// (`dialogs::wait_label_refresh`), a status message's expiry
    /// (`App::status_expires_in`), the auto-lock's next second, the vault
    /// poll's own interval. A *named* one-shot is allowed too — the editor's
    /// `App::EDIT_HINT` is the moment a highlight stops, asked for once on the
    /// frame it starts — which is why this looks for a literal at the call site
    /// rather than for any sub-second value.
    #[test]
    fn no_screen_repaints_on_a_fixed_sub_second_interval() {
        for (name, source) in [
            ("dialogs", include_str!("dialogs.rs")),
            ("lock_screen", include_str!("lock_screen.rs")),
            ("main_window", include_str!("main_window.rs")),
            ("note_editor", include_str!("note_editor.rs")),
            ("note_list", include_str!("note_list.rs")),
            ("info_screen", include_str!("info_screen.rs")),
            ("identity_dialog", include_str!("identity_dialog.rs")),
        ] {
            for line in production_half(source).lines() {
                if !line.contains("request_repaint_after") {
                    continue;
                }
                assert!(
                    !line.contains("from_millis"),
                    "{name} asks for frames on a fixed sub-second interval: \
                     {}",
                    line.trim()
                );
            }
        }
    }

    /// The status bar asks for one frame, at the moment the message goes.
    #[test]
    fn a_status_message_asks_for_one_frame_at_its_expiry() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);

        assert!(
            app.status_expires_in().is_none(),
            "there is no message, so there is nothing to wake for"
        );

        app.set_status_for("Saved.", 5.0);
        let left = app.status_expires_in().expect("a message on a timer");
        assert!(
            left > std::time::Duration::from_secs(4) && left <= std::time::Duration::from_secs(5),
            "the wake is not at the expiry: {left:?}"
        );

        // …and once it has run out, nothing more is owed.
        app.status_message_secs = 0.0;
        assert_eq!(
            app.status_expires_in(),
            Some(std::time::Duration::ZERO),
            "an expired message still asks to be woken for"
        );
    }

    /// SECURITY-adjacent, and the property the whole rendering audit rests on:
    /// **an idle screen asks this application for almost no frames, and for
    /// none it does not need.**
    ///
    /// eframe's native loop waits for an event unless the pass it just ran
    /// asked for another frame, so a screen that asks unconditionally turns the
    /// window into a spin loop — which is what a "periodic forced repaint" is,
    /// and what the micro-freezes and the whole-window flicker were. This
    /// checks the ask rather than the frame rate: every `request_repaint`
    /// records the file and line that made it, and an idle screen must make
    /// only the ones named below.
    ///
    /// The main window, idle, asks for **nothing**. The lock screen asks for
    /// exactly one thing — its once-a-second check for a vault file deleted
    /// underneath it, which is what moves the screen to create mode while the
    /// user is still looking at it. That one is rate limited by
    /// `App::vault_presence_checked_at` (see
    /// `lock_screen::the_vault_check_is_rate_limited_rather_than_per_frame`)
    /// and is a deadline rather than an interval.
    ///
    /// The vault directory is redirected so the poll's behaviour is this
    /// test's rather than the machine's: without a directory that resolves,
    /// `poll_for_a_missing_vault` returns before it asks for anything, and
    /// whether it resolves depends on `%APPDATA%` — which another test in this
    /// binary sets.
    ///
    /// egui's own asks, and the test harness's, are told apart from ours by the
    /// file they come from.
    #[test]
    fn an_idle_screen_asks_this_application_for_no_frames_it_does_not_need() {
        let win = egui::Vec2::new(599.0, 414.0);
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, win)),
            ..Default::default()
        };

        // ── The lock screen, with no countdown running ──────────────────────
        let dir = crate::platform::redirect_vault_dir("idle_lock_screen");
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.delay_until = None;
        for _ in 0..3 {
            let _ = crate::app::settled(ctx.run_ui(input(), |ui| {
                crate::ui::lock_screen::show(ui, &mut app);
            }));
        }
        let causes = our_repaint_causes(&ctx);
        assert!(
            causes.len() <= 1,
            "the idle lock screen asks for more than its vault poll: {causes:?}"
        );
        assert!(
            causes
                .iter()
                .all(|c| c.starts_with("src/ui/lock_screen.rs:")),
            "something other than the lock screen's own poll is asking: {causes:?}"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());

        // ── The main window, vault open and nothing happening ───────────────
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "content", 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app.status_message.clear();
        app.status_message_at = None;

        for _ in 0..3 {
            let _ = crate::app::settled(ctx.run_ui(input(), |ui| show(ui, &mut app)));
        }
        assert_eq!(
            our_repaint_causes(&ctx),
            Vec::<String>::new(),
            "the idle main window still asks for frames"
        );
    }

    /// …and the things that *should* wake an idle window still do.
    ///
    /// The other half of the test above: "asks for nothing" is only correct if
    /// the conditions that genuinely need a later frame still produce one. A
    /// screen that had stopped asking altogether would pass that test and leave
    /// a countdown frozen on screen.
    ///
    /// Both cases here are ones these two screens own. The third — the
    /// auto-lock countdown — is asked for by `App::logic`, which is the half of
    /// a frame these tests do not run; it is a `from_secs(1)` deadline that
    /// this phase did not touch, and `no_screen_repaints_on_a_fixed_sub_second_interval`
    /// is what keeps it from becoming an interval.
    #[test]
    fn the_things_that_need_a_later_frame_still_ask_for_one() {
        let win = egui::Vec2::new(599.0, 414.0);
        let input = || egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, win)),
            ..Default::default()
        };

        // A lockout countdown on the lock screen.
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.delay_until = Some(std::time::Instant::now() + std::time::Duration::from_mins(10));
        let _ = crate::app::settled(ctx.run_ui(input(), |ui| {
            crate::ui::lock_screen::show(ui, &mut app);
        }));
        let _ = crate::app::settled(ctx.run_ui(input(), |ui| {
            crate::ui::lock_screen::show(ui, &mut app);
        }));
        assert!(
            !our_repaint_causes(&ctx).is_empty(),
            "a running countdown never asks to be ticked"
        );

        // A status message on its timer, in the main window.
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "content", 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app.set_status_for("Saved.", 5.0);

        let _ = crate::app::settled(ctx.run_ui(input(), |ui| show(ui, &mut app)));
        let _ = crate::app::settled(ctx.run_ui(input(), |ui| show(ui, &mut app)));
        assert!(
            !our_repaint_causes(&ctx).is_empty(),
            "a status message never asks to be cleared"
        );
    }

    /// Every repaint this *application* asked for during the last pass.
    ///
    /// egui records the call site of each request, so the ones made by egui
    /// itself — and by the test harness's own `Context::run_ui` — are told
    /// apart from ours by the file they come from.
    fn our_repaint_causes(ctx: &egui::Context) -> Vec<String> {
        ctx.repaint_causes()
            .iter()
            .filter(|cause| !cause.file.contains("vendor"))
            .map(|cause| format!("{}:{}", cause.file, cause.line))
            .collect()
    }

    /// Every failure the Restore dialog reports goes through the category, not
    /// through a hand-written branch.
    ///
    /// Read off the source because the alternative — driving the dialog from a
    /// headless test — needs a file picker. What is checked is narrow and
    /// exactly what regressed before: the substring predicates are gone, and
    /// the dialog asks the error whether it is chargeable rather than assuming
    /// it is.
    #[test]
    fn the_restore_dialog_classifies_by_category() {
        let code = production_half(include_str!("main_window.rs"));

        for gone in [
            r#"e.contains("vault backup")"#,
            r#"e.contains("no notes")"#,
            "is_tpm_hw_error",
        ] {
            assert!(
                !code.contains(gone),
                "the substring predicate {gone:?} is back"
            );
        }

        // The dialog gates the charge on the category.
        assert!(
            code.contains("charges_attempt()"),
            "Restore must ask whether the failure is chargeable"
        );
        // SECURITY: nothing in this file charges the **live vault's** trailer.
        // A wrong backup password once locked the working vault, and the
        // single-note Import charged it for a guess at another file until
        // `IMP-01` removed that path. The restore path charges
        // `charge_failed_restore`, against the backup's own record.
        assert!(
            !code.contains(concat!("fn charge_failed_", "attempt")),
            "a main-window path charges the live vault's counter again"
        );
        // …and the restore path charges its own, exactly once.
        assert_eq!(
            code.matches("charge_failed_restore(app)").count(),
            1,
            "the restore path must charge the backup's counter exactly once"
        );
        // Neither restore handler may touch the live vault's lockout state.
        for live in ["app.failed_attempts", "app.delay_until"] {
            let restore_half = code
                .split("fn finish_open_backup")
                .nth(1)
                .and_then(|rest| rest.split("fn finish_restore_vault").next())
                .expect("finish_open_backup must still be in this file");
            assert!(
                !restore_half.contains(live),
                "the restore outcome handler writes {live}, which belongs to the live vault"
            );
        }
    }

    /// Every key `handle_shortcuts` consumes, as it appears in [`shortcuts`].
    ///
    /// Read off the source rather than maintained by hand: a binding added
    /// without a help entry, or an entry left behind after its binding went, is
    /// exactly the drift this table exists to prevent.
    fn dispatched_keys() -> Vec<String> {
        let source = include_str!("main_window.rs");
        let body = source
            .split_once("fn handle_shortcuts")
            .expect("handle_shortcuts must exist")
            .1;
        let body = body.split_once("\nfn ").map_or(body, |(head, _)| head);

        let mut keys = Vec::new();
        for call in body.split("consume_physical(").skip(1) {
            let (args, _) = call
                .split_once(')')
                .expect("a consume_physical call is closed");
            let (modifiers, key) = args
                .rsplit_once(',')
                .expect("consume_physical takes a context, modifiers and a key");
            let key = key.trim().trim_start_matches("egui::Key::");
            let shift = modifiers.contains("ctrl_shift");
            keys.push(if shift {
                format!("Ctrl+Shift+{key}")
            } else {
                format!("Ctrl+{key}")
            });
        }
        keys
    }

    /// Renders one frame carrying `event` and reports whether the new-note
    /// dialog opened — i.e. whether Ctrl+N was dispatched.
    fn ctrl_n_fires(event: egui::Event) -> bool {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = crate::app::AppScreen::Main;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![event],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| show(ui, &mut app)));
        app.active_dialog == ActiveDialog::NewNote
    }

    /// 1.2, end to end: Ctrl+N, then Enter with nothing typed. The window stays
    /// open with the inline error and no note is created; Escape then closes
    /// it and clears the error.
    #[test]
    fn a_blank_title_keeps_the_new_note_window_open() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = crate::app::AppScreen::Main;
        app.open_dialog(ActiveDialog::NewNote);
        let frame = |app: &mut crate::app::App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(599.0, 414.0),
                )),
                events,
                ..Default::default()
            };
            let _ = crate::app::settled(ctx.run_ui(input, |ui| show(ui, app)));
        };
        let press = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![]);
        frame(&mut app, vec![press(egui::Key::Enter)]);
        frame(&mut app, vec![]);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::NewNote,
            "the window closed"
        );
        assert_eq!(app.dialog_error, crate::i18n::t().new_note_empty_title);
        assert!(app.vault.as_ref().is_some_and(|v| v.notes.is_empty()));
        frame(&mut app, vec![press(egui::Key::Escape)]);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.dialog_error.is_empty());
    }

    /// One Ctrl-modified key press, as winit reports it: a logical key (what the
    /// active layout produces) and a physical key (the position on the board).
    fn key_event(key: egui::Key, physical_key: Option<egui::Key>) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL,
        }
    }

    /// BUG FIX: shortcuts were dispatched with `consume_key`, whose parameter is
    /// named `logical_key` and which matches the layout-dependent character. On
    /// a Cyrillic layout the physical N position produces `Т`, so Ctrl+N — and
    /// every other binding — silently stopped working, while the help screen
    /// went on claiming they follow physical key positions.
    ///
    /// egui has no `Key` for `Т`, so `Key::Z` stands in for "some other
    /// character": what matters is that it is not `Key::N`.
    #[test]
    fn a_shortcut_fires_on_the_physical_key_whatever_the_layout_produces() {
        assert!(
            ctrl_n_fires(key_event(egui::Key::Z, Some(egui::Key::N))),
            "Ctrl+N did not fire from the physical N position"
        );
        // …and the ordinary Latin-layout case, where the two agree.
        assert!(ctrl_n_fires(key_event(egui::Key::N, Some(egui::Key::N))));
    }

    /// The converse: a layout that produces "n" from some *other* physical key
    /// must not fire the binding on the N position.
    #[test]
    fn a_shortcut_ignores_the_logical_key_it_used_to_match() {
        assert!(
            !ctrl_n_fires(key_event(egui::Key::N, Some(egui::Key::Z))),
            "Ctrl+N fired from the wrong physical position"
        );
        // An event carrying no physical key matches nothing, rather than
        // quietly falling back to the layout-dependent key.
        assert!(!ctrl_n_fires(key_event(egui::Key::N, None)));
    }

    /// A dispatched shortcut is consumed, so it cannot also reach a focused
    /// widget — the property `consume_key` provided and the replacement keeps.
    #[test]
    fn a_dispatched_shortcut_is_consumed() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = crate::app::AppScreen::Main;

        let input = egui::RawInput {
            events: vec![key_event(egui::Key::Z, Some(egui::Key::N))],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            handle_shortcuts(ui.ctx(), &mut app);
            assert_eq!(
                ui.ctx().input(|i| i.events.len()),
                0,
                "the shortcut event was left in the queue"
            );
        }));
    }

    /// Restore moved to Ctrl+Shift+R, so nothing is bound to a bare Ctrl+R.
    #[test]
    fn restore_is_bound_to_ctrl_shift_r_only() {
        let dispatched = dispatched_keys();
        assert!(
            dispatched.contains(&"Ctrl+Shift+R".to_string()),
            "{dispatched:?}"
        );
        assert!(
            !dispatched.contains(&"Ctrl+R".to_string()),
            "{dispatched:?}"
        );
        assert!(shortcuts().iter().any(|(k, _)| *k == "Ctrl+Shift+R"));
        assert!(!shortcuts().iter().any(|(k, _)| *k == "Ctrl+R"));
    }

    /// `matches_logically` ignores an extra Shift, so a plain-Ctrl binding
    /// tested before its Ctrl+Shift sibling would swallow it. Both pairs the
    /// dispatcher could have — B and R — must be ordered Shift-first.
    #[test]
    fn the_shift_bindings_are_tested_before_their_plain_siblings() {
        let dispatched = dispatched_keys();
        for key in ["B", "R"] {
            let shift = dispatched
                .iter()
                .position(|k| k == &format!("Ctrl+Shift+{key}"));
            let plain = dispatched.iter().position(|k| k == &format!("Ctrl+{key}"));
            if let (Some(shift), Some(plain)) = (shift, plain) {
                assert!(
                    shift < plain,
                    "Ctrl+Shift+{key} is tested after Ctrl+{key}, so it can never fire"
                );
            }
        }
    }

    /// The help screen lists every Ctrl binding the dispatcher actually has.
    ///
    /// Ctrl+F is dispatched by `note_list::handle_search_toggle` rather than
    /// here, and Escape is handled per dialog, so both are listed without
    /// appearing in `handle_shortcuts`.
    #[test]
    fn every_dispatched_shortcut_is_documented() {
        let listed: Vec<&str> = shortcuts().iter().map(|(keys, _)| *keys).collect();
        for key in dispatched_keys() {
            assert!(
                listed.contains(&key.as_str()),
                "{key} is dispatched but not in shortcuts(): {listed:?}"
            );
        }
    }

    /// I1: the shortcuts blocked behind a window are exactly the documented
    /// ones but `Ctrl+L` (which always locks) and Escape (the window's way out).
    #[test]
    fn the_shortcuts_blocked_behind_a_window_are_all_but_ctrl_l_and_escape() {
        let blocked: Vec<String> = BLOCKED_BEHIND_A_WINDOW
            .iter()
            .map(|(m, k)| format!("Ctrl+{}{}", if m.shift { "Shift+" } else { "" }, k.name()))
            .collect();
        let expected: Vec<String> = shortcuts()
            .iter()
            .map(|(keys, _)| (*keys).to_owned())
            .filter(|k| k != "Ctrl+L" && k != "Escape")
            .collect();
        assert_eq!(blocked, expected);
    }

    /// …and lists nothing that is not dispatched anywhere.
    /// Handled outside `handle_shortcuts`: the search toggle lives in the note
    /// list, and Escape is a per-dialog cancel.
    const ELSEWHERE: [&str; 2] = ["Ctrl+F", "Escape"];

    #[test]
    fn every_documented_shortcut_is_dispatched() {
        let dispatched = dispatched_keys();
        for (keys, _) in &shortcuts() {
            assert!(
                ELSEWHERE.contains(keys) || dispatched.contains(&(*keys).to_string()),
                "{keys} is documented but nothing dispatches it: {dispatched:?}"
            );
        }
    }

    /// Per-note backup is gone: no binding, no help entry, no command.
    #[test]
    fn there_is_no_per_note_backup_left() {
        assert!(
            !dispatched_keys().contains(&"Ctrl+B".to_string()),
            "Ctrl+B is bound again"
        );
        for (keys, action) in &shortcuts() {
            assert_ne!(*keys, "Ctrl+B");
            assert!(
                !action.to_lowercase().contains("backup note"),
                "{action:?} still describes per-note backup"
            );
        }
    }

    /// Ctrl+Shift+B is the whole-vault backup, and its label has to say so
    /// rather than describing the per-note export it used to be confused with.
    #[test]
    fn the_backup_shortcut_describes_the_whole_vault() {
        let (_, action) = shortcuts()
            .into_iter()
            .find(|(keys, _)| *keys == "Ctrl+Shift+B")
            .expect("Ctrl+Shift+B must be documented");
        let lower = action.to_lowercase();
        assert!(lower.contains("vault"), "{action:?}");
        assert!(!lower.contains("note"), "{action:?}");
    }

    // ── The top bar's own geometry ──────────────────────────────────────────

    /// The two trigger labels, in the order the bar paints them (D2: Info is
    /// gone and Security is called Settings).
    const TOPBAR_LABELS: [&str; 2] = ["Exchange", "Settings"];

    /// The near-black strip itself: the [`theme::TOPBAR_FILL`] rectangle at the
    /// top of the window, which is the bar the user sees — frame margins and
    /// all, not the content box [`TOPBAR_H`] measures.
    fn topbar_strip(shapes: &[egui::epaint::ClippedShape]) -> egui::Rect {
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r) if r.fill == theme::TOPBAR_FILL => Some(r.rect),
                _ => None,
            })
            .max_by(|a, b| a.bottom().total_cmp(&b.bottom()))
            .expect("the top bar's strip was never painted")
    }

    /// One settled frame of the main window, with no pointer anywhere near the
    /// bar — so every trigger is at rest and painted in the lighter font.
    fn topbar_frame(
        ctx: &egui::Context,
        app: &mut crate::app::App,
    ) -> Vec<egui::epaint::ClippedShape> {
        let _ = frame_at(ctx, app, 0.0, Vec::new());
        frame_at(ctx, app, 0.1, Vec::new())
    }

    /// The strip is 27 px, and that is 5 px thinner than the 32 it was.
    ///
    /// Pinned rather than bounded, in both directions: the point of the change
    /// was a specific number of pixels off a specific bar, and a test that only
    /// said "thinner than 32" would pass on a bar with no room left to click.
    /// The freed pixels are not kept by the bar — the window is a fixed
    /// 599 × 414 viewport and the central panel takes whatever the two bars do
    /// not.
    #[test]
    fn the_top_bar_strip_is_five_pixels_thinner_than_it_was() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let strip = topbar_strip(&topbar_frame(&ctx, &mut app));

        assert!(
            (strip.height() - (TOPBAR_H + TOPBAR_MARGIN_Y)).abs() < 0.5,
            "the strip measures {} px, not the TOPBAR_H + TOPBAR_MARGIN_Y it \
             reserves",
            strip.height()
        );
        assert!(
            (strip.height() - 27.0).abs() < 0.5,
            "the strip is {} px tall, not 27. If that is deliberate, update \
             this number and the note on TOPBAR_H together — the comment \
             records how many pixels came off the bar and where they went",
            strip.height()
        );
        assert!(
            (strip.top() - 0.0).abs() < 0.5 && strip.left() <= 0.0,
            "the strip is not flush with the top-left of the window: {strip:?}"
        );
    }

    /// Every label is the same distance from the top edge of the strip as from
    /// the bottom one.
    ///
    /// Measured on the painted text, which is the only thing a user can see.
    /// The bar failed this by 7 px: `ui.horizontal` puts its row at the top of
    /// the space it is given, so a 19 px row in a 26 px content box left the
    /// label 4.5 px below the top edge and 11.5 px above the bottom one. The
    /// fix is [`TRIGGER_H`] being [`TOPBAR_H`], and the reason it holds for all
    /// three labels at once is that they share a font and therefore a galley
    /// height.
    #[test]
    fn the_top_bar_labels_sit_on_the_strips_centre_line() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let shapes = topbar_frame(&ctx, &mut app);
        let strip = topbar_strip(&shapes);

        for label in TOPBAR_LABELS {
            let text = glyph_rect(&shapes, label)
                .unwrap_or_else(|| panic!("the {label} label was never painted"));
            let above = text.top() - strip.top();
            let below = strip.bottom() - text.bottom();
            assert!(
                (above - below).abs() <= 0.5,
                "{label} sits {above} px below the top edge of the strip and \
                 {below} px above the bottom one"
            );
        }
    }

    /// Exchange | Settings are separated by exactly the padding and the item
    /// spacing.
    ///
    /// Between the *painted labels*, not between the hit rectangles: the
    /// rectangles were already even and the gaps were not, because they were
    /// measured with a font the resting label is not painted in. See
    /// [`dropdown_trigger`].
    #[test]
    fn the_gap_between_the_top_bar_labels_is_the_padding_and_the_spacing() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let shapes = topbar_frame(&ctx, &mut app);

        let rects: Vec<egui::Rect> = TOPBAR_LABELS
            .iter()
            .map(|label| {
                glyph_rect(&shapes, label)
                    .unwrap_or_else(|| panic!("the {label} label was never painted"))
            })
            .collect();
        // Painted left to right, in the order the bar lists them.
        assert!(rects[0].right() < rects[1].left());

        let gap = rects[1].left() - rects[0].right();
        let expected = TRIGGER_PAD_X * 2.0 + TRIGGER_GAP_X;
        assert!(
            (gap - expected).abs() < 0.01,
            "the gap measures {gap} px, not the {expected} px the padding and \
             the item spacing come to"
        );
    }

    /// A hovered label is laid out in the heavier cut and still fits inside the
    /// rectangle that was measured from the lighter one.
    ///
    /// This is what the resting measurement owes: the pressed wash is painted
    /// over the hit rectangle, so a label wider than its rectangle would stick
    /// out of its own press feedback. It is tested rather than argued because
    /// the margin depends on two font files.
    #[test]
    fn a_hovered_trigger_label_stays_inside_its_hit_rectangle() {
        // `test_context` installs the application's own faces, which is what
        // the two measurements below have to be made against — and egui builds
        // no font atlas until a frame has run, so one is run first.
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = topbar_frame(&ctx, &mut app);

        // Every language: the triggers are sized from the resting cut of
        // whatever the catalogue says, so the margin is a per-language fact.
        // It used to be checked for the English labels alone (3.5, the audit
        // that found the note-list header's translations overflowing).
        let labels = crate::i18n::Lang::ALL
            .iter()
            .flat_map(|l| [l.catalogue().topbar_exchange, l.catalogue().settings_title]);
        for label in labels {
            let (rest, strong) = ctx.fonts_mut(|f| {
                (
                    f.layout_no_wrap(
                        label.to_owned(),
                        egui::FontId::proportional(TOPBAR_FONT_SIZE),
                        theme::TEXT_ON_DARK,
                    )
                    .size()
                    .x,
                    f.layout_no_wrap(
                        label.to_owned(),
                        egui::FontId::new(
                            TOPBAR_FONT_SIZE,
                            egui::FontFamily::Name(theme::FONT_MEDIUM.into()),
                        ),
                        theme::TEXT_ON_DARK,
                    )
                    .size()
                    .x,
                )
            });
            let rect_w = rest + TRIGGER_PAD_X * 2.0;
            assert!(
                strong <= rect_w,
                "{label} is {strong} px in the medium cut and its hit \
                 rectangle is only {rect_w} px wide"
            );
        }
    }

    // ── The Security and Info triggers ──────────────────────────────────────

    /// Clicks a top-bar trigger by its label and hands back everything the
    /// frame after the click painted.
    ///
    /// Driven the way the user drives it — a click on the label the bar paints —
    /// rather than by reaching into egui's memory or calling
    /// `apply_topbar_action`, so what this reads is what a click actually
    /// produces.
    fn click_topbar(label: &str) -> (crate::app::App, Vec<String>) {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let mut t = 0.0_f64;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let trigger = glyph_rect(&shapes, label)
            .unwrap_or_else(|| panic!("the {label} trigger was not painted"));
        click_at(&ctx, &mut app, trigger, &mut t);
        // Two frames after the click, not one: a window anchored
        // `CENTER_CENTER` is positioned from the size it laid out to, so the
        // frame that first builds it is the frame that measures it. Every other
        // dialog test in the repository settles the same way.
        t += 0.1;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let painted = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(text) if !text.galley.is_empty() => {
                    Some(text.galley.text().to_owned())
                }
                _ => None,
            })
            .collect();
        (app, painted)
    }

    /// One click on **Settings** is the whole panel (D2: the trigger that was
    /// called Security, renamed; the same window).
    ///
    /// Both halves are asserted, because "no menu" is equally true of a bar
    /// that failed to draw: the panel is open on the frame after the click,
    /// **and** every control is painted in it — the Security rows, the help row
    /// that took Info's place, and Vault Info.
    #[test]
    fn the_settings_trigger_opens_the_whole_panel() {
        let (app, painted) = click_topbar("Settings");

        assert_eq!(
            app.active_dialog,
            ActiveDialog::Settings,
            "clicking Settings did not open the panel: {painted:?}"
        );
        let mut rows = vec![
            "Auto-lock timeout:",
            "Backup vault",
            "Restore vault",
            "Master Password",
            crate::i18n::t().vault_info_heading,
        ];
        rows.extend(crate::app::HelpPage::ALL.iter().map(|p| p.label()));
        for row in rows {
            assert!(
                painted.iter().any(|l| l == row),
                "{row:?} is not in the Settings panel: {painted:?}"
            );
        }
        assert!(
            painted.iter().any(|l| l.starts_with("TPM Protection")
                || l == "Enable TPM"
                || l == "Disable TPM"),
            "the TPM row is not in the Settings panel: {painted:?}"
        );
    }

    /// There is no Info trigger, and no top-bar label leads anywhere but
    /// Exchange and Settings (D2).
    #[test]
    fn there_is_no_info_trigger() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let mut t = 0.0_f64;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert!(
            glyph_rect(&shapes, "Info").is_none(),
            "an Info trigger is painted"
        );
        assert!(
            glyph_rect(&shapes, "Security").is_none(),
            "the old name is painted"
        );
        assert!(glyph_rect(&shapes, "Settings").is_some());
    }

    /// The Settings panel's wipe flame is the typed confirmation's door.
    ///
    /// Changed intentionally in pre-release pass A (1.2): the wipe row — the
    /// flame and the word, at the left of the Security entries — is gone. The
    /// control is the flame alone, in the bottom-right corner of the window
    /// below Vault Info. It stays far from the one the user reaches for to
    /// leave, the `\u{2715}` at the top-right: the whole height of the window
    /// is between them.
    ///
    /// The flame is U+1F525 out of a bundled monochrome face, painted as one
    /// run of its own — see `dialogs::wipe_glyph` — so it is found by that run.
    fn wipe_row_text() -> String {
        crate::ui::dialogs::WIPE_GLYPH.to_owned()
    }

    #[test]
    fn the_wipe_flame_is_the_panels_door_to_the_typed_confirmation() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let mut t = 0.0_f64;
        apply_topbar_action(&mut app, TopbarAction::Settings);
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());

        let flame = glyph_rect(&shapes, &wipe_row_text()).expect("the panel painted no flame");
        let panel = crate::app::window_rect(&ctx, "Settings")
            .expect("the Settings panel was never laid out");

        // The bottom-right corner of the panel: right half, bottom quarter.
        assert!(
            flame.center().x > panel.center().x
                && flame.center().y > panel.bottom() - panel.height() / 4.0,
            "the flame at {flame:?} is not in the lower right of the panel at {panel:?}"
        );
        // Below the help row, on the line of Vault Info's last row and to the
        // right of its Vault folder button. Updated on purpose for REL-04: the
        // Screen Capture row took the height the flame used to have below
        // Vault Info, so the flame moved up onto the folder row's free end.
        let help = glyph_rect(&shapes, crate::app::HelpPage::Shortcuts.label())
            .expect("the help row was not painted");
        let folder_text = glyph_rect(&shapes, crate::i18n::t().vault_folder_label)
            .expect("Vault Info was not painted");
        // The button's frame, not only its word: the flame stays clear of it.
        let folder = shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Rect(r)
                    if r.rect.contains(folder_text.center()) && r.rect.height() < 30.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("the Vault folder button painted no frame");
        assert!(
            help.bottom() <= folder.top()
                && (flame.center().y - folder.center().y).abs() <= 2.0
                && folder.right() < flame.left(),
            "the order is not help row, then Vault folder with the flame beside it: {help:?} {folder:?} {flame:?}"
        );
        // The small glyph it always was.
        assert!(
            flame.height() <= 20.0,
            "the flame at {flame:?} is taller than a row"
        );

        click_at(&ctx, &mut app, flame, &mut t);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::WipeConfirm,
            "the panel's wipe flame does not reach the typed confirmation"
        );
    }

    /// Grey at rest, [`theme::DANGER`] under the pointer and while held.
    ///
    /// The note list's `[🗑]` in the same two colours, and the third state is
    /// deliberately the second: a destructive control has nothing to say
    /// between "you are pointing at me" and "you are pressing me".
    #[test]
    fn the_wipe_flame_goes_red_under_the_pointer_and_stays_red_while_held() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let mut t = 0.0_f64;
        apply_topbar_action(&mut app, TopbarAction::Settings);
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let at = glyph_rect(&shapes, &wipe_row_text())
            .expect("the panel painted no flame")
            .center();

        let mut colour_with = |events: Vec<egui::Event>, t: &mut f64| {
            *t += 0.1;
            let shapes = frame_at(&ctx, &mut app, *t, events);
            glyph_color(&shapes, &wipe_row_text()).expect("the flame was not painted")
        };

        assert_eq!(
            colour_with(Vec::new(), &mut t),
            theme::TEXT_DIM,
            "the flame is not grey with the pointer away from it"
        );
        // Two frames with the pointer on it: egui builds its interaction
        // snapshot from the previous frame's rectangles.
        let _ = colour_with(vec![egui::Event::PointerMoved(at)], &mut t);
        assert_eq!(
            colour_with(vec![egui::Event::PointerMoved(at)], &mut t),
            theme::DANGER,
            "the flame did not go red under the pointer"
        );
        assert_eq!(
            colour_with(
                vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::default(),
                    },
                ],
                &mut t,
            ),
            theme::DANGER,
            "the flame changed colour again while it was held"
        );
    }

    /// Every way out of the panic wipe that is not the confirm button leaves
    /// the vault alone.
    ///
    /// SECURITY. There are three of them now — the title bar's `\u{2715}`,
    /// Escape, and `\u{2190} Back` — where there used to be two and a [Cancel]
    /// button, and the only thing in the application that destroys a vault is
    /// `security::wipe::execute_vault_wipe`, reached from the confirm button of
    /// the *second* dialog. This drives all three routes out of **both** steps
    /// and asserts the same three things each time: the vault is still open, the
    /// typed word is forgotten, and the flow is closed — to Settings
    /// for Back, and to the vault for the other two.
    ///
    /// It cannot assert "the file was not overwritten" directly, because
    /// `execute_vault_wipe` ends the process: a route that reached it would take
    /// the test harness with it, which is its own kind of failure signal.
    #[test]
    fn every_way_out_of_the_wipe_leaves_the_vault_alone() {
        use crate::ui::dialogs::Leave;

        #[derive(Debug, Clone, Copy)]
        enum Route {
            Cross,
            Escape,
            Back,
        }

        for first_step in [true, false] {
            let step = || {
                if first_step {
                    ActiveDialog::WipeConfirm
                } else {
                    ActiveDialog::WipeFinalConfirm
                }
            };
            for route in [Route::Cross, Route::Escape, Route::Back] {
                let ctx = crate::app::test_context();
                let mut app = app_with_note(&ctx, "hello", false);
                // Reached from Settings, which is the only door the
                // wipe has, so `\u{2190} Back` is offered.
                app.opened_from_settings = true;
                app.wipe_confirm_input = "WIPE".to_owned();
                app.active_dialog = step();

                let mut t = 0.0_f64;
                let _ = frame_at(&ctx, &mut app, t, Vec::new());
                t += 0.1;
                let shapes = frame_at(&ctx, &mut app, t, Vec::new());

                match route {
                    Route::Escape => {
                        t += 0.1;
                        let _ = frame_at(
                            &ctx,
                            &mut app,
                            t,
                            vec![egui::Event::Key {
                                key: egui::Key::Escape,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: egui::Modifiers::default(),
                            }],
                        );
                    }
                    Route::Back => {
                        let back = glyph_rect(&shapes, "\u{2190} Back")
                            .unwrap_or_else(|| panic!("{:?} painted no Back button", step()));
                        click_at(&ctx, &mut app, back, &mut t);
                    }
                    Route::Cross => {
                        let cross = wipe_cross(&ctx, &shapes, first_step)
                            .unwrap_or_else(|| panic!("{:?} painted no title-bar cross", step()));
                        click_at(&ctx, &mut app, cross, &mut t);
                    }
                }

                assert!(
                    app.vault.is_some(),
                    "{:?} via {route:?} closed the vault",
                    step()
                );
                assert!(
                    app.wipe_confirm_input.is_empty(),
                    "{:?} via {route:?} left the typed word behind: {:?}",
                    step(),
                    app.wipe_confirm_input
                );
                let want = match route {
                    Route::Back => ActiveDialog::Settings,
                    _ => ActiveDialog::None,
                };
                assert_eq!(
                    app.active_dialog,
                    want,
                    "{:?} via {route:?} ended on the wrong screen",
                    step()
                );
            }
        }

        // …and the two outcomes the dialogs can report really are the two the
        // handler branches on, so the match above is exhaustive by type.
        let _ = (Leave::Back, Leave::Cancel);
    }

    /// The title-bar cross of whichever wipe dialog is open.
    ///
    /// egui paints it as two crossing line segments rather than as a glyph —
    /// the same signature `ui::close_button_hover` looks for.
    fn wipe_cross(
        ctx: &egui::Context,
        shapes: &[egui::epaint::ClippedShape],
        first_step: bool,
    ) -> Option<egui::Rect> {
        let title = if first_step {
            "\u{26A0} Panic Wipe"
        } else {
            "\u{26A0} Final Confirmation"
        };
        let window = crate::app::window_rect(ctx, title)?;
        let mut boxes: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::LineSegment { points, .. } => {
                    Some(egui::Rect::from_two_pos(points[0], points[1]))
                }
                _ => None,
            })
            .filter(|r| {
                r.width() > 1.0
                    && (r.width() - r.height()).abs() < 0.5
                    && r.right() > window.center().x
                    && r.bottom() < window.center().y
            })
            .collect();
        boxes.sort_by(|a, b| a.left().total_cmp(&b.left()));
        boxes.first().copied()
    }

    /// The wipe row carries the flame and its label and nothing else: no
    /// `WIPE` and no `Close`, anywhere.
    ///
    /// `WIPE` was a label and `Close` was a label, and both are gone. A test
    /// that only looked for the flame would pass with either of them still
    /// painted beside it.
    #[test]
    fn the_wipe_row_carries_no_wipe_or_close_word() {
        let (_, painted) = click_topbar("Settings");
        for gone in ["WIPE", "Close"] {
            assert!(
                !painted.iter().any(|l| l == gone),
                "the Settings panel still paints {gone:?}: {painted:?}"
            );
        }
    }

    // ── Lock: the bottom bar's padlock ───────────────────────────────────────

    /// Where the padlock was painted on the status bar, and in what colour.
    fn padlock(shapes: &[egui::epaint::ClippedShape]) -> Option<(egui::Rect, Color32)> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == LOCK_GLYPH => Some((
                t.galley.rect.translate(t.pos.to_vec2()),
                t.galley
                    .job
                    .sections
                    .first()
                    .map(|s| s.format.color)
                    .filter(|c| *c != Color32::PLACEHOLDER)
                    .unwrap_or(t.fallback_color),
            )),
            _ => None,
        })
    }

    /// The glyph is on the bar, on the countdown's own line and in front of it.
    ///
    /// It was the countdown string's first character and is now a control of its
    /// own; what must not have changed is where the user sees it.
    #[test]
    fn the_padlock_sits_in_front_of_the_countdown_on_the_status_bar() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());

        let (glyph, _) = padlock(&shapes).expect("the padlock was never painted");
        let countdown = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text().starts_with("auto-lock:") => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("the auto-lock countdown was never painted");

        assert!(
            glyph.right() <= countdown.left() + 0.5,
            "the padlock is not in front of the countdown: {glyph:?} vs {countdown:?}"
        );
        // On the countdown's line, not somewhere else on the bar.
        assert!(
            (glyph.center().y - countdown.center().y).abs() < STATUS_BAR_H / 2.0,
            "the padlock is off the countdown's line: {glyph:?} vs {countdown:?}"
        );
        // Inside the status bar, which is the bottom `STATUS_BAR_OUTER_H` of
        // the window — a glyph painted above it would be over the editor.
        assert!(
            glyph.top() > WIN.y - STATUS_BAR_OUTER_H - 1.0,
            "the padlock is not in the status bar: {glyph:?}"
        );
        // The countdown string no longer carries the glyph itself, or the bar
        // would show two padlocks.
        assert!(
            shapes
                .iter()
                .filter(|clipped| matches!(
                    &clipped.shape,
                    egui::epaint::Shape::Text(t) if t.galley.text().contains(LOCK_GLYPH)
                ))
                .count()
                == 1,
            "the padlock is painted more than once"
        );
    }

    /// Clicking it locks the vault — through the same `cmd_lock_with_save` the
    /// menu item ran and `Ctrl+L` still runs.
    #[test]
    fn the_bottom_bar_padlock_locks_the_vault() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let mut t = 0.0_f64;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let (glyph, _) = padlock(&shapes).expect("the padlock was never painted");

        assert_eq!(app.screen, crate::app::AppScreen::Main);
        click_at(&ctx, &mut app, glyph, &mut t);
        assert_eq!(
            app.screen,
            crate::app::AppScreen::Lock,
            "the padlock did not lock the vault"
        );
        assert!(app.vault.is_none(), "the vault survived the padlock");
    }

    // ── `M-04` / `R-03` option B: the indicator on the bar ───────────────────

    /// A persistent indicator and a timer-based message are both on the bar at
    /// once, on its one line, with the condition first and neither painted
    /// over the other (D10).
    ///
    /// This is where "an addition beside the timer, not a replacement of it"
    /// becomes observable: the toast still arrives, still expires, and does not
    /// displace the indicator. A condition that lasts until something ends it
    /// is read first, at the left; the event after it is the thing that will
    /// be gone in two seconds.
    #[test]
    fn an_indicator_and_a_message_share_the_status_bar() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        app.unsaved_on_disk = true;
        app.set_status("Saved");

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.05, Vec::new());

        let indicator = text_rect(&shapes, crate::app::Indicator::NotSavedToDisk.text())
            .expect("the indicator was never painted");
        let message = text_rect(&shapes, "Saved").expect("the message was never painted");

        // One line (D10): the indicator first, at the left, the message
        // after it, on the same centre line.
        assert!(
            indicator.right() <= message.left(),
            "the indicator at {indicator:?} is not before the message at {message:?}"
        );
        assert!(
            (indicator.center().y - message.center().y).abs() < 0.5,
            "the indicator at {indicator:?} and the message at {message:?} are on two lines"
        );
        // Both inside the bar the window reserves for them.
        assert!(
            indicator.top() > WIN.y - STATUS_BAR_OUTER_H,
            "the indicator at {indicator:?} is drawn outside the status bar"
        );
        assert!(
            message.bottom() <= WIN.y + 0.5,
            "the message at {message:?} is drawn off the bottom of the window"
        );
        // The padlock keeps its place: the indicator takes the message's half
        // of the bar, not the controls'.
        let (glyph, _) = padlock(&shapes).expect("the padlock was never painted");
        assert!(
            indicator.right() <= glyph.left(),
            "the indicator at {indicator:?} runs into the padlock at {glyph:?}"
        );
    }

    /// The indicator survives the message beside it expiring.
    ///
    /// `R-03` option B in one assertion: the toast that used to be the only
    /// signal goes, and the thing that says the work is not on disk stays. The
    /// frames are run through `show`, which is what calls
    /// `App::clear_status_if_expired`, so the expiry is the production one.
    #[test]
    fn the_message_expires_and_the_indicator_stays() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        app.unsaved_on_disk = true;
        app.set_status_for("gone in a moment", 0.01);

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        std::thread::sleep(std::time::Duration::from_millis(30));
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());

        assert!(
            app.status_message.is_empty(),
            "the timer-based message did not expire: {}",
            app.status_message
        );
        assert!(
            text_rect(&shapes, crate::app::Indicator::NotSavedToDisk.text()).is_some(),
            "the indicator went with the message"
        );

        // …and a successful write is what takes it away. `persist_vault` is the
        // only thing that clears the flag in a live session, which is why the
        // indicator reads that flag rather than keeping one of its own.
        app.unsaved_on_disk = false;
        let shapes = frame_at(&ctx, &mut app, 0.2, Vec::new());
        assert!(
            text_rect(&shapes, crate::app::Indicator::NotSavedToDisk.text()).is_none(),
            "the indicator outlived the condition it reports"
        );
    }

    /// Where `text` is painted, if it is painted at all.
    ///
    /// Matches the galley whole rather than by prefix, so an indicator and a
    /// message that happen to start alike cannot be confused for one another.
    fn text_rect(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<egui::Rect> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == text => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
    }

    /// A status message longer than the line does not cover the padlock: it
    /// is ended with `…` on its one line, left of it (D10).
    ///
    /// Every message the application words fits
    /// (`every_status_message_fits_one_line`); this is the one that carries
    /// text it did not write — an operating-system error. The message is given
    /// what is left after the countdown and the padlock have been measured,
    /// never the other way round: a message allowed into the padlock's space
    /// would be painted straight over the one control that locks the vault.
    #[test]
    fn an_over_long_message_leaves_the_padlock_alone() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        // The old secure-delete notice, at its old length: longer than the line.
        app.set_status_for(
            "Note deleted. For complete security, use full-disk encryption \
             (BitLocker on Windows). SSD/NVMe secure wipe cannot be guaranteed \
             without FDE.",
            crate::app::SECURITY_NOTICE_SECS,
        );
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());

        let (glyph, _) = padlock(&shapes).expect("the padlock was never painted");
        let notice: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text().starts_with("Note deleted") => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .collect();
        assert!(!notice.is_empty(), "the notice was never painted");
        for rect in notice {
            assert!(
                rect.right() <= glyph.left(),
                "the notice at {rect:?} runs into the padlock at {glyph:?}"
            );
        }
    }

    /// `B-07` option A: after a backup is created the user is told that the
    /// backups they already have still open under their own secrets — and the
    /// whole notice is on the bar, not clipped off the bottom of it.
    ///
    /// Both halves matter and they are different failures. A sentence nobody
    /// added is the finding; a sentence added to a two-line bar that cannot hold
    /// three lines is the finding with a test beside it, which is worse. The
    /// notice is measured in the state that leaves it least room — with a
    /// persistent indicator above it, since `App::indicator_holds` can be true
    /// at the moment a backup finishes — and every line of it has to be inside
    /// the window and clear of the padlock.
    ///
    /// The needles are the fact rather than the phrasing: that *earlier* backups
    /// are still openable, and that it takes a password **and** a code, because
    /// §16's honest-claims list forbids describing a backup as defended by a
    /// password alone.
    #[test]
    fn the_backup_notice_says_older_backups_still_open_and_all_of_it_fits() {
        // The fact, independent of the wording.
        for needle in ["older ones", "each open", "their own password and code"] {
            assert!(
                crate::i18n::t().backup_created_notice.contains(needle),
                "the backup notice no longer carries `B-07`'s sentence \
                 ({needle:?} is missing): a new backup does not retire the old \
                 ones, and this is the only thing the user sees after one is \
                 written.\n{:?}",
                crate::i18n::t().backup_created_notice
            );
        }

        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        // The tightest state: an indicator takes the first line of the bar, so
        // the notice has the rest of a two-line bar to wrap into.
        app.unsaved_on_disk = true;
        app.set_status_for(
            crate::i18n::t().backup_created_notice,
            crate::app::SECURITY_NOTICE_SECS,
        );

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());

        let (glyph, _) = padlock(&shapes).expect("the padlock was never painted");
        let lines: Vec<(String, egui::Rect)> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text().starts_with("Backup created") => {
                    Some((
                        t.galley.text().to_owned(),
                        t.galley.rect.translate(t.pos.to_vec2()),
                    ))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            lines.len(),
            1,
            "the notice is painted as one wrapped galley; this scan found \
             {} and would be measuring the wrong thing",
            lines.len()
        );
        let (text, rect) = &lines[0];
        assert_eq!(
            text,
            crate::i18n::t().backup_created_notice,
            "the bar is showing something other than the whole notice"
        );
        assert!(
            rect.bottom() <= WIN.y + 0.5,
            "the backup notice at {rect:?} is painted off the bottom of the \
             {WIN:?} window — the sentence `B-07` added does not fit the bar, \
             which has to be solved by shortening it rather than by letting it \
             be clipped"
        );
        assert!(
            rect.top() >= WIN.y - STATUS_BAR_OUTER_H,
            "the backup notice at {rect:?} starts above the status bar"
        );
        assert!(
            rect.right() <= glyph.left(),
            "the backup notice at {rect:?} runs into the padlock at {glyph:?}"
        );
    }

    /// Hovered, it goes to the accent; at rest it is the colour the countdown
    /// beside it is painted in.
    ///
    /// The highlight is the whole of what says the glyph is pressable, so a
    /// glyph identical in both states is the defect this pins.
    #[test]
    fn the_padlock_highlights_in_the_accent_on_hover() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let mut t = 0.0_f64;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let (glyph, rest) = padlock(&shapes).expect("the padlock was never painted");
        assert_eq!(
            rest,
            theme::TEXT_DIM,
            "the padlock is not the countdown's resting colour"
        );

        // Two frames with the pointer over it: egui builds its interaction
        // snapshot from the previous frame's rectangles.
        t += 0.1;
        let _ = frame_at(
            &ctx,
            &mut app,
            t,
            vec![egui::Event::PointerMoved(glyph.center())],
        );
        t += 0.1;
        let shapes = frame_at(
            &ctx,
            &mut app,
            t,
            vec![egui::Event::PointerMoved(glyph.center())],
        );
        let (_, hovered) = padlock(&shapes).expect("the padlock was never painted");
        assert_eq!(
            hovered,
            theme::GOLD,
            "the padlock does not highlight on hover"
        );
        assert_ne!(hovered, rest);
    }

    /// …and nothing pops up over the bar when it does.
    ///
    /// The padlock used to carry "Lock the vault (Ctrl+L)" on hover. It is an
    /// 11 px control at the bottom edge of the window — a pointer crosses it on
    /// the way to somewhere else — so the panel was shown mostly to people who
    /// were not asking for it, over the bar it was explaining. The accent and
    /// the hand cursor are what say the glyph is pressable, and Settings → Features
    /// Wiki is where it is described.
    ///
    /// Read off the source, for the reason
    /// `the_undo_and_redo_tooltips_do_not_depend_on_the_state` reads its own:
    /// egui paints a tooltip only while the pointer *rests* on a widget, so a
    /// frame-driven test would pass on a tooltip that is merely slow to appear.
    #[test]
    fn the_padlock_has_no_tooltip() {
        let source = include_str!("main_window.rs");
        let body = source
            .split_once("fn lock_glyph_button")
            .expect("lock_glyph_button must exist")
            .1;
        let body = body.split_once("\n}").map_or(body, |(head, _)| head);
        assert!(
            !body.contains("on_hover_text"),
            "the padlock has a tooltip again: {body}"
        );
        // The highlight is still what answers the pointer — this test must not
        // be able to pass by the control having lost both.
        assert!(
            body.contains("theme::GOLD"),
            "the padlock no longer highlights in the accent"
        );
    }

    /// Ctrl+L still locks, with the menu item gone.
    #[test]
    fn ctrl_l_still_locks_the_vault() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(
            &ctx,
            &mut app,
            0.1,
            vec![egui::Event::Key {
                key: egui::Key::L,
                physical_key: Some(egui::Key::L),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
        );
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert!(app.vault.is_none());
    }

    /// `BUG-12`: Ctrl+L locks behind a small confirmation as well, the
    /// Incoming Secure Note above all, which shows decrypted text.
    #[test]
    fn ctrl_l_locks_behind_a_small_confirmation() {
        for dialog in [
            ActiveDialog::NewNote,
            ActiveDialog::DeleteConfirm,
            ActiveDialog::SecureImportPreview,
        ] {
            let ctx = crate::app::test_context();
            let mut app = app_with_note(&ctx, "hello", false);
            app.open_dialog(dialog.clone());
            let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
            let _ = frame_at(
                &ctx,
                &mut app,
                0.1,
                vec![egui::Event::Key {
                    key: egui::Key::L,
                    physical_key: Some(egui::Key::L),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::CTRL,
                }],
            );
            assert_eq!(
                app.screen,
                crate::app::AppScreen::Lock,
                "Ctrl+L did not lock behind {dialog:?}"
            );
            assert!(app.vault.is_none(), "{dialog:?}");
        }
    }

    /// `Ctrl+L`'s description must not name a menu item that no longer exists.
    ///
    /// The `docs::` scan over `ARCHITECTURE.md`'s shortcut table compares the
    /// *keys*
    /// and not the actions — deliberately, so a document may say more than a
    /// narrow Info
    /// column can. Nothing therefore holds this string to the interface, which
    /// is exactly how a shortcut comes to be documented at an address the user
    /// cannot go to.
    #[test]
    fn the_lock_shortcut_does_not_name_the_security_menu() {
        let (_, action) = shortcuts()
            .into_iter()
            .find(|(keys, _)| *keys == "Ctrl+L")
            .expect("Ctrl+L must be documented");
        let lower = action.to_lowercase();
        assert!(lower.contains("lock"), "{action:?}");
        assert!(
            !lower.contains("security"),
            "{action:?} still sends the user to the Security menu, which no \
             longer carries Lock"
        );
    }

    /// Ctrl+Shift+B still runs the backup flow, with the menu item gone.
    ///
    /// Behavioural, not a source scan: the key event goes in and the
    /// backup-password dialog is expected to be open on the other side.
    #[test]
    fn ctrl_shift_b_still_opens_the_backup_flow() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(
            &ctx,
            &mut app,
            0.1,
            vec![egui::Event::Key {
                key: egui::Key::B,
                physical_key: Some(egui::Key::B),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            }],
        );
        assert_eq!(
            app.active_dialog,
            ActiveDialog::BackupPassword,
            "Ctrl+Shift+B no longer reaches the backup flow"
        );
    }

    /// Ctrl+Shift+R still runs the restore flow, with the menu item gone: it
    /// asks which backup, and the backup's password window follows the answer.
    #[test]
    fn ctrl_shift_r_still_reaches_the_restore_flow() {
        let dir = crate::platform::redirect_vault_dir("ctrl_shift_r");
        let backup = dir.join("backup.agamemlock");
        let _ = write_backup(&backup);
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        app.opened_from_settings = true;
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(
            &ctx,
            &mut app,
            0.1,
            vec![egui::Event::Key {
                key: egui::Key::R,
                physical_key: Some(egui::Key::R),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL | egui::Modifiers::SHIFT,
            }],
        );
        assert!(
            matches!(
                crate::ui::file_window::asked_for(&app),
                Some(Purpose::Restore)
            ),
            "Ctrl+Shift+R no longer reaches the restore flow"
        );
        assert_eq!(app.active_dialog, ActiveDialog::None);
        crate::ui::file_window::answer_for_test(&mut app, Some(&backup));
        assert_eq!(app.active_dialog, ActiveDialog::RestorePassword);
        assert!(!app.opened_from_settings, "Back would lead to Settings");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        assert!(
            dispatched_keys().contains(&"Ctrl+Shift+R".to_string()),
            "Ctrl+Shift+R left the dispatch table"
        );
    }

    // ── The titlebar's undo button ───────────────────────────────────────────

    const WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

    /// A main-window `App` with one note, optionally open for editing.
    /// `DEC-11`: once [Create backup] has handed the code to the job, the
    /// window stays up as the job's own — the busy label, no code — and Escape
    /// does not close it; it used to close the moment the job started.
    #[test]
    fn the_backup_window_stays_up_while_the_backup_is_written() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "n", false);
        app.open_dialog(ActiveDialog::BackupRecoveryCode);
        app.backup_recovery_code = None;
        app.backup_staged = None;
        // A backup that never reports: the worker's end is kept, never sent on.
        let (_worker, rx) = std::sync::mpsc::channel();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Backup,
            rx,
        ));

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let painted: Vec<String> = shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert_eq!(
            app.active_dialog,
            ActiveDialog::BackupRecoveryCode,
            "the window closed while its backup was being written"
        );
        let busy = crate::jobs::Kind::Backup.busy_label();
        assert!(
            painted.iter().any(|t| t == busy),
            "{busy:?} is not on screen: {painted:?}"
        );

        let _ = frame_at(
            &ctx,
            &mut app,
            0.2,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            app.active_dialog,
            ActiveDialog::BackupRecoveryCode,
            "Escape closed the window behind a running backup"
        );
    }

    /// `DEC-2`: Escape in the Unsaved Changes question is Stay — no switch,
    /// the edit kept, edit mode kept — never Discard.
    #[test]
    fn escape_in_the_unsaved_question_keeps_the_edit() {
        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);
        let mut vault = app.vault.take().unwrap();
        vault.add_note([2u8; 16], "Other", "b", 0).unwrap();
        app.vault = Some(vault);
        let typed = app.edit_buffer.clone();
        assert!(
            !switch_to_note(&mut app, [2u8; 16]),
            "the question was not asked"
        );
        // An `egui::Window` lays itself out invisibly on its first frame.
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let _ = frame_at(
            &ctx,
            &mut app,
            0.2,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "Escape did not answer"
        );
        assert_eq!(
            app.selected_note_id,
            Some([1u8; 16]),
            "Escape switched notes"
        );
        assert!(app.edit_mode, "Escape left edit mode");
        assert_eq!(app.edit_buffer, typed, "Escape discarded the edit");
    }

    /// `DEC-1`: a restore over unsaved edits is refused before the file picker,
    /// as a backup is, and nothing the editor holds is touched.
    #[test]
    fn a_restore_with_unsaved_changes_is_refused() {
        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);
        let typed = app.edit_buffer.clone();
        cmd_restore(&mut app);
        assert_eq!(app.status_message, t().status_unsaved_before_restore);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.edit_mode);
        assert_eq!(app.edit_buffer, typed);
    }

    /// `BUG-21`: importing an `.agasec` note while the open note has unsaved
    /// edits asks the Unsaved Changes question, and the question stays up.
    #[test]
    fn an_import_over_unsaved_edits_keeps_the_unsaved_question_up() {
        let ctx = crate::app::test_context();
        let mut app = app_with_an_unsaved_edit(&ctx);
        app.vault_uuid = Some([4u8; 16]);
        app.secure_import_note = Some(crate::notes::model::Note {
            id: [8u8; 16],
            title: "Incoming".to_owned(),
            content: "from a contact".to_owned(),
            created_at: 0,
            modified_at: 0,
            section: None,
        });
        app.open_dialog(ActiveDialog::SecureImportPreview);
        // An `egui::Window` lays itself out invisibly on its first frame.
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let import = shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(shape)
                    if shape.galley.text() == crate::i18n::t().incoming_import =>
                {
                    Some(shape.galley.rect.translate(shape.pos.to_vec2()).center())
                }
                _ => None,
            })
            .expect("the preview painted no Import button");
        let button = |pressed| egui::Event::PointerButton {
            pos: import,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = frame_at(
            &ctx,
            &mut app,
            0.2,
            vec![egui::Event::PointerMoved(import), button(true)],
        );
        let _ = frame_at(&ctx, &mut app, 0.3, vec![button(false)]);

        assert!(
            matches!(
                app.active_dialog,
                ActiveDialog::UnsavedChangesConfirm { .. }
            ),
            "the unsaved-changes question did not stay up: {:?}",
            app.active_dialog
        );
    }

    /// `BUG-20`: Escape that closes a window closes only the window; an
    /// active search stays as it was, as it does when the `✕` closes it.
    #[test]
    fn escape_closing_a_window_leaves_the_search_alone() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "n", false);
        app.search_visible = true;
        app.search_query = "bank".to_owned();
        app.open_dialog(ActiveDialog::Settings);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(
            &ctx,
            &mut app,
            0.1,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "Escape did not close Settings"
        );
        assert!(app.search_visible, "the same Escape closed the search too");
        assert_eq!(app.search_query, "bank");
    }

    /// `BUG-18`: a file Restore refuses, picked from the lock screen, says so
    /// on the lock screen's own error line — it has no status line.
    #[test]
    fn a_restore_refused_on_the_lock_screen_is_said_there() {
        let dir = crate::platform::redirect_vault_dir("bug18_restore_refusal");
        let not_a_vault = dir.parent().unwrap().join("holiday.agamemlock");
        std::fs::write(&not_a_vault, b"not a vault at all").unwrap();
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.screen = crate::app::AppScreen::Lock;
        app.lock_error.clear();

        begin_restore_from(&mut app, &not_a_vault);

        assert_eq!(app.lock_error, t().status_malformed_file);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// `BUG-17`: a backup that fails while another window is open does not
    /// replace that window, and so does not wipe what was typed into it.
    #[test]
    fn a_failed_backup_does_not_replace_the_window_that_is_open() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "n", false);
        app.open_dialog(ActiveDialog::SectionNames);
        app.section_names_buf[0] = "Half-typed".to_owned();

        finish_backup(&mut app, Err("the USB stick was pulled".to_owned()));

        assert_eq!(app.active_dialog, ActiveDialog::SectionNames);
        assert_eq!(
            app.section_names_buf[0], "Half-typed",
            "the open window was wiped"
        );
        assert!(
            app.status_message.contains("the USB stick was pulled"),
            "the failure was not reported: {:?}",
            app.status_message
        );

        // With nothing open, the backup window comes back with the error, as before.
        app.close_dialog();
        finish_backup(&mut app, Err("disk full".to_owned()));
        assert_eq!(app.active_dialog, ActiveDialog::BackupPassword);
        assert!(app.backup_pw_error.contains("disk full"));
    }

    /// `BUG-16`: a failed Enable TPM comes back on the password step, with its
    /// error, not on the explanation, which draws none.
    #[test]
    fn a_failed_enable_tpm_shows_its_error_on_the_password_step() {
        crate::platform::redirect_vault_dir("bug16_enable_tpm_error");
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "n", false);
        app.open_dialog(ActiveDialog::EnableTpm);
        app.dialog_step = crate::ui::dialogs::ENABLE_TPM_STEPS - 1;

        finish_enable_tpm(&mut app, Err(crate::vault::error::UnlockFailure::Auth));

        assert_eq!(app.active_dialog, ActiveDialog::EnableTpm);
        assert_eq!(
            app.dialog_step,
            crate::ui::dialogs::ENABLE_TPM_STEPS - 1,
            "the failure went back to the explanation, which shows no error"
        );
        assert!(!app.tpm_dialog_error.is_empty());
        let painted: Vec<String> = frame_at(&ctx, &mut app, 0.0, Vec::new())
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        let first_line = app.tpm_dialog_error.lines().next().unwrap_or("").to_owned();
        let head: String = first_line.chars().take(12).collect();
        assert!(
            painted.iter().any(|t| t.contains(&head)),
            "the error is not on screen: {:?} not in {painted:?}",
            app.tpm_dialog_error
        );
    }

    /// `BUG-11`: the delete prompt deletes the note it was asked about or
    /// nothing. Selecting another note, or opening the note for editing, while
    /// it is up closes it, so [Delete] can no longer be retargeted.
    #[test]
    fn the_delete_prompt_goes_with_the_note_it_was_asked_about() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Asked about", "a", 0).unwrap();
        vault.add_note([2u8; 16], "Clicked next", "b", 0).unwrap();
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;

        // Another note selected behind the prompt.
        select_note_now(&mut app, [1u8; 16]);
        cmd_delete_prompt(&mut app);
        assert_eq!(app.active_dialog, ActiveDialog::DeleteConfirm);
        assert!(switch_to_note(&mut app, [2u8; 16]));
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "the prompt stayed up for a note it was not asked about"
        );

        // [Edit] pressed behind the prompt.
        cmd_delete_prompt(&mut app);
        cmd_edit(&mut app);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "the prompt stayed up over unsaved edits"
        );
        assert_eq!(app.vault.as_ref().unwrap().notes.len(), 2, "a note went");
    }

    fn app_with_note(ctx: &egui::Context, content: &str, edit_mode: bool) -> crate::app::App {
        let mut app = crate::app::App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", content, 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        if edit_mode {
            cmd_edit(&mut app);
        }
        app
    }

    /// Runs one frame at `time` seconds and returns everything it painted.
    fn frame_at(
        ctx: &egui::Context,
        app: &mut crate::app::App,
        time: f64,
        events: Vec<egui::Event>,
    ) -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            time: Some(time),
            events,
            ..Default::default()
        };
        crate::app::settled(ctx.run_ui(input, |ui| show(ui, app))).shapes
    }

    /// Where the undo glyph is painted, if it is painted at all.
    fn undo_glyph_rect(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::Rect> {
        glyph_rect(shapes, UNDO_GLYPH)
    }

    /// Where the redo glyph is painted, if it is painted at all.
    fn redo_glyph_rect(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::Rect> {
        glyph_rect(shapes, REDO_GLYPH)
    }

    /// Where `glyph` is painted, if it is painted at all.
    fn glyph_rect(shapes: &[egui::epaint::ClippedShape], glyph: &str) -> Option<egui::Rect> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == glyph => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
    }

    /// Clicks the centre of `rect`, over three frames: one to settle, then a
    /// press and a release, which is what egui counts as a click.
    ///
    /// The settling frame is not padding. egui builds its interaction snapshot at
    /// the *start* of a frame from the widget rectangles the **previous** frame
    /// registered, so whether a press lands on a widget is decided by the
    /// `Sense` that widget was allocated with one frame earlier. A control that
    /// has only just become enabled — Redo, the instant an Undo gives it
    /// something to put back — was still `Sense::hover` in the frame the snapshot
    /// is built from, so a press arriving immediately is not captured.
    ///
    /// That is a real one-frame latency and it is left alone: in the application
    /// it is one frame at 60 Hz, and a user cannot press a button in the same
    /// frame it lights up, because they have to see it light up first. What it
    /// means for a test is that the frame in which the new state is painted has to
    /// happen before the press, which is what this frame is.
    fn click_at(ctx: &egui::Context, app: &mut crate::app::App, rect: egui::Rect, t: &mut f64) {
        let pos = rect.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        *t += 0.1;
        let _ = frame_at(ctx, app, *t, vec![egui::Event::PointerMoved(pos)]);
        *t += 0.1;
        let _ = frame_at(
            ctx,
            app,
            *t,
            vec![egui::Event::PointerMoved(pos), button(true)],
        );
        *t += 0.1;
        let _ = frame_at(ctx, app, *t, vec![button(false)]);
    }

    // ── The titlebar's tag ───────────────────────────────────────────────────

    /// A main-window `App` whose one note has a real timestamp (so the stamp is
    /// drawn and the tag has something to sit beside) and, optionally, a tag.
    fn app_with_tagged_note(
        ctx: &egui::Context,
        section: Option<crate::notes::model::Section>,
        edit_mode: bool,
    ) -> crate::app::App {
        let mut app = app_with_note(ctx, "hello", false);
        let vault = app.vault.as_mut().unwrap();
        vault.notes[0].modified_at = 1_700_000_000;
        vault.notes[0].section = section;
        if edit_mode {
            cmd_edit(&mut app);
        }
        app
    }

    /// Every text shape painted in the titlebar's row, as (text, rect, colour,
    /// font size).
    fn titlebar_texts(
        shapes: &[egui::epaint::ClippedShape],
    ) -> Vec<(String, egui::Rect, Color32, f32)> {
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    let size = t
                        .galley
                        .job
                        .sections
                        .first()
                        .map_or(0.0, |s| s.format.font_id.size);
                    (rect.left() > LEFT_PANEL_W
                        && rect.bottom() <= TOPBAR_H + TITLEBAR_H + TITLEBAR_SLACK
                        && rect.top() >= TOPBAR_H)
                        .then(|| (t.galley.text().to_owned(), rect, t.fallback_color, size))
                }
                _ => None,
            })
            .collect()
    }

    fn settled_titlebar(
        app: &mut crate::app::App,
        ctx: &egui::Context,
    ) -> Vec<(String, egui::Rect, Color32, f32)> {
        let _ = frame_at(ctx, app, 0.0, Vec::new());
        titlebar_texts(&frame_at(ctx, app, 0.1, Vec::new()))
    }

    /// Read mode with no tag draws nothing at all: no `#`, no affordance, and
    /// the title and stamp exactly where an untagged note has always had them.
    #[test]
    fn read_mode_with_no_tag_draws_no_tag() {
        let ctx = crate::app::test_context();
        let mut app = app_with_tagged_note(&ctx, None, false);
        let texts = settled_titlebar(&mut app, &ctx);
        assert!(
            texts
                .iter()
                .all(|(t, ..)| !t.starts_with('#') && t != crate::i18n::t().section_add_label),
            "a tag slot is drawn for an untagged note in read mode: {texts:?}"
        );
        assert!(texts.iter().any(|(t, ..)| t == "Note"), "{texts:?}");
    }

    /// Read mode with a tag: `#` and the name, in the tag's colour, at the
    /// title's size — not the stamp's — immediately left of the stamp.
    #[test]
    fn read_mode_shows_the_tag_beside_the_stamp_at_the_titles_size() {
        use crate::notes::model::Section;
        let ctx = crate::app::test_context();
        let mut app = app_with_tagged_note(&ctx, Some(Section::Blue), false);
        let texts = settled_titlebar(&mut app, &ctx);
        let (_, tag, colour, size) = texts
            .iter()
            .find(|(t, ..)| t == "#Battle")
            .unwrap_or_else(|| panic!("no #Battle in the titlebar: {texts:?}"))
            .clone();
        assert_eq!(colour, theme::section_color(Section::Blue));
        assert!((size - TITLEBAR_TITLE_FONT).abs() < f32::EPSILON, "{size}");
        assert!(size > TITLEBAR_STAMP_FONT);

        let stamp = texts
            .iter()
            .find(|(t, ..)| t.contains('/') && t.contains(':'))
            .map(|(_, r, ..)| *r)
            .expect("the stamp is drawn");
        assert!(tag.right() <= stamp.left(), "{tag:?} overlaps {stamp:?}");
        assert!(
            stamp.left() - tag.right() < 2.0 * SECTION_TAG_PAD_X + 6.0,
            "the tag is not immediately left of the stamp: {tag:?} / {stamp:?}"
        );
        let title = texts.iter().find(|(t, ..)| t == "Note").unwrap().1;
        assert!(title.right() < tag.left());
    }

    /// Edit mode offers a tag to a note with none, and shows the tag of one
    /// that has it — the same `#Name` read mode shows.
    #[test]
    fn edit_mode_offers_a_tag_and_shows_the_one_set() {
        use crate::notes::model::Section;
        let ctx = crate::app::test_context();
        let mut app = app_with_tagged_note(&ctx, None, true);
        let texts = settled_titlebar(&mut app, &ctx);
        assert!(
            texts
                .iter()
                .any(|(t, ..)| t == crate::i18n::t().section_add_label),
            "no affordance to add a tag in edit mode: {texts:?}"
        );

        let ctx = crate::app::test_context();
        let mut app = app_with_tagged_note(&ctx, Some(Section::Violet), true);
        let texts = settled_titlebar(&mut app, &ctx);
        let found = texts.iter().find(|(t, ..)| t == "#Vain").expect("#Vain");
        assert_eq!(found.2, theme::section_color(Section::Violet));
        assert!(texts
            .iter()
            .all(|(t, ..)| t != crate::i18n::t().section_add_label));
    }

    /// One click opens the menu; one click on a tag stages it; and with a tag
    /// set the same two clicks take it away. Nothing reaches the note until
    /// Save.
    #[test]
    fn the_tag_is_picked_changed_and_removed_in_two_clicks_each() {
        use crate::notes::model::Section;
        let ctx = crate::app::test_context();
        let mut app = app_with_tagged_note(&ctx, None, true);
        let mut t = 0.0;

        let find = |shapes: &[egui::epaint::ClippedShape], text: &str| {
            shapes.iter().find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(s) if s.galley.text() == text => {
                    Some(s.galley.rect.translate(s.pos.to_vec2()))
                }
                _ => None,
            })
        };

        // Add.
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let add = find(&shapes, crate::i18n::t().section_add_label).expect("+ Tag");
        click_at(&ctx, &mut app, add, &mut t);
        t += 0.1;
        let menu = frame_at(&ctx, &mut app, t, Vec::new());
        for name in [
            "#Richard", "#Of", "#York", "#Gave", "#Battle", "#In", "#Vain",
        ] {
            assert!(find(&menu, name).is_some(), "{name} is not in the menu");
        }
        assert!(find(&menu, "No tag").is_none(), "nothing to remove yet");
        click_at(&ctx, &mut app, find(&menu, "#Gave").unwrap(), &mut t);
        assert_eq!(app.edit_section, Some(Section::Green));
        assert_eq!(app.selected_note_section(), None, "picking wrote the note");
        assert!(app.has_unsaved_changes());

        // Change.
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        click_at(
            &ctx,
            &mut app,
            find(&shapes, "#Gave").expect("#Gave"),
            &mut t,
        );
        t += 0.1;
        let menu = frame_at(&ctx, &mut app, t, Vec::new());
        click_at(&ctx, &mut app, find(&menu, "#In").unwrap(), &mut t);
        assert_eq!(app.edit_section, Some(Section::Indigo));

        // Remove.
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        click_at(&ctx, &mut app, find(&shapes, "#In").expect("#In"), &mut t);
        t += 0.1;
        let menu = frame_at(&ctx, &mut app, t, Vec::new());
        click_at(
            &ctx,
            &mut app,
            find(&menu, "No tag").expect("No tag"),
            &mut t,
        );
        assert_eq!(app.edit_section, None);
        assert!(!app.has_unsaved_changes(), "back where the note is");
    }

    /// The widest tag a name can make fits between the title editor (with its
    /// undo and redo) and the stamp, without moving the editor down.
    #[test]
    fn the_tag_indicator_fits_beside_the_title_editor() {
        use crate::notes::model::{Section, SECTION_COUNT};
        let ctx = crate::app::test_context();
        let mut app = app_with_tagged_note(&ctx, Some(Section::Red), false);
        let mut names: [String; SECTION_COUNT] = Default::default();
        names[0] = "W".repeat(crate::notes::model::MAX_SECTION_NAME_LEN);
        app.vault
            .as_mut()
            .unwrap()
            .rename_sections(&names, 1)
            .unwrap();
        cmd_edit(&mut app);

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let texts = titlebar_texts(&shapes);
        let tag = texts
            .iter()
            .find(|(t, ..)| t.starts_with("#W"))
            .map(|(_, r, ..)| *r)
            .expect("the tag is drawn");
        let stamp = texts
            .iter()
            .find(|(t, ..)| t.contains('/') && t.contains(':'))
            .map(|(_, r, ..)| *r)
            .expect("the stamp is drawn");
        let redo = redo_glyph_rect(&shapes).expect("redo");
        assert!(
            tag.width() <= SECTION_TAG_MAX_W,
            "{tag:?} is wider than its cap"
        );
        assert!(
            redo.right() < tag.left(),
            "the tag overlaps the redo button"
        );
        assert!(tag.right() <= stamp.left(), "the tag overlaps the stamp");
        assert!(stamp.right() <= WIN.x, "the stamp is pushed off the window");
    }

    /// The button exists only while the note is open for editing: in view mode
    /// nothing a keystroke does reaches the note, so there is nothing to undo.
    #[test]
    fn the_undo_button_appears_only_in_edit_mode() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        assert!(
            undo_glyph_rect(&shapes).is_none(),
            "the undo button is painted in view mode"
        );

        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        assert!(
            undo_glyph_rect(&shapes).is_some(),
            "the undo button is missing in edit mode"
        );
    }

    /// It sits inside the titlebar without growing it: the bar is 20 px in a
    /// 414 px window, and every pixel it takes comes off the editor.
    #[test]
    fn the_undo_button_fits_the_titlebar() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let glyph = undo_glyph_rect(&shapes).expect("the undo button was never painted");

        // Inside the editor panel, on the titlebar's own row.
        assert!(glyph.left() > LEFT_PANEL_W, "{glyph:?} is in the note list");
        assert!(
            glyph.bottom() <= TOPBAR_H + TITLEBAR_H + TITLEBAR_SLACK,
            "{glyph:?} hangs below the titlebar"
        );
        // …and the note body starts where it starts without the button, i.e.
        // the bar did not grow to hold it. Measured against view mode rather
        // than against a constant: the question is whether *this* control cost
        // the editor any height, not where the editor happens to begin.
        let body_y = |shapes: &[egui::epaint::ClippedShape]| {
            shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == "hello" => Some(t.pos.y),
                    _ => None,
                })
                .expect("the editor painted no note content")
        };
        let editing = body_y(&shapes);

        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let viewing = body_y(&frame_at(&ctx, &mut app, 0.1, Vec::new()));
        assert!(
            (editing - viewing).abs() < 1.0,
            "the note body moved from y = {viewing} to y = {editing} when the \
             undo button appeared"
        );
    }

    /// How far past the titlebar's own height its contents may reach: the bar
    /// carries 2 px margins and a separator under it.
    const TITLEBAR_SLACK: f32 = 14.0;

    /// Clicking it takes back the last change, exactly as Ctrl+Z does.
    ///
    /// egui's undo history is time-based — it commits a new undo point once the
    /// buffer has been unchanged for a second — so the frames below carry an
    /// explicit clock rather than relying on how long the test happens to take.
    #[test]
    fn clicking_undo_takes_back_the_last_change() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);

        // Settle, then let the starting text become an undo point.
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());
        ctx.memory_mut(|m| m.request_focus(crate::ui::note_editor::editor_id_for_test(&app)));
        let _ = frame_at(&ctx, &mut app, 1.0, Vec::new());
        let _ = frame_at(&ctx, &mut app, 2.5, Vec::new());

        // Type into the note, and let *that* settle too.
        let _ = frame_at(&ctx, &mut app, 3.0, vec![egui::Event::Text("!".to_owned())]);
        assert_eq!(app.edit_buffer, "hello!", "the keystroke never landed");
        let shapes = frame_at(&ctx, &mut app, 5.0, Vec::new());

        // Click the undo button.
        let glyph = undo_glyph_rect(&shapes).expect("the undo button was never painted");
        let pos = glyph.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = frame_at(
            &ctx,
            &mut app,
            5.1,
            vec![egui::Event::PointerMoved(pos), button(true)],
        );
        let _ = frame_at(&ctx, &mut app, 5.2, vec![button(false)]);

        assert_eq!(
            app.edit_buffer, "hello",
            "the undo button did not take back the keystroke"
        );
    }

    /// One click, one undo granule — exactly what one Ctrl+Z does.
    ///
    /// egui's undoer is time-based: it commits an undo point once the buffer has
    /// been unchanged for a second. Three edits separated by more than that are
    /// three granules, and one click must step back exactly one of them. The
    /// frames below carry an explicit clock so the granules are deterministic
    /// rather than a function of how fast the test runs.
    #[test]
    fn one_click_undoes_exactly_one_step() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let editor = crate::ui::note_editor::editor_id_for_test(&app);

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor));
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());

        // Three edits, each left stable long enough to become its own granule.
        let mut t = 2.0;
        for ch in ["b", "c"] {
            let _ = frame_at(&ctx, &mut app, t, vec![egui::Event::Text(ch.to_owned())]);
            t += 2.0;
            let _ = frame_at(&ctx, &mut app, t, Vec::new());
            t += 2.0;
        }
        assert_eq!(app.edit_buffer, "abc", "the keystrokes never landed");

        // One click on the undo button.
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let glyph = undo_glyph_rect(&shapes).expect("the undo button was never painted");
        let pos = glyph.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        t += 0.1;
        let _ = frame_at(
            &ctx,
            &mut app,
            t,
            vec![egui::Event::PointerMoved(pos), button(true)],
        );
        t += 0.1;
        let _ = frame_at(&ctx, &mut app, t, vec![button(false)]);

        assert_eq!(
            app.edit_buffer, "ab",
            "one click did not step back exactly one granule"
        );
    }

    /// …and a second click does nothing at all: the history is one level deep.
    ///
    /// This used to assert the opposite — that a second click stepped back one
    /// more — because the editor drove egui's `TextEdit` undoer, which keeps a
    /// hundred. One granule in each direction and no more is the contract now;
    /// see `note_editor::EditHistory` for why egui's undoer cannot be
    /// configured into that shape and had to be replaced rather than tuned.
    #[test]
    fn a_second_click_undoes_nothing_further() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let editor = crate::ui::note_editor::editor_id_for_test(&app);

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor));
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());

        let mut t = 2.0;
        for ch in ["b", "c"] {
            let _ = frame_at(&ctx, &mut app, t, vec![egui::Event::Text(ch.to_owned())]);
            t += 2.0;
            let _ = frame_at(&ctx, &mut app, t, Vec::new());
            t += 2.0;
        }
        assert_eq!(app.edit_buffer, "abc");

        let click = |app: &mut crate::app::App, t: &mut f64| {
            let shapes = frame_at(&ctx, app, *t, Vec::new());
            let pos = undo_glyph_rect(&shapes)
                .expect("the undo button was never painted")
                .center();
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            *t += 0.1;
            let _ = frame_at(
                &ctx,
                app,
                *t,
                vec![egui::Event::PointerMoved(pos), button(true)],
            );
            *t += 0.1;
            let _ = frame_at(&ctx, app, *t, vec![button(false)]);
        };

        click(&mut app, &mut t);
        assert_eq!(app.edit_buffer, "ab", "the first click undid nothing");
        assert!(
            !app.edit_history.can_undo(),
            "there is still something to undo after one step"
        );

        click(&mut app, &mut t);
        assert_eq!(
            app.edit_buffer, "ab",
            "a second click reached a second level of history"
        );
        // …and a third, in case the second merely found the stack empty for a
        // frame and the observer then refilled it from the step it had just
        // taken.
        click(&mut app, &mut t);
        assert_eq!(
            app.edit_buffer, "ab",
            "the history refilled itself from its own undo"
        );
    }

    /// Redo is one level too, and undo/redo can be alternated over that one
    /// action indefinitely without either becoming a way into a second.
    #[test]
    fn redo_is_one_level_and_alternates_with_undo() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let editor = crate::ui::note_editor::editor_id_for_test(&app);

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor));
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());

        let mut t = 2.0;
        for ch in ["b", "c"] {
            let _ = frame_at(&ctx, &mut app, t, vec![egui::Event::Text(ch.to_owned())]);
            t += 2.0;
            let _ = frame_at(&ctx, &mut app, t, Vec::new());
            t += 2.0;
        }
        assert_eq!(app.edit_buffer, "abc");

        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let undo = undo_glyph_rect(&shapes).expect("the undo button was never painted");
        let redo = redo_glyph_rect(&shapes).expect("the redo button was never painted");

        // Back and forth over the same one action, three times each way.
        for round in 0..3 {
            click_at(&ctx, &mut app, undo, &mut t);
            assert_eq!(app.edit_buffer, "ab", "round {round}: undo");
            click_at(&ctx, &mut app, redo, &mut t);
            assert_eq!(app.edit_buffer, "abc", "round {round}: redo");
        }

        // A second redo with nothing forward of here does nothing.
        click_at(&ctx, &mut app, redo, &mut t);
        assert_eq!(
            app.edit_buffer, "abc",
            "a second redo reached a second level of history"
        );
        assert!(
            !app.edit_history.can_redo(),
            "there is still something to redo after stepping forward"
        );
    }

    // ── The note titlebar's rule ─────────────────────────────────────────────

    /// The 1 px rule is flush against the bottom of the grey titlebar, with no
    /// row of background between them.
    ///
    /// Asserted on the two painted rectangles' own coordinates rather than on a
    /// constant: the bug was a gap the layout produced, not a number anybody
    /// wrote down, and a constant could be made to agree with a gap that is still
    /// there.
    ///
    /// The grey frame is the only `theme::PANEL_LEFT` rectangle inside the editor
    /// panel — the left panel is the same fill, which is why the search is bounded
    /// to `x > LEFT_PANEL_W` — and the rule is the only `SEPARATOR`-filled
    /// rectangle 1 px tall that starts at its bottom edge.
    #[test]
    fn the_note_titlebar_rule_is_flush_against_the_bar() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "the note body", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());

        let bar = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if r.fill == theme::PANEL_LEFT && r.rect.left() > LEFT_PANEL_W =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("the grey titlebar frame was never painted");

        let rule = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if r.fill == SEPARATOR
                        && (r.rect.height() - 1.0).abs() < 0.01
                        && r.rect.left() > LEFT_PANEL_W
                        && r.rect.top() >= bar.bottom() - 0.5 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("the rule under the note titlebar was never painted");

        // Flush: the rule starts where the bar ends, to within a pixel of
        // rounding, and there is no band of anything between them.
        assert!(
            (rule.top() - bar.bottom()).abs() < 0.5,
            "there is a {} px gap between the titlebar (ending at {}) and the \
             rule (starting at {})",
            rule.top() - bar.bottom(),
            bar.bottom(),
            rule.top()
        );
        // …and it spans the panel, so it reads as the bar's own bottom edge
        // rather than as a stripe under part of it.
        assert!(
            (rule.width() - bar.width()).abs() < 1.0,
            "the rule is {} px wide and the bar {}",
            rule.width(),
            bar.width()
        );
    }

    /// The note body did not move down, and it moved *up* by exactly the spacing
    /// the old `Separator` was carrying above itself.
    ///
    /// Recorded as a number because the phase asks what moved and by how much: 3 px
    /// (egui's default `item_spacing.y`), the whole of the white band that used to
    /// sit between the grey bar and the rule. Nothing below the rule changed — the
    /// editor frame keeps its own 3 px top margin and the spacing under the rule —
    /// so the editor and everything after it come up by that 3 px and no more.
    #[test]
    fn the_rule_gave_its_spacing_to_the_editor() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "the note body", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());

        let rule = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if r.fill == SEPARATOR
                        && (r.rect.height() - 1.0).abs() < 0.01
                        && r.rect.left() > LEFT_PANEL_W =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("the rule was never painted");
        let body = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == "the note body" => Some(t.pos.y),
                _ => None,
            })
            .expect("the editor painted no note content");

        // The body starts under the rule by the editor frame's own 3 px top
        // margin and nothing else: the two 3 px item-spacing gaps that used to
        // sit either side of the `Separator` are both gone, one closed against
        // the bar and one absorbed into the rule's own trailing advance.
        let below = body - rule.bottom();
        assert!(
            (below - EDITOR_TOP_MARGIN_PX).abs() < 0.5,
            "the note body starts {below} px under the rule, not the editor \
             frame's {EDITOR_TOP_MARGIN_PX} px margin"
        );
        // …and the absolute position is recorded, so the number this phase
        // reports is pinned rather than recomputed from an impression. The rule
        // itself came up 3 px — the gap that used to sit above it — and the body
        // 5: that gap, plus the second one below the rule, less the 1 px the rule
        // now occupies instead of being a zero-height `Separator`.
        assert!(
            (body - NOTE_BODY_TOP_PX).abs() < 0.5,
            "the note body is at y = {body}, not the recorded {NOTE_BODY_TOP_PX}. \
             If that is deliberate, update the constant — it is what says the \
             editor did not move."
        );
    }

    /// Where the first line of the note is painted, in a 599 × 414 window with a
    /// note selected and not open for editing.
    ///
    /// It was 61 px while the rule was a `Separator` carrying 3 px of item spacing
    /// on each side. Flush against the bar, and with the rule's own trailing
    /// advance no longer spending the second gap, it became 56.
    ///
    /// **51 now**, and none of the five pixels came off anything in the editor:
    /// the top bar's strip went from 32 px to 27 ([`TOPBAR_H`]), so everything
    /// under it starts five pixels higher. That is the whole of the change this
    /// number records — the gap between the rule and the body, which is what the
    /// first half of the test measures, is untouched.
    const NOTE_BODY_TOP_PX: f32 = 51.0;

    /// The editor frame's own top inner margin — the white above the first line
    /// of the note, which this change deliberately kept.
    const EDITOR_TOP_MARGIN_PX: f32 = 3.0;

    // ── Undo / Redo: the disabled state ──────────────────────────────────────

    /// The colour `glyph` was actually painted in, if it was painted.
    ///
    /// `RichText::color` bakes the colour into the galley's sections and leaves
    /// `fallback_color` holding whatever the surrounding `Ui` would have used;
    /// these two buttons paint through `Painter::text`, which puts the colour in
    /// the section. Both are read, so this reports the right answer either way.
    fn glyph_color(shapes: &[egui::epaint::ClippedShape], glyph: &str) -> Option<Color32> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == glyph => Some(
                t.galley
                    .job
                    .sections
                    .first()
                    .map(|s| s.format.color)
                    .filter(|c| *c != Color32::PLACEHOLDER)
                    .unwrap_or(t.fallback_color),
            ),
            _ => None,
        })
    }

    /// Whether each of the two buttons is painted enabled, read off the frame.
    ///
    /// The whole point of this phase is that the state is *visible*, so it is read
    /// from the painted glyph rather than from `EditHistory`: a test that asked
    /// `can_undo()` would pass just as well with the buttons drawn identically,
    /// which is the bug.
    ///
    /// Exactly three colours are legitimate — [`theme::DISABLED`],
    /// [`theme::TEXT_DIM`] at rest and [`theme::TEXT_PRIMARY`] under the pointer —
    /// and a fourth is a failure rather than a pass. Only the first means
    /// disabled: the hover colour is reached through `enabled && resp.hovered()`,
    /// so a disabled button stays grey however long the pointer sits on it, while
    /// after a click the pointer is still over the button that was pressed.
    fn undo_redo_enabled(shapes: &[egui::epaint::ClippedShape]) -> (bool, bool) {
        let read = |glyph: &str| {
            let color =
                glyph_color(shapes, glyph).unwrap_or_else(|| panic!("{glyph} was never painted"));
            assert!(
                color == theme::DISABLED
                    || color == theme::TEXT_DIM
                    || color == theme::TEXT_PRIMARY,
                "{glyph} is painted in {color:?}, which is none of the three \
                 colours this button has"
            );
            color != theme::DISABLED
        };
        (read(UNDO_GLYPH), read(REDO_GLYPH))
    }

    /// Enters edit mode with the editor focused and the starting text settled as
    /// the baseline, and hands back the frame clock.
    fn editing(ctx: &egui::Context, app: &mut crate::app::App) -> f64 {
        let editor = crate::ui::note_editor::editor_id_for_test(app);
        let _ = frame_at(ctx, app, 0.0, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor));
        let _ = frame_at(ctx, app, 0.1, Vec::new());
        // Past the settle window, so the starting text is the baseline and not a
        // change in progress.
        let _ = frame_at(ctx, app, 1.5, Vec::new());
        2.0
    }

    /// Types one character and lets it settle into a completed action.
    ///
    /// The editor is focused first, because a keystroke goes to whatever holds
    /// the keyboard and a click on a titlebar button leaves focus there: typing
    /// after one would otherwise land nowhere and the test would be asserting
    /// about an edit that never happened.
    fn type_and_settle(ctx: &egui::Context, app: &mut crate::app::App, ch: &str, t: &mut f64) {
        let editor = crate::ui::note_editor::editor_id_for_test(app);
        ctx.memory_mut(|m| m.request_focus(editor));
        let _ = frame_at(ctx, app, *t, vec![egui::Event::Text(ch.to_owned())]);
        *t += 2.0;
        let _ = frame_at(ctx, app, *t, Vec::new());
        *t += 2.0;
    }

    /// Leaves edit mode and enters it again, which is what resets the history.
    ///
    /// `cmd_edit` is the reset, and every route out of edit mode — a successful
    /// save, Escape, switching notes — comes back through it. The flag is cleared
    /// directly rather than by calling `cmd_save`, because a save only leaves edit
    /// mode once `persist_vault` has written the vault file, and these tests hold
    /// a vault in memory with no directory and no session key behind it. What is
    /// under test is the reset, not the write.
    fn leave_and_re_enter_edit_mode(app: &mut crate::app::App) {
        app.edit_mode = false;
        cmd_edit(app);
        assert!(app.edit_mode, "cmd_edit did not enter edit mode");
    }

    /// Both buttons are dead in a fresh edit session, and the history says so.
    ///
    /// Entering edit mode resets the history, so there is nothing to undo and
    /// nothing to redo — and nothing a user has done that a button could offer to
    /// take back. This is the state the pair used to be drawn identically in.
    #[test]
    fn a_fresh_edit_session_paints_both_buttons_disabled() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let t = editing(&ctx, &mut app);

        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(undo_redo_enabled(&shapes), (false, false));
    }

    /// One settled change arms undo and leaves redo dead; undo then swaps them,
    /// and redo swaps them back.
    ///
    /// The four states of a one-deep history, in the order a user reaches them.
    #[test]
    fn the_buttons_follow_the_history_through_undo_and_redo() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let mut t = editing(&ctx, &mut app);

        type_and_settle(&ctx, &mut app, "b", &mut t);
        assert_eq!(app.edit_buffer, "ab");
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(
            undo_redo_enabled(&shapes),
            (true, false),
            "after one typed change: undo is live, redo is not"
        );

        let undo = undo_glyph_rect(&shapes).expect("no undo button");
        let redo = redo_glyph_rect(&shapes).expect("no redo button");

        click_at(&ctx, &mut app, undo, &mut t);
        assert_eq!(app.edit_buffer, "a");
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(
            undo_redo_enabled(&shapes),
            (false, true),
            "after the undo: undo is spent, redo is live"
        );

        click_at(&ctx, &mut app, redo, &mut t);
        assert_eq!(app.edit_buffer, "ab");
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(
            undo_redo_enabled(&shapes),
            (true, false),
            "after the redo: back to undo live, redo spent"
        );
    }

    /// A new edit after an undo kills the redo.
    ///
    /// The branch the user threw away by typing instead of stepping forward: redo
    /// must go dead rather than offering to put back something that is no longer
    /// on the end of the history.
    #[test]
    fn a_new_edit_after_an_undo_kills_the_redo() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let mut t = editing(&ctx, &mut app);

        type_and_settle(&ctx, &mut app, "b", &mut t);
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let undo = undo_glyph_rect(&shapes).expect("no undo button");
        click_at(&ctx, &mut app, undo, &mut t);
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(undo_redo_enabled(&shapes), (false, true));

        t += 2.0;
        type_and_settle(&ctx, &mut app, "z", &mut t);
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(
            undo_redo_enabled(&shapes),
            (true, false),
            "redo survived an edit that replaced what it would have put back"
        );
    }

    /// Leaving and re-entering edit mode starts both dead again.
    #[test]
    fn re_entering_edit_mode_paints_both_buttons_disabled() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let mut t = editing(&ctx, &mut app);
        type_and_settle(&ctx, &mut app, "b", &mut t);
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(undo_redo_enabled(&shapes), (true, false));

        leave_and_re_enter_edit_mode(&mut app);
        let t = editing(&ctx, &mut app);

        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(
            undo_redo_enabled(&shapes),
            (false, false),
            "a new edit session inherited the last one's history"
        );
    }

    /// Switching to another note starts both dead.
    ///
    /// Per note, and per session: the history must not let a Ctrl+Z on one note
    /// reach back into the edits made to another.
    #[test]
    fn switching_notes_paints_both_buttons_disabled() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        // A second note to move to.
        let second = [2u8; 16];
        app.vault
            .as_mut()
            .unwrap()
            .add_note(second, "Other", "z", 0)
            .unwrap();

        let mut t = editing(&ctx, &mut app);
        type_and_settle(&ctx, &mut app, "b", &mut t);
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(undo_redo_enabled(&shapes), (true, false));

        app.edit_mode = false;
        app.selected_note_id = Some(second);
        cmd_edit(&mut app);
        let t = editing(&ctx, &mut app);

        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(
            undo_redo_enabled(&shapes),
            (false, false),
            "the other note's history followed the selection"
        );
    }

    /// A lock empties the history, so the next edit session starts both dead.
    ///
    /// `App::lock` zeroizes it with the rest of the note plaintext — it holds two
    /// snapshots of a decrypted note — and nothing on the unlock path puts
    /// anything back, so an edit session after an unlock is a fresh one. Driven
    /// through `lock()` and a real edit session rather than through an Argon2id
    /// unlock, because `lock()` is the only thing on either path that touches the
    /// history; the unlock side is asserted to leave it alone.
    #[test]
    fn a_lock_empties_the_history_so_the_next_session_starts_disabled() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let mut t = editing(&ctx, &mut app);
        type_and_settle(&ctx, &mut app, "b", &mut t);
        assert!(app.edit_history.can_undo(), "nothing was recorded to lose");

        app.lock();
        assert!(!app.edit_history.can_undo(), "the lock kept an undo");
        assert!(!app.edit_history.can_redo(), "the lock kept a redo");

        // …and the session after it paints them dead. The vault is put back the
        // way an unlock puts it back; nothing on that path touches the history.
        let mut app = app_with_note(&ctx, "a", true);
        let t = editing(&ctx, &mut app);
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(undo_redo_enabled(&shapes), (false, false));
    }

    /// Clicking a disabled button does nothing at all.
    ///
    /// The rectangle is allocated with `Sense::hover`, so egui never reports the
    /// click and the `if` in the titlebar never runs. Asserted on the buffer
    /// rather than on the response: what must not happen is a change to the note.
    #[test]
    fn clicking_a_disabled_undo_or_redo_changes_nothing() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "a", true);
        let mut t = editing(&ctx, &mut app);

        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(undo_redo_enabled(&shapes), (false, false));
        let undo = undo_glyph_rect(&shapes).expect("no undo button");
        let redo = redo_glyph_rect(&shapes).expect("no redo button");

        let before = app.edit_buffer.clone();
        click_at(&ctx, &mut app, undo, &mut t);
        assert_eq!(app.edit_buffer, before, "a dead undo moved the buffer");
        click_at(&ctx, &mut app, redo, &mut t);
        assert_eq!(app.edit_buffer, before, "a dead redo moved the buffer");

        // …and they are still dead, so nothing was recorded by the clicks either.
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        assert_eq!(undo_redo_enabled(&shapes), (false, false));
    }

    /// The tooltip names the control in both states, because that is what it is
    /// for: it does not become "nothing to undo" when there is nothing to undo.
    ///
    /// Read off the source, because egui paints a tooltip only while the pointer
    /// rests on the widget and neither branch here is reachable from a frame with
    /// no pointer in it.
    #[test]
    fn the_undo_and_redo_tooltips_do_not_depend_on_the_state() {
        let source = include_str!("main_window.rs");
        for (func, tip) in [
            ("fn undo_button", "t().undo_tooltip"),
            ("fn redo_button", "t().redo_tooltip"),
        ] {
            let body = source
                .split_once(func)
                .unwrap_or_else(|| panic!("{func} must exist"))
                .1;
            let body = body.split_once("\n}").map_or(body, |(head, _)| head);
            assert_eq!(
                body.matches(&format!("on_hover_text({tip})")).count(),
                1,
                "{func} does not name {tip:?} exactly once, so the tooltip is \
                 either gone or chosen per state"
            );
            assert!(
                !body.contains("if enabled") && !body.contains("match enabled"),
                "{func} branches on `enabled` around its tooltip"
            );
        }
    }

    /// A bulk change is one action, however many characters it moved.
    ///
    /// Select-all-and-delete is the case the contract names, and it is the one
    /// a per-keystroke history gets most wrong: it must come back in a single
    /// Ctrl+Z, not character by character.
    #[test]
    fn a_bulk_change_is_a_single_action() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "the whole note", true);
        let editor = crate::ui::note_editor::editor_id_for_test(&app);

        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor));
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());
        // Let the starting text become the baseline.
        let _ = frame_at(&ctx, &mut app, 1.5, Vec::new());

        // Select every character, then delete the selection.
        let _ = frame_at(
            &ctx,
            &mut app,
            2.0,
            vec![egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        let _ = frame_at(
            &ctx,
            &mut app,
            2.1,
            vec![egui::Event::Key {
                key: egui::Key::Delete,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert_eq!(app.edit_buffer, "", "select-all + delete never landed");

        let shapes = frame_at(&ctx, &mut app, 2.2, Vec::new());
        let undo = undo_glyph_rect(&shapes).expect("the undo button was never painted");
        let mut t = 2.3_f64;
        click_at(&ctx, &mut app, undo, &mut t);
        assert_eq!(
            app.edit_buffer, "the whole note",
            "the whole note did not come back in one step"
        );
    }

    /// BUG FIX: the editor's `TextEdit` had one fixed widget id, so egui kept
    /// one undo history for the whole application. Opening a second note and
    /// undoing replayed the *first* note's edits into it. The id is now keyed by
    /// the selected note, so each note's history is its own and switching starts
    /// a fresh one.
    #[test]
    fn undo_history_does_not_follow_the_selection_to_another_note() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "First", "one", 0).unwrap();
        vault.add_note([2u8; 16], "Second", "two", 0).unwrap();
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        cmd_edit(&mut app);

        let first = crate::ui::note_editor::editor_id_for_test(&app);
        app.selected_note_id = Some([2u8; 16]);
        let second = crate::ui::note_editor::editor_id_for_test(&app);
        assert_ne!(
            first, second,
            "both notes share one TextEdit id, and therefore one undo stack"
        );
    }

    /// The undo glyph has to be one the font family can actually draw.
    ///
    /// U+21A9 sits in the arrows block that IBM Plex does not cover, but unlike
    /// the note list's `[⇅]` (U+21C5) one of the faces egui bundles *does* carry
    /// it — so the button is visible on a machine with no Segoe UI Symbol,
    /// which is the case `the_sort_and_search_glyphs_resolve_through_the_system_fallback_font`
    /// exists because the sort button fails.
    ///
    /// The replacement box has an advance like any other glyph, so "wider than
    /// zero" is not the test: U+E000 is a private-use codepoint no loaded font
    /// assigns, and its width *is* the box's width.
    #[test]
    fn the_undo_glyph_is_one_the_bundled_faces_can_draw() {
        let ctx = crate::app::test_context();
        let _ = crate::app::App::with_context(&ctx, None);
        let width = |glyph: &str| {
            let mut w = 0.0_f32;
            let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    w = ui
                        .fonts_mut(|f| {
                            f.layout_no_wrap(
                                glyph.to_owned(),
                                egui::FontId::proportional(UNDO_FONT),
                                Color32::BLACK,
                            )
                        })
                        .size()
                        .x;
                });
            }));
            w
        };
        let blank = width("\u{E000}");
        assert!(
            (width(UNDO_GLYPH) - blank).abs() >= 0.01,
            "{UNDO_GLYPH:?} lays out as the replacement box: the undo button is \
             blank on every machine, not only on one missing a system font"
        );
    }

    // ── The titlebar's redo button ───────────────────────────────────────────

    /// It appears on exactly the same terms as Undo: edit mode, and only then.
    #[test]
    fn the_redo_button_appears_only_in_edit_mode() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        assert!(
            redo_glyph_rect(&shapes).is_none(),
            "the redo button is painted in view mode"
        );

        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        assert!(
            redo_glyph_rect(&shapes).is_some(),
            "the redo button is missing in edit mode"
        );
    }

    /// Undo takes a step back, Redo puts it straight back — and the button is
    /// the same one keystroke, so one click is one granule in each direction.
    #[test]
    fn clicking_redo_steps_forward_after_an_undo() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);

        // Settle, focus the editor, and let the starting text become an undo
        // point. egui's undoer is time-based, so the clock is explicit.
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());
        ctx.memory_mut(|m| m.request_focus(crate::ui::note_editor::editor_id_for_test(&app)));
        let _ = frame_at(&ctx, &mut app, 1.0, Vec::new());
        let _ = frame_at(&ctx, &mut app, 2.5, Vec::new());

        let _ = frame_at(&ctx, &mut app, 3.0, vec![egui::Event::Text("!".to_owned())]);
        assert_eq!(app.edit_buffer, "hello!", "the keystroke never landed");
        let shapes = frame_at(&ctx, &mut app, 5.0, Vec::new());

        let undo = undo_glyph_rect(&shapes).expect("the undo button was never painted");
        let redo = redo_glyph_rect(&shapes).expect("the redo button was never painted");

        let mut t = 5.0_f64;
        click_at(&ctx, &mut app, undo, &mut t);
        assert_eq!(
            app.edit_buffer, "hello",
            "the undo button did not take back the keystroke"
        );

        click_at(&ctx, &mut app, redo, &mut t);
        assert_eq!(
            app.edit_buffer, "hello!",
            "the redo button did not put the keystroke back"
        );
    }

    /// Redo sits immediately to the right of Undo, and on the same row.
    #[test]
    fn redo_sits_immediately_right_of_undo() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let undo = undo_glyph_rect(&shapes).expect("the undo button was never painted");
        let redo = redo_glyph_rect(&shapes).expect("the redo button was never painted");

        assert!(
            redo.left() >= undo.left(),
            "redo is painted left of undo: {redo:?} vs {undo:?}"
        );
        // Nothing between them: one button's width plus the row's item spacing.
        assert!(
            redo.left() - undo.left() < UNDO_W + REDO_W,
            "there is something between the two buttons: {undo:?}, {redo:?}"
        );
        assert!(
            (redo.center().y - undo.center().y).abs() < 1.0,
            "the two buttons are on different rows: {undo:?}, {redo:?}"
        );
    }

    /// It fits the titlebar without growing it, and without pushing the note
    /// body down — the same bar Undo already had to fit inside.
    #[test]
    fn the_redo_button_fits_the_titlebar() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let glyph = redo_glyph_rect(&shapes).expect("the redo button was never painted");

        assert!(glyph.left() > LEFT_PANEL_W, "{glyph:?} is in the note list");
        assert!(
            glyph.bottom() <= TOPBAR_H + TITLEBAR_H + TITLEBAR_SLACK,
            "{glyph:?} hangs below the titlebar"
        );

        // …and the note body starts where it starts without the button.
        // Measured against view mode rather than against a constant: the
        // question is whether *this* control cost the editor any height.
        let body_y = |shapes: &[egui::epaint::ClippedShape]| {
            shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == "hello" => Some(t.pos.y),
                    _ => None,
                })
                .expect("the editor painted no note content")
        };
        let editing = body_y(&shapes);

        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let viewing = body_y(&frame_at(&ctx, &mut app, 0.1, Vec::new()));
        assert!(
            (editing - viewing).abs() < 1.0,
            "the note body moved from y = {viewing} to y = {editing} when the \
             undo and redo buttons appeared"
        );
    }

    /// The redo glyph has to be one the font family can actually draw — see
    /// `the_undo_glyph_is_one_the_bundled_faces_can_draw`, which this mirrors.
    ///
    /// The replacement box has an advance like any other glyph, so "wider than
    /// zero" is not the test: U+E000 is a private-use codepoint no loaded font
    /// assigns, and its width *is* the box's width.
    #[test]
    fn the_redo_glyph_is_one_the_bundled_faces_can_draw() {
        let ctx = crate::app::test_context();
        let _ = crate::app::App::with_context(&ctx, None);
        let width = |glyph: &str| {
            let mut w = 0.0_f32;
            let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    w = ui
                        .fonts_mut(|f| {
                            f.layout_no_wrap(
                                glyph.to_owned(),
                                egui::FontId::proportional(REDO_FONT),
                                Color32::BLACK,
                            )
                        })
                        .size()
                        .x;
                });
            }));
            w
        };
        let blank = width("\u{E000}");
        assert!(
            (width(REDO_GLYPH) - blank).abs() >= 0.01,
            "{REDO_GLYPH:?} lays out as the replacement box: the redo button is \
             blank on every machine, not only on one missing a system font"
        );
    }

    // ── A new edit session starts with an empty undo history ─────────────────

    /// BUG FIX: the undo history outlived the edit session that built it. Edit
    /// a note, save, press [Edit] again and the first Ctrl+Z took back a change
    /// the user had already committed — egui had kept the stack behind the
    /// widget id, and the id was the same one.
    ///
    /// Each entry into edit mode now addresses a widget egui has never seen, so
    /// there is nothing to undo until this session has produced something.
    #[test]
    fn a_new_edit_session_starts_with_no_undo_history() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", true);
        let editor = crate::ui::note_editor::editor_id_for_test(&app);

        // Session one: type, and let the change settle into an undo point.
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        ctx.memory_mut(|m| m.request_focus(editor));
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());
        let _ = frame_at(&ctx, &mut app, 2.0, vec![egui::Event::Text("!".to_owned())]);
        let _ = frame_at(&ctx, &mut app, 4.0, Vec::new());
        assert_eq!(app.edit_buffer, "hello!");

        // Commit it to the note and leave edit mode, which is what a save
        // does — without a vault file to write, which is not what is under
        // test here.
        app.vault
            .as_mut()
            .unwrap()
            .edit_note_content(&[1u8; 16], "hello!", 1)
            .unwrap();
        app.edit_mode = false;
        let _ = frame_at(&ctx, &mut app, 4.5, Vec::new());
        cmd_edit(&mut app);
        assert_eq!(app.edit_buffer, "hello!", "the note reopened with the save");
        assert_ne!(
            crate::ui::note_editor::editor_id_for_test(&app),
            editor,
            "the second edit session reuses the first one's widget id"
        );

        // …and undo immediately, before this session has changed anything.
        let _ = frame_at(&ctx, &mut app, 5.0, Vec::new());
        let shapes = frame_at(&ctx, &mut app, 5.1, Vec::new());
        let undo = undo_glyph_rect(&shapes).expect("the undo button was never painted");
        let mut t = 5.1_f64;
        click_at(&ctx, &mut app, undo, &mut t);

        assert_eq!(
            app.edit_buffer, "hello!",
            "a fresh edit session undid the previous session's change"
        );
    }

    /// The generation is what makes the id fresh, and it wraps rather than
    /// panicking — it is an id ingredient, not a count anything reads.
    #[test]
    fn every_edit_session_gets_its_own_editor_id() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..4 {
            cmd_edit(&mut app);
            assert!(
                seen.insert(crate::ui::note_editor::editor_id_for_test(&app)),
                "two edit sessions share one widget id, and therefore one undo stack"
            );
        }

        app.edit_session_generation = u32::MAX;
        cmd_edit(&mut app);
        assert_eq!(app.edit_session_generation, 0);
    }

    /// The Exchange menu ends with Add Contact, and picking it opens the
    /// Identity dialog on its own Add Contact tab with a clean form.
    #[test]
    fn add_contact_opens_the_dedicated_tab_with_a_clean_form() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        // Whatever a previous visit left behind must not be sitting in the
        // field when the user arrives.
        app.add_contact_name = "stale".to_owned();
        app.add_contact_key = "agamem1stale".to_owned();
        app.add_contact_key_error = "stale error".to_owned();

        apply_topbar_action(&mut app, TopbarAction::AddContact);

        assert_eq!(app.active_dialog, ActiveDialog::IdentityDialog);
        assert_eq!(
            app.identity_initial_tab,
            Some(crate::app::IdentityTab::AddContact)
        );
        assert!(app.add_contact_name.is_empty());
        assert!(app.add_contact_key.is_empty());
        assert!(app.add_contact_key_error.is_empty());
    }

    /// The Exchange menu's other two identity items still land on their own
    /// tabs, so the third tab did not renumber the first two.
    #[test]
    fn the_exchange_menu_opens_each_identity_tab() {
        for (action, expected) in [
            (
                TopbarAction::Identity(crate::app::IdentityTab::MyIdentity),
                crate::app::IdentityTab::MyIdentity,
            ),
            (
                TopbarAction::Identity(crate::app::IdentityTab::Contacts),
                crate::app::IdentityTab::Contacts,
            ),
            (
                TopbarAction::AddContact,
                crate::app::IdentityTab::AddContact,
            ),
        ] {
            let ctx = crate::app::test_context();
            let mut app = crate::app::App::with_context(&ctx, None);
            apply_topbar_action(&mut app, action);
            assert_eq!(app.active_dialog, ActiveDialog::IdentityDialog);
            assert_eq!(app.identity_initial_tab, Some(expected));
        }
    }

    // ── F-02: the live vault is not a Restore source ─────────────────────────
    //
    // `STRESS_REPORT_01.md` (removed in #222), F-02. Layer 1 is
    // `begin_restore_from`'s refusal,
    // compared by file identity rather than by string; layer 2 is the trailer
    // key taken from the picked file's header; layer 3 is the guard on the
    // Restore counter's two writes. `stress::counters::finding_f02_*` asserts
    // the whole flow; these pin each piece, and each alias of the live path.
    mod live_vault_is_not_a_restore_source {
        use super::*;
        use crate::security::attempts;

        /// The live vault's bytes, a live vault on disk under the redirect, and
        /// an app on the lock screen.
        fn setup(label: &str) -> (crate::app::App, std::path::PathBuf, Vec<u8>) {
            let dir = crate::platform::redirect_vault_dir(label);
            let live = dir.join(crate::vault::storage::VAULT_FILE);
            let bytes = a_vault_with(LIVE_UUID, LIVE_PASS, "Live");
            std::fs::write(&live, &bytes).unwrap();
            let ctx = crate::app::test_context();
            (crate::app::App::with_context(&ctx, None), live, bytes)
        }

        /// `begin_restore_from(path)` refused `path` as the live vault, and
        /// nothing on disk moved.
        fn assert_refused(
            app: &mut crate::app::App,
            path: &std::path::Path,
            live: &std::path::Path,
            bytes: &[u8],
        ) {
            begin_restore_from(app, path);
            assert_eq!(
                app.status_message,
                crate::i18n::t().err_restore_from_live_vault,
                "{} was not refused as the live vault",
                path.display()
            );
            assert!(
                app.restore_backup_path.is_empty(),
                "{} was taken as the Restore source",
                path.display()
            );
            assert!(app.restore_bytes.is_empty());
            assert_ne!(app.active_dialog, ActiveDialog::RestorePassword);
            assert_eq!(
                std::fs::read(live).unwrap(),
                bytes,
                "the live vault changed"
            );
        }

        fn assert_accepted(app: &mut crate::app::App, path: &std::path::Path) {
            begin_restore_from(app, path);
            assert_ne!(
                app.status_message,
                crate::i18n::t().err_restore_from_live_vault,
                "{} was refused",
                path.display()
            );
            assert_eq!(
                app.active_dialog,
                ActiveDialog::RestorePassword,
                "{}",
                path.display()
            );
            assert_eq!(app.restore_backup_path, path.to_string_lossy());
        }

        #[test]
        fn the_live_vault_is_refused_by_its_plain_path() {
            let (mut app, live, bytes) = setup("f02_plain");
            assert_refused(&mut app, &live, &live, &bytes);
        }

        #[test]
        fn the_live_vault_is_refused_through_dot_dot_components() {
            let (mut app, live, bytes) = setup("f02_dotdot");
            let dir = live.parent().unwrap();
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            let alias = dir
                .join("sub")
                .join("..")
                .join(".")
                .join(crate::vault::storage::VAULT_FILE);
            assert_refused(&mut app, &alias, &live, &bytes);
        }

        /// A hard link canonicalises to its own name but is the same file — the
        /// case a canonical-path comparison alone would miss. No elevation is
        /// needed on either platform.
        #[test]
        fn the_live_vault_is_refused_through_a_hard_link() {
            let (mut app, live, bytes) = setup("f02_hardlink");
            let elsewhere = live.parent().unwrap().parent().unwrap().join("linked");
            std::fs::create_dir_all(&elsewhere).unwrap();
            let link = elsewhere.join("not-a-backup.agamemlock");
            std::fs::hard_link(&live, &link).unwrap();
            assert_refused(&mut app, &link, &live, &bytes);
        }

        #[cfg(unix)]
        #[test]
        fn the_live_vault_is_refused_through_a_symlink() {
            let (mut app, live, bytes) = setup("f02_symlink");
            let link = live
                .parent()
                .unwrap()
                .parent()
                .unwrap()
                .join("alias.agamemlock");
            std::os::unix::fs::symlink(&live, &link).unwrap();
            assert_refused(&mut app, &link, &live, &bytes);
            // A symlink to the vault *directory* as well.
            let dir_link = live.parent().unwrap().parent().unwrap().join("dir-alias");
            std::os::unix::fs::symlink(live.parent().unwrap(), &dir_link).unwrap();
            assert_refused(
                &mut app,
                &dir_link.join(crate::vault::storage::VAULT_FILE),
                &live,
                &bytes,
            );
        }

        /// Windows file names are case-insensitive: the same file by another case.
        #[cfg(target_os = "windows")]
        #[test]
        fn the_live_vault_is_refused_by_a_path_differing_only_in_case() {
            let (mut app, live, bytes) = setup("f02_case");
            let upper = live
                .parent()
                .unwrap()
                .join(crate::vault::storage::VAULT_FILE.to_uppercase());
            assert_refused(&mut app, &upper, &live, &bytes);
            let dir_upper =
                std::path::PathBuf::from(live.parent().unwrap().to_string_lossy().to_uppercase());
            assert_refused(
                &mut app,
                &dir_upper.join(crate::vault::storage::VAULT_FILE),
                &live,
                &bytes,
            );
        }

        /// Windows: a trailing dot and a trailing space are stripped by Win32
        /// path normalisation, and a `\\?\` prefix names the same file.
        #[cfg(target_os = "windows")]
        #[test]
        fn the_live_vault_is_refused_with_a_trailing_dot_space_or_verbatim_prefix() {
            let (mut app, live, bytes) = setup("f02_win_forms");
            let text = live.to_string_lossy().into_owned();
            assert_refused(
                &mut app,
                std::path::Path::new(&format!("{text}.")),
                &live,
                &bytes,
            );
            assert_refused(
                &mut app,
                std::path::Path::new(&format!("{text} ")),
                &live,
                &bytes,
            );
            assert_refused(
                &mut app,
                std::path::Path::new(&format!(r"\\?\{text}")),
                &live,
                &bytes,
            );
        }

        /// Windows: a directory junction onto the vault directory. `mklink /J`
        /// needs no elevation. The test fails rather than skips if it cannot be
        /// created, so a runner that forbids it is noticed.
        #[cfg(target_os = "windows")]
        #[test]
        fn the_live_vault_is_refused_through_a_junction() {
            let (mut app, live, bytes) = setup("f02_junction");
            let junction = live.parent().unwrap().parent().unwrap().join("junction");
            let status = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .arg(&junction)
                .arg(live.parent().unwrap())
                .status()
                .expect("cmd must run");
            assert!(
                status.success(),
                "mklink /J could not create a junction on this runner"
            );
            assert_refused(
                &mut app,
                &junction.join(crate::vault::storage::VAULT_FILE),
                &live,
                &bytes,
            );
        }

        /// Windows: the 8.3 short name, where the volume generates one, and a
        /// UNC path through the administrative share, where it is reachable.
        /// Each is asserted when the form exists and reported on stderr when it
        /// does not — 8.3 generation is a per-volume setting and admin shares
        /// need an administrator — so a runner that lacks one says so.
        #[cfg(target_os = "windows")]
        #[test]
        fn the_live_vault_is_refused_by_its_short_name_and_through_unc() {
            use std::os::windows::ffi::{OsStrExt, OsStringExt};
            let (mut app, live, bytes) = setup("f02_short_unc");

            let wide: Vec<u16> = live.as_os_str().encode_wide().chain(Some(0)).collect();
            let mut buf = vec![0u16; 1024];
            #[allow(unsafe_code)]
            // SAFETY: `wide` is NUL-terminated and `buf` is writable for its
            // stated length, which is what `GetShortPathNameW` requires.
            let n = unsafe {
                winapi::um::fileapi::GetShortPathNameW(
                    wide.as_ptr(),
                    buf.as_mut_ptr(),
                    u32::try_from(buf.len()).unwrap(),
                )
            };
            let short = std::path::PathBuf::from(std::ffi::OsString::from_wide(&buf[..n as usize]));
            if n > 0 && short != live {
                assert_refused(&mut app, &short, &live, &bytes);
                eprintln!("[f02] 8.3 short name tested: {}", short.display());
            } else {
                eprintln!("[f02] 8.3 short name NOT tested: this volume generates none");
            }

            let text = live.to_string_lossy().into_owned();
            let unc = text
                .get(1..2)
                .filter(|colon| *colon == ":")
                .map(|_| format!(r"\\localhost\{}$\{}", &text[..1], &text[3..]));
            match unc {
                Some(unc) if std::fs::metadata(&unc).is_ok() => {
                    assert_refused(&mut app, std::path::Path::new(&unc), &live, &bytes);
                    eprintln!("[f02] UNC path tested: {unc}");
                }
                _ => eprintln!(
                    "[f02] UNC path NOT tested: the administrative share is not reachable"
                ),
            }
        }

        /// A safety copy lives in the vault directory, and is a different file
        /// with its own trailer: still a valid source, as the safety-copy dialog
        /// tells users it is.
        #[test]
        fn a_safety_copy_in_the_vault_directory_is_still_accepted() {
            let (mut app, live, _) = setup("f02_safety");
            let safety = live
                .parent()
                .unwrap()
                .join("vault-safety-2026-01-01-000000.agamemlock");
            std::fs::write(&safety, a_vault_with(BACKUP_UUID, BACKUP_PASS, "Old")).unwrap();
            assert_accepted(&mut app, &safety);
            assert_eq!(app.restore_backup_uuid, BACKUP_UUID);
        }

        /// A backup outside the vault directory is accepted and takes its own
        /// charges, and the live vault does not move.
        #[test]
        fn a_backup_elsewhere_is_accepted_and_charged_in_itself() {
            let RestoreFixture {
                mut app,
                live,
                backup,
                ..
            } = app_in_restore("f02_elsewhere");
            let live_before = std::fs::read(&live).unwrap();
            app.active_dialog = ActiveDialog::None;
            assert_accepted(&mut app, &backup);
            assert!(app.restore_tpm_supplement.is_none(), "a backup is unbound");
            charge_failed_restore(&mut app);
            assert_eq!(app.restore_failed_attempts, 1);
            assert_eq!(
                attempts::read_state(&backup, &restore_trailer_key(&app))
                    .unwrap()
                    .count,
                1
            );
            assert_eq!(std::fs::read(&live).unwrap(), live_before);
        }

        /// With no live vault — a fresh install, or after a wipe — there is
        /// nothing to protect, and Restore works.
        #[test]
        fn with_no_live_vault_restore_still_works() {
            let RestoreFixture {
                mut app,
                live,
                backup,
                ..
            } = app_in_restore("f02_no_live");
            std::fs::remove_file(&live).unwrap();
            app.active_dialog = ActiveDialog::None;
            assert_accepted(&mut app, &backup);
        }

        /// A picked file that cannot be resolved takes the existing read-error
        /// path, not a second, invented error.
        #[test]
        fn an_unreadable_pick_reports_the_read_error_not_the_live_vault() {
            let (mut app, live, _) = setup("f02_missing");
            let missing = live.parent().unwrap().join("no-such-backup.agamemlock");
            begin_restore_from(&mut app, &missing);
            assert!(
                app.status_message.starts_with("Cannot read backup file"),
                "{}",
                app.status_message
            );
        }

        /// Layer 2: the trailer key carries the supplement read from the picked
        /// file, and the charge is tagged with it. On this platform nothing can
        /// be unsealed, so the supplement is placed where `begin_restore_from`
        /// would put it; the unseal itself is `counter_trailer_supplement`, the
        /// helper the lock screen already uses.
        #[test]
        fn the_restore_key_carries_the_picked_files_supplement() {
            let RestoreFixture {
                mut app, backup, ..
            } = app_in_restore("f02_supplement");
            let supplement = [0x5Cu8; 32];
            app.restore_tpm_supplement = Some(zeroize::Zeroizing::new(supplement));
            charge_failed_restore(&mut app);

            let with = attempts::TrailerKey {
                vault_uuid: &BACKUP_UUID,
                tpm_supplement: Some(&supplement),
            };
            let without = attempts::TrailerKey {
                vault_uuid: &BACKUP_UUID,
                tpm_supplement: None,
            };
            assert_eq!(attempts::read_state(&backup, &with).unwrap().count, 1);
            assert_eq!(attempts::read_state(&backup, &without).unwrap().count, 0);
        }

        /// Layer 3: with layer 1 bypassed — the live vault forced into the flow
        /// by a hard link — neither the charge nor the reset writes it, and the
        /// refused charge is priced at `MAX_DELAY_TIER`.
        #[test]
        fn a_charge_that_would_land_in_the_live_vault_is_refused_and_priced_at_the_ceiling() {
            let (mut app, live, bytes) = setup("f02_guard");
            let elsewhere = live.parent().unwrap().parent().unwrap().join("guard");
            std::fs::create_dir_all(&elsewhere).unwrap();
            let link = elsewhere.join("looks-like-a-backup.agamemlock");
            std::fs::hard_link(&live, &link).unwrap();

            app.restore_backup_path = link.to_string_lossy().into_owned();
            app.restore_backup_uuid = LIVE_UUID;
            charge_failed_restore(&mut app);
            assert_eq!(app.restore_failed_attempts, attempts::MAX_DELAY_TIER);
            assert!(app.restore_delay_until.is_some());
            clear_restore_counter(&mut app);
            assert_eq!(
                std::fs::read(&live).unwrap(),
                bytes,
                "the live vault was written"
            );
        }
    }

    // ── The in-scope windows and the rest of the application (27–35) ────────

    /// An application with two notes, the first selected, on the main screen.
    fn two_notes(ctx: &egui::Context, edit_mode: bool) -> crate::app::App {
        let mut app = crate::app::App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note(
                [1u8; 16],
                "First",
                "line one\nline two\nline three\nline four",
                0,
            )
            .unwrap();
        vault.add_note([2u8; 16], "Second", "other", 0).unwrap();
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        if edit_mode {
            cmd_edit(&mut app);
        }
        app
    }

    /// A physical key press with `modifiers`.
    fn physical(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    /// Puts the change-password dialog on screen holding three passwords.
    fn change_password_open(app: &mut crate::app::App) {
        cmd_change_password(app);
        app.opened_from_settings = true;
        app.change_pwd_current = "Current-Horse-1".to_owned();
        app.change_pwd_new = "Another-Horse-2".to_owned();
        app.change_pwd_confirm = "Another-Horse-2".to_owned();
    }

    fn change_password_wiped(app: &crate::app::App) -> bool {
        app.change_pwd_current.is_empty()
            && app.change_pwd_new.is_empty()
            && app.change_pwd_confirm.is_empty()
    }

    /// Decision 27, first half: with nothing unsaved, picking another note
    /// switches it and the window stays.
    #[test]
    fn switching_notes_with_nothing_unsaved_keeps_the_window() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert!(switch_to_note(&mut app, [2u8; 16]));
        assert_eq!(app.selected_note_id, Some([2u8; 16]));
        assert_eq!(app.active_dialog, ActiveDialog::Settings);
    }

    /// Decision 27, second half: over unsaved edits the window is closed
    /// exactly as its `✕` closes it — its secrets wiped — the Unsaved Changes
    /// question is asked, and the window does not come back after.
    #[test]
    fn switching_notes_over_unsaved_edits_closes_the_window_first() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, true);
        app.edit_buffer.push_str(" changed");
        assert!(app.has_unsaved_changes());
        change_password_open(&mut app);

        assert!(!switch_to_note(&mut app, [2u8; 16]));
        assert!(
            change_password_wiped(&app),
            "the window's passwords survived it"
        );
        assert!(matches!(
            app.active_dialog,
            ActiveDialog::UnsavedChangesConfirm { .. }
        ));
        // Answered through the dialog's own arm — with Escape, which is Stay
        // since `DEC-2`: no switch, and whatever the answer, the window that
        // was closed for the question does not come back.
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            events: vec![physical(egui::Key::Escape, egui::Modifiers::NONE)],
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| render_dialogs(ui.ctx(), &mut app)));
        assert_eq!(
            app.selected_note_id,
            Some([1u8; 16]),
            "Escape switched notes"
        );
        assert!(app.has_unsaved_changes(), "Escape discarded the edit");
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "the window came back"
        );
    }

    /// D1 (replacing decision 28 and G3): with a window open, the note's
    /// title bar and its content are **not drawn** — the window covers the
    /// whole area — so nothing of them can take a click, focus or typing. The
    /// edit in progress is untouched by the window, asks nothing when it
    /// opens, and is live again once it closes.
    #[test]
    fn the_note_is_not_drawn_behind_a_window_and_the_edit_survives() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, true);
        app.edit_buffer.push_str(" unsaved");
        let before = app.edit_buffer.clone();
        let title = app.edit_title_buffer.clone();
        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::Settings,
            "opening the window asked something"
        );

        let mut t = 0.0;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let painted_line = |shapes: &[egui::epaint::ClippedShape]| {
            shapes.iter().find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(tx) if tx.galley.text().starts_with("line one") => {
                    Some(tx.galley.rows[0].rect().translate(tx.pos.to_vec2()))
                }
                _ => None,
            })
        };
        assert!(
            painted_line(&shapes).is_none(),
            "the note is drawn behind a window"
        );
        for glyph in [crate::i18n::t().section_add_label, UNDO_GLYPH, REDO_GLYPH] {
            assert!(
                glyph_rect(&shapes, glyph).is_none(),
                "{glyph:?} is drawn behind a window"
            );
        }

        // Where the title and the text were: a click and typing change nothing.
        let where_the_note_was = egui::Rect::from_min_size(
            egui::pos2(LEFT_PANEL_OUTER_W + 10.0, TOPBAR_OUTER_H + 4.0),
            Vec2::new(60.0, 40.0),
        );
        click_at(&ctx, &mut app, where_the_note_was, &mut t);
        t += 0.1;
        let _ = frame_at(
            &ctx,
            &mut app,
            t,
            vec![egui::Event::Text("TYPED".to_owned())],
        );
        assert_eq!(
            app.edit_buffer, before,
            "typing reached the note behind a window"
        );
        assert_eq!(
            app.edit_title_buffer, title,
            "the title changed behind a window"
        );
        let id = crate::ui::note_editor::editor_id_for_test(&app);
        assert!(
            !ctx.memory(|m| m.has_focus(id)),
            "the editor took focus behind a window"
        );
        assert!(app.edit_mode, "the edit in progress was left");
        assert_eq!(app.active_dialog, ActiveDialog::Settings);

        // Closed, the editor is drawn and live again.
        app.close_dialog();
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let row = painted_line(&shapes).expect("the note did not come back");
        click_at(&ctx, &mut app, row, &mut t);
        t += 0.1;
        let _ = frame_at(&ctx, &mut app, t, vec![egui::Event::Text("X".to_owned())]);
        assert_ne!(app.edit_buffer, before, "the editor did not come back");
    }

    /// Decision 29: with a window open the header row is disabled and a click
    /// on it says why; a search and a tag filter already active stay active and
    /// go on filtering, and opening Settings no longer closes them.
    #[test]
    fn the_header_is_disabled_behind_a_window_and_the_search_survives() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        app.search_visible = true;
        app.search_query = "sec".to_owned();
        app.search_section = Some(crate::notes::model::Section::Red);
        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert_eq!(app.active_dialog, ActiveDialog::Settings);
        assert!(app.search_visible, "opening Settings closed the search");
        assert_eq!(app.search_query, "sec");
        assert_eq!(app.search_section, Some(crate::notes::model::Section::Red));

        let mut t = 0.0;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let plus = glyph_rect(&shapes, crate::ui::note_list::ADD_GLYPH).expect("no [+]");
        click_at(&ctx, &mut app, plus, &mut t);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::Settings,
            "[+] acted behind a window"
        );
        assert_eq!(app.status_message, crate::i18n::t().close_window_first);
        assert!(app.search_visible && app.search_query == "sec");
    }

    /// Decision 30: another trigger replaces the open window — after its
    /// cleanup — and the open window's own trigger closes it.
    #[test]
    fn the_trigger_of_the_open_window_closes_it_and_another_replaces_it() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);

        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert_eq!(app.active_dialog, ActiveDialog::Settings);
        app.vault_folder = Some("C:\\somewhere".to_owned());
        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "Settings did not close its own panel"
        );
        assert_eq!(app.vault_folder, None, "Settings' cleanup did not run");

        // Any window of the Settings family — a help page included — is
        // closed by Settings, with its secrets wiped.
        change_password_open(&mut app);
        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(change_password_wiped(&app));
        app.open_dialog(ActiveDialog::Help);
        apply_topbar_action(&mut app, TopbarAction::Settings);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "Settings did not close its help page"
        );

        // Exchange: the item that opens the window that is open closes it; one
        // that opens another replaces it.
        apply_topbar_action(
            &mut app,
            TopbarAction::Identity(crate::app::IdentityTab::Contacts),
        );
        app.add_contact_name = "Half typed".to_owned();
        apply_topbar_action(&mut app, TopbarAction::AddContact);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(
            app.add_contact_name.is_empty(),
            "the half-typed contact survived"
        );
        change_password_open(&mut app);
        apply_topbar_action(
            &mut app,
            TopbarAction::Identity(crate::app::IdentityTab::MyIdentity),
        );
        assert_eq!(app.active_dialog, ActiveDialog::IdentityDialog);
        assert!(change_password_wiped(&app));
    }

    /// Decision 31: every shortcut is off while a window is open — except
    /// Ctrl+L, which locks.
    #[test]
    fn only_ctrl_l_works_while_a_window_is_open() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        apply_topbar_action(&mut app, TopbarAction::Settings);
        let _ = frame_at(
            &ctx,
            &mut app,
            0.0,
            vec![physical(egui::Key::N, egui::Modifiers::CTRL)],
        );
        assert_eq!(
            app.active_dialog,
            ActiveDialog::Settings,
            "Ctrl+N acted behind a window"
        );
        change_password_open(&mut app);
        let _ = frame_at(
            &ctx,
            &mut app,
            0.1,
            vec![physical(egui::Key::L, egui::Modifiers::CTRL)],
        );
        assert_eq!(
            app.screen,
            crate::app::AppScreen::Lock,
            "Ctrl+L did not lock"
        );
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(change_password_wiped(&app));
    }

    /// Decision 32: the padlock's lock and the auto-lock both close a window
    /// with its cleanup, and nothing reopens after the next unlock.
    #[test]
    fn lock_and_auto_lock_close_the_window_with_its_cleanup() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        change_password_open(&mut app);
        cmd_lock_with_save(&mut app);
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert_eq!(app.dialog_step, 0);
        assert!(change_password_wiped(&app));

        let mut app = two_notes(&ctx, false);
        cmd_tpm_protection(&mut app, true);
        app.tpm_dialog_password = "Master-Horse-3".to_owned();
        app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
        assert!(app.lock_if_countdown_elapsed());
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.tpm_dialog_password.is_empty());
    }

    /// Decision 33: while the open window's job runs, nothing that would close
    /// or replace it acts — a trigger, a note switch over unsaved edits — and
    /// the status bar names the operation.
    #[test]
    fn a_busy_window_refuses_to_close_and_says_why() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, true);
        app.edit_buffer.push_str(" unsaved");
        change_password_open(&mut app);
        let (_tx, rx) = std::sync::mpsc::channel();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::ChangePassword,
            rx,
        ));
        let hint = crate::ui::window::wait_hint(crate::jobs::Kind::ChangePassword);
        assert_eq!(hint, "Wait until the password change finishes.");

        apply_topbar_action(&mut app, TopbarAction::Send);
        assert_eq!(app.active_dialog, ActiveDialog::ChangePassword);
        assert_eq!(app.status_message, hint);

        app.status_message.clear();
        assert!(!switch_to_note(&mut app, [2u8; 16]));
        assert_eq!(app.active_dialog, ActiveDialog::ChangePassword);
        assert_eq!(app.selected_note_id, Some([1u8; 16]));
        assert_eq!(app.status_message, hint);

        // Escape in the window itself: refused, and the hint reaches the bar.
        app.status_message.clear();
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(
            &ctx,
            &mut app,
            0.1,
            vec![physical(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        assert_eq!(app.active_dialog, ActiveDialog::ChangePassword);
        assert_eq!(app.status_message, hint);
        app.pending = None;
    }

    /// Decision 34: an incoming secure note waits for the open window and
    /// appears the first frame nothing is open.
    #[test]
    fn an_incoming_note_waits_for_the_open_window() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        change_password_open(&mut app);
        app.offer_incoming_note();
        assert_eq!(
            app.active_dialog,
            ActiveDialog::ChangePassword,
            "the note replaced the window"
        );
        assert!(app.incoming_note_waiting);
        app.close_dialog();
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        assert_eq!(app.active_dialog, ActiveDialog::SecureImportPreview);
        assert!(!app.incoming_note_waiting);
    }

    /// Decision 35, on the source: in production code `active_dialog` is
    /// written by `App::open_dialog`, `App::close_dialog`, `App::lock` and the
    /// constructor — and by nothing else, so no window can be dropped or
    /// replaced around its cleanup.
    #[test]
    fn every_assignment_to_active_dialog_goes_through_the_lifecycle() {
        for (file, source) in [
            ("app.rs", include_str!("../app.rs")),
            ("ui/main_window.rs", include_str!("main_window.rs")),
            ("ui/dialogs.rs", include_str!("dialogs.rs")),
            ("ui/lock_screen.rs", include_str!("lock_screen.rs")),
            ("ui/identity_dialog.rs", include_str!("identity_dialog.rs")),
            ("ui/info_screen.rs", include_str!("info_screen.rs")),
            ("ui/note_list.rs", include_str!("note_list.rs")),
            ("ui/note_editor.rs", include_str!("note_editor.rs")),
            ("ui/window.rs", include_str!("window.rs")),
            ("security/wipe.rs", include_str!("../security/wipe.rs")),
        ] {
            let production = source.split("\n#[cfg(test)]").next().unwrap_or(source);
            let mut current_fn = "";
            for line in production.lines() {
                let t = line.trim_start();
                if let Some(rest) = t
                    .strip_prefix("pub fn ")
                    .or_else(|| t.strip_prefix("pub(crate) fn "))
                    .or_else(|| t.strip_prefix("fn "))
                {
                    current_fn = rest.split(['(', '<']).next().unwrap_or("");
                }
                if t.starts_with("//") || !line.contains("active_dialog = ") {
                    continue;
                }
                assert!(
                    file == "app.rs"
                        && ["open_dialog", "close_dialog", "lock"].contains(&current_fn),
                    "{file}: `{current_fn}` assigns `active_dialog` directly: {t}"
                );
            }
        }
    }

    /// Decision 35, by behaviour: every in-scope window, left by every route —
    /// replaced through `open_dialog`, closed, its trigger, another trigger, a
    /// note switch over unsaved edits, the lock — has its secrets wiped.
    #[test]
    #[allow(clippy::too_many_lines)] // two tables and the loop over them
    fn every_way_a_window_goes_runs_its_cleanup() {
        type Fill = fn(&mut crate::app::App);
        type Wiped = fn(&crate::app::App) -> bool;
        type Route = fn(&mut crate::app::App);
        // Ten since REL-04 — updated on purpose: the two capture dialogs.
        let windows: [(&str, ActiveDialog, Fill, Wiped); 9] = [
            (
                "change password",
                ActiveDialog::ChangePassword,
                |a| a.change_pwd_current = "Secret-Horse-1".into(),
                |a| a.change_pwd_current.is_empty(),
            ),
            (
                "enable tpm",
                ActiveDialog::EnableTpm,
                |a| a.tpm_dialog_password = "Secret-Horse-1".into(),
                |a| a.tpm_dialog_password.is_empty(),
            ),
            // REL-04: the capture dialogs wipe their password the same way.
            (
                "block screen capture",
                ActiveDialog::EnableCapture,
                |a| a.capture_dialog_password = "Secret-Horse-1".into(),
                |a| a.capture_dialog_password.is_empty(),
            ),
            (
                "allow screen capture",
                ActiveDialog::DisableCapture,
                |a| a.capture_dialog_password = "Secret-Horse-1".into(),
                |a| a.capture_dialog_password.is_empty(),
            ),
            (
                "backup password",
                ActiveDialog::BackupPassword,
                |a| a.backup_pw_buf = "Secret-Horse-1".into(),
                |a| a.backup_pw_buf.is_empty(),
            ),
            (
                "recovery code",
                ActiveDialog::BackupRecoveryCode,
                |a| {
                    a.backup_recovery_code =
                        Some(crate::crypto::recovery_code::RecoveryCode::generate().unwrap());
                    // Ticked: an unticked window refuses every route but the
                    // lock (`the_unticked_recovery_code_holds_everything_but_lock`).
                    a.backup_code_saved = true;
                },
                |a| a.backup_recovery_code.is_none() && !a.backup_code_saved,
            ),
            (
                "restore password",
                ActiveDialog::RestorePassword,
                |a| {
                    a.restore_password_buf = "Secret-Horse-1".into();
                    a.restore_recovery_code_buf = "CODE".into();
                },
                |a| a.restore_password_buf.is_empty() && a.restore_recovery_code_buf.is_empty(),
            ),
            (
                "restore new password",
                ActiveDialog::RestoreNewPassword,
                |a| {
                    a.restore_new_pw_buf = "Secret-Horse-1".into();
                    a.restore_payload = Some(crate::notes::model::VaultPayload::new(0));
                },
                |a| a.restore_new_pw_buf.is_empty() && a.restore_payload.is_none(),
            ),
            (
                "tag names",
                ActiveDialog::SectionNames,
                |a| a.section_names_buf[0] = "Private".into(),
                |a| a.section_names_buf[0].is_empty(),
            ),
        ];
        let routes: [(&str, Route); 10] = [
            ("replaced by another flow", |a| {
                a.open_dialog(ActiveDialog::Help);
            }),
            // I2/I3: every Exchange item replaces the open window with its
            // cleanup, Send included.
            ("Exchange → Send", |a| {
                apply_topbar_action(a, TopbarAction::Send);
            }),
            ("Exchange → Get", |a| {
                apply_topbar_action(a, TopbarAction::Get);
            }),
            ("Exchange → Contacts", |a| {
                apply_topbar_action(a, TopbarAction::Identity(crate::app::IdentityTab::Contacts));
            }),
            ("Exchange → Add Contact", |a| {
                apply_topbar_action(a, TopbarAction::AddContact);
            }),
            ("closed", crate::app::App::close_dialog),
            // The other trigger's window.
            ("another trigger", |a| {
                let other = match a.active_dialog.flow().map(crate::app::WindowFlow::family) {
                    Some(crate::app::WindowFamily::Exchange) => TopbarAction::Settings,
                    _ => TopbarAction::Identity(crate::app::IdentityTab::MyIdentity),
                };
                apply_topbar_action(a, other);
            }),
            ("its own trigger", |a| {
                apply_topbar_action(a, TopbarAction::Settings);
            }),
            ("a note switch over unsaved edits", |a| {
                a.edit_mode = true;
                a.edit_buffer.push_str(" unsaved");
                let _ = switch_to_note(a, [2u8; 16]);
            }),
            ("the lock", crate::app::App::lock),
        ];
        for (name, dialog, fill, wiped) in windows {
            for (route, leave) in routes {
                let ctx = crate::app::test_context();
                let mut app = two_notes(&ctx, false);
                app.active_dialog = dialog.clone();
                // Restore and import are not Security-trigger windows, so
                // "its own trigger" means the trigger the window belongs to.
                fill(&mut app);
                assert!(!wiped(&app), "{name}: the fixture holds nothing");
                if route == "its own trigger" {
                    match app.active_dialog.flow().map(crate::app::WindowFlow::family) {
                        Some(crate::app::WindowFamily::Exchange) => {
                            apply_topbar_action(&mut app, TopbarAction::Get);
                        }
                        _ => leave(&mut app),
                    }
                } else {
                    leave(&mut app);
                }
                assert!(wiped(&app), "{name}: {route} left its secrets behind");
                assert_ne!(
                    app.active_dialog, dialog,
                    "{name}: {route} left the window open"
                );
            }
        }
    }

    /// D7: while the recovery code's box is unticked, everything but the
    /// lock is held. The window's `✕`, `← Back` and Escape are inert; the top
    /// bar, the note list, its header and search, and every shortcut are
    /// refused with `t().save_the_code_first`; nothing is written.
    /// Ctrl+L still locks, and the lock drops the code and the staged backup.
    #[test]
    #[allow(clippy::too_many_lines)] // one walk through every door
    fn the_unticked_recovery_code_holds_everything_but_lock() {
        let dir = crate::platform::redirect_vault_dir("backup_held_everything");
        let dest = dir.join("backup.agamemlock");
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        let _ = stage_a_backup(&mut app, &dest);
        let mut t = 0.0;
        let _ = frame_at(&ctx, &mut app, t, Vec::new());
        t += 0.1;
        let shapes = frame_at(&ctx, &mut app, t, Vec::new());
        let window = crate::app::window_rect(&ctx, crate::i18n::t().recovery_code_title)
            .expect("the recovery code window was not laid out");

        let held = |app: &mut crate::app::App, what: &str| {
            assert_eq!(
                app.active_dialog,
                ActiveDialog::BackupRecoveryCode,
                "{what} left the window"
            );
            assert!(
                app.backup_recovery_code.is_some(),
                "{what} dropped the code"
            );
            assert!(
                app.backup_staged.is_some(),
                "{what} dropped the staged backup"
            );
            assert!(app.pending.is_none(), "{what} started a job");
            assert!(!dest.exists(), "{what} wrote the backup");
            assert_eq!(
                app.selected_note_id,
                Some([1u8; 16]),
                "{what} switched notes"
            );
            assert_eq!(
                app.status_message,
                crate::i18n::t().save_the_code_first,
                "{what} was not refused with the message"
            );
            app.status_message.clear();
        };

        // The window's own ways out.
        let cross = egui::Rect::from_center_size(
            egui::pos2(window.right() - 14.0, window.top() + 13.0),
            Vec2::splat(4.0),
        );
        click_at(&ctx, &mut app, cross, &mut t);
        held(&mut app, "the cross");
        let back = glyph_rect(&shapes, crate::i18n::t().back_label).expect("no Back");
        click_at(&ctx, &mut app, back, &mut t);
        held(&mut app, "Back");
        t += 0.1;
        let _ = frame_at(
            &ctx,
            &mut app,
            t,
            vec![physical(egui::Key::Escape, egui::Modifiers::NONE)],
        );
        held(&mut app, "Escape");

        // The top bar: by click, and every action it can dispatch.
        let settings = glyph_rect(&shapes, "Settings").expect("no Settings trigger");
        click_at(&ctx, &mut app, settings, &mut t);
        held(&mut app, "the Settings trigger");
        for (name, action) in [
            ("Settings", TopbarAction::Settings),
            ("Send", TopbarAction::Send),
            ("Get", TopbarAction::Get),
            ("Add Contact", TopbarAction::AddContact),
            (
                "Contacts",
                TopbarAction::Identity(crate::app::IdentityTab::Contacts),
            ),
            (
                "My Identity",
                TopbarAction::Identity(crate::app::IdentityTab::MyIdentity),
            ),
        ] {
            apply_topbar_action(&mut app, action);
            held(&mut app, name);
        }

        // The note list, its header and its search.
        let second = glyph_rect(&shapes, "Second").expect("the note list is not drawn");
        click_at(&ctx, &mut app, second, &mut t);
        held(&mut app, "a note row");
        for glyph in [crate::ui::note_list::ADD_GLYPH, "\u{1F50D}", "\u{21C5}"] {
            let at = glyph_rect(&shapes, glyph).unwrap_or_else(|| panic!("{glyph:?} is not drawn"));
            click_at(&ctx, &mut app, at, &mut t);
            held(&mut app, glyph);
        }

        // Every shortcut but the lock.
        let ctrl = egui::Modifiers::CTRL;
        let ctrl_shift = egui::Modifiers::CTRL | egui::Modifiers::SHIFT;
        for (key, mods) in [
            (egui::Key::N, ctrl),
            (egui::Key::E, ctrl),
            (egui::Key::S, ctrl),
            (egui::Key::D, ctrl),
            (egui::Key::F, ctrl),
            (egui::Key::B, ctrl_shift),
            (egui::Key::I, ctrl),
            (egui::Key::R, ctrl_shift),
            (egui::Key::P, ctrl),
        ] {
            t += 0.1;
            let _ = frame_at(&ctx, &mut app, t, vec![physical(key, mods)]);
            held(&mut app, &format!("{mods:?}+{key:?}"));
        }

        // The lock still locks, and takes the code and the backup with it.
        t += 0.1;
        let _ = frame_at(&ctx, &mut app, t, vec![physical(egui::Key::L, ctrl)]);
        assert_eq!(
            app.screen,
            crate::app::AppScreen::Lock,
            "Ctrl+L did not lock"
        );
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.backup_recovery_code.is_none(), "the lock kept the code");
        assert!(
            app.backup_staged.is_none(),
            "the lock kept the staged backup"
        );
        assert!(!app.backup_code_saved);
        assert!(app.pending.is_none());
        assert!(!dest.exists(), "the lock wrote the backup");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// D7: auto-lock and quit also work on the unticked recovery-code screen,
    /// and write nothing. The auto-lock drops the code and the staged backup;
    /// the window's own `✕` (a viewport close) is not cancelled, so the
    /// application quits, and dropping it runs `App::zeroize_secrets`, which
    /// drops them too (`the_recovery_code_is_dropped_at_every_exit` pins that).
    /// `Ctrl+L` is in the test above.
    #[test]
    fn auto_lock_and_quit_leave_the_unticked_recovery_code_and_write_nothing() {
        let dir = crate::platform::redirect_vault_dir("backup_held_exits");
        let dest = dir.join("backup.agamemlock");
        let ctx = crate::app::test_context();

        // Auto-lock.
        let mut app = two_notes(&ctx, false);
        let _ = stage_a_backup(&mut app, &dest);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
        assert!(
            app.lock_if_countdown_elapsed(),
            "the auto-lock did not fire"
        );
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(
            app.backup_recovery_code.is_none(),
            "auto-lock kept the code"
        );
        assert!(
            app.backup_staged.is_none(),
            "auto-lock kept the staged backup"
        );
        assert!(app.pending.is_none());
        assert!(!dest.exists(), "auto-lock wrote the backup");

        // Quit: the window's own close button.
        let mut app = two_notes(&ctx, false);
        let _ = stage_a_backup(&mut app, &dest);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            time: Some(0.1),
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .events
            .push(egui::ViewportEvent::Close);
        let out = crate::app::settled(ctx.run_ui(input, |ui| {
            handle_close_requested(ui.ctx(), &mut app);
            show(ui, &mut app);
        }));
        assert!(
            !out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::CancelClose),
            "the recovery-code screen held the quit"
        );
        assert!(app.pending.is_none(), "the quit started a job");
        assert!(!dest.exists(), "the quit wrote the backup");
        // The way out: `Drop for App` runs `zeroize_secrets`, which drops the
        // code (`RecoveryCode` wipes itself) and the staged backup.
        drop(app);
        assert!(!dest.exists(), "dropping the application wrote the backup");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// D8: [Copy] writes the code through `write_recovery_code` once, and not
    /// through egui's copy channel; the code label is not selectable, so a
    /// drag and `Ctrl+C` put nothing in that channel either. Off Windows the
    /// write has no exclusion formats to carry and declines, so the status
    /// says to write the code down and no clear is armed for a copy that did
    /// not happen.
    #[test]
    fn copy_writes_only_through_the_recovery_code_path() {
        let dir = crate::platform::redirect_vault_dir("backup_copy_path");
        let dest = dir.join("backup.agamemlock");
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        let code = stage_a_backup(&mut app, &dest);
        let full = |app: &mut crate::app::App, t: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                time: Some(t),
                events,
                ..Default::default()
            };
            crate::app::settled(ctx.run_ui(input, |ui| show(ui, app)))
        };
        let _ = full(&mut app, 0.0, Vec::new());
        let out = full(&mut app, 0.1, Vec::new());
        let copy = glyph_rect(&out.shapes, crate::i18n::t().recovery_code_copy_label)
            .expect("no Copy button");
        let rendered = code.render().to_string();
        let label = glyph_rect(&out.shapes, &rendered).expect("the code is not shown");

        let writes = crate::security::clipboard::recovery_code_writes_on_this_thread();
        let mut channel = String::new();
        let mut t = 0.2;
        let click = |pos: egui::Pos2, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        for events in [
            vec![egui::Event::PointerMoved(copy.center())],
            vec![
                egui::Event::PointerMoved(copy.center()),
                click(copy.center(), true),
            ],
            vec![click(copy.center(), false)],
        ] {
            t += 0.1;
            channel.push_str(&crate::app::copied_text_of(
                &full(&mut app, t, events).platform_output,
            ));
        }
        assert_eq!(
            crate::security::clipboard::recovery_code_writes_on_this_thread(),
            writes + 1,
            "Copy did not write through the recovery code's path exactly once"
        );
        assert!(
            channel.is_empty(),
            "the code went through egui's copy channel: {channel:?}"
        );
        #[cfg(not(target_os = "windows"))]
        {
            assert_eq!(
                app.status_message,
                crate::i18n::t().recovery_code_not_copied
            );
            assert!(
                app.clipboard_clear.is_none(),
                "a clear was armed for no copy"
            );
        }

        // A drag across the code and Ctrl+C: nothing to copy.
        for events in [
            vec![egui::Event::PointerMoved(label.left_center())],
            vec![click(label.left_center(), true)],
            vec![egui::Event::PointerMoved(label.right_center())],
            vec![click(label.right_center(), false)],
            vec![egui::Event::Copy],
        ] {
            t += 0.1;
            channel.push_str(&crate::app::copied_text_of(
                &full(&mut app, t, events).platform_output,
            ));
        }
        assert!(
            channel.is_empty(),
            "the code label is selectable: {channel:?}"
        );
        assert!(!dest.exists());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // ── D11: the note's text size ───────────────────────────────────────────

    /// D11: the note's text is painted at exactly 14.5 px — half a pixel under
    /// the 15 px body style — in read mode and in edit mode, and the body
    /// style every other default label uses is still 15 px.
    #[test]
    fn the_note_text_is_fourteen_and_a_half_pixels_in_both_modes() {
        assert!((crate::ui::note_editor::NOTE_FONT - 14.5).abs() < f32::EPSILON);
        for edit in [false, true] {
            let ctx = crate::app::test_context();
            let mut app = two_notes(&ctx, edit);
            let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
            let shapes = frame_at(&ctx, &mut app, 0.1, Vec::new());
            let size = shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text().starts_with("line one") => {
                        Some(t.galley.job.sections[0].format.font_id.size)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("edit={edit}: the note's text was not painted"));
            assert!((size - 14.5).abs() < 0.01, "edit={edit}: {size} px");
            let body = ctx.global_style().text_styles[&egui::TextStyle::Body].size;
            assert!(
                (body - 15.0).abs() < 0.01,
                "the body style changed to {body}"
            );
        }
    }

    // ── D10: the bar's height and its centre line ───────────────────────────

    /// D10: the status bar is the top bar's height, in every state, and every
    /// line of text on it — the message, an indicator, the countdown, in grey
    /// and in its last-minute red — has its ink centred on the bar's content
    /// to within half a pixel.
    #[test]
    fn the_status_bar_is_the_top_bar_height_and_its_text_is_centred() {
        assert!((STATUS_BAR_OUTER_H - TOPBAR_OUTER_H).abs() < 0.01);
        let ctx = crate::app::test_context();
        // The ink band of each size, from the same measurement the bar uses.
        let mut bands = std::collections::HashMap::new();
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            for size in [STATUS_FONT, COUNTDOWN_FONT] {
                bands.insert(size.to_bits(), ink_band(ui, size));
            }
        }));
        let bar_top = WIN.y - STATUS_BAR_OUTER_H;
        // The content under the 1 px rule.
        let centre = (bar_top + STATUS_RULE_H + WIN.y) / 2.0;

        for (label, indicator, message, last_minute) in [
            ("a message", false, Some("Saved"), false),
            (
                "an indicator and a message",
                true,
                Some("Tag names saved."),
                false,
            ),
            (
                "a notice",
                false,
                Some(crate::i18n::t().note_deleted_notice),
                false,
            ),
            ("the last minute", true, None, true),
        ] {
            let mut app = app_with_note(&ctx, "hello", false);
            app.unsaved_on_disk = indicator;
            if let Some(m) = message {
                app.set_status_for(m, crate::app::SECURITY_NOTICE_SECS);
            }
            if last_minute {
                app.autolock = crate::security::autolock::AutoLockTimer::new_with_minutes(1);
            }
            let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
            let shapes = frame_at(&ctx, &mut app, 0.05, Vec::new());

            // The bar's own rule: one pixel at the top of its height.
            assert!(
                shapes.iter().any(|c| matches!(&c.shape,
                    egui::epaint::Shape::Rect(r)
                        if (r.rect.top() - bar_top).abs() < 0.01
                            && (r.rect.height() - STATUS_RULE_H).abs() < 0.01
                            && r.rect.width() >= WIN.x - 1.0)),
                "{label}: the bar's rule is not {STATUS_BAR_OUTER_H} px above the bottom"
            );
            let mut seen = 0;
            for c in &shapes {
                let egui::epaint::Shape::Text(t) = &c.shape else {
                    continue;
                };
                if t.pos.y < bar_top || t.galley.text() == LOCK_GLYPH || t.galley.is_empty() {
                    continue;
                }
                let size = t.galley.job.sections[0].format.font_id.size;
                let (top, bottom) = bands[&size.to_bits()];
                let ink = t.pos.y + f32::midpoint(top, bottom);
                assert!(
                    (ink - centre).abs() <= 0.5,
                    "{label}: {:?} is centred at {ink}, the bar at {centre}",
                    t.galley.text()
                );
                assert!(
                    t.galley.rows.len() == 1,
                    "{label}: {:?} is on {} rows",
                    t.galley.text(),
                    t.galley.rows.len()
                );
                seen += 1;
            }
            let expected = 1 + usize::from(indicator) + usize::from(message.is_some());
            assert_eq!(seen, expected, "{label}: {seen} lines of text on the bar");
        }
    }

    // ── D10: every status message is one line ───────────────────────────────

    /// The production half of a source file: everything before its test module.
    fn production_source(rel: &str) -> String {
        let path = format!("{}/src/{rel}", env!("CARGO_MANIFEST_DIR"));
        let source = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        source
            .lines()
            .take_while(|line| line.trim_end() != "#[cfg(test)]")
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Every Rust string literal in `code`, unescaped: `\n`, `\"`, `\\`,
    /// `\u{…}` and a `\` line continuation.
    fn string_literals(code: &str) -> Vec<String> {
        let chars: Vec<char> = code.chars().collect();
        let mut out = Vec::new();
        let mut i = 0;
        while i < chars.len() {
            // A character literal such as '"' is not the start of a string.
            if chars[i] == '\'' && i + 2 < chars.len() && chars[i + 2] == '\'' {
                i += 3;
                continue;
            }
            if chars[i] != '"' {
                i += 1;
                continue;
            }
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    i += 1;
                    match chars[i] {
                        'n' => s.push('\n'),
                        't' => s.push('\t'),
                        '"' => s.push('"'),
                        '\\' => s.push('\\'),
                        '\'' => s.push('\''),
                        // A line continuation — or what is left of one once
                        // the caller has folded the whitespace.
                        '\n' | '\r' | ' ' => {
                            while i + 1 < chars.len() && chars[i + 1].is_whitespace() {
                                i += 1;
                            }
                        }
                        'u' => {
                            let close = (i..chars.len()).find(|&k| chars[k] == '}').unwrap();
                            let hex: String = chars[i + 2..close].iter().collect();
                            s.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
                            i = close;
                        }
                        other => panic!("unhandled escape \\{other}"),
                    }
                } else {
                    s.push(chars[i]);
                }
                i += 1;
            }
            out.push(s);
            i += 1;
        }
        out
    }

    /// A `format!` template with its placeholders taken out: what the
    /// application itself writes, without the text that is filled in.
    /// The catalogue keys `code` reads: every `t().key`.
    fn catalogue_keys(code: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = code;
        while let Some(at) = rest.find("t().") {
            let after = &rest[at + 4..];
            let key: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !key.is_empty() {
                out.push(key);
            }
            rest = after;
        }
        out
    }

    fn fixed_part(template: &str) -> String {
        let mut out = String::new();
        let mut chars = template.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '{' if chars.peek() == Some(&'{') => {
                    chars.next();
                    out.push('{');
                }
                '}' if chars.peek() == Some(&'}') => {
                    chars.next();
                    out.push('}');
                }
                '{' => {
                    for c in chars.by_ref() {
                        if c == '}' {
                            break;
                        }
                    }
                }
                c => out.push(c),
            }
        }
        out
    }

    /// The source files that write the status line.
    const STATUS_WRITERS: [&str; 4] = [
        "app.rs",
        "ui/main_window.rs",
        "ui/identity_dialog.rs",
        "ui/lock_screen.rs",
    ];

    /// The value of the `&str` constant `name`, wherever in `src/` it is.
    fn str_const(name: &str) -> String {
        for rel in [
            "app.rs",
            "ui/main_window.rs",
            "ui/window.rs",
            "ui/dialogs.rs",
            "ui/identity_dialog.rs",
            "ui/lock_screen.rs",
            "vault/error.rs",
            "vault/storage.rs",
            "security/attempts.rs",
            "security/screenshot.rs",
        ] {
            let source = production_source(rel);
            for needle in [
                format!("const {name}: &str ="),
                format!("const {name}: &'static str ="),
            ] {
                if let Some(at) = source.find(&needle) {
                    let rest = &source[at + needle.len()..];
                    let end = rest.find(';').unwrap();
                    return string_literals(&rest[..end]).concat();
                }
            }
        }
        panic!("no &str constant {name} in the status sources' neighbours");
    }

    /// The first argument of every `set_status(` and `set_status_for(` call in
    /// production code, as written.
    fn status_arguments() -> Vec<(String, String)> {
        let mut out = Vec::new();
        for rel in STATUS_WRITERS {
            let source = production_source(rel);
            let bytes: Vec<char> = source.chars().collect();
            let text: String = bytes.iter().collect();
            for needle in [".set_status(", ".set_status_for("] {
                let mut from = 0;
                while let Some(at) = text[from..].find(needle) {
                    let start = from + at + needle.len();
                    from = start;
                    // Up to the first top-level comma or the closing paren.
                    let (mut depth, mut in_str, mut escaped) = (0i32, false, false);
                    let mut end = start;
                    for (k, c) in text[start..].char_indices() {
                        if in_str {
                            if escaped {
                                escaped = false;
                            } else if c == '\\' {
                                escaped = true;
                            } else if c == '"' {
                                in_str = false;
                            }
                            continue;
                        }
                        match c {
                            '"' => in_str = true,
                            '(' | '[' | '{' => depth += 1,
                            ')' | ']' | '}' | ',' if depth == 0 => {
                                end = start + k;
                                break;
                            }
                            ')' | ']' | '}' => depth -= 1,
                            _ => {}
                        }
                    }
                    let arg = text[start..end]
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    out.push((rel.to_owned(), arg));
                }
            }
        }
        out
    }

    /// Status arguments that are neither a literal, a `format!`, nor a named
    /// constant: each one, and the messages it can carry, enumerated here
    /// from the code that produces them. A new one fails the test until it is
    /// added — with its messages, or the reason it has none of its own.
    fn dynamic_status_messages(arg: &str) -> Option<Vec<String>> {
        use crate::vault::storage::BindingOnDisk;
        let kinds = [
            crate::jobs::Kind::Unlock,
            crate::jobs::Kind::CreateVault,
            crate::jobs::Kind::OpenBackup,
            crate::jobs::Kind::RestoreVault,
            crate::jobs::Kind::Backup,
            crate::jobs::Kind::ChangePassword,
            crate::jobs::Kind::EnableTpm,
            crate::jobs::Kind::DisableTpm,
            crate::jobs::Kind::EnableCapture,
            crate::jobs::Kind::DisableCapture,
        ];
        Some(match arg {
            "crate::ui::window::wait_hint(kind)" => kinds
                .iter()
                .map(|k| crate::ui::window::wait_hint(*k))
                .collect(),
            "tpm_binding_report(&on_disk, enabled)" => {
                let mut all = Vec::new();
                for on_disk in [BindingOnDisk::Bound, BindingOnDisk::Unbound] {
                    for wanted in [false, true] {
                        all.push(tpm_binding_report(&on_disk, wanted));
                    }
                }
                all.push(fixed_part(&tpm_binding_report(
                    &BindingOnDisk::Unreadable(String::new()),
                    true,
                )));
                all
            }
            // What an unlock with two candidates reports, with a real
            // set-aside name in it.
            "&notice" => {
                use crate::vault::storage::Candidate;
                let kept = std::path::Path::new("vault-safety-20261202-101010.agamemlock");
                let mut all: Vec<String> = [
                    Candidate::InterruptedSave,
                    Candidate::LiveOverOlderSave,
                    Candidate::LiveOverUnopenedSave,
                ]
                .into_iter()
                .map(|c| crate::vault::recovery::unlock_recovery_notice(c, kept))
                .collect();
                all.push(crate::vault::recovery::NOTICE_INTERRUPTED_SAVE_LEFT.to_owned());
                all
            }
            // `set_restore_outcome`'s callers: their literals are in the
            // function that calls it.
            "message.to_owned()" => {
                let source = production_source("ui/main_window.rs");
                let at = source.find("fn render_restore_dialogs").unwrap();
                let body = &source[at..];
                let body = &body[..body.find("\nfn ").unwrap_or(body.len())];
                let mut all = Vec::new();
                for (k, _) in body.match_indices("set_restore_outcome(") {
                    let line = &body[k..k + body[k..].find('\n').unwrap()];
                    all.extend(string_literals(line));
                }
                all.push("Safety copy securely deleted.".to_owned());
                all.push(fixed_part(crate::i18n::t().status_safety_not_deleted));
                all
            }
            // `msg`: `set_status` handing its argument on to `set_status_for`,
            // whose callers are enumerated themselves. The rest: the operating
            // system's or the file's own text, no wording of the application's;
            // a long one is ended with `…`, whole on hover.
            // `core_message(&e)` is what `e.to_string()` was before Part 2
            // (the size cap's refusal), now in the language in use: exempt as
            // it was, ended with `…` and whole on hover.
            "msg" | "e.to_string()" | "core_message(&e)" | "core_message(&refused)" | "status" => {
                Vec::new()
            }
            // `BUG-27`: why the save at the end of a Windows session failed —
            // the message that save had put on the status line itself, whose
            // callers are enumerated.
            "why" => Vec::new(),
            // `BUG-17`: a failed backup reported on the status line; the
            // error itself is an operating-system one, exempt as `msg` is.
            "backup_failed" => vec![fixed_part(crate::i18n::t().backup_error)],
            "identity_dialog::save_exchange_file(&path, &file, &contact)" => vec![
                fixed_part(t().send_sent),
                fixed_part(t().send_failed_save),
                fixed_part(t().send_failed_nothing_written),
            ],
            _ => return None,
        })
    }

    /// D10: every message the application writes fits the status bar's one
    /// line at 599 px with the countdown at its longest and the padlock on it
    /// — so none is ever ended with `…` unless it carries text the
    /// application did not write. With a persistent indicator on the line the
    /// message takes what the indicator leaves (`render_status_row`).
    #[test]
    fn every_status_message_fits_one_line() {
        // In every shipped language (pre-release prompt 1, Part 2): the line
        // has the same width whatever language is in use.
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            status_messages_fit_one_line_in_the_language_in_use();
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// [`every_status_message_fits_one_line`], for the language in use.
    #[allow(clippy::too_many_lines)] // one enumeration of every status source, in order
    fn status_messages_fit_one_line_in_the_language_in_use() {
        let ctx = crate::app::test_context();
        let mut app = app_with_note(&ctx, "hello", false);
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let width = |text: &str| {
            ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    text.to_owned(),
                    egui::FontId::proportional(STATUS_FONT),
                    theme::TEXT_DIM,
                )
                .size()
                .x
            })
        };
        let longest_countdown = crate::ui::dialogs::AUTOLOCK_OPTIONS
            .iter()
            .map(|m| {
                let (text, _) =
                    countdown_label(std::time::Duration::from_secs(u64::from(*m) * 60)).unwrap();
                ctx.fonts_mut(|f| {
                    f.layout_no_wrap(
                        text,
                        egui::FontId::proportional(COUNTDOWN_FONT),
                        theme::TEXT_DIM,
                    )
                    .size()
                    .x
                })
            })
            .fold(0.0_f32, f32::max);
        let lock_w = width(LOCK_GLYPH) + LOCK_PAD_X * 2.0;
        let budget = WIN.x
            - STATUS_PAD_X
            - COUNTDOWN_PAD_X
            - longest_countdown
            - LOCK_GAP
            - lock_w
            - STATUS_GAP;

        let mut messages: Vec<(String, String)> = Vec::new();
        let mut unknown = Vec::new();
        for (file, arg) in status_arguments() {
            let literals = string_literals(&arg);
            let consts: Vec<&str> = arg
                .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .filter(|w| {
                    w.len() > 2
                        && w.chars()
                            .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
                        && w.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                })
                .filter(|w| !matches!(*w, "MAX_CONTENT_LEN" | "MAX_NOTES"))
                .collect();
            // A catalogue entry (`t().key`, `plural(&t().key, …)`): every
            // string of it, in the language in use.
            let keys = catalogue_keys(&arg);
            if !keys.is_empty() {
                let entries = crate::i18n::t().entries();
                for key in keys {
                    let (_, strings) = entries
                        .iter()
                        .find(|(k, _)| *k == key)
                        .unwrap_or_else(|| panic!("{file}: no catalogue key {key}"));
                    for s in strings.iter().filter(|s| !s.is_empty()) {
                        messages.push((file.clone(), fixed_part(s)));
                    }
                }
            } else if !literals.is_empty() {
                for l in literals {
                    messages.push((file.clone(), fixed_part(&l)));
                }
            } else if !consts.is_empty() {
                for c in consts {
                    messages.push((file.clone(), str_const(c)));
                }
            } else if let Some(values) = dynamic_status_messages(&arg) {
                messages.extend(values.into_iter().map(|v| (file.clone(), v)));
            } else {
                unknown.push(format!("{file}: {arg}"));
            }
        }
        for indicator in crate::app::Indicator::ALL {
            messages.push(("app.rs".to_owned(), indicator.text().to_owned()));
        }
        assert!(
            unknown.is_empty(),
            "status arguments this test cannot see the words of — add each to \
             `dynamic_status_messages`: {unknown:#?}"
        );
        assert!(
            messages.len() > 60,
            "the scan found only {} messages",
            messages.len()
        );

        let too_long: Vec<String> = messages
            .iter()
            .filter(|(_, m)| width(m) > budget)
            .map(|(file, m)| format!("{file}: {:.0} px: {m}", width(m)))
            .collect();
        println!("STATUS_BUDGET {budget:.1} px, {} messages", messages.len());
        assert!(
            too_long.is_empty(),
            "{} status messages do not fit the {budget:.0} px line:\n{}",
            too_long.len(),
            too_long.join("\n")
        );
    }

    /// Decision 17 on one screen (D6): Enter on an incomplete form collects
    /// and charges nothing — no job, no attempt — and the single verification
    /// and charge are the button's. A failure keeps the window, with the error
    /// and every field cleared.
    #[test]
    fn only_the_submit_verifies() {
        let ctx = crate::app::test_context();
        let mut app = two_notes(&ctx, false);
        cmd_change_password(&mut app);
        app.opened_from_settings = true;
        app.change_pwd_current = "Current-Horse-1".to_owned();
        let enter = |app: &mut crate::app::App, t: f64| {
            let _ = frame_at(
                &ctx,
                app,
                t,
                vec![physical(egui::Key::Enter, egui::Modifiers::NONE)],
            );
        };
        let _ = frame_at(&ctx, &mut app, 0.0, Vec::new());
        let _ = frame_at(&ctx, &mut app, 0.1, Vec::new());
        enter(&mut app, 0.2);
        assert!(app.pending.is_none(), "an incomplete form started a job");
        app.change_pwd_new = "Another-Horse-2".to_owned();
        enter(&mut app, 0.3);
        assert!(app.pending.is_none(), "an unconfirmed form started a job");
        assert_eq!(app.failed_attempts, 0, "Enter charged an attempt");

        // The failure the job reports, as `finish_change_password` reports it.
        app.clear_change_password_fields();
        finish_change_password(&mut app, Err(crate::vault::error::UnlockFailure::Auth));
        assert_eq!(app.active_dialog, ActiveDialog::ChangePassword);
        assert!(change_password_wiped(&app));
        assert!(
            app.change_pwd_error
                .as_deref()
                .is_some_and(|e| e.contains("All three fields were cleared")),
            "{:?}",
            app.change_pwd_error
        );
    }
}

// Stress run 02, S3: the lock state machine driven through the functions the
// menus and dialogs call. Test-only; a child module so it reaches them.
#[cfg(test)]
#[path = "main_window_stress.rs"]
mod stress;
