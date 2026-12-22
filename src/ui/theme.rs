//! AgamemLock light theme — the single source for every colour in the GUI.
//!
//! The palette below is the specification's; everything else in `ui/` reads
//! from here, so no module carries a hard-coded hex value of its own and the
//! whole application can be re-skinned from this file alone.
//! [`build_visuals`] is installed once, by `App::verifying`, for the light and
//! the dark theme alike, so there is no default egui palette left to fall back to
//! — see the note there.

use egui::Color32;

use crate::notes::model::Section;

/// Name of the medium-weight font family registered in `App::new`.
///
/// egui applies no synthetic bold, so anything that needs a heavier cut (the
/// hovered top-bar triggers) asks for this family by name.
pub const FONT_MEDIUM: &str = "PlexMedium";

// ── Specification palette ─────────────────────────────────────────────────────

/// How long egui animates a transition — a window or popup fading in, a
/// floating scroll bar growing, a panel sliding: **zero**, so nothing is ever
/// drawn part-way between two states. Every state change is final on the first
/// frame that shows it; see `ui::frame`. The mouse wheel's own smooth scroll
/// (`Style::scroll_animation`) is not a transition between states and is left
/// as it is.
pub const ANIMATION_TIME: f32 = 0.0;

/// How long a caret goes on blinking once nobody types or clicks, in seconds
/// (`BUG-48`, `App::rest_the_caret`). What Windows does with its own:
/// `SPI_GETCARETTIMEOUT`, "the duration after which the text caret will stop
/// flashing to conserve power", is five seconds.
pub const CARET_BLINKS_FOR: f64 = 5.0;

/// The header of every in-scope window — its title bar, its navigation row and
/// its tab strip (`ui::window`). Used only through that one implementation.
pub const WINDOW_HEADER_BG: Color32 = Color32::from_rgb(0xE4, 0xE4, 0xE4);
/// The body of every in-scope window, opaque (`ui::window`).
pub const WINDOW_BODY_BG: Color32 = Color32::from_rgb(0xF5, 0xF5, 0xF5);
/// A text field inside an in-scope window: white on [`WINDOW_BODY_BG`], for
/// contrast (`ui::window`).
pub const WINDOW_FIELD_BG: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);

