//! Left panel: unified button row, optional search bar, and the note list.
//!
//! The header row carries every per-note action — [+] [🔍] [⇅] [Edit/Save] [🗑] —
//! across the full width of the 144 px panel. The search bar drops below the
//! row when [🔍] (or Ctrl+F) is toggled; it searches titles only unless the
//! "Content" checkbox widens it to note bodies, and the tag filter to the right
//! of that box narrows it to one tag. Escape, a note click, or any header button
//! closes it, zeroizes the query and resets both. Clicking a row sets the
//! selected note in the shared `App` state, which the editor panel then
//! renders. The note count is not here — it lives in the Vault Info modal,
//! which is the one place that describes the vault as a whole.

use eframe::egui;
use egui::{Color32, RichText, Sense, Stroke, Vec2};

use crate::ui::theme;

// ── Header row geometry ───────────────────────────────────────────────────────
//
// The panel gives the row 144 px of content, and the row is laid out from an
// explicit rectangle rather than left to the widgets' own sizing: the five
// buttons are pinned to [`ICON_W`] / [`EDIT_W`], so none of them can grow into
// its neighbour however wide a glyph turns out to be.
//
// The strip measures 4 × ICON_W + EDIT_W + 4 × BTN_GAP and has to come out at
// or under `main_window::LEFT_PANEL_W` — `exact_width` forces the content ui to
// that width, so the frame's 3 px margins sit outside it, not inside it.
//
// DELIBERATE DEVIATION: the five buttons were asked to grow by 20 %, which they
// cannot all do. At +20 % their widths alone come to 4 × 26.4 + 40.8 = 146.4 px
// of a 144 px panel, before a single pixel of gap — the panel grew by 5.9 %
// (136 → 144) and the buttons cannot outgrow it. The height, which nothing
// constrains, takes the full increase; the widths take the largest uniform
// factor that still leaves a visible gap between the buttons (≈ +13 %), and
// BTN_GAP is solved from what is left. The compile-time check below is what
// stops the strip being written past the edge of the panel again.

/// Height of every button in the header row: 23 px + 20 %.
///
/// Taller than the top bar's `TRIGGER_H` (21 px) but deliberately quieter: a
/// trigger is unframed text on the dark bar, these are bordered buttons
/// carrying a smaller font (see the compile-time check below).
const BTN_H: f32 = 28.0;
/// Width of the four single-glyph buttons ([+], [🔍], [⇅], [🗑]).
const ICON_W: f32 = 25.0;
/// Width of the [Edit] / [Save] button.
const EDIT_W: f32 = 40.0;
/// Horizontal gap between header-row buttons.
///
/// Solved from the panel width and the five button widths above — the five
/// buttons take 140 of the 144 px, leaving 1 px between each pair. See the
/// compile-time check below, which fails if the strip ever outgrows the panel.
const BTN_GAP: f32 = 1.0;
/// Font size for the glyph buttons.
const ICON_FONT: f32 = 12.0;
/// Font size for the [Edit] / [Save] label.
const EDIT_FONT: f32 = 11.0;
/// Font size for a note title in the list.
const ROW_FONT: f32 = 12.0;

/// Inset of the title text from the left edge of a note row.
///
/// Clear of the 3 px accent bar a row paints down its left edge — the selected
/// row's, or a tagged row's in its tag's colour — with room to spare so the
/// title never looks welded to it.
const LABEL_INSET_L: f32 = 6.0;
/// Margin kept clear on the right of the title text.
///
/// Wider than the 3 px it used to be: the note list's scroll bar is a floating
/// overlay drawn on top of the last few pixels of a row, so a title that ran to
/// the row's edge had its tail under the bar the moment the list scrolled.
const LABEL_INSET_R: f32 = 6.0;

/// The header row is the panel's own control strip, so it stays typographically
/// quieter than the top bar above it — checked here rather than in a test, so
/// raising a font size past the top bar's is a compile error. The strip width
/// is checked the same way: five fixed-width buttons either fit the 144 px
/// panel or one of them is painted off the edge of it, which no amount of
/// runtime layout can rescue. The title inset is checked too: a 20-character
/// title needs the room, and negative insets would paint outside the row.
const _: () = {
    /// `main_window::TOPBAR_FONT_SIZE`, which is private to that module.
    const TOPBAR_FONT_SIZE: f32 = 12.5;
    /// `main_window::LEFT_PANEL_W`, repeated here because a `const` block
    /// cannot reach the cross-module path in a `const` assertion context.
    const LEFT_PANEL_W: f32 = 144.0;
    assert!(ICON_FONT < TOPBAR_FONT_SIZE);
    assert!(EDIT_FONT < TOPBAR_FONT_SIZE);
    assert!(4.0 * ICON_W + EDIT_W + 4.0 * BTN_GAP <= LEFT_PANEL_W);
    assert!(LABEL_INSET_L >= 3.0);
    assert!(LABEL_INSET_L + LABEL_INSET_R < LEFT_PANEL_W);
    // The search bar's second row — [Content] [#Tag ▾] [×] — is laid out from
    // fixed widths too, against the same panel, and checked the same way. Its
    // widths are solved to fill the panel exactly: 58 + 2 + 70 + 14 = 144.
    // `the_content_box_fits_its_slot` measures the one widget in it that egui
    // sizes itself, the checkbox, against [`CONTENT_BOX_W`].
    assert!(CONTENT_BOX_W + FILTER_GAP + FILTER_W + FILTER_CLEAR_W <= LEFT_PANEL_W);
};

/// Width reserved for the search bar's "Content" checkbox.
///
/// The box, egui's 4 px icon gap and "Content" at 9.5 px come to about 52 px;
/// 58 leaves a margin for the Windows fallback face laying it out wider.
const CONTENT_BOX_W: f32 = 58.0;
/// Gap between the "Content" checkbox and the tag filter.
const FILTER_GAP: f32 = 2.0;
/// Width of the tag filter's trigger — `#` and a name, or "All tags", and a
/// menu arrow. A long name is elided rather than allowed to widen it.
const FILTER_W: f32 = 70.0;
/// Width of the filter's `×`, which clears it. Reserved whether or not it is
/// drawn, so the trigger does not move when a tag is picked.
const FILTER_CLEAR_W: f32 = 14.0;
/// Height of the search bar's second row: egui's `interact_size.y`, which is
/// what the checkbox alone took before the filter joined it.
const FILTER_ROW_H: f32 = 18.0;
/// Font size of the filter's label, matching the "Content" checkbox beside it.
const FILTER_FONT: f32 = 9.5;
/// The glyph that clears the filter: U+00D7, in IBM Plex.
pub(crate) const FILTER_CLEAR_GLYPH: &str = "\u{00D7}";
/// Border weight of the `[Edit]` button's press outline.
///
/// 1 px: the thinnest line `egui::Stroke` draws, and the whole point of it. It
/// replaces a dark grey fill under the whole button — see
/// [`row_button_with_outline`] — so anything heavier would be the same mistake
/// in a different colour.
const PRESS_STROKE: f32 = 1.0;
/// Height of one note row, excluding its 1 px separator.
const ROW_H: f32 = 24.0;
/// Width of a row's left accent bar.
const ACCENT_BAR_W: f32 = 3.0;
/// Height of the rule under each row — the gap between two rows.
const ROW_RULE_H: f32 = 1.0;
/// Border weight of the `[Edit]` button while its hint flash is showing.
///
/// Drawn inside the button's own rectangle, so the strip's fixed geometry is
/// untouched — see [`row_button_with_outline`].
pub(crate) const HINT_STROKE: f32 = 2.0;

pub fn show(ui: &mut egui::Ui, app: &mut crate::app::App) {
    render_header_row(ui, app);
    ui.add_space(2.0);

    handle_search_toggle(ui, app);
    if app.search_visible {
        // Decision 29: with a window open the search bar is disabled — its
        // box, the Content tick and the tag filter — but a search or a filter
        // that was active when the window opened stays active and goes on
        // filtering the list below. A click on it says why nothing happened.
        let blocked = app.window_open();
        let top = ui.cursor().top();
        ui.add_enabled_ui(!blocked, |ui| render_search_bar(ui, app));
        if blocked {
            let rect = egui::Rect::from_min_max(
                egui::pos2(ui.max_rect().left(), top),
                egui::pos2(ui.max_rect().right(), ui.cursor().top()),
            );
            if ui
                .interact(rect, ui.id().with("search_bar_blocked"), Sense::click())
                .clicked()
            {
                app.refuse_behind_window();
            }
        }
    }

    // SECURITY: `Zeroizing` — the lowercased query is a copy of what the user
    // typed into the search box, which `close_search` is careful to wipe.
    let query = zeroize::Zeroizing::new(app.search_query.to_lowercase());
    let search_content = app.search_content;

    // `OPT-02`: the index holds lowercased copies of note bodies, and only a
    // content search with something typed needs them. Any other frame drops
    // them, so the copies live exactly as long as the search that reads them.
    if !search_content || query.is_empty() {
        app.search_index.clear();
    }

    render_note_rows(ui, app, &query, search_content);
}

// ── Header row ────────────────────────────────────────────────────────────────

/// Draws `[+] [🔍] [⇅] [Edit|Save] [🗑]` across the full width of the panel.
///
/// The "N/999" counter that used to hold the right-hand end of this row is
/// gone: it was the smallest text in the window, it repeated a fact the Vault
/// Info modal already states in full, and the 32 px it reserved are what let
/// the four buttons grow to a comfortable size.
// One row's layout, left to right; it passed 100 lines when its tooltips
// became catalogue lookups, which rustfmt spreads over more lines.
#[allow(clippy::too_many_lines)]
fn render_header_row(ui: &mut egui::Ui, app: &mut crate::app::App) {
    let has_space = app
        .vault
        .as_ref()
        .is_some_and(|v| v.notes.len() < crate::notes::model::MAX_NOTES);
    let has_note = app.selected_note_id.is_some();
    let in_edit = app.edit_mode;

    let row_width = ui.available_width();
    // Zeroed for the row *and* the rule under it, and restored once both are
    // painted. `Ui::scope_builder` advances the cursor past its child by
    // `item_spacing.y` on the way out, so the gap this closes is one the scope
    // adds after the buttons — which is why it has to be zero before the scope
    // runs, not merely before the rule is allocated. The note titlebar's own
    // rule is closed against its bar the same way, for the same reason.
    let previous_gap = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let (row_rect, _) = ui.allocate_exact_size(Vec2::new(row_width, BTN_H), Sense::hover());

    // Decision 29: with a window open the five buttons are disabled, and a
    // click on the row says why instead of doing nothing. The row's own click
    // target is registered under the buttons; disabled widgets take no part in
    // hit-testing, so it is what a click on any of them reaches.
    let blocked = app.window_open();
    let blocked_click = blocked
        && ui
            .interact(row_rect, ui.id().with("header_row_blocked"), Sense::click())
            .clicked();

    let mut clicked: Option<HeaderAction> = None;

    // `allocate_ui_at_rect` was removed in egui 0.30; `scope_builder` with an
    // explicit `max_rect` is its replacement. The rectangle is what keeps the
    // five buttons on one row of exactly `LEFT_PANEL_W` — see the `const` block
    // above that asserts their widths sum to it.
    ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
        if blocked {
            ui.disable();
        }
        ui.spacing_mut().item_spacing.x = BTN_GAP;
        ui.horizontal(|ui| {
            if add_button(ui, has_space) {
                clicked = Some(HeaderAction::New);
            }
            let search_color = if app.search_visible {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_DIM
            };
            if row_button(
                ui,
                "\u{1F50D}",
                ICON_W,
                ICON_FONT,
                true,
                search_color,
                Some(theme::TEXT_PRIMARY),
                None,
            ) {
                clicked = Some(HeaderAction::ToggleSearch);
            }

            if sort_button(ui, app.note_sort_newest_first) {
                clicked = Some(HeaderAction::ToggleSort);
            }

            // In edit mode the button turns into a filled green [Save]: the one
            // control in the window that says "this is the action you are in
            // the middle of". Its label goes white, because the near-black
            // TEXT_PRIMARY is barely readable on the green.
            //
            // Out of edit mode it briefly lights up when the user has just typed
            // into a note that is not open for editing — see `App::edit_hint_until`
            // and `note_editor::render_view_mode`. The highlight is the hover
            // fill plus a heavier border in the accent: enough to catch the eye
            // at the edge of vision without moving anything, since the strip is
            // laid out at fixed widths and a growing button would shove its
            // neighbours.
            let hint = !in_edit && app.edit_hint_active();
            let (edit_label, edit_color, edit_fill) = if in_edit {
                (
                    crate::i18n::t().note_save,
                    theme::TEXT_ON_DARK,
                    Some(theme::SAVE_ACTIVE_BG),
                )
            } else if hint {
                (
                    crate::i18n::t().note_edit,
                    theme::TEXT_PRIMARY,
                    Some(theme::NOTE_HOVER_BG),
                )
            } else {
                (crate::i18n::t().note_edit, theme::TEXT_PRIMARY, None)
            };
            if row_button_with_outline(
                ui,
                edit_label,
                EDIT_W,
                EDIT_FONT,
                has_note,
                edit_color,
                None,
                edit_fill,
                Marks {
                    outlined: hint,
                    underlined: false,
                    press_outlined: true,
                },
            ) {
                clicked = Some(if in_edit {
                    HeaderAction::Save
                } else {
                    HeaderAction::Edit
                });
            }

            // Grey until it is about to be used, red the moment it is.
            if row_button(
                ui,
                "\u{1F5D1}",
                ICON_W,
                ICON_FONT,
                has_note && !in_edit,
                theme::TEXT_DIM,
                Some(theme::DANGER),
                None,
            ) {
                clicked = Some(HeaderAction::Delete);
            }
        });
    });

    // One rule under the whole row rather than a box around each button — see
    // [`ROW_UNDERLINE_H`]. Flush against the bottom of the buttons, which is
    // what the zeroed spacing above is for.
    let rule = ui.allocate_space(Vec2::new(row_width, ROW_UNDERLINE_H)).1;
    ui.painter().rect_filled(rule, 0.0, theme::BORDER);
    ui.spacing_mut().item_spacing.y = previous_gap;

    if blocked_click {
        app.refuse_behind_window();
    }
    if let Some(action) = clicked.filter(|_| !blocked) {
        apply_header_action(ui, app, action);
    }
}

