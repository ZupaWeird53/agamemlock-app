//! The one window every in-scope dialog is drawn in.
//!
//! Settings and its three help pages, Identity & Contacts and every dialog
//! reachable from Settings — plus the Delete-leftover-files sub-window and the
//! post-restore Safety copy notice — are drawn through [`show`], and through
//! nothing else. One implementation each of:
//!
//! * **the rectangle** — [`outer_rect`]: the **whole area to the right of the
//!   note list** ([`full_area_rect`]) — flush with the note list's right-hand
//!   border, the bottom of the top bar, the window's right edge and the top of
//!   the status bar. It covers the note titlebar, the editor and its counter
//!   completely; nothing of the note shows while a window is open, and the main
//!   window does not draw the note behind one at all. It is computed from the
//!   layout constants of the panels around it, never measured off the frame, so
//!   it is the same for every window, tab, page and step, with or without a
//!   selected note. On the lock screen, which has no note list, it is the same
//!   size centred in the window ([`Placement::Centred`]).
//! * **the look** — flat and fully opaque: a header ([`theme::WINDOW_HEADER_BG`])
//!   carrying the title bar, the navigation row and the tab strip; a body
//!   ([`theme::WINDOW_BODY_BG`]) in which text fields are white
//!   ([`theme::WINDOW_FIELD_BG`]); a 1 px rule between them and a 1 px border
//!   round the whole, no shadow. Not draggable, never resized, never faded in.
//! * **the type scale** — [`BODY_FONT`] for everything in a body and
//!   [`HEADING_FONT`] for titles, tab labels and section headings. A body `Ui`
//!   carries both as its text styles, so a `TextEdit` or a default button inside
//!   one is already the right size; the shared password helpers in
//!   [`crate::ui::dialogs`] ask [`font`] for theirs, which answers the window size
//!   inside a window and the size they always had on the lock screen.
//! * **the chrome** — the title on the left of the title bar and the `✕` in its
//!   right-hand corner; under it, in sub-windows, the navigation row: `← Back`
//!   at its left and, for a multi-step dialog, "Step X of N" on the same row at
//!   the right ([`Nav`]); in a tabbed window, the tab strip ([`Tabs`],
//!   [`show_tabbed`]); at the bottom, a footer row for the dialog's own buttons
//!   and, for paged content, the page control in one fixed place ([`Pages`]).
//!
//! # No scrolling
//!
//! Nothing drawn here scrolls, and no body may contain a `ScrollArea` but the
//! Licences view's (`info_screen::licences_body`, one continuous scroll over
//! the third-party notices — the one scrolling window the owner allows):
//! `no_window_in_scope_contains_a_scroll_area` scans the sources and fails if
//! another appears, and `every_scrolling_surface_in_the_interface_is_on_the_list`
//! does the same for the whole interface. Content that does not fit is split into steps (password dialogs)
//! or pages (read-only content and lists), shortened, or moved into a
//! sub-window — never scrolled, never shrunk below [`BODY_FONT`] and never
//! clipped at the edge. The body is clipped to its rectangle, and every frame
//! records how tall its content actually was ([`fit_of`], tests only), which is
//! what the fit tests read.

use eframe::egui;
use egui::{Align, Color32, Layout, Rect, RichText, Sense, Vec2};

use crate::ui::theme;

/// Every line of body text in a window: labels, fields, hints, notes, checklists,
/// strength labels, error and warning lines, table rows, buttons, and the step
/// and page indicators.
pub(crate) const BODY_FONT: f32 = 12.0;
/// Window titles, tab labels and section headings — the only other size a
/// window may use.
pub(crate) const HEADING_FONT: f32 = 13.0;

/// Where a window goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placement {
    /// The whole area right of the note list in the main window: see
    /// [`full_area_rect`].
    FullArea,
    /// The same size, centred in the application window — the lock screen,
    /// which has no note list (the restore flow and its Safety copy).
    Centred,
}

impl Placement {
    /// The placement for the screen the window is drawn over.
    #[must_use]
    pub(crate) fn for_screen(screen: crate::app::AppScreen) -> Self {
        match screen {
            crate::app::AppScreen::Main => Self::FullArea,
            crate::app::AppScreen::Lock | crate::app::AppScreen::Locking => Self::Centred,
        }
    }
}

/// The window's rectangle in the main window: **the whole area to the right of
/// the note list**, computed from the layout constants of the panels around it
/// — never measured off a frame (D1).
///
/// * **left**: on the note list's 1 px divider
///   (`main_window::LEFT_PANEL_DIVIDER_W`), so the window's own 1 px border is
///   painted over that divider rather than beside it — one line, not two;
/// * **top**: the bottom of the top bar (`main_window::TOPBAR_OUTER_H`). The
///   top bar has no rule of its own, so the border is the only line there;
/// * **right**: the application window's right edge;
/// * **bottom**: on the status bar's 1 px rule (`main_window::STATUS_RULE_H`),
///   for the reason the left edge sits on the divider — the border and the rule
///   are the same pixel row.
///
/// So the note titlebar, the editor and its character counter are covered
/// completely, and the rectangle is the same for every window, tab, page and
/// step, with or without a selected note. In the 599 × 414 window it is
/// **448 × 361 at (151, 27)** (`the_rect_is_flush_on_all_four_sides`).
#[must_use]
pub(crate) fn full_area_rect(ctx: &egui::Context) -> Rect {
    use crate::ui::main_window as mw;
    let screen = ctx.content_rect();
    Rect::from_min_max(
        egui::pos2(
            screen.left() + mw::LEFT_PANEL_OUTER_W - mw::LEFT_PANEL_DIVIDER_W,
            screen.top() + mw::TOPBAR_OUTER_H,
        ),
        egui::pos2(
            screen.right(),
            screen.bottom() - mw::STATUS_BAR_OUTER_H + mw::STATUS_RULE_H,
        ),
    )
}

/// The window's rectangle for `placement`.
#[must_use]
pub(crate) fn outer_rect(ctx: &egui::Context, placement: Placement) -> Rect {
    let full = full_area_rect(ctx);
    match placement {
        Placement::FullArea => full,
        Placement::Centred => {
            let centred = Rect::from_center_size(ctx.content_rect().center(), full.size());
            centred.translate(centred.min.round() - centred.min)
        }
    }
}

// ── Chrome geometry ───────────────────────────────────────────────────────────

/// Inner margin between the border and the body and footer, on every side.
const FRAME_MARGIN: f32 = 5.0;
/// Width of the border.
const BORDER_W: f32 = 1.0;
/// Space above the first row of the header, and below its last.
const HEADER_PAD: f32 = 3.0;
/// Gap between two rows of the header.
const HEADER_ROW_GAP: f32 = 2.0;
/// Height of the title bar.
const TITLE_H: f32 = 18.0;
/// Height of the navigation row: `← Back` and "Step X of N".
const NAV_H: f32 = 16.0;
/// Height of the tab strip of a tabbed window (Info, Identity & Contacts) —
/// one tab selector (`identity_dialog::tab_button`) high.
const TAB_STRIP_H: f32 = 24.0;
/// Height of the footer row: the dialog's own buttons, and the page control.
const FOOTER_H: f32 = 24.0;
/// Gap above the footer row.
const FOOTER_GAP: f32 = 2.0;
/// Side of the title bar's `✕` hit area.
const CLOSE_SIDE: f32 = 16.0;
/// How far the `✕` strokes sit inside its hit area.
const CLOSE_INSET: f32 = 4.0;
/// Height of a footer button.
pub(crate) const BUTTON_H: f32 = 22.0;
/// Vertical rhythm inside a body: tighter than egui's default, the same in
/// every window.
pub(crate) const ROW_GAP: f32 = 3.0;

/// The navigation row under the title bar, or its absence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Nav {
    /// A top-level window — Settings, Info, Identity & Contacts. No Back and no
    /// navigation row: only the `✕`.
    TopLevel,
    /// A sub-window. The row is always reserved, so the body starts in the same
    /// place whether Back is drawn or not.
    Sub {
        /// Whether `← Back` is drawn — see [`back_shown`].
        back: bool,
        /// The step this dialog is on, when it has more than one.
        step: Option<Step>,
    },
}

/// Where a multi-step dialog is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Step {
    /// Zero-based index of the step on screen.
    pub index: usize,
    /// How many steps the dialog has.
    pub count: usize,
}

impl Step {
    /// "Step X of N".
    #[must_use]
    pub(crate) fn label(self) -> String {
        crate::i18n::fill(
            crate::i18n::t().step_label,
            &[("x", &(self.index + 1)), ("n", &self.count)],
        )
    }
    /// Whether this is the dialog's last step, which carries its main action.
    #[must_use]
    pub(crate) fn is_last(self) -> bool {
        self.index + 1 >= self.count
    }
}

/// Decision 8: whether `← Back` is drawn.
///
/// On step 2 or later it always is, and goes to the previous step. On step 1 —
/// and in a single-step dialog — only when the dialog was opened from the
/// Settings window, where it abandons the flow and goes back to the panel.
#[must_use]
pub(crate) fn back_shown(step: Option<Step>, from_settings: bool) -> bool {
    step.is_some_and(|s| s.index > 0) || from_settings
}

/// Paged content: which page is on screen, and how many there are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Pages {
    /// Zero-based index of the page on screen.
    pub index: usize,
    /// How many pages there are. One or fewer draws no page control.
    pub count: usize,
}

impl Pages {
    /// "X/N", as the page control prints it.
    #[must_use]
    pub(crate) fn label(self) -> String {
        format!("{}/{}", self.index + 1, self.count.max(1))
    }
}

/// How many pages `items` items take at `per_page` a page. Never zero: an empty
/// list is one empty page.
#[must_use]
pub(crate) fn page_count(items: usize, per_page: usize) -> usize {
    items.div_ceil(per_page.max(1)).max(1)
}

/// What one window is.
pub(crate) struct Spec<'a> {
    /// The title, and the name the window's `Area` is found by.
    pub title: &'a str,
    /// Where it goes.
    pub placement: Placement,
    /// The navigation row.
    pub nav: Nav,
    /// The page control, for paged content.
    pub pages: Option<Pages>,
    /// The job this window is waiting on. While it runs nothing in the window
    /// takes input, and `✕`, Escape and Back are refused with a status-bar hint
    /// instead of acting — see [`take_refusal`].
    pub busy: Option<crate::jobs::Kind>,
    /// Whether the footer row is reserved. A window with no buttons and no
    /// pages — Settings — gives its height to the body.
    pub footer: bool,
    /// The tab strip of a tabbed window — part of the header, under the title.
    pub tabs: Option<Tabs<'a>>,
    /// Whether the window is **held** (D7): `✕`, `← Back` and Escape do
    /// nothing but record a refusal the main window answers on the status bar
    /// ([`take_held_refusal`]). The recovery-code screen of Back up vault, until
    /// its checkbox is ticked.
    pub held: bool,
    /// A link-style button at the right of the navigation row, opposite
    /// `← Back`: About's **Licences** (`LIC-02`). Reported in
    /// [`Shown::nav_action`]. Drawn only in a sub-window with no step label,
    /// and it takes no height from the body.
    pub nav_action: Option<&'a str>,
}

/// A tabbed window's tab strip: its labels, and which one is open.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Tabs<'a> {
    /// One label per tab, in order.
    pub labels: &'a [&'a str],
    /// The index of the open tab.
    pub open: usize,
}

impl<'a> Spec<'a> {
    /// A top-level window.
    #[must_use]
    pub(crate) fn top_level(title: &'a str, placement: Placement) -> Self {
        Self {
            title,
            placement,
            nav: Nav::TopLevel,
            pages: None,
            busy: None,
            footer: true,
            tabs: None,
            held: false,
            nav_action: None,
        }
    }

    /// A sub-window.
    #[must_use]
    pub(crate) fn sub(
        title: &'a str,
        placement: Placement,
        back: bool,
        step: Option<Step>,
    ) -> Self {
        Self {
            title,
            placement,
            nav: Nav::Sub { back, step },
            pages: None,
            busy: None,
            footer: true,
            tabs: None,
            held: false,
            nav_action: None,
        }
    }

    /// With the page control.
    #[must_use]
    pub(crate) fn paged(mut self, pages: Pages) -> Self {
        self.pages = Some(pages);
        self
    }

    /// With a tab strip in the header.
    #[must_use]
    pub(crate) fn tabbed(mut self, tabs: Tabs<'a>) -> Self {
        self.tabs = Some(tabs);
        self
    }

    /// With no footer row.
    #[must_use]
    pub(crate) fn without_footer(mut self) -> Self {
        self.footer = false;
        self
    }

    /// Waiting on `busy`, if any.
    #[must_use]
    pub(crate) fn busy(mut self, busy: Option<crate::jobs::Kind>) -> Self {
        self.busy = busy;
        self
    }

    /// Held when `held`: see [`Spec::held`](field@Spec::held).
    #[must_use]
    pub(crate) fn held(mut self, held: bool) -> Self {
        self.held = held;
        self
    }

    /// With a link-style button labelled `label` at the right of the
    /// navigation row: see [`Spec::nav_action`](field@Spec::nav_action).
    #[must_use]
    pub(crate) fn nav_action(mut self, label: &'a str) -> Self {
        self.nav_action = Some(label);
        self
    }
}

/// What the chrome reported this frame.
pub(crate) struct Shown {
    /// `✕` or Escape: cancel the whole flow. Never set while busy.
    pub close: bool,
    /// `← Back`. Never set while busy.
    pub back: bool,
    /// The page the control moved to, if it moved.
    pub page: Option<usize>,
    /// The navigation row's own button ([`Spec::nav_action`]) was pressed.
    /// Never set while busy.
    pub nav_action: bool,
}

/// The rectangles a window is laid out in, from the outside in.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Geometry {
    /// The header: everything above the rule under the title bar, navigation
    /// row and tab strip, painted in [`theme::WINDOW_HEADER_BG`].
    pub header: Rect,
    /// The title bar.
    pub title: Rect,
    /// The navigation row, for a sub-window.
    pub nav: Option<Rect>,
    /// The tab strip, for a tabbed window.
    pub tabs: Option<Rect>,
    /// The body.
    pub body: Rect,
    /// The footer row.
    pub footer: Rect,
}

/// Lays the chrome out inside `outer`: the header (title bar, then the
/// navigation row of a sub-window or the tab strip of a tabbed one), a 1 px
/// rule, the body and the footer row.
#[must_use]
pub(crate) fn layout(outer: Rect, nav: Nav, tabbed: bool, footer_row: bool) -> Geometry {
    let inside = outer.shrink(BORDER_W);
    let inner = outer.shrink(BORDER_W + FRAME_MARGIN);
    let row = |top: f32, h: f32| {
        Rect::from_min_size(egui::pos2(inner.left(), top), Vec2::new(inner.width(), h))
    };
    let title = row(inside.top() + HEADER_PAD, TITLE_H);
    let mut last = title;
    let nav_rect = match nav {
        Nav::TopLevel => None,
        Nav::Sub { .. } => {
            last = row(last.bottom() + HEADER_ROW_GAP, NAV_H);
            Some(last)
        }
    };
    let tabs = tabbed.then(|| {
        last = row(last.bottom() + HEADER_ROW_GAP, TAB_STRIP_H);
        last
    });
    let header = Rect::from_min_max(
        inside.min,
        egui::pos2(inside.right(), last.bottom() + HEADER_PAD),
    );
    let footer = Rect::from_min_max(
        egui::pos2(inner.left(), inner.bottom() - FOOTER_H),
        inner.max,
    );
    let body_bottom = if footer_row {
        footer.top() - FOOTER_GAP
    } else {
        inner.bottom()
    };
    let body = Rect::from_min_max(
        egui::pos2(inner.left(), header.bottom() + 1.0 + FRAME_MARGIN),
        egui::pos2(inner.right(), body_bottom),
    );
    Geometry {
        header,
        title,
        nav: nav_rect,
        tabs,
        body,
        footer,
    }
}

/// The one id **every** in-scope window's `Area` is stored under, whatever its
/// title (UI pass 3, smoothness).
///
/// Each title used to have an `Area` of its own. egui lays out an `Area` it has
/// never seen invisibly — its sizing pass — and repaints after it, and it
/// treats a layer that was not visible last frame as new: it moves it to the
/// top and asks for another frame. So the first opening of each window cost a
/// discarded pass, and every switch from one window to another (Settings → a
/// help page, Back up vault → its recovery code) was a layer appearing and one
/// disappearing — a re-run pass and an extra presented frame each time. One id
/// for all of them is one layer: a switch is the same `Area` drawing different
/// content, at the same constant rectangle.
///
/// The `Area` is also kept alive with nothing in it while no window is open
/// ([`keep_alive`]), so opening a window is not a layer appearing either.
#[must_use]
pub(crate) fn area_id() -> egui::Id {
    egui::Id::new("agamemlock_window")
}

/// The id under which this pass records which window it drew, for
/// `app::window_rect`.
fn drawn_title_id() -> egui::Id {
    egui::Id::new("agamemlock_window_drawn")
}

/// Starts a pass: no window has been drawn in it yet.
pub(crate) fn begin_pass(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp::<Option<String>>(drawn_title_id(), None));
}

/// The title of the window drawn in this pass, if one was.
#[must_use]
pub(crate) fn drawn_title(ctx: &egui::Context) -> Option<String> {
    ctx.data(|d| d.get_temp::<Option<String>>(drawn_title_id()).flatten())
}