/// Main window background.
pub const BACKGROUND: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Left panel fill (also used for the slim note titlebar).
pub const PANEL_LEFT: Color32 = Color32::from_rgb(0xF4, 0xF4, 0xF4);
/// Very dark navy: the primary-button fill and the selected-row accent bar.
pub const TOPBAR_BG: Color32 = Color32::from_rgb(0x0B, 0x0F, 0x1A);
/// Near-black body text.
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0x0D, 0x0D, 0x0D);
/// Secondary / dimmed text.
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x55, 0x55, 0x55);
/// Separators and strokes.
pub const BORDER: Color32 = Color32::from_rgb(0xCC, 0xCC, 0xCC);
/// Label of a tab heading that is not the open one.
///
/// The one source for the headings of both tabbed windows — Identity &
/// Contacts (My Identity, Contacts, Add Contact) and the help pages (Shortcuts,
/// Features Wiki, About). All of them are painted by
/// [`crate::ui::identity_dialog::tab_button`], so this constant is the whole
/// of their colour rather than a value repeated per call site.
///
/// It used to be [`TEXT_DIM`], the palette's general-purpose secondary grey.
/// That is the right weight for a caption sitting *beside* the thing it
/// describes, and the wrong one for a heading the user has to read to navigate:
/// only one of the seven is ever the open tab, so six of them were rendered in
/// a colour chosen for text nobody has to read closely. It became `#3A3A3A`, and
/// is now `#2B2B2B` — 14.2:1 on the page, against `#3A3A3A`'s 11.4:1 and
/// `TEXT_DIM`'s 7.5:1.
///
/// This is a legibility change and not a restyle, and the thing it must not cost
/// is the signal: `#2B2B2B` is still plainly lighter than the near-black
/// [`TEXT_PRIMARY`] the open tab is drawn in (19.4:1), so the label colour goes on
/// saying which of the seven is open, with the border weight beside it.
/// `tab_heading_is_darker_than_secondary_text_and_lighter_than_body` is what
/// holds it between the two, in that order.
///
/// Deliberately *not* a darkening of [`TEXT_DIM`] itself: that constant is also
/// the hint-text base, the dimmed captions under the Settings rows and the tab
/// borders, none of which this is about.
pub const TAB_LABEL: Color32 = Color32::from_rgb(0x2B, 0x2B, 0x2B);
/// Accent, used sparingly: the hovered "Open vault" button, the text-selection
/// highlight ([`SELECTION_BG`]), the padlock's hover and the Edit hint's and
/// press outlines.
pub const GOLD: Color32 = Color32::from_rgb(0xB8, 0x96, 0x2E);
/// Destructive actions (the wipe flame and the delete button, both on hover).
pub const DANGER: Color32 = Color32::from_rgb(0x8B, 0x00, 0x00);
/// Disabled widget text.
pub const DISABLED: Color32 = Color32::from_rgb(0xAA, 0xAA, 0xAA);
/// Placeholder ("hint") text inside an empty `TextEdit`.
///
/// A watermark, not content. egui paints hint text in
/// `Visuals::weak_text_color()`, which is `gray_out(text_color())` — a 50/50
/// blend of the body text colour with `noninteractive.weak_bg_fill`. With this
/// palette's near-black [`TEXT_PRIMARY`] that lands on `#828282`, close enough
/// to real input that every placeholder in the application — "Contact name…",
/// "agamem1…", "Master password…" — read as text the application had already
/// filled in rather than as an instruction to replace.
///
/// Deliberately low-contrast against [`BACKGROUND`], which is why it is *not*
/// in `every_text_on_background_pairing_is_readable`: a placeholder that meets
/// the contrast bar for body text is a placeholder that looks like body text,
/// and it disappears the moment the field holds anything at all.
///
/// An even value, because [`crate::ui::dialogs::text_edit_with_hint`] reaches
/// this colour through that same halving blend and odd channels would land one
/// short.
pub const HINT_TEXT: Color32 = Color32::from_rgb(0xB4, 0xB4, 0xB4);
/// Text-selection highlight.
///
/// The accent, not the pale blue it used to be: on a white page with near-black
/// text, a light blue wash barely read as a selection at all, and the one place
/// the palette already has for "this is picked out" is [`GOLD`]. Near-black text
/// on it clears WCAG AA comfortably — see `every_text_on_background_pairing_is_readable`.
pub const SELECTION_BG: Color32 = GOLD;
/// Hovered (not selected) note row.
pub const NOTE_HOVER_BG: Color32 = Color32::from_rgb(0xEB, 0xEB, 0xEB);
/// Selected note row background.
pub const NOTE_SELECTED_BG: Color32 = Color32::from_rgb(0xDC, 0xDC, 0xDC);
/// 3 px left-edge accent bar on the selected row.
pub const NOTE_SELECTED_BAR: Color32 = Color32::from_rgb(0x0B, 0x0F, 0x1A);

// ── Top bar ───────────────────────────────────────────────────────────────────

/// Fill behind the three dropdown triggers: a near-black dark grey.
///
/// The bar used to carry the page background with dark grey labels on it. It is
/// now a dark strip with white labels, which is what separates the menu bar from
/// the white page underneath it without a rule.
///
/// Note this is *not* [`TOPBAR_BG`], despite the name of that constant: the
/// palette's `TOPBAR_BG` (`#0B0F1A`) is the fill of the primary buttons and of
/// the selected-row accent bar, and changing it would repaint every dialog's
/// action button. Only the bar itself is defined here.
pub const TOPBAR_FILL: Color32 = Color32::from_rgb(0x1C, 0x1C, 0x1C);
// There is no longer a pair of TRIGGER_TEXT / TRIGGER_TEXT_HOVER colours: the
// bar is dark and its labels are [`TEXT_ON_DARK`] in both states, with hover
// answered by the heavier font cut alone. Two constants holding the same white
// would only invite one of them to drift.

/// Slight lightening painted under a trigger while the mouse button is held.
///
/// Lighter than the bar, not darker: on a near-black strip a light flash is the
/// only press feedback that reads at all.
pub const TRIGGER_PRESSED_BG: Color32 = Color32::from_rgb(0x38, 0x38, 0x38);

