//! Frame stability: every presented frame is drawn from one settled state.
//!
//! # The defect class this module closes
//!
//! egui is immediate-mode: a pass draws the whole screen top to bottom, and a
//! widget reports its click *while it is being drawn*. Whatever that click
//! changes — the open tab, the step, the page, the window on screen, the
//! selected note, the screen itself — can only be reflected by what is drawn
//! **after** it in the same pass. Everything drawn before it still shows the
//! old state. A pass like that is a frame made of two states at once: a tab
//! bar with the old tab marked over the new tab's body; a list whose old row
//! is highlighted beside an editor showing the new note; a top bar whose
//! trigger opened a window the pass had already finished not drawing. Before
//! this module, every one of those frames was presented, and the next frame
//! corrected it — which is what a blink is.
//!
//! Some of them were worse than mixed. The Info and Identity tab bars returned
//! from the body closure the moment a tab was clicked, so that frame was the
//! tab bar over an **empty body**; and a lock deferred part-way through the
//! main window returned before any panel was drawn, so that frame was the bare
//! background — the whole window blank.
//!
//! # The fix: a pass that changed the state is never presented
//!
//! [`settle_pass`] runs at the end of every pass of [`crate::app::App::show_current_screen`].
//! It compares the [`LayoutState`] the pass ended in with the one the previous
//! pass ended in. If they differ, the pass either changed the state while
//! drawing or was the first to draw a state some other code set, and in both
//! cases it is discarded with [`egui::Context::request_discard`]: egui drops its
//! output **before tessellation** and runs the pass again, at once, inside the
//! same frame. The second pass starts from the new state, draws all of it, and
//! is the one presented. Nothing of the first pass ever reaches the GPU.
//!
//! This is egui's own multi-pass mechanism, the one it uses for a `Grid`'s
//! first-appearance sizing pass, and it is not a skipped or hidden frame: no
//! frame is skipped, delayed or repainted. The frame that registers the click
//! is the frame that shows its result, complete. It is also what keeps the
//! two places that had to stop drawing safe: the lock path still returns
//! before any vault content is drawn, and the pass it returns from is
//! discarded and redrawn as the Locking (or Lock) screen, so the frame that
//! reaches the screen is a complete one with no vault content in it.
//!
//! [`MAX_PASSES`] is three, not egui's default two, so that a second pass that
//! itself settles one more consequence (the queued incoming note opening the
//! instant a window closes) is still re-run rather than presented.
//!
//! # What is in the state, and what is not
//!
//! [`LayoutState`] holds what decides *layout or content* anywhere on screen:
//! the screen, the dialog and its step, page and tab, the selected note and
//! edit mode, the search bar's shape, the status line and indicators, and the
//! two hint highlights. It deliberately leaves out what a pass draws in the
//! same pass that changes it — the text being typed, the countdown — because
//! a discard for those would buy nothing and cost a pass per keystroke. The
//! status line is held as a hash, so no second copy of its text is kept.
//!
//! # Determinism
//!
//! With the state unchanged, two passes draw identical shapes: nothing in the
//! UI is animated (`theme::ANIMATION_TIME` is zero — no fade-in of a window, a
//! popup or a scroll bar), every in-scope window is at a rectangle computed
//! from constants, and the status bar is one fixed height. The tests below
//! hold each of those properties to the frame.
//!
//! # A window, popup or menu appearing for the first time
//!
//! egui draws an `Area` it has never laid out **invisible** on that pass (its
//! sizing pass). [`settle_pass`] also re-runs a pass in which a layer above the
//! panels appears that the previous pass did not have — an `egui::Window`
//! dialog, the Exchange menu, a combo box's list — so it is drawn final on the
//! frame that first shows it. A step's first field taking focus does the same
//! (`ui::window::focus_first`).
//!
//! The tests below drive the application exactly as `eframe` does, through
//! `App::show_current_screen`, and they cover the interaction rules while a
//! window is open too (I1, I2): those are where a frame of the wrong state
//! would show.

use eframe::egui;

use crate::app::{ActiveDialog, App, AppScreen, HelpPage};

/// How many passes egui may run for one frame.
pub(crate) const MAX_PASSES: usize = 3;

/// Everything about the application's state that decides what a frame lays out.
///
/// Compared, never stored beyond the previous pass; see the module docs for what
/// is in it and why.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)] // independent flags, only ever compared whole
pub(crate) struct LayoutState {
    screen: AppScreen,
    dialog: ActiveDialog,
    step: usize,
    page: usize,
    help_page: HelpPage,
    identity_tab: u8,
    identity_initial_tab: Option<crate::app::IdentityTab>,
    vault_open: bool,
    notes: usize,
    selected_note: Option<[u8; 16]>,
    edit_mode: bool,
    edit_session: u32,
    search_visible: bool,
    search_content: bool,
    search_section: Option<crate::notes::model::Section>,
    sort_newest_first: bool,
    status: u64,
    indicator: u64,
    edit_hint: bool,
    close_hint: bool,
}