/// Ends a pass: when no window was drawn in it, the shared `Area` is drawn
/// empty — zero size, taking no input and painting nothing — so that it stays
/// the visible layer it is when a window is up, and opening one is not a new
/// layer (see [`area_id`]).
pub(crate) fn keep_alive(ctx: &egui::Context) {
    if drawn_title(ctx).is_some() {
        return;
    }
    egui::Area::new(area_id())
        .fixed_pos(full_area_rect(ctx).min)
        .movable(false)
        .interactable(false)
        .constrain(false)
        .fade_in(false)
        .order(egui::Order::Middle)
        .show(ctx, |_| {});
}

/// Draws the window `spec` describes and hands `add` its body and its footer.
///
/// The body is a top-down `Ui` clipped to its rectangle with the window type
/// scale installed; the footer is a right-to-left row the dialog puts its
/// buttons in, last action first. While `spec.busy` names a job both are
/// disabled.
pub(crate) fn show(
    ctx: &egui::Context,
    spec: &Spec<'_>,
    add: impl FnOnce(&mut egui::Ui, &mut egui::Ui),
) -> Shown {
    show_tabbed(ctx, spec, |body, footer, _| add(body, footer))
}

/// [`show`] for a tabbed window: `add` is also told which tab to draw — the one
/// picked in the strip **this pass**, if any, so the frame that registers a tab
/// click is the frame that draws that tab's body (never an empty one, never the
/// old one).
#[allow(clippy::too_many_lines)] // one window, drawn top to bottom
pub(crate) fn show_tabbed(
    ctx: &egui::Context,
    spec: &Spec<'_>,
    add: impl FnOnce(&mut egui::Ui, &mut egui::Ui, usize),
) -> Shown {
    let outer = outer_rect(ctx, spec.placement);
    let geo = layout(
        outer,
        spec.nav,
        spec.tabs.is_some(),
        spec.footer || spec.pages.is_some_and(|p| p.count > 1),
    );
    let busy = spec.busy.is_some();

    let mut close = false;
    let mut back = false;
    let mut nav_action = false;
    let mut page = None;
    let mut tab = None;

    // An `Area` egui has never laid out is drawn **invisible** on that pass —
    // its sizing pass — and a window used to appear one frame after the click
    // that opened it, then fade in over the next several. The fade is off, and
    // the sizing pass is never presented: the pass is re-run (egui's own
    // mechanism, the one `Grid` uses for the same reason) and the frame shows
    // the window final. See `ui::frame`.
    if egui::AreaState::load(ctx, area_id()).is_none() {
        ctx.request_discard("a window's first appearance is its sizing pass");
    }
    ctx.data_mut(|d| {
        d.insert_temp::<Option<String>>(drawn_title_id(), Some(spec.title.to_owned()));
    });
    egui::Area::new(area_id())
        .fixed_pos(outer.min)
        .movable(false)
        .interactable(true)
        .constrain(false)
        .fade_in(false)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            // The whole rectangle is claimed, so the area is exactly `outer`
            // whatever the body draws, and a click anywhere on it stays in it.
            let (rect, _) = ui.allocate_exact_size(outer.size(), Sense::click());
            debug_assert!((rect.min - outer.min).length() < 0.5);
            let painter = ui.painter();
            // Fully opaque: the body colour over the whole rectangle, the
            // header colour over the header, the 1 px rule between them, and the
            // border on top of both. Nothing behind the window shows through.
            painter.rect(
                outer,
                0.0,
                theme::WINDOW_BODY_BG,
                egui::Stroke::NONE,
                egui::StrokeKind::Inside,
            );
            painter.rect_filled(geo.header, 0.0, theme::WINDOW_HEADER_BG);
            let rule = Rect::from_min_size(
                egui::pos2(geo.header.left(), geo.header.bottom()),
                Vec2::new(geo.header.width(), 1.0),
            );
            painter.rect_filled(rule, 0.0, theme::BORDER);
            painter.rect_stroke(
                outer,
                0.0,
                egui::Stroke::new(BORDER_W, theme::BORDER),
                egui::StrokeKind::Inside,
            );

            // Title bar: the title and the `✕`.
            painter.text(
                geo.title.left_center(),
                egui::Align2::LEFT_CENTER,
                spec.title,
                egui::FontId::new(
                    HEADING_FONT,
                    egui::FontFamily::Name(theme::FONT_MEDIUM.into()),
                ),
                theme::TEXT_PRIMARY,
            );
            if close_button(ui, geo.title) {
                close = true;
            }

            // Navigation row.
            if let (
                Nav::Sub {
                    back: back_on,
                    step,
                },
                Some(nav),
            ) = (spec.nav, geo.nav)
            {
                let mut row = child(ui, nav, Layout::left_to_right(Align::Center));
                // Every control in the row exactly one line of text tall, as in
                // the checklist: at egui's 18 px interact height the `← Back`
                // button and the step label were centred on a row 2 px taller
                // than [`NAV_H`], which put their text 1 px below the row and
                // clipped its last pixel (Part 1.3, deviation table).
                row.spacing_mut().interact_size.y = 0.0;
                if busy {
                    row.disable();
                }
                if back_on && back_button(&mut row) {
                    back = true;
                }
                if let Some(step) = step.filter(|s| s.count > 1) {
                    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(step.label())
                                .size(BODY_FONT)
                                .color(theme::TEXT_DIM),
                        );
                    });
                } else if let Some(label) = spec.nav_action {
                    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if nav_action_link(ui, label) {
                            nav_action = true;
                        }
                    });
                }
            }

            // Tab strip.
            if let (Some(tabs), Some(strip)) = (spec.tabs, geo.tabs) {
                let mut row = child(ui, strip, Layout::left_to_right(Align::Center));
                for (i, label) in tabs.labels.iter().enumerate() {
                    if crate::ui::identity_dialog::tab_button(&mut row, label, i == tabs.open)
                        && i != tabs.open
                    {
                        tab = Some(i);
                    }
                }
            }

            // Page control: one fixed place, the centre of the footer row.
            if let Some(pages) = spec.pages.filter(|p| p.count > 1) {
                let pager = Rect::from_center_size(
                    geo.footer.center(),
                    Vec2::new(pager_width(ui, pages), BUTTON_H),
                );
                let mut row = child(ui, pager, Layout::left_to_right(Align::Center));
                install_type_scale(&mut row);
                if let Some(p) = pager_control(&mut row, pages) {
                    page = Some(p);
                }
            }

            let mut body = child(ui, geo.body, Layout::top_down(Align::Min));
            let mut footer = child(ui, geo.footer, Layout::right_to_left(Align::Center));
            for u in [&mut body, &mut footer] {
                install_type_scale(u);
                // Text fields are white on the window's grey, for contrast.
                u.visuals_mut().extreme_bg_color = theme::WINDOW_FIELD_BG;
                u.visuals_mut().text_edit_bg_color = Some(theme::WINDOW_FIELD_BG);
                if busy {
                    u.disable();
                }
            }
            add(
                &mut body,
                &mut footer,
                tab.or(spec.tabs.map(|t| t.open)).unwrap_or(0),
            );
            record_fit(ctx, spec.title, geo.body, body.min_rect());
        });

    // Taken, not just read (`BUG-20`): an Escape that answers this window is
    // spent here. Left in the queue, the note list read it later in the same
    // pass, saw no window open by then and closed the search too — query, tag
    // filter and Content tick wiped — although an active search survives a
    // window closed by its `✕` (§12).
    let escape = ctx.input_mut(|i| {
        let pressed = i.key_pressed(egui::Key::Escape);
        if pressed {
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key {
                        key: egui::Key::Escape,
                        pressed: true,
                        ..
                    }
                )
            });
        }
        pressed
    });
    if escape {
        close = true;
    }
    if busy {
        nav_action = false;
    }
    if busy && (close || back) {
        // Decision 33: nothing that would close or replace the window acts while
        // its job is out; the status bar says why.
        if let Some(kind) = spec.busy {
            ctx.data_mut(|d| d.insert_temp(refusal_id(), kind));
        }
        close = false;
        back = false;
    }
    if spec.held && (close || back) {
        // D7: the window cannot be left yet; the status bar says why.
        ctx.data_mut(|d| d.insert_temp(held_refusal_id(), true));
        close = false;
        back = false;
    }
    Shown {
        close,
        back,
        page,
        nav_action,
    }
}

/// A child `Ui` laid out in `rect`, clipped to it.
fn child(ui: &mut egui::Ui, rect: Rect, layout: Layout) -> egui::Ui {
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(layout));
    c.shrink_clip_rect(rect);
    c.spacing_mut().item_spacing.y = ROW_GAP;
    c
}

/// The name of the text style that marks a `Ui` as inside a window.
///
/// Not a style anything is drawn in: its presence in a `Ui`'s text styles is
/// how [`font`] tells a window body from the lock screen, and a child `Ui`
/// inherits it with the rest of its parent's style.
const MARKER: &str = "agamemlock_window_body";

/// Puts the window type scale on `ui`: every text style [`BODY_FONT`], except
/// the heading style at [`HEADING_FONT`].
///
/// `pub(crate)` for the one popup a window opens — the auto-lock combo's menu,
/// which egui lays out in an `Area` of its own with the global style.
pub(crate) fn install_type_scale(ui: &mut egui::Ui) {
    use egui::{FontFamily, FontId, TextStyle};
    let styles = &mut ui.style_mut().text_styles;
    styles.insert(
        TextStyle::Small,
        FontId::new(BODY_FONT, FontFamily::Proportional),
    );
    styles.insert(
        TextStyle::Body,
        FontId::new(BODY_FONT, FontFamily::Proportional),
    );
    styles.insert(
        TextStyle::Button,
        FontId::new(BODY_FONT, FontFamily::Proportional),
    );
    styles.insert(
        TextStyle::Monospace,
        FontId::new(BODY_FONT, FontFamily::Monospace),
    );
    styles.insert(
        TextStyle::Heading,
        FontId::new(HEADING_FONT, FontFamily::Proportional),
    );
    styles.insert(
        TextStyle::Name(MARKER.into()),
        FontId::new(BODY_FONT, FontFamily::Proportional),
    );
}

/// Whether `ui` is a window body (or inside one).
#[must_use]
pub(crate) fn in_window(ui: &egui::Ui) -> bool {
    ui.style()
        .text_styles
        .contains_key(&egui::TextStyle::Name(MARKER.into()))
}

/// The size a shared helper draws its text at: [`BODY_FONT`] inside a window,
/// `elsewhere` — the size it has always had — anywhere else (the lock screen).
#[must_use]
pub(crate) fn font(ui: &egui::Ui, elsewhere: f32) -> f32 {
    if in_window(ui) {
        BODY_FONT
    } else {
        elsewhere
    }
}

/// The title bar's `✕`: a square hit area in the top-right corner, a grey wash
/// under the pointer, and two strokes — and, while [`close_hint`] is set, the
/// wash and a gold ring (I1). Returns `true` when clicked.
///
/// Painted rather than borrowed from `egui::Window`, which is what lets it have
/// a hover state without rewriting shapes after the fact
/// (`crate::ui::close_button_hover` does that for the windows still drawn by
/// egui). The wash is painted first and the two strokes after it, as adjacent
/// shapes — the signature the tests find a `✕` by.
fn close_button(ui: &mut egui::Ui, title: Rect) -> bool {
    let rect = close_rect(title);
    let resp = ui.interact(rect, ui.id().with("window_close"), Sense::click());
    let hovered = resp.hovered();
    let hinted = close_hint(ui.ctx());
    if hovered || hinted {
        ui.painter().rect_filled(rect, 2.0, theme::NOTE_HOVER_BG);
    }

    let glyph = rect.shrink(CLOSE_INSET);
    let stroke = egui::Stroke::new(
        1.0,
        if hovered {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_DIM
        },
    );
    ui.painter()
        .line_segment([glyph.left_top(), glyph.right_bottom()], stroke);
    ui.painter()
        .line_segment([glyph.right_top(), glyph.left_bottom()], stroke);
    if hinted {
        // I1: the `[Edit]` hint's own mark — the wash above and a gold ring on
        // the control's own edges — so it moves and resizes nothing.
        ui.painter().rect_stroke(
            rect,
            2.0,
            egui::Stroke::new(crate::ui::note_list::HINT_STROKE, theme::GOLD),
            egui::StrokeKind::Middle,
        );
    }
    resp.clicked()
}

/// The `✕`'s hit area in the title bar `title`.
fn close_rect(title: Rect) -> Rect {
    Rect::from_center_size(
        egui::pos2(title.right() - CLOSE_SIDE / 2.0, title.center().y),
        Vec2::splat(CLOSE_SIDE),
    )
}

fn close_hint_id() -> egui::Id {
    egui::Id::new("agamemlock_window_close_hint")
}

/// Says whether this pass draws the open window's `✕` lit (I1). Set once a
/// pass, before anything is drawn, from `App::close_hint_active`.
pub(crate) fn set_close_hint(ctx: &egui::Context, lit: bool) {
    ctx.data_mut(|d| d.insert_temp(close_hint_id(), lit));
}

/// Whether the open window's `✕` is lit this pass.
fn close_hint(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(close_hint_id()).unwrap_or(false))
}

/// `← Back`, at the left of the navigation row. Returns `true` when clicked.
fn back_button(ui: &mut egui::Ui) -> bool {
    nav_link(ui, crate::i18n::t().back_label)
}

/// A frameless, dim button in the navigation row: `← Back`, and the row's own
/// button at its right ([`Spec::nav_action`]). One look for both at rest.
fn nav_link(ui: &mut egui::Ui, label: &str) -> bool {
    nav_link_response(ui, label).clicked()
}

/// The frameless, dim button [`nav_link`] draws, as a response.
fn nav_link_response(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(BODY_FONT).color(theme::TEXT_DIM)).frame(false),
    )
}

/// The navigation row's own button ([`Spec::nav_action`], About's
/// **Licences**): [`nav_link`]'s look, underlined while the pointer is over it
/// (owner's decision, 2026-12-19), so text that reads as a label is seen to be
/// clickable. The underline is a filled one-pixel row at the bottom of the
/// text, on the pixel grid like every other rule
/// (`tests::every_thin_rule_lights_one_pixel_row`); it takes no room, so the
/// row's layout is the same hovered or not. Nothing else changes: no cursor,
/// no colour, no frame.
fn nav_action_link(ui: &mut egui::Ui, label: &str) -> bool {
    let response = nav_link_response(ui, label);
    if response.hovered() && ui.is_enabled() {
        let rect = response.rect;
        let bottom = rect.bottom().round();
        ui.painter().rect_filled(
            Rect::from_min_max(
                egui::pos2(rect.left().round(), bottom - 1.0),
                egui::pos2(rect.right().round(), bottom),
            ),
            0.0,
            theme::TEXT_DIM,
        );
    }
    response.clicked()
}

/// Width of the page control: two arrows and "XX/XX" between them.
const PAGER_W: f32 = 96.0;
/// Width of one page arrow.
const PAGER_ARROW_W: f32 = 24.0;

/// The page label's room between the two arrows: [`PAGER_W`]'s, or wider when
/// the label needs it.
///
/// "XX/XX" fits [`PAGER_W`], which is every list and the wiki; the licence
/// pages run to three digits ("313/313"), which does not, and a label wider
/// than its room is painted over the arrows. So the room grows to the label,
/// whole pixels, and every control that already fitted is the size it was.
fn pager_label_width(ui: &egui::Ui, pages: Pages) -> f32 {
    let base = PAGER_W - 2.0 * PAGER_ARROW_W - 2.0 * ui.spacing().item_spacing.x;
    let text = ui
        .fonts_mut(|f| {
            f.layout_no_wrap(
                pages.label(),
                egui::FontId::proportional(BODY_FONT),
                Color32::PLACEHOLDER,
            )
        })
        .size()
        .x
        .ceil();
    base.max(text)
}

/// The width of the whole page control for `pages`.
fn pager_width(ui: &egui::Ui, pages: Pages) -> f32 {
    pager_label_width(ui, pages) + 2.0 * PAGER_ARROW_W + 2.0 * ui.spacing().item_spacing.x
}

/// "‹ X/N ›". An arrow is disabled at its end. Returns the page to move to.
fn pager_control(ui: &mut egui::Ui, pages: Pages) -> Option<usize> {
    let mut to = None;
    let prev = ui.add_enabled(
        pages.index > 0,
        egui::Button::new(RichText::new("\u{2039}").size(BODY_FONT))
            .min_size(Vec2::new(PAGER_ARROW_W, BUTTON_H - 4.0)),
    );
    if prev.clicked() {
        to = Some(pages.index - 1);
    }
    let label_w = pager_label_width(ui, pages);
    ui.allocate_ui_with_layout(
        Vec2::new(label_w, BUTTON_H),
        Layout::centered_and_justified(egui::Direction::LeftToRight),
        |ui| {
            ui.label(
                RichText::new(pages.label())
                    .size(BODY_FONT)
                    .color(theme::TEXT_DIM),
            );
        },
    );
    let next = ui.add_enabled(
        pages.index + 1 < pages.count,
        egui::Button::new(RichText::new("\u{203A}").size(BODY_FONT))
            .min_size(Vec2::new(PAGER_ARROW_W, BUTTON_H - 4.0)),
    );
    if next.clicked() {
        to = Some(pages.index + 1);
    }
    to
}

/// A footer button: the dialog's main action (filled) or a plain one.
///
/// One size for every footer button in every window.
pub(crate) fn action_button(label: &str, primary: Option<Color32>) -> ActionButton {
    ActionButton {
        label: label.to_owned(),
        primary,
        min: Vec2::new(ACTION_MIN_W, BUTTON_H),
    }
}