// ── Secondary semantic colours ────────────────────────────────────────────────
//
// Not in the specification's table, but the UI needs them: warnings, success
// toasts and the password-strength meter. They live here so that "no hard-coded
// hex outside theme.rs" holds for the whole crate.

/// Text drawn on top of [`TOPBAR_BG`] or [`DANGER`] fills.
pub const TEXT_ON_DARK: Color32 = Color32::from_rgb(0xFF, 0xFF, 0xFF);
/// Non-fatal warnings and security notices.
pub const WARNING: Color32 = Color32::from_rgb(0xCC, 0x77, 0x00);
/// Confirmations ("Saved", "✓ verified").
pub const SUCCESS: Color32 = Color32::from_rgb(0x22, 0x88, 0x22);
/// Solid fill of the left panel's [Save] button while a note is being edited.
///
/// The one control in the UI that is filled to say "this is the action you are
/// in the middle of"; its label is drawn in [`TEXT_ON_DARK`].
pub const SAVE_ACTIVE_BG: Color32 = Color32::from_rgb(0x4A, 0x9A, 0x5A);
// ── The note list's [+] button ────────────────────────────────────────────────
//
// Three colours the palette did not have. `[+]` is the one control in the
// toolbar that *creates* something, and it was asked to say so: a green wash
// under the pointer and a filled green under the press. The palette had two
// greens — [`SUCCESS`], which is a word of text ("Saved", "✓ verified"), and
// [`SAVE_ACTIVE_BG`], which is the fill of the active [Save] — and neither is
// either of the two states this needs. They are named here rather than written
// at the call site so that "no hard-coded hex outside theme.rs" goes on holding,
// and so the next skin has them to change.

/// Wash painted under `[+]` while the pointer is on it.
///
/// A light green, at about the lightness of [`NOTE_HOVER_BG`] (the grey every
/// other button in the row hovers to), so the row's hover states read as one
/// family with one of them tinted rather than as two different designs. Near-black
/// [`TEXT_PRIMARY`] on it is 17.5:1 — see
/// `every_text_on_background_pairing_is_readable`, which carries the pairing.
pub const ADD_HOVER_BG: Color32 = Color32::from_rgb(0xE6, 0xF2, 0xE9);
/// Solid fill under `[+]` while the button is held.
///
/// A shade off the hover wash, and that is the whole of it: `#D8E8DC` against
/// [`ADD_HOVER_BG`]'s `#E6F2E9`. The press reads as the hover pressed down
/// rather than as a different button.
///
/// It was `#336B3E` — a dark bottle green under a white glyph. On a 25 × 28 px
/// control in a light panel that is not a press, it is the button being
/// replaced by a different one for as long as the mouse is down: the fill went
/// from a wash two shades off the panel to a slab darker than every other
/// surface in the window, and the glyph inverted with it. The press feedback
/// that survives is the one that does not repaint the control — the
/// [`ADD_PRESSED_STROKE`] ring and the
/// [`crate::ui::note_list`] glyph bump — and the glyph itself now stays
/// [`TEXT_PRIMARY`] through all three states.
pub const ADD_PRESSED_BG: Color32 = Color32::from_rgb(0xD8, 0xE8, 0xDC);
/// Outline painted around `[+]` while it is held.
///
/// [`SAVE_ACTIVE_BG`] itself, not a fourth green: the application already owns
/// one mid green and a press is the one moment the `[+]` is the same kind of
/// thing the active [Save] is. It is visible against both the
/// [`ADD_PRESSED_BG`] fill inside it and the [`PANEL_LEFT`] panel outside it.
///
/// It carries more of the press than it used to. Now that the fill is a shade
/// off the hover wash rather than a dark slab, this ring and the glyph's size
/// bump are what say the button is down.
pub const ADD_PRESSED_STROKE: Color32 = SAVE_ACTIVE_BG;

