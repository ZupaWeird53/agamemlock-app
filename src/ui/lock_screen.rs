//! Lock screen: light background, AgamemLock logo wordmark, password field, attempt counter.
//!
//! Two modes toggled by `App::lock_create_mode`:
//!   false → unlock an existing vault (default)
//!   true  → create a new vault with policy-enforced password + confirm field

use std::time::{Duration, Instant};

use eframe::egui;

static LOGO_PNG: &[u8] = include_bytes!("../../Logo_Agam.png");
use egui::{Align, Color32, FontId, Layout, RichText, Vec2};

use crate::i18n::{core_message, fill, t};
use crate::ui::theme;
// The path of `vault.agamemlock`, shared with the main window rather than
// resolved twice: the counter trailer lives inside that one file, and both
// screens charge it.
use crate::ui::main_window::vault_file_path;

/// The lock screen's wordmark, decoded at most once.
///
/// `M-19` — this used to be an `Option<egui::TextureHandle>` filled by a
/// closure that unwrapped the decode. The PNG is compiled into the binary, so
/// a decode failure means a broken decoder or a corrupted binary rather than
/// anything a user did — but the release profile is `panic = "abort"` with no
/// panic hook, so that unwrap was a process abort **without destructors**, on
/// the one screen that is always shown. Nothing would have been wiped: not the
/// session key, not a typed password, not a decrypted note.
///
/// So a failed decode is a state rather than an exit, and `main.rs`'s
/// `load_icon` is the policy it follows: the window icon is decoded the same
/// way and a failure there downgrades to a blank icon rather than refusing to
/// start a password vault.
///
/// Three states rather than two, and the third is the one that earns the type.
/// [`Self::Unavailable`] is what makes a failure *remembered*: with a bare
/// `Option` an undecodable PNG would be re-decoded on every frame, and this
/// screen asks for repaints several times a second while a countdown runs —
/// which is the shape of `M-04`, retried forever and told to nobody.
pub enum LogoState {
    /// Not decoded yet. The state every session starts in.
    Undecoded,
    /// Decoded, and the texture is uploaded.
    Ready(egui::TextureHandle),
    /// The embedded PNG would not decode. The screen draws without it, and the
    /// decode is not attempted again.
    Unavailable,
}

impl LogoState {
    /// The wordmark's texture, decoding it on the first call and never again.
    ///
    /// `None` means there is no logo to draw — not an error to report, because
    /// there is nobody to report it to and nothing for them to do about it.
    pub fn get_or_decode(&mut self, ctx: &egui::Context) -> Option<&egui::TextureHandle> {
        if matches!(self, Self::Undecoded) {
            *self = match decode_logo(ctx) {
                Some(texture) => Self::Ready(texture),
                None => Self::Unavailable,
            };
        }
        match self {
            Self::Ready(texture) => Some(texture),
            Self::Undecoded | Self::Unavailable => None,
        }
    }
}

/// Decodes [`LOGO_PNG`] and uploads it, or `None` if it will not decode.
///
/// The fallible half of [`LogoState::get_or_decode`], written the way
/// `main.rs`'s `load_icon` is written: `ok()?` rather than an unwrap, because
/// the caller has somewhere sensible to go with a `None` and the process does
/// not.
fn decode_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(LOGO_PNG).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], img.as_raw());
    Some(ctx.load_texture("agamemlock_logo", color_image, egui::TextureOptions::LINEAR))
}

const BG_LIGHT: Color32 = theme::BACKGROUND;
/// Fill of the primary button ("Open vault", "Create vault").
const PRIMARY: Color32 = theme::TOPBAR_BG;
const DANGER: Color32 = theme::DANGER;
const WHITE: Color32 = theme::TEXT_ON_DARK;
const TEXT_DARK: Color32 = theme::TEXT_PRIMARY;
const GRAY_DIM: Color32 = theme::TEXT_DIM;
const AMBER: Color32 = theme::WARNING;
const BTN_NEUTRAL: Color32 = theme::PANEL_LEFT;

// ── Layout, tuned for the fixed 599 × 414 window ─────────────────────────────
//
// Everything below is sized so that both modes — unlock and create-vault — fit
// on screen without a scrollbar. These are absolute pixel values, not fractions
// of the window.
//
// **One rhythm for both modes** (pre-release prompt 1, Part 1.1). Each mode is
// one block, centred vertically in the window by measurement (see
// [`centred_block`]), and inside it there are exactly two gaps: [`ROW_GAP`]
// between the rows of one section and [`SECTION_GAP`] between sections. The
// sections of create mode are: the heading (wordmark, "New vault"), the fields
// (name; password with its checklist, ASCII note and meter; confirmation), the
// acknowledgement (warning, checkbox), and the action ([Create vault] and the
// row of links under it). Unlock mode is: the wordmark, the password group
// (notice slot, field, button, error slot), and the recovery row, under a rule
// centred in its section gap. `the_lock_screen_keeps_one_rhythm` holds every
// gap; `both_lock_screen_modes_are_centred` holds the margins.
//
// The create-vault error line has no row of its own any more: it is drawn in
// the section gap above [Create vault], which is at least one line of its font
// tall (`the_create_error_fits_its_section_gap`). Before, its reserved slot sat
// as a hole between the checkbox and the button at rest, which is what made
// the button and the links under it read as detached and too low.

/// Gap between two rows of one section — between two fields, between a button
/// and the line under it.
const ROW_GAP: f32 = 5.0;
/// Gap between a field and what is attached under it: the password checklist.
const ATTACH_GAP: f32 = 3.0;
/// Gap between two sections, and so the height of the create-vault error line.
const SECTION_GAP: f32 = 16.0;
/// Logo height on the unlock screen.
const LOGO_H: f32 = 46.0;
/// Logo height in create-vault mode.
///
/// Create mode carries eleven things the unlock screen does not have to: a
/// vault-name field, a second password field, a six-line rule checklist, a
/// strength meter, a standing warning and an acknowledgement checkbox, and it
/// has the same 414 px to put them in. The wordmark is what gives: it is the
/// only thing on this screen that is not a control, and the unlock screen —
/// which has room to spare — keeps it at full size.
const LOGO_H_CREATE: f32 = 34.0;
/// Width of the password/name inputs and of the button rows.
///
/// Under the 31 px the window gained, so the inputs stay clear of both edges.
const INPUT_W: f32 = 286.0;
/// Height of a single-line input row (field + its 👁 button).
const FIELD_H: f32 = 24.0;
/// Size of the primary button.
const PRIMARY_BTN: Vec2 = Vec2::new(220.0, 30.0);

// ── Reserved message slots ───────────────────────────────────────────────────
//
// Every line on this screen that is only there some of the time gets a slot of
// its own, kept at one height whether or not it currently holds anything. The
// screen is 414 px with no scrollbar and the two recovery buttons sit at the
// bottom of it, so a line that appears and pushes — a recovery notice, "Wrong
// password.", the lockout warning, the strength meter — is a line that takes
// those buttons off the window. Sized in rows of their own font through
// `ui::reserved_rows` rather than in pixels, and checked against every string
// that can land in them by `every_message_fits_the_slot_reserved_for_it`.

/// Font of the recovery notice above the password box.
const NOTICE_FONT: f32 = 11.5;
/// Font of the "Wrong password." line under the button.
const ERROR_FONT: f32 = 12.5;

/// Rows reserved for the recovery notice.
///
/// `recovery::recovery_notice` is one sentence carrying a timestamp, and it
/// wraps to this many lines in the 286 px the inputs are given. Measured, not
/// guessed: `every_message_fits_the_slot_reserved_for_it` lays the real
/// sentence out and fails if it needs another row. The unlock screen has the
/// height to spend — it is create mode that does not.
const NOTICE_ROWS: usize = 4;
/// Rows reserved for the error line.
///
/// Two: the longest thing that lands here is `ERR_VAULT_DAMAGED`, at about 180
/// characters, which wraps to two lines across the window's width — as
/// `ERR_MALFORMED`, `ERR_LEGACY_FORMAT` and `ERR_UNCHARGEABLE` each do.
/// `every_message_fits_the_slot_reserved_for_it` lays every one of them out at
/// that width rather than taking the count on trust.
const ERROR_ROWS: usize = 2;
/// Rows reserved for the lockout warning under the error.
const WARNING_ROWS: usize = 1;

/// Height of the recovery-notice slot.
fn notice_slot_h(ui: &egui::Ui) -> f32 {
    crate::ui::reserved_rows(ui, NOTICE_FONT, NOTICE_ROWS)
}

/// Height of the error-and-warning slot under the primary button.
fn error_slot_h(ui: &egui::Ui) -> f32 {
    crate::ui::reserved_rows(ui, ERROR_FONT, ERROR_ROWS)
        + crate::ui::reserved_rows(ui, crate::ui::dialogs::LOCKOUT_WARNING_FONT, WARNING_ROWS)
}

/// Font of the create-vault error line.
const CREATE_ERROR_FONT: f32 = 12.0;
/// Rows the create-vault error line may take.
///
/// One, unlike [`ERROR_ROWS`]: the line is given the width of the panel and
/// the longest thing that lands in it — "Vault name: a–z, A–Z, 0–9, hyphen
/// only (max 20 chars)" — is 53 characters, which is a single line at that
/// width. `every_message_fits_the_slot_reserved_for_it` measures each of them
/// rather than taking that on trust. The line is drawn inside the
/// [`SECTION_GAP`] above [Create vault]; `the_create_error_fits_its_section_gap`
/// holds that one row of its font fits there.
const CREATE_ERROR_ROWS: usize = 1;

/// Renders the lock screen into `ui`.
///
/// Takes the root [`egui::Ui`] rather than the [`egui::Context`]: egui 0.34
/// folded `SidePanel`/`TopBottomPanel` into one `Panel` type and moved every
/// panel — `CentralPanel` included — from `show(ctx, ..)` to `show(ui, ..)`, so
/// a screen is now something drawn *inside* a `Ui` rather than something that
/// claims the viewport. The modals are unaffected and still take the context,
/// which `ui.ctx()` supplies.
pub fn show(ui: &mut egui::Ui, app: &mut crate::app::App) {
    let ctx = ui.ctx().clone();
    let ctx = &ctx;
    clear_expired_delay(app);
    // `R-06`: not before the cryptographic self-test has passed. This is the
    // one thing on this screen that looks at the vault path, and the ordering
    // note on `App::finish_startup` is why it waits: interrupted-save recovery
    // has not run yet, so a poll here could find the live path empty mid-
    // recovery and offer to create a vault over it.
    if app.startup == crate::app::Startup::Ready {
        poll_for_a_missing_vault(ctx, app);
    }
    // One frame per tick of the countdown, and not one more.
    //
    // This was a flat 200 ms, which is five frames a second for a label that
    // changes once a second under a minute and once a *minute* above one — and
    // it runs for as long as the delay does, which at the schedule's ceiling is
    // eight hours. `wait_label_refresh` is the time until the label would read
    // differently; asking for a frame then is the minimum that keeps the
    // countdown honest.
    if let Some(until) = app.delay_until {
        let remaining = until.saturating_duration_since(Instant::now());
        ctx.request_repaint_after(crate::ui::dialogs::wait_label_refresh(remaining));
    }

    // B10/F13: [Restore from Backup] runs the same two-step restore flow the
    // main window uses, so its dialogs must render over the lock screen too.
    crate::ui::main_window::render_restore_dialogs(ctx, app);
    // A restore window that refused to close while its job ran says so here
    // too — and the refusal is taken now, so it is not reported later, on the
    // main window, about something that already finished.
    crate::ui::main_window::report_refusal(ctx, app);

    // The promotion confirmation: an unlock that has decoded a vault and is
    // waiting to be told whether to put it in place — see `finish_unlock`. Drawn
    // here, by the screen the user is looking at, rather than from the outcome
    // handler, so it behaves like every other modal over this screen and can be
    // driven headless the same way.
    render_promotion_confirmation(ctx, app);

    // B10: "a vault already exists" confirmation, shown over everything else.
    if app.show_replace_vault_confirm {
        show_replace_vault_dialog(ctx, app);
    }

    let frame = egui::Frame::NONE.fill(BG_LIGHT);
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        // The column is centred on a whole pixel: an even width, so the
        // even-width fields and buttons centred in it start on whole pixels
        // too. Centred in the window's odd 599 px they all started on a half
        // pixel, their 1 px borders smeared over two (Part 1.3, deviation
        // table). Half a pixel left of the window's centre at most.
        let column = Vec2::new(
            (ui.available_width() / 2.0).floor() * 2.0,
            ui.available_height(),
        );
        ui.allocate_ui_with_layout(column, Layout::top_down(Align::Center), |ui| {
            let create = app.lock_create_mode;
            centred_block(ui, create, |ui| {
                // `M-19` — the logo is decoration and this screen is not. A PNG
                // that will not decode leaves the wordmark out and the screen
                // working; it does not abort the process without destructors
                // on the one screen the application cannot be used without.
                // The block is measured, so it is centred either way.
                if let Some(texture) = app.logo.get_or_decode(ctx) {
                    let max_h = if create { LOGO_H_CREATE } else { LOGO_H };
                    let aspect = texture.aspect_ratio();
                    let logo_size = egui::Vec2::new(max_h * aspect, max_h);
                    ui.add(egui::Image::new((texture.id(), logo_size)));
                    // The wordmark heads the create form's heading section, and
                    // is a section of its own on the unlock screen.
                    ui.add_space(if create { ROW_GAP } else { SECTION_GAP });
                }

                // A modal is drawn over this screen; egui windows do not block
                // the UI beneath them, so disable the controls explicitly.
                let modal_open = app.show_replace_vault_confirm
                    || app.active_dialog != crate::app::ActiveDialog::None;

                ui.add_enabled_ui(!modal_open, |ui| {
                    if create {
                        show_create_mode(ui, ctx, app);
                    } else {
                        show_unlock_mode(ui, ctx, app, modal_open);
                    }
                });
            });
        });
        // The language picker, in the top-left corner of the create screen
        // only (the unlock screen is painted in the saved language and offers
        // none). A child of the panel that allocates nothing, so the centred
        // block above is exactly where it was; drawn after it, so it is the
        // last stop of Tab, not the first.
        if app.lock_create_mode {
            let modal_open = app.show_replace_vault_confirm
                || app.active_dialog != crate::app::ActiveDialog::None;
            let corner = egui::Rect::from_min_size(
                ui.max_rect().min + Vec2::splat(LANGUAGE_INSET),
                Vec2::new(ui.max_rect().width() / 2.0, FIELD_H),
            );
            let mut corner_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(corner)
                    .layout(Layout::left_to_right(Align::Min)),
            );
            corner_ui.add_enabled_ui(!modal_open, |ui| {
                if let Some(lang) = crate::ui::dialogs::language_combo(
                    ui,
                    "create_language_combo",
                    LANGUAGE_LABEL_W,
                    LANGUAGE_FONT,
                ) {
                    app.set_language(lang);
                }
            });
        }
    });
}

/// The create screen's language picker: its distance from the window's top and
/// left edges, the room it gives a language's name (the widest, "Українська",
/// with a margin; the triangle's room not included) and its text size — the
/// screen's small print, so it reads as an option, not as part of the form.
const LANGUAGE_INSET: f32 = 8.0;
const LANGUAGE_LABEL_W: f32 = 76.0;
const LANGUAGE_FONT: f32 = 12.0;

/// Draws `add` as one block centred vertically in `ui`, with no item spacing
/// between its rows — every gap inside it is an explicit [`ROW_GAP`],
/// [`ATTACH_GAP`] or [`SECTION_GAP`].
///
/// Centred by **measurement**, not by a sum kept by hand beside the layout: the
/// block's height is remembered per mode in egui's temporary memory, and a pass
/// that finds it different from what it was laid out with (the first pass of a
/// mode, or a logo that would not decode) is discarded and drawn again at once
/// with the right margin — egui's own multi-pass mechanism, the one
/// `ui::frame::settle_pass` uses, so no frame with the block off-centre is ever
/// presented. Every conditional line in the block has a reserved slot, so its
/// height is the same in every state and the measurement never moves after the
/// first pass (`the_create_screen_does_not_move_as_it_is_filled_in`).
fn centred_block(ui: &mut egui::Ui, create: bool, add: impl FnOnce(&mut egui::Ui)) {
    let id = egui::Id::new(("agamemlock_lock_block_h", create));
    let known: Option<f32> = ui.ctx().data(|d| d.get_temp(id));
    let free = ui.available_height();
    if let Some(h) = known {
        ui.add_space(((free - h) / 2.0).max(0.0).round());
    }
    let block = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        add(ui);
    });
    let h = block.response.rect.height();
    if known.is_none_or(|k| (k - h).abs() > 0.25) {
        ui.ctx().data_mut(|d| d.insert_temp(id, h));
        ui.ctx()
            .request_discard("the lock screen block was laid out with another height");
    }
}

/// How often the unlock screen re-checks whether the vault file is still there.
///
/// One second: fast enough that deleting the vault in Explorer moves the app to
/// the create screen while the user is still looking at it, slow enough that a
/// screen which repaints twice a second for its countdown does not turn into a
/// filesystem poll on every frame.
pub const VAULT_POLL_INTERVAL: Duration = Duration::from_secs(1);

/// Whether there is a vault to unlock — once an interrupted save that is the
/// only copy of one has been put in place.
///
/// `BUG-28`: the live file can be missing while the whole vault sits beside it as
/// `vault.agamemlock.tmp`. That is a vault to unlock, not a reason to offer a new
/// one, and a new vault's first save would write over it.
///
/// One that cannot be put in place just now still counts, and so does a folder
/// that will not say what is in it: offering to create a vault is the answer for
/// a folder known to hold none.
fn a_vault_is_on_disk(app: &mut crate::app::App) -> bool {
    vault_file_path().is_some_and(|path| path.exists())
        || app.recover_interrupted_save()
        || crate::vault::storage::vault_file_exists().unwrap_or(true)
}

/// Moves to the create-vault screen when the vault file has gone.
///
/// This replaces the old [Refresh] button, which asked the user to tell the app
/// something the app can see for itself. Deleting the vault is the documented
/// way to start over, and until now doing it left the unlock screen asking for
/// the password of a file that no longer existed.
///
/// Rate-limited to [`VAULT_POLL_INTERVAL`] rather than run per frame — see
/// `App::vault_presence_checked_at`. Only the unlock screen polls: in create
/// mode there is nothing to miss, and the answer would be "absent" by
/// definition.
fn poll_for_a_missing_vault(ctx: &egui::Context, app: &mut crate::app::App) {
    if app.lock_create_mode {
        return;
    }
    if let Some(at) = app.vault_presence_checked_at {
        if at.elapsed() < VAULT_POLL_INTERVAL {
            return;
        }
    }
    app.vault_presence_checked_at = Some(Instant::now());

    // A vault directory that does not resolve is a configuration problem rather
    // than a deleted vault, and counts as "there": leaving the screen as it is
    // keeps the existing error path in charge of saying so.
    if !a_vault_is_on_disk(app) {
        enter_create_mode(app);
    }

    // Without this the next poll only happens when something else asks for a
    // repaint, and an idle unlock screen asks for nothing.
    ctx.request_repaint_after(VAULT_POLL_INTERVAL);
}

// ── Unlock mode ───────────────────────────────────────────────────────────────