/// A footer button, as [`action_button`] builds it: an `egui::Button` whose
/// width is a **whole number of pixels**.
///
/// An `egui::Button` is as wide as its text plus its padding, and text is
/// almost never a whole number of pixels wide. In a right-to-left footer that
/// put the left edge of every button wider than [`ACTION_MIN_W`] — and of the
/// Copy path and Vault folder buttons — on a fraction of a pixel, smearing its
/// 1 px border across two (Part 1.3, deviation table). The width is the text's
/// plus the padding, rounded up, and never less than the minimum.
pub(crate) struct ActionButton {
    label: String,
    primary: Option<Color32>,
    min: Vec2,
}

impl ActionButton {
    /// The smallest size the button is drawn at — as `egui::Button::min_size`.
    pub(crate) fn min_size(mut self, min: Vec2) -> Self {
        self.min = min;
        self
    }
}

impl egui::Widget for ActionButton {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let text_w = ui
            .fonts_mut(|f| {
                f.layout_no_wrap(
                    self.label.clone(),
                    egui::FontId::proportional(BODY_FONT),
                    Color32::PLACEHOLDER,
                )
            })
            .size()
            .x;
        let w = (text_w + 2.0 * ui.spacing().button_padding.x)
            .ceil()
            .max(self.min.x);
        let text = RichText::new(self.label).size(BODY_FONT);
        let button = match self.primary {
            Some(fill) => egui::Button::new(text.color(theme::TEXT_ON_DARK)).fill(fill),
            None => egui::Button::new(text.color(theme::TEXT_PRIMARY)),
        };
        ui.add(button.min_size(Vec2::new(w, self.min.y)))
    }
}

/// `ui.small_button` at [`BODY_FONT`], a whole number of pixels wide — see
/// [`ActionButton`] for why the width is rounded up (Part 1.3, deviation
/// table: the contact list's Verify and delete buttons).
pub(crate) fn small_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let text_w = ui
        .fonts_mut(|f| {
            f.layout_no_wrap(
                label.to_owned(),
                egui::FontId::proportional(BODY_FONT),
                Color32::PLACEHOLDER,
            )
        })
        .size()
        .x;
    let w = (text_w + 2.0 * ui.spacing().button_padding.x).ceil();
    ui.add(
        egui::Button::new(RichText::new(label).size(BODY_FONT))
            .small()
            .min_size(Vec2::new(w, 0.0)),
    )
}

/// Narrowest a footer button is drawn.
const ACTION_MIN_W: f32 = 84.0;

/// Whether Enter was pressed this frame — the key that presses a dialog's
/// forward button, or on the last step its main action, when it is enabled.
#[must_use]
pub(crate) fn enter_pressed(ui: &egui::Ui) -> bool {
    ui.input(|i| i.key_pressed(egui::Key::Enter))
}

// ── Busy refusals ────────────────────────────────────────────────────────────

fn refusal_id() -> egui::Id {
    egui::Id::new("agamemlock_window_refusal")
}

/// The job a window refused to close for this frame, if any — taken, so it is
/// reported once.
pub(crate) fn take_refusal(ctx: &egui::Context) -> Option<crate::jobs::Kind> {
    ctx.data_mut(|d| {
        let kind = d.get_temp::<crate::jobs::Kind>(refusal_id());
        d.remove::<crate::jobs::Kind>(refusal_id());
        kind
    })
}

fn held_refusal_id() -> egui::Id {
    egui::Id::new("agamemlock_window_held_refusal")
}

/// Whether a held window ([`Spec::held`](field@Spec::held)) refused its `✕`,
/// `← Back` or Escape this frame — taken, so it is reported once.
pub(crate) fn take_held_refusal(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| {
        let refused = d.get_temp::<bool>(held_refusal_id()).unwrap_or(false);
        d.remove::<bool>(held_refusal_id());
        refused
    })
}

/// The status-bar hint for something refused while `kind` runs.
#[must_use]
pub(crate) fn wait_hint(kind: crate::jobs::Kind) -> String {
    use crate::jobs::Kind;
    // One whole sentence per operation, not "Wait until {what} finishes." with
    // the operation's name put in: a phrase like "the unlock" does not slot
    // into every language's sentence the way it does into English.
    let c = crate::i18n::t();
    match kind {
        Kind::Unlock => c.wait_until_unlock,
        Kind::CreateVault => c.wait_until_create,
        Kind::OpenBackup => c.wait_until_open_backup,
        Kind::RestoreVault => c.wait_until_restore,
        Kind::Backup => c.wait_until_backup,
        Kind::ChangePassword => c.wait_until_change_password,
        Kind::EnableTpm => c.wait_until_enable_tpm,
        Kind::DisableTpm => c.wait_until_disable_tpm,
        Kind::EnableCapture => c.wait_until_enable_capture,
        Kind::DisableCapture => c.wait_until_disable_capture,
    }
    .to_owned()
}

// ── Focus ─────────────────────────────────────────────────────────────────────

/// Focuses `resp` on the frame step `step` of dialog `dialog_id` first appears.
///
/// The marker stores the step that last took focus, so moving to another step
/// — forward or Back — focuses that step's first field, while staying on a step
/// leaves the caret where the user put it.
pub(crate) fn focus_first(ui: &egui::Ui, resp: &egui::Response, dialog_id: &str, step: usize) {
    let marker = egui::Id::new(("agamemlock_window_focus", dialog_id));
    if ui.memory(|m| m.data.get_temp::<usize>(marker)) != Some(step) {
        resp.request_focus();
        ui.memory_mut(|m| m.data.insert_temp(marker, step));
        // The field was drawn unfocused a moment ago in this pass; the pass is
        // re-run so the frame shows it focused, caret and all, rather than the
        // frame after it (`ui::frame`).
        ui.ctx().request_discard("a step's first field took focus");
    }
}

/// Forgets [`focus_first`]'s marker, so the next opening focuses again.
pub(crate) fn release_focus(ctx: &egui::Context, dialog_id: &str) {
    let marker = egui::Id::new(("agamemlock_window_focus", dialog_id));
    ctx.memory_mut(|m| m.data.remove::<usize>(marker));
}

// ── Fit ───────────────────────────────────────────────────────────────────────

/// How a body's content measured against the room it was given.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fit {
    /// The body's rectangle.
    pub body: Rect,
    /// The rectangle the content actually took.
    pub content: Rect,
}

#[cfg(test)]
impl Fit {
    /// Whether the content stayed inside the body (half a pixel of rounding).
    #[must_use]
    pub(crate) fn fits(&self) -> bool {
        self.content.bottom() <= self.body.bottom() + 0.5
            && self.content.right() <= self.body.right() + 0.5
    }
}

#[cfg_attr(not(test), allow(unused_variables))]
fn record_fit(ctx: &egui::Context, title: &str, body: Rect, content: Rect) {
    #[cfg(test)]
    ctx.data_mut(|d| {
        d.insert_temp(
            egui::Id::new(("agamemlock_window_fit", title)),
            Fit { body, content },
        );
    });
}

/// The last fit recorded for the window titled `title`.
#[cfg(test)]
#[must_use]
pub(crate) fn fit_of(ctx: &egui::Context, title: &str) -> Option<Fit> {
    ctx.data(|d| d.get_temp::<Fit>(egui::Id::new(("agamemlock_window_fit", title))))
}

// ── Footers and slots ─────────────────────────────────────────────────────────

/// What a dialog's footer reported this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Press {
    /// Nothing was pressed.
    Nothing,
    /// The forward button of a step that is not the last.
    Forward,
    /// The dialog's own action, on its last (or only) step.
    Action,
}

/// The footer of a dialog with steps — or of a single-step one, which is a
/// dialog whose only step is its last.
///
/// Every step but the last carries a forward button (`t().next_label` unless
/// `forward_label` says otherwise — a countdown, while the attempt delay runs),
/// enabled only when `forward_ok`; the last carries the dialog's own action,
/// enabled only when `action_ok`. Enter presses whichever of the two is on
/// screen, when it is enabled (decision 11).
#[allow(clippy::too_many_arguments)] // one footer, described in full by its caller
pub(crate) fn step_footer(
    footer: &mut egui::Ui,
    step: Step,
    forward_label: &str,
    forward_ok: bool,
    action_label: &str,
    action_ok: bool,
    action_fill: Color32,
    enter: bool,
) -> Press {
    if step.is_last() {
        let button = footer.add_enabled(action_ok, action_button(action_label, Some(action_fill)));
        if action_ok && (button.clicked() || enter) {
            return Press::Action;
        }
    } else {
        let button = footer.add_enabled(
            forward_ok,
            action_button(forward_label, Some(theme::TOPBAR_BG)),
        );
        if forward_ok && (button.clicked() || enter) {
            return Press::Forward;
        }
    }
    Press::Nothing
}

/// A slot `rows` lines of [`BODY_FONT`] tall, reserved whether or not anything
/// is drawn in it — an error line, a lockout warning — so a step is one height
/// in every state (decision 20). See [`crate::ui::reserved`].
///
/// The rows inside it are packed with no gap between them, so `rows` lines of
/// text — an error and the lockout warning under it — take exactly `rows`
/// rows. With the body's 3 px row gap between the two, a two-row error pushed
/// the warning 3 px past the slot, which clipped it (Part 1.3, deviation
/// table).
pub(crate) fn slot<R>(ui: &mut egui::Ui, rows: usize, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let h = crate::ui::reserved_rows(ui, BODY_FONT, rows);
    crate::ui::reserved(
        ui,
        Vec2::new(ui.available_width(), h),
        Layout::top_down(Align::Min),
        |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            add(ui)
        },
    )
}

/// The error that ends a body: a [`slot`] of `rows` rows, and of as many more
/// as the body has left (`BUG-37`).
///
/// Nothing is drawn under it, so the room is there for the asking: a failed TPM
/// change is a failure in Windows' words *and* a sentence saying how the vault
/// stands now, and two rows cut that sentence off with two thirds of the window
/// empty below it. A message longer than all of it is ended with `…`
/// ([`crate::ui::message`]).
pub(crate) fn error_slot(ui: &mut egui::Ui, rows: usize, error: &str) {
    error_slot_over(ui, rows, error, 0, |_| {});
}

/// [`error_slot`] with `under` drawn right under the error, in the last
/// `under_rows` rows of the same slot — the lockout warning.
pub(crate) fn error_slot_over(
    ui: &mut egui::Ui,
    rows: usize,
    error: &str,
    under_rows: usize,
    under: impl FnOnce(&mut egui::Ui),
) {
    let row = crate::ui::reserved_rows(ui, BODY_FONT, 1);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    // a body is a few dozen rows tall, and a negative height saturates to zero
    let left = (ui.available_height() / row).floor() as usize;
    slot(ui, rows.max(left), |ui| {
        if !error.is_empty() {
            let keep = crate::ui::row_budget(row, under_rows);
            crate::ui::message(ui, error, BODY_FONT, theme::DANGER, keep);
        }
        under(ui);
    });
}

/// A line of body text in `color`, wrapped to the body's width.
pub(crate) fn text(ui: &mut egui::Ui, line: impl Into<String>, color: Color32) {
    ui.add(egui::Label::new(RichText::new(line.into()).size(BODY_FONT).color(color)).wrap());
}