// ── The seven sections ("Tags") ───────────────────────────────────────────────
//
// The section *identity* lives in `notes::model::Section`, which the GUI-free
// emergency decryptor compiles; its *colour* lives here, with the rest of the
// palette, so the data model carries no UI type and the decryptor no colour.
//
// Each is a dark enough cut of its hue to be **text** on this light theme: the
// titlebar draws `#Name` in it on `PANEL_LEFT`, the tag picker and the filter
// draw it on the page and under a hover wash. `every_section_colour_is_readable`
// holds all three pairings to WCAG AA (4.5:1), and the note list's accent bar —
// a 3 px line, not text — to 3:1 on the selected row's grey.
//
// Blue, indigo and violet are close at small sizes whatever values are chosen,
// so **no control tells sections apart by colour alone**: the titlebar, the
// picker and the filter all write the section's name beside its colour, and the
// names are unique within a vault (`notes::model::SectionNames`).

/// Section [`Section::Red`] — "Richard" by default.
pub const SECTION_RED: Color32 = Color32::from_rgb(0xB7, 0x1C, 0x1C);
/// Section [`Section::Orange`] — "Of" by default.
pub const SECTION_ORANGE: Color32 = Color32::from_rgb(0xA8, 0x43, 0x00);
/// Section [`Section::Yellow`] — "York" by default. An ochre: a yellow light
/// enough to look yellow is not readable as text on white.
pub const SECTION_YELLOW: Color32 = Color32::from_rgb(0x80, 0x60, 0x00);
/// Section [`Section::Green`] — "Gave" by default.
pub const SECTION_GREEN: Color32 = Color32::from_rgb(0x1E, 0x6B, 0x23);
/// Section [`Section::Blue`] — "Battle" by default.
pub const SECTION_BLUE: Color32 = Color32::from_rgb(0x15, 0x65, 0xC0);
/// Section [`Section::Indigo`] — "In" by default.
pub const SECTION_INDIGO: Color32 = Color32::from_rgb(0x3F, 0x3F, 0xB5);
/// Section [`Section::Violet`] — "Vain" by default.
pub const SECTION_VIOLET: Color32 = Color32::from_rgb(0x8E, 0x24, 0xAA);

/// The colour of `section`. Fixed: not a setting, and not stored in the vault.
#[must_use]
pub const fn section_color(section: Section) -> Color32 {
    match section {
        Section::Red => SECTION_RED,
        Section::Orange => SECTION_ORANGE,
        Section::Yellow => SECTION_YELLOW,
        Section::Green => SECTION_GREEN,
        Section::Blue => SECTION_BLUE,
        Section::Indigo => SECTION_INDIGO,
        Section::Violet => SECTION_VIOLET,
    }
}

/// Password-strength meter, one colour per score step.
pub const STRENGTH_WEAK: Color32 = DANGER;
/// Password-strength meter: fair.
pub const STRENGTH_FAIR: Color32 = Color32::from_rgb(0xFF, 0x88, 0x00);
/// Password-strength meter: good.
pub const STRENGTH_GOOD: Color32 = Color32::from_rgb(0xCC, 0xAA, 0x00);
/// Password-strength meter: strong.
pub const STRENGTH_STRONG: Color32 = SUCCESS;
/// Unfilled segment of any meter.
pub const METER_EMPTY: Color32 = Color32::from_rgb(0xDD, 0xDD, 0xDD);