fn show_unlock_mode(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    app: &mut crate::app::App,
    modal_open: bool,
) {
    // A job in flight disables the field as well as the button: the password
    // that started it has already been taken, and typing into the box while it
    // runs would leave the user editing something that is no longer an input.
    //
    // `R-06`: so does the cryptographic self-test, for a stricter reason. Until
    // it has passed, this build has not shown that it can derive a key
    // correctly, and a password typed into an enabled field would be a password
    // handed to cryptography nobody has checked. The same per-widget mechanism
    // rather than a second one, and the button says why — see
    // [`verifying_notice`].
    let verifying = app.startup != crate::app::Startup::Ready;
    let delay_active =
        is_delay_active(app) || modal_open || app.busy_with(crate::jobs::Kind::Unlock) || verifying;

    // Above the password box, not below the button, and in its own colour.
    //
    // It is a report of success — the user has lost nothing — so it must not be
    // dressed as a failure, and it belongs before the field because it is
    // context for the password they are about to type rather than a reaction to
    // it. It keeps its own slot rather than sharing `lock_error`'s: the moment
    // this line matters most is right after a wrong password, when the user is
    // working out whether this is even their vault, and a shared slot would
    // have let "Wrong password." erase the explanation at exactly that moment.
    //
    // Both can therefore be on screen at once, which the screen has room for:
    // the unlock mode's tallest current state paints down to 227 px of 414.
    //
    // Reserved, not conditional: the slot is the same height whether or not
    // there is a notice to put in it, so arriving at this screen with one does
    // not move the password box, the button, or the two recovery buttons at
    // the bottom of the window. See `ui::reserved`.
    crate::ui::reserved(
        ui,
        Vec2::new(INPUT_W, notice_slot_h(ui)),
        Layout::top_down(Align::Center),
        |ui| {
            // `R-06`: while the self-test is out, the slot carries the reason
            // the screen is inert. It takes the slot rather than a row of its
            // own because the slot is **reserved** — the same height whether or
            // not anything is in it — so the sentence costs no layout, and
            // because the two can never both apply: `App::finish_startup` is
            // what produces a recovery notice, and it has not run yet.
            //
            // In `TEXT_DARK`, not `theme::SUCCESS`: a recovery notice is a
            // report of success and this is a statement of what is happening.
            if verifying {
                ui.label(
                    RichText::new(verifying_notice())
                        .color(TEXT_DARK)
                        .font(FontId::proportional(NOTICE_FONT)),
                );
            } else if !app.lock_notice.is_empty() {
                ui.label(
                    RichText::new(&app.lock_notice)
                        .color(theme::SUCCESS)
                        .font(FontId::proportional(NOTICE_FONT)),
                );
            }
        },
    );
    ui.add_space(ROW_GAP);

    ui.allocate_ui_with_layout(
        Vec2::new(INPUT_W, FIELD_H),
        Layout::top_down(Align::Center),
        |ui| {
            let resp = crate::ui::dialogs::password_field(
                ui,
                "unlock_pwd",
                &mut app.password_input,
                t().lock_password_hint,
                f32::INFINITY,
                !delay_active,
            );
            // The ASCII filter and the length cap live inside `password_field`
            // itself now, so every password box in the application gets them
            // rather than only the three that remembered to ask.

            if !delay_active && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                attempt_unlock(ctx, app);
            }
        },
    );

    ui.add_space(ROW_GAP);

    // While the derivation is out the button says so and does nothing. There is
    // no overlay and no spinner: the control the user pressed changing state is
    // the whole of the feedback, and it is the control they are looking at.
    let busy = app.busy_with(crate::jobs::Kind::Unlock);
    let btn_text = if verifying {
        // First, because it is the only one of these that can be true on the
        // frames before `Startup::Ready`: no job can be out, and the delay has
        // not been read off the counter trailer yet.
        verifying_button().to_owned()
    } else if busy {
        crate::jobs::Kind::Unlock.busy_label().to_owned()
    } else if is_delay_active(app) {
        countdown_text(app)
    } else {
        t().lock_open_vault.to_owned()
    };
    if primary_button(ui, &btn_text, !delay_active && !busy) {
        attempt_unlock(ctx, app);
    }

    ui.add_space(ROW_GAP);

    // The error line and the lockout warning share one reserved block, sized
    // for both at once so that neither appearing moves what is under it. They
    // are two slots rather than one because both can be on screen together: a
    // wrong password shows the error, and the warning underneath counts what is
    // left before the eight-hour tier.
    crate::ui::reserved(
        ui,
        Vec2::new(ui.available_width(), error_slot_h(ui)),
        Layout::top_down(Align::Center),
        |ui| {
            if !app.lock_error.is_empty() {
                // The warning's row is the error's while there is no warning.
                let warned = crate::ui::dialogs::lockout_warning(app.failed_attempts).is_some();
                let keep = if warned {
                    crate::ui::reserved_rows(
                        ui,
                        crate::ui::dialogs::LOCKOUT_WARNING_FONT,
                        WARNING_ROWS,
                    )
                } else {
                    0.0
                };
                crate::ui::message(ui, &app.lock_error, ERROR_FONT, DANGER, keep);
            }
            // The same warning, in the same dimmed style, as the
            // restore-password dialog shows — both charge an attempt counter,
            // so both have to say the same thing about it. See
            // `dialogs::draw_lockout_warning`.
            crate::ui::dialogs::draw_lockout_warning(ui, app.failed_attempts);
        },
    );

    // ── F13/B10: recovery actions, always visible ────────────────────────────
    //
    // The vault *folder* used to be printed under these, with a [Copy path]
    // button of its own. It has moved to Settings → Vault Info, beside the rest of
    // the facts about the vault: a path is something the user goes looking for
    // once, not something the password screen has to carry every time it is
    // drawn, and the lock screen is the one screen in the application with no
    // height to spare.
    //
    // `BUG-14`: and not while a job is out either. An unlock in flight lands in
    // `finish_unlock` whatever the screen has done since, so a Create pressed
    // behind it could destroy the vault the unlock was about to open — and that
    // vault's first save then wrote it back — and a Restore could put its
    // dialogs under the main window. Every other spawn site refuses rather than
    // queueing (§12); these two now do as well.
    show_recovery_actions(ui, ctx, app, INPUT_W, !verifying && app.pending.is_none());
}

/// What the lock screen's reserved notice slot says while the cryptographic
/// self-test is still to run (`R-06`).
///
/// **It names no primitive, and that is deliberate.** The gate covers six of
/// them since `M-05` — Argon2id, XChaCha20-Poly1305, HMAC-SHA256, HKDF-SHA256,
/// X25519 and Ed25519, four against published RFC vectors — so a sentence
/// saying "checking Argon2id" would describe a gate this product stopped having,
/// and would do it on the one screen every user passes through. "Cryptography"
/// is the honest scope, and the count is here so that a future edit narrowing
/// the wording has to argue with this comment first.
///
/// It does not say how long it will take, because that is a property of the
/// machine and not of the product: ARCHITECTURE.md §17 measures ~0.6 s on a
/// 4-core 2.8 GHz desk machine, and `jobs` already records that the same
/// derivation is several seconds on a low-end laptop or an ARM64 tablet. A
/// number here would be wrong on the devices where it matters most.
///
/// The text is `i18n` `lock_verifying_notice`.
pub(crate) fn verifying_notice() -> &'static str {
    t().lock_verifying_notice
}

/// The primary button's label on those same frames.
///
/// The button is the control the user is about to press, so it is where the
/// reason it does nothing belongs — the same shape as `jobs::Kind::busy_label`,
/// which this screen already uses for a derivation that *is* out. This one is
/// for the derivation that has to happen before any of theirs can.
///
/// The text is `i18n` `lock_verifying_button`.
pub(crate) fn verifying_button() -> &'static str {
    t().lock_verifying_button
}

/// The delay, in seconds, at which the button's countdown replaces the
/// "Wrong password." line rather than sitting under it.
///
/// The schedule's steps are 2–11 s, 600 s and 28 800 s
/// (`security::attempts::delay_secs`), so this sits between the first and the
/// second: the short pauses keep their explanation, the ten-minute and
/// eight-hour ones speak for themselves.
const SILENT_ERROR_DELAY_SECS: u64 = 60;

/// The screen's primary button: dark navy, gold under the pointer.
///
/// Painted by hand rather than built from `egui::Button` because the fill has
/// to change on hover, and a `Response`'s hover state is only known once the
/// widget has already drawn itself. Disabled (or delayed) it is flat grey and
/// never turns gold. Returns `true` when clicked.
fn primary_button(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(PRIMARY_BTN, sense);
    let hovered = enabled && response.hovered();

    let fill = if !enabled {
        theme::DISABLED
    } else if hovered {
        theme::GOLD
    } else {
        PRIMARY
    };
    ui.painter().rect_filled(rect, 3.0, fill);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(14.0),
        WHITE,
    );

    enabled && response.clicked()
}

/// F13/B10: [Restore from Backup] and [Create New Vault], shown at all times.
///
/// Both were previously reachable only indirectly — Create via a text link that
/// appeared alongside the password field, Restore not at all while locked. After
/// a reinstall that left `%APPDATA%\AgamemLock\vault.agamemlock` in place, a user
/// who had lost the master password had no way forward. These two buttons are
/// now always on screen, whether or not a vault file exists.
///
/// # This is the route that mattered when the menu items went
///
/// Verified, and deliberately left alone (`UI_AUDIT_01.md` §3, removed in #222). Removing Backup
/// Vault and Restore Vault from the Security dropdown made nothing unreachable:
/// Backup is Settings → Data → `[Backup vault]` and `Ctrl+Shift+B`, and Restore
/// is Settings → Data → `[Restore vault]`, `Ctrl+Shift+R`, this button, and its
/// twin on the create-vault screen.
///
/// **The button here is the one that decides it**, because every Settings route
/// needs an open vault and the user who needs Restore most is the one who cannot
/// open theirs. `tests::the_unlock_screen_offers_the_restore_button` and
/// `tests::create_mode_offers_the_restore_button` pin both screens, which is
/// what keeps the claim true — a route stated in a comment is a route nothing
/// checks.
fn show_recovery_actions(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    app: &mut crate::app::App,
    max_width: f32,
    enabled: bool,
) {
    // The rule sits in the middle of the section gap between the password
    // group and this row, so the gap reads as one gap with a line through it.
    //
    // A filled pixel row, not an `egui::Separator`: the separator is a 1 px
    // line on the row's top edge, which anti-aliasing smears over two pixel
    // rows (Part 1.3, deviation table).
    ui.add_space((SECTION_GAP / 2.0).floor());
    let (rule, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().rect_filled(
        rule,
        0.0,
        ui.visuals().widgets.noninteractive.bg_stroke.color,
    );
    ui.add_space((SECTION_GAP / 2.0).ceil() - 1.0);

    // Both recovery buttons split the input width, less the gap between them,
    // so the row's two outer edges are the password field's: the gap is the
    // one `RECOVERY_GAP`, with no item spacing added on top of it. It used to
    // be a 10 px space plus egui's 8 px item spacing, which pushed the right
    // button 8 px past the field column (Part 1.3, deviation table).
    let btn_w = ((max_width - RECOVERY_GAP) / 2.0).clamp(110.0, 160.0);
    let row_w = btn_w * 2.0 + RECOVERY_GAP;

    ui.allocate_ui_with_layout(
        Vec2::new(row_w, RECOVERY_ROW_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            // `R-06`: `enabled` is false until the cryptographic self-test has
            // passed, and these two are the reason the gate has to reach past
            // the password field. **Restore reads a vault file** — a backup the
            // user picks, decoded under a key this build has not been shown to
            // derive correctly — and Create *writes* one. Both would break the
            // invariant that no vault is read or written before the self-test
            // passes, and neither goes through the password field that
            // `delay_active` covers.
            let restore = ui.add_enabled(
                enabled,
                egui::Button::new(
                    RichText::new(t().lock_restore_from_backup)
                        .color(TEXT_DARK)
                        .size(12.0),
                )
                .fill(BTN_NEUTRAL)
                .min_size(Vec2::new(btn_w, RECOVERY_ROW_H)),
            );
            ui.add_space(RECOVERY_GAP);
            let create = ui.add_enabled(
                enabled,
                egui::Button::new(
                    RichText::new(t().lock_create_new_vault)
                        .color(TEXT_DARK)
                        .size(12.0),
                )
                .fill(BTN_NEUTRAL)
                .min_size(Vec2::new(btn_w, RECOVERY_ROW_H)),
            );

            if restore.clicked() {
                app.lock_error.clear();
                crate::ui::main_window::cmd_restore(app);
                ctx.request_repaint();
            }

            if create.clicked() {
                app.lock_error.clear();
                if a_vault_is_on_disk(app) {
                    // A vault is already on disk — creating a new one destroys
                    // it, so make the user type CONFIRM before going any further.
                    app.replace_vault_input.clear();
                    app.replace_vault_error.clear();
                    app.show_replace_vault_confirm = true;
                } else {
                    enter_create_mode(app);
                }
                ctx.request_repaint();
            }
        },
    );
}

/// Gap between the two recovery buttons.
const RECOVERY_GAP: f32 = 10.0;
/// Height of the recovery buttons' row.
const RECOVERY_ROW_H: f32 = 26.0;

/// Switches the lock screen into create-vault mode with a clean slate.
///
/// SECURITY: the two password fields are `zeroize`d, not `clear`ed. `clear()`
/// only drops the length — whatever the user had already typed stays readable in
/// the buffer's allocation until something else happens to overwrite it, and the
/// switch into create mode happens with a half-typed unlock password sitting in
/// `password_input` more often than not.
fn enter_create_mode(app: &mut crate::app::App) {
    use zeroize::Zeroize;
    app.lock_create_mode = true;
    app.create_vault_confirmed = false;
    app.password_input.zeroize();
    app.lock_error.clear();
    // The vault this described is no longer there.
    app.lock_notice.clear();
    app.create_password_confirm.zeroize();
    app.create_password_error.clear();
    app.vault_name_input.clear();
    app.vault_name_error.clear();
}

/// Leaves create-vault mode, wiping everything typed into it.
fn leave_create_mode(app: &mut crate::app::App) {
    use zeroize::Zeroize;
    app.lock_create_mode = false;
    app.create_vault_confirmed = false;
    app.password_input.zeroize();
    app.create_password_confirm.zeroize();
    app.create_password_error.clear();
    app.vault_name_input.clear();
    app.vault_name_error.clear();
}

/// The size of [Delete and Create New].
const REPLACE_BTN: Vec2 = Vec2::new(180.0, 30.0);

/// B10: confirmation shown when [Create New Vault] is pressed while a vault
/// already exists on disk.
///
/// Destroying a vault is unrecoverable, so a single click is not enough: the
/// user must type `CONFIRM` exactly (case-sensitive) before the button arms.
fn show_replace_vault_dialog(ctx: &egui::Context, app: &mut crate::app::App) {
    // The title bar's `\u{2715}`, which abandons exactly as the [Cancel] button
    // beside [Delete and Create New] used to. SECURITY: like every other way
    // out of this dialog it destroys nothing — only the armed button does, and
    // only once `CONFIRM` has been typed. No `\u{2190} Back`: there is no
    // Settings on the unlock screen, because there is no open vault.
    let mut open = true;
    let mut abandoned = false;

    let shown = egui::Window::new(t().replace_title)
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .min_width(400.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(t().replace_exists)
                    .color(DANGER)
                    .size(15.0)
                    .strong(),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(t().replace_body).size(13.0));
            ui.add_space(4.0);
            ui.label(
                RichText::new(t().replace_back_up_first)
                    .color(AMBER)
                    .size(12.0),
            );
            ui.add_space(10.0);

            ui.label(
                RichText::new(fill(t().replace_type_word, &[("word", &CONFIRM_WORD)])).size(13.0),
            );
            crate::ui::snap_cursor_to_pixel(ui);
            let resp = crate::ui::dialogs::text_edit_with_hint(
                ui,
                egui::TextEdit::singleline(&mut app.replace_vault_input)
                    .hint_text(CONFIRM_WORD)
                    .desired_width(f32::INFINITY),
            );
            // Focus once, on open — see `dialogs::focus_on_open` for why an
            // unconditional per-frame request is wrong.
            if resp.gained_focus() || !ctx.memory(|m| m.focused().is_some()) {
                resp.request_focus();
            }
            if resp.changed() {
                app.replace_vault_error.clear();
            }

            if !app.replace_vault_error.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(app.replace_vault_error.as_str())
                        .color(DANGER)
                        .size(13.0),
                );
            }

            ui.add_space(12.0);
            crate::ui::snap_cursor_to_pixel(ui);

            // `BUG-14`: never with a job in flight — see `show_recovery_actions`.
            let armed = app.replace_vault_input == CONFIRM_WORD && app.pending.is_none();

            // A row exactly the button's height: in an unsized row egui
            // centred the 30 px button on an 18 px row and put it on a half
            // pixel (Part 1.3, deviation table).
            let row = Vec2::new(ui.available_width(), REPLACE_BTN.y);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                let proceed = ui.add_enabled(
                    armed,
                    egui::Button::new(
                        RichText::new(t().replace_delete_and_create)
                            .color(WHITE)
                            .size(14.0),
                    )
                    .fill(DANGER)
                    .min_size(REPLACE_BTN),
                );
                if proceed.clicked() && armed {
                    match destroy_existing_vault() {
                        Ok(()) => {
                            app.show_replace_vault_confirm = false;
                            app.replace_vault_input.clear();
                            app.replace_vault_error.clear();
                            app.failed_attempts = 0;
                            app.delay_until = None;
                            enter_create_mode(app);
                        }
                        Err(e) => {
                            app.replace_vault_error = fill(
                                t().replace_could_not_remove,
                                &[("error", &core_message(&e))],
                            );
                        }
                    }
                    ctx.request_repaint();
                }

                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    abandoned = true;
                }
            });
        });

    crate::ui::close_button_hover(ctx, shown.as_ref());
    if !open || abandoned {
        app.show_replace_vault_confirm = false;
        app.replace_vault_input.clear();
        app.replace_vault_error.clear();
        ctx.request_repaint();
    }
}

/// Zero-overwrites (F12) and then deletes the vault file, and the temp file of
/// a save that was interrupted.
///
/// The failed-attempt counter goes with it: it is a trailer inside that file,
/// not a sibling of it, so there is nothing left to reset separately.
///
/// `BUG-03`: while a save is interrupted, the vault is two files. A complete
/// `vault.agamemlock.tmp` that no unlock has resolved — and someone replacing
/// their vault has, by definition, not unlocked it — is exactly what
/// `vault::recovery` puts in place at the next start when the live file is
/// missing. Destroying the live file alone therefore brought the vault the user
/// had just typed `CONFIRM` to destroy back on the next launch. The temp file
/// goes first, so a failure part-way never leaves a live-less directory with a
/// recoverable copy in it.
fn destroy_existing_vault() -> Result<(), String> {
    let Some(path) = vault_file_path() else {
        return Err(t().replace_no_vault_folder.to_owned());
    };
    let tmp = path.with_file_name(crate::vault::storage::VAULT_TMP);
    for target in [&tmp, &path] {
        // SECURITY (`BUG-15`): the entry, never what it points at. A link
        // standing at the vault's name — planted by whoever can write the vault
        // folder — used to have its *target* zero-overwritten by the CONFIRM
        // here, whatever file that was, and only the link removed. The panic wipe
        // refuses links by the same check (`security::wipe::must_not_follow`); so
        // does this: the link itself is removed and nothing is followed.
        if crate::security::wipe::must_not_follow(target) {
            std::fs::remove_file(target).map_err(|e| format!("{e}"))?;
            continue;
        }
        if !target.exists() {
            continue;
        }
        crate::vault::storage::overwrite_with_zeros(target).map_err(|e| {
            fill(
                t().replace_overwrite_failed,
                &[("error", &core_message(&e))],
            )
        })?;
        std::fs::remove_file(target).map_err(|e| format!("{e}"))?;
    }
    Ok(())
}

// ── Create-vault mode ─────────────────────────────────────────────────────────