/// A section heading inside a body, at [`HEADING_FONT`].
pub(crate) fn heading(ui: &mut egui::Ui, title: &str) {
    ui.label(
        RichText::new(title)
            .size(HEADING_FONT)
            .color(theme::TEXT_PRIMARY)
            .family(egui::FontFamily::Name(theme::FONT_MEDIUM.into())),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ActiveDialog, App, AppScreen, HelpPage, IdentityTab};

    const WIN: Vec2 = Vec2::new(599.0, 414.0);

    /// An unlocked application on the main screen with a note of several lines
    /// selected, so the rows above a window and the counter below it are drawn.
    fn app(ctx: &egui::Context) -> App {
        let mut app = App::with_context(ctx, None);
        ctx.all_styles_mut(|st| st.visuals.window_shadow = egui::epaint::Shadow::NONE);
        let mut vault = crate::notes::model::VaultPayload::new(1_700_000_000);
        vault
            .add_note(
                [1u8; 16],
                "Note",
                "line one\nline two\nline three\nline four\nline five",
                1_700_000_000,
            )
            .unwrap();
        for i in 0..20_u8 {
            let kp = crate::notes::model::IdentityKeypair::generate();
            vault.contacts.push(crate::notes::model::Contact {
                id: [i; 16],
                name: format!("Contact{i:02}"),
                ed25519_public: kp.ed25519_public,
                x25519_public: kp.x25519_public,
                fingerprint_verified: i % 2 == 0,
                added_at: 0,
            });
        }
        vault.identity = Some(crate::notes::model::IdentityKeypair::generate());
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.vault_folder = Some(
            r"C:\Users\somebody\AppData\Local\Packages\AgamemLock_8wekyb3d8bbwe\LocalState\"
                .to_owned(),
        );
        app.screen = AppScreen::Main;
        app
    }

    /// One frame of whichever screen `app` is on.
    fn frame(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            events,
            ..Default::default()
        };
        crate::app::settled(ctx.run_ui(input, |ui| match app.screen {
            AppScreen::Main => crate::ui::main_window::show(ui, app),
            _ => crate::ui::lock_screen::show(ui, app),
        }))
    }

    /// Three frames: the first sizes the area, the next two are the steady state.
    fn settle(ctx: &egui::Context, app: &mut App) -> egui::FullOutput {
        let _ = frame(ctx, app, Vec::new());
        let _ = frame(ctx, app, Vec::new());
        frame(ctx, app, Vec::new())
    }

    /// One state of one in-scope window: a label, its title, and the setup that
    /// opens it there.
    struct State {
        label: String,
        title: &'static str,
        setup: Box<dyn Fn(&mut App)>,
    }

    fn state(
        label: impl Into<String>,
        title: &'static str,
        setup: impl Fn(&mut App) + 'static,
    ) -> State {
        State {
            label: label.into(),
            title,
            setup: Box::new(setup),
        }
    }

    /// Every in-scope window, on every step, tab and page it has, in its tallest
    /// state: the longest errors, the lockout warning, a password on the meter.
    #[allow(clippy::too_many_lines)] // one table
    fn every_window_state() -> Vec<State> {
        use crate::ui::dialogs as d;
        let pw = "Correct-Horse-9";
        let mut all = vec![
            // The tallest state (D3): TPM enabled — its row then names the
            // way back, in the danger colour — and the vault folder resolved.
            // Every Settings row is one fixed height, so no other state is
            // taller.
            state("Settings", crate::i18n::t().settings_title, |a| {
                a.tpm_enabled = true;
                a.active_dialog = ActiveDialog::Settings;
            }),
            state(
                "Delete leftover files",
                crate::i18n::t().delete_leftovers_label,
                |a| {
                    a.leftover_files = Some(
                        (0..9)
                            .map(|i| format!("vault-safety-2026010{i}-000000.agamemlock").into())
                            .collect(),
                    );
                    a.opened_from_settings = true;
                    a.active_dialog = ActiveDialog::DeleteLeftovers;
                },
            ),
            state("Tag Names", crate::i18n::t().tag_names_title, |a| {
                a.dialog_error = "Two tags cannot have the same name.".into();
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::SectionNames;
            }),
            state("Panic Wipe", crate::i18n::t().wipe_title, |a| {
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::WipeConfirm;
            }),
            state(
                "Final Confirmation",
                crate::i18n::t().wipe_final_title,
                |a| {
                    a.opened_from_settings = true;
                    a.active_dialog = ActiveDialog::WipeFinalConfirm;
                    // Drawn armed, as it was recorded: the first second's
                    // disabled button (`BUG-10`) has its own test.
                    a.wipe_final_shown_at = std::time::Instant::now()
                        .checked_sub(crate::ui::dialogs::WIPE_FINAL_ARM_DELAY * 2);
                },
            ),
            state("Safety copy", crate::i18n::t().safety_copy_title, |a| {
                a.restore_safety_path = Some(
                    r"C:\Users\somebody\AppData\Local\Packages\AgamemLock_8wekyb3d8bbwe\LocalState\vault-safety-20261202-101010.agamemlock"
                        .into(),
                );
                a.active_dialog = ActiveDialog::RestoreSafetyCopy;
            }),
        ];
        for page in HelpPage::ALL {
            for index in 0..crate::ui::info_screen::page_count(page) {
                all.push(state(
                    format!("Help {page:?} {index}"),
                    page.label(),
                    move |a| {
                        a.help_page = page;
                        a.dialog_page = index;
                        a.active_dialog = ActiveDialog::Help;
                    },
                ));
            }
        }
        for tab in [
            IdentityTab::MyIdentity,
            IdentityTab::Contacts,
            IdentityTab::AddContact,
        ] {
            all.push(state(
                format!("Identity {tab:?}"),
                crate::i18n::t().identity_title,
                move |a| {
                    a.identity_dialog_tab = tab.index();
                    a.add_contact_key_error = "Invalid key: the checksum does not match.".into();
                    a.active_dialog = ActiveDialog::IdentityDialog;
                },
            ));
        }
        all.push(state(
            "Change pw",
            crate::i18n::t().change_password_title,
            move |a| {
                a.change_pwd_current = pw.into();
                a.change_pwd_new = pw.into();
                a.change_pwd_confirm = pw.into();
                a.change_pwd_error = Some(crate::i18n::fill(
                    crate::i18n::t().two_sentences,
                    &[
                        (
                            "first",
                            &crate::i18n::core_message(crate::vault::error::ERR_MALFORMED),
                        ),
                        ("second", &crate::i18n::t().cleared_on_failure),
                    ],
                ));
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::ChangePassword;
            },
        ));
        for step in 0..d::ENABLE_TPM_STEPS {
            all.push(state(
                format!("Enable TPM {step}"),
                crate::i18n::t().enable_tpm_title,
                move |a| {
                    a.tpm_dialog_error =
                        "Wrong password. Long enough to wrap onto a second row of it.".into();
                    a.opened_from_settings = true;
                    a.active_dialog = ActiveDialog::EnableTpm;
                    a.dialog_step = step;
                },
            ));
        }
        for step in 0..d::DISABLE_TPM_STEPS {
            all.push(state(
                format!("Disable TPM {step}"),
                crate::i18n::t().disable_tpm_title,
                move |a| {
                    a.tpm_dialog_error =
                        "Wrong password. Long enough to wrap onto a second row of it.".into();
                    a.opened_from_settings = true;
                    a.active_dialog = ActiveDialog::DisableTpm;
                    a.dialog_step = step;
                },
            ));
        }
        // REL-04: both capture dialogs, with an error long enough to wrap.
        for (enable, title, dialog) in [
            (
                true,
                crate::i18n::t().enable_capture_title,
                ActiveDialog::EnableCapture,
            ),
            (
                false,
                crate::i18n::t().disable_capture_title,
                ActiveDialog::DisableCapture,
            ),
        ] {
            for step in 0..d::CAPTURE_STEPS {
                let dialog = dialog.clone();
                all.push(state(
                    format!("{} capture {step}", if enable { "Block" } else { "Allow" }),
                    title,
                    move |a| {
                        a.capture_dialog_error =
                            "Wrong password. Long enough to wrap onto a second row of it.".into();
                        a.opened_from_settings = true;
                        a.active_dialog = dialog.clone();
                        a.dialog_step = step;
                    },
                ));
            }
        }
        all.push(state(
            "Backup",
            crate::i18n::t().backup_password_title,
            move |a| {
                a.backup_pw_buf = pw.into();
                a.backup_pw_confirm = pw.into();
                a.backup_pw_error =
                    "Backup error: The system cannot find the path specified. (os error 3)".into();
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::BackupPassword;
            },
        ));
        all.push(state(
            "Recovery code",
            crate::i18n::t().recovery_code_title,
            move |a| {
                a.backup_recovery_code =
                    Some(crate::crypto::recovery_code::RecoveryCode::generate().unwrap());
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::BackupRecoveryCode;
            },
        ));
        all.push(state(
            "Restore pw",
            crate::i18n::t().restore_password_title,
            move |a| {
                a.restore_vault_name = "my-vault".into();
                a.restore_file_date = "2025-06-30 23:59".into();
                a.restore_needs_recovery_code = true;
                a.restore_password_error = crate::vault::error::ERR_MALFORMED.into();
                // The first count the lockout warning shows at ("2 attempts
                // remaining …"): the loudest this step gets.
                a.restore_failed_attempts = crate::security::attempts::MAX_DELAY_TIER - 2;
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::RestorePassword;
            },
        ));
        all.push(state("Restore new", crate::i18n::t().restore_new_password_title, move |a| {
            a.restore_new_pw_buf = pw.into();
            a.restore_new_pw_confirm = pw.into();
            a.restore_new_pw_error = "Restore error: The process cannot access the file because it is being used by another process.".into();
            a.opened_from_settings = true;
            a.active_dialog = ActiveDialog::RestoreNewPassword;
        }));
        all
    }

    /// The shapes the window itself painted: everything from the rectangle that
    /// fills it onward. A frame's shapes come layer by layer, and the window's
    /// layer is above the panels, so what is under the window — the editor and
    /// its counter, which it now covers — comes before it.
    fn window_shapes(out: &egui::FullOutput, rect: Rect) -> &[egui::epaint::ClippedShape] {
        let start = out
            .shapes
            .iter()
            .position(|c| {
                matches!(&c.shape, egui::epaint::Shape::Rect(r)
                    if r.rect == rect && r.fill == theme::WINDOW_BODY_BG)
            })
            .expect("the window's fill was not painted");
        &out.shapes[start..]
    }

    /// Lays `s` out on the main screen and returns the frame and its window.
    fn lay_out(s: &State) -> (egui::Context, App, egui::FullOutput, Rect) {
        let ctx = crate::app::test_context();
        let mut app = app(&ctx);
        (s.setup)(&mut app);
        let out = settle(&ctx, &mut app);
        let rect = crate::app::window_rect(&ctx, s.title)
            .unwrap_or_else(|| panic!("{}: the window was never laid out", s.label));
        (ctx, app, out, rect)
    }

    /// Every in-scope window, on every step, tab and page, fits at every
    /// fractional display scale Windows offers, in every language (2026-12-19).
    ///
    /// The fit above is measured at 100 %, where epaint's rounding of each row
    /// of text to a whole device pixel does nothing. At 150 % it makes a 13 pt
    /// row 20 px rather than 19.5, and the wiki's first page came out six
    /// points taller than its window — its last line cut off on the owner's
    /// laptop. A whole-number scale lays out exactly as 100 % does, so the
    /// fractional ones are the ones worth the time.
    #[test]
    fn every_window_fits_at_every_fractional_display_scale() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            for ppp in [1.25_f32, 1.5, 1.75, 2.25, 2.5, 2.75] {
                for s in every_window_state() {
                    let ctx = crate::app::test_context();
                    ctx.set_pixels_per_point(ppp);
                    let mut app = app(&ctx);
                    (s.setup)(&mut app);
                    let _ = settle(&ctx, &mut app);
                    let fit = fit_of(&ctx, s.title).expect("no fit recorded");
                    assert!(
                        fit.fits(),
                        "{lang:?} at {}%: {}: the content does not fit: {fit:?}",
                        ppp * 100.0,
                        s.label
                    );
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// The measured content height of every in-scope window, step, tab and page
    /// against the height its body offers — the table the change notes report.
    /// `cargo test --frozen --bin agamemlock window_measurements -- --ignored --nocapture`
    #[test]
    #[ignore = "a report, not a check: prints the measurements"]
    fn window_measurements() {
        for s in every_window_state() {
            let (ctx, _, _, _) = lay_out(&s);
            let fit = fit_of(&ctx, s.title).expect("no fit recorded");
            println!(
                "MEASURE | {:<24} | content {:>6.1} | available {:>6.1} | spare {:>6.1}",
                s.label,
                fit.content.height(),
                fit.body.height(),
                fit.body.height() - fit.content.height()
            );
        }
    }

    /// Decision 1: every in-scope window, tab, page and step is one outer
    /// rectangle — and its content fits it, without scrolling.
    #[test]
    fn every_window_step_and_page_is_one_rectangle_and_fits() {
        let mut shared: Option<Rect> = None;
        for s in every_window_state() {
            let (ctx, _, out, rect) = lay_out(&s);
            assert_eq!(
                rect,
                full_area_rect(&ctx),
                "{}: not the note-area rectangle",
                s.label
            );
            if let Some(first) = shared {
                assert_eq!(rect, first, "{}: a different rectangle", s.label);
            }
            shared = Some(rect);
            let fit = fit_of(&ctx, s.title).expect("no fit recorded");
            assert!(fit.fits(), "{}: the content does not fit: {fit:?}", s.label);
            let scrolled = out.shapes.iter().any(|c| match &c.shape {
                egui::epaint::Shape::Rect(r) => {
                    rect.contains_rect(r.rect)
                        && r.rect.width() > 0.0
                        && r.rect.width() <= 12.0
                        && r.rect.height() > 60.0
                }
                _ => false,
            });
            assert!(!scrolled, "{}: a scrollbar was painted", s.label);
        }
    }

    /// D1: the rectangle is the **whole area right of the note list**, flush
    /// on all four sides — on the note list's divider, under the top bar, at
    /// the window's right edge and on the status bar's rule — and the same with
    /// no note selected and in edit mode.
    #[test]
    fn the_rect_is_flush_on_all_four_sides() {
        use crate::ui::main_window as mw;
        let ctx = crate::app::test_context();
        let mut app = app(&ctx);
        app.active_dialog = ActiveDialog::Settings;
        let _ = settle(&ctx, &mut app);
        let rect = full_area_rect(&ctx);
        assert!((rect.left() - (mw::LEFT_PANEL_OUTER_W - mw::LEFT_PANEL_DIVIDER_W)).abs() < 0.01);
        assert!((rect.top() - mw::TOPBAR_OUTER_H).abs() < 0.01);
        assert!((rect.right() - WIN.x).abs() < 0.01);
        assert!(
            (rect.bottom() - (WIN.y - mw::STATUS_BAR_OUTER_H + mw::STATUS_RULE_H)).abs() < 0.01
        );
        assert_eq!(
            rect,
            Rect::from_min_size(egui::pos2(151.0, 27.0), Vec2::new(448.0, 361.0))
        );
        assert_eq!(crate::app::window_rect(&ctx, "Settings").unwrap(), rect);

        app.selected_note_id = None;
        let _ = settle(&ctx, &mut app);
        assert_eq!(crate::app::window_rect(&ctx, "Settings").unwrap(), rect);
    }

    /// D1: no seam is doubled. The window's 1 px border is painted **on** the
    /// note list's divider and **on** the status bar's rule — the same pixel
    /// column and row — so each edge is one line, not two side by side.
    #[test]
    fn the_border_is_painted_on_the_divider_and_the_status_rule() {
        let ctx = crate::app::test_context();
        let mut app = app(&ctx);
        app.active_dialog = ActiveDialog::Settings;
        let out = settle(&ctx, &mut app);
        let rect = full_area_rect(&ctx);
        // The divider: a 1 px vertical line segment down the note list's edge.
        let divider = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::LineSegment { points, stroke }
                    if (points[0].x - points[1].x).abs() < 0.01
                        && (points[1].y - points[0].y).abs() > 300.0
                        && points[0].x < 160.0 =>
                {
                    Some((points[0].x, stroke.width))
                }
                _ => None,
            })
            .expect("the divider was painted");
        // Its pixel column is [x - w/2, x + w/2]: the window's left column.
        assert!(
            (divider.0 - divider.1 / 2.0 - rect.left()).abs() < 0.01,
            "{divider:?}"
        );
        // The status bar's rule: a 1 px rectangle across the window.
        let rule = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Rect(r)
                    if (r.rect.height() - 1.0).abs() < 0.01
                        && r.rect.width() > 590.0
                        && r.rect.top() > 380.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("the status rule was painted");
        assert!(
            (rule.top() - (rect.bottom() - BORDER_W)).abs() < 0.01,
            "{rule:?}"
        );
        // …and the window's border is one 1 px stroke round `rect`.
        assert!(window_shapes(&out, rect).iter().any(|c| matches!(
            &c.shape,
            egui::epaint::Shape::Rect(r)
                if r.rect == rect && (r.stroke.width - BORDER_W).abs() < 0.01
        )));
    }

    /// D1: behind a window the note titlebar and the editor are **not drawn**
    /// — not drawn inert and covered — in read and in edit mode: no title, no
    /// rule, no text, no counter.
    #[test]
    fn the_titlebar_and_editor_are_not_drawn_behind_a_window() {
        for edit in [false, true] {
            let ctx = crate::app::test_context();
            let mut app = app(&ctx);
            let before = settle(&ctx, &mut app);
            let has = |out: &egui::FullOutput, needle: &str| {
                out.shapes.iter().any(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) => t.galley.text().contains(needle),
                    _ => false,
                })
            };
            assert!(has(&before, "line one") && has(&before, " / 9999"));
            if edit {
                crate::ui::main_window::cmd_edit(&mut app);
                assert!(app.edit_mode);
            }
            app.active_dialog = ActiveDialog::Settings;
            let out = settle(&ctx, &mut app);
            assert!(!has(&out, "line one"), "edit={edit}: the note is drawn");
            assert!(!has(&out, " / 9999"), "edit={edit}: the counter is drawn");
            // The titlebar's rule: one pixel high, across the note column,
            // found on the frame with no window and then looked for — same
            // rectangle, same clip — on the frame with one.
            let one_px_rules = |out: &egui::FullOutput| -> Vec<(Rect, Rect)> {
                out.shapes
                    .iter()
                    .filter_map(|c| match &c.shape {
                        egui::epaint::Shape::Rect(r)
                            if (r.rect.height() - 1.0).abs() < 0.01
                                && r.rect.left() >= 150.0
                                && r.rect.width() > 400.0 =>
                        {
                            Some((r.rect, c.clip_rect))
                        }
                        _ => None,
                    })
                    .collect()
            };
            let titlebar_rules = one_px_rules(&before);
            assert!(!titlebar_rules.is_empty(), "no titlebar rule to look for");
            let after = one_px_rules(&out);
            for rule in &titlebar_rules {
                assert!(
                    !after.contains(rule),
                    "edit={edit}: the titlebar's rule {rule:?} is drawn"
                );
            }
        }
    }

    /// Every text the window itself painted.
    fn window_texts(out: &egui::FullOutput, rect: Rect) -> Vec<(String, Rect)> {
        window_shapes(out, rect)
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => Some((
                    t.galley.text().to_owned(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect()
    }

    /// C6: no key combination is written anywhere in an in-scope window except
    /// the Shortcuts tab — every window, step, tab and page is read.
    #[test]
    fn no_key_combination_appears_outside_the_shortcuts_tab() {
        for s in every_window_state() {
            if s.label.starts_with("Help Shortcuts") {
                continue;
            }
            let (_, _, out, rect) = lay_out(&s);
            for (text, _) in window_texts(&out, rect) {
                for key in ["Ctrl", "Shift+", "Alt+", "Escape", "Esc ", "Win+"] {
                    assert!(
                        !text.contains(key),
                        "{}: {text:?} names a key combination",
                        s.label
                    );
                }
            }
        }
    }

    /// C3: Tag Names is one tag a row in one column — the seven `#`s one above
    /// the other — under a one-row instruction, on one screen.
    #[test]
    fn tag_names_is_one_tag_a_row_under_a_one_row_instruction() {
        let s = state("Tag Names", crate::i18n::t().tag_names_title, |a| {
            a.opened_from_settings = true;
            a.active_dialog = ActiveDialog::SectionNames;
        });
        let (ctx, _, out, rect) = lay_out(&s);
        let texts = window_texts(&out, rect);
        let hashes: Vec<Rect> = texts
            .iter()
            .filter(|(t, _)| t == "#")
            .map(|(_, r)| *r)
            .collect();
        assert_eq!(hashes.len(), 7, "{texts:?}");
        for pair in hashes.windows(2) {
            assert!(
                (pair[0].left() - pair[1].left()).abs() < 0.5,
                "not one column"
            );
            assert!(pair[1].top() > pair[0].bottom(), "not one a row");
        }
        let instruction = crate::ui::dialogs::tag_names_instruction();
        let line = texts
            .iter()
            .find(|(t, _)| *t == instruction)
            .expect("no instruction");
        assert!(
            line.1.height() < 20.0,
            "the instruction wraps: {:?}",
            line.1
        );
        assert!(
            line.1.bottom() <= hashes[0].top(),
            "the instruction is not above the rows"
        );
        assert!(fit_of(&ctx, s.title).unwrap().fits());
    }

    /// C7: every row of the Settings menu, Auto-lock included, is the same
    /// distance from the next.
    #[test]
    fn the_settings_rows_are_evenly_spaced() {
        let s = state("Settings", crate::i18n::t().settings_title, |a| {
            a.active_dialog = ActiveDialog::Settings;
        });
        let (_, _, out, rect) = lay_out(&s);
        let texts = window_texts(&out, rect);
        // The menu only: everything above the Vault Info heading. The block
        // under it has a "TPM Protection" label of its own, and the TPM row
        // reads "TPM Protection" only on a machine with no TPM — the CI
        // runners — and "Enable TPM" or "Disable TPM" on one that has a chip,
        // because the Settings window asks the real hardware. Searching the
        // whole window found the block's label as a tenth row on such a
        // machine (first seen on the owner's laptop, Intel PTT, 2026-12-17).
        let vault_info = texts
            .iter()
            .find(|(t, _)| t == crate::i18n::t().vault_info_heading)
            .map_or(f32::INFINITY, |(_, r)| r.top());
        let menu: Vec<&(String, Rect)> = texts
            .iter()
            .filter(|(_, r)| r.bottom() <= vault_info)
            .collect();
        let rows: Vec<f32> = [
            "Auto-lock timeout:",
            "Master Password",
            "TPM Protection",
            "Enable TPM",
            "Disable TPM",
            crate::i18n::t().tag_names_title,
            crate::i18n::t().settings_language,
            crate::i18n::t().settings_enable_capture,
            crate::i18n::t().settings_disable_capture,
            "Backup vault",
            "Restore vault",
            crate::i18n::t().delete_leftovers_label,
        ]
        .iter()
        .filter_map(|label| menu.iter().find(|(t, _)| t == label))
        .map(|(_, r)| r.center().y)
        .collect();
        // Seven rows since pre-release pass A (1.2): the wipe row is gone, and
        // the flame that replaced it is in the corner, not in the menu. Eight
        // since pre-release prompt 1, Part 2 — updated on purpose: the
        // Language row, under Tag Names, at the same pitch as the rest. Nine
        // since REL-04 — updated on purpose: the Screen Capture row, under
        // Language, built like the TPM row (one of its two labels shows).
        assert_eq!(rows.len(), 9, "{texts:?}");
        let pitch = rows[1] - rows[0];
        for (i, pair) in rows.windows(2).enumerate() {
            assert!(
                ((pair[1] - pair[0]) - pitch).abs() < 0.6,
                "row {} is {} from the next, row 0 is {pitch}",
                i,
                pair[1] - pair[0]
            );
        }
    }

    /// C1: one page of the leftover-files list holds as many names as fit, and
    /// one more would not.
    #[test]
    fn a_leftover_page_fits_and_one_more_file_would_not() {
        let s = state(
            "Delete leftover files",
            crate::i18n::t().delete_leftovers_label,
            |a| {
                a.leftover_files = Some(
                    (0..40)
                        .map(|i| format!("vault-safety-202601{i:02}-000000.agamemlock").into())
                        .collect(),
                );
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::DeleteLeftovers;
            },
        );
        let (ctx, _, _, _) = lay_out(&s);
        let fit = fit_of(&ctx, s.title).unwrap();
        let spare = fit.body.bottom() - fit.content.bottom();
        assert!(spare >= 0.0, "a page overflows: {fit:?}");
        let row = crate::ui::row_budget(
            ctx.fonts_mut(|f| f.row_height(&egui::FontId::proportional(BODY_FONT))),
            1,
        );
        assert!(
            spare < row,
            "another file would fit: {spare} px left over, a row is {row}"
        );
    }

    /// G4: the window is opaque — the body colour fills it, the header colour
    /// fills its header (title bar, navigation row, tab strip), the border is
    /// #CCCCCC, and a text field inside is white. Read off the painted frame for
    /// a top-level window, a tabbed one and a sub-window with a field.
    #[test]
    fn the_window_colours_are_the_palette_and_it_is_opaque() {
        assert_eq!(theme::WINDOW_HEADER_BG, Color32::from_rgb(0xE4, 0xE4, 0xE4));
        assert_eq!(theme::WINDOW_BODY_BG, Color32::from_rgb(0xF5, 0xF5, 0xF5));
        assert_eq!(theme::WINDOW_FIELD_BG, Color32::WHITE);
        assert_eq!(theme::BORDER, Color32::from_rgb(0xCC, 0xCC, 0xCC));
        for (title, dialog, tabbed, field) in [
            (
                crate::i18n::t().settings_title,
                ActiveDialog::Settings,
                false,
                false,
            ),
            (
                crate::i18n::t().identity_title,
                ActiveDialog::IdentityDialog,
                true,
                false,
            ),
            (
                crate::i18n::t().wipe_title,
                ActiveDialog::WipeConfirm,
                false,
                true,
            ),
        ] {
            let ctx = crate::app::test_context();
            let mut app = app(&ctx);
            app.opened_from_settings = true;
            app.active_dialog = dialog;
            let out = settle(&ctx, &mut app);
            let rect = crate::app::window_rect(&ctx, title).unwrap();
            let rects: Vec<&egui::epaint::RectShape> = out
                .shapes
                .iter()
                .filter_map(|c| match &c.shape {
                    egui::epaint::Shape::Rect(r) if rect.contains_rect(r.rect) => Some(r),
                    _ => None,
                })
                .collect();
            assert!(
                rects
                    .iter()
                    .any(|r| r.rect == rect && r.fill == theme::WINDOW_BODY_BG),
                "{title}: the body colour does not fill the window"
            );
            let header = rects
                .iter()
                .find(|r| r.fill == theme::WINDOW_HEADER_BG && r.rect.top() <= rect.top() + 1.0)
                .unwrap_or_else(|| panic!("{title}: no header"));
            assert!(
                (header.rect.width() - (rect.width() - 2.0)).abs() < 0.01,
                "{title}: the header does not span the window"
            );
            if tabbed {
                let tab = out
                    .shapes
                    .iter()
                    .find_map(|c| match &c.shape {
                        egui::epaint::Shape::Text(t) if t.galley.text() == "Contacts" => {
                            Some(t.galley.rect.translate(t.pos.to_vec2()))
                        }
                        _ => None,
                    })
                    .expect("no tab label");
                assert!(
                    header.rect.contains_rect(tab),
                    "{title}: the tab strip is not in the header"
                );
            }
            assert!(
                rects.iter().any(|r| r.rect == rect
                    && r.stroke.color == theme::BORDER
                    && (r.stroke.width - 1.0).abs() < 0.01),
                "{title}: no 1 px #CCCCCC border"
            );
            if field {
                assert!(
                    rects
                        .iter()
                        .any(|r| r.fill == theme::WINDOW_FIELD_BG && r.rect.height() > 12.0),
                    "{title}: the text field is not white"
                );
            }
        }
    }

    /// Decision 2: over the lock screen the restore windows are the same size,
    /// centred in the window.
    #[test]
    fn the_lock_screen_restore_windows_are_the_same_size_centred() {
        for (label, title, dialog) in [
            (
                "restore password",
                crate::i18n::t().restore_password_title,
                ActiveDialog::RestorePassword,
            ),
            (
                "new password",
                crate::i18n::t().restore_new_password_title,
                ActiveDialog::RestoreNewPassword,
            ),
            (
                "safety copy",
                crate::i18n::t().safety_copy_title,
                ActiveDialog::RestoreSafetyCopy,
            ),
        ] {
            let ctx = crate::app::test_context();
            let mut app = App::with_context(&ctx, None);
            app.screen = AppScreen::Lock;
            app.restore_vault_name = "v".into();
            app.restore_safety_path = Some("C:\\vault-safety-1.agamemlock".into());
            app.active_dialog = dialog;
            let _ = settle(&ctx, &mut app);
            let rect = crate::app::window_rect(&ctx, title).unwrap();
            assert_eq!(
                rect.size(),
                full_area_rect(&ctx).size(),
                "{label}: another size"
            );
            assert!(
                (rect.center() - Rect::from_min_size(egui::Pos2::ZERO, WIN).center()).length()
                    < 1.0,
                "{label}: not centred: {rect:?}"
            );
        }
    }

    /// Decisions 3 and 4: no window has a shadow, and dragging its title bar
    /// moves nothing.
    #[test]
    fn no_window_has_a_shadow_or_moves_when_dragged() {
        let ctx = crate::app::test_context();
        let mut app = app(&ctx);
        // Shadows on, so one would be painted if the window had one.
        ctx.all_styles_mut(|st| {
            st.visuals.window_shadow = egui::epaint::Shadow {
                offset: [4, 4],
                blur: 8,
                spread: 2,
                color: egui::Color32::BLACK,
            }
        });
        app.active_dialog = ActiveDialog::Settings;
        let out = settle(&ctx, &mut app);
        let rect = crate::app::window_rect(&ctx, "Settings").unwrap();
        assert!(
            !out.shapes
                .iter()
                .any(|c| matches!(&c.shape, egui::epaint::Shape::Rect(r) if r.blur_width > 0.0)),
            "a window painted a shadow"
        );
        let from = egui::pos2(rect.left() + 40.0, rect.top() + 10.0);
        let to = from + Vec2::new(-60.0, 80.0);
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = frame(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(from), press(from, true)],
        );
        let _ = frame(&ctx, &mut app, vec![egui::Event::PointerMoved(to)]);
        let _ = frame(&ctx, &mut app, vec![press(to, false)]);
        let _ = settle(&ctx, &mut app);
        assert_eq!(
            crate::app::window_rect(&ctx, "Settings").unwrap(),
            rect,
            "the window moved"
        );
    }

    /// Decision 7: inside every in-scope window — every step, tab and page — the
    /// only text sizes are 12 px and 13 px. Two exceptions: by D7, the backup
    /// recovery code itself, in large monospace, and nothing else at that size;
    /// by pre-release pass A (1.4), the Features Wiki's descriptions at
    /// [`crate::ui::info_screen::WIKI_TEXT_FONT`].
    #[test]
    fn only_twelve_and_thirteen_pixel_text_is_drawn_inside_a_window() {
        for s in every_window_state() {
            let (_, _, out, rect) = lay_out(&s);
            for c in window_shapes(&out, rect) {
                let egui::epaint::Shape::Text(t) = &c.shape else {
                    continue;
                };
                let at = t.galley.rect.translate(t.pos.to_vec2());
                if t.galley.is_empty() || !rect.contains_rect(at) {
                    continue;
                }
                for section in &t.galley.job.sections {
                    let size = section.format.font_id.size;
                    let the_code = s.title == crate::i18n::t().recovery_code_title
                        && (size - crate::ui::dialogs::RECOVERY_CODE_FONT).abs() < 0.01
                        && section.format.font_id.family == egui::FontFamily::Monospace
                        && t.galley.text().matches('-').count() == 5;
                    // Pre-release pass A (1.4), updated intentionally: the
                    // Features Wiki's descriptions are secondary text, which
                    // Roman allowed down to 10.5 px to fit two pages. Only
                    // there, and only at exactly that size.
                    let wiki_description = s.label.starts_with("Help Features")
                        && (size - crate::ui::info_screen::WIKI_TEXT_FONT).abs() < 0.01;
                    assert!(
                        (size - BODY_FONT).abs() < 0.01
                            || (size - HEADING_FONT).abs() < 0.01
                            || the_code
                            || wiki_description,
                        "{}: {:?} is drawn at {size} px",
                        s.label,
                        t.galley.text()
                    );
                }
            }
        }
    }

    /// The `✕` of a window: two segments, the diagonals of one square in the
    /// title bar's right-hand end.
    fn cross(out: &egui::FullOutput, rect: Rect) -> Option<Rect> {
        let segs: Vec<Rect> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::LineSegment { points, .. } => {
                    Some(Rect::from_two_pos(points[0], points[1]))
                }
                _ => None,
            })
            .filter(|r| {
                rect.contains_rect(*r)
                    && r.width() > 1.0
                    && (r.width() - r.height()).abs() < 0.5
                    && r.top() < rect.top() + 30.0
                    && r.left() > rect.center().x
            })
            .collect();
        (segs.len() == 2 && segs[0] == segs[1]).then(|| segs[0])
    }

    /// Decision 9: every in-scope window has the `✕`, in the same corner.
    /// Decision 8: `← Back`, wherever it is drawn, is in the same place.
    #[test]
    fn the_cross_and_back_are_in_one_place_in_every_window() {
        let mut cross_at: Option<Rect> = None;
        let mut back_at: Option<Rect> = None;
        for s in every_window_state() {
            let (_, _, out, rect) = lay_out(&s);
            let x = cross(&out, rect).unwrap_or_else(|| panic!("{}: no ✕", s.label));
            if let Some(first) = cross_at {
                assert_eq!(x, first, "{}: the ✕ moved", s.label);
            }
            cross_at = Some(x);
            let back = out.shapes.iter().find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == crate::i18n::t().back_label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            });
            // Decision 8: top-level windows have no Back. (A comparison and not
            // a pattern since the titles became catalogue entries.)
            let top_level = s.title == crate::i18n::t().settings_title
                || s.title == crate::i18n::t().identity_title;
            match (top_level, back) {
                (true, b) => {
                    assert!(b.is_none(), "{}: a top-level window has Back", s.label);
                }
                (false, Some(b)) => {
                    if let Some(first) = back_at {
                        assert_eq!(b, first, "{}: Back moved", s.label);
                    }
                    back_at = Some(b);
                }
                (false, None) => {}
            }
        }
        assert!(back_at.is_some(), "no window drew Back");
    }

    /// The shared window's `✕` takes a grey wash under the pointer and none
    /// without it, the wash is exactly the area it answers clicks in, and the
    /// glyph does not move when the pointer arrives.
    #[test]
    fn the_window_cross_lights_up_under_the_pointer() {
        let paint = |at: Option<egui::Pos2>| {
            let ctx = crate::app::test_context();
            let mut app = app(&ctx);
            app.active_dialog = ActiveDialog::Settings;
            let _ = settle(&ctx, &mut app);
            let out = frame(
                &ctx,
                &mut app,
                at.map(egui::Event::PointerMoved).into_iter().collect(),
            );
            let out2 = frame(
                &ctx,
                &mut app,
                at.map(egui::Event::PointerMoved).into_iter().collect(),
            );
            let _ = out;
            let rect = crate::app::window_rect(&ctx, "Settings").unwrap();
            let glyph = cross(&out2, rect).expect("no ✕");
            let wash = out2.shapes.iter().find_map(|c| match &c.shape {
                egui::epaint::Shape::Rect(r)
                    if r.fill == theme::NOTE_HOVER_BG
                        && r.rect.width() < 32.0
                        && r.rect.top() < rect.top() + 30.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            });
            (glyph, wash)
        };
        let (resting, none) = paint(None);
        assert!(
            none.is_none(),
            "the ✕ is washed with the pointer away: {none:?}"
        );
        let (hovered, wash) = paint(Some(resting.center()));
        assert_eq!(resting, hovered, "the ✕ moved under the pointer");
        let wash = wash.expect("no wash under the pointer");
        let want = hovered.expand(CLOSE_INSET);
        assert!(
            (wash.min - want.min).length() < 0.01 && (wash.max - want.max).length() < 0.01,
            "the wash {wash:?} is not the ✕'s hit area {want:?}"
        );
    }

    /// A restore window over the lock screen that refuses Escape while its job
    /// runs reports the refusal on that screen, so it cannot surface later as a
    /// stale hint on the main window.
    #[test]
    fn a_refusal_over_the_lock_screen_is_reported_there() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.screen = AppScreen::Lock;
        app.restore_vault_name = "v".into();
        app.active_dialog = ActiveDialog::RestorePassword;
        let (_tx, rx) = std::sync::mpsc::channel();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::OpenBackup,
            rx,
        ));
        let _ = settle(&ctx, &mut app);
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: Some(egui::Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = frame(&ctx, &mut app, vec![escape]);
        assert_eq!(app.active_dialog, ActiveDialog::RestorePassword);
        assert_eq!(app.status_message, wait_hint(crate::jobs::Kind::OpenBackup));
        assert_eq!(
            take_refusal(&ctx),
            None,
            "the refusal was left to be reported later"
        );
        app.pending = None;
    }

    // ── Phase 5: a scripted pass through every window, step and page ────────

    fn key_event(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Clicks the centre of `at`: pointer, press, release.
    fn click_at(ctx: &egui::Context, app: &mut App, at: Rect) {
        let pos = at.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = frame(ctx, app, vec![egui::Event::PointerMoved(pos)]);
        let _ = frame(ctx, app, vec![egui::Event::PointerMoved(pos), button(true)]);
        let _ = frame(ctx, app, vec![button(false)]);
    }

    /// Escape leaves every in-scope window, from every step, tab and page, and
    /// leaves nothing of it on screen — the recovery-code screen once its box
    /// is ticked; before that it is held (D7) and Escape only says why.
    #[test]
    fn escape_leaves_every_window_from_every_step_tab_and_page() {
        for s in every_window_state() {
            let (ctx, mut app, _, _) = lay_out(&s);
            if app.active_dialog == ActiveDialog::BackupRecoveryCode {
                let _ = frame(&ctx, &mut app, vec![key_event(egui::Key::Escape)]);
                let _ = settle(&ctx, &mut app);
                assert_eq!(app.active_dialog, ActiveDialog::BackupRecoveryCode);
                assert_eq!(app.status_message, crate::i18n::t().save_the_code_first);
                app.backup_code_saved = true;
                let _ = settle(&ctx, &mut app);
            }
            let _ = frame(&ctx, &mut app, vec![key_event(egui::Key::Escape)]);
            let _ = settle(&ctx, &mut app);
            assert!(
                !app.window_open(),
                "{}: Escape left {:?} open",
                s.label,
                app.active_dialog
            );
        }
    }

    /// `← Back` on step 2 or later goes to the step before, in every multi-step
    /// dialog; on step 1 — or on the one screen of a one-screen dialog — of a
    /// dialog opened from Settings it goes back to Settings. The recovery-code
    /// screen is the exception: until its box is ticked it is held (D7), and
    /// Back does nothing but say why.
    #[test]
    fn back_walks_every_dialog_to_settings() {
        for s in every_window_state() {
            // The help pages' Back is `info_screen`'s
            // `back_goes_to_settings_and_close_closes`.
            if s.label.starts_with("Help") {
                continue;
            }
            let step = s
                .label
                .rsplit(' ')
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(0);
            let (ctx, mut app, out, _) = lay_out(&s);
            let Some(back) = out.shapes.iter().find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == crate::i18n::t().back_label => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            }) else {
                continue;
            };
            let dialog = app.active_dialog.clone();
            click_at(&ctx, &mut app, back);
            if dialog == ActiveDialog::BackupRecoveryCode {
                assert_eq!(app.active_dialog, dialog, "{}: Back was not held", s.label);
                assert_eq!(app.status_message, crate::i18n::t().save_the_code_first);
            } else if step > 0 {
                assert_eq!(
                    app.active_dialog, dialog,
                    "{}: Back left the dialog",
                    s.label
                );
                assert_eq!(
                    app.dialog_step,
                    step - 1,
                    "{}: Back did not step back",
                    s.label
                );
            } else {
                assert_eq!(
                    app.active_dialog,
                    ActiveDialog::Settings,
                    "{}: Back did not go to Settings",
                    s.label
                );
            }
        }
    }

    /// The page arrows walk every paged window to its last page and back, and
    /// an arrow is disabled at its end.
    #[test]
    fn the_page_arrows_walk_every_paged_window() {
        let paged = [
            state("Features Wiki", "Features Wiki", |a| {
                a.help_page = HelpPage::Features;
                a.active_dialog = ActiveDialog::Help;
            }),
            state("Contacts", crate::i18n::t().identity_title, |a| {
                a.identity_dialog_tab = crate::app::IdentityTab::Contacts.index();
                a.active_dialog = ActiveDialog::IdentityDialog;
            }),
            state("Leftovers", crate::i18n::t().delete_leftovers_label, |a| {
                a.leftover_files = Some(
                    (0..20)
                        .map(|i| format!("vault-safety-202601{i:02}-000000.agamemlock").into())
                        .collect(),
                );
                a.opened_from_settings = true;
                a.active_dialog = ActiveDialog::DeleteLeftovers;
            }),
        ];
        for s in paged {
            let (ctx, mut app, mut out, _) = lay_out(&s);
            let arrow = |out: &egui::FullOutput, glyph: &str| {
                out.shapes.iter().find_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == glyph => {
                        Some(t.galley.rect.translate(t.pos.to_vec2()))
                    }
                    _ => None,
                })
            };
            let mut walked = 1;
            while app.dialog_page + 1 < 50 {
                let next = arrow(&out, "\u{203A}").unwrap_or_else(|| panic!("{}: no ›", s.label));
                let before = app.dialog_page;
                click_at(&ctx, &mut app, next);
                out = settle(&ctx, &mut app);
                if app.dialog_page == before {
                    break; // disabled at the end
                }
                assert_eq!(app.dialog_page, before + 1, "{}", s.label);
                walked += 1;
            }
            assert!(walked > 1, "{}: never moved past page 1", s.label);
            while app.dialog_page > 0 {
                let prev = arrow(&out, "\u{2039}").expect("no ‹");
                let before = app.dialog_page;
                click_at(&ctx, &mut app, prev);
                out = settle(&ctx, &mut app);
                assert_eq!(
                    app.dialog_page + 1,
                    before,
                    "{}: ‹ did not go back",
                    s.label
                );
            }
        }
    }

    /// Decision 12, enforced on the source: no in-scope window contains a
    /// `ScrollArea` — except the Licences view, the one scrolling surface the
    /// owner's decision allows (one continuous scroll over the notices,
    /// replacing ~280 pages, 2026-12-07).
    ///
    /// Every production line of the files the windows live in is scanned. The
    /// only other `ScrollArea` left there belongs to the Send Note dialog,
    /// which is not in scope (decision 6) and keeps its scrolling contact list
    /// by the owner's decision `SCR-01` (б); the note list and the editor,
    /// which keep scrolling by the same decision, are not
    /// windows and are in files of their own
    /// ([`every_scrolling_surface_in_the_interface_is_on_the_list`]). The Secure
    /// Import Preview, allowed here before, has no `ScrollArea` and is no
    /// longer allowed one.
    #[test]
    fn no_window_in_scope_contains_a_scroll_area() {
        let allowed: &[(&str, &str)] = &[
            ("ui/identity_dialog.rs", "show_secure_send_dialog"),
            ("ui/info_screen.rs", "licences_body"),
        ];
        for (file, source) in [
            ("ui/window.rs", include_str!("window.rs")),
            ("ui/dialogs.rs", include_str!("dialogs.rs")),
            ("ui/info_screen.rs", include_str!("info_screen.rs")),
            ("ui/identity_dialog.rs", include_str!("identity_dialog.rs")),
            ("ui/main_window.rs", include_str!("main_window.rs")),
        ] {
            // Every production line, wherever a `#[cfg(test)]` item sits: a cut
            // at the first one read only the top of a file that has a test
            // helper near its start.
            let gated = crate::release::cfg_test_lines(source);
            let mut current_fn = "";
            for (line, _) in source.lines().zip(&gated).filter(|(_, g)| !**g) {
                let t = line.trim_start();
                if let Some(rest) = t
                    .strip_prefix("pub fn ")
                    .or_else(|| t.strip_prefix("pub(crate) fn "))
                    .or_else(|| t.strip_prefix("fn "))
                {
                    current_fn = rest.split(['(', '<']).next().unwrap_or("");
                }
                if t.starts_with("//") {
                    continue;
                }
                if line.contains("ScrollArea::") {
                    assert!(
                        allowed.contains(&(file, current_fn)),
                        "{file}: `{current_fn}` contains a ScrollArea"
                    );
                }
            }
        }
    }

    /// The owner's decisions of 2026-12-07: scrolling was added to the
    /// Licences view, and everything else stays as it was (`SCR-01` (б)): the
    /// note list, the note editor and the Send Note dialog's contact list keep
    /// scrolling, and nothing else scrolls. Every production line of every
    /// interface source is scanned for a scrolling container, and each one
    /// found must be on this list. A new scrolling surface anywhere fails
    /// here; so does a listed one moving to another function, so the list
    /// cannot drift.
    #[test]
    fn every_scrolling_surface_in_the_interface_is_on_the_list() {
        /// (file, function): the Licences view, then the three `SCR-01` (б) keeps.
        const SURFACES: [(&str, &str); 4] = [
            ("ui/info_screen.rs", "licences_body"),
            ("ui/note_list.rs", "render_note_rows"),
            ("ui/note_editor.rs", "show"),
            ("ui/identity_dialog.rs", "show_secure_send_dialog"),
        ];
        let sources = [
            ("ui/window.rs", include_str!("window.rs")),
            ("ui/dialogs.rs", include_str!("dialogs.rs")),
            ("ui/file_window.rs", include_str!("file_window.rs")),
            ("ui/info_screen.rs", include_str!("info_screen.rs")),
            ("ui/identity_dialog.rs", include_str!("identity_dialog.rs")),
            ("ui/input_order.rs", include_str!("input_order.rs")),
            ("ui/main_window.rs", include_str!("main_window.rs")),
            ("ui/note_list.rs", include_str!("note_list.rs")),
            ("ui/note_editor.rs", include_str!("note_editor.rs")),
            ("ui/lock_screen.rs", include_str!("lock_screen.rs")),
            ("ui/frame.rs", include_str!("frame.rs")),
            ("ui/theme.rs", include_str!("theme.rs")),
            ("ui/mod.rs", include_str!("mod.rs")),
            ("app.rs", include_str!("../app.rs")),
            ("main.rs", include_str!("../main.rs")),
        ];
        // Every `.rs` under `src/ui/` that is not test-only is in `sources`.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
        for entry in std::fs::read_dir(&dir).expect("src/ui is readable") {
            let name = entry.expect("an entry").file_name();
            let name = name.to_string_lossy();
            let rel = format!("ui/{name}");
            if name.ends_with(".rs")
                && !crate::release::is_test_only(&rel)
                && name != "frame_trace.rs"
            {
                assert!(
                    sources.iter().any(|(f, _)| *f == rel),
                    "{rel} is not scanned for scrolling surfaces"
                );
            }
        }
        let mut found: Vec<(&str, String)> = Vec::new();
        for (file, source) in sources {
            let gated = crate::release::cfg_test_lines(source);
            let mut current_fn = String::new();
            for (line, _) in source.lines().zip(&gated).filter(|(_, g)| !**g) {
                let t = line.trim_start();
                if let Some(rest) = t
                    .strip_prefix("pub fn ")
                    .or_else(|| t.strip_prefix("pub(crate) fn "))
                    .or_else(|| t.strip_prefix("fn "))
                {
                    rest.split(['(', '<'])
                        .next()
                        .unwrap_or("")
                        .clone_into(&mut current_fn);
                }
                if t.starts_with("//") {
                    continue;
                }
                if line.contains("ScrollArea::") {
                    assert!(
                        SURFACES.contains(&(file, current_fn.as_str())),
                        "{file}: `{current_fn}` scrolls: only the Licences view and SCR-01 (б)'s three may"
                    );
                    found.push((file, current_fn.clone()));
                }
            }
        }
        for (file, function) in SURFACES {
            assert!(
                found.iter().any(|(f, n)| *f == file && n == function),
                "{file}: `{function}` no longer scrolls: take it off the list (SCR-01 (б) kept it scrolling)"
            );
        }
    }

    // ── Pixel precision (pre-release prompt 1, Part 1.3) ─────────────────────

    /// Every screen the audit measures: each in-scope window state, the main
    /// screen (with notes, tags, a status line, and in edit mode), the centred
    /// confirmations, and both lock-screen modes at rest and in their loudest
    /// state. Each comes with its settled frame.
    fn every_audited_frame() -> Vec<(String, egui::FullOutput)> {
        every_audited_frame_with_widgets()
            .into_iter()
            .map(|(label, out, _)| (label, out))
            .collect()
    }

    /// The clickable widgets of the settled frame, each with its layer, and the
    /// rectangle of every layer that is not the background — what
    /// [`spilled_slot`] needs to find the control a painted label belongs to.
    ///
    /// Read after the frame, from the pass that has just ended: egui moves the
    /// pass it builds into `prev_pass` when the frame finishes.
    struct Widgets {
        clickable: Vec<(Rect, egui::LayerId)>,
        areas: Vec<(egui::LayerId, Rect)>,
    }

    fn widget_rects(ctx: &egui::Context) -> Widgets {
        let (clickable, layers): (Vec<_>, Vec<_>) = ctx.viewport(|v| {
            (
                v.prev_pass
                    .widgets
                    .layers()
                    .flat_map(|(_, w)| w.iter())
                    .filter(|w| w.sense.senses_click())
                    .map(|w| (w.rect, w.layer_id))
                    .collect(),
                v.prev_pass.widgets.layer_ids().collect(),
            )
        });
        let areas = layers
            .into_iter()
            .filter(|l| l.order != egui::Order::Background)
            .filter_map(|l| ctx.memory(|m| m.area_rect(l.id)).map(|r| (l, r)))
            .collect();
        Widgets { clickable, areas }
    }

    /// [`every_audited_frame`], each frame with its [`widget_rects`].
    fn every_audited_frame_with_widgets() -> Vec<(String, egui::FullOutput, Widgets)> {
        type Setup = Box<dyn Fn(&mut App)>;
        let mut frames = Vec::new();
        for s in every_window_state() {
            let (ctx, _, out, _) = lay_out(&s);
            frames.push((s.label, out, widget_rects(&ctx)));
        }
        let main = |a: &mut App| {
            a.set_status("Note saved");
            if let Some(v) = a.vault.as_mut() {
                v.add_note([2u8; 16], "Second", "", 1_700_000_001).unwrap();
                v.add_note([3u8; 16], "Third", "", 1_700_000_002).unwrap();
                v.notes[1].section = Some(crate::notes::model::Section::ALL[2]);
            }
        };
        let main_states: Vec<(&str, Setup)> = vec![
            ("main", Box::new(main)),
            (
                "main, editing",
                Box::new(move |a: &mut App| {
                    main(a);
                    a.edit_mode = true;
                }),
            ),
            (
                "Delete",
                Box::new(|a: &mut App| a.active_dialog = ActiveDialog::DeleteConfirm),
            ),
            (
                "New note",
                Box::new(|a: &mut App| {
                    a.dialog_error = crate::i18n::t().new_note_empty_title.into();
                    a.active_dialog = ActiveDialog::NewNote;
                }),
            ),
            (
                "Unsaved Changes",
                Box::new(|a: &mut App| {
                    a.active_dialog = ActiveDialog::UnsavedChangesConfirm {
                        pending_note_id: [1u8; 16],
                    };
                }),
            ),
            (
                "Save Failed",
                Box::new(|a: &mut App| {
                    a.active_dialog = ActiveDialog::SaveFailedLockConfirm;
                }),
            ),
        ];
        for (label, set) in main_states {
            let ctx = crate::app::test_context();
            let mut a = app(&ctx);
            set(&mut a);
            // Left to right: the frame settles before its widgets are read.
            frames.push((label.to_owned(), settle(&ctx, &mut a), widget_rects(&ctx)));
        }
        let lock_states: Vec<(&str, Setup)> = vec![
            ("unlock", Box::new(|_: &mut App| {})),
            (
                "unlock, loudest",
                Box::new(|a: &mut App| {
                    a.lock_error = crate::vault::error::ERR_MALFORMED.into();
                    a.failed_attempts = crate::security::attempts::MAX_DELAY_TIER - 1;
                    a.lock_notice = crate::vault::recovery::recovery_notice(
                        &crate::vault::recovery::Recovered {
                            saved_at: "2026-09-15 11:42 UTC".to_owned(),
                            preserved: None,
                        },
                    );
                }),
            ),
            ("create", Box::new(|a: &mut App| a.lock_create_mode = true)),
            (
                "create, loudest",
                Box::new(|a: &mut App| {
                    a.lock_create_mode = true;
                    a.password_input = "Correct-Horse-9".into();
                    a.create_password_error =
                        "Vault name: letters, digits, hyphen only (max 20 chars)".into();
                }),
            ),
            (
                "Replace vault",
                Box::new(|a: &mut App| {
                    a.show_replace_vault_confirm = true;
                    a.replace_vault_error = "Type CONFIRM exactly.".into();
                }),
            ),
        ];
        for (label, set) in lock_states {
            let ctx = crate::app::test_context();
            let mut a = App::with_context(&ctx, None);
            a.startup = crate::app::Startup::Ready;
            a.screen = AppScreen::Lock;
            // The unlock states stay the unlock screen: this host has no vault
            // file, and the 1 s presence poll would move a slow frame to create
            // mode. A last check an hour ahead reads as zero elapsed, so the
            // poll never runs (as `lock_screen::rhythm::hold_the_presence_poll`).
            a.vault_presence_checked_at =
                Some(std::time::Instant::now() + std::time::Duration::from_hours(1));
            set(&mut a);
            // Left to right: the frame settles before its widgets are read.
            frames.push((label.to_owned(), settle(&ctx, &mut a), widget_rects(&ctx)));
        }
        frames
    }

    // ── The fit test (pre-release prompt 1, Part 2) ──────────────────────────

    /// One run of painted text, as the fit test reads it.
    struct Run {
        text: String,
        rect: Rect,
        clip: Rect,
        rows: usize,
        elided: bool,
        /// What the rows hold: `text`, or its beginning and `…`.
        shown: String,
    }

    fn runs(out: &egui::FullOutput) -> Vec<Run> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.text().trim().is_empty() => Some(Run {
                    text: t.galley.text().to_owned(),
                    rect: t.galley.rect.translate(t.pos.to_vec2()),
                    clip: c.clip_rect,
                    rows: t.galley.rows.len(),
                    elided: t.galley.elided,
                    shown: t.galley.rows.iter().map(|r| r.text()).collect(),
                }),
                _ => None,
            })
            .collect()
    }

    /// The test-only pseudo-language: every letter accented (`á`, `ç`, `ñ`,
    /// `š`) and every vowel doubled, which makes English about 40 % longer and
    /// puts a diacritic on every word, while the placeholders stay as they are
    /// so every string is still filled in where it is used.
    fn pseudo(s: &str) -> &'static str {
        let mut out = String::with_capacity(s.len() * 2);
        let mut depth = 0_u32;
        for c in s.chars() {
            match c {
                '{' => {
                    depth += 1;
                    out.push(c);
                }
                '}' => {
                    depth = depth.saturating_sub(1);
                    out.push(c);
                }
                _ if depth > 0 => out.push(c),
                _ => {
                    let (a, twice) = match c {
                        'a' => ('\u{e1}', true),
                        'e' => ('\u{e9}', true),
                        'i' => ('\u{ed}', true),
                        'o' => ('\u{f3}', true),
                        'u' => ('\u{fa}', true),
                        'A' => ('\u{c1}', true),
                        'E' => ('\u{c9}', true),
                        'I' => ('\u{cd}', true),
                        'O' => ('\u{d3}', true),
                        'U' => ('\u{da}', true),
                        'c' => ('\u{e7}', false),
                        'n' => ('\u{f1}', false),
                        's' => ('\u{161}', false),
                        'z' => ('\u{17e}', false),
                        'y' => ('\u{fd}', false),
                        'C' => ('\u{c7}', false),
                        'N' => ('\u{d1}', false),
                        'S' => ('\u{160}', false),
                        other => (other, false),
                    };
                    out.push(a);
                    if twice {
                        out.push(a);
                    }
                }
            }
        }
        Box::leak(out.into_boxed_str())
    }

    /// The control `run` is painted in, when the text runs past its edges.
    ///
    /// A label painted with `painter.text` on a fixed-size rectangle — the
    /// note-list header's `[Edit]` / `[Save]` button — is clipped by the panel,
    /// not by the button, so the clip check never saw it overflow: the
    /// Ukrainian "Редагувати" ran 9 px past both edges into the neighbouring
    /// buttons and every test still passed. The control a run belongs to is
    /// the smallest clickable widget that holds the run's centre, and the run
    /// has to stay inside it.
    ///
    /// Only widgets on the run's own layer count: a dialog painted over the
    /// lock screen puts its buttons over the lock screen's labels, and those
    /// labels belong to the screen beneath, not to the buttons above them. A
    /// run is on a window's layer when its clip rectangle starts inside that
    /// window — an auto-sized window clips its content to the bottom of the
    /// screen, so only the clip's top-left corner says where it was painted —
    /// and on the background otherwise.
    fn spilled_slot(run: &Run, widgets: &Widgets) -> Option<Rect> {
        let layer = widgets
            .areas
            .iter()
            .filter(|(_, area)| area.expand(1.0).contains(run.clip.min))
            .min_by(|a, b| a.1.area().total_cmp(&b.1.area()))
            .map(|(l, _)| *l);
        let centre = run.rect.center();
        let slot = widgets
            .clickable
            .iter()
            .filter(|(_, l)| match layer {
                Some(layer) => *l == layer,
                None => l.order == egui::Order::Background,
            })
            .map(|(r, _)| *r)
            .filter(|r| r.is_positive() && r.contains(centre))
            .min_by(|a, b| a.area().total_cmp(&b.area()))?;
        (!slot.expand(0.5).contains_rect(run.rect)).then_some(slot)
    }

    /// Every way a string can fail its slot, for the catalogue this thread is
    /// painting in, against English painted the same way:
    ///
    /// - text cut by the rectangle it was painted in, or off the window;
    /// - text running out of the widget it is painted in ([`spilled_slot`]);
    /// - text ended with `…` by the layout;
    /// - a line that was one row in English wrapping onto a second — a
    ///   paragraph that was laid out to wrap may take more rows, as long as
    ///   everything still fits;
    /// - a window, step or page whose content no longer fits its body without
    ///   scrolling (the one-screen rule);
    /// - a screen that paints another number of runs of text than in English,
    ///   which is how a layout that moved or dropped something shows.
    ///
    /// Every audited frame, and every window state, is painted.
    fn fit_failures() -> Vec<String> {
        let current = crate::i18n::t();
        // The hint under a recovery code that ends in `=` is painted for one
        // code in 32, so whether it is there differs between two paintings:
        // it is checked like every run, and left out of the comparison.
        let optional = |c: &crate::i18n::Catalogue, run: &Run| {
            let fixed = c.code_last_character.split('{').next().unwrap_or("");
            !fixed.is_empty() && run.text.starts_with(fixed)
        };
        // English is painted as English: its catalogue *and* its plural rule.
        // With the catalogue alone, a count would pick the form the language
        // under test uses — Ukrainian's `few` for 2 — which English leaves
        // empty, and the reference would lose a run.
        let lang = crate::i18n::current();
        crate::i18n::set(crate::i18n::Lang::En);
        crate::i18n::override_catalogue(Some(crate::i18n::en_catalogue()));
        let english: Vec<(String, Vec<Run>)> = every_audited_frame()
            .into_iter()
            .map(|(l, out)| {
                let mut r = runs(&out);
                r.retain(|run| !optional(crate::i18n::en_catalogue(), run));
                (l, r)
            })
            .collect();
        crate::i18n::set(lang);
        crate::i18n::override_catalogue(Some(current));
        let mut failures = Vec::new();
        for (k, (label, out, widgets)) in every_audited_frame_with_widgets().into_iter().enumerate()
        {
            let now = runs(&out);
            let window = Rect::from_min_size(egui::Pos2::ZERO, WIN).expand(0.5);
            for run in &now {
                if !run.clip.expand(0.5).contains_rect(run.rect) {
                    failures.push(format!("{label}: {:?} is cut by its slot", run.text));
                } else if !window.contains_rect(run.rect) {
                    failures.push(format!("{label}: {:?} is off the window", run.text));
                } else if let Some(slot) = spilled_slot(run, &widgets) {
                    failures.push(format!(
                        "{label}: {:?} is {:.1} px wide and spills out of its {:.1} px control",
                        run.text,
                        run.rect.width(),
                        slot.width()
                    ));
                }
                if run.elided {
                    failures.push(format!("{label}: {:?} is ended with \u{2026}", run.text));
                }
            }
            let before = &english[k].1;
            let now: Vec<&Run> = now.iter().filter(|run| !optional(current, run)).collect();
            if before.len() == now.len() {
                for (a, b) in before.iter().zip(now.iter().copied()) {
                    if a.rows == 1 && b.rows > 1 {
                        failures.push(format!(
                            "{label}: {:?} takes {} lines where English takes one",
                            b.text, b.rows
                        ));
                    }
                }
            } else {
                failures.push(format!(
                    "{label}: {} runs of text, {} in English",
                    now.len(),
                    before.len()
                ));
            }
        }
        for s in every_window_state() {
            let (ctx, _, _, _) = lay_out(&s);
            match fit_of(&ctx, s.title) {
                Some(fit) if fit.fits() => {}
                Some(fit) => failures.push(format!(
                    "{}: the content is {:.1} px tall in a {:.1} px body",
                    s.label,
                    fit.content.height(),
                    fit.body.height()
                )),
                None => failures.push(format!("{}: no fit recorded", s.label)),
            }
        }
        failures
    }

    /// Every shipped language fits every slot of every screen: nothing cut,
    /// nothing ended with `…`, no line pushed onto a second, nothing off a
    /// window, every window still one screen. Layout, sizes, fonts and
    /// positions are the same for every language; the wording is what has to
    /// fit.
    #[test]
    fn every_shipped_language_fits_every_slot() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            crate::i18n::override_catalogue(None);
            let failures = fit_failures();
            assert!(
                failures.is_empty(),
                "{lang:?} does not fit:\n{}",
                failures.join("\n")
            );
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// Windows' own words for a file another program is holding, in the
    /// longest of the languages this application speaks. An error line ends with
    /// a sentence like this when the failure is not ours to word, and its length
    /// is nothing we choose.
    const OS_ERROR: &str = "Der Prozess kann nicht auf die Datei zugreifen, da sie von einem \
                            anderen Prozess verwendet wird. (os error 32)";

    /// The longest of `messages` as the user reads them, in the language in use.
    fn longest(messages: &[&str]) -> String {
        messages
            .iter()
            .map(crate::i18n::core_message)
            .max_by_key(|m| m.chars().count())
            .expect("at least one message")
    }

    /// Puts in the open window's error line the longest thing it can be asked to
    /// say, in the language in use, and returns it with the part of it that has
    /// to be on screen.
    ///
    /// That is all of it, except in the two windows with a password, its rules
    /// and a warning above the error, which have two or three rows to give: there
    /// it is what failed. The end of the rest — that the boxes, seen to be empty,
    /// were cleared, and what Windows adds — may be under the pointer.
    fn set_the_longest_error(a: &mut App) -> (String, String) {
        use crate::i18n::fill;
        let t = crate::i18n::t();
        let write = longest(&[
            &format!("cannot write temp file: {OS_ERROR}"),
            &format!("atomic rename failed: {OS_ERROR}"),
            &format!("cannot create vault directory: {OS_ERROR}"),
        ]);
        // Before any password is tried: the file, or the memory to derive with.
        let open = longest(&[
            crate::vault::error::ERR_VAULT_DAMAGED,
            crate::vault::error::ERR_MALFORMED,
            crate::security::attempts::ERR_UNCHARGEABLE,
            &fill(
                crate::i18n::en_catalogue().core_not_enough_memory,
                &[("mib", &256)],
            ),
            &format!("cannot read vault file: {OS_ERROR}"),
        ]);
        let two = |first: &str, second: &str| {
            fill(t.two_sentences, &[("first", &first), ("second", &second)])
        };
        let whole = |error: String| (error.clone(), error);
        match a.active_dialog {
            // What went wrong, and then how the vault stands now (`T-08`), which
            // is the half the user acts on.
            ActiveDialog::EnableTpm | ActiveDialog::DisableTpm => {
                let seal = longest(&[&format!(
                    "TPM seal failed: NCryptEncrypt (size query): {OS_ERROR}"
                )]);
                let unreadable = fill(t.tpm_state_unreadable, &[("error", &open)]);
                a.tpm_dialog_error = [
                    two(&seal, t.tpm_state_off_unchanged),
                    two(&write, t.tpm_state_on_unchanged),
                    two(&write, &unreadable),
                ]
                .into_iter()
                .max_by_key(|m| m.chars().count())
                .expect("three of them");
                whole(a.tpm_dialog_error.clone())
            }
            ActiveDialog::ChangePassword => {
                let why = longest(&[&write, &open]);
                let error = two(&why, t.cleared_on_failure);
                a.change_pwd_error = Some(error.clone());
                (error, why)
            }
            ActiveDialog::EnableCapture | ActiveDialog::DisableCapture => {
                a.capture_dialog_error.clone_from(&open);
                whole(open)
            }
            ActiveDialog::BackupPassword => {
                a.backup_pw_error = fill(t.backup_error, &[("error", &write)]);
                let ours = a.backup_pw_error.find(OS_ERROR).expect("Windows' words");
                (
                    a.backup_pw_error.clone(),
                    a.backup_pw_error[..ours].to_owned(),
                )
            }
            ActiveDialog::RestorePassword => {
                a.restore_password_error.clone_from(&open);
                whole(open)
            }
            ActiveDialog::RestoreNewPassword => {
                let safety = longest(&[&format!("cannot create safety backup: {OS_ERROR}")]);
                a.restore_new_pw_error =
                    fill(t.restore_error, &[("error", &longest(&[&safety, &write]))]);
                whole(a.restore_new_pw_error.clone())
            }
            ref other => panic!("{other:?} has no error line at the end of its body"),
        }
    }

    /// `BUG-37`: every window that ends in an error line shows the longest thing
    /// it can be asked to say, in every language — see [`set_the_longest_error`]
    /// for how much of it.
    ///
    /// The slots used to be a fixed two or three rows, and what did not fit was
    /// cut off without a sign: a TPM change that failed said why in Windows'
    /// words and lost the sentence saying whether the vault is bound now.
    #[test]
    fn the_longest_errors_are_shown_in_every_language() {
        let with_an_error_line = [
            "Change pw",
            "Enable TPM 1",
            "Disable TPM 0",
            "Block capture 0",
            "Allow capture 0",
            "Backup",
            "Restore pw",
            "Restore new",
        ];
        let mut cut = Vec::new();
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let mut seen = 0;
            for s in every_window_state() {
                if !with_an_error_line.contains(&s.label.as_str()) {
                    continue;
                }
                seen += 1;
                let ctx = crate::app::test_context();
                let mut app = app(&ctx);
                (s.setup)(&mut app);
                let (error, needed) = set_the_longest_error(&mut app);
                let out = settle(&ctx, &mut app);
                let run = runs(&out)
                    .into_iter()
                    .find(|run| run.text == error)
                    .unwrap_or_else(|| panic!("{lang:?}: {}: {error:?} is not there", s.label));
                let fit = fit_of(&ctx, s.title).expect("no fit recorded");
                // Rows break at spaces, which are not in what the rows hold.
                let bare = |text: &str| text.replace(char::is_whitespace, "");
                if !bare(&run.shown).starts_with(&bare(&needed))
                    || !run.clip.expand(0.5).contains_rect(run.rect)
                    || !fit.fits()
                {
                    cut.push(format!(
                        "{lang:?}: {}: {} rows, {:?} of {error:?}",
                        s.label, run.rows, run.shown
                    ));
                }
            }
            assert_eq!(seen, with_an_error_line.len(), "a window lost its label");
        }
        crate::i18n::set(crate::i18n::Lang::En);
        assert!(cut.is_empty(), "cut off:\n{}", cut.join("\n"));
    }

    /// `BUG-37`, the other half: a message longer than any slot is ended with
    /// `…`, never cut, and the whole of it is shown while the pointer is over it
    /// — in a window, under the button of the lock screen, and in the one row the
    /// create screen has.
    #[test]
    fn a_message_no_slot_can_hold_is_marked_and_shown_under_the_pointer() {
        type Setup = fn(&mut App, String);
        fn lock_screen(a: &mut App) {
            a.vault = None;
            a.screen = AppScreen::Lock;
            a.startup = crate::app::Startup::Ready;
            // The presence poll must not run: this host has no vault file.
            a.vault_presence_checked_at =
                Some(std::time::Instant::now() + std::time::Duration::from_hours(1));
        }

        let endless = format!(
            "Windows says: {}the end.",
            "a word and another, ".repeat(90)
        );
        let places: [(&str, Setup); 3] = [
            ("a window", |a, error| {
                a.open_dialog(ActiveDialog::DisableTpm);
                a.tpm_dialog_error = error;
            }),
            ("the lock screen", |a, error| {
                lock_screen(a);
                a.lock_error = error;
            }),
            ("the create screen", |a, error| {
                lock_screen(a);
                a.lock_create_mode = true;
                a.create_password_error = error;
            }),
        ];
        for (place, setup) in places {
            let ctx = crate::app::test_context();
            let mut app = app(&ctx);
            setup(&mut app, endless.clone());
            let find = |out: &egui::FullOutput| -> Vec<Run> {
                runs(out)
                    .into_iter()
                    .filter(|run| run.text == endless)
                    .collect()
            };
            let shown = find(&settle(&ctx, &mut app));
            assert_eq!(shown.len(), 1, "{place}");
            assert!(shown[0].elided, "{place}: cut with nothing to show for it");
            assert!(
                shown[0].clip.expand(0.5).contains_rect(shown[0].rect),
                "{place}: a row of it is cut in half"
            );

            // The pointer over it, for as long as egui waits before a tooltip.
            let over = shown[0].rect.left_center() + Vec2::new(20.0, 0.0);
            let _ = frame(&ctx, &mut app, vec![egui::Event::PointerMoved(over)]);
            let whole = (1..5).any(|i| {
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                    time: Some(60.0 * f64::from(i)),
                    ..Default::default()
                };
                let out = crate::app::settled(ctx.run_ui(input, |ui| match app.screen {
                    AppScreen::Main => crate::ui::main_window::show(ui, &mut app),
                    _ => crate::ui::lock_screen::show(ui, &mut app),
                }));
                find(&out).iter().any(|run| !run.elided)
            });
            assert!(whole, "{place}: the whole message is nowhere to be read");
        }
    }

    /// The fit test can see a string that does not fit: painted in the
    /// pseudo-language, about 40 % longer than English, some slots fail —
    /// and those are the slots a translation has to word shortest. The list is
    /// what `tight_slots` prints.
    #[test]
    fn the_fit_test_sees_a_string_that_does_not_fit() {
        let pseudo_catalogue: &'static crate::i18n::Catalogue =
            Box::leak(Box::new(crate::i18n::en_catalogue().mapped(&pseudo)));
        crate::i18n::override_catalogue(Some(pseudo_catalogue));
        let failures = fit_failures();
        crate::i18n::override_catalogue(None);
        assert!(
            !failures.is_empty(),
            "40 % longer text fit everywhere: the check sees nothing"
        );
        // And the pseudo-language really was painted.
        assert!(failures
            .iter()
            .any(|f| f.contains('\u{e1}') || f.contains('\u{e9}')));
    }

    /// The slots that do not take 40 % more text — the list the change notes
    /// report as "slots needing shorter wording".
    /// `cargo test --frozen --bin agamemlock tight_slots -- --ignored --nocapture`
    #[test]
    #[ignore = "a report, not a check: prints the tight slots"]
    fn tight_slots() {
        let pseudo_catalogue: &'static crate::i18n::Catalogue =
            Box::leak(Box::new(crate::i18n::en_catalogue().mapped(&pseudo)));
        crate::i18n::override_catalogue(Some(pseudo_catalogue));
        for f in fit_failures() {
            println!("TIGHT | {f}");
        }
        crate::i18n::override_catalogue(None);
    }

    fn painted_texts(out: &egui::FullOutput) -> Vec<(String, Rect, Rect)> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.text().trim().is_empty() => Some((
                    t.galley.text().to_owned(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                    c.clip_rect,
                )),
                _ => None,
            })
            .collect()
    }

    /// Nothing anywhere is clipped: every run of text lies inside the clip
    /// rectangle it was painted with, and inside the window. Before Part 1.3
    /// the navigation row, the strength meter's word and the lockout warning
    /// under a two-row error each lost their last pixels to their row.
    ///
    /// The one exception is Send Note's contact list, which scrolls by
    /// design and is not in the audited set.
    #[test]
    fn no_text_is_clipped_anywhere() {
        for (label, out) in every_audited_frame() {
            for (text, rect, clip) in painted_texts(&out) {
                assert!(
                    clip.expand(0.5).contains_rect(rect),
                    "{label}: {text:?} at {rect:?} is clipped by {clip:?}"
                );
                assert!(
                    Rect::from_min_size(egui::Pos2::ZERO, WIN)
                        .expand(0.5)
                        .contains_rect(rect),
                    "{label}: {text:?} at {rect:?} is off the window"
                );
            }
        }
    }

    /// Every control with a border has all four edges on whole pixels, so its
    /// 1 px border is one pixel and not two half-tones. The tick box on the
    /// TPM row is drawn on purpose with its stroke on pixel centres — all four
    /// edges on half pixels — and that is the one shape allowed off the grid.
    #[test]
    fn no_bordered_control_sits_on_a_fraction_of_a_pixel() {
        let off = |v: f32| (v - v.round()).abs() > 0.01;
        let half = |v: f32| ((v - v.floor()) - 0.5).abs() < 0.01;
        for (label, out) in every_audited_frame() {
            for c in &out.shapes {
                if let egui::epaint::Shape::Rect(r) = &c.shape {
                    let e = [r.rect.min.x, r.rect.max.x, r.rect.min.y, r.rect.max.y];
                    if r.stroke.width <= 0.0 || e.iter().all(|v| half(*v)) {
                        continue;
                    }
                    assert!(
                        !e.iter().any(|v| off(*v)),
                        "{label}: a bordered shape at {:?} is off the pixel grid",
                        r.rect
                    );
                }
            }
        }
    }

    /// A 1 px rule drawn as a line is on a pixel centre, so it lights one row
    /// or column of pixels. The note list's row separators were lines on a
    /// pixel edge, smeared over two (Part 1.3); they are filled rows now.
    #[test]
    fn every_thin_rule_lights_one_pixel_row() {
        for (label, out) in every_audited_frame() {
            for c in &out.shapes {
                if let egui::epaint::Shape::LineSegment { points, stroke } = &c.shape {
                    let [a, b] = *points;
                    if (stroke.width - 1.0).abs() > 0.01 {
                        continue;
                    }
                    let centre = |v: f32| ((v - v.floor()) - 0.5).abs() < 0.01;
                    if (a.y - b.y).abs() < 0.01 {
                        assert!(centre(a.y), "{label}: a horizontal rule at y = {}", a.y);
                    } else if (a.x - b.x).abs() < 0.01 {
                        assert!(centre(a.x), "{label}: a vertical rule at x = {}", a.x);
                    }
                }
            }
        }
    }

    /// In every window, text of one size side by side on one row shares one
    /// top — a caption and the text in the field beside it, a label and its
    /// value, a row's label and its chevron. Every password caption sat 1 px
    /// above its field's text before Part 1.3.
    #[test]
    fn side_by_side_text_shares_a_baseline_in_every_window() {
        for s in every_window_state() {
            let (_, _, out, rect) = lay_out(&s);
            let texts: Vec<(String, Rect)> = painted_texts(&out)
                .into_iter()
                .filter(|(t, r, _)| rect.contains_rect(*r) && !t.contains('\n'))
                .map(|(t, r, _)| (t, r))
                .collect();
            for (i, (a, ra)) in texts.iter().enumerate() {
                for (b, rb) in &texts[i + 1..] {
                    let same_size = (ra.height() - rb.height()).abs() < 0.01;
                    let overlap = ra.max.y.min(rb.max.y) - ra.min.y.max(rb.min.y);
                    let dy = (ra.min.y - rb.min.y).abs();
                    if same_size && overlap > ra.height() / 2.0 && ra.height() < 20.0 {
                        assert!(
                            dy < 0.01,
                            "{}: {a:?} at {ra:?} and {b:?} at {rb:?} are {dy} px apart",
                            s.label
                        );
                    }
                }
            }
        }
    }

    /// Every shape of every audited frame, one line each: the frame's label,
    /// the shape's kind, its rectangle to the hundredth of a pixel, its colour
    /// and, for text, the text. What `english_paints_as_it_did_before_localization`
    /// compares.
    #[cfg(not(target_os = "windows"))]
    fn frame_digest() -> Vec<String> {
        let mut lines = Vec::new();
        for (label, out) in every_audited_frame() {
            for c in &out.shapes {
                let r = |r: Rect| {
                    format!(
                        "{:.2},{:.2},{:.2},{:.2}",
                        r.min.x, r.min.y, r.max.x, r.max.y
                    )
                };
                let line = match &c.shape {
                    // A key, a fingerprint and a recovery code are fresh random
                    // values in every run, so only where they start is
                    // compared; the hint under a code that ends in `=` exists
                    // only for one run in 32 and is left out.
                    egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                        let text = t.galley.text();
                        let at = t.galley.rect.translate(t.pos.to_vec2());
                        if text.starts_with("The last character is") {
                            continue;
                        }
                        if is_random_value(text) {
                            format!("{label}|text|{:.2},{:.2}|random", at.min.x, at.min.y)
                        } else {
                            format!(
                                "{label}|text|{}|{:?}|{}",
                                r(at),
                                t.fallback_color,
                                text.escape_debug()
                            )
                        }
                    }
                    egui::epaint::Shape::Rect(x) => format!(
                        "{label}|rect|{}|{:?}|{:?}",
                        r(x.rect),
                        x.fill,
                        x.stroke.color
                    ),
                    egui::epaint::Shape::LineSegment { points, stroke } => format!(
                        "{label}|line|{}|{:?}",
                        r(Rect::from_two_pos(points[0], points[1])),
                        stroke.color
                    ),
                    _ => continue,
                };
                lines.push(line);
            }
        }
        lines
    }

    /// A public key, a fingerprint (alone or after a contact's name) or a
    /// recovery code: text that is new in every run.
    #[cfg(not(target_os = "windows"))]
    fn is_random_value(text: &str) -> bool {
        let code = text.len() >= 29
            && text
                .chars()
                // The check character comes from a wider alphabet than the
                // data: `*`, `~`, `$` and `=` as well (`recovery_code`).
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "-*~$=".contains(c))
            && text.matches('-').count() >= 4;
        text.starts_with("agamem1")
            || text.starts_with("Fingerprint: ")
            || text.starts_with(" \u{2014} ")
            || code
    }

    /// The English frames as they were painted at the end of Part 1 of
    /// pre-release prompt 1, before localization: the before/after gate of
    /// Part 2. Regenerate only on purpose, with
    /// `AGAMEMLOCK_WRITE_GOLDEN=1 cargo test --frozen --bin agamemlock english_paints`.
    #[cfg(not(target_os = "windows"))]
    const ENGLISH_GOLDEN: &str = include_str!("testdata/english_frames.txt");

    /// With English selected, every audited screen paints exactly what it
    /// painted before localization — every shape, rectangle, colour and text —
    /// apart from the two additions Part 2 was asked for, and only those:
    ///
    /// - on the create screen, the language picker in the top-left corner: the
    ///   shapes inside that corner are left out, and the frames recorded before
    ///   it had nothing there;
    /// - in Settings, the Language row under Tag Names: its own shapes are left
    ///   out, and every shape is then either exactly where it was or exactly
    ///   one row pitch lower (the rows under it) — nothing else may move.
    ///
    /// Extended on purpose for `REL-04` (the golden itself is left as it was
    /// recorded): the Screen Capture row under Language is left out with it,
    /// so the rows under them sit two pitches lower; and the two shapes that
    /// change *within* their rows are checked here instead of matched — the
    /// flame, now on the Vault folder row at the body's right-hand end, and
    /// the Vault folder button's frame, the same frame two pitches lower but
    /// [`crate::ui::dialogs::WIPE_GLYPH_ROOM`] shorter on the right. The two
    /// capture dialogs are new windows and are left out; and the golden's
    /// "Help Features 1" block was re-recorded on purpose, alone, because the
    /// wiki's "Screenshot prevention" line moved from the "always on" section
    /// to the Settings section with a new text.
    ///
    /// Re-recorded on purpose for the owner's decisions of 2026-12-07, and only
    /// these six blocks, each for its new English: "create" and "create,
    /// loudest" (the two-line `create_warning` and the reworded
    /// acknowledgement, which move the centred block 7 px up; the picker's
    /// corner left out as before), "Change pw" (`change_pw_warning`),
    /// "Recovery code" (`recovery_code_intro` and the new
    /// `backup_uninstall_warning` under it), and "Help Features 0" and "Help
    /// Features 1" (the new `wiki_3_note` row and the 2 px section gap). The
    /// Send line of "Help Features 0" was re-recorded once more, alone, for
    /// `CLM-02`'s new English, and its Get line for `IMP-01`'s; the "Import"
    /// block went with the Import note window (both 2026-12-08). "Help About
    /// 0" was re-recorded on purpose on 2026-12-14, alone: the footer's
    /// licence became GPL-3.0-only, the `about_legal` line (`L1`) was added
    /// under it, and the section gap went from 5 to 4 px so that every
    /// language still fits. "Restore new" was re-recorded on purpose on the
    /// same date, alone, for the `restore_understand` box (`L4`) under its
    /// warning. "Help Features 1" was re-recorded on purpose on 2026-12-15,
    /// alone, and only its Screenshot prevention line changed: `N3` made
    /// screen-capture protection on by default, and `wiki_4_9_text` now says
    /// so and that Settings turns it off. "Help About 0" gained two lines on
    /// purpose on 2026-12-19, and nothing else in it moved: a `·` and the
    /// repository's address after the website, on its row. Every other block
    /// is the recording it was.
    ///
    /// Linux only: on Windows the system fallback font (`app::system_fallback_font`)
    /// gives the symbol glyphs other widths, so absolute positions differ from
    /// the ones recorded here; the property under test is the code's, and one
    /// platform proves it.
    #[test]
    #[cfg(not(target_os = "windows"))]
    fn english_paints_as_it_did_before_localization() {
        let now = frame_digest();
        if std::env::var_os("AGAMEMLOCK_WRITE_GOLDEN").is_some() {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src/ui/testdata/english_frames.txt");
            crate::vault::storage::write_bytes_to(&path, (now.join("\n") + "\n").as_bytes())
                .unwrap();
            return;
        }
        let labels = frame_labels(ENGLISH_GOLDEN.lines());
        // REL-04: the two capture dialogs are windows that did not exist when
        // the golden was recorded, so they have no "before" to match; their
        // fit is `every_shipped_language_fits_every_slot`'s to check.
        let now: Vec<String> = now
            .into_iter()
            .filter(|l| {
                let label = l.split('|').next().unwrap_or("");
                !label.starts_with("Block capture") && !label.starts_with("Allow capture")
            })
            .collect();
        let now_labels = frame_labels(now.iter().map(String::as_str));
        assert_eq!(
            labels, now_labels,
            "the audited frames are not the same frames"
        );

        for label in labels {
            let mut before: Vec<Digest> = ENGLISH_GOLDEN
                .lines()
                .filter(|l| l.split('|').next() == Some(label))
                .map(Digest::parse)
                .collect();
            let mut after: Vec<Digest> = now
                .iter()
                .filter(|l| l.split('|').next() == Some(label))
                .map(|l| Digest::parse(l))
                .collect();
            let mut shift = 0.0_f32;
            // Where the shapes that may have moved start: under the new row.
            let mut below = f32::INFINITY;
            if label.starts_with("create") {
                // The picker's corner: a quarter of the window wide, the
                // field-high picker and its inset above and below it tall.
                let corner = Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(WIN.x / 4.0, 46.0));
                assert!(
                    !before.iter().any(|d| d.within(corner)),
                    "{label}: something was in the picker's corner before"
                );
                after.retain(|d| !d.within(corner));
            }
            if label == "Settings" {
                let y = |ds: &[Digest], text: &str| {
                    ds.iter()
                        .find(|d| d.text() == Some(text))
                        .map_or_else(|| panic!("{label}: no {text:?}"), |d| d.coords[1])
                };
                let tag = y(&before, crate::i18n::t().settings_tag_names);
                assert!((y(&after, crate::i18n::t().settings_tag_names) - tag).abs() < 0.01);
                shift = y(&after, crate::i18n::t().settings_backup)
                    - y(&before, crate::i18n::t().settings_backup);
                assert!(
                    shift > 0.0,
                    "{label}: the rows under Tag Names did not move down"
                );
                let backup = y(&after, crate::i18n::t().settings_backup);
                let row = |d: &Digest| d.top() > tag + 4.0 && d.bottom() < backup - 2.0;
                assert!(
                    after
                        .iter()
                        .any(|d| row(d) && d.text() == Some(crate::i18n::t().settings_language)),
                    "{label}: no Language row between Tag Names and Backup vault"
                );
                // N3 (2026-12-15): the fixture is a new vault, so protection
                // is on and the row offers Allow Screen Capture (it offered
                // Block while a new vault started off). The row is left out of
                // the comparison either way, as REL-04 made it.
                assert!(
                    after
                        .iter()
                        .any(|d| row(d)
                            && d.text() == Some(crate::i18n::t().settings_disable_capture)),
                    "{label}: no Screen Capture row between Tag Names and Backup vault"
                );
                after.retain(|d| !row(d));
                below = backup - 2.0;

                // REL-04: the flame and the Vault folder frame, checked here.
                flame_and_folder_frame_moved_as_asked(&mut before, &mut after, shift);
            }
            let mut left: Vec<Option<&Digest>> = before.iter().map(Some).collect();
            for d in &after {
                let moved = d.shifted(-shift);
                let find = |line: &str| left.iter().position(|b| b.is_some_and(|b| b.line == line));
                // Under the new row a shape is looked for one pitch higher
                // first — the rows there moved — and where it was second (the
                // flame, laid out from the bottom, did not).
                let hit = if d.top() >= below {
                    find(&moved.line).or_else(|| find(&d.line))
                } else {
                    find(&d.line)
                };
                match hit {
                    Some(k) => left[k] = None,
                    None => panic!("{label}: {} is new, or moved", d.line),
                }
            }
            let missing: Vec<&str> = left.iter().flatten().map(|b| b.line.as_str()).collect();
            assert!(
                missing.is_empty(),
                "{label}: no longer painted: {missing:#?}"
            );
        }
    }

    /// The frame labels of digest `lines`, in order, each once.
    #[cfg(not(target_os = "windows"))]
    fn frame_labels<'a>(lines: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
        let mut v: Vec<&str> = Vec::new();
        for line in lines {
            let label = line.split('|').next().unwrap_or("");
            if v.last() != Some(&label) {
                v.push(label);
            }
        }
        v
    }

    /// `REL-04`'s two in-row changes to Settings, checked rather than matched by
    /// [`english_paints_as_it_did_before_localization`]: the Vault folder
    /// button's frame is the recorded one `shift` lower and
    /// [`crate::ui::dialogs::WIPE_GLYPH_ROOM`] shorter on the right, and the
    /// flame is on that row, right of it. Both are then taken out of `before`
    /// and `after`.
    #[cfg(not(target_os = "windows"))]
    fn flame_and_folder_frame_moved_as_asked(
        before: &mut Vec<Digest>,
        after: &mut Vec<Digest>,
        shift: f32,
    ) {
        let label = "Settings";
        let flame = crate::ui::dialogs::WIPE_GLYPH;
        let folder_text = crate::i18n::t().vault_folder_label;
        let frame_of = |ds: &[Digest]| {
            let t = ds
                .iter()
                .find(|d| d.text() == Some(folder_text))
                .map_or_else(
                    || panic!("{label}: no {folder_text:?}"),
                    |d| d.coords.clone(),
                );
            let centre = egui::pos2(f32::midpoint(t[0], t[2]), f32::midpoint(t[1], t[3]));
            ds.iter()
                .position(|d| {
                    d.line.split('|').nth(1) == Some("rect")
                        && d.coords.len() == 4
                        && Rect::from_min_max(
                            egui::pos2(d.coords[0], d.coords[1]),
                            egui::pos2(d.coords[2], d.coords[3]),
                        )
                        .contains(centre)
                        && d.bottom() - d.top() < 30.0
                })
                .unwrap_or_else(|| panic!("{label}: no Vault folder frame"))
        };
        let (fb, fa) = (frame_of(before), frame_of(after));
        let (b, a) = (before[fb].coords.clone(), after[fa].coords.clone());
        assert!(
            (a[0] - b[0]).abs() < 0.01
                && (a[1] - (b[1] + shift)).abs() < 0.01
                && (a[3] - (b[3] + shift)).abs() < 0.01
                && (a[2] - (b[2] - crate::ui::dialogs::WIPE_GLYPH_ROOM)).abs() < 0.01,
            "{label}: the Vault folder frame {a:?} is not {b:?} moved down and kept clear of the flame"
        );
        let fl = after
            .iter()
            .find(|d| d.text() == Some(flame))
            .unwrap_or_else(|| panic!("{label}: no flame"));
        let centre_y = f32::midpoint(a[1], a[3]);
        assert!(
            (f32::midpoint(fl.top(), fl.bottom()) - centre_y).abs() < 1.0 && fl.coords[0] > a[2],
            "{label}: the flame {:?} is not on the Vault folder row, right of {a:?}",
            fl.coords
        );
        after.remove(fa);
        after.retain(|d| d.text() != Some(flame));
        before.remove(fb);
        before.retain(|d| d.text() != Some(flame));
    }

    /// One line of [`frame_digest`], taken apart: its coordinates, so a shape
    /// can be compared one row pitch lower.
    #[cfg(not(target_os = "windows"))]
    struct Digest {
        line: String,
        /// `min.x, min.y, max.x, max.y` — or `min.x, min.y` for a random value.
        coords: Vec<f32>,
    }

    #[cfg(not(target_os = "windows"))]
    impl Digest {
        fn parse(line: &str) -> Self {
            let coords = line
                .split('|')
                .nth(2)
                .unwrap_or("")
                .split(',')
                .filter_map(|v| v.parse::<f32>().ok())
                .collect();
            Self {
                line: line.to_owned(),
                coords,
            }
        }
        fn top(&self) -> f32 {
            self.coords.get(1).copied().unwrap_or(f32::NAN)
        }
        fn bottom(&self) -> f32 {
            self.coords.get(3).copied().unwrap_or_else(|| self.top())
        }
        fn within(&self, r: Rect) -> bool {
            let (x0, y0) = (self.coords[0], self.coords[1]);
            let (x1, y1) = (
                self.coords.get(2).copied().unwrap_or(x0),
                self.coords.get(3).copied().unwrap_or(y0),
            );
            r.expand(0.5)
                .contains_rect(Rect::from_min_max(egui::pos2(x0, y0), egui::pos2(x1, y1)))
        }
        fn text(&self) -> Option<&str> {
            let mut parts = self.line.splitn(5, '|');
            (parts.nth(1) == Some("text"))
                .then(|| parts.nth(2))
                .flatten()
        }
        /// The same shape `dy` lower, as `frame_digest` would write it.
        fn shifted(&self, dy: f32) -> Self {
            let mut parts: Vec<String> = self.line.split('|').map(str::to_owned).collect();
            let coords: Vec<f32> = self
                .coords
                .iter()
                .enumerate()
                .map(|(i, v)| if i % 2 == 1 { v + dy } else { *v })
                .collect();
            if parts.len() > 2 {
                parts[2] = coords
                    .iter()
                    .map(|v| format!("{v:.2}"))
                    .collect::<Vec<_>>()
                    .join(",");
            }
            Self {
                line: parts.join("|"),
                coords,
            }
        }
    }
}