/// Thickness of the rule that closes the header row.
///
/// One pixel, in [`theme::BORDER`] — which is the colour the five buttons' own
/// outlines were drawn in, so the row's weight on the page is unchanged and
/// nothing new was introduced to carry it.
///
/// The five buttons used to each wear a 1 px [`theme::BORDER`] rectangle. Five
/// boxes in a 144 px strip with 1 px between them read as five things that
/// happen to be adjacent; one line under all of them reads as one toolbar, which
/// is what it is — every button in it acts on the same note. The marks that
/// *are* per-button are untouched: the `[Edit]` hint's accent outline and the
/// `[⇅]` sort underline both still paint inside their own rectangles.
///
/// `the_header_row_is_one_underlined_unit` is what holds it.
const ROW_UNDERLINE_H: f32 = 1.0;

/// The `[+]` button. Returns `true` when clicked.
///
/// The one control in the row that *creates* something, and the only one with a
/// colour of its own. Its three states, and what each is for:
///
/// * **at rest** — the glyph in [`theme::TEXT_PRIMARY`], in the medium cut of
///   the font. Bold by default, which no other button in the row is: in a strip
///   of five glyphs the one that adds a note is the one a new user is looking
///   for, and weight is how it is found without a second colour sitting on the
///   page all the time.
/// * **hovered** — a [`theme::ADD_HOVER_BG`] wash. A light green rather than the
///   [`theme::NOTE_HOVER_BG`] grey the rest of the row hovers to, so the button
///   says "add" before it is pressed rather than only after.
/// * **pressed** — filled [`theme::ADD_PRESSED_BG`], which is one shade off the
///   hover wash rather than the dark slab it used to be, a
///   [`theme::ADD_PRESSED_STROKE`] outline, and the glyph itself
///   [`ADD_PRESS_FONT_BUMP`] larger. The glyph keeps
///   [`theme::TEXT_PRIMARY`]: it was inverted to [`theme::TEXT_ON_DARK`] for a
///   fill that is no longer dark, and a white `+` on a pale green wash is not
///   readable. So the ring and the size bump are what say the button is down,
///   and nothing about the control is repainted while it is held.
///
/// Disabled — the vault holds 999 notes — it is [`theme::DISABLED`] like every
/// other dead control in the row, with no wash and no fill: a green button that
/// refuses every click is worse than a grey one.
///
/// A function of its own rather than three more parameters on
/// [`row_button_with_outline`], which already takes nine. The rectangle is
/// allocated exactly as that function allocates its own, so the strip's width
/// arithmetic is untouched — **including the larger glyph**, which is painted
/// into the same box rather than growing it.
fn add_button(ui: &mut egui::Ui, enabled: bool) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ICON_W, BTN_H), sense);
    let hovered = enabled && resp.hovered();
    let pressed = hovered && resp.is_pointer_button_down_on();

    let painter = ui.painter();
    if pressed {
        painter.rect_filled(rect, 2.0, theme::ADD_PRESSED_BG);
        crate::ui::even_border(painter, rect, 2.0, PRESS_STROKE, theme::ADD_PRESSED_STROKE);
    } else if hovered {
        painter.rect_filled(rect, 2.0, theme::ADD_HOVER_BG);
    }

    let color = if enabled {
        theme::TEXT_PRIMARY
    } else {
        theme::DISABLED
    };
    let size = if pressed {
        ICON_FONT + ADD_PRESS_FONT_BUMP
    } else {
        ICON_FONT
    };
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        ADD_GLYPH,
        // `button_font(true, ..)` in every state: bold by default is the point,
        // so there is no lighter cut to fall back to on the way out of a hover.
        button_font(true, size),
        color,
    );

    enabled && resp.clicked()
}

/// The `[+]` glyph, named so the geometry tests measure what the row paints.
pub(crate) const ADD_GLYPH: &str = "+";

/// How much larger the `[+]` glyph is drawn while the button is held.
///
/// Small, and it has to be: the glyph is centred in a 25 × 28 px box that is
/// painted into rather than resized, so a bump big enough to be unmistakable
/// would be a bump big enough to touch the edges. One and a half points at a
/// 12 pt glyph is about an eighth, which is visible beside the four buttons that
/// do not move and still clears the box.
const ADD_PRESS_FONT_BUMP: f32 = 1.5;

/// Runs the command behind a header-row button.
///
/// Every button that changes what the panel is *doing* closes the search bar
/// first — including [🔍] itself, which then reopens it, so one click toggles.
/// [⇅] is the exception: it only reorders the rows already on screen, so
/// closing the bar would throw away a query the user is still filtering by.
fn apply_header_action(ui: &egui::Ui, app: &mut crate::app::App, action: HeaderAction) {
    if matches!(action, HeaderAction::ToggleSort) {
        app.note_sort_newest_first = !app.note_sort_newest_first;
        return;
    }
    let was_searching = app.search_visible;
    app.close_search();
    match action {
        HeaderAction::New => crate::ui::main_window::cmd_new_note(app),
        HeaderAction::ToggleSearch => {
            if !was_searching {
                app.search_visible = true;
                ui.memory_mut(|m| m.data.insert_temp(search_focus_id(), true));
            }
        }
        HeaderAction::Edit => crate::ui::main_window::cmd_edit(app),
        HeaderAction::Save => crate::ui::main_window::cmd_save(app),
        HeaderAction::Delete => crate::ui::main_window::cmd_delete_prompt(app),
        // Handled above, before the search bar is touched.
        HeaderAction::ToggleSort => {}
    }
}

/// What a click in the header row asked for.
///
/// Collected first and acted on after the row is laid out, so the handlers can
/// take `&mut App` without borrowing it across the widget closures.
#[derive(Clone, Copy)]
enum HeaderAction {
    New,
    ToggleSearch,
    ToggleSort,
    Edit,
    Save,
    Delete,
}

/// Icon of the sort-direction button: U+21C5, an up arrow beside a down arrow.
///
/// Named rather than inlined so the geometry test measures the same glyph the
/// row paints.
///
/// IBM Plex Sans does not carry this codepoint, and neither does any face egui
/// bundles by default — the button is blank without the system fallback font
/// `app::install_fonts` registers behind the bundled ones. The same is true of
/// the search button's U+1F50D. See
/// `the_sort_and_search_glyphs_resolve_through_the_system_fallback_font`.
const SORT_GLYPH: &str = "\u{21C5}";

/// One header-row button, painted by hand at an exact width.
///
/// egui's `Button` sizes itself to its text, which in a panel this narrow is
/// enough for one wide glyph to shove the next button off the row. This
/// allocates the exact rectangle instead and draws into it, so the row's
/// geometry is fixed by [`ICON_W`] / [`EDIT_W`] alone. Painting also makes the
/// hover colour exact in the same frame the pointer arrives — reading it back
/// from a `Response` would always be one frame stale.
///
/// `hover_color`, when set, replaces `color` while the pointer is over it.
/// `fill`, when set, paints a solid background in every state — the active
/// [Save] button, which has to read as filled whether or not the pointer
/// happens to be over it. Returns `true` when clicked.
///
/// A hovered label is laid out in the medium cut ([`theme::FONT_MEDIUM`])
/// rather than the regular proportional family, the same way the top bar's
/// triggers answer the pointer: egui applies no synthetic bold, so a heavier
/// label has to come from a real family. The button widths above leave room
/// for the wider text — `the_header_row_labels_fit_their_buttons` measures
/// both cuts.
#[allow(clippy::too_many_arguments)]
fn row_button(
    ui: &mut egui::Ui,
    text: &str,
    width: f32,
    font_size: f32,
    enabled: bool,
    color: Color32,
    hover_color: Option<Color32>,
    fill: Option<Color32>,
) -> bool {
    row_button_with_outline(
        ui,
        text,
        width,
        font_size,
        enabled,
        color,
        hover_color,
        fill,
        Marks::NONE,
    )
}

/// The `[⇅]` sort-direction button. Returns `true` when clicked.
///
/// Newest-first is the resting state, so the arrow is dimmed there and goes
/// near-black once the list is showing the older end — and, now, carries a 1 px
/// underline. The colour alone used to be the only signal, and dim grey against
/// near-black on a 12 px glyph is not a state anyone reads; the underline is the
/// signal and the colour rule is unchanged beside it.
///
/// Present in oldest-first, absent in newest-first: the default is the unmarked
/// one, so nothing is marked until the user has changed something.
fn sort_button(ui: &mut egui::Ui, newest_first: bool) -> bool {
    let oldest_first = !newest_first;
    let color = if oldest_first {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_DIM
    };
    row_button_marked(
        ui,
        SORT_GLYPH,
        ICON_W,
        ICON_FONT,
        color,
        Some(theme::TEXT_PRIMARY),
        oldest_first,
    )
}

/// [`row_button`] with the underline the `[⇅]` button wears in oldest-first
/// order. Always enabled, never filled.
fn row_button_marked(
    ui: &mut egui::Ui,
    text: &str,
    width: f32,
    font_size: f32,
    color: Color32,
    hover_color: Option<Color32>,
    underlined: bool,
) -> bool {
    row_button_with_outline(
        ui,
        text,
        width,
        font_size,
        true,
        color,
        hover_color,
        None,
        Marks {
            outlined: false,
            underlined,
            press_outlined: false,
        },
    )
}

/// The three marks a header-row button can wear, none of which changes its
/// rectangle.
///
/// A struct rather than three more `bool` parameters on a function that already
/// takes eight: at that width a call site is a row of bare `true`/`false` whose
/// order nothing checks.
#[derive(Clone, Copy)]
struct Marks {
    /// The `[Edit]` hint flash: the border in the accent at double weight.
    outlined: bool,
    /// The `[⇅]` sort-direction state: a 1 px bar under the glyph.
    underlined: bool,
    /// The `[Edit]` button's press: the thinnest possible border in the accent,
    /// and the only mark in the row that answers a click.
    ///
    /// `[Edit]` is the one button here that takes the user somewhere — the row's
    /// other four act and are done — and it is the one that was left with no
    /// press feedback at all when the dark grey press fill came out of this
    /// function. A 1 px line in [`theme::GOLD`] is what it has instead: the
    /// accent the application already uses to pick something out, at a weight
    /// that cannot read as the slab of colour it replaced. Half the weight of
    /// the hint flash's [`HINT_STROKE`], deliberately — the two are the same
    /// colour on the same button and the louder one is the one the user did not
    /// ask for.
    press_outlined: bool,
}

impl Marks {
    /// No mark at all — what every button wears nearly all of the time.
    const NONE: Self = Self {
        outlined: false,
        underlined: false,
        press_outlined: false,
    };
}

/// [`row_button`] plus the [`Marks`] a button can wear.
///
/// Used for the `[Edit]` hint flash and the `[⇅]` sort-direction underline. Both
/// marks are painted *inside* the button's own rectangle rather than around it:
/// the header strip is solved to exactly the panel width, so a button that grew
/// by even a pixel while marked would push the delete button off the edge of the
/// panel. The compile-time assertion at the top of this file is what holds that
/// width, and it goes on holding because nothing here touches the rectangle.
#[allow(clippy::too_many_arguments)]
fn row_button_with_outline(
    ui: &mut egui::Ui,
    text: &str,
    width: f32,
    font_size: f32,
    enabled: bool,
    color: Color32,
    hover_color: Option<Color32>,
    fill: Option<Color32>,
    marks: Marks,
) -> bool {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, BTN_H), sense);
    let hovered = enabled && resp.hovered();
    let pressed = hovered && resp.is_pointer_button_down_on();

    let fg = if !enabled {
        theme::DISABLED
    } else if hovered {
        hover_color.unwrap_or(color)
    } else {
        color
    };

    let painter = ui.painter();
    // **A press paints no fill of its own.** It used to: an unfilled button went
    // [`theme::TRIGGER_PRESSED_BG`] — the near-black grey the top bar flashes
    // under a held trigger — and the filled [Save] took a translucent wash of
    // the same grey over its green. On the top bar that colour is a light flash
    // on a near-black strip; in this row it was a dark slab under a 12 px glyph
    // on a light panel, which is a different thing altogether and read as the
    // button having been disabled rather than pressed. What is left is the
    // resting colour, the hover fill, and — on `[Edit]` alone — the accent
    // outline below, which says "this one is being pressed" without repainting
    // the button.
    //
    // The `[+]` button is not here and keeps its own three states: its press is
    // a *green* fill, which is the one press in the row that was never the grey
    // this is about. See [`add_button`].
    if let Some(fill) = fill {
        // A filled button keeps its fill under the pointer and under the press:
        // the fill is what says the action is in progress, and nothing else in
        // the row is allowed to tint it.
        painter.rect_filled(rect, 2.0, fill);
    } else if hovered {
        painter.rect_filled(rect, 2.0, theme::NOTE_HOVER_BG);
    }
    // The faint per-button outline is gone: the row is closed by one rule under
    // all five of them — see [`ROW_UNDERLINE_H`]. What is left here is the one
    // outline that carries *state* rather than shape, the `[Edit]` hint's
    // accent ring, which is painted only while the hint is armed.
    //
    // Drawn inside the button's rectangle, never across its edge: the header
    // strip ends exactly where the button does, above and below, and cut the
    // outer half of the line off there (`BUG-66`). The rectangle, which the
    // row's width arithmetic depends on, is neither grown nor moved.
    if marks.outlined {
        crate::ui::even_border(painter, rect, 2.0, HINT_STROKE, theme::GOLD);
    } else if marks.press_outlined && pressed {
        // The press mark, on the same edges and in the same colour as the hint
        // flash at half its weight — and never both at once, because two gold
        // rings a pixel apart on one 25 × 28 px button is not a second state,
        // it is a thicker ring.
        crate::ui::even_border(painter, rect, 2.0, PRESS_STROKE, theme::GOLD);
    }
    let glyph = painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        button_font(hovered, font_size),
        fg,
    );
    if marks.underlined {
        // Under the **glyph**, not under the button. A 1 px bar spanning the
        // glyph's own width, in whatever colour the glyph is currently painted
        // in, sitting at the bottom of its laid-out box — which is a couple of
        // pixels under the baseline and, on a 25 × 28 px control, still
        // [`UNDERLINE_CLEARANCE`] clear of the button's bottom edge. Drawn at the
        // bottom edge instead it would read as a border on one side of the
        // button rather than as an underline on the glyph.
        //
        // Painted, not allocated: the rectangle above is what the header strip's
        // width arithmetic depends on, and this touches none of it.
        let y = glyph.bottom().round();
        painter.rect_filled(
            egui::Rect::from_min_max(
                egui::pos2(glyph.left(), y),
                egui::pos2(glyph.right(), y + UNDERLINE_H),
            ),
            0.0,
            fg,
        );
    }

    enabled && resp.clicked()
}