#[allow(clippy::too_many_lines)]
fn show_create_mode(ui: &mut egui::Ui, ctx: &egui::Context, app: &mut crate::app::App) {
    let input_width = INPUT_W;

    ui.label(
        RichText::new(t().create_heading)
            .color(TEXT_DARK)
            .font(FontId::proportional(15.0)),
    );
    ui.add_space(SECTION_GAP);
    // No `password_hint()` line here: the live checklist under the password
    // field below states the same six rules and marks off each one as it is
    // satisfied, so a sentence listing them again is a second copy to keep in
    // step and 14 px this screen does not have.

    // ── Vault name field (required, first) ───────────────────────────────────
    ui.allocate_ui_with_layout(
        Vec2::new(input_width, FIELD_H),
        Layout::top_down(Align::Center),
        |ui| {
            crate::ui::dialogs::text_edit_with_hint(
                ui,
                egui::TextEdit::singleline(&mut app.vault_name_input)
                    .hint_text(t().create_name_hint)
                    .desired_width(input_width),
            );
        },
    );

    // Enforce max 20 chars and valid characters inline
    app.vault_name_input.truncate(
        app.vault_name_input
            .char_indices()
            .nth(20)
            .map_or(app.vault_name_input.len(), |(i, _)| i),
    );
    let filtered: String = app
        .vault_name_input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    if filtered != app.vault_name_input {
        app.vault_name_input = filtered;
    }

    // The field filters invalid characters and over-long input as it is typed,
    // so "non-empty" is the only condition left to check.
    let name_ok = !app.vault_name_input.is_empty();

    ui.add_space(ROW_GAP);

    // Password field. Both create-vault fields get the same input rule as every
    // other password box — printable ASCII, at most
    // `security::password::MAX_PASSWORD_INPUT` characters — which
    // `password_field` applies itself.
    ui.allocate_ui_with_layout(
        Vec2::new(input_width, FIELD_H),
        Layout::top_down(Align::Center),
        |ui| {
            crate::ui::dialogs::password_field(
                ui,
                "new_vault_pwd",
                &mut app.password_input,
                t().create_password_hint,
                f32::INFINITY,
                true,
            );
        },
    );
    ui.add_space(ATTACH_GAP);

    // The six rules, live, directly under the field they gate — and above the
    // meter, because they are the requirement and it is only advice. Left
    // aligned inside the same fixed width the fields use, so the ticks line up
    // rather than centring line by line.
    ui.allocate_ui_with_layout(
        Vec2::new(input_width, 0.0),
        Layout::top_down(Align::Min),
        |ui| {
            crate::ui::dialogs::draw_password_requirements(
                ui,
                &app.password_input,
                crate::ui::dialogs::AsciiNote::DrawnByTheCaller,
            );
        },
    );

    // The ASCII note, across the panel rather than inside the 286 px the
    // inputs use.
    //
    // Across the panel — the same move, for the same reason, as the "CANNOT be
    // recovered" warning further down: the sentence is 101 characters and wraps
    // to two lines in that column, and create mode has no vertical slack. It is
    // one line in the width the screen actually has. See
    // `dialogs::AsciiNote`.
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 0.0),
        Layout::top_down(Align::Center),
        |ui| {
            crate::ui::dialogs::draw_ascii_note(ui);
        },
    );

    // Strength bar, in a slot of its own height.
    //
    // `draw_strength_bar` returns without drawing while the password box is
    // empty, so this block used to be worth nothing on the first frame and
    // ~12 px on the one after the first keystroke — which pushed the confirm
    // field, the acknowledgement checkbox and both bottom links down the
    // window the moment the user started typing. Reserved, it costs the same
    // either way. See `ui::reserved`.
    crate::ui::reserved(
        ui,
        Vec2::new(input_width, crate::ui::dialogs::strength_bar_height(ui)),
        Layout::left_to_right(Align::Center),
        |ui| {
            crate::ui::dialogs::draw_strength_bar(ui, &app.password_input);
        },
    );

    ui.add_space(ROW_GAP);

    // Confirm field
    ui.allocate_ui_with_layout(
        Vec2::new(input_width, FIELD_H),
        Layout::top_down(Align::Center),
        |ui| {
            crate::ui::dialogs::password_field(
                ui,
                "new_vault_confirm",
                &mut app.create_password_confirm,
                t().create_confirm_hint,
                f32::INFINITY,
                true,
            );
        },
    );
    ui.add_space(SECTION_GAP);

    // F6: Warning — always visible.
    //
    // Laid out across the panel rather than inside the 286 px the inputs use.
    // Since `WARN-02` (2026-12-07) it also says that nobody, not even the
    // author, can open the vault without the password, and it is two lines in
    // every language at the panel's width; in the 286 px box it would be four.
    // Create mode is 414 px tall with every control in it accounted for, and
    // `the_create_vault_screen_fits_the_window` holds it there.
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 0.0),
        Layout::top_down(Align::Center),
        |ui| {
            ui.label(RichText::new(t().create_warning).color(AMBER).size(11.0));
        },
    );

    ui.add_space(ROW_GAP);

    // F6: Acknowledgement checkbox — disclaimer 1 (2026-12-07): "I understand
    // that nobody can recover this vault without the master password." ("not
    // even the author" left the box on 2026-12-17, the owner's decision: the
    // warning directly above still says it.) The one acknowledgement on this screen, reworded
    // rather than doubled (the owner's decision of that date: a second box
    // does not fit the 414 px). It is the Delete-leftover-files pattern —
    // [Create vault] is disabled until it is ticked, and it starts unticked on
    // every entry (`enter_create_mode`), on the way out (`leave_create_mode`)
    // and after a vault is created (`finish_create_vault`); it lives in
    // `App::create_vault_confirmed` only and is written nowhere.
    //
    // Across the panel, like the warning above it: the sentence is one line in
    // every language at this width and would be three in the 286 px the
    // inputs use. Centred by a whole-pixel lead rather than by `Align::Center`,
    // which would put the tick box's 1 px border on a fraction of a pixel
    // (`window::tests::no_bordered_control_sits_on_a_fraction_of_a_pixel`):
    // the box is the icon, its spacing and the sentence, as `egui::Checkbox`
    // lays them out.
    let label_width = ui
        .painter()
        .layout_no_wrap(
            t().create_understand.to_owned(),
            FontId::proportional(11.5),
            TEXT_DARK,
        )
        .size()
        .x;
    let box_width = ui.spacing().icon_width + ui.spacing().icon_spacing + label_width;
    let lead = ((ui.available_width() - box_width) / 2.0).max(0.0).floor();
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 18.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.add_space(lead);
            ui.checkbox(
                &mut app.create_vault_confirmed,
                RichText::new(t().create_understand)
                    .color(TEXT_DARK)
                    .size(11.5),
            );
        },
    );

    // The section gap between the acknowledgement and the action, reserved
    // whether or not it holds anything, and the error line's place: one row of
    // `CREATE_ERROR_FONT`, centred in it. At rest it is a gap like every other
    // section gap on the screen; a refusal appears in it without moving
    // [Create vault] or the links under it.
    crate::ui::reserved(
        ui,
        Vec2::new(ui.available_width(), SECTION_GAP),
        Layout::top_down(Align::Center),
        |ui| {
            if !app.create_password_error.is_empty() {
                let row = crate::ui::reserved_rows(ui, CREATE_ERROR_FONT, CREATE_ERROR_ROWS);
                ui.add_space(((SECTION_GAP - row) / 2.0).max(0.0).floor());
                crate::ui::message(
                    ui,
                    &app.create_password_error,
                    CREATE_ERROR_FONT,
                    DANGER,
                    0.0,
                );
            }
        },
    );

    // Button enabled only when vault name + all password conditions are met
    let pw_ok = crate::ui::dialogs::validate_password(&app.password_input).is_none();
    let confirm_ok = !app.create_password_confirm.is_empty()
        && app.password_input == app.create_password_confirm;
    let can_create = name_ok && pw_ok && confirm_ok && app.create_vault_confirmed;

    let busy = app.busy_with(crate::jobs::Kind::CreateVault);
    let create_label = if busy {
        crate::jobs::Kind::CreateVault.busy_label()
    } else {
        t().create_vault_button
    };
    if primary_button(ui, create_label, can_create && !busy) {
        attempt_create(ctx, app);
    }

    ui.add_space(ROW_GAP);

    // Two frameless links on one row, so neither costs the screen any height —
    // and there is none to spare here, see the note at the top of this function.
    //
    // [Restore from Backup] is on this row because `poll_for_a_missing_vault`
    // put the user here: with no vault file on disk the unlock screen flips to
    // create mode about once a second, so the copy of that button in
    // `show_recovery_actions` cannot be reached for long enough to click. Losing
    // the vault file is precisely when someone needs their backup, so the button
    // has to exist on the screen they are actually looking at.
    //
    // Centred on the panel by its measured width: the row used to be placed as
    // if it were 260 px wide, and it is narrower, which left it 18 px left of
    // the column every other control is centred on (Part 1.3, deviation table).
    let back_text = t().create_back_to_sign_in;
    let restore_text = t().lock_restore_from_backup;
    let text_w = |ui: &egui::Ui, text: &str| {
        ui.fonts_mut(|f| {
            f.layout_no_wrap(text.to_owned(), FontId::proportional(LINK_FONT), GRAY_DIM)
                .size()
                .x
        })
    };
    let row_w = text_w(ui, back_text) + LINK_GAP + text_w(ui, restore_text);
    ui.allocate_ui_with_layout(
        Vec2::new(row_w, LINK_ROW_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let back = ui.add(
                egui::Button::new(RichText::new(back_text).color(GRAY_DIM).size(LINK_FONT))
                    .frame(false),
            );
            ui.add_space(LINK_GAP);
            let restore = ui.add(
                egui::Button::new(RichText::new(restore_text).color(GRAY_DIM).size(LINK_FONT))
                    .frame(false),
            );
            if back.clicked() {
                leave_create_mode(app);
            }
            if restore.clicked() {
                app.lock_error.clear();
                crate::ui::main_window::cmd_restore(app);
            }
        },
    );
}

/// Font of the two links under [Create vault].
const LINK_FONT: f32 = 12.0;
/// Gap between the two links — what the row had before, 12 px of space plus
/// egui's 8 px item spacing, now one constant.
const LINK_GAP: f32 = 20.0;
/// Height of the links' row.
const LINK_ROW_H: f32 = 18.0;

// ── Helpers ───────────────────────────────────────────────────────────────────

fn is_delay_active(app: &crate::app::App) -> bool {
    match app.delay_until {
        Some(t) => Instant::now() < t,
        None => false,
    }
}

/// Drops an expired delay so the screen stops asking for 5 Hz repaints.
///
/// `delay_until` used to stay `Some` forever after the countdown reached zero,
/// which kept `request_repaint_after(200ms)` firing for the rest of the
/// session — a locked, idle window burning CPU indefinitely.
fn clear_expired_delay(app: &mut crate::app::App) {
    if app.delay_until.is_some_and(|t| Instant::now() >= t) {
        app.delay_until = None;
    }
}

/// The disabled unlock button's label while a delay is outstanding.
///
/// The schedule reaches eight hours, so "Wait 28799 sec..." is no longer a
/// countdown anyone can read. [`crate::ui::dialogs::wait_label`] picks the
/// granularity from the magnitude and is shared with the restore and import
/// dialogs — all three now count down the same single delay, so all three must
/// spell it the same way.
fn countdown_text(app: &crate::app::App) -> String {
    if let Some(until) = app.delay_until {
        let remaining = until.saturating_duration_since(Instant::now());
        // Round the partial second up: the wait is not over until it is over.
        let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
        return crate::ui::dialogs::wait_label(secs);
    }
    String::new()
}

/// The live vault's bytes, for an unlock.
///
/// `BUG-28`: a file that is missing or has no readable header is no vault to try
/// a password against, so an interrupted save beside it is put in place first and
/// that is what is read. Before the charge, because the charge goes into the
/// file the password is about to be tried against. A readable vault is returned
/// as it is: choosing between two of those takes the password.
fn read_live_vault(app: &mut crate::app::App) -> Result<Vec<u8>, String> {
    let read = crate::vault::storage::read_vault_bytes();
    let readable = read
        .as_deref()
        .is_ok_and(|bytes| crate::vault::format::parse_header(bytes).is_ok());
    if !readable && app.recover_interrupted_save() {
        return crate::vault::storage::read_vault_bytes();
    }
    read
}

fn attempt_unlock(ctx: &egui::Context, app: &mut crate::app::App) {
    use zeroize::Zeroize;
    use zeroize::Zeroizing;

    // One at a time. The button is disabled while a job is out, so this is
    // belt and braces against a second Enter arriving in the same frame.
    if app.pending.is_some() {
        return;
    }

    if app.password_input.trim().is_empty() {
        t().lock_enter_password.clone_into(&mut app.lock_error);
        return;
    }

    // SECURITY: `Zeroizing` so the working copy of the master password is wiped
    // on every exit path below. On the path that starts a job it is *moved*
    // into the job, which carries the same guarantee onto the worker and wipes
    // it there — see `jobs`.
    let password = Zeroizing::new(app.password_input.clone());

    let bytes = match read_live_vault(app) {
        Ok(b) => b,
        Err(e) => {
            app.password_input.zeroize();
            app.lock_error = fill(t().lock_vault_not_found, &[("error", &core_message(&e))]);
            return;
        }
    };

    // The vault UUID, name and which optional protections it carries are all
    // readable from the unencrypted header without a password.
    let header = crate::vault::format::parse_header(&bytes).ok();
    let vault_uuid = header.as_ref().map(|h| h.vault_uuid);
    // The counter trailer lives inside this very file; the lock screen holds no
    // `vault_file_lock` (it is released in `App::lock` and only re-acquired in
    // `post_real_unlock`), so nothing has to be released before writing to it.
    let vault_path = vault_file_path();

    // SECURITY: charge the attempt BEFORE verifying it, and refuse the attempt
    // outright when it cannot be charged.
    //
    // **This ordering survives the move to a worker, and it has to.** The
    // charge happens here, synchronously, on the UI thread, and the job is only
    // spawned afterwards — so a guess is on disk before the derivation that
    // tests it has begun. Charging from the worker, or after the outcome came
    // back, would reopen precisely the window this closes: killing the process
    // mid-derivation would cost the attacker nothing.
    //
    // The refund, when the failure turns out not to be a guess, happens in
    // `finish_unlock` — also on the UI thread, also synchronously, and never
    // while this function is running, because a second unlock cannot start
    // while a job is out. The charge and the refund cannot race by
    // construction, not by timing.
    //
    // This used to happen after `decode_vault` returned, and the result was
    // swallowed with `.ok()`: a charge that did not land fell back to an
    // in-memory `+1`. `App::new` seeds the counter purely from the trailer, so
    // an in-memory count does not survive a relaunch — which made the whole
    // throttle bypassable by making the vault file read-only.
    //
    // A TPM-bound vault's trailer is keyed by the sealed supplement as well as
    // the UUID, which is what makes the count unforgeable off this machine.
    // `counter_trailer_supplement` returns `None` when the hardware refuses,
    // and the trailer is then keyed by UUID alone — never skipped, because a
    // TPM that is briefly unavailable must not hand an attacker free guesses.
    //
    // What becomes of the charge if the outcome turns out not to be a guess is
    // decided in `report_a_failed_unlock`, from the failure's own category, and
    // there are two ways back: clearing the count (a hardware refusal, a
    // container this build cannot read) and putting it back exactly as it stood
    // (a damaged body, where the password is proven and the failures counted
    // before it are not thereby explained). `ChargedAttempt` carries the trailer
    // this charge replaced so that the second of those is the bytes that were
    // there rather than a reconstruction of them.
    //
    // SECURITY: `Zeroizing` wipes the supplement when the binding drops, which
    // is every exit path out of this block.
    let charged: Option<crate::security::attempts::ChargedAttempt> =
        match (&vault_uuid, &vault_path) {
            (Some(uuid), Some(path)) => {
                let supplement = header
                    .as_ref()
                    .and_then(crate::vault::storage::counter_trailer_supplement);
                let key = crate::security::attempts::TrailerKey {
                    vault_uuid: uuid,
                    tpm_supplement: supplement.as_deref(),
                };
                match crate::security::attempts::charge(path, &key) {
                    crate::security::attempts::Charge::Persisted(state) => Some(
                        crate::security::attempts::ChargedAttempt::new(state, &bytes),
                    ),
                    // No vault file to carry a trailer. Nothing is bypassed by
                    // counting in memory, because there is nothing to guess at.
                    crate::security::attempts::Charge::NoVaultFile => None,
                    crate::security::attempts::Charge::Unwritable(why) => {
                        // The user is told the vault cannot be written; the
                        // underlying I/O reason goes to stderr, where the rest of
                        // this application's diagnostics go.
                        eprintln!("[debug] unlock refused: attempt not charged: {why}");
                        app.password_input.zeroize();
                        app.lock_error = core_message(crate::security::attempts::ERR_UNCHARGEABLE);
                        return;
                    }
                    // The file is there and writable but is not a container. There
                    // is nothing to charge against and nothing a password can do
                    // with it, so the user is told what is actually wrong rather
                    // than being asked to fix an ACL that is fine.
                    crate::security::attempts::Charge::NotAContainer => {
                        app.password_input.zeroize();
                        app.lock_error =
                            core_message(crate::security::attempts::ERR_NOT_A_CONTAINER);
                        return;
                    }
                }
            }
            _ => None,
        };

    // A complete temp file beside the vault, left by an interrupted save, is a
    // second candidate — F-07. Header-only, and read before the job so the
    // worker gets bytes rather than a path. `None` on every ordinary unlock,
    // which then derives once. The attempt above was charged once, and stays
    // one charge however many files the password is tried against.
    let interrupted_save = crate::vault::recovery::interrupted_save_candidate(&bytes);

    // Only now does the derivation start, and it starts somewhere else.
    app.lock_error.clear();
    app.pending = Some(crate::jobs::spawn(
        ctx,
        crate::jobs::Job::Unlock {
            password,
            vault_bytes: bytes,
            interrupted_save,
        },
        charged,
    ));
    app.password_input.zeroize();
}

/// Applies the outcome of an [`crate::jobs::Job::Unlock`].
///
/// Runs on the UI thread, one frame or more after `attempt_unlock` spawned the
/// job. Everything that was true of the old inline code is still true here; the
/// only thing that changed is which side of a channel it happens on.
///
/// **One branch does not finish here.** When the rule chose the interrupted save
/// and this password did not open the live vault
/// ([`crate::jobs::Opened::a_promotion_would_replace_an_unopened_vault`]), the
/// promotion would put a file in place of a vault nothing has proved anything
/// about — the state a crash during a password change leaves, and equally the
/// state anyone who can write the vault folder can build, with no way to tell the
/// two apart by content. It used to happen silently. It is now confirmed first:
/// this function stops before any file moves, parks the unlock in
/// [`crate::app::App::held_unlock`] and opens
/// [`crate::app::ActiveDialog::PromoteInterruptedSave`]. [`confirm_the_promotion`]
/// resumes exactly here; [`decline_the_promotion`] moves nothing at all. Every
/// other outcome, the one where the password opened the live vault included, is
/// settled in the same call as before — see `vault::recovery`'s module docs.
pub(crate) fn finish_unlock(
    app: &mut crate::app::App,
    result: Result<crate::jobs::Opened, crate::vault::error::UnlockFailure>,
    charged: Option<crate::security::attempts::ChargedAttempt>,
) {
    let failure = match result {
        Ok(opened) => {
            if opened.a_promotion_would_replace_an_unopened_vault() {
                hold_the_unlock_for_a_confirmation(app, opened, charged);
            } else {
                settle_the_decision_and_open(app, opened, charged);
            }
            return;
        }
        Err(e) => e,
    };
    report_a_failed_unlock(app, &failure, charged);
}

/// An unlock that has opened a vault and is waiting for the user to answer the
/// promotion confirmation.
///
/// SECURITY: it carries the decrypted payload and its key, which is why
/// `App::zeroize_secrets` drops it and why the only two ways out of here —
/// [`confirm_the_promotion`] and [`decline_the_promotion`] — each consume it.
/// Neither the charge nor a single byte of the vault folder has moved since the
/// job returned.
pub(crate) struct HeldUnlock {
    /// What the unlock job decoded, untouched.
    opened: crate::jobs::Opened,
    /// The charge `attempt_unlock` took before the derivation, carried so that
    /// confirming charges exactly what it would have charged had nothing been
    /// asked — and so that an answer which ends in a failure can give it back the
    /// way that failure's category calls for.
    charged: Option<crate::security::attempts::ChargedAttempt>,
}

/// Parks the unlock and asks.
///
/// Nothing on disk is touched here: not the counter trailer, not the temp file,
/// not the live vault. The vault stays locked, the screen stays the lock screen,
/// and the modal disables every control on it — so the password box cannot take
/// a second attempt while this is up, exactly as it cannot while a job is out.
fn hold_the_unlock_for_a_confirmation(
    app: &mut crate::app::App,
    opened: crate::jobs::Opened,
    charged: Option<crate::security::attempts::ChargedAttempt>,
) {
    app.lock_error.clear();
    app.held_unlock = Some(Box::new(HeldUnlock { opened, charged }));
    app.open_dialog(crate::app::ActiveDialog::PromoteInterruptedSave);
}

/// Draws the promotion confirmation and applies the answer.
///
/// Called from [`show`] on every frame, so the window is rendered by the real
/// lock screen rather than by anything the outcome handler does — which is what
/// lets a headless test drive it the way a user does.
///
/// A dialog with no held unlock behind it has no subject, so it closes itself
/// rather than staying on screen: the same guard the restore safety-copy dialog
/// makes for a missing path.
fn render_promotion_confirmation(ctx: &egui::Context, app: &mut crate::app::App) {
    if app.active_dialog != crate::app::ActiveDialog::PromoteInterruptedSave {
        return;
    }
    if app.held_unlock.is_none() {
        app.close_dialog();
        return;
    }
    match crate::ui::dialogs::show_promote_interrupted_save_dialog(ctx) {
        Some(true) => confirm_the_promotion(app),
        Some(false) => decline_the_promotion(app),
        None => {}
    }
}

/// The user said yes: carry out exactly what an unlock in this state always did.
///
/// This is the resumption of `finish_unlock` and nothing more. The `Opened` is
/// the one the job produced, the charge is the one `attempt_unlock` took, and
/// [`settle_the_decision_and_open`] is the same function every other unlock goes
/// through — including the branch that refuses, keeps the charge and says
/// [`crate::vault::recovery::ERR_INTERRUPTED_SAVE_NOT_MOVED`] when the promotion
/// the user has just agreed to cannot be carried out after all.
fn confirm_the_promotion(app: &mut crate::app::App) {
    let Some(held) = app.held_unlock.take() else {
        return;
    };
    app.close_dialog();
    let HeldUnlock { opened, charged } = *held;
    settle_the_decision_and_open(app, opened, charged);
}