/// Builds the global visuals, which `App::verifying` installs once.
#[must_use]
pub fn build_visuals() -> egui::Visuals {
    let mut v = egui::Visuals::light();
    v.window_fill = BACKGROUND;
    v.panel_fill = BACKGROUND;
    v.extreme_bg_color = BACKGROUND;
    v.faint_bg_color = NOTE_HOVER_BG;
    v.override_text_color = Some(TEXT_PRIMARY);

    v.widgets.inactive.bg_fill = BACKGROUND;
    v.widgets.inactive.weak_bg_fill = BACKGROUND;
    v.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, BORDER);

    // Hover keeps dark text on a light fill.
    v.widgets.hovered.bg_fill = NOTE_HOVER_BG;
    v.widgets.hovered.weak_bg_fill = NOTE_HOVER_BG;
    v.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, TEXT_DIM);

    // Pressed is a slight darkening rather than an inverted fill: the buttons
    // that want a dark, high-contrast look set `.fill(TOPBAR_BG)` themselves.
    v.widgets.active.bg_fill = NOTE_SELECTED_BG;
    v.widgets.active.weak_bg_fill = NOTE_SELECTED_BG;
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, TEXT_DIM);
    v.widgets.open.bg_fill = NOTE_SELECTED_BG;
    v.widgets.open.weak_bg_fill = NOTE_SELECTED_BG;
    v.widgets.open.fg_stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);

    v.selection.bg_fill = SELECTION_BG;
    v.selection.stroke = egui::Stroke::new(1.0_f32, TEXT_PRIMARY);
    v.hyperlink_color = TEXT_DIM;
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rough relative-luminance contrast ratio, per WCAG.
    fn contrast(a: Color32, b: Color32) -> f32 {
        fn lum(c: Color32) -> f32 {
            let f = |v: u8| {
                let s = f32::from(v) / 255.0;
                if s <= 0.03928 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
        }
        let (l1, l2) = (lum(a), lum(b));
        let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn palette_matches_the_specification() {
        assert_eq!(BACKGROUND, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(PANEL_LEFT, Color32::from_rgb(0xF4, 0xF4, 0xF4));
        assert_eq!(TOPBAR_BG, Color32::from_rgb(0x0B, 0x0F, 0x1A));
        assert_eq!(TEXT_PRIMARY, Color32::from_rgb(0x0D, 0x0D, 0x0D));
        assert_eq!(TEXT_DIM, Color32::from_rgb(0x55, 0x55, 0x55));
        assert_eq!(BORDER, Color32::from_rgb(0xCC, 0xCC, 0xCC));
        assert_eq!(TAB_LABEL, Color32::from_rgb(0x2B, 0x2B, 0x2B));
        assert_eq!(GOLD, Color32::from_rgb(0xB8, 0x96, 0x2E));
        assert_eq!(DANGER, Color32::from_rgb(0x8B, 0x00, 0x00));
        assert_eq!(DISABLED, Color32::from_rgb(0xAA, 0xAA, 0xAA));
        // The watermark is lighter than disabled text, which is itself lighter
        // than the dimmed secondary text — the three have to stay in that order
        // or a placeholder starts reading as content again.
        assert_eq!(HINT_TEXT, Color32::from_rgb(0xB4, 0xB4, 0xB4));
        // The selection highlight is the accent itself.
        assert_eq!(SELECTION_BG, GOLD);
        assert_eq!(SELECTION_BG, Color32::from_rgb(0xB8, 0x96, 0x2E));
        assert_eq!(NOTE_HOVER_BG, Color32::from_rgb(0xEB, 0xEB, 0xEB));
        assert_eq!(NOTE_SELECTED_BG, Color32::from_rgb(0xDC, 0xDC, 0xDC));
        assert_eq!(NOTE_SELECTED_BAR, Color32::from_rgb(0x0B, 0x0F, 0x1A));
        // The top bar is a near-black strip carrying white labels.
        assert_eq!(TOPBAR_FILL, Color32::from_rgb(0x1C, 0x1C, 0x1C));
        assert_eq!(TEXT_ON_DARK, Color32::from_rgb(0xFF, 0xFF, 0xFF));
        // The [+] button's three greens.
        assert_eq!(ADD_HOVER_BG, Color32::from_rgb(0xE6, 0xF2, 0xE9));
        assert_eq!(ADD_PRESSED_BG, Color32::from_rgb(0xD8, 0xE8, 0xDC));
        assert_eq!(ADD_PRESSED_STROKE, SAVE_ACTIVE_BG);
    }

    /// The `[+]` button's two washes are ordered light → dark, and the press is
    /// only a shade off its own hover.
    ///
    /// Both halves are the assertion. A press no darker than its hover is a
    /// press with no fill feedback at all; a press *much* darker than its hover
    /// is the defect this replaced — a dark slab that repainted the control
    /// instead of pressing it. So the two are compared in both directions, and
    /// the gap between them is held to less than the gap between the hover and
    /// the page.
    #[test]
    fn the_add_buttons_press_is_one_shade_off_its_hover() {
        let on_page = |c| contrast(c, BACKGROUND);
        assert!(
            on_page(ADD_HOVER_BG) < 1.5,
            "the hover wash is a wash, not a fill: {:.2} against the page",
            on_page(ADD_HOVER_BG)
        );
        assert!(
            on_page(ADD_PRESSED_BG) > on_page(ADD_HOVER_BG),
            "the pressed fill is no darker than the hover wash"
        );
        assert!(
            contrast(ADD_PRESSED_BG, ADD_HOVER_BG) < 1.2,
            "the pressed fill is a different colour from its hover rather than \
             a shade of it: {:.2} between the two",
            contrast(ADD_PRESSED_BG, ADD_HOVER_BG)
        );
        assert!(
            on_page(ADD_PRESSED_BG) < on_page(SAVE_ACTIVE_BG),
            "the pressed fill is as dark as a filled button: {:.2} vs {:.2}",
            on_page(ADD_PRESSED_BG),
            on_page(SAVE_ACTIVE_BG)
        );
        // …and the outline can be seen against the fill it rings and the panel
        // it sits on. It carries the press now that the fill barely moves.
        assert!(contrast(ADD_PRESSED_STROKE, ADD_PRESSED_BG) > 1.4);
        assert!(contrast(ADD_PRESSED_STROKE, PANEL_LEFT) > 2.0);
    }

    #[test]
    fn every_text_on_background_pairing_is_readable() {
        // WCAG AA for normal text is 4.5:1. These are the pairings the UI
        // actually renders.
        for (fg, bg, label) in [
            (TEXT_PRIMARY, BACKGROUND, "text on background"),
            (TEXT_PRIMARY, PANEL_LEFT, "text on the left panel"),
            (TEXT_PRIMARY, NOTE_SELECTED_BG, "text on selected row"),
            (TEXT_PRIMARY, NOTE_HOVER_BG, "text on hovered row"),
            (
                TEXT_PRIMARY,
                SELECTION_BG,
                "selected text on the gold highlight",
            ),
            (
                TEXT_PRIMARY,
                ADD_HOVER_BG,
                "the [+] glyph on its hover wash",
            ),
            (
                TEXT_PRIMARY,
                ADD_PRESSED_BG,
                "the [+] glyph on its pressed fill",
            ),
            (TEXT_DIM, BACKGROUND, "dimmed text on background"),
            (TAB_LABEL, BACKGROUND, "an unopened tab heading"),
            (TEXT_ON_DARK, TOPBAR_BG, "white on the primary button"),
            (DANGER, BACKGROUND, "the wipe flame on hover"),
            (TEXT_DIM, PANEL_LEFT, "the wipe flame at rest, on the panel"),
            (TEXT_ON_DARK, TOPBAR_FILL, "dropdown trigger on the top bar"),
            (
                TEXT_ON_DARK,
                TRIGGER_PRESSED_BG,
                "dropdown trigger while it is pressed",
            ),
        ] {
            let ratio = contrast(fg, bg);
            assert!(ratio >= 4.5, "{label}: contrast {ratio:.2} is below 4.5:1");
        }
    }

    /// The wipe flame is plainly quieter at rest than it is under the pointer.
    ///
    /// It is painted in [`TEXT_DIM`] until the pointer is on it and in
    /// [`DANGER`] from then on, which is the note list's `[🗑]` exactly. Three
    /// properties, and all three are the specification: both colours clear WCAG
    /// AA on the page, because a control the user has to notice may not be a
    /// whisper in either state; the hovered one is plainly *darker*, or pointing
    /// at the button would be a state change in name only; and only the hovered
    /// one is red, which is what makes red mean "this is about to destroy
    /// something" rather than merely "this is a button".
    ///
    /// The resting colour used to be a second red, `DANGER_SOFT`. It is gone,
    /// and this records why: a red that is only *slightly* lighter than DANGER
    /// made the control look armed at rest and made the hover almost invisible.
    #[test]
    fn the_wipe_flame_is_quieter_at_rest_than_under_the_pointer() {
        let on_page = |c| contrast(c, BACKGROUND);
        for (colour, label) in [(TEXT_DIM, "at rest"), (DANGER, "on hover")] {
            assert!(
                on_page(colour) >= 4.5,
                "the flame {label} is {:.2} on the page, below 4.5:1",
                on_page(colour)
            );
        }
        assert!(
            on_page(DANGER) > on_page(TEXT_DIM),
            "the hovered flame is no stronger than the resting one: {:.2} vs {:.2}",
            on_page(DANGER),
            on_page(TEXT_DIM),
        );
        assert!(
            DANGER.r() > DANGER.g() + 0x40 && DANGER.r() > DANGER.b() + 0x40,
            "the hovered flame is not plainly red: {DANGER:?}"
        );
        assert!(
            TEXT_DIM.r() == TEXT_DIM.g() && TEXT_DIM.g() == TEXT_DIM.b(),
            "the resting flame is not a neutral grey: {TEXT_DIM:?}"
        );
    }

    /// The tab headings are darker than secondary text and lighter than body
    /// text, and it has to stay that way in that order.
    ///
    /// Darker than [`TEXT_DIM`] is the legibility fix. Lighter than
    /// [`TEXT_PRIMARY`] is what the fix must not cost: the open tab is drawn in
    /// the body colour, and a heading that matched it would leave the border
    /// weight as the only thing saying which of the seven is open.
    #[test]
    fn tab_heading_is_darker_than_secondary_text_and_lighter_than_body() {
        let on_page = |c| contrast(c, BACKGROUND);
        assert!(
            on_page(TAB_LABEL) > on_page(TEXT_DIM),
            "the tab heading is no darker than the secondary grey it replaced: \
             {:.2} vs {:.2}",
            on_page(TAB_LABEL),
            on_page(TEXT_DIM),
        );
        assert!(
            on_page(TAB_LABEL) < on_page(TEXT_PRIMARY),
            "the tab heading has reached the body colour the open tab uses: \
             {:.2} vs {:.2}",
            on_page(TAB_LABEL),
            on_page(TEXT_PRIMARY),
        );
    }

    /// Every section colour reads as text everywhere the UI writes a section's
    /// name, and the accent bar shows on the selected row.
    #[test]
    fn every_section_colour_is_readable() {
        for section in Section::ALL {
            let colour = section_color(section);
            for (bg, label) in [
                (BACKGROUND, "the page"),
                (PANEL_LEFT, "the titlebar and the left panel"),
                (NOTE_HOVER_BG, "a hovered menu row"),
            ] {
                let ratio = contrast(colour, bg);
                assert!(
                    ratio >= 4.5,
                    "{section:?} on {label}: contrast {ratio:.2} is below 4.5:1"
                );
            }
            // The note list's bar is a 3 px line, a graphical object: WCAG's
            // 3:1 for non-text contrast, on the selected row's grey.
            let bar = contrast(colour, NOTE_SELECTED_BG);
            assert!(bar >= 3.0, "{section:?} bar on a selected row: {bar:.2}");
        }
    }

    /// Seven different colours, in the canonical order, none of them the
    /// untagged selection bar — so a tagged row never looks untagged.
    #[test]
    fn the_section_colours_are_seven_and_in_order() {
        let colours = Section::ALL.map(section_color);
        assert_eq!(
            colours,
            [
                SECTION_RED,
                SECTION_ORANGE,
                SECTION_YELLOW,
                SECTION_GREEN,
                SECTION_BLUE,
                SECTION_INDIGO,
                SECTION_VIOLET,
            ]
        );
        for (i, a) in colours.iter().enumerate() {
            assert_ne!(*a, NOTE_SELECTED_BAR);
            for b in &colours[i + 1..] {
                assert_ne!(a, b);
            }
        }
        // The hue does what the name says: red is the reddest, blue the bluest.
        assert!(SECTION_RED.r() > SECTION_RED.g() && SECTION_RED.r() > SECTION_RED.b());
        assert!(SECTION_GREEN.g() > SECTION_GREEN.r() && SECTION_GREEN.g() > SECTION_GREEN.b());
        assert!(SECTION_BLUE.b() > SECTION_BLUE.r() && SECTION_BLUE.b() > SECTION_BLUE.g());
    }

    #[test]
    fn visuals_apply_the_palette() {
        let v = build_visuals();
        assert_eq!(v.panel_fill, BACKGROUND);
        assert_eq!(v.override_text_color, Some(TEXT_PRIMARY));
        assert_eq!(v.selection.bg_fill, SELECTION_BG);
        assert_eq!(v.widgets.hovered.bg_fill, NOTE_HOVER_BG);
    }
}