/// Thickness of the `[⇅]` sort-direction underline.
const UNDERLINE_H: f32 = 1.0;

/// The least clear space the `[⇅]` underline must leave between itself and the
/// rule that closes the header row.
///
/// Checked by `the_sort_underline_sits_under_the_glyph_not_at_the_button_edge`,
/// which measures it against [`ROW_UNDERLINE_H`]'s rule now that the buttons
/// have no outlines of their own. A bar drawn at the bottom of the row reads as
/// part of that rule, which is the mistake this number exists to keep the design
/// out of; the glyph is centred in a 28 px control and its laid-out box is about
/// 16 px tall, so there is roughly 6 px to spare and 3 is a floor rather than a
/// target.
#[cfg(test)]
const UNDERLINE_CLEARANCE: f32 = 3.0;

/// The font a header-row label is laid out in: the medium cut while hovered,
/// the regular proportional family otherwise.
///
/// Kept as a function so the geometry test can measure exactly what the row
/// paints in either state.
fn button_font(hovered: bool, font_size: f32) -> egui::FontId {
    if hovered {
        egui::FontId::new(font_size, egui::FontFamily::Name(theme::FONT_MEDIUM.into()))
    } else {
        egui::FontId::proportional(font_size)
    }
}

// ── Search bar ────────────────────────────────────────────────────────────────

/// Ctrl+F toggles the bar; Escape closes it. Returns nothing — both act on
/// `app` directly.
/// Ctrl+F is matched on the **physical** key position, like every other binding
/// in [`crate::ui::main_window::shortcuts`].
///
/// BUG FIX: this was `InputState::consume_key`, whose parameter is named
/// `logical_key` — it matches the character the active layout produces. Every
/// other shortcut in the application moved to `consume_physical` for that
/// reason; this one did not, so on a Cyrillic or Greek layout Ctrl+F was the
/// single binding in the table that still did not work, under a footnote saying
/// they all follow key positions.
///
/// Escape needs no such treatment: it is a named key and carries no character.
fn handle_search_toggle(ui: &mut egui::Ui, app: &mut crate::app::App) {
    let modal_open = app.active_dialog != crate::app::ActiveDialog::None;
    if !modal_open
        && crate::ui::main_window::consume_physical(ui.ctx(), egui::Modifiers::CTRL, egui::Key::F)
    {
        if app.search_visible {
            app.close_search();
        } else {
            app.search_visible = true;
            ui.memory_mut(|m| m.data.insert_temp(search_focus_id(), true));
        }
    }
    if app.search_visible && !modal_open && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.close_search();
    }
}

/// Memory key for "focus the search box on the frame it opens".
fn search_focus_id() -> egui::Id {
    egui::Id::new("note_search_wants_focus")
}

fn render_search_bar(ui: &mut egui::Ui, app: &mut crate::app::App) {
    let search_resp = crate::ui::dialogs::text_edit_with_hint(
        ui,
        egui::TextEdit::singleline(&mut app.search_query)
            .id(egui::Id::new("note_search"))
            .font(egui::FontId::proportional(11.0))
            .hint_text(crate::i18n::t().search_hint)
            .desired_width(f32::INFINITY),
    );
    // B9: focus the search box only on the frame it opens.
    //
    // Requesting focus every frame pulled the caret out of whatever else had
    // it — with the search bar open, neither the new-note dialog's title box
    // nor the editor could be typed into.
    let wants_focus = ui
        .memory(|m| m.data.get_temp::<bool>(search_focus_id()))
        .unwrap_or(false);
    if wants_focus {
        search_resp.request_focus();
        ui.memory_mut(|m| m.data.remove::<bool>(search_focus_id()));
    }

    ui.add_space(1.0);
    render_filter_row(ui, app);
    notice_when_content_search_is_switched_on(ui, app);
    ui.add_space(1.0);
    ui.add(egui::Separator::default().horizontal().spacing(1.0));
}