/// The user said no: nothing moves, and the attempt is not charged.
///
/// **Nothing moves** is literal. No rename, no copy, no removal: the temp file is
/// where it was, the live vault is where it was, and the decision is simply not
/// made — the next unlock finds the same two files and asks again.
///
/// **The charge.** A declined confirmation is not a guess, so the charge
/// `attempt_unlock` took before the derivation is given back
/// (`ChargedAttempt::give_back`): the trailer is put back exactly as it stood —
/// count and timestamp — or removed if there was none. The live file therefore
/// ends byte for byte as it stood before the attempt, which is what makes "not
/// one byte in the directory changed" true of the declined branch and not
/// merely nearly true. Declining ten times costs what declining once costs,
/// which is nothing — and, since `DEC-3`, clears nothing either: the password
/// opened the temp file, not the live vault, so it proves nothing about the
/// attempts counted against the live vault before it. It used to truncate the
/// whole trailer, wiping those too.
///
/// SECURITY — what that hands whoever planted the temp file, and why it is
/// nothing. This branch is reachable only with a **complete container carrying
/// the live vault's UUID** in the vault folder, so whoever set it up had to read
/// the live file's header and write the folder; and it is reachable only when the
/// charge *succeeded*, because `attempt_unlock` refuses the attempt outright when
/// the trailer cannot be written (`ERR_UNCHARGEABLE`) — before any derivation, so
/// no decode and no confirmation follow. The capability needed to get here is
/// therefore read access to `vault.agamemlock` plus write access to its folder,
/// and with those the counter can be zeroed outright: it is 44 authenticated
/// bytes at the end of a file, and a file that simply ends after its body reads
/// as the zero state. Truncating it needs no password, no unlock and no UI. So
/// the refund grants nothing the counter was ever protecting, and it is not an
/// oracle either: the only fact this branch discloses is that the typed password
/// does not open the live file, which an ordinary wrong password discloses too,
/// and testing a password still costs whoever planted the file the same
/// derivation it costs everyone else. What it does buy the legitimate owner is
/// the ability to think about the question without being walked up a schedule
/// that reaches eight hours for saying "not yet".
///
/// This does **not** touch G-05's boundary. The unlock that *attempts* the
/// promotion and cannot finish it still keeps its charge, in its own words: there
/// the user asked for the promotion and the filesystem refused, which is a
/// different fact from the user declining to ask.
fn decline_the_promotion(app: &mut crate::app::App) {
    let Some(held) = app.held_unlock.take() else {
        return;
    };
    app.close_dialog();
    let HeldUnlock { opened, charged } = *held;
    // Dropping it wipes the payload and releases the key — the vault this unlock
    // decoded stops existing here, before anything is drawn again.
    drop(opened);
    // `DEC-3`: given back, not cleared. `failed_attempts` and `delay_until` are
    // left as this attempt found them, the in-memory half of the same rule.
    if let (Some(path), Some(charged)) = (&vault_file_path(), &charged) {
        if let Err(why) = charged.give_back(path) {
            eprintln!("[debug] the charge for a declined promotion was not given back: {why}");
        }
    }
    app.lock_error = core_message(crate::vault::recovery::NOTICE_PROMOTION_DECLINED);
}

/// Moves the files one unlock's decision calls for and opens what it chose.
///
/// The whole of `finish_unlock`'s success path, unchanged, split out so that the
/// promotion confirmation can resume it: every unlock reaches it, either directly
/// or through [`confirm_the_promotion`].
fn settle_the_decision_and_open(
    app: &mut crate::app::App,
    mut opened: crate::jobs::Opened,
    charged: Option<crate::security::attempts::ChargedAttempt>,
) {
    let vault_path = vault_file_path();
    // An interrupted save was a second candidate: move the files the
    // rule says to move, *before* the trailer is touched and before
    // `post_real_unlock` takes the file lock — see `vault::recovery`.
    let recovered = match settle_interrupted_save(opened.interrupted_save.take()) {
        Ok(notice) => {
            // The decision was carried out; the vault the session is
            // about is the one that opened. Drop the other payload now
            // rather than at the end of this function — it is a second
            // decrypted vault and it has nothing left to do.
            drop(opened.live_fallback.take());
            notice
        }
        // The interrupted save opened and cannot be put in place. It is
        // still on disk, whole, and so is the live file: nothing has
        // moved, and the decision is postponed rather than cancelled.
        // What happens next turns on one question, and only one — did
        // this password open the **live vault** too?
        Err(why) => {
            eprintln!("[debug] interrupted save not put in place: {why}");
            let Some(live) = opened.live_fallback.take() else {
                // The interrupted save is the only file this password
                // opens, so putting it in place was the only way into a
                // vault and there is nothing to fall back to. Opening the
                // save where it lies would leave a session whose saves
                // either refuse (another salt) or write over the vault
                // file without keeping it.
                //
                // SECURITY — the charge stays, on #183's own argument: a
                // refund would reset the live vault's count on the
                // strength of a password that opened a *different* file,
                // which anyone who can write the vault directory can
                // plant. This is the case that argument was always about,
                // and it is the whole of what it now covers.
                drop(opened);
                app.failed_attempts = charged
                    .map_or_else(|| app.failed_attempts.saturating_add(1), |c| c.state.count);
                let delay = crate::security::attempts::delay_secs(app.failed_attempts);
                if delay > 0 {
                    app.delay_until = Some(Instant::now() + Duration::from_secs(delay));
                }
                app.lock_error =
                    core_message(crate::vault::recovery::ERR_INTERRUPTED_SAVE_NOT_MOVED);
                return;
            };
            // This password opened the live vault as well. That is what
            // this unlock opens, exactly as the `LiveOverOlderSave`
            // outcome already does with a temp file left beside it, and
            // the ordinary success path below refunds the charge by
            // truncating the trailer — because the password was verified
            // against the very file whose count it would have paid into.
            //
            // SECURITY — why this narrowing is sound. It is reached only
            // when `Opened::live_fallback` is `Some`, which
            // `storage::decode_live_or_interrupted_save` sets only where
            // the **live file's own** header HMAC verified under a key
            // derived from the typed password. A planted temp file cannot
            // produce it: the planter controls the temp file's contents
            // and salt, and neither makes the live file's HMAC verify.
            // Nor does it buy a guess indirectly — a password that opens
            // the live vault is refunded by every other unlock too, with
            // no temp file in sight (`LiveOnly`, `LiveOverOlderSave`,
            // `LiveOverUnopenedSave`) — so planting a file changes only
            // which file wins, never whether the live vault's count is
            // cleared. Keeping the charge here bought no security and
            // locked the owner out of a vault they had just proven the
            // password to, for as long as something held the temp file
            // (G-05 in `STRESS_REPORT_02.md`, removed in #222).
            opened.open_the_live_vault_instead(live);
            Some(core_message(
                crate::vault::recovery::NOTICE_INTERRUPTED_SAVE_NOT_PROMOTED,
            ))
        }
    };
    // Drop the counter trailer *before* `post_real_unlock` re-acquires
    // the vault file lock: that handle excludes sharing, so a truncate
    // after it would be refused. After a promotion the vault file is
    // the recovered save, which carries no trailer, and this is a no-op.
    if let Some(path) = &vault_path {
        let _ = crate::security::attempts::reset(path);
    }
    // The decoder derived this from the password; keeping it is what
    // lets every later save skip Argon2id entirely. The password itself
    // was wiped when the job was consumed and is never stored.
    app.session_key = Some(opened.key);
    app.vault_uuid = opened.vault_uuid;
    app.vault_name = opened.vault_name;
    app.needs_name_migration = false;
    app.tpm_enabled = opened.tpm_key_name.is_some();
    app.tpm_key_name = opened.tpm_key_name;
    app.failed_attempts = 0;
    app.delay_until = None;
    app.lock_error.clear();
    // The recovery report has done its job: the password that opened
    // this vault is the check the report said to make.
    app.lock_notice.clear();
    let al = opened.payload.autolock_minutes;
    app.vault = Some(*opened.payload);
    app.screen = crate::app::AppScreen::Main;
    app.autolock = crate::security::autolock::AutoLockTimer::new_with_minutes(al);
    post_real_unlock(app);
    if let Some(notice) = recovered {
        app.set_status_for(&notice, crate::app::SECURITY_NOTICE_SECS);
    }
}

/// Reports an unlock that failed, and gives the charge back when the failure was
/// not a guess — by clearing the count, or by putting back exactly what was
/// there, whichever the failure's own category calls for.
///
/// The whole of `finish_unlock`'s failure path, split out alongside its success
/// half so that neither has to be read through the other. The third answer — the
/// give-back that restores rather than clears — arrived with
/// `UnlockFailure::DamagedBody`; everything else here is unchanged.
fn report_a_failed_unlock(
    app: &mut crate::app::App,
    failure: &crate::vault::error::UnlockFailure,
    charged: Option<crate::security::attempts::ChargedAttempt>,
) {
    let vault_path = vault_file_path();

    // SECURITY: the charge was taken before the password was verified, so every
    // failure that is not a guess has to give it back.
    // `UnlockFailure::charge_effect` is the one place that rule is decided — it
    // used to be a substring search over the error message, which meant a
    // copy-edit in another file could silently start charging an eight-hour
    // lockout for a *correct* password. Three answers, and each is a case where
    // the password was *not* what failed:
    //
    // * `Refunded` — the count is cleared, as a correct password clears it. A
    //   hardware failure, and since `DEC-3` only that: the decoder consults the
    //   TPM only inside the branch where the header HMAC has already verified, so
    //   reaching it proves the password was right.
    //
    // * `Restored` — the charge comes off and what was counted before it stands.
    //   The structural categories and an internal failure (the memory
    //   pre-flight, an entropy failure) are decided before any password is used,
    //   so they prove nothing about it and clear nothing (`DEC-3`): clearing on
    //   them let a provoked "not enough memory" reset the schedule after every
    //   ten cheap guesses. The other case is the damaged body (G-08): the live vault's own header HMAC
    //   verified under a key derived from the typed password, which proves the
    //   password against the live file itself, and then the body failed its AEAD
    //   tag. The attempt is therefore not a guess and is not charged.
    //
    //   SECURITY — why this is one more case on the verified side and not a
    //   widening of it. The line the G-05 run drew is "verified against the live
    //   vault, not charged; opened only a candidate that is not the live file,
    //   charged", and this case is the plainest instance of the first half:
    //   `DamagedBody` is produced *inside* the branch `open_with_session` guards
    //   with the live file's header HMAC, so it cannot be reached by a password
    //   that does not open that header, whatever is done to the folder. A planted
    //   file cannot produce it — a planter controls their own file's salt and
    //   contents, and neither makes the live file's HMAC verify — and damaging the
    //   live body deliberately turns a correct password from "opens" into this,
    //   which buys nothing: it is the *owner's* password that is then proven, and
    //   anyone with write access to the folder can zero the 44-byte trailer
    //   outright without any password at all (see `security::attempts`).
    //
    //   And it is not a refund: not charging is not the same as clearing what was
    //   already counted. A proven password says nothing about whether the
    //   attempts counted before it were guesses, so the trailer goes back exactly
    //   as it stood — count and timestamp — and a delay already earned is still
    //   served, here and after a relaunch. Clearing it would also hand whoever
    //   can damage the body a way to reset the schedule with a password of their
    //   own choosing; putting it back hands them nothing.
    //
    // A wrong password produces `Auth` and nothing else, so it reaches neither.
    match failure.charge_effect() {
        crate::vault::error::ChargeEffect::Refunded => {
            if let crate::vault::error::UnlockFailure::Hardware(h) = failure {
                let detail = h.detail();
                if !detail.is_empty() {
                    eprintln!("[debug] unlock refused by the hardware binding: {detail}");
                }
            }
            if let Some(path) = &vault_path {
                let _ = crate::security::attempts::reset(path);
            }
            app.failed_attempts = 0;
            app.delay_until = None;
            app.lock_error = core_message(&failure.prompt_message());
            return;
        }
        // The trailer goes back as it stood; `failed_attempts` and `delay_until`
        // are left exactly as this attempt found them, which is what "the count
        // does not climb, and nothing already counted is cleared" means in memory
        // as well as on disk.
        crate::vault::error::ChargeEffect::Restored => {
            if let (Some(path), Some(charged)) = (&vault_path, &charged) {
                if let Err(why) = charged.give_back(path) {
                    // The count now stands one higher than it should. Said out
                    // loud rather than swallowed: it is the one way this path can
                    // cost the user an attempt they did not spend.
                    eprintln!("[debug] the charge for a damaged vault was not given back: {why}");
                }
            }
            app.lock_error = core_message(&failure.prompt_message());
            return;
        }
        // A guess. The charge stays, and the schedule below prices it.
        crate::vault::error::ChargeEffect::Counted => {}
    }

    // The attempt was charged before it was verified, so the count is already
    // on disk: `charged` is the state the trailer now holds. It is `None` only
    // when there was no vault file to write one to, which is the one case an
    // in-memory tally bypasses nothing.
    app.failed_attempts =
        charged.map_or_else(|| app.failed_attempts.saturating_add(1), |c| c.state.count);

    let delay = crate::security::attempts::delay_secs(app.failed_attempts);
    if delay > 0 {
        app.delay_until = Some(Instant::now() + Duration::from_secs(delay));
    }
    // What the user is told, which is deliberately less than what the throttle
    // is doing — see `lockout_warning` for the whole table.
    //
    // For the first ten failures the wait (2 s rising to 11 s) is short enough
    // that the button's countdown reads as a pause rather than a message, so the
    // reason goes underneath it: "Wrong password." and nothing else. From the
    // eleventh the wait is ten minutes and from the sixteenth eight hours, and at
    // those lengths the countdown *is* the message.
    if delay >= SILENT_ERROR_DELAY_SECS {
        app.lock_error.clear();
    } else {
        app.lock_error = core_message(&failure.prompt_message());
    }
}

/// Moves the files an unlock with two candidates decided about, and says what
/// was done — see the table in `vault::recovery`.
///
/// `Ok(None)` when there was no second candidate. `Ok(Some(notice))` when a
/// file was promoted or set aside. `Err` only when the interrupted save won and
/// could not be put in place — which is not by itself a failed unlock: the
/// caller opens the live vault instead when this password opened that too, and
/// only refuses when it did not. A set-aside that fails is reported in the notice
/// instead, because the vault that opened is the live file and is untouched.
fn settle_interrupted_save(
    interrupted: Option<(crate::vault::storage::Candidate, Vec<u8>)>,
) -> Result<Option<String>, String> {
    use crate::vault::recovery;
    use crate::vault::storage::Candidate;

    let Some((chosen, bytes)) = interrupted else {
        return Ok(None);
    };
    match chosen {
        Candidate::LiveOnly => Ok(None),
        Candidate::InterruptedSave => recovery::promote_interrupted_save(&bytes).map(|kept| {
            Some(core_message(&recovery::unlock_recovery_notice(
                chosen, &kept,
            )))
        }),
        Candidate::LiveOverOlderSave | Candidate::LiveOverUnopenedSave => {
            Ok(Some(match recovery::set_aside_interrupted_save(&bytes) {
                Ok(kept) => core_message(&recovery::unlock_recovery_notice(chosen, &kept)),
                Err(why) => {
                    eprintln!("[debug] interrupted save not set aside: {why}");
                    core_message(recovery::NOTICE_INTERRUPTED_SAVE_LEFT)
                }
            }))
        }
    }
}

/// What is on screen between a **Lock** press and the lock completing, while a
/// background job finishes rewriting the vault — see `App::request_lock`.
///
/// Draws two sentences and a Quit button, and reads nothing from the vault:
/// no name, no title, no note, no count. The main window — every menu,
/// shortcut, dialog and save — is not run at all while this is up, so there is
/// nothing to start. Quit is the one thing left to do; closing mid-write is
/// safe, because the vault is only ever replaced by an atomic rename.
pub fn show_locking(ui: &mut egui::Ui, _app: &mut crate::app::App) {
    let frame = egui::Frame::NONE.fill(BG_LIGHT);
    egui::CentralPanel::default().frame(frame).show(ui, |ui| {
        ui.with_layout(Layout::top_down(Align::Center), |ui| {
            ui.add_space(LOCKING_TOP_PAD);
            ui.label(
                RichText::new(locking_title())
                    .color(theme::TEXT_PRIMARY)
                    .size(16.0)
                    .strong(),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t().locking_detail)
                    .color(theme::TEXT_PRIMARY)
                    .size(12.0),
            );
            ui.add_space(14.0);
            if ui.button(t().lock_quit).clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
    });
    // No wake is needed here: the worker wakes the context when it sends, and
    // `App::poll_pending_job` keeps a backstop running while a job is out.
}

/// Space above [`locking_title`] — what the unlock screen's top margin was before
/// it became a centred block, unchanged here.
const LOCKING_TOP_PAD: f32 = 10.0;

/// The word [Replace existing vault] asks for. Never translated: the
/// instruction names it exactly in every language.
pub(crate) const CONFIRM_WORD: &str = "CONFIRM";

/// The heading [`show_locking`] draws.
pub(crate) fn locking_title() -> &'static str {
    t().locking_title
}

/// Called after every successful unlock. Acquires the vault file lock, warns
/// about contacts in the old key format, and routes any pending .agasec file to
/// the import-preview dialog.
fn post_real_unlock(app: &mut crate::app::App) {
    // Acquire the vault file lock (Windows: holds handle to block deletion).
    app.set_vault_file_lock(crate::vault::storage::acquire_vault_file_lock());

    // Warn if any contacts use the old broken key format (x25519 == ed25519).
    let broken_contacts = app.vault.as_ref().is_some_and(|v| {
        v.contacts
            .iter()
            .any(|c| c.ed25519_public == c.x25519_public)
    });
    if broken_contacts {
        app.set_status_for(
            t().status_outdated_contacts,
            crate::app::SECURITY_NOTICE_SECS,
        );
    }

    // Route a pending .agasec file to the import-preview dialog.
    if let Some(path) = app.pending_file.take() {
        open_pending_file(app, &path);
    }
}

/// Opens the file the process was started with — whatever Explorer, or anything
/// else, put on the command line — and routes it to the import preview.
///
/// SECURITY: the path is not the user's choice inside the application, and its
/// name says nothing about its content. The read goes through
/// `backup::secure_exchange::read_file_under_its_cap`, the same reader the
/// in-app Get / Import picker uses, which decides the file's kind by its magic
/// and refuses an oversized `.agasec` on metadata before a byte of it is read
/// (F-06: this used to be the 128 MiB vault cap and a whole-file `fs::read`).
///
/// `BUG-39`: one that cannot be read is reported like any other that cannot be
/// opened. It used to be passed over: the user double-clicked a file, typed the
/// password, and nothing came of it.
pub(crate) fn open_pending_file(app: &mut crate::app::App, path: &std::path::Path) {
    use crate::backup::secure_exchange::read_file_under_its_cap;

    let bytes = match read_file_under_its_cap(path) {
        Ok(bytes) => bytes,
        Err(refused) => {
            app.set_status(fill(
                t().status_cannot_open_file,
                &[("error", &core_message(&refused))],
            ));
            return;
        }
    };
    let result = app
        .vault
        .as_ref()
        .and_then(|v| v.identity.as_ref())
        .map(|id| {
            let contacts = app
                .vault
                .as_ref()
                .map_or(&[] as &[_], |v| v.contacts.as_slice());
            crate::backup::secure_exchange::secure_import(id, contacts, &bytes)
        });
    match result {
        Some(Ok((note, sender_name))) => {
            // Compute sender fingerprint and verify status from bytes header.
            let mut sender_ed25519 = [0u8; 32];
            if bytes.len() >= 41 {
                sender_ed25519.copy_from_slice(&bytes[9..41]);
            }
            let fp = crate::crypto::identity::fingerprint(&sender_ed25519);
            let is_verified = app.vault.as_ref().is_some_and(|v| {
                v.contacts
                    .iter()
                    .any(|c| c.ed25519_public == sender_ed25519 && c.fingerprint_verified)
            });
            let timestamp = if bytes.len() >= 129 {
                i64::from_le_bytes(bytes[121..129].try_into().unwrap_or([0u8; 8]))
            } else {
                0
            };
            app.secure_import_note = Some(note);
            app.secure_import_sender_name = sender_name;
            app.secure_import_sender_fp = fp;
            app.secure_import_is_verified = is_verified;
            app.secure_import_timestamp = timestamp;
            // SECURITY: see the same line in
            // `main_window::cmd_import_agasec` — the id has to be taken
            // while the file's bytes are still in hand.
            app.secure_import_message_id = crate::backup::secure_exchange::message_id_of(&bytes);
            app.offer_incoming_note();
        }
        Some(Err(e)) => {
            app.set_status(fill(
                t().status_cannot_open_file,
                &[("error", &core_message(&e))],
            ));
        }
        None => {
            app.set_status(t().status_identity_first);
        }
    }
}