/// A hash of `text`, so a state can compare it without keeping a copy of it.
fn digest(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl LayoutState {
    /// The state `app` is in now.
    #[must_use]
    pub(crate) fn of(app: &App) -> Self {
        Self {
            screen: app.screen,
            dialog: app.active_dialog.clone(),
            step: app.dialog_step,
            page: app.dialog_page,
            help_page: app.help_page,
            identity_tab: app.identity_dialog_tab,
            identity_initial_tab: app.identity_initial_tab,
            vault_open: app.vault.is_some(),
            notes: app.vault.as_ref().map_or(0, |v| v.notes.len()),
            selected_note: app.selected_note_id,
            edit_mode: app.edit_mode,
            edit_session: app.edit_session_generation,
            search_visible: app.search_visible,
            search_content: app.search_content,
            search_section: app.search_section,
            sort_newest_first: app.note_sort_newest_first,
            status: digest(&app.status_message),
            indicator: digest(&app.indicator_text().unwrap_or_default()),
            edit_hint: app.edit_hint_active(),
            close_hint: app.close_hint_active(),
        }
    }
}

/// Ends a pass: if the state it ended in is not the state the previous pass
/// ended in, the pass is discarded and egui runs it again before anything is
/// presented. See the module docs.
pub(crate) fn settle_pass(ctx: &egui::Context, app: &mut App) {
    let now = LayoutState::of(app);
    if app.last_pass_state.as_ref() != Some(&now) {
        ctx.request_discard("the pass changed what the screen shows");
    }
    app.last_pass_state = Some(now);

    // A window, popup or menu egui lays out for the first time is drawn
    // **invisible** on that pass (its sizing pass) — every `egui::Window`
    // dialog, the Exchange menu, a combo box's list. A pass in which a layer
    // above the panels appears that the pass before did not have is re-run,
    // so the frame shows it final rather than one frame late.
    let layers: std::collections::HashSet<egui::LayerId> = ctx
        .memory(|m| m.areas().visible_layer_ids())
        .into_iter()
        .filter(|l| l.order != egui::Order::Background)
        .collect();
    let known = egui::Id::new("agamemlock_known_layers");
    let before =
        ctx.data(|d| d.get_temp::<std::sync::Arc<std::collections::HashSet<egui::LayerId>>>(known));
    if before.is_some_and(|before| layers.iter().any(|l| !before.contains(l))) {
        ctx.request_discard("a window or popup appeared for the first time");
    }
    ctx.data_mut(|d| d.insert_temp(known, std::sync::Arc::new(layers)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Pos2, Rect, Vec2};

    const WIN: Vec2 = Vec2::new(599.0, 414.0);

    /// A note body long enough to scroll the editor many times over.
    fn long_body(tag: &str) -> String {
        (0..120)
            .map(|i| format!("{tag} line {i:03}"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// An unlocked application on the main screen with two long notes, the
    /// first selected, and a contact list and identity for the Exchange windows.
    fn app(ctx: &egui::Context) -> App {
        let mut app = App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(1_700_000_000);
        vault
            .add_note([1u8; 16], "Alpha", &long_body("alpha"), 1_700_000_200)
            .unwrap();
        vault
            .add_note([2u8; 16], "Bravo", &long_body("bravo"), 1_700_000_100)
            .unwrap();
        for i in 0..3_u8 {
            let kp = crate::notes::model::IdentityKeypair::generate();
            vault.contacts.push(crate::notes::model::Contact {
                id: [i + 10; 16],
                name: format!("Contact{i:02}"),
                ed25519_public: kp.ed25519_public,
                x25519_public: kp.x25519_public,
                fingerprint_verified: false,
                added_at: 0,
            });
        }
        vault.identity = Some(crate::notes::model::IdentityKeypair::generate());
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app
    }

    /// The application, its context and a clock, driven exactly the way
    /// `eframe::App::ui` drives it: through `App::show_current_screen`.
    struct Rig {
        ctx: egui::Context,
        app: App,
        t: f64,
    }

    impl Rig {
        fn new() -> Self {
            let ctx = crate::app::test_context();
            let app = app(&ctx);
            Self { ctx, app, t: 1.0 }
        }

        /// One frame at the current time. The time does not move unless a test
        /// moves it, so a caret blink cannot make two frames differ.
        fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIN)),
                time: Some(self.t),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            crate::app::settled(self.ctx.run_ui(input, |ui| app.show_current_screen(ui)))
        }

        fn settle(&mut self) -> egui::FullOutput {
            let _ = self.frame(Vec::new());
            let _ = self.frame(Vec::new());
            self.frame(Vec::new())
        }

        /// A click at `pos`: the pointer arrives, presses, releases. Returns the
        /// frame that registered the click — the release.
        fn click(&mut self, pos: Pos2) -> egui::FullOutput {
            let button = |pressed| Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            let _ = self.frame(vec![Event::PointerMoved(pos)]);
            let _ = self.frame(vec![Event::PointerMoved(pos), button(true)]);
            self.frame(vec![button(false)])
        }

        fn key(&mut self, key: egui::Key, modifiers: egui::Modifiers) -> egui::FullOutput {
            self.frame(vec![Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            }])
        }
    }

    /// Every non-empty text a frame painted, with where.
    fn texts(out: &egui::FullOutput) -> Vec<(String, Rect)> {
        out.shapes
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

    fn painted(out: &egui::FullOutput, text: &str) -> bool {
        texts(out).iter().any(|(t, _)| t.contains(text))
    }

    fn rect_of(out: &egui::FullOutput, text: &str) -> Rect {
        texts(out)
            .into_iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("{text:?} was not painted"))
            .1
    }

    // ── Symptom (a): the tab switch ─────────────────────────────────────────

    /// The frame that registers a click on a help-row button in Settings
    /// draws that help page's whole content, in the same window. (This was the
    /// Info window's tab click, which used to draw the tab bar over an empty
    /// body.)
    #[test]
    fn a_help_row_click_draws_the_page_on_the_frame_of_the_click() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::Settings);
        let out = rig.settle();
        let button = rect_of(&out, HelpPage::Shortcuts.label());
        let out = rig.click(button.center());
        assert_eq!(rig.app.active_dialog, ActiveDialog::Help);
        assert_eq!(rig.app.help_page, HelpPage::Shortcuts);
        assert!(
            painted(&out, "Ctrl+Shift+B"),
            "the frame of the click did not draw the Shortcuts table: {:?}",
            texts(&out)
        );
        assert!(
            !painted(&out, "Notes used"),
            "the frame of the click still drew Settings"
        );
        assert_eq!(
            out.shapes,
            rig.frame(Vec::new()).shapes,
            "a correction frame followed"
        );
    }

    /// The same for Identity & Contacts.
    #[test]
    fn an_identity_tab_click_draws_the_new_tab_on_the_frame_of_the_click() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::IdentityDialog);
        let out = rig.settle();
        let tab = rect_of(&out, crate::app::IdentityTab::Contacts.label());
        let out = rig.click(tab.center());
        assert!(
            painted(&out, "Contact00"),
            "the frame of the click did not draw the contact list: {:?}",
            texts(&out)
        );
        assert_eq!(
            out.shapes,
            rig.frame(Vec::new()).shapes,
            "a correction frame followed"
        );
    }

    // ── Symptom (b): the note switch ────────────────────────────────────────

    /// The editor's text — one galley for the whole note — and where it is.
    fn first_editor_row(out: &egui::FullOutput) -> (String, Rect) {
        let left = crate::ui::main_window::LEFT_PANEL_OUTER_W;
        texts(out)
            .into_iter()
            .filter(|(t, r)| t.contains(" line ") && r.left() > left)
            .min_by(|a, b| a.1.top().total_cmp(&b.1.top()))
            .expect("the editor painted no text")
    }

    /// A newly selected note is drawn at its top, on the frame of the click, and
    /// the frame after it is identical — no correction frame. The editor's
    /// scroll offset used to carry over from the note before.
    #[test]
    fn a_note_switch_shows_the_new_note_at_its_top_on_the_frame_of_the_click() {
        let mut rig = Rig::new();
        let out = rig.settle();
        let (_, top_row) = first_editor_row(&out);
        // Scroll Alpha well down.
        let over_editor = Pos2::new(380.0, 200.0);
        for _ in 0..10 {
            let _ = rig.frame(vec![
                Event::PointerMoved(over_editor),
                Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, -120.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: egui::Modifiers::default(),
                },
            ]);
            rig.t += 0.5;
        }
        let out = rig.settle();
        let (_, scrolled) = first_editor_row(&out);
        assert!(
            scrolled.top() < top_row.top() - 100.0,
            "the editor never scrolled"
        );

        let bravo = rect_of(&out, "Bravo");
        let out = rig.click(bravo.center());
        assert_eq!(rig.app.selected_note_id, Some([2u8; 16]));
        let (text, row) = first_editor_row(&out);
        assert!(
            text.starts_with("bravo line 000"),
            "the new note's first frame did not start at its top: {text:?}"
        );
        assert!(
            (row.top() - top_row.top()).abs() < 0.5,
            "{row:?} vs {top_row:?}"
        );
        assert_eq!(
            out.shapes,
            rig.frame(Vec::new()).shapes,
            "a correction frame followed"
        );
    }

    // ── Symptom (c) and the lock: no blank frame ────────────────────────────

    /// A lock deferred behind a running job is drawn as the Locking screen on
    /// the frame of the keystroke: never a blank window, and never a vault row.
    #[test]
    fn a_deferred_lock_never_presents_a_blank_frame() {
        let mut rig = Rig::new();
        let _ = rig.settle();
        let (_tx, rx) = std::sync::mpsc::channel();
        rig.app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Backup,
            rx,
        ));
        let out = rig.key(egui::Key::L, egui::Modifiers::CTRL);
        assert_eq!(rig.app.screen, AppScreen::Locking);
        assert!(
            painted(&out, crate::ui::lock_screen::locking_title()),
            "the frame of the lock was not the Locking screen: {:?}",
            texts(&out)
        );
        assert!(
            !painted(&out, "alpha line"),
            "vault content was drawn after the lock"
        );
        assert!(
            !painted(&out, "Alpha"),
            "a note title was drawn after the lock"
        );
        rig.app.pending = None;
    }

    /// A lock with nothing running goes straight to the lock screen, on the frame
    /// of the keystroke, with no frame of an emptied main window between.
    #[test]
    fn an_immediate_lock_draws_the_lock_screen_on_the_frame_of_the_keystroke() {
        let mut rig = Rig::new();
        let _ = rig.settle();
        let out = rig.key(egui::Key::L, egui::Modifiers::CTRL);
        assert_eq!(rig.app.screen, AppScreen::Lock);
        // The lock screen is sign-in or create, depending on whether a vault is
        // on disk in the shared test directory; neither is the main window.
        assert!(
            !painted(&out, "Select a note") && !painted(&out, "Exchange"),
            "an emptied main window was presented: {:?}",
            texts(&out)
        );
        assert!(
            !painted(&out, "Alpha"),
            "a note title was drawn after the lock"
        );
        assert!(!texts(&out).is_empty(), "the frame of the lock was blank");
    }

    // ── Windows: open, replace, step ────────────────────────────────────────

    /// A window opened from the top bar is complete on the frame of the click.
    #[test]
    fn a_window_opened_from_the_top_bar_is_complete_on_the_frame_of_the_click() {
        let mut rig = Rig::new();
        let out = rig.settle();
        let trigger = rect_of(&out, "Settings");
        let out = rig.click(trigger.center());
        assert_eq!(rig.app.active_dialog, ActiveDialog::Settings);
        assert!(painted(&out, "Master Password"), "{:?}", texts(&out));
        assert_eq!(
            out.shapes,
            rig.frame(Vec::new()).shapes,
            "a correction frame followed"
        );
    }

    /// A step's forward button shows the next step on the frame of the click.
    #[test]
    fn next_shows_the_next_step_on_the_frame_of_the_click() {
        let mut rig = Rig::new();
        rig.app.opened_from_settings = true;
        rig.app.open_dialog(ActiveDialog::EnableTpm);
        let out = rig.settle();
        let next = rect_of(&out, crate::i18n::t().next_label);
        let out = rig.click(next.center());
        assert_eq!(rig.app.dialog_step, 1);
        assert!(
            painted(&out, "Step 2 of"),
            "the frame of the click still showed step 1: {:?}",
            texts(&out)
        );
        assert_eq!(
            out.shapes,
            rig.frame(Vec::new()).shapes,
            "a correction frame followed"
        );
    }

    /// Nothing in the interface animates: a window, a popup or a scroll bar is
    /// drawn final on its first frame, not faded in over the next several.
    #[test]
    fn nothing_is_animated() {
        let ctx = egui::Context::default();
        let _ = App::with_context(&ctx, None);
        assert!(
            ctx.global_style().animation_time.abs() < f32::EPSILON,
            "animation_time is {}",
            ctx.global_style().animation_time
        );
        assert_eq!(ctx.options(|o| o.max_passes.get()), MAX_PASSES);
    }

    // ── Status bar ──────────────────────────────────────────────────────────

    /// Every shape above the status bar.
    fn above_status_bar(out: &egui::FullOutput) -> Vec<egui::epaint::ClippedShape> {
        let top = WIN.y - crate::ui::main_window::STATUS_BAR_OUTER_H;
        out.shapes
            .iter()
            .filter(|c| c.shape.visual_bounding_rect().bottom() <= top + 0.5)
            .cloned()
            .collect()
    }

    /// No status message, indicator or countdown change moves or resizes
    /// anything outside the status bar's own row.
    #[test]
    fn status_changes_move_nothing_outside_the_status_bar() {
        let mut rig = Rig::new();
        let quiet = above_status_bar(&rig.settle());
        rig.app.set_status("Saved");
        assert_eq!(
            above_status_bar(&rig.settle()),
            quiet,
            "a short message moved the layout"
        );
        rig.app.set_status_for(
            "A security notice long enough to wrap onto a second line of the status bar, and a \
             third.",
            crate::app::SECURITY_NOTICE_SECS,
        );
        assert_eq!(
            above_status_bar(&rig.settle()),
            quiet,
            "a notice moved the layout"
        );
        rig.app.status_message.clear();
        for _ in 0..crate::security::screenshot::FRAMES_BEFORE_WARNING {
            rig.app.note_capture_exclusion(false);
        }
        assert!(rig.app.indicator_text().is_some());
        let with_indicator = above_status_bar(&rig.settle());
        assert_eq!(with_indicator, quiet, "an indicator moved the layout");
        // The countdown ticking: a frame a minute later.
        rig.app.note_capture_exclusion(true);
        rig.app.status_message.clear();
        rig.t += 60.0;
        assert_eq!(
            above_status_bar(&rig.settle()),
            quiet,
            "the countdown moved the layout"
        );
    }

    // ── Determinism ─────────────────────────────────────────────────────────

    /// Every screen and window: with the state unchanged, consecutive frames
    /// are identical, and the frame that first draws a state is already the
    /// final one.
    #[test]
    fn an_unchanged_state_draws_identical_frames_on_every_screen() {
        type Setup = fn(&mut App);
        let screens: &[(&str, Setup)] = &[
            ("main", |_| {}),
            ("main, no note", |a| a.selected_note_id = None),
            ("main, editing", |a| {
                a.edit_mode = true;
            }),
            ("main, search", |a| a.search_visible = true),
            ("lock", |a| {
                a.lock();
            }),
            ("locking", |a| a.screen = AppScreen::Locking),
            ("settings", |a| a.open_dialog(ActiveDialog::Settings)),
            ("help", |a| a.open_dialog(ActiveDialog::Help)),
            ("identity", |a| a.open_dialog(ActiveDialog::IdentityDialog)),
            ("tag names", |a| a.open_dialog(ActiveDialog::SectionNames)),
            ("change password", |a| {
                a.open_dialog(ActiveDialog::ChangePassword);
            }),
            ("enable tpm", |a| a.open_dialog(ActiveDialog::EnableTpm)),
            // REL-04.
            ("block screen capture", |a| {
                a.open_dialog(ActiveDialog::EnableCapture);
            }),
            ("allow screen capture", |a| {
                a.open_dialog(ActiveDialog::DisableCapture);
            }),
            ("wipe", |a| a.open_dialog(ActiveDialog::WipeConfirm)),
        ];
        for (label, setup) in screens {
            let mut rig = Rig::new();
            let _ = rig.settle();
            setup(&mut rig.app);
            // The first frame that draws the new state…
            let first = rig.frame(Vec::new());
            // …is the final one: N more frames change nothing.
            for n in 0..5 {
                let next = rig.frame(Vec::new());
                assert!(
                    first.shapes == next.shapes,
                    "{label}: frame {} differs from the first frame of the state",
                    n + 2
                );
            }
        }
    }

    /// Losing and regaining the window's focus — alt-tab, a click on another
    /// window, a restore from the taskbar — draws exactly the frame that was on
    /// screen before.
    #[test]
    fn a_focus_change_draws_the_same_frame() {
        for window in [ActiveDialog::None, ActiveDialog::Settings] {
            let mut rig = Rig::new();
            rig.app.open_dialog(window.clone());
            let before = rig.settle();
            let away = rig.frame(vec![Event::WindowFocused(false)]);
            assert_eq!(away.shapes, before.shapes, "{window:?}: focus lost");
            let back = rig.frame(vec![Event::WindowFocused(true)]);
            assert_eq!(back.shapes, before.shapes, "{window:?}: focus regained");
        }
    }

    /// Hovering a control repaints that control and nothing else.
    #[test]
    fn a_hover_changes_nothing_outside_the_hovered_control() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::Settings);
        let rest = rig.settle();
        let row = rect_of(&rest, "Master Password");
        let hovered = rig.frame(vec![Event::PointerMoved(row.center())]);
        let band = Rect::from_min_max(
            Pos2::new(0.0, row.top() - 6.0),
            Pos2::new(WIN.x, row.bottom() + 6.0),
        );
        let outside = |out: &egui::FullOutput| -> Vec<egui::epaint::ClippedShape> {
            out.shapes
                .iter()
                .filter(|c| !band.intersects(c.shape.visual_bounding_rect()))
                .cloned()
                .collect()
        };
        assert_eq!(outside(&hovered), outside(&rest));
    }

    // ── I1: feedback on what is blocked behind a window ─────────────────────

    /// Whether the open window's `✕` is drawn lit: the gold ring of the
    /// `[Edit]` hint on the `✕`'s own square.
    fn cross_lit(out: &egui::FullOutput, window: Rect) -> Vec<Rect> {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Rect(r)
                    if r.stroke.color == crate::ui::theme::GOLD
                        && (r.stroke.width - crate::ui::note_list::HINT_STROKE).abs() < 0.01
                        && window.contains_rect(r.rect)
                        && r.rect.top() < window.top() + 30.0
                        && r.rect.left() > window.right() - 30.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect()
    }

    /// The status bar and the `✕` aside, a refusal changes nothing on screen.
    fn outside(out: &egui::FullOutput, cross: Rect) -> Vec<egui::epaint::ClippedShape> {
        let bar_top = WIN.y - crate::ui::main_window::STATUS_BAR_OUTER_H;
        out.shapes
            .iter()
            .filter(|c| {
                let r = c.shape.visual_bounding_rect();
                r.bottom() <= bar_top + 0.5 && !cross.expand(2.0).intersects(r)
            })
            .cloned()
            .collect()
    }

    /// I1: every control and every shortcut blocked behind a window answers
    /// the same way — "Close this window first." and the `✕` lit in gold — and
    /// nothing else on screen moves or changes.
    #[test]
    fn everything_blocked_behind_a_window_says_close_it_first_and_lights_the_cross() {
        type Act = Box<dyn Fn(&mut Rig, &egui::FullOutput)>;
        // The note list's header. The note's own title bar — Edit, the
        // delete glyph, its title — is not drawn behind a window at all (D1),
        // so there is nothing there to refuse.
        let click = |text: &'static str| -> Act {
            Box::new(move |rig, out| {
                let at = texts(out)
                    .into_iter()
                    .find(|(t, _)| t == text)
                    .unwrap_or_else(|| panic!("{text:?} is not painted"))
                    .1;
                let _ = rig.click(at.center());
            })
        };
        let mut cases: Vec<(String, Act)> = ["+", "\u{1F50D}", "\u{21C5}"]
            .into_iter()
            .map(|t| (format!("click {t}"), click(t)))
            .collect();
        cases.push((
            "the search box".into(),
            Box::new(|rig, _| {
                let bar = Rect::from_min_size(Pos2::new(10.0, 60.0), Vec2::new(120.0, 16.0));
                let _ = rig.click(bar.center());
            }),
        ));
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
            (egui::Key::Q, ctrl),
        ] {
            cases.push((
                format!("{mods:?}+{key:?}"),
                Box::new(move |rig, _| {
                    let _ = rig.key(key, mods);
                }),
            ));
        }
        for (label, act) in cases {
            let mut rig = Rig::new();
            rig.app.search_visible = label == "the search box";
            rig.app.open_dialog(ActiveDialog::Settings);
            let before = rig.settle();
            let window = crate::app::window_rect(&rig.ctx, "Settings").unwrap();
            assert!(cross_lit(&before, window).is_empty(), "{label}: lit before");
            act(&mut rig, &before);
            assert_eq!(
                rig.app.active_dialog,
                ActiveDialog::Settings,
                "{label}: acted"
            );
            assert_eq!(
                rig.app.status_message,
                crate::i18n::t().close_window_first,
                "{label}: no status"
            );
            assert!(rig.app.close_hint_active(), "{label}: the ✕ is not lit");
            let rig_pointer_away = rig.frame(vec![Event::PointerGone]);
            let lit = cross_lit(&rig_pointer_away, window);
            assert_eq!(lit.len(), 1, "{label}: {} rings", lit.len());
            let rest_before = outside(&rig.frame(vec![Event::PointerGone]), lit[0]);
            assert_eq!(
                outside(&rig_pointer_away, lit[0]),
                rest_before,
                "{label}: something else changed"
            );
            let mut quiet = Rig::new();
            quiet.app.search_visible = label == "the search box";
            quiet.app.open_dialog(ActiveDialog::Settings);
            let _ = quiet.settle();
            let quiet = quiet.frame(vec![Event::PointerGone]);
            assert_eq!(
                outside(&rig_pointer_away, lit[0]),
                outside(&quiet, lit[0]),
                "{label}: the refusal moved or changed something besides the ✕"
            );
        }
    }

    /// I1: a second refusal restarts the highlight; two never stack. It goes
    /// out after the `[Edit]` hint's time, with one frame asked for then.
    #[test]
    fn a_repeated_refusal_restarts_the_highlight_and_never_stacks() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::Settings);
        let _ = rig.settle();
        rig.app.refuse_behind_window();
        let first = rig.app.close_hint_until.unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        rig.app.refuse_behind_window();
        let second = rig.app.close_hint_until.unwrap();
        assert!(second > first, "the second refusal did not restart it");
        let out = rig.frame(Vec::new());
        let window = crate::app::window_rect(&rig.ctx, "Settings").unwrap();
        assert_eq!(cross_lit(&out, window).len(), 1);
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(
            delay <= crate::app::App::EDIT_HINT && delay > std::time::Duration::from_millis(400),
            "{delay:?}"
        );
        rig.app.close_hint_until = Some(std::time::Instant::now());
        let out = rig.frame(Vec::new());
        assert!(
            cross_lit(&out, window).is_empty(),
            "the highlight outlived its time"
        );
    }

    // ── I2: everything else works with a window open ────────────────────────

    /// The Exchange menu item `item`, clicked through the dropdown — the last
    /// text of that name painted, since the menu is drawn above everything (an
    /// open window can carry the same word).
    fn exchange(rig: &mut Rig, item: &str) -> egui::FullOutput {
        let out = rig.settle();
        let _ = rig.click(rect_of(&out, "Exchange").center());
        let out = rig.settle();
        let at = texts(&out)
            .into_iter()
            .rfind(|(t, _)| t == item)
            .unwrap_or_else(|| panic!("{item} was not painted"))
            .1;
        rig.click(at.center())
    }

    /// I2: Exchange → Send with Settings open closes Settings with its cleanup
    /// and opens Send Note for the selected note, on the frame of the
    /// click.
    #[test]
    fn exchange_send_replaces_an_open_window_with_send_note() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::Settings);
        rig.app.leftover_files = Some(vec!["vault-safety-1.agamemlock".into()]);
        rig.app.delete_leftovers_confirmed = true;
        let out = exchange(&mut rig, "Send");
        assert_eq!(rig.app.active_dialog, ActiveDialog::SecureSend);
        assert!(rig.app.leftover_files.is_none() && !rig.app.delete_leftovers_confirmed);
        assert!(painted(&out, "Send Note"), "{:?}", texts(&out));
        assert!(painted(&out, "Alpha"), "not for the selected note");
    }

    /// I2: My Identity, Contacts and Add Contact each replace the open window.
    #[test]
    fn the_exchange_items_replace_an_open_window() {
        for (item, tab) in [
            ("My Identity", crate::app::IdentityTab::MyIdentity),
            ("Contacts", crate::app::IdentityTab::Contacts),
            ("Add Contact", crate::app::IdentityTab::AddContact),
        ] {
            let mut rig = Rig::new();
            rig.app.open_dialog(ActiveDialog::Help);
            let out = exchange(&mut rig, item);
            assert_eq!(
                rig.app.active_dialog,
                ActiveDialog::IdentityDialog,
                "{item}"
            );
            assert_eq!(rig.app.identity_dialog_tab, tab.index(), "{item}");
            assert!(painted(&out, crate::i18n::t().identity_title), "{item}");
        }
    }

    /// I2: a different top-bar trigger replaces the window; its own closes it.
    #[test]
    fn the_top_bar_triggers_replace_or_close_the_window() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::IdentityDialog);
        let out = rig.settle();
        let out = rig.click(rect_of(&out, "Settings").center());
        assert_eq!(rig.app.active_dialog, ActiveDialog::Settings);
        assert!(
            painted(&out, "Notes used"),
            "Settings is not drawn on the frame of the click"
        );
        let out = rig.click(rect_of(&out, "Settings").center());
        assert_eq!(rig.app.active_dialog, ActiveDialog::None);
        assert!(!painted(&out, "Notes used"));
    }

    /// I2: the note list scrolls and selects with a window open; over unsaved
    /// edits a pick closes the window like `✕` and asks, and the window does
    /// not come back.
    #[test]
    fn the_note_list_works_with_a_window_open() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::Settings);
        let out = rig.settle();
        let _ = rig.click(rect_of(&out, "Bravo").center());
        assert_eq!(rig.app.selected_note_id, Some([2u8; 16]));
        assert_eq!(
            rig.app.active_dialog,
            ActiveDialog::Settings,
            "a clean pick closed it"
        );

        rig.app.close_dialog();
        crate::ui::main_window::cmd_edit(&mut rig.app);
        rig.app.edit_buffer.push_str(" unsaved");
        rig.app.open_dialog(ActiveDialog::Settings);
        let out = rig.settle();
        let out = rig.click(rect_of(&out, "Alpha").center());
        assert!(
            matches!(
                rig.app.active_dialog,
                ActiveDialog::UnsavedChangesConfirm { .. }
            ),
            "{:?}",
            rig.app.active_dialog
        );
        assert!(
            painted(&out, "Unsaved Changes"),
            "not asked on the frame of the click"
        );
        let _ = rig.key(egui::Key::Escape, egui::Modifiers::NONE);
        let _ = rig.settle();
        assert_eq!(
            rig.app.active_dialog,
            ActiveDialog::None,
            "the window came back"
        );
    }

    /// I2: `Ctrl+L`, the padlock and the auto-lock each close the window, and
    /// nothing reopens after the next unlock.
    #[test]
    fn every_lock_closes_the_window_and_nothing_reopens() {
        for how in ["ctrl+l", "padlock", "auto-lock"] {
            let mut rig = Rig::new();
            rig.app.open_dialog(ActiveDialog::Settings);
            let out = rig.settle();
            match how {
                "ctrl+l" => {
                    let _ = rig.key(egui::Key::L, egui::Modifiers::CTRL);
                }
                "padlock" => {
                    let _ = rig.click(rect_of(&out, crate::ui::main_window::LOCK_GLYPH).center());
                }
                _ => {
                    rig.app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();
                    assert!(rig.app.lock_if_countdown_elapsed());
                }
            }
            assert_eq!(rig.app.screen, AppScreen::Lock, "{how}");
            assert_eq!(rig.app.active_dialog, ActiveDialog::None, "{how}");
            // An unlock puts the main screen back with nothing open.
            rig.app = app(&rig.ctx);
            let out = rig.settle();
            assert_eq!(rig.app.active_dialog, ActiveDialog::None, "{how}");
            assert!(
                !painted(&out, "Master Password"),
                "{how}: the window came back"
            );
        }
    }

    /// I2: the application's own close button quits with a window open — at
    /// once with nothing unsaved, behind its usual confirmation otherwise.
    #[test]
    fn quit_works_with_a_window_open() {
        for unsaved in [false, true] {
            let mut rig = Rig::new();
            if unsaved {
                crate::ui::main_window::cmd_edit(&mut rig.app);
                rig.app.edit_buffer.push_str(" unsaved");
            }
            rig.app.open_dialog(ActiveDialog::Settings);
            let _ = rig.settle();
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIN)),
                time: Some(rig.t),
                ..Default::default()
            };
            input
                .viewports
                .entry(egui::ViewportId::ROOT)
                .or_default()
                .events
                .push(egui::ViewportEvent::Close);
            let app = &mut rig.app;
            let out = crate::app::settled(rig.ctx.run_ui(input, |ui| {
                crate::ui::main_window::handle_close_requested(ui.ctx(), app);
                app.show_current_screen(ui);
            }));
            let cancelled = out.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::CancelClose);
            assert_eq!(cancelled, unsaved, "unsaved={unsaved}");
            if unsaved {
                assert!(rig.app.status_message.contains("Ctrl+Q again"));
            }
        }
    }

    /// I2: a copy inside a window goes through egui's copy channel, and the
    /// status line it writes moves nothing.
    #[test]
    fn a_copy_inside_a_window_uses_the_copy_channel_and_moves_nothing() {
        let mut rig = Rig::new();
        rig.app.vault_folder = Some(r"C:\Users\somebody\AgamemLock\".to_owned());
        rig.app.open_dialog(ActiveDialog::Settings);
        let before = rig.settle();
        let copy = rect_of(&before, crate::i18n::t().vault_folder_label);
        let out = rig.click(copy.center());
        assert_eq!(
            crate::app::copied_text_of(&out.platform_output),
            r"C:\Users\somebody\AgamemLock\"
        );
        assert!(!rig.app.status_message.is_empty(), "no status line");
        // Two frames: egui keeps the pointer's interaction position for the
        // frame `PointerGone` arrives on, so the button is still hovered —
        // and its tooltip still up — until the next.
        let _ = rig.frame(vec![Event::PointerGone]);
        let away = rig.frame(Vec::new());
        let quiet = {
            let mut q = Rig::new();
            q.app.vault_folder = rig.app.vault_folder.clone();
            q.app.open_dialog(ActiveDialog::Settings);
            let _ = q.settle();
            q.frame(vec![Event::PointerGone])
        };
        // The clicked button keeps the keyboard focus a click gives it, and
        // draws itself that way; nothing else may differ, and nothing moves.
        let not_the_button = |out: &egui::FullOutput| -> Vec<egui::epaint::ClippedShape> {
            above_status_bar(out)
                .into_iter()
                .filter(|c| {
                    // The button is wider than its label.
                    !copy
                        .expand2(Vec2::new(24.0, 4.0))
                        .contains_rect(c.shape.visual_bounding_rect())
                })
                .collect()
        };
        assert_eq!(
            not_the_button(&away),
            not_the_button(&quiet),
            "the copy moved something"
        );
    }

    /// I2: an incoming secure note waits for the window and appears on the
    /// frame the window closes.
    #[test]
    fn an_incoming_note_waits_for_the_window_to_close() {
        let mut rig = Rig::new();
        rig.app.open_dialog(ActiveDialog::Settings);
        rig.app.offer_incoming_note();
        let _ = rig.settle();
        assert_eq!(rig.app.active_dialog, ActiveDialog::Settings);
        assert!(rig.app.incoming_note_waiting);
        let _ = rig.key(egui::Key::Escape, egui::Modifiers::NONE);
        assert!(
            !rig.app.incoming_note_waiting,
            "it did not appear when the window closed"
        );
    }

    /// I2: while the window's own job runs, `✕`, Escape and a top-bar trigger
    /// are refused with "Wait until … finishes." and the `✕` lit.
    #[test]
    fn a_busy_window_refuses_to_close_and_lights_the_cross() {
        for how in ["escape", "cross", "trigger"] {
            let mut rig = Rig::new();
            rig.app.opened_from_settings = true;
            rig.app.open_dialog(ActiveDialog::ChangePassword);
            let (_tx, rx) = std::sync::mpsc::channel();
            rig.app.pending = Some(crate::jobs::Pending::for_test(
                crate::jobs::Kind::ChangePassword,
                rx,
            ));
            let out = rig.settle();
            let window =
                crate::app::window_rect(&rig.ctx, crate::i18n::t().change_password_title).unwrap();
            match how {
                "escape" => {
                    let _ = rig.key(egui::Key::Escape, egui::Modifiers::NONE);
                }
                "cross" => {
                    let x = Pos2::new(window.right() - 14.0, window.top() + 13.0);
                    let _ = rig.click(x);
                }
                _ => {
                    let _ = rig.click(rect_of(&out, "Settings").center());
                }
            }
            assert_eq!(rig.app.active_dialog, ActiveDialog::ChangePassword, "{how}");
            assert_eq!(
                rig.app.status_message,
                crate::ui::window::wait_hint(crate::jobs::Kind::ChangePassword),
                "{how}"
            );
            assert!(rig.app.close_hint_active(), "{how}: the ✕ is not lit");
            let out = rig.frame(vec![Event::PointerGone]);
            assert_eq!(cross_lit(&out, window).len(), 1, "{how}");
            rig.app.pending = None;
        }
    }

    // ── Repaint scheduling ──────────────────────────────────────────────────

    /// The repaint the screens themselves ask for: none, on an idle main window
    /// with no message and no window. (The once-a-second countdown tick is
    /// asked for by `App::logic`, at label granularity.)
    #[test]
    fn an_idle_main_window_asks_for_no_repaint() {
        let mut rig = Rig::new();
        let _ = rig.settle();
        let out = rig.frame(Vec::new());
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert_eq!(
            delay,
            std::time::Duration::MAX,
            "an idle frame asked for {delay:?}"
        );
    }

    /// How many frames egui asks for at once after `out`, until it asks for
    /// none: each is a frame the integration presents.
    fn frames_until_idle(rig: &mut Rig, out: &egui::FullOutput) -> usize {
        let at_once = |o: &egui::FullOutput| {
            o.viewport_output[&egui::ViewportId::ROOT]
                .repaint_delay
                .is_zero()
        };
        let mut n = 0;
        let mut again = at_once(out);
        while again {
            n += 1;
            assert!(n < 10, "egui never went idle");
            again = at_once(&rig.frame(Vec::new()));
        }
        n
    }

    /// Smoothness (UI pass 3): a switch is presented once. Opening a window,
    /// switching to another and closing it ask for no frame after their own —
    /// they used to ask for one each (a new layer per title). A note switch
    /// for no more than the same click on the row already selected: egui
    /// follows every input event with frames of its own
    /// (`InputState::wants_repaint_after`), and the switch adds none to them.
    /// (It asks for one fewer: its re-run pass uses up the first.)
    #[test]
    fn a_switch_is_followed_by_no_extra_frame() {
        let mut rig = Rig::new();
        let out = rig.settle();
        for (name, change) in [
            ("open", ActiveDialog::Settings),
            ("switch", ActiveDialog::ChangePassword),
            ("switch", ActiveDialog::IdentityDialog),
            ("switch", ActiveDialog::Settings),
            ("close", ActiveDialog::None),
        ] {
            if change == ActiveDialog::None {
                rig.app.close_dialog();
            } else {
                rig.app.open_dialog(change);
            }
            let out = rig.frame(Vec::new());
            assert_eq!(frames_until_idle(&mut rig, &out), 0, "{name}");
            let _ = rig.settle();
        }
        let row = |title: &str| {
            texts(&out)
                .into_iter()
                .find(|(t, r)| t == title && r.center().x < 150.0)
                .unwrap()
                .1
                .center()
        };
        let (alpha, bravo) = (row("Alpha"), row("Bravo"));
        let (selected, other) = if rig.app.selected_note_id == Some([1u8; 16]) {
            (alpha, bravo)
        } else {
            (bravo, alpha)
        };
        let noop = rig.click(selected);
        let baseline = frames_until_idle(&mut rig, &noop);
        assert!(baseline > 0, "the control click asked for nothing");
        let _ = rig.settle();
        for target in [other, selected, other] {
            let before = rig.app.selected_note_id;
            let out = rig.click(target);
            assert_ne!(rig.app.selected_note_id, before, "the click did not switch");
            let after = frames_until_idle(&mut rig, &out);
            assert!(
                after <= baseline,
                "{after} frames after a switch, {baseline} after a no-op"
            );
            let _ = rig.settle();
        }
    }

    /// The auto-lock countdown asks for a frame exactly when its label changes:
    /// a moment earlier it would still read the same, and at the moment asked
    /// for it reads differently. Once a minute, then once a second.
    #[test]
    fn the_countdown_asks_for_a_frame_only_when_its_label_changes() {
        use crate::ui::main_window::{countdown_label, countdown_label_changes_in};
        use std::time::Duration;
        for ms in (0..(16 * 60 * 1000)).step_by(997) {
            let remaining = Duration::from_millis(ms);
            let label = countdown_label(remaining).map(|l| l.0);
            let wait = countdown_label_changes_in(remaining);
            let early = remaining.saturating_sub(wait.saturating_sub(Duration::from_millis(10)));
            assert_eq!(
                countdown_label(early).map(|l| l.0),
                label,
                "{ms} ms: the label changed before the frame asked for"
            );
            if label.is_none() {
                // The last second shows no label: the one frame asked for is
                // the deadline itself, where the lock fires.
                assert!(
                    wait >= remaining,
                    "{ms} ms: {wait:?} is before the deadline"
                );
            } else {
                assert_ne!(
                    countdown_label(remaining.saturating_sub(wait)).map(|l| l.0),
                    label,
                    "{ms} ms: the frame asked for {wait:?} on finds the label unchanged"
                );
            }
            assert!(wait <= Duration::from_secs(61), "{ms} ms: {wait:?}");
        }
    }

    /// A status message asks for exactly one frame, when it is due to go.
    #[test]
    fn a_status_message_asks_for_one_frame_at_its_expiry() {
        let mut rig = Rig::new();
        let _ = rig.settle();
        rig.app.set_status("Saved");
        let out = rig.frame(Vec::new());
        let delay = out.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        assert!(
            delay > std::time::Duration::from_millis(1500)
                && delay <= std::time::Duration::from_secs(2),
            "{delay:?}"
        );
    }

    // ── Smoothness measurement (UI pass 3) ────────────────────────────────────

    /// A 9,999-character note body: words and line breaks, the shape a real
    /// long note has.
    fn full_body(tag: &str) -> String {
        let mut s = String::new();
        let mut i = 0;
        while s.chars().count() < crate::notes::model::MAX_CONTENT_LEN {
            if i % 12 == 11 {
                s.push('\n');
            } else if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(tag);
            let _ = std::fmt::Write::write_fmt(&mut s, format_args!("{i:04}"));
            i += 1;
        }
        s.chars()
            .take(crate::notes::model::MAX_CONTENT_LEN)
            .collect()
    }

    /// One frame of `rig` with `events`, timed: the CPU the UI thread spends
    /// on it in the integration's order — every pass of `run_ui`, then
    /// tessellation. Returns (passes, microseconds, repaint requested at once).
    fn timed_frame(rig: &mut Rig, events: Vec<Event>) -> (u64, u128, bool) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WIN)),
            time: Some(rig.t),
            events,
            ..Default::default()
        };
        let before = rig.ctx.cumulative_pass_nr();
        let start = std::time::Instant::now();
        let app = &mut rig.app;
        let out = rig.ctx.run_ui(input, |ui| app.show_current_screen(ui));
        let ppp = out.pixels_per_point;
        let shapes = out.shapes.clone();
        let _ = rig.ctx.tessellate(shapes, ppp);
        let us = start.elapsed().as_micros();
        let passes = rig.ctx.cumulative_pass_nr() - before;
        let again = out
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|v| v.repaint_delay.is_zero());
        let _ = crate::app::settled(out);
        (passes, us, again)
    }

    fn timed_click(rig: &mut Rig, pos: Pos2) -> (u64, u128, bool) {
        let button = |pressed| Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = rig.frame(vec![Event::PointerMoved(pos)]);
        let _ = rig.frame(vec![Event::PointerMoved(pos), button(true)]);
        timed_frame(rig, vec![button(false)])
    }

    fn median(mut v: Vec<u128>) -> u128 {
        v.sort_unstable();
        v[v.len() / 2]
    }

    /// Prints the switch-frame figures the PR reports: passes, CPU time
    /// (median of 15) and whether the frame asked to be followed by another at
    /// once. Run in release: `cargo test --release --frozen --bin agamemlock
    /// -- --ignored --nocapture switch_frame_timings`.
    #[test]
    #[ignore = "a measurement, not a check: prints timings"]
    fn switch_frame_timings() {
        let mut rig = Rig::new();
        if let Some(v) = rig.app.vault.as_mut() {
            for n in &mut v.notes {
                let tag = if n.id == [1u8; 16] { "alpha" } else { "bravo" };
                n.content = full_body(tag);
            }
        }
        let out = rig.settle();
        // The two note rows, left of the divider.
        let row = |out: &egui::FullOutput, title: &str| {
            texts(out)
                .into_iter()
                .find(|(t, r)| t == title && r.center().x < 150.0)
                .unwrap()
                .1
                .center()
        };
        let alpha = row(&out, "Alpha");
        let bravo = row(&out, "Bravo");
        let report = |name: &str, samples: Vec<(u64, u128, bool)>| {
            let passes: Vec<u64> = samples.iter().map(|s| s.0).collect();
            let again = samples.iter().filter(|s| s.2).count();
            let t = median(samples.iter().map(|s| s.1).collect());
            println!(
                "TIMING {name:<28} passes {:?} median {:>6} us  immediate-repaint {again}/{}",
                passes
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>(),
                t,
                samples.len()
            );
        };
        // Steady state: nothing changes.
        let steady: Vec<_> = (0..15).map(|_| timed_frame(&mut rig, Vec::new())).collect();
        report("steady (no change)", steady);
        // Note switch, by clicking the other row.
        let mut sw = Vec::new();
        for i in 0..15 {
            sw.push(timed_click(
                &mut rig,
                if i % 2 == 0 { bravo } else { alpha },
            ));
            let _ = rig.settle();
        }
        report("note switch (click)", sw);
        // Control: the same click on the selected row, which changes nothing.
        let mut same = Vec::new();
        for _ in 0..15 {
            let sel = if rig.app.selected_note_id == Some([1u8; 16]) {
                alpha
            } else {
                bravo
            };
            same.push(timed_click(&mut rig, sel));
            let _ = rig.settle();
        }
        report("click selected row (no-op)", same);
        // Opening a window, and switching between windows.
        let mut open = Vec::new();
        let mut switch = Vec::new();
        let mut close = Vec::new();
        for _ in 0..15 {
            rig.app.open_dialog(ActiveDialog::Settings);
            open.push(timed_frame(&mut rig, Vec::new()));
            let _ = rig.settle();
            rig.app.open_dialog(ActiveDialog::ChangePassword);
            switch.push(timed_frame(&mut rig, Vec::new()));
            let _ = rig.settle();
            rig.app.open_dialog(ActiveDialog::IdentityDialog);
            switch.push(timed_frame(&mut rig, Vec::new()));
            let _ = rig.settle();
            rig.app.close_dialog();
            close.push(timed_frame(&mut rig, Vec::new()));
            let _ = rig.settle();
        }
        report("open Settings", open);
        report("switch window", switch);
        report("close window", close);
        // Note switch with a window open.
        rig.app.open_dialog(ActiveDialog::Settings);
        let _ = rig.settle();
        let mut sw = Vec::new();
        for i in 0..15 {
            sw.push(timed_click(
                &mut rig,
                if i % 2 == 0 { bravo } else { alpha },
            ));
            let _ = rig.settle();
        }
        report("note switch behind window", sw);
    }
}