/// The search bar's second row: the "Content" checkbox, then the tag filter and
/// the `×` that clears it.
///
/// Laid out from fixed widths inside one allocated row — see the compile-time
/// check at the top of this file — so the filter cannot push past the panel
/// edge however long a tag name is.
///
/// The filter is a trigger for the same tag menu the titlebar opens
/// (`main_window::section_picker`), with "All tags" in place of "No tag". With
/// no tag picked it says `t().filter_all_label`; with one it says `#Name` in the
/// tag's colour, and the `×` beside it clears it in one click. The menu's own
/// "All tags" is the second way to clear it, and closing the search bar — Escape,
/// a note click, a header button — is the third, because `App::close_search`
/// resets it with the query and the "Content" box.
fn render_filter_row(ui: &mut egui::Ui, app: &mut crate::app::App) {
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FILTER_ROW_H),
        Sense::hover(),
    );

    // The checkbox, in its own slot. A child `Ui` rather than a scope, so the
    // row's own cursor is not moved by it: the row was allocated whole above.
    let content_rect = egui::Rect::from_min_size(row.min, Vec2::new(CONTENT_BOX_W, FILTER_ROW_H));
    let mut content_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(content_rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    content_ui.checkbox(
        &mut app.search_content,
        RichText::new(crate::i18n::t().search_content)
            .size(FILTER_FONT)
            .color(theme::TEXT_DIM),
    );

    // The filter's trigger.
    let filter_rect = egui::Rect::from_min_size(
        egui::pos2(content_rect.right() + FILTER_GAP, row.top()),
        Vec2::new(FILTER_W, FILTER_ROW_H),
    );
    let trigger = ui.interact(
        filter_rect,
        egui::Id::new("note_search_section_trigger"),
        Sense::click(),
    );
    let current = app.search_section;
    let (label, color) = match current {
        Some(section) => (
            zeroize::Zeroizing::new(format!(
                "#{}",
                app.vault
                    .as_ref()
                    .map_or(section.default_name(), |v| v.section_names.name(section))
            )),
            theme::section_color(section),
        ),
        None => (
            zeroize::Zeroizing::new(crate::i18n::t().filter_all_label.to_owned()),
            theme::TEXT_DIM,
        ),
    };
    if trigger.hovered() {
        ui.painter()
            .rect_filled(filter_rect, 2.0, theme::NOTE_HOVER_BG);
    }
    // The `▾` takes a fixed slot at the right; the label gets the rest.
    let arrow_w = 9.0;
    let galley = crate::ui::main_window::section_galley(
        ui,
        &label,
        FILTER_FONT,
        color,
        FILTER_W - arrow_w - 4.0,
    );
    ui.painter().galley(
        egui::pos2(
            filter_rect.left() + 2.0,
            filter_rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    // Painted rather than written: U+25BE is not in IBM Plex, and a menu
    // arrow should not depend on the fallback face. Three points, as egui's own
    // combo box draws its own.
    let tip = egui::pos2(
        filter_rect.right() - arrow_w / 2.0,
        filter_rect.center().y + 2.0,
    );
    ui.painter().add(egui::Shape::convex_polygon(
        vec![
            tip + egui::vec2(-3.0, -4.0),
            tip + egui::vec2(3.0, -4.0),
            tip,
        ],
        theme::TEXT_DIM,
        Stroke::NONE,
    ));
    let trigger = trigger.on_hover_text(crate::i18n::t().filter_tag_tooltip);
    if let Some(picked) = crate::ui::main_window::section_picker(
        ui,
        app,
        &trigger,
        "note_search_section_filter",
        current,
        crate::i18n::t().filter_all_label,
    ) {
        app.search_section = picked.0;
    }

    // The `×`, only while a tag is picked.
    if current.is_some() {
        let clear_rect = egui::Rect::from_min_size(
            egui::pos2(filter_rect.right(), row.top()),
            Vec2::new(FILTER_CLEAR_W, FILTER_ROW_H),
        );
        if filter_clear_button(ui, clear_rect) {
            app.search_section = None;
        }
    }
}

/// The filter's `×`. Returns `true` when clicked.
///
/// Painted into its exact slot, as everything in the row is, and lit under the
/// pointer the way the header row's buttons are.
fn filter_clear_button(ui: &egui::Ui, rect: egui::Rect) -> bool {
    let clear = ui.interact(
        rect,
        egui::Id::new("note_search_section_clear"),
        Sense::click(),
    );
    let fg = if clear.hovered() {
        ui.painter().rect_filled(rect, 2.0, theme::NOTE_HOVER_BG);
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_DIM
    };
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        FILTER_CLEAR_GLYPH,
        egui::FontId::proportional(FILTER_FONT + 2.0),
        fg,
    );
    clear
        .on_hover_text(crate::i18n::t().filter_clear_tooltip)
        .clicked()
}

/// Says what the "Content" checkbox costs, on the frame it is ticked.
///
/// SECURITY: ticking it makes [`ContentIndex`] hold a lowercased copy of every
/// note's decrypted body for as long as a content search is typed — see
/// [`matches_query`]. The copies are `Zeroizing`, are dropped the moment the box
/// is unticked or the query emptied, and the box resets to off every time the
/// bar closes, so the exposure is bounded; but nothing on screen used to say
/// that leaving the bar open keeps a second copy of the whole vault in memory.
///
/// Once per activation, not once per frame: the previous state is kept in egui's
/// temporary memory and compared. The marker also tracks the switch *off*, so the
/// next tick fires again.
fn notice_when_content_search_is_switched_on(ui: &egui::Ui, app: &mut crate::app::App) {
    let marker = egui::Id::new("note_search_content_on");
    let was_on = ui
        .memory(|m| m.data.get_temp::<bool>(marker))
        .unwrap_or(false);
    let now_on = app.search_content;
    if now_on && !was_on {
        app.set_status_for(
            crate::i18n::t().content_search_notice,
            crate::app::SECURITY_NOTICE_SECS,
        );
    }
    if was_on != now_on {
        ui.memory_mut(|m| m.data.insert_temp(marker, now_on));
    }
}

// ── Note list ─────────────────────────────────────────────────────────────────

/// Renders the scrollable, filtered list of note rows.
///
/// Uses `show_rows` rather than a plain `show`: at the 999-note limit the old
/// loop allocated and painted a widget for every note on every frame, almost
/// all of them outside the viewport. `show_rows` hands back only the visible
/// range, so the per-frame cost is bounded by the panel height instead of the
/// vault size.
fn render_note_rows(
    ui: &mut egui::Ui,
    app: &mut crate::app::App,
    query: &str,
    search_content: bool,
) {
    // Collect matching notes first: the row closure needs `app` mutably, so the
    // immutable borrow of `vault` has to be finished before it runs.
    //
    // The list is ordered by `modified_at`, newest first by default and oldest
    // first once [⇅] has been pressed — not by the vector order the vault
    // happens to hold, which is creation order. `sort_by_key` is stable, and
    // `Reverse` inverts the key rather than the comparison, so notes sharing a
    // timestamp (a freshly imported batch, or a vault whose clock never
    // advanced) keep that vector order among themselves in both directions.
    let section_filter = app.search_section;
    let note_ids: Vec<[u8; 16]> = {
        let Some(vault) = &app.vault else { return };
        let index = &mut app.search_index;
        let mut matching: Vec<&crate::notes::model::Note> = vault
            .notes
            .iter()
            // The tag filter first, when one is picked: only that tag's notes,
            // and a note it excludes costs the content search nothing.
            .filter(|n| section_filter.is_none_or(|s| n.section == Some(s)))
            .filter(|n| matches_query(n, query, search_content, index))
            .collect();
        index.forget_unvisited();
        if app.note_sort_newest_first {
            matching.sort_by_key(|n| std::cmp::Reverse(n.modified_at));
        } else {
            matching.sort_by_key(|n| n.modified_at);
        }
        matching.into_iter().map(|n| n.id).collect()
    };

    // Must match what `render_single_note_row` allocates, or `show_rows` scrolls
    // to the wrong offset: the row plus the 1 px separator drawn under it.
    let row_height = ROW_H + 1.0;

    egui::ScrollArea::vertical()
        .auto_shrink([false; 2])
        .show_rows(ui, row_height, note_ids.len(), |ui, row_range| {
            // `show_rows` positions the visible slice at `row_height * first`,
            // so the real pitch has to equal `row_height` exactly or the rows
            // drift away from the scroll offset. egui's default item spacing
            // would add ~3 px between rows; pin it to the 1 px the separator
            // occupies.
            ui.spacing_mut().item_spacing.y = 1.0;
            for i in row_range {
                let id = note_ids[i];
                // The title is cloned for the rows actually on screen, not for
                // every note in the vault: the filter pass above used to clone
                // all 999 titles — 999 heap allocations of decrypted text per
                // frame — to hand roughly twenty of them to the renderer.
                let (title, section) = row_of(app, id);
                let title = zeroize::Zeroizing::new(title);
                render_single_note_row(ui, app, id, &title, section);
            }
        });
}

/// Returns `true` when `note` matches the (already lowercased) search `query`.
///
/// Titles are always searched; `search_content` widens the match to the note
/// body, which is what the "Content" checkbox controls. A title is at most
/// [`crate::notes::model::MAX_TITLE_LEN`] characters and is lowercased here on
/// every frame; a body can be [`crate::notes::model::MAX_CONTENT_LEN`], and its
/// lowercased form comes out of `index`, which recomputes it only when the body
/// changed.
///
/// SECURITY: the lowercased title is `Zeroizing`, and so is everything
/// [`ContentIndex`] holds.
fn matches_query(
    note: &crate::notes::model::Note,
    query: &str,
    search_content: bool,
    index: &mut ContentIndex,
) -> bool {
    if query.is_empty() {
        return true;
    }
    if zeroize::Zeroizing::new(note.title.to_lowercase()).contains(query) {
        // Still visited: a note whose title matches keeps its indexed body, or
        // the next keystroke that stops matching the title would pay for the
        // body again.
        if search_content {
            index.touch(&note.id);
        }
        return true;
    }
    search_content && index.lowercased(note).contains(query)
}

/// `OPT-02`: the lowercased body of every note a content search reads, kept
/// from one frame to the next.
///
/// A content search used to lowercase every note's whole body on every frame —
/// each keystroke, each mouse move, each tick of the auto-lock countdown. For a
/// full vault in Cyrillic that was ~185 ms a frame, because `str::to_lowercase`
/// has a fast path for ASCII only (ARCHITECTURE.md §17).
///
/// **Why the key is the body itself.** A cached answer is only as good as the
/// signal that it went stale, and a "the notes changed" counter is a signal
/// every mutation site has to remember to send: one that forgets shows a search
/// result for text that is no longer there. So each entry keeps the exact body
/// it was computed from, and a lookup compares it with the note's body as it is
/// now. Equal bytes are the only thing that reuses an entry, which no edit path
/// — present or future, in the editor, an import, an undo or a restore — can get
/// around. The comparison is a `memcmp`, a few milliseconds for a full vault,
/// against the Unicode case mapping it replaces.
///
/// SECURITY: every string held here is decrypted note content, so each one is
/// `Zeroizing` and an entry is replaced whole rather than written into — a
/// reused `String` that grew would leave its old buffer unwiped. The index is
/// emptied by [`crate::app::App::close_search`], on every frame that is not a
/// typed content search (see [`show`]), and by `App::zeroize_secrets` on lock
/// and on drop. An entry for a note no longer in the vault, or no longer passing
/// the tag filter, is dropped at the end of the frame that stopped reading it.
#[derive(Default)]
pub struct ContentIndex {
    entries: std::collections::HashMap<[u8; 16], IndexedBody>,
}

/// One note's body, and its lowercased form.
struct IndexedBody {
    /// The body exactly as it was when `lowercased` was computed from it.
    source: zeroize::Zeroizing<String>,
    lowercased: zeroize::Zeroizing<String>,
    /// Read on the current frame; cleared by [`ContentIndex::forget_unvisited`].
    visited: bool,
}

impl ContentIndex {
    /// `note`'s body, lowercased — recomputed only if the body changed since the
    /// last time it was asked for.
    fn lowercased(&mut self, note: &crate::notes::model::Note) -> &str {
        let entry = self
            .entries
            .entry(note.id)
            .and_modify(|e| {
                if e.source.as_str() != note.content.as_str() {
                    *e = IndexedBody::of(&note.content);
                }
            })
            .or_insert_with(|| IndexedBody::of(&note.content));
        entry.visited = true;
        entry.lowercased.as_str()
    }

    /// Keeps `id`'s entry, if it has one, past the end of this frame.
    fn touch(&mut self, id: &[u8; 16]) {
        if let Some(entry) = self.entries.get_mut(id) {
            entry.visited = true;
        }
    }

    /// Drops every entry this frame did not read, and unmarks the rest.
    fn forget_unvisited(&mut self) {
        self.entries.retain(|_, e| std::mem::take(&mut e.visited));
    }

    /// Drops every entry. Each one wipes its strings as it goes.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// How many notes have an indexed body. Private, and for this file's tests.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

impl IndexedBody {
    fn of(content: &str) -> Self {
        Self {
            source: zeroize::Zeroizing::new(content.to_owned()),
            lowercased: zeroize::Zeroizing::new(content.to_lowercase()),
            visited: true,
        }
    }
}

/// Looks up the title and tag of the note with `id`, or an empty title and no
/// tag if it is gone.
fn row_of(app: &crate::app::App, id: [u8; 16]) -> (String, Option<crate::notes::model::Section>) {
    app.vault
        .as_ref()
        .and_then(|v| v.notes.iter().find(|n| n.id == id))
        .map_or_else(|| (String::new(), None), |n| (n.title.clone(), n.section))
}

/// The colour of a row's left accent bar, or `None` for no bar.
///
/// **A tagged note's bar is its tag's colour, selected or not** — the list shows
/// at a glance which notes are in which tag. An untagged note's bar is what it
/// always was: the navy [`theme::NOTE_SELECTED_BAR`] on the selected row, and
/// nothing otherwise. The selection is still the grey background, untouched;
/// the bar says the tag, not the selection.
fn accent_bar(section: Option<crate::notes::model::Section>, is_selected: bool) -> Option<Color32> {
    match section {
        Some(section) => Some(theme::section_color(section)),
        None if is_selected => Some(theme::NOTE_SELECTED_BAR),
        None => None,
    }
}

/// Draws one note row: background, accent bar, truncated title, and the click
/// handling that switches the selected note.
///
/// The whole row rectangle is the click target, and hovering only tints the
/// background — no tooltip, no overlay.
fn render_single_note_row(
    ui: &mut egui::Ui,
    app: &mut crate::app::App,
    id: [u8; 16],
    title: &str,
    section: Option<crate::notes::model::Section>,
) {
    let is_selected = app.selected_note_id == Some(id);

    let response = ui.allocate_response(Vec2::new(ui.available_width(), ROW_H), Sense::click());

    let fill = if is_selected {
        theme::NOTE_SELECTED_BG
    } else if response.hovered() {
        theme::NOTE_HOVER_BG
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(response.rect, 0.0, fill);

    // Left accent bar: the tag's colour on a tagged row, the selection's navy
    // on an untagged selected row — see [`accent_bar`].
    //
    // A filled rectangle exactly [`ACCENT_BAR_W`] wide inside the row's left
    // edge. It was a 3 px line *centred on* that edge, which put 1.5 px of it
    // outside the row and both its long edges on half pixels, smeared by
    // anti-aliasing (Part 1.3, deviation table).
    if let Some(bar) = accent_bar(section, is_selected) {
        ui.painter().rect_filled(
            egui::Rect::from_min_size(
                response.rect.left_top(),
                Vec2::new(ACCENT_BAR_W, response.rect.height()),
            ),
            0.0,
            bar,
        );
    }

    // B1: the title is painted, not added as a `Label`.
    //
    // A truncated `Label` is a widget, and egui gives a clipped one an
    // automatic tooltip carrying the full text — so hovering a row popped up a
    // box over the editor, which is exactly what this panel is supposed not to
    // do. Painting draws the same text with no widget, no interaction and no
    // tooltip; the clip rectangle stops it at the panel's inner edge,
    // [`LABEL_INSET_R`] short of the row's right side. The click target is
    // unchanged: it is the whole `response.rect` allocated above.
    let label_rect = egui::Rect::from_min_max(
        response.rect.left_top() + egui::vec2(LABEL_INSET_L, 0.0),
        response.rect.right_bottom() - egui::vec2(LABEL_INSET_R, 0.0),
    );
    ui.painter()
        .with_clip_rect(label_rect.intersect(ui.clip_rect()))
        .text(
            label_rect.left_center(),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(ROW_FONT),
            theme::TEXT_PRIMARY,
        );

    // Row separator: the one pixel row between this row and the next, filled.
    // It was a 1 px line centred on the row's bottom edge — half over the row,
    // half over the gap, anti-aliased across both (Part 1.3, deviation table).
    ui.painter().rect_filled(
        egui::Rect::from_min_max(
            response.rect.left_bottom(),
            response.rect.right_bottom() + Vec2::new(0.0, ROW_RULE_H),
        ),
        0.0,
        theme::BORDER,
    );

    if response.clicked() {
        // Decision 29: a window does not close the search, so neither does a
        // note picked from beside one.
        if !app.window_open() {
            app.close_search();
        }
        // Switching notes while editing used to discard the edit in silence;
        // `switch_to_note` opens the Unsaved Changes dialog instead and moves
        // the selection once the user has answered it.
        crate::ui::main_window::switch_to_note(app, id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::main_window::LEFT_PANEL_W;

    /// A context carrying the application's fonts, so text is measured in the
    /// face the window actually renders.
    fn app_ctx() -> egui::Context {
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        ctx
    }

    fn text_width(ctx: &egui::Context, text: &str, size: f32) -> f32 {
        text_width_in(ctx, text, &egui::FontId::proportional(size))
    }

    // ── Ctrl+F on any keyboard layout ────────────────────────────────────────

    /// Runs one main-window frame carrying `event` and reports whether the
    /// search bar opened.
    fn ctrl_f_opens_search(logical: egui::Key, physical: Option<egui::Key>) -> bool {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.vault = Some(crate::notes::model::VaultPayload::new(0));
        app.screen = crate::app::AppScreen::Main;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![egui::Event::Key {
                key: logical,
                physical_key: physical,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::CTRL,
            }],
            ..Default::default()
        };
        let _ =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)));
        app.search_visible
    }

    /// BUG FIX: Ctrl+F was the one binding still dispatched on the *logical*
    /// key, so on a Cyrillic or Greek layout it was the one entry in the
    /// shortcut table that did not work — under a footnote saying every shortcut
    /// follows physical key positions.
    ///
    /// `Key::Z` stands in for whatever such a layout puts on the F position;
    /// what matters is that it is not `Key::F`.
    #[test]
    fn the_search_toggle_fires_on_the_physical_key_position() {
        assert!(ctrl_f_opens_search(egui::Key::Z, Some(egui::Key::F)));
        // …and the ordinary Latin case, where the two agree.
        assert!(ctrl_f_opens_search(egui::Key::F, Some(egui::Key::F)));
    }

    /// The converse: a layout that produces "f" from some other position must
    /// not open the search bar, and an event with no physical key matches
    /// nothing rather than falling back to the layout-dependent one.
    #[test]
    fn the_search_toggle_ignores_the_logical_key_it_used_to_match() {
        assert!(!ctrl_f_opens_search(egui::Key::F, Some(egui::Key::Z)));
        assert!(!ctrl_f_opens_search(egui::Key::F, None));
    }

    /// Width of `text` laid out in `font`, measured on the application's fonts.
    fn text_width_in(ctx: &egui::Context, text: &str, font: &egui::FontId) -> f32 {
        let mut width = 0.0_f32;
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                width = ui
                    .fonts_mut(|f| f.layout_no_wrap(text.to_owned(), font.clone(), Color32::BLACK))
                    .size()
                    .x;
            });
        }));
        width
    }

    /// The five buttons are laid out at fixed widths, so the row either fits
    /// the panel or one of them is drawn off the edge of it.
    ///
    /// The same sum is asserted at compile time next to the constants; this
    /// repeats it against `main_window`'s own `LEFT_PANEL_W` rather than the
    /// copy the `const` block has to keep.
    #[test]
    fn the_header_row_buttons_fit_the_panel() {
        let strip = 4.0_f32.mul_add(ICON_W, EDIT_W) + 4.0 * BTN_GAP;
        assert!(
            strip <= LEFT_PANEL_W,
            "the header strip needs {strip} px of the {LEFT_PANEL_W} the panel has"
        );
        // Five buttons, not four: a regression that drops one would otherwise
        // pass the width check with room to spare.
        assert!(
            strip > 3.0_f32.mul_add(ICON_W, EDIT_W) + 3.0 * BTN_GAP,
            "the strip is sized for fewer than five buttons"
        );
    }

    /// What a header-row label must keep clear of its button's side: the
    /// heaviest line painted inside that button, less half a pixel, which is
    /// blank at the ends of a laid-out label. `[Edit]` wears the hint ring;
    /// `[Save]` wears no ring at all, and keeps 1 px so as not to touch the
    /// edge of its fill. A label that touches either reads as cut.
    fn label_inset(label: &str) -> f32 {
        if label == crate::i18n::t().note_save {
            1.0
        } else {
            HINT_STROKE - 0.5
        }
    }

    /// Each button's label has to fit the slot it is painted into, or the
    /// painter runs it over its neighbours: `row_button_with_outline` centres
    /// it on the button with `painter.text`, clipped only by the panel. In the
    /// hovered medium cut as well as the resting one, since hovering swaps the
    /// family and the medium face is wider — and a press is a hover with the
    /// button held, in the same cut.
    ///
    /// Every language, both labels (`[Edit]` and edit mode's `[Save]`). This
    /// used to measure the English literals alone, which is how the Ukrainian
    /// "Редагувати" (59 px in a 40 px button) shipped: the general fit test
    /// compared text with its clip rectangle, the panel, and this one never
    /// looked at a translation. Changed on purpose — see
    /// `header_labels_paint_inside_their_buttons_in_every_state` for the same
    /// check on what is actually painted.
    #[test]
    fn the_header_row_labels_fit_their_buttons() {
        let ctx = app_ctx();
        for hovered in [false, true] {
            let state = if hovered { "hovered" } else { "resting" };
            for lang in crate::i18n::Lang::ALL {
                crate::i18n::set(lang);
                let c = lang.catalogue();
                for label in [c.note_edit, c.note_save] {
                    let room = EDIT_W - 2.0 * label_inset(label);
                    let w = text_width_in(&ctx, label, &button_font(hovered, EDIT_FONT));
                    assert!(
                        w <= room,
                        "{lang:?} [{label}] is {w} px wide {state}; the {EDIT_W} px \
                         button has {room} px of label"
                    );
                }
            }
            crate::i18n::set(crate::i18n::Lang::En);
            for glyph in ["+", "\u{1F50D}", SORT_GLYPH, "\u{1F5D1}"] {
                let w = text_width_in(&ctx, glyph, &button_font(hovered, ICON_FONT));
                assert!(
                    w <= ICON_W,
                    "the glyph {glyph:?} is {w} px wide {state} in a {ICON_W} px button"
                );
            }
        }
    }

    /// What the header row actually paints for `[Edit]` / `[Save]`, in every
    /// state a user can put it in, in every language: at rest, under the
    /// pointer, held down, and — for `[Edit]` — while the typing hint is lit.
    /// The label has to be painted in the state's own cut (the medium face
    /// under the pointer, so the hover really happened) and inside the button
    /// with [`label_inset`] to spare.
    ///
    /// The button is centred on its label (`painter.text` at the rectangle's
    /// centre), so its rectangle is the [`EDIT_W`] × [`BTN_H`] one around the
    /// label's centre.
    #[test]
    fn header_labels_paint_inside_their_buttons_in_every_state() {
        #[derive(Clone, Copy, Debug)]
        enum Pointer {
            Away,
            Over,
            Held,
        }
        let label_run = |shapes: &[egui::epaint::ClippedShape], label: &str| {
            shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == label => Some((
                        t.galley.rect.translate(t.pos.to_vec2()),
                        t.galley
                            .job
                            .sections
                            .first()
                            .map(|s| s.format.font_id.family.clone()),
                    )),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("[{label}] was never painted"))
        };
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let c = lang.catalogue();
            for (label, editing, hint) in [
                (c.note_edit, false, false),
                (c.note_edit, false, true),
                (c.note_save, true, false),
            ] {
                for pointer in [Pointer::Away, Pointer::Over, Pointer::Held] {
                    let ctx = app_ctx();
                    let mut app = app_with_selected_note(&ctx);
                    app.edit_mode = editing;
                    let arm = |app: &mut crate::app::App| {
                        if hint {
                            app.edit_hint_until =
                                Some(std::time::Instant::now() + std::time::Duration::from_mins(1));
                        }
                    };
                    arm(&mut app);
                    let (at_rest, _) = label_run(&main_frame(&ctx, &mut app), label);
                    let centre = at_rest.center();
                    let events = match pointer {
                        Pointer::Away => Vec::new(),
                        Pointer::Over => vec![egui::Event::PointerMoved(centre)],
                        Pointer::Held => vec![
                            egui::Event::PointerMoved(centre),
                            egui::Event::PointerButton {
                                pos: centre,
                                button: egui::PointerButton::Primary,
                                pressed: true,
                                modifiers: egui::Modifiers::default(),
                            },
                        ],
                    };
                    // Two frames, as in `row_button_paint`: a hover takes on
                    // the frame after the pointer arrives.
                    let mut shapes = Vec::new();
                    for _ in 0..2 {
                        arm(&mut app);
                        let input = egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::Vec2::new(599.0, 414.0),
                            )),
                            events: events.clone(),
                            ..Default::default()
                        };
                        shapes = crate::app::settled(
                            ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)),
                        )
                        .shapes;
                    }
                    let (run, family) = label_run(&shapes, label);
                    let medium = egui::FontFamily::Name(theme::FONT_MEDIUM.into());
                    assert_eq!(
                        family.as_ref() == Some(&medium),
                        !matches!(pointer, Pointer::Away),
                        "{lang:?} [{label}] {pointer:?}: painted in {family:?}"
                    );
                    let button = egui::Rect::from_center_size(centre, Vec2::new(EDIT_W, BTN_H));
                    let room = button.shrink2(Vec2::new(label_inset(label), 0.0));
                    assert!(
                        room.expand(0.01).contains_rect(run),
                        "{lang:?} [{label}] {pointer:?} hint={hint}: the label spans \
                         {:.1}..{:.1}, the button's label room {:.1}..{:.1}",
                        run.left(),
                        run.right(),
                        room.left(),
                        room.right()
                    );
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// Whether `glyph` lays out as the replacement box rather than as itself.
    ///
    /// U+E000 is the first private-use codepoint: no font the application loads
    /// assigns it, so its advance *is* the replacement box's advance. A glyph
    /// that measures the same is one no face in the family can draw.
    ///
    /// Compared with a tolerance rather than exactly — these are laid-out
    /// widths, and two glyphs that resolve to the same box can still differ in
    /// the last bit of a float.
    fn lays_out_as_the_replacement_box(ctx: &egui::Context, glyph: &str) -> bool {
        let blank = text_width(ctx, "\u{E000}", ICON_FONT);
        (text_width(ctx, glyph, ICON_FONT) - blank).abs() < 0.01
    }

    /// A header glyph the font family cannot draw is a blank button, not a
    /// visibly broken one — the button keeps its border and its click target and
    /// simply shows nothing.
    ///
    /// The old assertion here was `width > 0.0`, which the replacement box
    /// satisfies: it has an advance like any other glyph, so a blank button
    /// passed it. Comparing against that advance is what actually distinguishes
    /// "drawn" from "blank".
    ///
    /// `[+]` and `[🗑]` are the two the bundled faces cover on their own.
    #[test]
    fn the_bundled_faces_draw_the_glyphs_they_carry() {
        let ctx = app_ctx();
        for glyph in ["+", "\u{1F5D1}"] {
            assert!(
                !lays_out_as_the_replacement_box(&ctx, glyph),
                "{glyph:?} lays out as the replacement box"
            );
        }
    }

    /// The glyphs no bundled face carries, and what the system fallback is for.
    ///
    /// U+21C5 (the sort arrows) and U+1F50D (the search magnifier) are absent
    /// from IBM Plex Sans *and* from every face egui bundles by default, so both
    /// buttons were blank — `app::install_fonts` registers Segoe UI Symbol
    /// behind the bundled faces on Windows to fill exactly this gap.
    ///
    /// The build host decides which half runs: with a system fallback installed
    /// both glyphs must resolve, and without one (any non-Windows machine) the
    /// test pins down precisely the gap the fallback closes.
    #[test]
    fn the_sort_and_search_glyphs_resolve_through_the_system_fallback_font() {
        let ctx = app_ctx();
        let has_fallback = crate::app::system_fallback_font().is_some();

        for glyph in [SORT_GLYPH, "\u{1F50D}"] {
            let drawn = !lays_out_as_the_replacement_box(&ctx, glyph);
            if has_fallback {
                assert!(
                    drawn,
                    "a system fallback font is installed but {glyph:?} still \
                     lays out as the replacement box"
                );
            } else {
                assert!(
                    !drawn,
                    "the bundled faces now carry {glyph:?} — the system fallback \
                     is no longer what makes this button visible, so this test is \
                     out of date"
                );
            }
        }
    }

    // ── Edit-button hint flash ────────────────────────────────────────────────

    /// Renders one steady-state main-window frame and reports whether the
    /// `[Edit]` button drew its accent outline.
    ///
    /// The outline is the only rectangle in the panel painted in
    /// `theme::GOLD` — the accent is reserved, so nothing else can be mistaken
    /// for it.
    fn edit_button_is_outlined(app: &mut crate::app::App, ctx: &egui::Context) -> bool {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        };
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)));
        out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r) => r.stroke.color == theme::GOLD && r.stroke.width > 1.0,
            _ => false,
        })
    }

    fn app_with_selected_note(ctx: &egui::Context) -> crate::app::App {
        let mut app = crate::app::App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app
    }

    // ── The [⇅] sort-direction underline ─────────────────────────────────────

    /// Renders one steady-state main-window frame and hands back its shapes.
    fn main_frame(
        ctx: &egui::Context,
        app: &mut crate::app::App,
    ) -> Vec<egui::epaint::ClippedShape> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        };
        crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app))).shapes
    }

    /// Where the `[⇅]` glyph was painted, and in what colour.
    fn sort_glyph(shapes: &[egui::epaint::ClippedShape]) -> (egui::Rect, Color32) {
        shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == SORT_GLYPH => Some((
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
            .expect("the sort glyph was never painted")
    }

    /// The rule that closes the header row.
    ///
    /// Identified the way the row paints it: a filled strip
    /// [`ROW_UNDERLINE_H`] tall in [`theme::BORDER`], spanning the left panel's
    /// width and no more.
    ///
    /// The width bound at both ends is load-bearing. The note titlebar in the
    /// *editor* panel closes itself with a rule of exactly the same colour and
    /// height, and it is painted higher up the window than this one — so a
    /// search for "the topmost 1 px separator" finds that one instead, and every
    /// measurement taken from it is off by a panel. The note rows' own
    /// separators are the right width and are below the list's first row, so
    /// among what is left the header's rule is the topmost.
    fn row_rule(shapes: &[egui::epaint::ClippedShape]) -> egui::Rect {
        let panel = crate::ui::main_window::LEFT_PANEL_W;
        shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if (r.rect.height() - ROW_UNDERLINE_H).abs() < 0.01
                        && r.fill == theme::BORDER
                        && r.rect.width() > panel - 1.0
                        && r.rect.right() <= panel + LEFT_PANEL_MARGIN_X =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .min_by(|a, b| a.top().total_cmp(&b.top()))
            .expect("the header row's rule was never painted")
    }

    /// The left panel frame's horizontal inner margin, both sides together.
    ///
    /// `main_window::LEFT_PANEL_MARGIN_X`, which is private to that module.
    const LEFT_PANEL_MARGIN_X: f32 = 8.0;

    /// Every label and glyph the header row paints, left to right.
    ///
    /// The row's geometry is read off the text now rather than off five
    /// painted button rectangles, because there are no longer five of those —
    /// see [`ROW_UNDERLINE_H`]. It is the better measurement of the two anyway:
    /// what must not move when a mark appears is what the user can see.
    fn header_labels(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        let rule = row_rule(shapes);
        // Bounded on all four sides by the row the rule closes: the strip is
        // `BTN_H` tall and sits immediately above it, inside the panel.
        let row = egui::Rect::from_min_max(
            egui::pos2(rule.left(), rule.top() - BTN_H),
            egui::pos2(rule.right(), rule.top()),
        );
        let mut out: Vec<(String, egui::Rect)> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    row.contains(rect.center())
                        .then(|| (t.galley.text().to_owned(), rect))
                }
                _ => None,
            })
            .collect();
        out.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        out
    }

    /// The underline under the sort glyph, if one was painted.
    ///
    /// Identified by geometry and colour together: a filled rectangle
    /// [`UNDERLINE_H`] tall, in the glyph's own colour, horizontally inside the
    /// glyph's box. Nothing else in the panel is that shape — the row's other
    /// fills are 28 px button backgrounds and the note rows' separators are
    /// `theme::BORDER`.
    fn sort_underline(shapes: &[egui::epaint::ClippedShape]) -> Option<egui::Rect> {
        let (glyph, color) = sort_glyph(shapes);
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r)
                if (r.rect.height() - UNDERLINE_H).abs() < 0.01
                    && r.fill == color
                    && r.rect.left() >= glyph.left() - 0.5
                    && r.rect.right() <= glyph.right() + 0.5 =>
            {
                Some(r.rect)
            }
            _ => None,
        })
    }

    /// The underline is there in oldest-first order and not in newest-first.
    ///
    /// The default is the unmarked one, so nothing is marked until the user has
    /// changed something. The colour rule that was the *only* signal is still
    /// there beside it and is asserted too — the underline was added, nothing was
    /// taken away.
    #[test]
    fn the_sort_underline_marks_oldest_first_only() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);

        assert!(
            app.note_sort_newest_first,
            "newest-first is the default on every vault open"
        );
        let shapes = main_frame(&ctx, &mut app);
        assert!(
            sort_underline(&shapes).is_none(),
            "newest-first — the default — is underlined"
        );
        assert_eq!(sort_glyph(&shapes).1, theme::TEXT_DIM);

        app.note_sort_newest_first = false;
        let shapes = main_frame(&ctx, &mut app);
        assert!(
            sort_underline(&shapes).is_some(),
            "oldest-first is not underlined"
        );
        assert_eq!(sort_glyph(&shapes).1, theme::TEXT_PRIMARY);
    }

    /// The underline sits under the glyph, not at the bottom edge of the button.
    ///
    /// On a 25 × 28 px control a bar at the button's edge reads as a border rather
    /// than as an underline, which is the whole reason this has a measurement of
    /// its own. It spans the glyph's width rather than the button's, and it is
    /// inside the button — the strip is solved to exactly the panel width, so
    /// anything outside it would be painted over a neighbour.
    #[test]
    fn the_sort_underline_sits_under_the_glyph_not_at_the_button_edge() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        app.note_sort_newest_first = false;

        let shapes = main_frame(&ctx, &mut app);
        let (glyph, _) = sort_glyph(&shapes);
        let bar = sort_underline(&shapes).expect("no underline in oldest-first");

        // The glyph's own width, not the button's.
        assert!(
            (bar.width() - glyph.width()).abs() < 1.0,
            "the bar is {} px wide and the glyph {}",
            bar.width(),
            glyph.width()
        );
        assert!(bar.width() < ICON_W - 2.0, "the bar spans the whole button");
        // One pixel tall, just under the glyph's box.
        assert!((bar.height() - UNDERLINE_H).abs() < 0.01, "{bar:?}");
        assert!(
            bar.top() >= glyph.bottom() - 1.0 && bar.top() <= glyph.bottom() + 1.0,
            "the bar is at y={} with the glyph ending at {}",
            bar.top(),
            glyph.bottom()
        );
        // …and clear of the bottom of the row, which is now the rule that
        // closes it. The buttons no longer have outlines of their own — see
        // [`ROW_UNDERLINE_H`] — so the thing the mark must not be mistaken for
        // is that rule, and the clearance is measured against it. That is the
        // same property, against the line that now draws the edge: a mark
        // sitting on it reads as part of it rather than as a mark on the glyph.
        let rule = row_rule(&shapes);
        assert!(
            bar.bottom() <= rule.top() - UNDERLINE_CLEARANCE,
            "the bar is {} px above the row's rule, which reads as part of it \
             rather than as an underline on the glyph",
            rule.top() - bar.bottom()
        );
        // …and inside the row, not painted over a neighbour or past its end.
        assert!(bar.top() >= rule.top() - BTN_H && bar.right() <= rule.right());
    }

    /// The header strip is the same width and nothing moved.
    ///
    /// The underline is *painted*, never allocated, so the five buttons are where
    /// they were in either order. Measured by comparing the two orders against
    /// each other rather than against constants: the question is whether the mark
    /// costs any geometry, not where the row happens to start.
    ///
    /// It used to count five `BTN_H`-tall rectangles, which was the five
    /// buttons' own outlines. Those are gone — the row is closed by one rule
    /// now — so the five controls are identified by the labels and glyphs they
    /// paint, which is both what is left to measure and the thing the user
    /// actually sees move. The rule itself is measured with them, because a
    /// mark that moved *it* would be the same defect one step down.
    #[test]
    fn the_sort_underline_moves_no_button() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);

        let places = |shapes: &[egui::epaint::ClippedShape]| -> Vec<(String, i32, i32, i32)> {
            header_labels(shapes)
                .into_iter()
                .map(|(text, rect)| {
                    #[allow(clippy::cast_possible_truncation)] // panel pixels
                    (
                        text,
                        rect.left().round() as i32,
                        rect.top().round() as i32,
                        rect.width().round() as i32,
                    )
                })
                .collect()
        };

        let newest_shapes = main_frame(&ctx, &mut app);
        let newest = places(&newest_shapes);
        let newest_rule = row_rule(&newest_shapes);
        app.note_sort_newest_first = false;
        let oldest_shapes = main_frame(&ctx, &mut app);
        let oldest = places(&oldest_shapes);
        let oldest_rule = row_rule(&oldest_shapes);

        assert_eq!(
            newest.len(),
            5,
            "the header row is not five controls: {newest:?}"
        );
        assert_eq!(
            newest, oldest,
            "a control moved or changed width when the sort order flipped"
        );
        assert_eq!(
            newest_rule, oldest_rule,
            "the row's rule moved when the sort order flipped"
        );
    }

    // ── The row reads as one unit ────────────────────────────────────────────

    /// The row is closed by **one** rule across all five controls, and no
    /// button wears an outline of its own.
    ///
    /// Five bordered boxes in a 144 px strip with one pixel between them read
    /// as five adjacent things; one line under all of them reads as the toolbar
    /// it is. The one outline that survives carries *state* rather than shape —
    /// the `[Edit]` hint's accent ring — and it is not armed here.
    #[test]
    fn the_header_row_is_one_underlined_unit() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        let shapes = main_frame(&ctx, &mut app);
        let rule = row_rule(&shapes);

        // It spans the row rather than one button.
        assert!(
            rule.width() >= crate::ui::main_window::LEFT_PANEL_W - 1.0,
            "the rule is {} px wide and the panel is {}",
            rule.width(),
            crate::ui::main_window::LEFT_PANEL_W
        );
        // Flush under the controls: no band of page between them and it.
        let lowest = header_labels(&shapes)
            .iter()
            .map(|(_, r)| r.bottom())
            .fold(f32::MIN, f32::max);
        assert!(
            rule.top() - lowest < BTN_H,
            "the rule is {} px below the lowest glyph in the row",
            rule.top() - lowest
        );
        // And nothing in the row is boxed: no `BTN_H`-tall stroked rectangle
        // inside the panel, in either the old border colour or any other.
        let boxed: Vec<egui::Rect> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if (r.rect.height() - BTN_H).abs() < 0.01
                        && r.stroke.width > 0.0
                        && r.rect.right() <= rule.right() + 1.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        assert!(
            boxed.is_empty(),
            "the header row still paints per-button outlines: {boxed:?}"
        );
    }

    /// The row sits directly against the bottom of the top bar.
    ///
    /// It was four pixels lower, plus the panel frame's own border, so the
    /// toolbar floated below the chrome with the page showing through. Closing
    /// the margin left two pixels of pale grey — the bar's own separator line
    /// and the panel frame's top border — and both of those are gone too: the
    /// bar draws no rule (`show_separator_line(false)`) and the panel's divider
    /// is painted down its right edge instead of stroked around all four. What
    /// is allowed to remain between the two rows is nothing.
    #[test]
    fn the_header_row_sits_under_the_top_bar() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        let shapes = main_frame(&ctx, &mut app);
        let rule = row_rule(&shapes);
        // The buttons are `BTN_H` tall and flush against the rule.
        let row_top = rule.top() - BTN_H;
        // The top bar's own strip: the near-black fill at the top of the window.
        let bar = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r) if r.fill == theme::TOPBAR_FILL => Some(r.rect),
                _ => None,
            })
            .max_by(|a, b| a.bottom().total_cmp(&b.bottom()))
            .expect("the top bar was never painted");

        let gap = row_top - bar.bottom();
        assert!(
            gap.abs() < 0.5,
            "the header row starts {gap} px under the top bar; the two rows are \
             meant to be flush, with neither a rule nor a border between them"
        );
    }

    // ── The [+] button ───────────────────────────────────────────────────────

    /// Runs one frame with the pointer at `at` and the primary button
    /// optionally held, and reports what the `[+]` button painted: the fill
    /// under it, the colour of its glyph, the glyph's height, and the colour of
    /// any outline around it.
    fn add_button_paint(
        ctx: &egui::Context,
        app: &mut crate::app::App,
        at: Option<egui::Pos2>,
        held: bool,
    ) -> (Option<Color32>, Color32, f32, Option<Color32>) {
        let mut events: Vec<egui::Event> = Vec::new();
        if let Some(pos) = at {
            events.push(egui::Event::PointerMoved(pos));
            if held {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                });
            }
        }
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events,
            ..Default::default()
        };
        let shapes =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)))
                .shapes;

        let (glyph_rect, glyph_color) = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == ADD_GLYPH => Some((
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
            .expect("the [+] glyph was never painted");

        let box_of = |pick: fn(&egui::epaint::RectShape) -> Option<Color32>| {
            shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if (r.rect.height() - BTN_H).abs() < 0.01
                        && r.rect.contains(glyph_rect.center()) =>
                {
                    pick(r)
                }
                _ => None,
            })
        };
        let fill = box_of(|r| (r.fill != Color32::TRANSPARENT).then_some(r.fill));
        let stroke = box_of(|r| (r.stroke.width > 0.0).then_some(r.stroke.color));
        (fill, glyph_color, glyph_rect.height(), stroke)
    }

    /// Where the `[+]` glyph is, so the pointer can be put on it.
    fn add_button_centre(ctx: &egui::Context, app: &mut crate::app::App) -> egui::Pos2 {
        main_frame(ctx, app)
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == ADD_GLYPH => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .expect("the [+] glyph was never painted")
    }

    /// `[+]` is bold at rest, washed light green under the pointer, and — while
    /// held — one shade darker again, with a green outline and a larger glyph.
    ///
    /// All four states in one test because what each of them has to be is "not
    /// the one before it": a hover that is not plainly different from rest, or
    /// a press that is not plainly different from the hover, is feedback the
    /// user cannot read, and the only way to assert that is side by side.
    #[test]
    fn the_add_button_answers_the_pointer_in_green() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        let at = add_button_centre(&ctx, &mut app);
        let away = egui::pos2(300.0, 300.0);

        // At rest: no fill, no outline, the body colour.
        let (fill, color, rest_h, stroke) = add_button_paint(&ctx, &mut app, Some(away), false);
        assert_eq!(fill, None, "[+] is filled with the pointer elsewhere");
        assert_eq!(stroke, None, "[+] is outlined with the pointer elsewhere");
        assert_eq!(color, theme::TEXT_PRIMARY);

        // Hovered: the light green wash, the glyph unchanged.
        let _ = add_button_paint(&ctx, &mut app, Some(at), false);
        let (fill, color, hover_h, stroke) = add_button_paint(&ctx, &mut app, Some(at), false);
        assert_eq!(
            fill,
            Some(theme::ADD_HOVER_BG),
            "[+] does not wash green on hover"
        );
        assert_eq!(stroke, None, "[+] is outlined on a plain hover");
        assert_eq!(color, theme::TEXT_PRIMARY);
        assert!(
            (hover_h - rest_h).abs() < 0.01,
            "the hover resized the glyph"
        );

        // Held: the fill one shade darker, a green outline, and the glyph itself
        // larger — with the glyph's own colour unchanged, because the fill is
        // no longer dark enough to invert it against.
        let (fill, color, press_h, stroke) = add_button_paint(&ctx, &mut app, Some(at), true);
        assert_eq!(
            fill,
            Some(theme::ADD_PRESSED_BG),
            "[+] does not fill green on a press"
        );
        assert_eq!(
            color,
            theme::TEXT_PRIMARY,
            "the pressed [+] no longer carries the body colour"
        );
        assert_eq!(
            stroke,
            Some(theme::ADD_PRESSED_STROKE),
            "the pressed [+] has no green outline"
        );
        assert!(
            press_h > rest_h,
            "the pressed [+] is not larger: {press_h} against {rest_h}"
        );
    }

    /// At 999 notes `[+]` is dead, and it says so in grey rather than in green.
    ///
    /// A green button that refuses every click is worse than a grey one.
    #[test]
    fn a_full_vault_leaves_the_add_button_grey() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        if let Some(vault) = app.vault.as_mut() {
            let note = vault.notes[0].clone();
            for i in 1..crate::notes::model::MAX_NOTES {
                let mut copy = note.clone();
                #[allow(clippy::cast_possible_truncation)] // 999 fits two bytes
                let n = i as u16;
                copy.id = [
                    n.to_le_bytes()[0],
                    n.to_le_bytes()[1],
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                    0,
                ];
                copy.title = format!("Note {i}");
                vault.notes.push(copy);
            }
        }
        let at = add_button_centre(&ctx, &mut app);
        let _ = add_button_paint(&ctx, &mut app, Some(at), false);
        let (fill, color, _, stroke) = add_button_paint(&ctx, &mut app, Some(at), true);
        assert_eq!(fill, None, "a dead [+] still washes green");
        assert_eq!(stroke, None, "a dead [+] still outlines green");
        assert_eq!(color, theme::DISABLED);
    }

    // ── Sort state and search, together ──────────────────────────────────────

    /// A vault with three notes whose `modified_at` values are distinct and out
    /// of creation order, so "newest" cannot be read off the vector.
    ///
    /// `Apple` is the newest and `Cherry` the oldest, and they are added in that
    /// order — so a list that happened to be showing creation order would pass a
    /// newest-first assertion by accident. It does not here.
    ///
    /// The titles and bodies are chosen so that three different queries partition
    /// them three different ways, which is what lets the ordering be read off a
    /// *filtered* list rather than only off the whole one:
    ///
    /// | Query | Content box | Matches |
    /// |---|---|---|
    /// | `rr` | off | Berry, Cherry |
    /// | `berry` | off | Berry |
    /// | `a` | off | Apple |
    /// | `a` | on | all three, through their bodies |
    fn app_with_three_notes(ctx: &egui::Context) -> crate::app::App {
        let mut app = crate::app::App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        for (i, (id, title, body, modified)) in [
            (1u8, "Apple", "alpha", 300_i64),
            (2, "Berry", "bravo", 200),
            (3, "Cherry", "charlie", 100),
        ]
        .into_iter()
        .enumerate()
        {
            vault.add_note([id; 16], title, body, 0).unwrap();
            vault.notes[i].modified_at = modified;
        }
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app
    }

    /// The note titles the list painted, top to bottom.
    fn listed_titles(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
        let mut rows: Vec<(i32, String)> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t)
                    if ["Apple", "Berry", "Cherry"].contains(&t.galley.text()) =>
                {
                    #[allow(clippy::cast_possible_truncation)] // panel pixels
                    Some((t.pos.y.round() as i32, t.galley.text().to_owned()))
                }
                _ => None,
            })
            .collect();
        rows.sort();
        rows.into_iter().map(|(_, title)| title).collect()
    }

    /// Clicks the `[⇅]` button the way a user does, over two frames.
    fn click_sort(ctx: &egui::Context, app: &mut crate::app::App) {
        click_header_glyph(ctx, app, SORT_GLYPH);
    }

    /// The default is newest-first, a click flips it, and "newest" means most
    /// recently **modified**.
    ///
    /// Behaviour this phase verifies rather than changes. The fixture's modified
    /// times run opposite to its creation order, so a list showing the vault's own
    /// vector order would fail both halves.
    #[test]
    fn the_sort_button_flips_the_order_by_last_modified() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);

        let shapes = main_frame(&ctx, &mut app);
        assert_eq!(
            listed_titles(&shapes),
            vec!["Apple", "Berry", "Cherry"],
            "the default is not newest-modified-first"
        );

        click_sort(&ctx, &mut app);
        assert!(!app.note_sort_newest_first, "the click did not flip it");
        let shapes = main_frame(&ctx, &mut app);
        assert_eq!(listed_titles(&shapes), vec!["Cherry", "Berry", "Apple"]);
        assert!(sort_underline(&shapes).is_some());

        // …and back, so it is a toggle rather than a one-way switch.
        click_sort(&ctx, &mut app);
        assert!(app.note_sort_newest_first);
        let shapes = main_frame(&ctx, &mut app);
        assert_eq!(listed_titles(&shapes), vec!["Apple", "Berry", "Cherry"]);
        assert!(sort_underline(&shapes).is_none());
    }

    /// `[⇅]` is the one header button that leaves the search bar open, and the
    /// query survives with it.
    ///
    /// It only reorders rows already on screen, so closing the bar would throw
    /// away a query the user is still filtering by. The other four close it — the
    /// contract `apply_header_action` states — and `[🗑]` is checked here as the
    /// counter-example, so "the bar stays open" is not simply true of every
    /// button.
    #[test]
    fn toggling_sort_leaves_the_search_bar_and_its_query_alone() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);
        app.search_visible = true;
        "rr".clone_into(&mut app.search_query);
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(
            listed_titles(&main_frame(&ctx, &mut app)),
            vec!["Berry", "Cherry"],
            "the filter is not in force before the toggle"
        );

        click_sort(&ctx, &mut app);

        assert!(app.search_visible, "[⇅] closed the search bar");
        assert_eq!(app.search_query, "rr", "[⇅] threw the query away");
        assert!(!app.note_sort_newest_first, "the order did not flip");
        // Both are in force at once: "Berry" and "Cherry" match "rr" and "Apple"
        // does not, and the two that match are now oldest-first.
        let shapes = main_frame(&ctx, &mut app);
        assert_eq!(listed_titles(&shapes), vec!["Cherry", "Berry"]);

        // The counter-example, so "the bar stays open" is not simply true of
        // every button in the row: [🔍] does close it, and wipes the query with
        // it. The order is session state and survives that too.
        click_header_glyph(&ctx, &mut app, "\u{1F50D}");
        assert!(!app.search_visible, "[🔍] did not close the search bar");
        assert!(app.search_query.is_empty(), "[🔍] left the query behind");
        assert!(
            !app.note_sort_newest_first,
            "closing the bar reset the order"
        );
    }

    /// Clicks a header-row glyph button the way a user does, over two frames.
    fn click_header_glyph(ctx: &egui::Context, app: &mut crate::app::App, glyph: &str) {
        let shapes = main_frame(ctx, app);
        let pos = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == glyph => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{glyph} was never painted"));
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let frame = |app: &mut crate::app::App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(599.0, 414.0),
                )),
                events,
                ..Default::default()
            };
            let _ =
                crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)));
        };
        frame(app, vec![egui::Event::PointerMoved(pos), button(true)]);
        frame(app, vec![button(false)]);
    }

    /// Changing the query after a sort keeps the order, and a content search
    /// keeps it too.
    #[test]
    fn the_sort_order_survives_a_new_query_and_a_content_search() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);
        app.search_visible = true;
        let _ = main_frame(&ctx, &mut app);
        click_sort(&ctx, &mut app);
        assert!(!app.note_sort_newest_first);

        // A title query, then a tighter one.
        "rr".clone_into(&mut app.search_query);
        assert_eq!(
            listed_titles(&main_frame(&ctx, &mut app)),
            vec!["Cherry", "Berry"]
        );
        "berry".clone_into(&mut app.search_query);
        assert_eq!(listed_titles(&main_frame(&ctx, &mut app)), vec!["Berry"]);
        assert!(!app.note_sort_newest_first, "a new query reset the order");

        // A query that matches one title and three bodies, so ticking Content is
        // what widens the list — and the order it widens into is still the one
        // the user chose.
        "a".clone_into(&mut app.search_query);
        assert_eq!(listed_titles(&main_frame(&ctx, &mut app)), vec!["Apple"]);
        app.search_content = true;
        // "alpha", "bravo" and "charlie" all contain an "a"; oldest first.
        assert_eq!(
            listed_titles(&main_frame(&ctx, &mut app)),
            vec!["Cherry", "Berry", "Apple"]
        );
        assert!(
            !app.note_sort_newest_first,
            "turning on the content search reset the order"
        );
        assert!(sort_underline(&main_frame(&ctx, &mut app)).is_some());
    }

    /// Closing the search bar keeps the sort order, which is session state and
    /// nothing to do with the bar.
    #[test]
    fn closing_the_search_bar_keeps_the_sort_order() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);
        app.search_visible = true;
        "a".clone_into(&mut app.search_query);
        let _ = main_frame(&ctx, &mut app);
        click_sort(&ctx, &mut app);

        app.close_search();
        assert!(!app.search_visible);
        assert!(app.search_query.is_empty(), "the query was not wiped");
        assert!(
            !app.note_sort_newest_first,
            "closing the search bar reset the sort order"
        );
        let shapes = main_frame(&ctx, &mut app);
        assert_eq!(listed_titles(&shapes), vec!["Cherry", "Berry", "Apple"]);
        assert!(sort_underline(&shapes).is_some());
    }

    /// The sort order is session state: a lock puts it back to newest-first, and
    /// it is never written to the vault.
    ///
    /// Two halves, both verified rather than changed. `App::lock` resets the flag,
    /// so closing and reopening a vault always returns to newest-first. And the
    /// payload has no field for it — `VaultPayload` is serialised whole, so the
    /// check is that flipping the order changes none of its bytes.
    #[test]
    fn the_sort_order_is_session_state_and_a_lock_resets_it() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);
        let before = crate::vault::format::serialize_payload(app.vault.as_ref().unwrap()).unwrap();

        click_sort(&ctx, &mut app);
        assert!(!app.note_sort_newest_first);

        // Nothing about the order reached the vault.
        let after = crate::vault::format::serialize_payload(app.vault.as_ref().unwrap()).unwrap();
        assert_eq!(before, after, "the sort order was written into the payload");

        app.lock();
        assert!(
            app.note_sort_newest_first,
            "the sort order survived a lock, so reopening the vault would not \
             return to newest-first"
        );

        // The session after the lock shows newest-first and no underline.
        let mut app = app_with_three_notes(&ctx);
        let shapes = main_frame(&ctx, &mut app);
        assert_eq!(listed_titles(&shapes), vec!["Apple", "Berry", "Cherry"]);
        assert!(sort_underline(&shapes).is_none());
    }

    /// Typing into a note that is not open for editing lights the one control
    /// that would let the keystroke through. Without it the caret lands, text
    /// selects, and nothing the user types appears — with nothing on screen
    /// saying why.
    #[test]
    fn the_edit_button_lights_up_while_the_hint_is_armed() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);

        assert!(!edit_button_is_outlined(&mut app, &ctx), "unarmed");
        app.flash_edit_hint();
        assert!(edit_button_is_outlined(&mut app, &ctx), "armed");
    }

    /// …and stops once the flash has expired, rather than sticking until the
    /// next unrelated repaint.
    #[test]
    fn the_hint_fades() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        app.edit_hint_until = Some(std::time::Instant::now());
        assert!(!app.edit_hint_active());
        assert!(!edit_button_is_outlined(&mut app, &ctx));
    }

    /// In edit mode the button is [Save], and the hint has nothing to point at:
    /// the keystrokes are already going somewhere.
    #[test]
    fn the_hint_never_shows_in_edit_mode() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        crate::ui::main_window::cmd_edit(&mut app);
        app.flash_edit_hint();
        assert!(!edit_button_is_outlined(&mut app, &ctx));
    }

    /// Locking clears it, so a flash armed in one session cannot survive into
    /// the next unlock.
    #[test]
    fn locking_clears_the_hint() {
        let ctx = crate::app::test_context();
        let mut app = app_with_selected_note(&ctx);
        app.flash_edit_hint();
        assert!(app.edit_hint_active());
        app.lock();
        assert!(!app.edit_hint_active());
        assert!(app.edit_hint_until.is_none());
    }

    /// A title of the maximum length has to reach the end of the row without
    /// being clipped.
    ///
    /// Measured on ordinary text, not on 20 consecutive capital Ms: the limit
    /// is a character count and the panel a fixed width, so a title made only
    /// of the widest glyphs in the face cannot fit at any panel width this
    /// window can spare. What the row guarantees is that it clips cleanly at
    /// its own edge rather than painting over the panel border.
    ///
    /// The budget is the row's own width — `LEFT_PANEL_W` is the panel's content
    /// width, which is what a row is allocated — less the two label insets.
    #[test]
    fn a_full_length_title_fits_a_note_row() {
        let ctx = app_ctx();
        let available = LEFT_PANEL_W - LABEL_INSET_L - LABEL_INSET_R;
        for title in [
            "Passwords and codes.",
            "Bank card PIN + IBAN",
            "Recovery phrase 2024",
        ] {
            assert_eq!(
                title.chars().count(),
                crate::notes::model::MAX_TITLE_LEN,
                "{title:?} is not a maximum-length title"
            );
            let w = text_width(&ctx, title, ROW_FONT);
            assert!(
                w <= available,
                "{title:?} needs {w} px of the {available} a row leaves for it"
            );
        }
    }

    // ── The content-search notice ────────────────────────────────────────────

    // ── Tags in the list ─────────────────────────────────────────────────────

    /// The accent-bar rule, stated over every combination: a tagged row wears
    /// its tag's colour whether or not it is selected; an untagged row is what
    /// it always was.
    #[test]
    fn the_accent_bar_is_the_tag_not_the_selection() {
        use crate::notes::model::Section;
        for section in Section::ALL {
            let colour = Some(theme::section_color(section));
            assert_eq!(accent_bar(Some(section), true), colour);
            assert_eq!(accent_bar(Some(section), false), colour);
        }
        assert_eq!(accent_bar(None, true), Some(theme::NOTE_SELECTED_BAR));
        assert_eq!(accent_bar(None, false), None);
    }

    /// The 3 px bars the list paints, as (top y, colour).
    ///
    /// Read off filled rectangles [`ACCENT_BAR_W`] wide since Part 1.3, when
    /// the bar stopped being a 3 px line centred on the row's edge. The rule is
    /// the same; only the shape that carries it changed.
    fn accent_bars(shapes: &[egui::epaint::ClippedShape]) -> Vec<(i32, Color32)> {
        let mut bars: Vec<(i32, Color32)> = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if (r.rect.width() - ACCENT_BAR_W).abs() < f32::EPSILON
                        && (r.rect.height() - ROW_H).abs() < f32::EPSILON =>
                {
                    #[allow(clippy::cast_possible_truncation)] // panel pixels
                    Some((r.rect.min.y.round() as i32, r.fill))
                }
                _ => None,
            })
            .collect();
        bars.sort_by_key(|(y, _)| *y);
        bars
    }

    /// Rendered: Apple selected and untagged keeps the navy bar, Berry tagged
    /// and not selected wears red, Cherry neither wears nothing — and selecting
    /// Berry keeps its red bar over the unchanged grey selection background.
    #[test]
    fn a_tagged_row_shows_its_colour_selected_or_not() {
        use crate::notes::model::Section;
        let ctx = app_ctx();
        let mut app = app_with_three_notes(&ctx);
        app.vault.as_mut().unwrap().notes[1].section = Some(Section::Red);
        app.selected_note_id = Some([1u8; 16]);
        let _ = main_frame(&ctx, &mut app);
        let bars = accent_bars(&main_frame(&ctx, &mut app));
        // Newest first: Apple, Berry, Cherry.
        assert_eq!(
            bars.iter().map(|(_, c)| *c).collect::<Vec<_>>(),
            vec![theme::NOTE_SELECTED_BAR, theme::SECTION_RED],
            "{bars:?}"
        );

        app.selected_note_id = Some([2u8; 16]);
        let shapes = main_frame(&ctx, &mut app);
        let bars = accent_bars(&shapes);
        assert_eq!(
            bars.iter().map(|(_, c)| *c).collect::<Vec<_>>(),
            vec![theme::SECTION_RED],
            "{bars:?}"
        );
        // The selection is still the grey it always was.
        assert!(shapes.iter().any(|c| matches!(
            &c.shape,
            egui::epaint::Shape::Rect(r) if r.fill == theme::NOTE_SELECTED_BG
        )));
    }

    /// The filter shows only the picked tag's notes, and it closes and resets
    /// with the search bar on the terms the query and "Content" box do.
    #[test]
    fn the_tag_filter_narrows_the_list_and_resets_with_the_search_bar() {
        use crate::notes::model::Section;
        let ctx = app_ctx();
        let mut app = app_with_three_notes(&ctx);
        {
            let vault = app.vault.as_mut().unwrap();
            vault.notes[0].section = Some(Section::Blue);
            vault.notes[2].section = Some(Section::Blue);
            vault.notes[1].section = Some(Section::Red);
        }
        app.search_visible = true;
        app.search_section = Some(Section::Blue);
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(
            listed_titles(&main_frame(&ctx, &mut app)),
            ["Apple", "Cherry"]
        );

        // With a query on top, both apply.
        app.search_query = "ch".to_owned();
        assert_eq!(listed_titles(&main_frame(&ctx, &mut app)), ["Cherry"]);

        // Escape closes the bar, and the filter goes with the query.
        let mut input = window_input();
        input.events.push(egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: Some(egui::Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        });
        let _ =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)));
        assert!(!app.search_visible);
        assert_eq!(app.search_section, None);
        assert!(app.search_query.is_empty());
        assert_eq!(
            listed_titles(&main_frame(&ctx, &mut app)),
            ["Apple", "Berry", "Cherry"]
        );

        // `close_search` is the one place that resets it, whatever closed it.
        app.search_visible = true;
        app.search_section = Some(Section::Red);
        app.close_search();
        assert_eq!(app.search_section, None);
    }

    /// Where `text` was painted.
    fn painted_at(shapes: &[egui::epaint::ClippedShape], text: &str) -> Option<egui::Rect> {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(t) if t.galley.text() == text => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        })
    }

    /// The filter row fits the panel: "Content" inside its slot, the filter to
    /// its right on the same row, and the `×` inside the panel's edge — at the
    /// widest a name can be.
    #[test]
    fn the_filter_row_fits_the_panel_budget() {
        use crate::notes::model::{Section, SECTION_COUNT};
        let ctx = app_ctx();
        let mut app = app_with_search_open(&ctx);
        let _ = main_frame(&ctx, &mut app);
        let shapes = main_frame(&ctx, &mut app);
        let content = painted_at(&shapes, "Content").expect("the Content box");
        let all = painted_at(&shapes, crate::i18n::t().filter_all_label).expect("the filter");
        // The panel's content box starts 4 px in (its frame's left margin).
        let row_left = 4.0;
        assert!(
            content.right() <= row_left + CONTENT_BOX_W,
            "the Content checkbox ({content:?}) outgrew its {CONTENT_BOX_W} px slot"
        );
        assert!(all.left() >= row_left + CONTENT_BOX_W, "{all:?}");
        assert!(
            (all.center().y - content.center().y).abs() < 2.0,
            "the filter is not on the Content box's row: {all:?} / {content:?}"
        );

        let mut names: [String; SECTION_COUNT] = Default::default();
        names[6] = "W".repeat(crate::notes::model::MAX_SECTION_NAME_LEN);
        app.vault
            .as_mut()
            .unwrap()
            .rename_sections(&names, 1)
            .unwrap();
        app.search_section = Some(Section::Violet);
        let shapes = main_frame(&ctx, &mut app);
        let label = shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if t.galley.text().starts_with("#W") => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("the picked tag is shown");
        let clear = painted_at(&shapes, FILTER_CLEAR_GLYPH).expect("the clear button");
        assert!(label.right() <= row_left + CONTENT_BOX_W + FILTER_GAP + FILTER_W);
        assert!(clear.left() >= label.right(), "{clear:?} / {label:?}");
        assert!(
            clear.right() <= row_left + LEFT_PANEL_W,
            "the clear button is past the panel edge: {clear:?}"
        );
    }

    /// Clicks the centre of `rect` over three frames.
    fn click(ctx: &egui::Context, app: &mut crate::app::App, rect: egui::Rect) {
        let pos = rect.center();
        for events in [
            vec![egui::Event::PointerMoved(pos)],
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            vec![egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::default(),
            }],
        ] {
            let mut input = window_input();
            input.events = events;
            let _ =
                crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)));
        }
    }

    /// The filter is picked from the tag menu and cleared by its `×` — the
    /// obvious way out — or by the menu's own "All tags".
    #[test]
    fn the_filter_is_picked_from_the_menu_and_cleared_by_its_cross() {
        use crate::notes::model::Section;
        let ctx = app_ctx();
        let mut app = app_with_search_open(&ctx);
        let _ = main_frame(&ctx, &mut app);
        let shapes = main_frame(&ctx, &mut app);
        assert!(
            painted_at(&shapes, FILTER_CLEAR_GLYPH).is_none(),
            "nothing to clear"
        );

        click(
            &ctx,
            &mut app,
            painted_at(&shapes, crate::i18n::t().filter_all_label).unwrap(),
        );
        let menu = main_frame(&ctx, &mut app);
        click(
            &ctx,
            &mut app,
            painted_at(&menu, "#York").expect("#York in the menu"),
        );
        assert_eq!(app.search_section, Some(Section::Yellow));

        let shapes = main_frame(&ctx, &mut app);
        click(
            &ctx,
            &mut app,
            painted_at(&shapes, FILTER_CLEAR_GLYPH).expect("×"),
        );
        assert_eq!(app.search_section, None);
        assert!(
            app.search_visible,
            "clearing the filter closed the search bar"
        );

        // The menu's "All tags" clears it too.
        app.search_section = Some(Section::Green);
        let shapes = main_frame(&ctx, &mut app);
        click(
            &ctx,
            &mut app,
            painted_at(&shapes, "#Gave").expect("the trigger"),
        );
        let menu = main_frame(&ctx, &mut app);
        let all = menu
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t)
                    if t.galley.text() == crate::i18n::t().filter_all_label =>
                {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .max_by(|a, b| a.top().total_cmp(&b.top()))
            .expect("All tags in the menu");
        click(&ctx, &mut app, all);
        assert_eq!(app.search_section, None);
    }

    /// A main window with one note, the search bar open, ready to render.
    fn app_with_search_open(ctx: &egui::Context) -> crate::app::App {
        let mut app = crate::app::App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app.search_visible = true;
        app
    }

    fn window_input() -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        }
    }

    /// The exact text the notice carries, so a reworded message fails here
    /// rather than silently stopping saying what it costs.
    const CONTENT_NOTICE: &str = "\u{26A0} Content search active \u{2014} a copy of every \
                                  note is held in memory while enabled.";

    /// SECURITY: ticking "Content" makes the list keep a lowercased copy of
    /// every note's decrypted body ([`ContentIndex`]). The checkbox said nothing
    /// about what it costs; now it does, once, on the frame it is ticked.
    #[test]
    fn ticking_content_search_says_what_it_costs() {
        let ctx = crate::app::test_context();
        let mut app = app_with_search_open(&ctx);

        // Two settling frames with the box off: no notice.
        for _ in 0..2 {
            let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));
        }
        assert!(
            app.status_message.is_empty(),
            "an untouched checkbox must say nothing: {:?}",
            app.status_message
        );

        // Tick it the way the checkbox does, and render.
        app.search_content = true;
        let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
            crate::ui::main_window::show(ui, &mut app);
        }));
        assert_eq!(app.status_message, CONTENT_NOTICE);
        assert!(
            (app.status_message_secs - crate::app::SECURITY_NOTICE_SECS).abs() < f32::EPSILON,
            "a notice this long needs the security-notice duration to be readable"
        );
    }

    /// Once per activation, not once per frame: a notice that re-armed itself
    /// sixty times a second would sit on the status bar forever and crowd out
    /// everything else the application has to say.
    #[test]
    fn the_content_notice_does_not_re_arm_on_every_frame() {
        let ctx = crate::app::test_context();
        let mut app = app_with_search_open(&ctx);
        for _ in 0..2 {
            let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));
        }

        app.search_content = true;
        let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
            crate::ui::main_window::show(ui, &mut app);
        }));
        assert_eq!(app.status_message, CONTENT_NOTICE);

        // Something else happens, and the box is left ticked.
        app.set_status("Saved");
        for _ in 0..3 {
            let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));
        }
        assert_eq!(
            app.status_message, "Saved",
            "the notice re-armed while the box merely stayed ticked"
        );
    }

    /// Switching it off and on again fires it again: the second activation is a
    /// second decision, and the user may well have forgotten the first.
    #[test]
    fn re_ticking_content_search_says_it_again() {
        let ctx = crate::app::test_context();
        let mut app = app_with_search_open(&ctx);
        for _ in 0..2 {
            let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));
        }

        for _ in 0..2 {
            app.search_content = true;
            let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));
            assert_eq!(app.status_message, CONTENT_NOTICE);

            app.status_message.clear();
            app.search_content = false;
            let _ = crate::app::settled(ctx.run_ui(window_input(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            }));
            assert!(app.status_message.is_empty());
        }
    }

    // ── `OPT-02`: the content index ──────────────────────────────────────────

    /// A body changed behind the index's back is searched as it is now.
    ///
    /// The edit goes **straight into the field**, through no `VaultPayload`
    /// method, and keeps the body's length — the change a "notes changed"
    /// counter would miss if one mutation site forgot to bump it, and the one a
    /// length-and-pointer shortcut would miss too. The index has to notice it
    /// from the bytes alone, and it does so on the very next frame.
    #[test]
    fn opt_02_an_edited_body_is_searched_as_it_is_now() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);
        app.search_visible = true;
        app.search_content = true;
        "alpha".clone_into(&mut app.search_query);
        assert_eq!(listed_titles(&main_frame(&ctx, &mut app)), vec!["Apple"]);
        assert_eq!(app.search_index.len(), 3, "every body read was indexed");

        // Same length, other words: "alpha" leaves Apple and arrives in Cherry.
        {
            let vault = app.vault.as_mut().unwrap();
            "omega".clone_into(&mut vault.notes[0].content);
            "alphaxx".clone_into(&mut vault.notes[2].content);
        }
        assert_eq!(
            listed_titles(&main_frame(&ctx, &mut app)),
            vec!["Cherry"],
            "the index answered for a body that is no longer there"
        );

        // And the way the editor does it. Newest first, and the edit stamps
        // Berry older than Cherry's fixture time.
        let now = 1;
        app.vault
            .as_mut()
            .unwrap()
            .edit_note_content(&[2u8; 16], "ALPHA in capitals", now)
            .unwrap();
        assert_eq!(
            listed_titles(&main_frame(&ctx, &mut app)),
            vec!["Cherry", "Berry"]
        );
    }

    /// Non-ASCII case folding is the reason the index exists, so it is held to
    /// the same answers `str::to_lowercase` gave on every frame.
    #[test]
    fn opt_02_a_cyrillic_body_matches_in_either_case() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);
        "Таємний ПЛАН на завтра".clone_into(&mut app.vault.as_mut().unwrap().notes[1].content);
        app.search_visible = true;
        app.search_content = true;
        for query in ["план", "ТАЄМНИЙ", "таємний план"] {
            app.search_query = query.to_owned();
            assert_eq!(
                listed_titles(&main_frame(&ctx, &mut app)),
                vec!["Berry"],
                "{query:?} did not find the Cyrillic body"
            );
        }
    }

    /// The index holds decrypted text only while a typed content search reads
    /// it: unticking the box, emptying the query, closing the bar, deleting a
    /// note, filtering it out by tag and locking each take copies with them.
    #[test]
    fn opt_02_the_index_lives_only_as_long_as_the_content_search() {
        let ctx = crate::app::test_context();
        let mut app = app_with_three_notes(&ctx);
        app.search_visible = true;
        app.search_content = true;
        "zzz".clone_into(&mut app.search_query);
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(app.search_index.len(), 3);

        app.search_content = false;
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(
            app.search_index.len(),
            0,
            "unticking Content kept the copies"
        );

        app.search_content = true;
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(app.search_index.len(), 3);
        app.search_query.clear();
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(app.search_index.len(), 0, "an empty query kept the copies");

        "zzz".clone_into(&mut app.search_query);
        let _ = main_frame(&ctx, &mut app);
        app.vault
            .as_mut()
            .unwrap()
            .delete_note(&[3u8; 16], 1)
            .unwrap();
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(
            app.search_index.len(),
            2,
            "a deleted note's body stayed indexed"
        );

        app.vault.as_mut().unwrap().notes[0].section = Some(crate::notes::model::Section::Red);
        app.search_section = Some(crate::notes::model::Section::Red);
        let _ = main_frame(&ctx, &mut app);
        assert_eq!(
            app.search_index.len(),
            1,
            "a note the tag filter hides stayed indexed"
        );

        app.close_search();
        assert_eq!(app.search_index.len(), 0, "closing the bar kept the copies");

        app.search_visible = true;
        app.search_content = true;
        "zzz".clone_into(&mut app.search_query);
        let _ = main_frame(&ctx, &mut app);
        assert!(app.search_index.len() > 0);
        app.lock();
        assert_eq!(app.search_index.len(), 0, "locking kept the copies");
    }

    // ── A press paints no dark grey, and [Edit] paints a thin gold ring ──────

    /// Puts the pointer on the header-row button whose label is `label` (and
    /// optionally holds the mouse down on it), then reports the fill and the
    /// stroke of that button's own box.
    ///
    /// The button's box is identified the way `add_button_paint` identifies the
    /// `[+]` button's: a rectangle of exactly [`BTN_H`] containing the label's
    /// centre. No release is sent, so nothing in the row is actually clicked —
    /// what is measured is the held state alone.
    fn row_button_paint(label: &str, held: bool) -> (Option<Color32>, Option<(Color32, f32)>) {
        let ctx = app_ctx();
        let mut app = app_with_selected_note(&ctx);
        let at = main_frame(&ctx, &mut app)
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("the {label} button was never painted"));

        let events = |held: bool| {
            let mut events = vec![egui::Event::PointerMoved(at)];
            if held {
                events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                });
            }
            events
        };
        // Two frames: egui builds its interaction snapshot from the previous
        // frame's rectangles, so a hover — and a press on top of it — does not
        // take on the frame the pointer arrives in.
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(599.0, 414.0),
                )),
                events,
                ..Default::default()
            };
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)))
                .shapes
        };
        let _ = frame(events(held));
        let shapes = frame(events(held));

        let box_of = |pick: fn(&egui::epaint::RectShape) -> bool| {
            shapes.iter().find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if (r.rect.height() - BTN_H).abs() < 0.01 && r.rect.contains(at) && pick(r) =>
                {
                    Some((r.fill, r.stroke.color, r.stroke.width))
                }
                _ => None,
            })
        };
        let fill = box_of(|r| r.fill != Color32::TRANSPARENT).map(|(fill, ..)| fill);
        let stroke = box_of(|r| r.stroke.width > 0.0).map(|(_, color, width)| (color, width));
        (fill, stroke)
    }

    /// `BUG-66`: the ring of the held `[+]` and `[Edit]`, and of the armed
    /// `[Edit]` hint, is whole on all four sides at every display scale: inside
    /// what the header strip lets through, on whole pixels, a whole number of
    /// them thick.
    #[test]
    fn a_ring_in_the_header_row_is_whole_on_all_four_sides() {
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            for (label, hinted, points) in [
                (ADD_GLYPH, false, PRESS_STROKE),
                ("Edit", false, PRESS_STROKE),
                ("Edit", true, HINT_STROKE),
            ] {
                let ctx = app_ctx();
                ctx.set_pixels_per_point(scale);
                let mut app = app_with_selected_note(&ctx);
                let _ = main_frame(&ctx, &mut app);
                let at = main_frame(&ctx, &mut app)
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        egui::epaint::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("the {label} button was never painted"));
                let mut events = Vec::new();
                if hinted {
                    app.edit_hint_until =
                        Some(std::time::Instant::now() + std::time::Duration::from_mins(1));
                } else {
                    events.push(egui::Event::PointerMoved(at));
                    events.push(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: egui::Modifiers::default(),
                    });
                }
                let mut frame = |events: Vec<egui::Event>| {
                    let input = egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::Vec2::new(599.0, 414.0),
                        )),
                        events,
                        ..Default::default()
                    };
                    crate::app::settled(
                        ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)),
                    )
                    .shapes
                };
                let _ = frame(events);
                let shapes = frame(Vec::new());
                let (clip, ring) = shapes
                    .iter()
                    .find_map(|clipped| match &clipped.shape {
                        egui::epaint::Shape::Rect(r)
                            if r.stroke.width > 0.0
                                && (r.rect.height() - BTN_H).abs() < 1.0
                                && r.rect.contains(at) =>
                        {
                            Some((clipped.clip_rect, r.clone()))
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("{label} at {scale}: no ring"));
                let what = format!("{label} at {scale}: {:?} in {clip:?}", ring.rect);
                assert_eq!(ring.stroke_kind, egui::StrokeKind::Inside, "{what}");
                // The renderer clips at whole pixels.
                let clip = egui::emath::GuiRounding::round_to_pixels(clip, scale);
                assert!(clip.expand(0.01).contains_rect(ring.rect), "{what}");
                let whole = |points: f32| {
                    let pixels = points * scale;
                    (pixels - pixels.round()).abs() < 0.01
                };
                let r = ring.rect;
                for side in [r.left(), r.right(), r.top(), r.bottom()] {
                    assert!(whole(side), "{what}: between two pixels");
                }
                assert!(whole(ring.stroke.width), "{what}: {:?}", ring.stroke);
                assert!(
                    (ring.stroke.width - points).abs() * scale <= 0.51,
                    "{what}: {:?}",
                    ring.stroke
                );
            }
        }
    }

    /// Holding a toolbar button paints no dark grey under it.
    ///
    /// The four buttons that are not `[+]` used to fill with
    /// `theme::TRIGGER_PRESSED_BG` — the near-black grey the top bar flashes
    /// under a held trigger — while they were held. On the bar that colour is a
    /// light flash on a near-black strip; here it was a dark slab under a 12 px
    /// glyph on a light panel, and a pressed button read as a disabled one.
    ///
    /// The hover fill is asserted in the same breath, because "no dark grey" is
    /// equally true of a button that stopped answering the pointer at all: held,
    /// each of these is exactly as it is hovered.
    #[test]
    fn holding_a_toolbar_button_paints_no_dark_grey() {
        for label in ["\u{1F50D}", SORT_GLYPH, "Edit", "\u{1F5D1}"] {
            let (hovered, _) = row_button_paint(label, false);
            let (held, _) = row_button_paint(label, true);
            assert_eq!(
                hovered,
                Some(theme::NOTE_HOVER_BG),
                "{label} does not answer the pointer with the row's hover fill"
            );
            assert_eq!(
                held,
                Some(theme::NOTE_HOVER_BG),
                "{label} paints {held:?} while it is held, not its hover fill"
            );
            assert_ne!(
                held,
                Some(theme::TRIGGER_PRESSED_BG),
                "{label} still fills with the top bar's pressed grey"
            );
        }
    }

    /// `[Edit]` alone answers a press, with the thinnest gold ring egui draws.
    ///
    /// It is the one button in the row that takes the user somewhere rather than
    /// acting and being done, so it is the one that would be left with no press
    /// feedback at all. The ring is [`PRESS_STROKE`] — 1 px — and that is the
    /// point of it: it replaced a fill, so anything heavier would be the same
    /// mistake in the accent.
    ///
    /// The other three are asserted beside it: a press mark on a button that
    /// merely acts is a mark that says nothing, and none of them has one.
    #[test]
    fn only_the_edit_button_rings_in_gold_while_it_is_held() {
        let (_, edit) = row_button_paint("Edit", true);
        assert_eq!(
            edit,
            Some((theme::GOLD, PRESS_STROKE)),
            "the held [Edit] button has no thin gold ring"
        );
        // …and not while it is merely hovered.
        let (_, hovered) = row_button_paint("Edit", false);
        assert_eq!(hovered, None, "[Edit] rings in gold on a plain hover");

        for label in ["\u{1F50D}", SORT_GLYPH, "\u{1F5D1}"] {
            let (_, stroke) = row_button_paint(label, true);
            assert_eq!(
                stroke, None,
                "{label} wears an outline while it is held: {stroke:?}"
            );
        }
    }
}