fn attempt_create(ctx: &egui::Context, app: &mut crate::app::App) {
    use zeroize::Zeroize;
    use zeroize::Zeroizing;

    // One at a time. The button is disabled while a job is out; this is belt
    // and braces against a second Enter arriving in the same frame.
    if app.pending.is_some() {
        return;
    }

    // SECURITY: wiped on every exit path below. On the path that starts a job
    // it is *moved* into the job, which carries the same guarantee onto the
    // worker and wipes it there.
    let pw = Zeroizing::new(app.password_input.clone());

    // Validate vault name
    let vault_name = app.vault_name_input.trim().to_owned();
    if vault_name.is_empty() {
        t().create_name_required
            .clone_into(&mut app.create_password_error);
        return;
    }
    if !crate::vault::format::validate_vault_name(&vault_name) {
        t().create_name_invalid
            .clone_into(&mut app.create_password_error);
        return;
    }

    // Policy check
    if let Some(err) = crate::ui::dialogs::validate_password(&pw) {
        err.clone_into(&mut app.create_password_error);
        return;
    }

    // Confirm match
    if *pw != app.create_password_confirm {
        t().create_mismatch
            .clone_into(&mut app.create_password_error);
        return;
    }

    // Refuse to silently overwrite an existing vault — the user should unlock
    // it instead of accidentally creating a new one over it.
    //
    // Checked here so that no derivation is spent learning what a `stat`
    // answers — and checked again by the job immediately before it writes
    // (`BUG-09`), because a derivation is seconds long.
    //
    // Fail-closed: it used to ask whether the file could be *read*, so a vault
    // held open by another process, denied by its ACL or over the size cap
    // counted as no vault, and the create went on to overwrite it.
    match crate::vault::storage::vault_file_exists() {
        Ok(false) => {}
        Ok(true) => {
            t().create_exists.clone_into(&mut app.create_password_error);
            return;
        }
        Err(e) => {
            app.create_password_error = fill(t().create_failed, &[("error", &e.to_string())]);
            return;
        }
    }

    // `M-18`: the vault's identity comes from the one fallible randomness
    // source. On an entropy failure nothing is created and the form says so.
    let vault_uuid = match crate::crypto::random::random_uuid_v4() {
        Ok(uuid) => *uuid.as_bytes(),
        Err(e) => {
            app.create_password_error = fill(t().create_failed, &[("error", &e)]);
            return;
        }
    };
    app.create_password_error.clear();
    app.pending = Some(crate::jobs::spawn(
        ctx,
        crate::jobs::Job::CreateVault {
            password: pw,
            vault_name,
            vault_uuid,
            created_at: chrono::Utc::now().timestamp(),
        },
        None,
    ));
    app.password_input.zeroize();
    app.create_password_confirm.zeroize();
}

/// Applies the outcome of a [`crate::jobs::Job::CreateVault`].
pub(crate) fn finish_create_vault(
    app: &mut crate::app::App,
    result: Result<crate::jobs::Opened, String>,
) {
    use zeroize::Zeroize;

    let opened = match result {
        Ok(opened) => opened,
        Err(e) => {
            app.create_password_error = fill(t().create_failed, &[("error", &core_message(&e))]);
            return;
        }
    };

    app.session_key = Some(opened.key);
    app.vault_uuid = opened.vault_uuid;
    app.vault_name = opened.vault_name;
    app.vault_name_input.clear();
    app.password_input.zeroize();
    app.create_password_confirm.zeroize();
    app.create_password_error.clear();
    app.create_vault_confirmed = false;
    app.lock_create_mode = false;
    app.lock_notice.clear();

    let al = opened.payload.autolock_minutes;
    app.vault = Some(*opened.payload);
    app.screen = crate::app::AppScreen::Main;
    app.autolock = crate::security::autolock::AutoLockTimer::new_with_minutes(al);
    // Acquire vault file lock for the newly created vault.
    app.set_vault_file_lock(crate::vault::storage::acquire_vault_file_lock());
    // `set_status` (not a bare assignment) so the toast is stamped with a time
    // and actually expires — assigning the field alone left it on screen for
    // the whole session, because the expiry check keys off the timestamp.
    app.set_status(t().status_vault_created);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `M-19` — no `expect` and no `unwrap` in this screen's production code.
    ///
    /// The lock screen is the one screen that is always shown: there is no way
    /// to use this application without passing through it. Under the release
    /// profile's `panic = "abort"` and with no panic hook, a panic here is a
    /// process abort **without destructors** — nothing wiped, on the screen
    /// where a password has just been typed.
    ///
    /// So the standard this file is held to is not "the panic is unreachable",
    /// which is what the logo's unwrap argued and which was true; it is that
    /// the production half of this file contains no way to panic deliberately
    /// at all. The project already applies that to the window icon in
    /// `main.rs::load_icon`, which decodes the same embedded-PNG case and
    /// downgrades to a blank icon rather than refusing to start.
    ///
    /// Test code is exempt and must be: an unwrap in a test is a failed
    /// assertion with a line number, which is exactly what a test wants. The
    /// split is the one `jobs::no_screen_derives_a_key` uses on these same
    /// files — everything above the first `#[cfg(test)]` at column 0.
    ///
    /// Whole-line comments are exempt too, as in every other scanner here,
    /// including the doc comment above: it has to be able to name the thing it
    /// is about.
    #[test]
    fn the_lock_screen_has_no_production_expect_or_unwrap() {
        let source = include_str!("lock_screen.rs");
        // The **panicking** forms, built by concatenation so this test does not
        // find itself. `unwrap_or`, `unwrap_or_else` and `unwrap_or_default`
        // are deliberately absent: they are the degradation this finding asks
        // for, not the failure — one of them is already in this file, reading a
        // timestamp out of a counter trailer and falling back to zero.
        let needles = [
            concat!(".exp", "ect("),
            concat!(".unw", "rap()"),
            concat!(".exp", "ect_err("),
            concat!(".unw", "rap_err()"),
            concat!("pan", "ic!("),
            concat!("unreach", "able!("),
            concat!("tod", "o!("),
            concat!("unimplem", "ented!("),
        ];
        let mut offenders = Vec::new();
        let mut reached_production = false;
        for (i, line) in source.lines().enumerate() {
            if line == "#[cfg(test)]" {
                break;
            }
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") || trimmed.starts_with('*') {
                continue;
            }
            if trimmed.starts_with("fn decode_logo(") {
                reached_production = true;
            }
            // An inline trailing comment is prose as well, so the line is cut
            // at the first `//`. No production line in this file carries one
            // inside a string literal; a scanner wrong in that direction would
            // be wrong in the harmless one, by failing.
            let code = trimmed.split("//").next().unwrap_or(trimmed);
            if needles.iter().any(|needle| code.contains(needle)) {
                offenders.push(format!("lock_screen.rs:{}: {trimmed}", i + 1));
            }
        }
        assert!(
            offenders.is_empty(),
            "M-19: the lock screen's production code can panic deliberately, \
             under `panic = \"abort\"` and with no panic hook, on the one screen \
             that is always shown — so the panic runs no destructor and wipes \
             nothing. Return an `Option` or a `Result` and degrade, the way \
             `main.rs::load_icon` does.\n  {}",
            offenders.join("\n  ")
        );
        // …and the scan is not vacuous: it reached the production half, where
        // the logo is decoded.
        assert!(
            reached_production,
            "the scan did not reach this file's production code"
        );
    }

    /// `M-19` — an undecodable logo yields a working screen without a logo.
    ///
    /// The failure itself cannot be produced here: `LOGO_PNG` is compiled in
    /// and decodes. What can be produced is the *state* a failed decode leaves,
    /// so the state is set by hand and both modes of the screen are then laid
    /// out whole. Before this change the equivalent of this test was an abort.
    #[test]
    fn the_lock_screen_renders_without_a_logo() {
        for create_mode in [false, true] {
            let ctx = crate::app::test_context();
            let mut app = crate::app::App::with_context(&ctx, None);
            app.lock_create_mode = create_mode;
            // The state an undecodable PNG leaves behind.
            app.logo = LogoState::Unavailable;

            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::Vec2::new(599.0, 414.0),
                )),
                ..Default::default()
            };
            // Two frames, as the layout tests do: the first settles fonts and
            // sizes, the second is the steady state.
            for _ in 0..2 {
                let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| show(ui, &mut app)));
            }

            // The screen laid out, and it laid out something: the password
            // controls are below where the wordmark would have been.
            assert!(
                ctx.globally_used_rect().height() > 0.0,
                "the lock screen laid nothing out without a logo \
                 (create_mode = {create_mode})"
            );

            // And the decode is not retried: the state is still `Unavailable`
            // rather than back at `Undecoded`, which is what stops a broken
            // PNG becoming a decode per frame on a screen that repaints
            // several times a second while a countdown runs.
            assert!(
                matches!(app.logo, LogoState::Unavailable),
                "a failed decode must be remembered, not retried every frame"
            );
        }
    }

    /// The unlock screen is a `stat` per second, not a `stat` per frame.
    ///
    /// This is the whole reason the poll carries a timestamp: the screen asks
    /// for a repaint five times a second whenever a countdown is running, and
    /// a check on every frame would put the filesystem in the render loop.
    #[test]
    fn the_vault_check_is_rate_limited_rather_than_per_frame() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.lock_create_mode = false;

        poll_for_a_missing_vault(&ctx, &mut app);
        let first = app.vault_presence_checked_at.expect("the first poll ran");

        // A second call in the same frame must not re-check.
        poll_for_a_missing_vault(&ctx, &mut app);
        assert_eq!(
            app.vault_presence_checked_at,
            Some(first),
            "the poll ran twice inside one interval"
        );

        // …and once the interval has passed, it must.
        app.vault_presence_checked_at = Instant::now().checked_sub(VAULT_POLL_INTERVAL * 2);
        poll_for_a_missing_vault(&ctx, &mut app);
        assert_ne!(
            app.vault_presence_checked_at,
            Instant::now().checked_sub(VAULT_POLL_INTERVAL * 2),
            "the poll did not run after its interval elapsed"
        );
    }

    /// Create mode does not poll: there is nothing there for a missing vault to
    /// change, and re-entering create mode would wipe what the user is typing.
    #[test]
    fn the_vault_check_leaves_create_mode_alone() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.lock_create_mode = true;

        poll_for_a_missing_vault(&ctx, &mut app);

        assert!(
            app.vault_presence_checked_at.is_none(),
            "create mode should not have touched the filesystem at all"
        );
        assert!(app.lock_create_mode);
    }

    /// A user with no vault file is put in create mode by the poll and kept
    /// there, so the recovery button they need most has to be on that screen.
    ///
    /// Losing the vault file is exactly when someone reaches for their backup;
    /// before this the only [Restore from Backup] was on the unlock screen,
    /// which the poll flips away from within a second of the file going.
    #[test]
    fn create_mode_offers_the_restore_button() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.lock_create_mode = true;

        let mut painted: Vec<String> = Vec::new();
        for _ in 0..2 {
            let out = crate::app::settled(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(599.0, 414.0),
                    )),
                    ..Default::default()
                },
                |ui| show(ui, &mut app),
            ));
            painted = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect();
        }

        assert!(
            painted.iter().any(|t| t == "Restore from Backup"),
            "create mode has no way to reach a backup: {painted:?}"
        );
        assert!(
            painted.iter().any(|t| t.contains("Back to sign in")),
            "create mode lost its way back: {painted:?}"
        );
    }

    /// The unlock screen offers [Restore from Backup], and that matters more now
    /// than it did.
    ///
    /// Backup and Restore left the Security dropdown for Settings → Data, and
    /// Settings needs an open vault. So while the vault is locked this button —
    /// with its twin on the create-vault screen above, and Ctrl+Shift+R — is the
    /// **only** route to Restore, which is the one route that matters to somebody
    /// who cannot open their vault at all.
    #[test]
    fn the_unlock_screen_offers_the_restore_button() {
        // A vault file has to be on disk, or `poll_for_a_missing_vault` flips
        // this screen into create mode on its first frame and the test would be
        // measuring the other screen. Its contents are never read here — the
        // poll asks only whether the path exists.
        let dir = crate::platform::redirect_vault_dir("unlock_restore_button");
        std::fs::write(dir.join(crate::vault::storage::VAULT_FILE), [0u8; 64]).unwrap();

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        assert!(
            !app.lock_create_mode,
            "this is the unlock screen, not create mode"
        );
        assert!(
            app.vault.is_none(),
            "Settings is unreachable here, which is the point"
        );

        let mut painted: Vec<String> = Vec::new();
        for _ in 0..2 {
            let out = crate::app::settled(ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::Vec2::new(599.0, 414.0),
                    )),
                    ..Default::default()
                },
                |ui| show(ui, &mut app),
            ));
            painted = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect();
        }

        assert!(
            painted.iter().any(|t| t == "Restore from Backup"),
            "the unlock screen has no way to reach a backup: {painted:?}"
        );
        assert!(
            painted.iter().any(|t| t == "Create New Vault"),
            "the unlock screen lost its other recovery button: {painted:?}"
        );
        assert!(
            !app.lock_create_mode,
            "the poll took the screen into create mode: {painted:?}"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // ── `R-06`: the screen behind the cryptographic self-test ────────────────

    /// Before the self-test has passed the screen is **drawn and inert**: the
    /// notice says why, the button says why, and nothing on it can reach a
    /// vault.
    ///
    /// This is the half of `R-06` option A that is observable here. The half
    /// that is not — that the window is on the screen while the derivation runs
    /// — is a property of `fn main` and the frame loop, and is recorded as a
    /// manual check.
    ///
    /// Every control is asserted, not only the new ones, because the failure to
    /// guard against is an *enabled* control: a password field that takes a
    /// secret, or a Restore button that reads a backup, under cryptography this
    /// build has not been shown to get right. `delay_active` covers the first
    /// and `show_recovery_actions`' `enabled` covers the other two, and they are
    /// different mechanisms, so both are read back.
    #[test]
    fn the_lock_screen_is_inert_until_the_self_test_has_passed() {
        // A vault file on disk, so that if the presence poll were *not* gated
        // this would flip into create mode and the assertions below would be
        // measuring the wrong screen.
        let dir = crate::platform::redirect_vault_dir("lock_screen_verifying");
        std::fs::write(dir.join(crate::vault::storage::VAULT_FILE), [0u8; 64]).unwrap();

        let ctx = crate::app::test_context();
        // `verifying`, not `with_context`: this is the state the application
        // itself constructs, before `App::finish_startup` has run.
        let mut app = crate::app::App::verifying(&ctx, None);
        assert_eq!(app.startup, crate::app::Startup::Verifying);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, LOCK_WIN)),
            ..Default::default()
        };
        let mut painted: Vec<String> = Vec::new();
        for _ in 0..2 {
            let out = crate::app::settled(ctx.run_ui(input.clone(), |ui| show(ui, &mut app)));
            painted = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect();
        }

        // The screen is drawn, and it says what it is waiting for.
        assert!(
            painted.iter().any(|t| t == verifying_notice()),
            "the verifying notice is not on the screen: {painted:?}"
        );
        assert!(
            painted.iter().any(|t| t == verifying_button()),
            "the primary button does not say why it is dead: {painted:?}"
        );
        assert!(
            !painted.iter().any(|t| t == "Open vault"),
            "the unlock button is live before the self-test has passed: {painted:?}"
        );
        // The notice names no single primitive: the gate covers six.
        for primitive in ["Argon2", "XChaCha", "HMAC", "HKDF", "X25519", "Ed25519"] {
            assert!(
                !verifying_notice().contains(primitive),
                "the verifying notice names {primitive}, which describes a gate \
                 that stopped existing at `M-05`: {:?}",
                verifying_notice()
            );
        }

        // The presence poll did not run, so it cannot have offered to create a
        // vault over a recovery that has not happened yet.
        assert!(
            !app.lock_create_mode,
            "the presence poll ran before the self-test: {painted:?}"
        );
        assert!(
            app.vault_presence_checked_at.is_none(),
            "the presence poll looked at the vault path before the self-test"
        );
        // …and `App::verifying` opened no vault file of its own, which is the
        // invariant itself rather than a proxy for it.
        assert!(app.lock_notice.is_empty(), "{:?}", app.lock_notice);
        assert_eq!(app.failed_attempts, 0);
        assert!(app.delay_until.is_none());

        // Ready, and the same screen comes back to life.
        app.finish_startup();
        assert_eq!(app.startup, crate::app::Startup::Ready);
        let mut painted: Vec<String> = Vec::new();
        for _ in 0..2 {
            let out = crate::app::settled(ctx.run_ui(input.clone(), |ui| show(ui, &mut app)));
            painted = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                        Some(t.galley.text().to_owned())
                    }
                    _ => None,
                })
                .collect();
        }
        assert!(
            painted.iter().any(|t| t == "Open vault"),
            "the screen did not come back to life once the self-test passed: {painted:?}"
        );
        assert!(
            !painted.iter().any(|t| t == verifying_notice()),
            "the verifying notice outlived the self-test: {painted:?}"
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // ── The create acknowledgement (disclaimer 1, 2026-12-07) ────────────────

    /// One frame of create mode with `events`, returning what was painted:
    /// each text run, and each filled rectangle that frames a text run, with
    /// its fill.
    fn create_frame(
        ctx: &egui::Context,
        app: &mut crate::app::App,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events,
            ..Default::default()
        };
        crate::app::settled(ctx.run_ui(input, |ui| show(ui, app)))
    }

    /// Where the text run containing `needle` was painted.
    fn painted_at(out: &egui::FullOutput, needle: &str) -> egui::Rect {
        out.shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if t.galley.text().contains(needle) => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{needle:?} was never painted"))
    }

    /// The fill of the smallest filled rectangle around `inner`: the
    /// primary button's, which is [`theme::DISABLED`] while it refuses clicks.
    fn fill_around(out: &egui::FullOutput, inner: egui::Rect) -> egui::Color32 {
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Rect(r) if r.rect.contains_rect(inner) => {
                    Some((r.rect.area(), r.fill))
                }
                _ => None,
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, fill)| fill)
            .expect("nothing is painted around the text")
    }

    /// `BUG-15`: Replace removes a link standing at the vault's name and does
    /// not overwrite the file it points at.
    #[cfg(unix)]
    #[test]
    fn replace_removes_a_link_without_touching_what_it_points_at() {
        let dir = crate::platform::redirect_vault_dir("bug15_replace_link");
        let elsewhere = dir.parent().unwrap().join("someone-elses-file.txt");
        std::fs::write(&elsewhere, b"not a vault, and not ours").unwrap();
        let link = dir.join(crate::vault::storage::VAULT_FILE);
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap();

        destroy_existing_vault().expect("the replace must succeed");

        assert!(
            std::fs::symlink_metadata(&link).is_err(),
            "the link is still there"
        );
        assert_eq!(
            std::fs::read(&elsewhere).unwrap(),
            b"not a vault, and not ours",
            "the file the link pointed at was overwritten"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// `BUG-14`: while a job is out — an unlock deriving, above all — neither
    /// recovery action answers a click, so a Create cannot destroy the vault the
    /// unlock is about to open.
    #[test]
    fn the_recovery_actions_are_dead_while_a_job_is_out() {
        let dir = crate::platform::redirect_vault_dir("bug14_recovery_while_busy");
        // Only its presence matters: it is what a Create would offer to replace.
        std::fs::write(dir.join(crate::vault::storage::VAULT_FILE), [0x5Au8; 64]).unwrap();
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.startup = crate::app::Startup::Ready;
        let labels = [
            crate::i18n::t().lock_create_new_vault,
            crate::i18n::t().lock_restore_from_backup,
        ];
        let _ = create_frame(&ctx, &mut app, Vec::new());
        let idle = create_frame(&ctx, &mut app, Vec::new());
        let idle_fills = labels.map(|label| fill_around(&idle, painted_at(&idle, label)));

        // An unlock that never reports: the worker's end is kept, never sent on.
        let (_worker, rx) = std::sync::mpsc::channel();
        app.pending = Some(crate::jobs::Pending::for_test(
            crate::jobs::Kind::Unlock,
            rx,
        ));
        let _ = create_frame(&ctx, &mut app, Vec::new());
        let out = create_frame(&ctx, &mut app, Vec::new());
        for (label, idle_fill) in labels.iter().zip(idle_fills) {
            assert_ne!(
                fill_around(&out, painted_at(&out, label)),
                idle_fill,
                "{label:?} is drawn live while an unlock is deriving"
            );
        }
        let create = painted_at(&out, crate::i18n::t().lock_create_new_vault).center();
        click_in_create(&ctx, &mut app, create);
        assert!(
            !app.show_replace_vault_confirm && !app.lock_create_mode,
            "Create answered a click behind a running unlock"
        );
        assert!(dir.join(crate::vault::storage::VAULT_FILE).exists());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A press and a release at `pos`, each in a frame of its own.
    fn click_in_create(ctx: &egui::Context, app: &mut crate::app::App, pos: egui::Pos2) {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = create_frame(ctx, app, vec![egui::Event::PointerMoved(pos)]);
        let _ = create_frame(ctx, app, vec![egui::Event::PointerMoved(pos), button(true)]);
        let _ = create_frame(ctx, app, vec![button(false)]);
    }

    /// `BUG-09`: the form's "is there a vault already?" fails closed. It used to
    /// ask whether the file could be *read*, so a vault over the size cap —
    /// like one held open by another process or denied by its ACL — counted as
    /// no vault, and the create went on to overwrite it.
    #[test]
    fn create_refuses_a_vault_it_cannot_read_rather_than_overwrite_it() {
        let dir = crate::platform::redirect_vault_dir("bug09_create_unreadable");
        let path = dir.join(crate::vault::storage::VAULT_FILE);
        // Sparse: as large as the cap refuses, at no cost in disk.
        let file = std::fs::File::create(&path).unwrap();
        file.set_len(crate::vault::format::MAX_VAULT_FILE_BYTES + 1)
            .unwrap();
        drop(file);
        assert!(
            crate::vault::storage::read_vault_bytes().is_err(),
            "the probe needs a vault the old check could not read"
        );

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.startup = crate::app::Startup::Ready;
        enter_create_mode(&mut app);
        app.vault_name_input = "test-1".to_owned();
        app.password_input = "Correct-Horse-9!".to_owned();
        app.create_password_confirm = "Correct-Horse-9!".to_owned();
        attempt_create(&ctx, &mut app);

        assert!(app.pending.is_none(), "a create was started over a vault");
        assert_eq!(app.create_password_error, crate::i18n::t().create_exists);
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            crate::vault::format::MAX_VAULT_FILE_BYTES + 1,
            "the existing file was touched"
        );
    }

    /// Disclaimer 1: [Create vault] does nothing until the acknowledgement —
    /// "nobody can recover this vault without the master password" — is ticked
    /// by hand; the box starts unticked on every entry
    /// to create mode and on the way out of it; and it is kept nowhere but in
    /// `App::create_vault_confirmed`, so nothing that is written to disk can
    /// carry it into another visit.
    ///
    /// The pattern is the Delete-leftover-files window's
    /// (`dialogs::tests::the_leftover_window_counts_lists_and_offers_to_delete`):
    /// the button is dead until the box is ticked, and the tick is reset on
    /// every opening.
    #[test]
    fn the_create_acknowledgement_gates_creation_and_is_never_kept() {
        let dir = crate::platform::redirect_vault_dir("create_acknowledgement");
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.startup = crate::app::Startup::Ready;
        // A box left ticked by an earlier visit is not carried in.
        app.create_vault_confirmed = true;
        enter_create_mode(&mut app);
        assert!(
            !app.create_vault_confirmed,
            "create mode opened with the acknowledgement already ticked"
        );
        // Every other condition met: only the box stands between the user and
        // a new vault.
        app.vault_name_input = "test-1".to_owned();
        app.password_input = "Correct-Horse-9".to_owned();
        app.create_password_confirm = "Correct-Horse-9".to_owned();
        let _ = create_frame(&ctx, &mut app, Vec::new());
        let out = create_frame(&ctx, &mut app, Vec::new());
        let label = crate::i18n::t().create_understand;
        assert!(label.contains("nobody can recover this vault"), "{label}");
        let button = painted_at(&out, crate::i18n::t().create_vault_button);
        assert_eq!(
            fill_around(&out, button),
            theme::DISABLED,
            "[Create vault] is live with the acknowledgement unticked"
        );
        click_in_create(&ctx, &mut app, button.center());
        assert!(
            app.pending.is_none(),
            "a click on [Create vault] started a job with the box unticked"
        );

        // Ticked by a click on its own sentence, the button comes alive.
        let tick = painted_at(&out, label).center();
        click_in_create(&ctx, &mut app, tick);
        assert!(app.create_vault_confirmed, "the click did not tick the box");
        let out = create_frame(&ctx, &mut app, Vec::new());
        assert_ne!(
            fill_around(&out, painted_at(&out, crate::i18n::t().create_vault_button)),
            theme::DISABLED,
            "[Create vault] stayed dead with the acknowledgement ticked"
        );

        // Leaving unticks it; coming back finds it unticked.
        leave_create_mode(&mut app);
        assert!(!app.create_vault_confirmed, "leaving kept the tick");
        app.create_vault_confirmed = true;
        enter_create_mode(&mut app);
        assert!(!app.create_vault_confirmed, "re-entering kept the tick");

        // Kept nowhere else: no module that writes anything to disk — the
        // vault format and its storage, the language preference, the machine
        // store, backups — names the flag or the sentence.
        for file in [
            "vault/format.rs",
            "vault/storage.rs",
            "vault/recovery.rs",
            "i18n/pref.rs",
            "platform/mod.rs",
            "platform/machine_store.rs",
            "backup/mod.rs",
            "backup/restore.rs",
            "jobs.rs",
        ] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join(file);
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            for name in ["create_vault_confirmed", "create_understand"] {
                assert!(
                    !source.contains(name),
                    "src/{file} names `{name}`: the acknowledgement must not be stored"
                );
            }
        }
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// `N3` (2026-12-15): a vault made through Create new vault has
    /// screen-capture protection **on** — in the session it opens into and in
    /// the file it wrote — with nothing set by the user.
    ///
    /// Driven through the create screen's own button and the real
    /// `Job::CreateVault`, then decoded from the disk, so what is pinned is the
    /// default the one creation path writes, not a value set at display time.
    #[test]
    fn a_vault_made_through_create_has_capture_protection_on() {
        let dir = crate::platform::redirect_vault_dir("create_capture_on");
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.startup = crate::app::Startup::Ready;
        enter_create_mode(&mut app);
        app.vault_name_input = "test-1".to_owned();
        app.password_input = "Correct-Horse-9".to_owned();
        app.create_password_confirm = "Correct-Horse-9".to_owned();
        app.create_vault_confirmed = true;
        let _ = create_frame(&ctx, &mut app, Vec::new());
        let out = create_frame(&ctx, &mut app, Vec::new());
        let button = painted_at(&out, crate::i18n::t().create_vault_button);
        click_in_create(&ctx, &mut app, button.center());
        assert!(app.pending.is_some(), "[Create vault] started no job");
        app.settle_pending_job(&ctx);

        assert_eq!(
            app.screen,
            crate::app::AppScreen::Main,
            "{}",
            app.create_password_error
        );
        assert!(
            app.capture_protection_wanted(),
            "a new vault opened with screen-capture protection off"
        );
        // Through the test-only `decode_for_stress`, as the stress harness
        // reads a vault back: this file is not one of the authorized decode
        // call sites (`security::attempts`), and a test is no reason to add it.
        let bytes = std::fs::read(dir.join(crate::vault::storage::VAULT_FILE)).unwrap();
        let Ok(crate::vault::storage::UnlockResult::Real { payload, .. }) =
            crate::vault::storage::decode_for_stress(b"Correct-Horse-9", &bytes)
        else {
            panic!("the new vault on disk did not open")
        };
        assert!(
            payload.screen_capture_protection,
            "the new vault file holds protection off"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    // ── Layout stability (Phase 3) ───────────────────────────────────────────

    /// The window the lock screen is laid out for.
    const LOCK_WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

    /// Renders two frames of the lock screen with `app` in whatever state
    /// `prepare` leaves it, and returns every text run painted with the
    /// rectangle it landed in.
    fn lock_frame(prepare: impl FnOnce(&mut crate::app::App)) -> Vec<(String, egui::Rect)> {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        prepare(&mut app);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, LOCK_WIN)),
            ..Default::default()
        };
        // Two frames: the first loads the logo texture and settles the layout.
        let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| show(ui, &mut app)));
        let out = crate::app::settled(ctx.run_ui(input, |ui| show(ui, &mut app)));

        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => Some((
                    t.galley.text().to_owned(),
                    t.galley.rect.translate(t.pos.to_vec2()),
                )),
                _ => None,
            })
            .collect()
    }

    /// Where a painted run whose text contains `needle` landed.
    fn find(painted: &[(String, egui::Rect)], needle: &str) -> egui::Rect {
        painted
            .iter()
            .find(|(t, _)| t.contains(needle))
            .unwrap_or_else(|| panic!("{needle:?} was never painted: {painted:?}"))
            .1
    }

    /// The two recovery buttons at the bottom of the unlock screen do not move,
    /// whatever the screen is currently saying above them.
    ///
    /// This is the bug: every line on this screen that is only there some of
    /// the time — the recovery notice, "Wrong password.", the lockout warning —
    /// was added to the layout when it appeared and removed when it did not, so
    /// each one pushed [Restore from Backup] and [Create New Vault] further
    /// down a window that cannot scroll and cannot be resized. Three failures
    /// in was enough to have them half off the bottom of it.
    #[test]
    fn the_unlock_screen_does_not_move_when_it_has_something_to_say() {
        let quiet = lock_frame(|_| {});
        let baseline = find(&quiet, "Restore from Backup");

        for (label, prepare) in [
            (
                "a recovery notice",
                Box::new(|app: &mut crate::app::App| {
                    app.lock_notice = crate::vault::recovery::recovery_notice(
                        &crate::vault::recovery::Recovered {
                            saved_at: "2026-09-15 11:42 UTC".to_owned(),
                            preserved: None,
                        },
                    );
                }) as Box<dyn FnOnce(&mut crate::app::App)>,
            ),
            (
                "a rejected password",
                Box::new(|app: &mut crate::app::App| {
                    app.lock_error = crate::vault::error::ERR_WRONG_PASSWORD.to_owned();
                    app.failed_attempts = 1;
                }),
            ),
            (
                "the lockout warning",
                Box::new(|app: &mut crate::app::App| {
                    app.failed_attempts = crate::security::attempts::MAX_DELAY_TIER - 1;
                }),
            ),
            (
                "the longest error it can show, with the warning under it",
                Box::new(|app: &mut crate::app::App| {
                    app.lock_error = crate::vault::error::ERR_MALFORMED.to_owned();
                    app.lock_notice = crate::vault::recovery::recovery_notice(
                        &crate::vault::recovery::Recovered {
                            saved_at: "2026-09-15 11:42 UTC".to_owned(),
                            preserved: None,
                        },
                    );
                    app.failed_attempts = crate::security::attempts::MAX_DELAY_TIER - 1;
                }),
            ),
        ] {
            let painted = lock_frame(prepare);
            let moved = find(&painted, "Restore from Backup");
            assert_eq!(
                moved, baseline,
                "the recovery buttons moved when the screen showed {label}"
            );
            assert!(
                LOCK_WIN.y >= moved.max.y,
                "the recovery buttons are off the bottom of the window with {label}: {moved:?}"
            );
        }
    }

    /// …and the same for create mode, which is the taller of the two and the
    /// one the report named: typing a password brings the strength meter into
    /// existence, and a mismatched confirmation brings an error line with it.
    #[test]
    fn the_create_screen_does_not_move_as_it_is_filled_in() {
        let empty = lock_frame(|app| app.lock_create_mode = true);
        let baseline = find(&empty, "Back to sign in");

        for (label, prepare) in [
            (
                "a password typed",
                Box::new(|app: &mut crate::app::App| {
                    app.lock_create_mode = true;
                    app.vault_name_input = "my-vault".to_owned();
                    app.password_input = "Correct-Horse-9".to_owned();
                }) as Box<dyn FnOnce(&mut crate::app::App)>,
            ),
            (
                "the acknowledgement checked",
                Box::new(|app: &mut crate::app::App| {
                    app.lock_create_mode = true;
                    app.vault_name_input = "my-vault".to_owned();
                    app.password_input = "Correct-Horse-9".to_owned();
                    app.create_password_confirm = "Correct-Horse-9".to_owned();
                    app.create_vault_confirmed = true;
                }),
            ),
            (
                "an error under the checkbox",
                Box::new(|app: &mut crate::app::App| {
                    app.lock_create_mode = true;
                    app.vault_name_input = "my-vault".to_owned();
                    app.password_input = "Correct-Horse-9".to_owned();
                    app.create_password_confirm = "something-else".to_owned();
                    app.create_vault_confirmed = true;
                    app.create_password_error = crate::i18n::t().create_name_invalid.to_owned();
                }),
            ),
        ] {
            let painted = lock_frame(prepare);
            let moved = find(&painted, "Back to sign in");
            assert_eq!(
                moved, baseline,
                "the bottom links moved when create mode had {label}"
            );
            assert!(
                LOCK_WIN.y >= moved.max.y,
                "the bottom links are off the bottom of the window with {label}: {moved:?}"
            );
        }
    }

    /// One password per policy sentence the Create screen can show.
    /// "Abcdefgh1!aaa" since pre-release pass A: the repeat rule's (1.1).
    const POLICY_REFUSALS: [&str; 4] = [
        "short",
        "alllowercaseletters",
        "ALLUPPERCASELETTERS1!",
        "Abcdefgh1!aaa",
    ];

    /// Every string these screens can put in a reserved slot fits the slot.
    ///
    /// The slots clip, so a message that did not fit would be painted short
    /// rather than pushing the layout — which is the right failure mode at
    /// runtime and the wrong one to find out about from a screenshot. This lays
    /// each message out at the width its slot is given and compares the height
    /// the font system actually returns against the height the slot reserves.
    #[test]
    fn every_message_fits_the_slot_reserved_for_it() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        // Fonts do not exist until the context has run a pass, and this asks
        // the font system to lay text out rather than painting any.
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &mut app);
        }));

        // Height the galley actually takes, and the height the slot gives it.
        let measure = |text: &str, font: f32, width: f32, rows: usize| -> (f32, f32) {
            let needed = ctx
                .fonts_mut(|f| {
                    f.layout(
                        text.to_owned(),
                        egui::FontId::proportional(font),
                        theme::TEXT_PRIMARY,
                        width,
                    )
                })
                .rect
                .height();
            let budget = crate::ui::row_budget(
                ctx.fonts_mut(|f| f.row_height(&egui::FontId::proportional(font))),
                rows,
            );
            (needed, budget)
        };

        let check = |what: &str, text: &str, font: f32, width: f32, rows: usize| {
            let (needed, budget) = measure(text, font, width, rows);
            assert!(
                needed <= budget,
                "{what}: {text:?} needs {needed} px but its slot reserves {budget} \
                 ({rows} row(s) at {font} px)"
            );
        };

        // The recovery notice, in the 286 px the inputs are given. The
        // timestamp is the real one `recovery::last_written_label` produces.
        let notice = crate::vault::recovery::recovery_notice(&crate::vault::recovery::Recovered {
            saved_at: "2026-09-15 11:42 UTC".to_owned(),
            preserved: None,
        });
        // `R-06`: the verifying notice shares that slot — it is the only other
        // thing that can be in it — so it is held to the same budget. If it
        // ever needs a second line, that is a line this screen has to find
        // rather than borrow from the password box below it.
        for (what, text) in [
            ("the recovery notice", notice.as_str()),
            ("the verifying notice", verifying_notice()),
        ] {
            check(what, text, NOTICE_FONT, INPUT_W, NOTICE_ROWS);
        }

        // The unlock screen's error line, across the window.
        for message in [
            crate::vault::error::ERR_WRONG_PASSWORD,
            crate::vault::error::ERR_MALFORMED,
            crate::vault::error::ERR_LEGACY_FORMAT,
            crate::vault::error::ERR_VAULT_DAMAGED,
            crate::security::attempts::ERR_UNCHARGEABLE,
            crate::security::attempts::ERR_NOT_A_CONTAINER,
            crate::vault::recovery::ERR_INTERRUPTED_SAVE_NOT_MOVED,
            crate::vault::recovery::NOTICE_PROMOTION_DECLINED,
            // `BUG-18`: Restore's refusals, which the lock screen now shows here.
            crate::i18n::t().err_restore_from_live_vault,
            crate::i18n::t().status_legacy_file,
            crate::i18n::t().status_malformed_file,
        ] {
            check(
                "the unlock error",
                message,
                ERROR_FONT,
                LOCK_WIN.x,
                ERROR_ROWS,
            );
        }

        // The lockout warning under it, at both counts that produce one.
        for left in [1, 2] {
            let warning = crate::ui::dialogs::lockout_warning(
                crate::security::attempts::MAX_DELAY_TIER - left,
            )
            .expect("a count inside the warning band");
            check(
                "the lockout warning",
                &warning,
                crate::ui::dialogs::LOCKOUT_WARNING_FONT,
                LOCK_WIN.x,
                WARNING_ROWS,
            );
        }

        // Create mode's error line — every message `attempt_create` can set.
        for message in [
            "Vault name is required",
            crate::i18n::t().create_name_invalid,
            "Passwords do not match",
            "Vault already exists. Unlock it with your password.",
        ] {
            check(
                "the create-vault error",
                message,
                CREATE_ERROR_FONT,
                LOCK_WIN.x,
                CREATE_ERROR_ROWS,
            );
        }
        // …including the password-policy sentences, which come from the one
        // validator every "choose a password" box is gated on.
        for bad in POLICY_REFUSALS {
            if let Some(message) = crate::ui::dialogs::validate_password(bad) {
                check(
                    "a password-policy refusal",
                    &message,
                    CREATE_ERROR_FONT,
                    LOCK_WIN.x,
                    CREATE_ERROR_ROWS,
                );
            }
        }
    }

    /// What the lock screen says about work the lock found unfinished fits its
    /// slot in every language: that the text was kept and the title was not
    /// (`BUG-35`), that no file was saved (`SEC-03`), and that nothing could be
    /// written, with the longest reasons a save gives.
    ///
    /// These are the sentences that say what was lost, so the slot clipping the
    /// end of one would hide the reason itself. The slot is the error's and the
    /// lockout warning's together: a vault that was open has no failed attempts
    /// outstanding, so the warning is not there to share it.
    #[test]
    fn what_became_of_an_edit_at_a_lock_fits_in_every_language() {
        use crate::i18n::{core_message, fill, Lang};

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        // Fonts do not exist until the context has run a pass.
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &mut app);
        }));
        let font = egui::FontId::proportional(ERROR_FONT);
        for lang in Lang::ALL {
            crate::i18n::set(lang);
            let t = crate::i18n::t();
            let mut sentences: Vec<String> = [
                crate::notes::model::NoteError::TitleEmpty,
                crate::notes::model::NoteError::DuplicateTitle,
            ]
            .iter()
            .map(|e| fill(t.lock_title_not_saved, &[("reason", &core_message(e))]))
            .collect();
            sentences.push(t.lock_file_window_open.to_owned());
            // Windows words its own errors in its own language; this is the
            // longest of the ones a held file gives.
            for error in [
                crate::vault::storage::ERR_VAULT_REWRITTEN_SINCE_OPENED,
                "atomic rename failed: \u{41F}\u{440}\u{43E}\u{446}\u{435}\u{441}\u{441} \
                 \u{43D}\u{435} \u{43C}\u{43E}\u{436}\u{435}\u{442} \u{43F}\u{43E}\u{43B}\
                 \u{443}\u{447}\u{438}\u{442}\u{44C} \u{434}\u{43E}\u{441}\u{442}\u{443}\
                 \u{43F} \u{43A} \u{444}\u{430}\u{439}\u{43B}\u{443} (os error 32)",
            ] {
                let status = fill(t.status_save_error, &[("error", &core_message(error))]);
                sentences.push(fill(t.lock_unsaved_not_saved, &[("reason", &status)]));
            }
            for sentence in sentences {
                let needed = ctx
                    .fonts_mut(|f| {
                        f.layout(
                            sentence.clone(),
                            font.clone(),
                            theme::TEXT_PRIMARY,
                            LOCK_WIN.x,
                        )
                    })
                    .rect
                    .height();
                let budget = crate::ui::row_budget(
                    ctx.fonts_mut(|f| f.row_height(&font)),
                    ERROR_ROWS + WARNING_ROWS,
                );
                assert!(
                    needed <= budget,
                    "{lang:?}: {sentence:?} needs {needed} px and its slot reserves {budget}"
                );
            }
        }
        crate::i18n::set(Lang::En);
    }

    /// The line a declined promotion leaves on the screen fits the slot the
    /// screen reserves for it.
    ///
    /// Measured the same way `every_message_fits_the_slot_reserved_for_it`
    /// measures the rest, and kept separate so that test is untouched: the slots
    /// clip, so a line that does not fit is painted short at runtime and looks
    /// like a truncated sentence rather than a layout bug.
    #[test]
    fn the_declined_promotion_line_fits_the_error_slot() {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        // Fonts do not exist until the context has run a pass.
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &mut app);
        }));
        let text = crate::vault::recovery::NOTICE_PROMOTION_DECLINED;
        let needed = ctx
            .fonts_mut(|f| {
                f.layout(
                    text.to_owned(),
                    egui::FontId::proportional(ERROR_FONT),
                    theme::TEXT_PRIMARY,
                    LOCK_WIN.x,
                )
            })
            .rect
            .height();
        let budget = crate::ui::row_budget(
            ctx.fonts_mut(|f| f.row_height(&egui::FontId::proportional(ERROR_FONT))),
            ERROR_ROWS,
        );
        assert!(
            needed <= budget,
            "the declined-promotion line needs {needed} px but its slot reserves {budget}"
        );
    }

    /// One second, not "some interval" — the value is load-bearing in both
    /// directions and a change to it should be a deliberate edit here too.
    #[test]
    fn the_poll_interval_is_one_second() {
        assert_eq!(VAULT_POLL_INTERVAL, Duration::from_secs(1));
    }

    /// The short pauses keep their explanation; the ten-minute and eight-hour
    /// ones are their own message.
    ///
    /// The ordering is what is asserted, not the numbers: every tier below
    /// [`SILENT_ERROR_DELAY_SECS`] keeps the "Wrong password." line and every
    /// tier at or above it replaces it with the countdown alone. The short tier
    /// (2 s rising to 11 s since 2026-12-19) stays on the near side of the
    /// boundary, which is the half of that change this test is here to hold.
    #[test]
    fn only_the_short_delay_keeps_the_wrong_password_line() {
        use crate::security::attempts::delay_secs;
        for n in 1..=10 {
            assert!(
                delay_secs(n) < SILENT_ERROR_DELAY_SECS,
                "failure {n} would hide the reason"
            );
        }
        for n in [11, 12, 15, 16, 17] {
            assert!(
                delay_secs(n) >= SILENT_ERROR_DELAY_SECS,
                "failure {n} would show a stale error over its countdown"
            );
        }
    }

    /// The eight-hour countdown resumes where it left off across a relaunch:
    /// it is anchored to the persisted time of the last failure, not to an
    /// `Instant` that dies with the process.
    #[test]
    fn the_long_countdown_resumes_after_a_relaunch() {
        use crate::security::attempts::AttemptState;
        const EIGHT_HOURS: u64 = 28_800;
        const EIGHT_HOURS_I64: i64 = 28_800;
        let state = AttemptState {
            count: crate::security::attempts::MAX_DELAY_TIER,
            last_fail_at: 1_700_000_000,
        };
        // Nothing elapsed: the whole delay is outstanding.
        assert_eq!(state.remaining_delay(1_700_000_000).as_secs(), EIGHT_HOURS);
        // Two hours later, six remain — the relaunch case.
        assert_eq!(
            state.remaining_delay(1_700_000_000 + 7_200).as_secs(),
            EIGHT_HOURS - 7_200
        );
        // Past the end, nothing is owed.
        assert_eq!(
            state
                .remaining_delay(1_700_000_000 + EIGHT_HOURS_I64)
                .as_secs(),
            0
        );
        assert_eq!(
            state
                .remaining_delay(1_700_000_000 + EIGHT_HOURS_I64 + 99)
                .as_secs(),
            0
        );
    }
}

// ── Startup recovery, end to end ─────────────────────────────────────────────

#[cfg(test)]
mod recovery_tests {
    use super::*;
    use crate::notes::model::VaultPayload;
    use crate::vault::storage::{encode_vault_with_password, EncodeOptions, VAULT_FILE, VAULT_TMP};

    const PASS: &[u8] = b"CorrectHorse1!Battery";
    const UUID: [u8; 16] = [0x42u8; 16];

    fn a_vault(note: &str) -> Vec<u8> {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], note, "content", 1_700_000_000)
            .unwrap();
        encode_vault_with_password(PASS, &payload, &EncodeOptions::plain(UUID, Some("V"))).unwrap()
    }

    /// Startup recovers an interrupted save, before anything else reads the
    /// vault, and reports it.
    ///
    /// The ordering is the point. `App::with_context` seeds the failed-attempt
    /// counter from the trailer inside the vault file a few lines after
    /// recovery runs, so recovery has to have finished first or the seed
    /// describes a file that is about to be replaced.
    #[test]
    fn startup_recovers_an_interrupted_save_and_says_so() {
        let dir = crate::platform::redirect_vault_dir("startup_recovery");

        let complete = a_vault("Recovered note");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
        // Exactly what an interrupted `atomic_write` leaves behind.
        std::fs::write(dir.join(VAULT_FILE), vec![0u8; complete.len()]).unwrap();

        let ctx = crate::app::test_context();
        let app = crate::app::App::with_context(&ctx, None);

        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), complete);
        assert!(!dir.join(VAULT_TMP).exists());
        assert!(
            app.lock_notice.contains("interrupted"),
            "the user must be told: {:?}",
            app.lock_notice
        );
        // The counter was seeded from the recovered file, which carries no
        // trailer — not from the zeros that were there a moment earlier.
        assert_eq!(app.failed_attempts, 0);
        assert!(app.delay_until.is_none());
        // The damaged file was kept, and Settings will offer to remove it.
        assert_eq!(
            crate::backup::restore::leftover_vault_files_in(&dir).len(),
            1
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `BUG-28`: a save interrupted while the application runs is recovered by
    /// the next unlock, not only by the next startup. The rename was refused, so
    /// the live file is what the scrub left of it and the vault is beside it; the
    /// password typed for it opens it. It used to be answered with "the vault file
    /// is damaged, restore from a backup".
    #[test]
    fn an_unlock_recovers_a_save_interrupted_since_startup() {
        for password in [std::str::from_utf8(PASS).unwrap(), "WrongPass1!xyz"] {
            let dir = crate::platform::redirect_vault_dir("unlock_recovery");
            std::fs::write(dir.join(VAULT_FILE), a_vault("Before the save")).unwrap();
            let ctx = crate::app::test_context();
            let mut app = crate::app::App::with_context(&ctx, None);
            assert!(app.lock_notice.is_empty());

            let complete = a_vault("After the save");
            std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
            std::fs::write(dir.join(VAULT_FILE), vec![0u8; complete.len()]).unwrap();
            app.password_input = password.to_owned();
            attempt_unlock(&ctx, &mut app);
            assert!(
                app.lock_notice.contains("interrupted"),
                "the user must be told: {:?}",
                app.lock_notice
            );
            app.settle_pending_job(&ctx);

            assert!(!dir.join(VAULT_TMP).exists(), "the save did not move");
            let kept = crate::backup::restore::leftover_vault_files_in(&dir);
            assert_eq!(kept.len(), 1, "the damaged file must be kept: {kept:?}");
            let live = std::fs::read(dir.join(VAULT_FILE)).unwrap();
            if password.as_bytes() == PASS {
                assert_eq!(
                    app.screen,
                    crate::app::AppScreen::Main,
                    "{}",
                    app.lock_error
                );
                assert_eq!(app.vault.as_ref().unwrap().notes[0].title, "After the save");
                assert_eq!(live, complete, "the right password was charged");
            } else {
                // The attempt is charged to the file it was tried against.
                assert_eq!(app.lock_error, crate::vault::error::ERR_WRONG_PASSWORD);
                assert_eq!(app.failed_attempts, 1);
                assert!(live.starts_with(&complete) && live.len() > complete.len());
            }
            drop(app);
            let _ = std::fs::remove_dir_all(dir.parent().unwrap());
        }
    }

    /// `BUG-28`: with the live file gone, a complete temp file is the vault. The
    /// poll puts it in place instead of moving to the create screen, and a
    /// fragment, which nothing can open, still means there is no vault.
    #[test]
    fn the_presence_poll_does_not_offer_a_new_vault_over_an_interrupted_save() {
        let dir = crate::platform::redirect_vault_dir("poll_recovery");
        let complete = a_vault("The interrupted save");
        std::fs::write(dir.join(VAULT_FILE), &complete).unwrap();
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);

        std::fs::rename(dir.join(VAULT_FILE), dir.join(VAULT_TMP)).unwrap();
        app.vault_presence_checked_at = None;
        poll_for_a_missing_vault(&ctx, &mut app);
        assert!(
            !app.lock_create_mode,
            "the vault was taken for a missing one"
        );
        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), complete);
        assert!(
            app.lock_notice.contains("interrupted"),
            "{}",
            app.lock_notice
        );

        std::fs::remove_file(dir.join(VAULT_FILE)).unwrap();
        std::fs::write(dir.join(VAULT_TMP), &complete[..complete.len() - 1]).unwrap();
        app.vault_presence_checked_at = None;
        poll_for_a_missing_vault(&ctx, &mut app);
        assert!(app.lock_create_mode, "there is no vault here any more");
        assert!(app.lock_notice.is_empty());
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A healthy vault at startup is left completely alone, and says nothing.
    #[test]
    fn startup_says_nothing_when_there_was_nothing_to_recover() {
        let dir = crate::platform::redirect_vault_dir("startup_healthy");
        let live = a_vault("The real vault");
        std::fs::write(dir.join(VAULT_FILE), &live).unwrap();

        let ctx = crate::app::test_context();
        let app = crate::app::App::with_context(&ctx, None);

        assert!(app.lock_notice.is_empty(), "{:?}", app.lock_notice);
        assert_eq!(std::fs::read(dir.join(VAULT_FILE)).unwrap(), live);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The charge is on disk **before** the derivation starts.
    ///
    /// SECURITY — this is the ordering the whole throttle rests on, and moving
    /// the derivation to a worker is exactly the change that could have broken
    /// it quietly. It is tested directly rather than by looking at the final
    /// counter: `attempt_unlock` returns as soon as the job is spawned, so
    /// reading the trailer at that moment answers "was the guess recorded
    /// before the work that tests it began?" — and it answers deterministically,
    /// because nothing the worker does touches the trailer.
    ///
    /// If the charge ever moved onto the worker, or after the outcome, this
    /// test would read zero.
    #[test]
    fn the_attempt_is_charged_before_the_derivation_starts() {
        let dir = crate::platform::redirect_vault_dir("charge_before_derive");
        let live = a_vault("The real vault");
        std::fs::write(dir.join(VAULT_FILE), &live).unwrap();

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let path = dir.join(VAULT_FILE);
        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: None,
        };
        assert_eq!(
            crate::security::attempts::read_state(&path, &key)
                .unwrap()
                .count,
            0,
            "the fixture starts unthrottled"
        );

        app.password_input = "WrongPass1!xyz".to_string();
        attempt_unlock(&ctx, &mut app);

        // The derivation has not finished — and on any realistic machine has
        // barely begun — but the guess is already recorded.
        assert!(
            app.pending.is_some(),
            "the job must still be out for this test to mean anything"
        );
        assert_eq!(
            crate::security::attempts::read_state(&path, &key)
                .unwrap()
                .count,
            1,
            "the attempt must be on disk before the derivation that tests it"
        );

        app.settle_pending_job(&ctx);
        assert_eq!(app.failed_attempts, 1);

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A failure that is not a guess is refunded, and the refund happens on the
    /// UI thread after the job — never alongside the charge.
    ///
    /// The hardware category is the one that matters: reaching it proves the
    /// password was right, so charging for it would walk a user with an absent
    /// TPM up the schedule for typing the correct password.
    #[test]
    fn a_hardware_failure_is_charged_and_then_refunded() {
        let dir = crate::platform::redirect_vault_dir("hardware_refund");

        // A vault bound to hardware this machine does not have.
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x01u8; 16], "Bound", "content", 1_700_000_000)
            .unwrap();
        let bound = encode_vault_with_password(
            PASS,
            &payload,
            &crate::vault::storage::EncodeOptions {
                vault_uuid: UUID,
                vault_name: Some("V"),
                tpm: crate::vault::storage::Tpm::Bound {
                    key_name: "12345678-1234-1234-1234-123456789abc",
                    blob: &[0xBBu8; 256],
                    supplement: &[0xAAu8; 32],
                },
            },
        )
        .unwrap();
        std::fs::write(dir.join(VAULT_FILE), &bound).unwrap();

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let path = dir.join(VAULT_FILE);

        app.password_input = String::from_utf8(PASS.to_vec()).unwrap();
        attempt_unlock(&ctx, &mut app);

        // Charged first, unconditionally — the screen cannot know yet.
        let supplement = None;
        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: supplement,
        };
        assert_eq!(
            crate::security::attempts::read_state(&path, &key)
                .unwrap()
                .count,
            1,
            "the charge is taken before the category is known"
        );

        app.settle_pending_job(&ctx);

        // …and given back, because the category says this was not a guess.
        assert_eq!(app.failed_attempts, 0);
        assert!(app.delay_until.is_none());
        assert_eq!(
            crate::security::attempts::read_state(&path, &key)
                .unwrap()
                .count,
            0,
            "a correct password refused by hardware must cost nothing"
        );
        assert!(
            app.lock_error.contains("TPM") || app.lock_error.contains("hardware-bound"),
            "{}",
            app.lock_error
        );

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A damaged body is charged, and then the charge is put **back** rather than
    /// cleared — the third answer the rule has, and the one G-08 needed.
    ///
    /// The sequencing is the same as the hardware refund above: charged on the UI
    /// thread before the derivation, given back on the UI thread after the job.
    /// What differs is what "given back" means. The counter is seeded to two
    /// failures first, so that clearing and restoring are distinguishable at all:
    /// a refund would leave 0, and the rule requires 2 — the password is proved,
    /// so this attempt is not charged, but the two before it are not explained by
    /// that and their tier still stands.
    #[test]
    fn a_damaged_body_is_charged_and_then_given_back() {
        let dir = crate::platform::redirect_vault_dir("damaged_body_give_back");
        let path = dir.join(VAULT_FILE);

        // A vault whose header is intact and whose body is not: a torn write.
        let mut torn = a_vault("The real vault");
        torn[crate::vault::format::HEADER_LEN..].fill(0);
        std::fs::write(&path, &torn).unwrap();

        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: None,
        };
        for _ in 0..2 {
            crate::security::attempts::increment(&path, &key).unwrap();
        }
        let before = std::fs::read(&path).unwrap();
        let seeded = crate::security::attempts::read_state(&path, &key).unwrap();
        assert_eq!(seeded.count, 2);

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.delay_until = None;
        app.password_input = String::from_utf8(PASS.to_vec()).unwrap();
        attempt_unlock(&ctx, &mut app);

        // Charged first, unconditionally — the screen cannot know yet.
        assert_eq!(
            crate::security::attempts::read_state(&path, &key)
                .unwrap()
                .count,
            3,
            "the charge is taken before the category is known"
        );

        app.settle_pending_job(&ctx);

        // Given back, to the byte, and the two failures before it still stand.
        assert_eq!(app.failed_attempts, 2, "the earlier count was cleared");
        assert_eq!(
            crate::security::attempts::read_state(&path, &key).unwrap(),
            seeded,
            "the trailer is not the one that was there"
        );
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(
            app.lock_error,
            crate::vault::error::ERR_VAULT_DAMAGED,
            "the screen does not say the password was right"
        );
        assert!(app.vault.is_none(), "a damaged vault opened");

        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// A second unlock cannot start while one is out, so a charge and a refund
    /// can never interleave.
    #[test]
    fn a_second_unlock_cannot_start_while_one_is_running() {
        let dir = crate::platform::redirect_vault_dir("one_job_at_a_time");
        std::fs::write(dir.join(VAULT_FILE), a_vault("The real vault")).unwrap();

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);

        app.password_input = "WrongPass1!xyz".to_string();
        attempt_unlock(&ctx, &mut app);
        assert!(app.pending.is_some());

        let path = dir.join(VAULT_FILE);
        let key = crate::security::attempts::TrailerKey {
            vault_uuid: &UUID,
            tpm_supplement: None,
        };
        assert_eq!(
            crate::security::attempts::read_state(&path, &key)
                .unwrap()
                .count,
            1
        );

        // A second attempt while the first is out does nothing at all — it does
        // not charge, and it does not replace the job.
        app.password_input = "AnotherWrong1!xyz".to_string();
        attempt_unlock(&ctx, &mut app);
        assert_eq!(
            crate::security::attempts::read_state(&path, &key)
                .unwrap()
                .count,
            1,
            "a refused second attempt must not charge"
        );

        app.settle_pending_job(&ctx);
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// The recovery report survives a wrong password.
    ///
    /// SECURITY-adjacent, and the reason the notice has a slot of its own: the
    /// moment a user most needs to be told "this vault came back from an
    /// interrupted save" is the moment their password did not work and they are
    /// deciding whether this is even their vault. Sharing one message slot with
    /// the failures would have let the first wrong password replace the
    /// explanation with "Wrong password." and nothing else.
    #[test]
    fn the_recovery_report_survives_a_wrong_password() {
        let dir = crate::platform::redirect_vault_dir("notice_survives");

        let complete = a_vault("Recovered note");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
        std::fs::write(dir.join(VAULT_FILE), vec![0u8; complete.len()]).unwrap();

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        let notice = app.lock_notice.clone();
        assert!(!notice.is_empty(), "the fixture must have recovered");

        app.password_input = "WrongPass1!xyz".to_string();
        attempt_unlock(&ctx, &mut app);
        app.settle_pending_job(&ctx);

        assert_eq!(app.lock_error, crate::vault::error::ERR_WRONG_PASSWORD);
        assert_eq!(
            app.lock_notice, notice,
            "a wrong password must not erase the recovery report"
        );
        assert_eq!(app.failed_attempts, 1, "…and it is still a charged guess");

        // Still true after several more.
        for _ in 0..3 {
            app.password_input = "WrongPass1!xyz".to_string();
            app.delay_until = None;
            attempt_unlock(&ctx, &mut app);
            app.settle_pending_job(&ctx);
        }
        assert_eq!(app.lock_notice, notice);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The correct password clears it: the check the report asked for has been
    /// made, and the answer was yes.
    #[test]
    fn the_recovery_report_goes_once_the_vault_opens() {
        let dir = crate::platform::redirect_vault_dir("notice_cleared");

        let complete = a_vault("Recovered note");
        std::fs::write(dir.join(VAULT_TMP), &complete).unwrap();
        std::fs::write(dir.join(VAULT_FILE), vec![0u8; complete.len()]).unwrap();

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        assert!(!app.lock_notice.is_empty());

        app.password_input = String::from_utf8(PASS.to_vec()).unwrap();
        attempt_unlock(&ctx, &mut app);
        app.settle_pending_job(&ctx);

        assert_eq!(app.screen, crate::app::AppScreen::Main);
        assert!(app.lock_notice.is_empty());
        assert_eq!(app.vault.as_ref().unwrap().notes[0].title, "Recovered note");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Both messages are on screen at the same time, and the report is not
    /// painted in the failure colour.
    #[test]
    fn the_report_and_a_failure_are_both_visible_and_told_apart() {
        // This measures what the unlock screen paints, so it has to stay on the
        // unlock screen. The presence poll would otherwise notice that this
        // test host has no vault file, move to create mode — which clears the
        // report, correctly, because the vault it described is gone — and leave
        // nothing to measure.
        //
        // **A real vault file, not a stamped timestamp, and that is the fix for
        // a flake.** This test used to defer the poll with
        // `app.vault_presence_checked_at = Some(Instant::now())`. That is one
        // second of *wall-clock* deferral — `VAULT_POLL_INTERVAL` — spent
        // across two `run_ui` frames, and under a loaded parallel run of the
        // whole suite a second can pass between the stamp and the second frame.
        // The poll then fires, finds no vault, clears `lock_notice`, and the
        // `expect` below fails with "the recovery report must be painted" while
        // the test passes in isolation every time. It was the only test in this
        // module that faked presence instead of writing a vault into a
        // `redirect_vault_dir`, which is what the four around it do; doing the
        // same here removes the clock from the test entirely. The file is a
        // complete vault with no `VAULT_TMP` beside it, so nothing is recovered
        // and `lock_notice` is still this test's to set.
        let dir = crate::platform::redirect_vault_dir("report_and_failure");
        std::fs::write(dir.join(VAULT_FILE), a_vault("Present")).unwrap();

        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.lock_notice = "A save was interrupted. The complete copy from \
                           2026-09-15 11:42 UTC has been restored."
            .to_string();
        app.lock_error = crate::vault::error::ERR_WRONG_PASSWORD.to_string();
        // And the poll is *forced* rather than deferred, which is the other
        // half of taking the clock out: stale by two intervals, so it runs on
        // the first frame no matter how fast or slow this host is. What the
        // test then shows is that the fixture keeps the screen where it is,
        // instead of showing that one second happened to be enough.
        app.vault_presence_checked_at = Instant::now().checked_sub(VAULT_POLL_INTERVAL * 2);

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        };
        let mut texts: Vec<(String, Color32)> = Vec::new();
        for _ in 0..2 {
            let out = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                show(ui, &mut app);
            }));
            texts = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Text(t) if !t.galley.is_empty() => Some((
                        t.galley.text().to_owned(),
                        t.galley
                            .job
                            .sections
                            .first()
                            .map_or(Color32::TRANSPARENT, |s| s.format.color),
                    )),
                    _ => None,
                })
                .collect();
        }

        // Named before the paint is read, so the one way this test can stop
        // measuring anything reports itself instead of arriving as a confusing
        // "must be painted" on a screen that is no longer the unlock screen.
        assert!(
            !app.lock_create_mode,
            "the presence poll moved to create mode, so there is no report \
             left to measure \u{2014} the vault fixture is missing"
        );
        assert!(
            !app.lock_notice.is_empty(),
            "the report was cleared before it could be painted"
        );

        let notice = texts
            .iter()
            .find(|(t, _)| t.contains("interrupted"))
            .expect("the recovery report must be painted");
        let error = texts
            .iter()
            .find(|(t, _)| t == crate::vault::error::ERR_WRONG_PASSWORD)
            .expect("the failure must be painted too");

        assert_ne!(
            notice.1, DANGER,
            "a report of success must not be painted as an error"
        );
        assert_eq!(error.1, DANGER);
        assert_eq!(notice.1, theme::SUCCESS);

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ── The promotion confirmation ───────────────────────────────────────────

    /// The same vault as [`a_vault`], under a second password and a fresh salt:
    /// what an interrupted password change leaves at one path or the other.
    fn a_vault_under(password: &[u8], note: &str, modified: i64) -> Vec<u8> {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x02u8; 16], note, "content", modified)
            .unwrap();
        encode_vault_with_password(password, &payload, &EncodeOptions::plain(UUID, Some("V")))
            .unwrap()
    }

    /// The second password in these tests.
    const OTHER: &[u8] = b"Other-Passw0rd!x";

    /// A directory in which `PASS` opens the interrupted save and **not** the
    /// live vault, and an application started on it.
    fn asking_to_promote(label: &str) -> (std::path::PathBuf, egui::Context, crate::app::App) {
        let dir = crate::platform::redirect_vault_dir(label);
        std::fs::write(
            dir.join(VAULT_FILE),
            a_vault_under(OTHER, "The live vault", 1_700_000_000),
        )
        .unwrap();
        std::fs::write(dir.join(VAULT_TMP), a_vault("The interrupted save")).unwrap();
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.password_input = String::from_utf8(PASS.to_vec()).unwrap();
        attempt_unlock(&ctx, &mut app);
        app.settle_pending_job(&ctx);
        (dir, ctx, app)
    }

    /// One frame of the real lock screen, and the text it painted.
    fn painted_now(ctx: &egui::Context, app: &mut crate::app::App) -> Vec<String> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        };
        let out = crate::app::settled(ctx.run_ui(input, |ui| app.show_current_screen(ui)));
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect()
    }

    /// One frame with `key` pressed and released.
    fn press_key(ctx: &egui::Context, app: &mut crate::app::App, key: egui::Key) -> Vec<String> {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::Vec2::new(599.0, 414.0),
            )),
            events: vec![event(true), event(false)],
            ..Default::default()
        };
        let out = crate::app::settled(ctx.run_ui(input, |ui| app.show_current_screen(ui)));
        out.shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect()
    }

    /// The confirmation is reachable from an ordinary unlock, is painted by the
    /// real lock screen, and dismisses — all headless.
    ///
    /// It is also the one thing the screen has to be checked for by hand: while
    /// it is up the screen's own controls are disabled, so the password box
    /// cannot take a second attempt behind the question.
    #[test]
    fn the_promotion_confirmation_is_reachable_and_dismissible() {
        let (dir, ctx, mut app) = asking_to_promote("confirm_reachable");
        assert_eq!(
            app.active_dialog,
            crate::app::ActiveDialog::PromoteInterruptedSave,
            "the unlock did not ask: {:?}",
            app.lock_error
        );
        assert_eq!(app.screen, crate::app::AppScreen::Lock);
        assert!(app.vault.is_none());

        // Four frames, because an `egui::Window` settles over more than one.
        let mut painted = Vec::new();
        for _ in 0..4 {
            painted = painted_now(&ctx, &mut app);
        }
        for line in [
            crate::i18n::t().promote_save_title,
            crate::i18n::t().promote_save_live_shut,
            crate::i18n::t().promote_save_other_opens,
            crate::i18n::t().promote_save_what_happens,
            crate::i18n::t().promote_save_kept,
            crate::i18n::t().promote_save_way_out,
            crate::i18n::t().promote_save_confirm,
            crate::i18n::t().promote_save_cancel,
        ] {
            assert!(
                painted.iter().any(|t| t.contains(line)),
                "the confirmation is missing {line:?}: {painted:?}"
            );
        }

        // Escape is the cancel, as it is in the safety-copy dialog. The window
        // is drawn in the frame that carries the key — the answer is read out of
        // that frame — so it is the *next* one that must be free of it.
        let _ = press_key(&ctx, &mut app, egui::Key::Escape);
        let after = painted_now(&ctx, &mut app);
        assert_eq!(
            app.active_dialog,
            crate::app::ActiveDialog::None,
            "Escape did not dismiss it"
        );
        assert!(app.held_unlock.is_none(), "the unlock is still parked");
        assert_eq!(app.screen, crate::app::AppScreen::Lock, "Escape opened it");
        assert!(app.vault.is_none(), "Escape confirmed the promotion");
        assert!(
            !after
                .iter()
                .any(|t| t.contains(crate::i18n::t().promote_save_title)),
            "the window is still painted: {after:?}"
        );
        assert_eq!(
            app.lock_error,
            crate::vault::recovery::NOTICE_PROMOTION_DECLINED
        );
        // Nothing moved: both files are where they were.
        assert!(dir.join(VAULT_TMP).exists(), "the temp file moved");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// Nothing defaults to yes: no control is focused when the question opens,
    /// and pressing Enter or Space does not answer it however many times it is
    /// pressed.
    ///
    /// The point of asking is a deliberate act, and the failure mode being closed
    /// off is the ordinary one — a user with an Enter key held down from the
    /// password box, or one who answers a window before reading it. The password
    /// box itself is disabled while a modal is up, so Enter cannot start a second
    /// unlock behind the question either. (Reaching the confirm button *by
    /// keyboard* takes a Tab first, which is a deliberate act of its own and the
    /// only way a keyboard user could act on it at all.)
    #[test]
    fn nothing_defaults_to_confirming_the_promotion() {
        let (dir, ctx, mut app) = asking_to_promote("confirm_no_default");
        // Let the window settle, then look at what has the keyboard.
        for _ in 0..4 {
            let _ = painted_now(&ctx, &mut app);
        }
        assert!(
            ctx.memory(egui::Memory::focused).is_none(),
            "a control is focused when the question opens, so a key could answer it"
        );

        for key in [egui::Key::Enter, egui::Key::Space] {
            for press in 1..=3u32 {
                let _ = press_key(&ctx, &mut app, key);
                assert_eq!(
                    app.active_dialog,
                    crate::app::ActiveDialog::PromoteInterruptedSave,
                    "{key:?} x{press} answered the question"
                );
                assert_eq!(
                    app.screen,
                    crate::app::AppScreen::Lock,
                    "{key:?} x{press} opened it"
                );
                assert!(app.vault.is_none(), "{key:?} x{press} opened a vault");
                assert!(
                    app.pending.is_none(),
                    "{key:?} x{press} started a second unlock"
                );
            }
        }
        // Nothing moved while all that was pressed.
        assert!(dir.join(VAULT_TMP).exists(), "the temp file moved");
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// `BUG-03` — replacing the vault leaves no interrupted save for recovery
    /// to bring back.
    ///
    /// The state: a live vault and, beside it, the complete temp file of a save
    /// that was interrupted and never resolved, because resolving it takes an
    /// unlock and this user has lost the password. They choose Create New Vault
    /// → Replace existing vault and type `CONFIRM`. Before the fix the live file
    /// went and the temp file stayed, so the next start — "live missing,
    /// complete temp present" — put the destroyed vault back. Driven through
    /// the production function and then through the startup recovery itself.
    #[test]
    fn bug_03_replacing_the_vault_leaves_no_interrupted_save_to_recover() {
        let dir = crate::platform::redirect_vault_dir("bug_03_replace_vault");
        std::fs::write(dir.join(VAULT_FILE), a_vault("live")).unwrap();
        std::fs::write(dir.join(VAULT_TMP), a_vault("interrupted")).unwrap();
        assert!(
            crate::vault::recovery::interrupted_save_candidate_in(&dir, &a_vault("live")).is_some(),
            "the arrangement did not hold: the temp file is not a save recovery would use"
        );

        destroy_existing_vault().expect("the replace must succeed");

        assert!(!dir.join(VAULT_FILE).exists(), "the live vault survived");
        assert!(
            !dir.join(VAULT_TMP).exists(),
            "BUG-03: the interrupted save of the destroyed vault survived"
        );
        assert!(
            crate::vault::recovery::recover_interrupted_save_in(&dir).is_none(),
            "BUG-03: the next start recovers the vault the user destroyed"
        );
        assert!(
            !dir.join(VAULT_FILE).exists(),
            "BUG-03: a vault reappeared at the live path"
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }
}
/// Part 1.1 and 1.3 of pre-release prompt 1: the lock screen's two modes are
/// one centred block each, with one rhythm of gaps, and their rows line up on
/// one column.
#[cfg(test)]
mod rhythm {
    use super::{ATTACH_GAP, CREATE_ERROR_FONT, CREATE_ERROR_ROWS, ROW_GAP, SECTION_GAP};
    use eframe::egui;

    const WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

    /// One painted shape: a text run with its text, a filled rectangle (text
    /// empty), or a line segment (text `"—"`).
    #[derive(Debug, Clone)]
    struct Painted {
        text: Option<String>,
        line: bool,
        rect: egui::Rect,
    }

    fn paint(prepare: impl FnOnce(&mut crate::app::App)) -> Vec<Painted> {
        let ctx = crate::app::test_context();
        let mut app = crate::app::App::with_context(&ctx, None);
        app.startup = crate::app::Startup::Ready;
        hold_the_presence_poll(&mut app);
        prepare(&mut app);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| super::show(ui, &mut app)));
        let out = crate::app::settled(ctx.run_ui(input, |ui| super::show(ui, &mut app)));
        // The create screen's language picker is in the window's corner, not
        // in the block these tests measure (Part 2 added it there for exactly
        // that reason): `the_language_picker_stays_in_its_corner` holds it to
        // the corner, so leaving the corner out here hides nothing else.
        let corner = picker_corner();
        out.shapes
            .iter()
            .filter(|c| !corner.contains_rect(c.shape.visual_bounding_rect()))
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => Some(Painted {
                    text: Some(t.galley.text().to_owned()),
                    line: false,
                    rect: t.galley.rect.translate(t.pos.to_vec2()),
                }),
                // The panel's own fill spans the window and frames everything,
                // so it is left out; the rule above the recovery row is a 1 px
                // row as wide as the panel and is kept.
                egui::epaint::Shape::Rect(r)
                    if r.rect.width() < WIN.x || r.rect.height() <= 1.0 =>
                {
                    Some(Painted {
                        text: None,
                        line: false,
                        rect: r.rect,
                    })
                }
                egui::epaint::Shape::LineSegment { points, .. } => Some(Painted {
                    text: None,
                    line: true,
                    rect: egui::Rect::from_two_pos(points[0], points[1]),
                }),
                _ => None,
            })
            .collect()
    }

    /// Keeps the unlock screen on the unlock screen for the whole test.
    ///
    /// This host has no vault file, and the presence poll moves an unlock
    /// screen with no vault to create mode — once a second of wall-clock time.
    /// Under a loaded parallel run of the whole suite a second can pass between
    /// two frames, and these tests then measured the create screen while asking
    /// for the unlock screen's controls. A last check stamped in the future
    /// reads as zero elapsed (`Instant::elapsed` saturates), so the poll never
    /// runs here, however slow the host.
    fn hold_the_presence_poll(app: &mut crate::app::App) {
        app.vault_presence_checked_at =
            Some(std::time::Instant::now() + std::time::Duration::from_hours(1));
    }

    fn text(painted: &[Painted], needle: &str) -> egui::Rect {
        painted
            .iter()
            .find(|p| p.text.as_deref().is_some_and(|t| t.contains(needle)))
            .unwrap_or_else(|| panic!("{needle:?} was never painted"))
            .rect
    }

    /// The smallest filled rectangle that contains the text `needle`: a field's
    /// frame around its hint, a button around its label.
    fn frame_of(painted: &[Painted], needle: &str) -> egui::Rect {
        let inner = text(painted, needle);
        painted
            .iter()
            .filter(|p| p.text.is_none() && !p.line && p.rect.contains_rect(inner))
            .map(|p| p.rect)
            .min_by(|a, b| a.area().total_cmp(&b.area()))
            .unwrap_or_else(|| panic!("nothing frames {needle:?}"))
    }

    /// The top of everything painted, and the bottom.
    /// The top-left corner the create screen's language picker lives in: a
    /// quarter of the window's width, and the picker's own height with its
    /// inset above and below.
    fn picker_corner() -> egui::Rect {
        egui::Rect::from_min_max(
            egui::Pos2::ZERO,
            egui::pos2(WIN.x / 4.0, 2.0 * super::LANGUAGE_INSET + super::FIELD_H),
        )
    }

    /// The language picker is on the create screen only, inside its corner,
    /// and nothing of the centred block reaches into that corner — so adding
    /// it moved nothing (Part 2: the selector is the one addition the English
    /// before/after gate allows on this screen).
    #[test]
    fn the_language_picker_stays_in_its_corner() {
        let shapes = |create: bool| {
            let ctx = crate::app::test_context();
            let mut app = crate::app::App::with_context(&ctx, None);
            app.startup = crate::app::Startup::Ready;
            hold_the_presence_poll(&mut app);
            app.lock_create_mode = create;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                ..Default::default()
            };
            let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| super::show(ui, &mut app)));
            crate::app::settled(ctx.run_ui(input, |ui| super::show(ui, &mut app))).shapes
        };
        let name = crate::i18n::Lang::En.native_name();
        let named = |shapes: &[egui::epaint::ClippedShape]| {
            shapes.iter().find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == name => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
        };
        let create = shapes(true);
        let at = named(&create).expect("the create screen shows the language picker");
        assert!(
            picker_corner().contains_rect(at),
            "the picker's name at {at:?}"
        );
        assert!(
            at.min.x >= super::LANGUAGE_INSET && at.min.y >= super::LANGUAGE_INSET,
            "the picker's name at {at:?} is not inset from the corner"
        );
        // Everything else on the screen is outside the corner — apart from
        // the panel's fill, which spans the window.
        for c in &create {
            let r = c.shape.visual_bounding_rect();
            if r.width() >= WIN.x || !r.is_finite() {
                continue;
            }
            assert!(
                picker_corner().contains_rect(r) || !picker_corner().intersects(r),
                "{:?} at {r:?} reaches into the picker's corner",
                c.shape
            );
        }
        assert!(
            named(&shapes(false)).is_none(),
            "the unlock screen has no language picker"
        );
    }

    fn extent(painted: &[Painted]) -> (f32, f32) {
        let top = painted
            .iter()
            .map(|p| p.rect.min.y)
            .fold(f32::MAX, f32::min);
        let bottom = painted
            .iter()
            .map(|p| p.rect.max.y)
            .fold(f32::MIN, f32::max);
        (top, bottom)
    }

    fn create(app: &mut crate::app::App) {
        app.lock_create_mode = true;
    }

    /// Each mode is one block with equal margins above and below it (to the
    /// pixel the rounding of an odd remainder allows), with the wordmark and
    /// without it.
    #[test]
    fn both_lock_screen_modes_are_centred() {
        for (what, prepare) in [
            (
                "unlock",
                Box::new(|_: &mut crate::app::App| {}) as Box<dyn FnOnce(&mut _)>,
            ),
            ("create", Box::new(create)),
            (
                "unlock without the logo",
                Box::new(|a: &mut crate::app::App| a.logo = super::LogoState::Unavailable),
            ),
            (
                "create without the logo",
                Box::new(|a: &mut crate::app::App| {
                    a.logo = super::LogoState::Unavailable;
                    a.lock_create_mode = true;
                }),
            ),
        ] {
            let painted = paint(prepare);
            let (mut top, bottom) = extent(&painted);
            if what == "unlock without the logo" {
                // The block then starts with the notice slot, which paints
                // nothing at rest: its top is the field's, less the slot and
                // the row gap under it.
                let field = frame_of(&painted, "Password");
                let ctx = crate::app::test_context();
                let mut notice = 0.0;
                let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
                    notice = super::notice_slot_h(ui);
                }));
                top = field.min.y - ROW_GAP - notice;
            }
            let below = WIN.y - bottom;
            assert!(
                (top - below).abs() <= 1.0,
                "{what}: {top} px above the block and {below} px below it"
            );
            assert!(
                top >= 0.0 && below >= 0.0,
                "{what}: the block is off the window"
            );
        }
    }

    /// Create mode: one gap between the rows of a section, one between
    /// sections, and the links one row gap under [Create vault].
    #[test]
    fn the_create_screen_keeps_one_rhythm() {
        let p = paint(create);
        let title = text(&p, "New vault");
        let name = frame_of(&p, "Vault name");
        let password = frame_of(&p, "New password");
        let rule = text(&p, "At least 12 characters");
        let confirm = frame_of(&p, "Confirm password");
        let warning = text(&p, "CANNOT be recovered");
        let check = text(&p, "I understand");
        let button = frame_of(&p, "Create vault");
        let links = frame_of(&p, "Back to sign in");
        let logo_bottom = p
            .iter()
            .filter(|x| x.text.is_none() && !x.line && x.rect.max.y <= title.min.y)
            .map(|x| x.rect.max.y)
            .fold(f32::MIN, f32::max);

        let gaps = [
            ("wordmark → title", title.min.y - logo_bottom, ROW_GAP),
            ("title → name", name.min.y - title.max.y, SECTION_GAP),
            ("name → password", password.min.y - name.max.y, ROW_GAP),
            (
                "password → its rules",
                rule.min.y - password.max.y,
                ATTACH_GAP,
            ),
            (
                "confirmation → warning",
                warning.min.y - confirm.max.y,
                SECTION_GAP,
            ),
            ("button → links", links.min.y - button.max.y, ROW_GAP),
        ];
        for (what, got, want) in gaps {
            assert!(
                (got - want).abs() < 0.01,
                "{what}: {got} px, the rhythm says {want}"
            );
        }
        // The checkbox row is 18 px around a 15 px label, so its gaps are
        // measured from the row, not the label.
        let check_row = frame_of(&p, "I understand");
        assert!((check_row.min.y - warning.max.y - ROW_GAP).abs() < 0.01);
        assert!((button.min.y - check_row.max.y - SECTION_GAP).abs() < 0.01);
        let _ = check;
    }

    /// Unlock mode keeps the same two gaps: the password field, its button and
    /// the error slot one row gap apart, the rule in the middle of the section
    /// gap above the recovery row.
    #[test]
    fn the_unlock_screen_keeps_one_rhythm() {
        let p = paint(|_| {});
        let field = frame_of(&p, "Password");
        let button = frame_of(&p, "Open vault");
        // The rule is a filled pixel row across the window since Part 1.3.
        let rule = p
            .iter()
            .find(|x| x.text.is_none() && !x.line && (x.rect.height() - 1.0).abs() < 0.01)
            .expect("the rule was never painted")
            .rect;
        let restore = frame_of(&p, "Restore from Backup");
        assert!((button.min.y - field.max.y - ROW_GAP).abs() < 0.01);
        assert!(
            (restore.min.y - rule.min.y - (SECTION_GAP / 2.0).ceil()).abs() < 0.01,
            "the rule is not centred in its section gap: rule {rule:?}, row {restore:?}"
        );
    }

    /// The create-vault error line is drawn in the section gap above [Create
    /// vault], so one row of its font has to fit in it.
    #[test]
    fn the_create_error_fits_its_section_gap() {
        let ctx = crate::app::test_context();
        let mut row = 0.0;
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            row = crate::ui::reserved_rows(ui, CREATE_ERROR_FONT, CREATE_ERROR_ROWS);
        }));
        assert!(
            row <= SECTION_GAP,
            "{row} px of error line in a {SECTION_GAP} px gap"
        );
        let quiet = paint(create);
        let loud = paint(|a| {
            a.lock_create_mode = true;
            a.create_password_error = "Passwords do not match".to_owned();
        });
        let err = text(&loud, "Passwords do not match");
        let check_row = frame_of(&quiet, "I understand");
        let button = frame_of(&quiet, "Create vault");
        assert!(
            err.min.y >= check_row.max.y && err.max.y <= button.min.y,
            "the error {err:?} is not inside the gap {check_row:?} → {button:?}"
        );
        assert_eq!(
            frame_of(&loud, "Create vault"),
            button,
            "the error moved the button"
        );
    }

    /// Horizontal alignment (Part 1.3): every column on both screens is centred
    /// on the window, and the unlock screen's recovery row has the password
    /// field's two outer edges.
    ///
    /// "Centred" is on the column, which is the window's width rounded down to
    /// an even number of pixels so even-width controls land on whole pixels:
    /// half a pixel left of the 599 px window's centre.
    #[test]
    fn the_lock_screen_rows_share_one_column() {
        let centre = (WIN.x / 2.0).floor();
        let unlock = paint(|_| {});
        let field = frame_of(&unlock, "Password");
        let eye = frame_of(&unlock, "\u{1F441}");
        let left = frame_of(&unlock, "Restore from Backup");
        let right = frame_of(&unlock, "Create New Vault");
        let same = |a: f32, b: f32| (a - b).abs() < 0.01;
        assert!(
            same(left.min.x, field.min.x),
            "the recovery row starts off the field's edge"
        );
        assert!(
            same(right.max.x, eye.max.x),
            "the recovery row ends off the field's edge"
        );
        assert!(same(f32::midpoint(left.min.x, right.max.x), centre));

        let create_screen = paint(create);
        let back = text(&create_screen, "Back to sign in");
        let restore = text(&create_screen, "Restore from Backup");
        let mid = f32::midpoint(back.min.x, restore.max.x);
        assert!(
            (mid - centre).abs() <= 0.5,
            "the links row is centred on {mid}, not {centre}"
        );
        let name = frame_of(&create_screen, "Vault name");
        let pw = frame_of(&create_screen, "New password");
        let pw_eye = frame_of(&create_screen, "\u{1F441}");
        assert!(same(name.min.x, pw.min.x));
        assert!(same(name.max.x, pw_eye.max.x));
        assert!(same(f32::midpoint(name.min.x, name.max.x), centre));
    }
}
