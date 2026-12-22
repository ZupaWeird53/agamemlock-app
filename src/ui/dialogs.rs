//! Reusable dialogs and password-strength utilities.
//!
//! Dialogs return an `Option` that is `None` while the dialog is open,
//! and `Some(...)` with the user's decision once they act.
//!
//! # The in-scope windows
//!
//! Settings and every dialog it opens — Tag Names, Change Master Password,
//! Enable and Disable TPM Protection, Back up vault, Backup recovery code,
//! Restoring vault, Set new vault password, Panic Wipe and its
//! Final Confirmation, Delete leftover files — and the post-restore Safety copy
//! notice are drawn through [`window::show`]: one rectangle covering the whole
//! note content area, one type scale, one header (#E4E4E4) over one body
//! (#F5F5F5), `← Back` and "Step X of N" in one place, the `✕` in one corner.
//! See `ui::window` for each of those.
//!
//! **None of them scrolls**, and nothing in them is hidden past an edge. What
//! does not fit is split into steps, and what fits is not: measured at the
//! full-note-area window, every password screen — Change Master Password, Back
//! up vault, Set new vault password, Restoring vault — is one screen (§12,
//! `one_screen`), **Enable TPM Protection is exactly two steps** (every
//! explanation and warning, then the password), and Disable TPM Protection,
//! Backup recovery code, Tag Names (one tag a row), the wipe confirmations and
//! Safety copy are one. The Settings menu's rows, Auto-lock included, are one gap
//! apart. No line in any of them names a key combination. Nothing is dropped
//! to fit and no type is shrunk below `window::BODY_FONT`.
//! `no_window_in_scope_contains_a_scroll_area` fails if a `ScrollArea` is
//! added, and `the_password_dialogs_fit_every_step` lays every step out and
//! fails if one does not fit.
//!
//! Steps change how a dialog is *shown*, not what it does: step 1 only collects
//! the authorising password; the single derivation and the single attempt
//! charge are still the final submit's, in the order they always were.
//!
//! The small confirmations that are not in-scope windows — New note, Delete,
//! Unsaved Changes, Save Failed, Name your vault, the promotion confirmation —
//! are still centred `egui::Window`s, in their own look; like every window and
//! popup, they are drawn final on the frame that opens them (`ui::frame`).
//!
//! The two screens that charge a failed-attempt counter — the lock screen and
//! [`show_restore_password_dialog`] — present it through the same two helpers,
//! [`wait_label`] and [`draw_lockout_warning`], so a counter and its delay are
//! not described two different ways.

use eframe::egui;
use egui::{Align, Color32, Layout, RichText, Vec2};

use crate::i18n::{fill, t};
use crate::notes::model::MAX_TITLE_LEN;
use crate::ui::theme;
use crate::ui::window;

/// Fill of a primary (non-destructive) dialog button.
const PRIMARY: Color32 = theme::TOPBAR_BG;
/// Destructive fills and every error / warning line.
const DANGER: Color32 = theme::DANGER;
const TEXT: Color32 = theme::TEXT_PRIMARY;
const GRAY: Color32 = theme::TEXT_DIM;
/// Label colour on top of [`PRIMARY`] or [`DANGER`].
const ON_DARK: Color32 = theme::TEXT_ON_DARK;

/// Width of the hold-to-reveal 👁 button next to a password field.
const EYE_W: f32 = 22.0;
/// Size of the 👁 outside a window.
const EYE_FONT: f32 = 11.0;

// ── Focus ─────────────────────────────────────────────────────────────────────

/// Focuses `resp` only on the frame the widget first appears.
///
/// BUG FIX: every dialog used to call `request_focus()` unconditionally, once
/// per frame. In a single-field dialog that merely made the field impossible to
/// leave; in the three multi-field dialogs (change password, restore-with-new-
/// password, import) it pulled focus back to the first field on the very next
/// frame, so the "Confirm" boxes could never be typed into at all. Keying the
/// request off "has this dialog been seen before" gives the intended
/// convenience — the cursor starts in the first field — without trapping it.
fn focus_on_open(ui: &egui::Ui, resp: &egui::Response, dialog_id: &str) {
    let marker = egui::Id::new(("agamemlock_dialog_opened", dialog_id));
    let already_open = ui
        .memory(|m| m.data.get_temp::<bool>(marker))
        .unwrap_or(false);
    if !already_open {
        resp.request_focus();
        ui.memory_mut(|m| m.data.insert_temp(marker, true));
    }
}

/// Forgets the "already opened" marker so the next open focuses again.
///
/// Called when a dialog resolves (submit or cancel).
fn release_focus_marker(ctx: &egui::Context, dialog_id: &str) {
    let marker = egui::Id::new(("agamemlock_dialog_opened", dialog_id));
    ctx.memory_mut(|m| m.data.remove::<bool>(marker));
}

// ── Delay countdown ───────────────────────────────────────────────────────────

/// Formats `secs` of outstanding attempt delay as the label a disabled submit
/// button (or the lock screen's countdown) shows.
///
/// The schedule in [`crate::security::attempts::delay_secs`] tops out at eight
/// hours, so a raw second count is no longer a readable countdown: "Wait 28799
/// sec..." tells the user nothing they can act on. Granularity follows the
/// magnitude — seconds under a minute, whole minutes under an hour, hours and
/// minutes above that.
///
/// Rounding is always *up*, so the label never promises a shorter wait than the
/// one actually outstanding, and never shows "0" while the delay is still live.
///
/// One function for both screens that render a countdown — the lock screen and
/// the restore-password dialog — so one kind of delay is never shown in two
/// formats.
#[must_use]
pub fn wait_label(secs: u64) -> String {
    if secs < 60 {
        return fill(t().wait_seconds, &[("s", &secs)]);
    }
    let mins = secs.div_ceil(60);
    if mins < 60 {
        return fill(t().wait_minutes, &[("m", &mins)]);
    }
    fill(t().wait_hours, &[("h", &(mins / 60)), ("m", &(mins % 60))])
}

/// How long until [`wait_label`] would read differently.
///
/// The minimum frequency a countdown has to be repainted at, and therefore the
/// only frequency it should be repainted at. The screens that show one used to
/// ask for a frame every 200 ms (the lock screen) or every 500 ms (the password
/// dialogs), which is four to five frames for every one that
/// could possibly look different — a fixed short-interval repaint running for
/// as long as the delay does, which at the schedule's ceiling is eight hours.
///
/// The label's granularity is not uniform, which is why this is a function
/// rather than a constant: under a minute it counts seconds and changes every
/// second, and above one it counts whole minutes and changes every sixtieth.
/// The value returned is the time until the *next* of those changes, so the
/// countdown ticks exactly when it has something new to say.
///
/// `remaining` is rounded up the same way [`wait_label`]'s callers round it —
/// the wait is not over until it is over — so the boundary this returns is the
/// boundary the user sees.
#[must_use]
pub fn wait_label_refresh(remaining: std::time::Duration) -> std::time::Duration {
    let secs = remaining.as_secs() + u64::from(remaining.subsec_nanos() > 0);
    if secs == 0 {
        return std::time::Duration::ZERO;
    }
    let next = if secs <= 60 {
        // Seconds, one at a time — and `<= 60`, not `< 60`, because at exactly
        // 60 the next distinct label is "59 s" rather than "0 min": the label
        // drops back to counting seconds the moment it is under a minute.
        // Treating 60 as a minute value here asked for one frame fifty-nine
        // seconds away and skipped the whole last minute of the countdown.
        secs - 1
    } else {
        // `wait_label` shows `secs.div_ceil(60)` minutes, so the label changes
        // as the count passes the minute below it.
        (secs.div_ceil(60) - 1) * 60
    };
    remaining.saturating_sub(std::time::Duration::from_secs(next))
}

/// The line warning that the next failures are expensive, or `None` when
/// there is nothing worth saying.
///
/// Shown under the password box on both screens that charge an attempt
/// counter — the lock screen and the restore-password dialog — for the reason
/// [`wait_label`] is shared by the same two: a counter and its delay must not
/// be described two different ways. Before this lived here, only the lock screen warned at
/// all, so a user guessing at a backup password in Restore reached the
/// eight-hour lockout with no notice of any kind.
///
/// The display rules are deliberately narrower than the schedule
/// (`security::attempts::delay_secs`), which is unchanged:
///
/// | Consecutive failures | Delay | Shown |
/// |---|---|---|
/// | 1–10 | 2 s rising to 11 s | nothing — just "Wrong password." |
/// | 11–13 | 600 s | nothing — the countdown says it all |
/// | 14 | 600 s | "2 attempts remaining before 8-hour lockout." |
/// | 15 | 600 s | "1 attempt remaining before 8-hour lockout." |
/// | 16+ | 28 800 s | nothing — the countdown says it all |
///
/// Why nothing for the first ten: a counter that starts at the first typo
/// tells a user who mistyped their password that they are being watched, which
/// is alarming and useless — ten cheap guesses is the typo allowance, and the
/// few-second wait is its own feedback. Why nothing from the sixteenth: the
/// eight-hour countdown is the whole message, and "0 attempts remaining" beside
/// it would suggest the vault is gone rather than waiting.
///
/// The two lines that *are* shown are the ones where a warning changes what the
/// user does: at fourteen and fifteen failures the next mistake costs eight
/// hours, and that is worth knowing before making it.
#[must_use]
pub fn lockout_warning(failed_attempts: u32) -> Option<String> {
    // The sixteenth failure is the first to cost eight hours, so after `n`
    // failures there are `MAX_DELAY_TIER - n` attempts left at the cheaper
    // rate. Taken from `security::attempts` rather than written as a literal
    // `16`: this copy and the schedule it describes are the same fact,
    // and a literal here would go stale in silence if the schedule ever moved.
    let remaining = crate::security::attempts::MAX_DELAY_TIER.checked_sub(failed_attempts)?;
    if !(1..=2).contains(&remaining) {
        return None;
    }
    Some(crate::i18n::plural(
        &t().lockout_remaining,
        u64::from(remaining),
    ))
}

/// Draws [`lockout_warning`] under a password box, or nothing when there is no
/// warning to give.
///
/// One renderer, so the three screens cannot drift apart in how the line looks
/// any more than they can in what it says: dimmed, and a step smaller than the
/// error above it — it is a heads-up about the *next* attempt, not a report on
/// this one.
pub fn draw_lockout_warning(ui: &mut egui::Ui, failed_attempts: u32) {
    if let Some(warning) = lockout_warning(failed_attempts) {
        ui.label(
            RichText::new(warning)
                .color(GRAY)
                .size(window::font(ui, LOCKOUT_WARNING_FONT)),
        );
    }
}

/// Rows reserved for the restore password step's error line.
///
/// Two. This step reports what happened to the file the user picked, so the
/// longest strings that reach it are `ERR_MALFORMED` and `ERR_LEGACY_FORMAT` —
/// about 110 characters each, which wrap once across the window body.
const RESTORE_PW_ERROR_ROWS: usize = 2;

/// Rows reserved for the restore new-password step's error line.
///
/// Nothing from the vault format reaches this step — by the time it is on
/// screen the backup is open — except a failed restore write, which is
/// "Restore error: " and an I/O message.
const RESTORE_NEW_PW_ERROR_ROWS: usize = 2;

/// Rows reserved for the change-password error line.
///
/// Three: the longest message is a vault-format failure followed by
/// `t().cleared_on_failure`.
const CHANGE_PW_ERROR_ROWS: usize = 3;

/// Rows reserved for the backup-password error line: "Backup error: " and
/// whatever the file system said.
const BACKUP_ERROR_ROWS: usize = 2;

/// Rows reserved for the TPM dialogs' error line.
const TPM_ERROR_ROWS: usize = 2;

/// Font size of the lockout warning outside a window.
///
/// `pub(crate)` because the lock screen sizes the slot it reserves for this
/// line in rows of it — the warning and the box it is drawn in have to agree
/// on the type size or the box is the wrong height. See
/// `lock_screen::error_slot_h`. Inside a window the warning is
/// [`window::BODY_FONT`], like everything else there.
pub(crate) const LOCKOUT_WARNING_FONT: f32 = 12.0;

// ── Password strength ─────────────────────────────────────────────────────────

pub struct PasswordStrength {
    /// 0 (empty/very weak) … 4 (strong).
    pub score: u8,
    pub label: &'static str,
}

/// Compute password strength.
///
/// Advisory only, and a different question from the checklist beside it.
/// `security::password` decides whether a password is *allowed* — 12 printable
/// ASCII characters with an upper, a lower, a digit and a special among them —
/// and `draw_password_requirements` shows that rule by rule. This meter says
/// how *good* the password is: it rewards length first and then variety, and it
/// keeps rewarding both well past the point the policy stops caring.
///
/// It never rates a password the gate refuses above its lowest level, "Very
/// weak" with no segment lit (pre-release pass A, 1.1): a meter reading "Good"
/// over a disabled button would contradict the checklist beside it. The gate
/// is [`validate_password`], the same function every submit path calls, so the
/// meter and the gate cannot use two different rules — the repeat rule
/// included.
pub fn password_strength(pw: &str) -> PasswordStrength {
    if pw.is_empty() {
        return PasswordStrength {
            score: 0,
            label: "",
        };
    }
    if validate_password(pw).is_some() {
        return PasswordStrength {
            score: 0,
            label: t().strength_very_weak,
        };
    }

    let len = pw.chars().count();
    let has_upper = pw.chars().any(|c| c.is_ascii_uppercase());
    let has_lower = pw.chars().any(|c| c.is_ascii_lowercase());
    let has_digit = pw.chars().any(|c| c.is_ascii_digit());
    let has_special = pw.chars().any(|c| c.is_ascii_punctuation());

    // Score: each criterion worth one point. Four criteria, so the maximum is 4
    // by construction — the `.min(4)` that used to follow could never bind.
    let mut score: u8 = 0;
    if len >= 8 {
        score += 1;
    }
    if len >= 16 {
        score += 1;
    }
    if has_upper && has_lower {
        score += 1;
    }
    if has_digit && has_special {
        score += 1;
    }

    let label = match score {
        0 => t().strength_very_weak,
        1 => t().strength_weak,
        2 => t().strength_fair,
        3 => t().strength_good,
        _ => t().strength_strong,
    };

    PasswordStrength { score, label }
}

/// Returns `Some(error)` when the password violates policy, `None` if OK — the
/// error in the language in use.
///
/// Thin wrapper over [`crate::security::password::validate`], which is the
/// single source of truth for the policy (see that module for why).
#[must_use]
pub fn validate_password(pw: &str) -> Option<String> {
    crate::security::password::validate(pw)
        .err()
        .map(crate::i18n::core_message)
}

/// One-line description of what the password policy actually *requires*, for
/// hint text under a field.
///
/// Built from `security::password`'s own constant so the help the user reads
/// cannot drift away from what the validator enforces. Wherever there is room
/// for the live checklist ([`draw_password_requirements`]) that is shown
/// instead — five lines that go green as the user types beat one sentence
/// listing five rules.
#[must_use]
pub fn password_hint() -> String {
    fill(
        t().password_hint,
        &[
            ("short", &crate::security::password::MIN_PASSWORD_LEN),
            ("long", &crate::security::password::MIN_LONG_PASSWORD_LEN),
        ],
    )
}

/// Size of `t().password_recommendation` outside a window.
const RECOMMENDATION_FONT: f32 = 11.0;

/// Renders `t().password_recommendation` in the neutral advisory style.
fn password_recommendation(ui: &mut egui::Ui) {
    ui.label(
        RichText::new(t().password_recommendation)
            .color(GRAY)
            .size(window::font(ui, RECOMMENDATION_FONT)),
    );
}

/// Font size of one line of the live password checklist.
///
/// Small on purpose. Six lines, a password field and a strength meter all have
/// to be on screen at once inside a 414 px window — see
/// `the_password_requirements_fit_beside_the_field_and_the_meter`.
const REQ_FONT: f32 = 10.0;
/// Line pitch of the checklist and its ASCII note inside a window.
///
/// [`window::BODY_FONT`] plus two pixels of leading, where a plain label at
/// that size takes sixteen. Pre-release pass A (1.1) added the repeat rule,
/// and with five lines after the length line no grid that fits the window's
/// body holds them in fewer than four rows; the two pixels saved on each of
/// the block's six lines pay for the fourth row, so every password screen
/// is still one screen. The text is the same size.
const REQ_LINE_H: f32 = window::BODY_FONT + 2.0;
/// Vertical gap between checklist lines.
///
/// Zero: five rows have to sit beside a password field and a strength meter
/// inside a 414 px window, and the lines are short enough to read without it.
const REQ_ROW_GAP: f32 = 0.0;

/// The six password rules, live, one line each, with the ASCII note under
/// them.
///
/// Each line is neutral grey while the field is empty, [`DANGER`] once the user
/// has typed something that does not satisfy it, and [`theme::SUCCESS`] with a
/// `✓` the moment it does. The state comes from
/// `security::password::check`, which is the same function
/// `security::password::validate` is built on — so a line that has gone green
/// is a rule the submit button agrees is met.
///
/// An empty field shows grey rather than red: a wall of failures before the
/// user has typed a character reads as an error they have already made.
///
/// # The third mark
///
/// A line can also read `–` in grey, which is
/// [`crate::security::password::RuleState::NotRequired`]: the password has
/// reached the long route's floor, so that rule is not being asked of it. It is
/// a distinct mark rather than a green tick because a tick beside *One
/// uppercase letter* on a password with no uppercase letter would be a lie
/// about the input — and a red dot there, over an enabled button, would be a
/// lie about the gate. The first line names both floors, which is what explains
/// the four dashes that appear the moment the twentieth character is typed.
///
/// Where the ASCII note under this list is drawn — see [`draw_ascii_note`].
pub fn draw_password_requirements(ui: &mut egui::Ui, pw: &str, note: AsciiNote) {
    use crate::security::password::RuleState;

    let requirements = crate::security::password::check(pw);
    let untouched = pw.is_empty();
    let size = window::font(ui, REQ_FONT);
    let line_h = window::in_window(ui).then_some(REQ_LINE_H);
    let mark_of = |state: RuleState| match state {
        RuleState::Met => ("\u{2713}", theme::SUCCESS),
        // An en dash, not a tick and not a bullet: this rule is not being
        // asked of this password.
        RuleState::NotRequired => ("\u{2013}", GRAY),
        RuleState::Unmet if untouched => ("\u{2022}", GRAY),
        RuleState::Unmet => ("\u{2022}", DANGER),
    };
    let rule = |ui: &mut egui::Ui, (state, label): (RuleState, &str)| {
        let (mark, color) = mark_of(state);
        ui.add_space(2.0);
        ui.label(
            RichText::new(mark)
                .size(size)
                .line_height(line_h)
                .color(color),
        );
        ui.add_space(3.0);
        ui.label(
            RichText::new(crate::i18n::core_message(label))
                .size(size)
                .line_height(line_h)
                .color(color),
        );
    };
    let block = ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = REQ_ROW_GAP;
        let lines = requirements.lines();
        // Every row is exactly one line of text tall: a horizontal row
        // otherwise starts at the interact height (18 px), which is what the
        // lock screen's rows were until pre-release pass A needed the room
        // for a sixth line there.
        ui.spacing_mut().interact_size.y = 0.0;
        if window::in_window(ui) {
            // In a window: the length rule on a row of its own — it names
            // both floors and is the longest — and the five other rules two
            // to a row, the repeat rule (1.1) alone on the last. Four rows
            // instead of six is what lets the new password, its rules and its
            // meter share one screen.
            //
            // Each row is exactly one line of text tall: a horizontal row
            // otherwise starts at the 20 px interact height, and a cell
            // centred in a zero-height box drops the right-hand column a few
            // pixels below the left (UI pass 3).
            ui.horizontal(|ui| rule(ui, lines[0]));
            let half = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            for pair in lines[1..].chunks(2) {
                ui.horizontal_top(|ui| {
                    for &item in pair {
                        ui.allocate_ui_with_layout(
                            Vec2::new(half, 0.0),
                            Layout::left_to_right(Align::Min),
                            |ui| {
                                ui.set_min_width(half);
                                rule(ui, item);
                            },
                        );
                    }
                });
            }
        } else {
            for item in lines {
                ui.horizontal(|ui| rule(ui, item));
            }
        }
        // Inside this scope, which is what makes it cheap: the rows here have
        // `item_spacing.y` of zero, so the note costs one row of text and not a
        // row plus a gap. On a screen that gives the rules a narrower column
        // than it has — the lock screen — the caller draws it instead, at the
        // width it really has.
        if note == AsciiNote::UnderTheRules {
            ui.horizontal(|ui| {
                ui.add_space(2.0);
                draw_ascii_note(ui);
            });
        }
    });
    // The same rules as one sentence, on hover. `password_hint` is built from
    // the policy's own constants, so the tooltip and the lines under the
    // pointer cannot drift apart.
    block.response.on_hover_text(password_hint());
}

/// Whether [`draw_password_requirements`] draws the ASCII note itself.
///
/// The note is one 101-character sentence, and the four screens that show the
/// checklist have four different widths to give it. Inside the checklist's own
/// scope it costs a single row, because that scope has no row gap — so that is
/// where it goes wherever the rules already have the full width of their
/// container.
///
/// The lock screen is the exception and the reason this is a parameter: there
/// the rules sit in the 286 px column the input fields use, so that the ticks
/// line up under the field they gate, and the note would wrap to two lines on a
/// screen with none to spare. That screen already solved exactly this for its
/// "CANNOT be recovered" warning by laying it across the panel rather than
/// inside the input column, and this follows that precedent instead of
/// inventing a second one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsciiNote {
    /// Drawn by [`draw_password_requirements`], directly under the five rules.
    UnderTheRules,
    /// Not drawn here. The caller places it, at the width it has.
    DrawnByTheCaller,
}

/// The one line explaining why passwords are ASCII only.
///
/// [`crate::security::password::ASCII_NOTE`], in grey, at the checklist's own
/// size. Drawn so it cannot be read as a sixth rule: no mark, and the advisory
/// colour rather than a pass or fail one. It is not a rule the user can fail —
/// the password fields filter non-ASCII on the way in — but the policy's long
/// route invites a passphrase, and a passphrase is where somebody reaches for a
/// character one keyboard layout produces and another does not.
///
/// Nothing about the *policy* lives here: `security::password::check` is still
/// the only thing that computes the rules, and this draws no rule at all. See
/// [`AsciiNote`] for who calls it and why that is a choice.
pub fn draw_ascii_note(ui: &mut egui::Ui) {
    // Wrapped at the width it is given: inside a window the sentence is two
    // rows, and a label that ran on past the window's edge would be text hidden
    // beyond it.
    // At the checklist's own line pitch inside a window — see `REQ_LINE_H`.
    let line_h = window::in_window(ui).then_some(REQ_LINE_H);
    ui.add(
        egui::Label::new(
            RichText::new(crate::i18n::core_message(
                crate::security::password::ASCII_NOTE,
            ))
            .size(window::font(ui, REQ_FONT))
            .line_height(line_h)
            .color(GRAY),
        )
        .wrap(),
    );
}

/// True when `pw` satisfies every rule the checklist shows.
///
/// The one condition every "create"/"save"/"change" button is gated on, so the
/// button and the five lines above it can never disagree.
#[must_use]
pub fn password_requirements_met(pw: &str) -> bool {
    crate::security::password::check(pw).all_met()
}

/// Font of the strength meter's word ("Weak", "Strong"), and so the height of
/// the row the meter occupies: the four 6 px segments are shorter than the
/// label beside them.
const STRENGTH_LABEL_FONT: f32 = 12.0;

/// Height every caller must leave for the strength meter, drawn or not.
///
/// Public because the meter's slot is reserved by its callers rather than by
/// the meter — see [`draw_strength_bar`].
pub(crate) fn strength_bar_height(ui: &egui::Ui) -> f32 {
    crate::ui::reserved_rows(ui, window::font(ui, STRENGTH_LABEL_FONT), 1)
}

/// Render a 4-segment strength bar followed by the label text.
///
/// Draws nothing at all for an empty password — a meter reading "no password"
/// is noise on a field the user has not reached yet. That makes the row it
/// occupies worth [`strength_bar_height`] once there is a password and nothing
/// before, so **every caller reserves that height** through `ui::reserved`
/// rather than letting the meter's appearance push the confirm field, the
/// acknowledgement checkbox and the dialog's buttons down the window on the
/// first keystroke. The reservation is the caller's rather than this
/// function's because a caller that has already reserved a block for several
/// things at once should pay for this row inside it, not beside it.
pub fn draw_strength_bar(ui: &mut egui::Ui, pw: &str) {
    if pw.is_empty() {
        return;
    }
    let strength = password_strength(pw);

    let bar_colors: [Color32; 4] = [
        theme::STRENGTH_WEAK,   // 1 bar
        theme::STRENGTH_FAIR,   // 2 bars
        theme::STRENGTH_GOOD,   // 3 bars
        theme::STRENGTH_STRONG, // 4 bars
    ];
    let inactive = theme::METER_EMPTY;
    // `score` is 0 for an empty password, which returned above, and for one
    // the validator refuses, which lights no segment (`password_strength`).
    let active_color = bar_colors[(strength.score as usize).saturating_sub(1).min(3)];

    // A row exactly as tall as the slot every caller reserved
    // ([`strength_bar_height`]). It was `ui.horizontal`, which sizes its row by
    // egui's 18 px interact height before its contents run: the label was
    // centred on a row 2 px taller than its 16 px slot and its last pixel
    // clipped (Part 1.3, deviation table).
    meter_row(ui, |ui| {
        for i in 0_u8..4 {
            let color = if i < strength.score {
                active_color
            } else {
                inactive
            };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(36.0, 6.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(2), color);
            if i < 3 {
                ui.add_space(4.0);
            }
        }
        if !strength.label.is_empty() {
            ui.add_space(8.0);
            ui.label(
                RichText::new(strength.label)
                    .size(window::font(ui, STRENGTH_LABEL_FONT))
                    .color(active_color),
            );
        }
    });
}

// ── Password fields ───────────────────────────────────────────────────────────

/// A password box with a hold-to-reveal 👁 button on its right.
///
/// While the pointer is held down on the eye the field renders unmasked; it is
/// masked again the moment the button is released. The reveal flag lives in
/// egui's temporary memory keyed by the field id — it is per-frame UI state,
/// never a copy of the password, so no `App` field holds it and there is
/// nothing extra to zeroize.
///
/// SECURITY: the buffer is filtered to ASCII and capped after every edit — see
/// [`sanitize_password_input`] — and that happens *here*, in the one helper every
/// password box in the application goes through, rather than at each call site.
/// It used to be called by hand, and only the three lock-screen fields did it:
/// the change-password, TPM and import boxes accepted anything the input
/// method produced. That matters beyond tidiness. The password policy is
/// ASCII-only, so a Cyrillic, CJK or Arabic IME could put characters into a
/// *masked* field that the validator would later reject with no visible reason —
/// and, worse, could put them into a field that does not re-validate (the
/// unlock box), where they simply fail to match the stored key forever. Filtering
/// at the input layer means a character that cannot be part of a valid password
/// never reaches the buffer, whatever OS keyboard layout is active.
///
/// `width` is the width of the text box itself; `f32::INFINITY` fills the row
/// minus the eye button. Returns the text field's own `Response`.
pub fn password_field(
    ui: &mut egui::Ui,
    id: &str,
    buf: &mut String,
    hint: &str,
    width: f32,
    interactive: bool,
) -> egui::Response {
    let peek_id = egui::Id::new(("agamemlock_pw_peek", id));
    let revealed = ui
        .memory(|m| m.data.get_temp::<bool>(peek_id))
        .unwrap_or(false);

    let field_id = egui::Id::new(id);
    let mut field: Option<egui::Response> = None;
    // A row exactly as tall as the text box: the height of one line of the
    // body font plus the box's margin above and below. It was `ui.horizontal`,
    // whose row starts at egui's 18 px interact height and grows once the
    // 20 px box is added, so the box sat 1 px lower than a caption laid out
    // beside it on the same row (Part 1.3, deviation table).
    let row_h = ui.text_style_height(&egui::TextStyle::Body).ceil() + 2.0 * PW_BOX_MARGIN_Y;
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), row_h),
        Layout::left_to_right(Align::Center),
        |ui| {
            let spacing = ui.spacing().item_spacing.x;
            let field_w = if width.is_finite() {
                width
            } else {
                (ui.available_width() - EYE_W - spacing).max(40.0)
            };
            let resp = text_edit_with_hint(
                ui,
                egui::TextEdit::singleline(buf)
                    .id(field_id)
                    .password(!revealed)
                    .desired_width(field_w)
                    .hint_text(hint)
                    .interactive(interactive),
            );
            // SECURITY (`SEC-01`): no undo history, ever. egui keeps every
            // state of the buffer it has seen, and Ctrl+Z puts one back even in
            // a masked box — so a password wiped after an unlock came back on
            // the lock screen. Here, in the one helper every password box goes
            // through, so no box can be added without it.
            crate::ui::clear_undo_history(ui.ctx(), field_id);
            // SECURITY (`SEC-04`): the keys come here directly, masked or not.
            crate::ui::refuse_input_method(ui, &resp);
            let eye = ui.add_enabled(
                interactive,
                egui::Button::new(
                    RichText::new("\u{1F441}")
                        .size(window::font(ui, EYE_FONT))
                        .color(if revealed { TEXT } else { GRAY }),
                )
                .min_size(Vec2::new(EYE_W, 18.0)),
            );
            // SECURITY: ASCII-only, capped, after every edit — typed and pasted
            // alike. See the note on this function for why it lives here.
            sanitize_password_input(buf);

            let held = interactive && eye.is_pointer_button_down_on();
            if held != revealed {
                ui.memory_mut(|m| m.data.insert_temp(peek_id, held));
                if held {
                    // Masked → revealed: put the caret at the end of the string.
                    //
                    // A singleline `TextEdit` scrolls to keep its caret in view, and
                    // the caret sits wherever it was left — for a field the user has
                    // been typing into that is the end, but for one restored from a
                    // previous reveal, or never focused, it is the start. Revealing a
                    // password to check it and being shown its *first* characters is
                    // the opposite of what the button is for: what the user wants to
                    // see is what they just typed.
                    //
                    // Stored now, on the pass the reveal is requested; the flag
                    // itself is read at the top of the field, so the re-run pass
                    // below is the first that renders it unmasked.
                    move_caret_to_end(ui.ctx(), field_id, buf);
                    // …and give the field the keyboard focus, or the caret above
                    // moves nothing on screen.
                    //
                    // BUG FIX: a singleline `TextEdit` scrolls to follow its caret
                    // in exactly one place, and that place is behind a focus check:
                    //
                    // ```ignore
                    // let cursor_pos = match (cursor_range, ui.memory(|mem| mem.has_focus(id))) {
                    //     (Some(cursor_range), true) => galley.pos_from_cursor(..).min.x,
                    //     _ => 0.0,
                    // };
                    // ```
                    //
                    // `cursor_range` is only ever `Some` inside the widget's own
                    // `if interactive && has_focus(id)` block, so for an unfocused
                    // field both halves fail, `cursor_pos` is 0.0, and the visible
                    // offset is pinned to the *start* of the string. Holding the eye
                    // on a field the user had not clicked into — a password restored
                    // from a previous reveal, or one filled by a paste that left
                    // focus elsewhere — therefore showed the first characters of the
                    // password, which is the opposite of what the button is for.
                    // Focus makes the scroll happen; the caret says where to.
                    ui.memory_mut(|m| m.request_focus(field_id));
                }
                // The flag is read at the top of the field, which this pass has
                // already drawn masked: run the pass again so the frame that
                // registers the press is the one that shows the field revealed —
                // see `ui::frame`.
                ui.ctx().request_discard("the password reveal changed");
            }
            field = Some(resp);
        },
    );

    field.expect("the row always adds the field")
}

/// The vertical margin egui's single-line `TextEdit` puts above and below its
/// text — what [`password_field`]'s row adds to a line of the body font.
const PW_BOX_MARGIN_Y: f32 = 2.0;

/// A password box with its caption on the same row, at a fixed caption width so
/// a column of them lines up.
///
/// The captions used to sit on lines of their own. Three fields meant three
/// lines spent on two or three words each, and once the change-password
/// dialog's `ScrollArea` went — a scroll area is a way of hiding controls a
/// window cannot hold, and that dialog has to be read to the bottom — those
/// three lines were the difference between fitting the 414 px window and not.
/// Compacted the way the Settings dialog's two rows are: the caption, then the
/// control it names, on one row.
///
/// Returns the text field's own `Response`, exactly as [`password_field`] does.
fn labelled_password_field(
    ui: &mut egui::Ui,
    caption: &str,
    id: &str,
    buf: &mut String,
    hint: &str,
) -> egui::Response {
    field_row(ui, |ui| {
        field_caption(ui, caption);
        password_field(ui, id, buf, hint, f32::INFINITY, true)
    })
}

/// One caption-and-field row: exactly [`PW_CAPTION_H`] tall, left to right,
/// centred on it.
///
/// It was `ui.horizontal`, which starts its row at egui's 18 px interact
/// height and grows it once the 20 px field is added: the caption cell was
/// laid out centred on the shorter row and the field on the taller one, which
/// put every caption's baseline 1 px above its field's (Part 1.3, deviation
/// table). A row of the field's own height lays both out on the same centre.
fn field_row<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), PW_CAPTION_H),
        Layout::left_to_right(Align::Center),
        add,
    )
    .inner
}

/// The caption cell in front of a field: [`PW_CAPTION_W`] wide whatever the
/// caption, so every field of a form starts at one x and — running to the
/// body's right edge, its eye toggle included — is one width (pre-release
/// pass A, 1.8). The cell used to shrink to its text, so "Confirm password:"
/// pushed its field 2.5 px right of "Backup password:"'s, and the two fields
/// of one form came out different widths.
fn field_caption(ui: &mut egui::Ui, caption: &str) {
    ui.allocate_ui_with_layout(
        Vec2::new(PW_CAPTION_W, PW_CAPTION_H),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(PW_CAPTION_W);
            ui.label(RichText::new(caption).color(TEXT).size(window::BODY_FONT));
        },
    );
}

/// Width of a password-row caption.
///
/// Wide enough for the longest of them — "Confirm new password:" — so every
/// field in a column of these starts at the same x.
const PW_CAPTION_W: f32 = 128.0;
/// Height of a password-row caption, matching the field beside it.
const PW_CAPTION_H: f32 = 20.0;

/// Puts the caret of the `TextEdit` identified by `id` at the end of `buf`.
///
/// `unwrap_or_default` rather than an early return on `None`: a field the user
/// has never focused has no stored state, and it is exactly the field whose
/// caret would otherwise sit at character zero.
fn move_caret_to_end(ctx: &egui::Context, id: egui::Id, buf: &str) {
    let end = egui::text::CCursor::new(buf.chars().count());
    let mut state = egui::widgets::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(end)));
    state.store(ctx, id);
}

/// Puts a password buffer through the one input rule,
/// [`crate::security::password::normalize_input`]: printable ASCII, at most
/// [`crate::security::password::MAX_PASSWORD_INPUT`] characters.
///
/// Applied by [`password_field`] after every edit of every password box in the
/// application, so no call site has to remember to. A character that could not
/// be retyped — non-ASCII under another keyboard layout, a pasted TAB that the
/// Tab key would only move the focus for — would otherwise sit invisibly in a
/// *masked* field, failing every unlock with nothing on screen to explain why.
/// The emergency decryptor applies the same function at its prompt.
pub fn sanitize_password_input(buf: &mut String) {
    crate::security::password::normalize_input(buf);
}

// ── Hint (placeholder) text ───────────────────────────────────────────────────

/// Adds `edit` to `ui` with the application's watermark colour for its hint
/// text.
///
/// Every `TextEdit` in the application that carries a `hint_text` goes through
/// here, so no call site has to remember to.
///
/// **Why it takes this shape.** egui 0.27 paints hint text in exactly one
/// colour and gives no builder option for it:
///
/// ```ignore
/// let hint_text_color = ui.visuals().weak_text_color();
/// painter.galley(response.rect.min, galley, hint_text_color);
/// ```
///
/// `weak_text_color()` is `gray_out(text_color())`, and `gray_out` is
/// `tint_color_towards(colour, noninteractive.weak_bg_fill)` — for an opaque
/// colour, the per-channel average of the two. With this palette's near-black
/// [`theme::TEXT_PRIMARY`] as `override_text_color`, that average is `#828282`
/// whatever `weak_bg_fill` is set to (`(0x0D + 0xFF) / 2 = 0x86` is the lightest
/// it can reach), which is why the placeholders read as content the application
/// had pre-filled rather than as instructions.
///
/// So the blend is solved instead of fought: both of its halves are set to
/// [`theme::HINT_TEXT`], and the average of a colour with itself is that colour.
/// Moving `override_text_color` would take the field's *own* text with it, so
/// the widget's text colour is pinned to [`theme::TEXT_PRIMARY`] first — which
/// is the same value `override_text_color` was carrying, so nothing about
/// entered text changes. Both overrides are undone before this returns, and
/// they are scoped to this one widget: nothing else in the frame — no label, no
/// button, no disabled text — is laid out between them.
pub fn text_edit_with_hint(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    with_hint_visuals(ui, |ui| ui.add(edit.text_color(TEXT)))
}

/// Runs `add` with the two visuals overrides [`text_edit_with_hint`] describes
/// in place, and restores them afterwards.
///
/// Separate from [`text_edit_with_hint`] for the one call site that needs a
/// `TextEditOutput` — the note editor reads the cursor range off it — which
/// `TextEdit::show` returns and `Ui::add` throws away. A `TextEdit` added
/// through this **must** set its own `text_color`, or the hint colour reaches
/// the field's real text as well.
pub fn with_hint_visuals<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let saved = ui.visuals().clone();
    {
        let v = ui.visuals_mut();
        v.override_text_color = Some(theme::HINT_TEXT);
        v.widgets.noninteractive.weak_bg_fill = theme::HINT_TEXT;
    }
    let out = add(ui);
    *ui.visuals_mut() = saved;
    out
}

/// How the user left a dialog without finishing what it was for.
///
/// The two are different destinations, not two words for "no": `Back` returns
/// to the Settings window the flow was opened from, and `Cancel` leaves the flow
/// altogether. **Both abandon the flow completely** and both run the same
/// cleanup — `App::clean_up_window`, which zeroizes every password and
/// recovery-code buffer the flow was holding.
///
/// `← Back` on step 2 or later of a multi-step dialog is not either of these:
/// it moves to the previous step inside the dialog, which never reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    /// `\u{2190} Back` on the first step: abandon the flow and open the
    /// Settings window.
    ///
    /// Only ever produced by a dialog that was *given* `from_settings`, which
    /// is [`crate::app::App::opened_from_settings`] — Backup and Restore are
    /// also reachable from a shortcut and from the unlock screen, where there
    /// is no panel to go back to.
    Back,
    /// `\u{2715}`, or Escape: abandon the flow and go back to where the user was.
    Cancel,
}

/// What a dialog opened from the Security menu came back with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubDialogAction {
    /// The user submitted the form.
    Submit,
    /// Change-password only: the new password is the current one.
    ///
    /// Reported as its own outcome rather than as a `Submit` the caller then
    /// has to re-check, so the rejection never reaches the point of deriving a
    /// key from a password that is already in use.
    SameAsCurrent,
    /// `\u{2190} Back` on the first step: Settings instead.
    Back,
    /// The user cancelled or closed the dialog.
    Cancel,
}

/// Turns what the chrome reported into a step move, or into a way out.
///
/// The one implementation of decision 8 and 18 for every multi-step dialog:
/// `← Back` on step 2 or later runs `wipe_step` on the step being left — its
/// fields are zeroized — and moves to the previous step, keeping the earlier
/// steps' values; on step 1 it is [`Leave::Back`]. `✕` and Escape are
/// [`Leave::Cancel`] from any step.
fn navigate(
    step: &mut usize,
    close: bool,
    back: bool,
    wipe_step: impl FnOnce(usize),
) -> Option<Leave> {
    if close {
        return Some(Leave::Cancel);
    }
    if back {
        if *step > 0 {
            wipe_step(*step);
            *step -= 1;
            return None;
        }
        return Some(Leave::Back);
    }
    None
}

/// A `Step` for a dialog of `count` steps, now on `index`.
fn step_of(index: usize, count: usize) -> window::Step {
    window::Step {
        index: index.min(count.saturating_sub(1)),
        count,
    }
}

// ── F15: Change master password ───────────────────────────────────────────────

/// Strength score for a candidate master password.
///
/// Score 1 is reserved for **every** password the policy refuses (`DEC-7`, the
/// owner's decision of 2026-12-21), so the meter never shows a bar for
/// something that cannot be submitted — the rule §10 holds the four-segment
/// meter to as well. It used to grade on length first, so a 12-character
/// password missing a class, or with a character three times in a row, read
/// "Weak", "Medium" or even "Strong" over a disabled button. Above that it
/// grades on complexity, which only the long route (20 characters and more)
/// leaves optional: a score of 2 is an accepted password, not a refused one.
///
/// - 0 — empty
/// - 1 — refused: "Too short" under [`MIN_PASSWORD_LEN`] characters, otherwise
///   "Very weak"
/// - 2 — accepted, one character class ("Weak")
/// - 3 — accepted, two or three classes ("Medium")
/// - 4 — accepted, all four classes ("Strong")
///
/// [`MIN_PASSWORD_LEN`]: crate::security::password::MIN_PASSWORD_LEN
#[must_use]
pub fn master_password_score(pw: &str) -> (u8, &'static str) {
    if pw.is_empty() {
        return (0, "");
    }
    if pw.chars().count() < crate::security::password::MIN_PASSWORD_LEN {
        return (1, t().strength_too_short);
    }
    if validate_password(pw).is_some() {
        return (1, t().strength_very_weak);
    }

    let classes = u8::from(pw.chars().any(|c| c.is_ascii_uppercase()))
        + u8::from(pw.chars().any(|c| c.is_ascii_lowercase()))
        + u8::from(pw.chars().any(|c| c.is_ascii_digit()))
        + u8::from(pw.chars().any(|c| c.is_ascii_punctuation()));

    match classes {
        0 | 1 => (2, t().strength_weak),
        2 | 3 => (3, t().strength_medium),
        _ => (4, t().strength_strong),
    }
}

/// One strength-meter row: [`strength_bar_height`] tall, its contents centred
/// on it, left to right.
fn meter_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let h = strength_bar_height(ui);
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), h),
        Layout::left_to_right(Align::Center),
        add,
    );
}

/// Renders the F15 eight-segment strength meter for a new master password.
fn draw_master_strength_meter(ui: &mut egui::Ui, pw: &str) {
    let (score, label) = master_password_score(pw);
    if score == 0 {
        return;
    }

    // Filled segments out of eight: 0 / 2 / 4 / 8 for score 1 / 2 / 3 / 4.
    // Score 2 is the accepted-but-plain case, so it is amber rather than the
    // red score 1 keeps for a password the policy will refuse.
    let (filled, color) = match score {
        1 => (0_usize, theme::STRENGTH_WEAK),
        2 => (2_usize, theme::STRENGTH_FAIR),
        3 => (4_usize, theme::STRENGTH_GOOD),
        _ => (8_usize, theme::STRENGTH_STRONG),
    };
    let inactive = theme::METER_EMPTY;

    // The slot's own height — see `draw_strength_bar` (Part 1.3).
    meter_row(ui, |ui| {
        for i in 0..8_usize {
            let seg = if i < filled { color } else { inactive };
            let (rect, _) = ui.allocate_exact_size(Vec2::new(18.0, 6.0), egui::Sense::hover());
            ui.painter()
                .rect_filled(rect, egui::CornerRadius::same(2), seg);
            if i < 7 {
                ui.add_space(3.0);
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new(label).size(window::BODY_FONT).color(color));
    });
}

// ── Settings ──────────────────────────────────────────────────────────────────

/// The auto-lock timeouts Settings offers, in minutes.
///
/// `u16` because 480 — the 8-hour option — does not fit a byte. That widening
/// reached the on-disk payload, which is why the payload carries a version byte
/// (`notes::model::PAYLOAD_VERSION`).
pub const AUTOLOCK_OPTIONS: [u16; 7] = [1, 5, 15, 30, 60, 240, 480];

/// Renders an auto-lock timeout the way the UI names it.
///
/// Whole hours read as hours: "480 min" is arithmetic the user should not have
/// to do. Shared with the status bar's countdown so the two cannot disagree
/// about what the same stored number is called.
#[must_use]
pub fn autolock_label(minutes: u16) -> String {
    match minutes {
        0 => t().autolock_off.to_owned(),
        m if m % 60 == 0 && m >= 120 => fill(t().autolock_hours, &[("h", &(m / 60))]),
        m => fill(t().autolock_minutes, &[("m", &m)]),
    }
}

// ── Rendering a stored timestamp ──────────────────────────────────────────────

/// A Unix timestamp as a date the user is meant to read, in this machine's own
/// local time.
///
/// There is nothing to choose here and no second argument. The vault used to
/// carry a display-timezone offset and this function used to honour it; the
/// setting is gone, the payload field is gone with it, and dates are rendered in
/// the timezone the operating system says this machine is in — which is what
/// every build before that setting existed did, and what its own default
/// ("System (automatic)") meant.
///
/// Returns `None` for a non-positive timestamp — a vault or note written before
/// the field it comes from was populated — because "01/01/1970" reports a date
/// the user is then left to interpret. Every caller renders [`UNKNOWN`] instead.
/// So does a Windows that cannot say what its timezone is ([`in_zone`]).
///
/// [`chrono::FixedOffset`] is still the return type, so the callers do not have
/// to name `chrono::Local`'s own offset type: `DateTime::fixed_offset` converts
/// the local one without changing the instant it names.
///
/// [`UNKNOWN`]: crate::ui::info_screen
#[must_use]
pub fn display_time(ts: i64) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    if ts <= 0 {
        return None;
    }
    in_zone(&chrono::Local, chrono::DateTime::from_timestamp(ts, 0)?)
}

/// `utc` as `zone` writes it, or `None` when the operating system has no rules
/// for `zone` in that year.
///
/// `BUG-44`: `chrono` asks Windows for the rules with
/// `GetTimeZoneInformationForYear`, a call that can fail. The conversion from UTC
/// has no way to say so and panics, and a panic ends the release build: the first
/// note opened would have closed the application, on every start. Seen under Wine,
/// which has no list of timezones there; Windows Server 2022 and 2025 answered
/// even when the registry named a timezone they do not have.
///
/// The conversion the other way does say so, with the answer it also gives for an
/// hour that the clocks skipped. Hence two days half a year apart: no year skips
/// both.
fn in_zone<Z: chrono::TimeZone>(
    zone: &Z,
    utc: chrono::DateTime<chrono::Utc>,
) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    use chrono::Datelike as _;

    let has_rules = [1, 7].into_iter().any(|month| {
        chrono::NaiveDate::from_ymd_opt(utc.year(), month, 1)
            .and_then(|day| day.and_hms_opt(12, 0, 0))
            .is_some_and(|noon| zone.offset_from_local_datetime(&noon).earliest().is_some())
    });
    has_rules.then(|| utc.with_timezone(zone).fixed_offset())
}

/// `ts` in the application's one date format, `DD/MM/YY HH:MM`, in this
/// machine's local time — [`display_time`] then the format the note titlebar
/// has always used. `None` for a timestamp that does not render.
///
/// One function so the titlebar's stamp and Vault Info's Created line cannot
/// drift into two formats.
#[must_use]
pub fn local_stamp(ts: i64) -> Option<String> {
    Some(display_time(ts)?.format(LOCAL_STAMP_FORMAT).to_string())
}

/// The format [`local_stamp`] writes.
pub(crate) const LOCAL_STAMP_FORMAT: &str = "%d/%m/%y %H:%M";

/// Action returned by the Settings panel.
///
/// Everything except the auto-lock timeout is an *entry point*: Settings is a
/// menu, one row per action, and each row but Auto-lock opens a sub-window that
/// takes its own confirmation. The one thing the panel itself commits is the
/// auto-lock timeout, through its own inline [`SettingsAction::SaveAutolock`]
/// button.
pub enum SettingsAction {
    /// Commit the staged auto-lock timeout to the vault.
    SaveAutolock,
    /// Open the backup flow.
    Backup,
    /// Open the restore flow.
    Restore,
    /// Open the Tag Names dialog, which renames the seven tags.
    OpenSectionNames,
    /// Open the change-master-password sub-dialog.
    OpenChangePassword,
    /// Open the enable-TPM sub-dialog.
    OpenEnableTpm,
    /// Open the disable-TPM sub-dialog.
    OpenDisableTpm,
    /// Open the Block Screen Capture sub-dialog (`REL-04`).
    OpenEnableCapture,
    /// Open the Allow Screen Capture sub-dialog.
    OpenDisableCapture,
    /// Open the Delete-leftover-files sub-window, which lists the
    /// `vault-safety-*.agamemlock` and other leftover files beside the vault and
    /// carries the acknowledgement that arms [Delete All].
    OpenDeleteLeftovers,
    /// Start the panic-wipe confirmation flow. It keeps the two confirmations
    /// it has always had (type `WIPE`, then a last chance).
    Wipe,
    /// Open one of the help pages (Shortcuts, Features Wiki, About) in the
    /// same window, with `← Back` to here.
    Help(crate::app::HelpPage),
    /// The Vault folder button was pressed: the path is already on egui's copy
    /// channel, and the caller owes the status line.
    CopiedVaultFolder,
    /// A language was picked in the Language row: apply it now and remember
    /// it (`App::set_language`). Settings stays open.
    SetLanguage(crate::i18n::Lang),
    /// Close Settings without committing the auto-lock value: the `✕`, or
    /// Escape.
    Close,
}

/// Everything the Settings panel shows and edits.
pub struct SettingsView<'a> {
    /// The caller's auto-lock staging value, edited in place and only
    /// meaningful to the caller once [`SettingsAction::SaveAutolock`] comes
    /// back.
    pub autolock: &'a mut u16,
    /// The auto-lock timeout the vault currently holds. The difference between
    /// this and `autolock` is what arms that row's inline Save button.
    pub saved_autolock: u16,
    /// Whether the open vault is TPM-bound.
    pub tpm_enabled: bool,
    /// Whether this machine has a TPM at all.
    pub tpm_available: bool,
    /// Whether the open vault asks for screen-capture protection (`REL-04`).
    pub capture_enabled: bool,
    /// What the Vault Info block at the foot of the window reports.
    pub info: &'a crate::ui::info_screen::VaultInfo,
    /// Where the window goes.
    pub placement: window::Placement,
}

/// The Settings panel: a compact menu, one row per action, then the help row
/// and the Vault Info block — all of it on one screen (D3).
///
/// From the top:
///
/// 1. **The Security entries** — Auto-lock (its selector inline), Master
///    Password, TPM, Tag Names, Language, Screen Capture (`REL-04`), Backup
///    vault, Restore vault and Delete leftover files. Every row but Auto-lock
///    and Language opens its sub-window, which carries `← Back` to here.
/// 2. **The help row**, below a rule — Shortcuts, Features Wiki, About — each
///    opening its page in this same window, with `← Back` to here.
/// 3. **Vault Info**, below a rule: Notes used, Contacts, Vault ID, Created,
///    TPM Protection and the Vault folder button, in two columns.
/// 4. **The wipe**: the flame alone, in the bottom-right corner of the window,
///    at the right-hand end of Vault Info's last row ([`wipe_glyph`]) —
///    pre-release pass A, 1.2, which removed the wipe row; moved up from below
///    Vault Info on 2026-12-06 (`REL-04`), when the Screen Capture row took the
///    24 px it stood in.
///
/// No explanatory paragraphs: each sub-window explains itself (decision 22).
/// Every opening starts in the same state — there is nothing in the panel that
/// remembers a previous visit. Nothing scrolls and nothing is paged:
/// `settings_is_one_screen_in_its_tallest_state` holds it.
///
/// Returns `Some(SettingsAction)` once the user acts, `None` while open.
#[allow(clippy::too_many_lines)] // one menu, one closure
pub fn show_settings_dialog(ctx: &egui::Context, view: SettingsView<'_>) -> Option<SettingsAction> {
    let SettingsView {
        autolock: settings_autolock,
        saved_autolock,
        tpm_enabled,
        tpm_available,
        capture_enabled,
        info,
        placement,
    } = view;
    let mut result: Option<SettingsAction> = None;

    let spec = window::Spec::top_level(t().settings_title, placement).without_footer();
    let shown = window::show(ctx, &spec, |ui, _footer| {
        // Every row of the menu, Auto-lock included, is `MENU_ROW_H` high and
        // one `MENU_ROW_GAP` from the next (C7).
        ui.spacing_mut().item_spacing.y = MENU_ROW_GAP;

        // ── Auto-lock: the one row that commits something itself ──────────
        //
        // Allocated like every other row — once. It used to be laid out in a
        // `scope_builder` (which allocates the row and a gap after it) and then
        // allocated a second time, so the gap under it was a whole row plus two
        // gaps where every other row had one.
        let (row, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), MENU_ROW_H),
            egui::Sense::hover(),
        );
        {
            let mut row_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(menu_row_content(row))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            let ui = &mut row_ui;
            {
                ui.add_space(MENU_ROW_INSET);
                ui.label(
                    RichText::new(t().settings_autolock)
                        .color(TEXT)
                        .size(window::BODY_FONT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Greyed out until the staged value differs from what the
                    // vault holds, so it can never re-write the vault with the
                    // value already in it.
                    let changed = *settings_autolock != saved_autolock;
                    let save = ui.add_enabled(
                        changed,
                        egui::Button::new(
                            RichText::new(t().common_save)
                                .color(ON_DARK)
                                .size(window::BODY_FONT),
                        )
                        .fill(PRIMARY)
                        .min_size(Vec2::new(AUTOLOCK_SAVE_W, MENU_ROW_H - 4.0)),
                    );
                    if save.clicked() {
                        result = Some(SettingsAction::SaveAutolock);
                    }
                    egui::ComboBox::from_id_salt("settings_autolock_combo")
                        // `width` is a floor for the label *plus* the triangle:
                        // see [`SETTINGS_COMBO_W`].
                        .width(
                            SETTINGS_COMBO_W + ui.spacing().icon_spacing + ui.spacing().icon_width,
                        )
                        // No cap on the menu's height: a capped menu is a menu
                        // with a scrollbar in it on a machine whose fallback
                        // face measures a pixel taller.
                        .height(f32::INFINITY)
                        .selected_text(
                            RichText::new(autolock_label(*settings_autolock))
                                .size(window::BODY_FONT),
                        )
                        .show_ui(ui, |ui| {
                            // The menu is an `Area` of its own with the global
                            // style; it is part of this window, so it takes the
                            // window's type scale.
                            window::install_type_scale(ui);
                            // The picked row is marked in grey, not the gold the
                            // selection colour is — see `theme::SELECTION_BG`.
                            ui.visuals_mut().selection.bg_fill = theme::NOTE_SELECTED_BG;
                            ui.visuals_mut().selection.stroke =
                                egui::Stroke::new(1.0_f32, theme::TEXT_PRIMARY);
                            for mins in AUTOLOCK_OPTIONS {
                                ui.selectable_value(settings_autolock, mins, autolock_label(mins));
                            }
                        });
                });
            }
        }

        // ── The rows that open a sub-window ───────────────────────────────
        if menu_row(ui, t().settings_master_password, TEXT, true, None) {
            result = Some(SettingsAction::OpenChangePassword);
        }
        // The TPM row names the direction it would take, and its tick box says
        // whether the vault is bound right now.
        let (tpm_label, tpm_color) = if !tpm_available {
            (t().settings_tpm, theme::DISABLED)
        } else if tpm_enabled {
            (t().settings_disable_tpm, DANGER)
        } else {
            (t().settings_enable_tpm, TEXT)
        };
        let tpm_note = (!tpm_available).then_some(t().settings_no_tpm);
        if menu_row_with(ui, tpm_label, tpm_color, tpm_available, tpm_note, |ui| {
            tpm_state_box(ui, tpm_enabled, tpm_available);
        }) {
            result = Some(if tpm_enabled {
                SettingsAction::OpenDisableTpm
            } else {
                SettingsAction::OpenEnableTpm
            });
        }
        if menu_row(ui, t().settings_tag_names, TEXT, true, None) {
            result = Some(SettingsAction::OpenSectionNames);
        }
        // Language: under Tag Names, above Backup vault. Applies on the pick,
        // like nothing else here needs a Save for.
        if let Some(lang) = language_row(ui) {
            result = Some(SettingsAction::SetLanguage(lang));
        }
        // Screen capture (`REL-04`): under Language, above Backup vault. The row
        // names the protection, and its tick box says whether it is on. It used
        // to name the direction a press would take, so a vault that was protected
        // read "Allow Screen Capture" with a tick — the opposite of the truth to
        // anybody who read the two together (`REV-07`, owner's decision,
        // 2026-12-22). Both directions ask for the master password in a
        // sub-window, whose title does name the direction.
        if menu_row_with(ui, t().settings_enable_capture, TEXT, true, None, |ui| {
            tpm_state_box(ui, capture_enabled, true);
        }) {
            result = Some(if capture_enabled {
                SettingsAction::OpenDisableCapture
            } else {
                SettingsAction::OpenEnableCapture
            });
        }
        if menu_row(ui, t().settings_backup, TEXT, true, None) {
            result = Some(SettingsAction::Backup);
        }
        if menu_row(ui, t().settings_restore, TEXT, true, None) {
            result = Some(SettingsAction::Restore);
        }
        if menu_row(ui, t().delete_leftovers_label, TEXT, true, None) {
            result = Some(SettingsAction::OpenDeleteLeftovers);
        }

        // ── The help row: what the Info window used to carry ──────────────
        ui.add_space(SETTINGS_SECTION_GAP);
        settings_rule(ui);
        if let Some(page) = help_row(ui) {
            result = Some(SettingsAction::Help(page));
        }

        // ── Vault Info: the last block ─────────────────────────────────────
        ui.add_space(SETTINGS_SECTION_GAP);
        settings_rule(ui);
        if crate::ui::info_screen::vault_info_block(ui, info, WIPE_GLYPH_ROOM) {
            result = Some(SettingsAction::CopiedVaultFolder);
        }

        // ── The wipe: the flame alone, in the bottom-right corner ──────────
        //
        // Grey until it is pointed at and red from then on — the note list's
        // `[🗑]` exactly. Its two confirmations are what make a mis-click
        // recoverable. On the line of Vault Info's last row, at its right-hand
        // end: the content ends there.
        let last_row_centre =
            ui.min_rect().bottom() - crate::ui::info_screen::VAULT_INFO_ROW_H / 2.0;
        if wipe_glyph(ui, last_row_centre) {
            result = Some(SettingsAction::Wipe);
        }
    });

    if shown.close && result.is_none() {
        result = Some(SettingsAction::Close);
    }
    result
}

/// Extra space above the help row and above Vault Info, on top of the usual
/// row gap, so the rule between two blocks has air on both sides.
const SETTINGS_SECTION_GAP: f32 = 3.0;

/// The help row: Shortcuts, Features Wiki and About, three equal buttons
/// across the body. Returns the page picked, if one was.
fn help_row(ui: &mut egui::Ui) -> Option<crate::app::HelpPage> {
    use crate::app::HelpPage;
    let mut picked = None;
    let gap = ui.spacing().item_spacing.x;
    // Three buttons: the count is exact in an `f32`.
    #[allow(clippy::cast_precision_loss)]
    let n = HelpPage::ALL.len() as f32;
    let w = ((ui.available_width() - gap * (n - 1.0)) / n).floor();
    ui.horizontal(|ui| {
        for page in HelpPage::ALL {
            let button = egui::Button::new(
                RichText::new(page.label())
                    .color(TEXT)
                    .size(window::BODY_FONT),
            )
            .min_size(Vec2::new(w, MENU_ROW_H));
            if ui.add(button).clicked() {
                picked = Some(page);
            }
        }
    });
    picked
}

/// Height of one Settings menu row.
const MENU_ROW_H: f32 = 21.0;
/// The one vertical gap between two rows of the Settings menu — every pair of
/// them, Auto-lock included (C7). `the_settings_rows_are_evenly_spaced` holds it.
const MENU_ROW_GAP: f32 = window::ROW_GAP;
/// Inset of a row's label from the row's left edge.
const MENU_ROW_INSET: f32 = 6.0;

/// Where a menu row's contents are centred: the row less its bottom pixel.
///
/// [`MENU_ROW_H`] is odd, and every thing centred in a row — a 16 px label,
/// the 18 px combo and [Save], the 10 px TPM box — is even, so centring them on
/// the whole row put each on a half pixel: blurred text and smeared 1 px
/// borders on the combo, [Save] and the tick box (Part 1.3, deviation table).
/// Centred on an even height, each lands on whole pixels, half a pixel higher
/// than before; the rows, their pitch and their hover wash are unchanged.
fn menu_row_content(row: egui::Rect) -> egui::Rect {
    egui::Rect::from_min_size(row.min, Vec2::new(row.width(), MENU_ROW_H - 1.0))
}

/// One menu row with nothing but its label and its chevron.
fn menu_row(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    enabled: bool,
    note: Option<&str>,
) -> bool {
    menu_row_with(ui, label, color, enabled, note, |_| {})
}

/// One menu row: the label on the left, then `extra` (the TPM row's tick box),
/// an optional dim note, and `›` at the right. The whole row is the click
/// target; a grey wash says so under the pointer. Disabled, it is drawn in the
/// palette's disabled grey and takes no click.
fn menu_row_with(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    enabled: bool,
    note: Option<&str>,
    extra: impl FnOnce(&mut egui::Ui),
) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), MENU_ROW_H), sense);
    if enabled && resp.hovered() {
        ui.painter().rect_filled(rect, 2.0, theme::NOTE_HOVER_BG);
    }
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(menu_row_content(rect).shrink2(Vec2::new(MENU_ROW_INSET, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    // The labels are the row's, not text to select: a selectable label senses
    // clicks of its own and would take the row's.
    row.style_mut().interaction.selectable_labels = false;
    row.label(RichText::new(label).color(color).size(window::BODY_FONT));
    row.add_space(6.0);
    extra(&mut row);
    row.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if enabled {
            ui.label(
                RichText::new("\u{203A}")
                    .color(GRAY)
                    .size(window::BODY_FONT),
            );
        }
        if let Some(note) = note {
            ui.label(RichText::new(note).color(GRAY).size(window::BODY_FONT));
        }
    });
    enabled && resp.clicked()
}

/// The wipe control: the flame alone, at [`window::BODY_FONT`] — the size it
/// had in the wipe row — in the bottom-right corner of the Settings body
/// (pre-release pass A, 1.2). Grey at rest and [`DANGER`] under the pointer; no
/// word, no hover wash.
///
/// Centred on `row_centre_y`, the middle of Vault Info's last row, at the
/// body's right-hand edge, beside the Vault folder button and clear of it.
/// Since `REL-04` the Screen Capture row takes the height the flame used to
/// stand in below Vault Info, so the flame takes no height of its own: it is
/// placed, not allocated. Its click target is the glyph's box plus
/// [`WIPE_GLYPH_PAD`] on every side, so the flame is as easy to hit as the row
/// it replaced was to find. Screen readers read it as a button named
/// `t().wipe_name`.
fn wipe_glyph(ui: &mut egui::Ui, row_centre_y: f32) -> bool {
    let font = egui::FontId::proportional(window::BODY_FONT);
    let galley = ui
        .painter()
        // No colour of its own, so the colour passed when it is painted — grey,
        // or red under the pointer — is the one it renders in.
        .layout_no_wrap(WIPE_GLYPH.to_owned(), font, Color32::PLACEHOLDER);
    let size = galley.size() + Vec2::splat(2.0 * WIPE_GLYPH_PAD);
    let rect = egui::Rect::from_center_size(
        egui::pos2(ui.max_rect().right() - size.x / 2.0, row_centre_y),
        size,
    );
    let resp = ui.interact(rect, ui.id().with("wipe_glyph"), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t().wipe_name));
    let color = if resp.hovered() { DANGER } else { GRAY };
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
    resp.clicked()
}

/// Space around the flame that still takes its click.
const WIPE_GLYPH_PAD: f32 = 3.0;

/// Width kept free for the flame at the right-hand end of the Vault folder
/// row (`REL-04`): the flame's click target — the glyph, about 12.5 px at
/// [`window::BODY_FONT`], plus [`WIPE_GLYPH_PAD`] each side — and a gap of at
/// least 4 px to the Vault folder button.
/// `the_wipe_flame_sits_alone_in_the_bottom_right_corner` measures both.
pub(crate) const WIPE_GLYPH_ROOM: f32 = 24.0;

/// The wipe control's glyph: U+1F525 FIRE, from the bundled monochrome emoji
/// face (`the_flame_glyph_comes_from_a_bundled_face`), so it can change colour
/// under the pointer.
pub(crate) const WIPE_GLYPH: &str = "\u{1F525}";

/// Room the auto-lock combo gives its **label**, the drop-down triangle's room
/// not included: the widest of the seven [`AUTOLOCK_OPTIONS`] labels at
/// [`window::BODY_FONT`] plus a margin, so the button — and the [Save] beside
/// it — does not change width with the selection.
/// `the_autolock_combo_fits_its_widest_label` measures every label against it.
const SETTINGS_COMBO_W: f32 = 48.0;

/// Width of the inline auto-lock `[Save]` button.
const AUTOLOCK_SAVE_W: f32 = 56.0;

/// The Settings Language row: its label on the left and the language picker
/// on the right, spanning exactly the auto-lock row's combo and `[Save]`
/// above it, so both edges line up. Returns the language picked, if one was.
fn language_row(ui: &mut egui::Ui) -> Option<crate::i18n::Lang> {
    let (row, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), MENU_ROW_H),
        egui::Sense::hover(),
    );
    let mut row_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(menu_row_content(row))
            .layout(Layout::left_to_right(Align::Center)),
    );
    let ui = &mut row_ui;
    ui.add_space(MENU_ROW_INSET);
    ui.label(
        RichText::new(t().settings_language)
            .color(TEXT)
            .size(window::BODY_FONT),
    );
    let mut picked = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let label_w = AUTOLOCK_SAVE_W + ui.spacing().item_spacing.x + SETTINGS_COMBO_W;
        picked = language_combo(ui, "settings_language_combo", label_w, window::BODY_FONT);
    });
    picked
}

/// The language picker: a drop-down of every language (`Lang::ALL`, in order),
/// each by its own name, the one in use selected. `label_w` is the room for
/// the name, the triangle's not included (as [`SETTINGS_COMBO_W`]). Returns the
/// language picked this frame, when it is not the one in use.
pub(crate) fn language_combo(
    ui: &mut egui::Ui,
    id_salt: &str,
    label_w: f32,
    size: f32,
) -> Option<crate::i18n::Lang> {
    let current = crate::i18n::current();
    let mut chosen = current;
    egui::ComboBox::from_id_salt(id_salt)
        .width(label_w + ui.spacing().icon_spacing + ui.spacing().icon_width)
        .height(f32::INFINITY)
        .selected_text(RichText::new(current.native_name()).size(size))
        .show_ui(ui, |ui| {
            window::install_type_scale(ui);
            ui.visuals_mut().selection.bg_fill = theme::NOTE_SELECTED_BG;
            ui.visuals_mut().selection.stroke = egui::Stroke::new(1.0_f32, theme::TEXT_PRIMARY);
            for lang in crate::i18n::Lang::ALL {
                ui.selectable_value(
                    &mut chosen,
                    lang,
                    RichText::new(lang.native_name()).size(size),
                );
            }
        })
        .response
        .on_hover_text(t().language_hover);
    (chosen != current).then_some(chosen)
}

/// A rule in the Settings menu: one painted pixel in [`theme::BORDER`], in the
/// middle of the gap above the next row. It allocates nothing, so the row under
/// it is one `MENU_ROW_GAP` from the row above like every other (C7).
fn settings_rule(ui: &mut egui::Ui) {
    let y = (ui.cursor().top() - MENU_ROW_GAP / 2.0 - 0.5).round();
    let rect = egui::Rect::from_min_size(
        egui::pos2(ui.cursor().left(), y),
        Vec2::new(ui.available_width(), 1.0),
    );
    ui.painter().rect_filled(rect, 0.0, theme::BORDER);
}

/// The tick box on the TPM row: ticked exactly when the open vault is
/// TPM-bound.
///
/// An indicator, not a control — painted, taking no clicks — so the state can
/// be read at a glance in the same place in all three states. `on` is
/// [`crate::app::App::tpm_enabled`], which follows the vault header; `available`
/// is false only on a machine with no TPM, where the box is in the disabled
/// grey.
fn tpm_state_box(ui: &mut egui::Ui, on: bool, available: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(TPM_BOX_SIDE), egui::Sense::hover());
    // On whole pixels first — the label before it is not a whole number of
    // pixels wide, so the space it is given starts on a fraction of one (Part
    // 1.3, deviation table) — then pulled in by half a pixel so a 1 px stroke
    // painted on the edge of the rectangle lands on pixel centres, inside the
    // space that was allocated for it.
    let box_rect =
        egui::Rect::from_min_size(rect.min.round(), Vec2::splat(TPM_BOX_SIDE)).shrink(0.5);
    let frame = if available { GRAY } else { theme::DISABLED };
    ui.painter().rect(
        box_rect,
        1.0,
        egui::Color32::TRANSPARENT,
        egui::Stroke::new(1.0_f32, frame),
        egui::StrokeKind::Middle,
    );
    if on {
        let w = box_rect.width();
        let h = box_rect.height();
        ui.painter().add(egui::Shape::line(
            vec![
                box_rect.min + egui::vec2(w * 0.22, h * 0.52),
                box_rect.min + egui::vec2(w * 0.42, h * 0.76),
                box_rect.min + egui::vec2(w * 0.80, h * 0.24),
            ],
            egui::Stroke::new(1.6_f32, theme::SUCCESS),
        ));
    }
}

/// Side of the TPM row's tick box, in pixels.
const TPM_BOX_SIDE: f32 = 10.0;

// ── Delete leftover files ─────────────────────────────────────────────────────

/// What the Delete-leftover-files window asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftoversAction {
    /// [Delete All], after the acknowledgement was ticked.
    Delete,
    /// `← Back` to Settings.
    Back,
    /// `✕` or Escape.
    Close,
    /// The page control moved.
    Page(usize),
}

/// How many file names one page of the window lists: as many as fit the
/// full-note-area window's body (C1) —
/// `ui::window::tests::a_leftover_page_fits_and_one_more_file_would_not` holds
/// it to exactly that.
pub(crate) const LEFTOVERS_PER_PAGE: usize = 12;

/// The Delete-leftover-files sub-window: what Settings' leftover-files row used
/// to carry, unchanged in behaviour.
///
/// SECURITY: a restore writes `vault-safety-<ts>.agamemlock` beside the live
/// vault every time, and each one is a complete encrypted vault under the
/// password the replaced vault had. This window is the standing answer for the
/// ones already there.
///
/// The acknowledgement under the list arms [Delete All]: the button is
/// disabled until it is ticked, disabled again the instant it is unticked, and
/// the tick is reset on every opening (`cmd_open_delete_leftovers`) and after
/// the delete it armed. `files` was scanned once when the window opened.
pub fn show_delete_leftovers_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    files: &[std::path::PathBuf],
    confirmed: &mut bool,
    page: usize,
) -> Option<LeftoversAction> {
    let count = files.len();
    // Nothing to delete means nothing to confirm: a tick left behind by a
    // previous delete must not arm the button for the next set of files.
    if count == 0 {
        *confirmed = false;
    }
    let pages = window::Pages {
        index: page,
        count: window::page_count(count, LEFTOVERS_PER_PAGE),
    };
    let spec = window::Spec::sub(t().delete_leftovers_label, placement, true, None).paged(pages);
    let mut result = None;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let (line, color) = if count == 0 {
            (t().leftovers_none.to_owned(), GRAY)
        } else {
            (
                crate::i18n::plural(&t().leftovers_found, count as u64),
                theme::WARNING,
            )
        };
        window::text(ui, line, color);
        if count == 0 {
            return;
        }
        // Most of these are complete vaults, and this line is what says the
        // user can do something with one besides destroy it.
        window::text(ui, t().leftovers_restore, GRAY);
        window::slot(ui, LEFTOVERS_PER_PAGE, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for path in files
                .iter()
                .skip(pages.index * LEFTOVERS_PER_PAGE)
                .take(LEFTOVERS_PER_PAGE)
            {
                let name = path
                    .file_name()
                    .map_or_else(|| path.to_string_lossy(), |n| n.to_string_lossy());
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("\u{2022} {name}"))
                            .size(window::BODY_FONT)
                            .monospace()
                            .color(TEXT),
                    )
                    .truncate(),
                );
            }
        });
        // The acknowledgement, under the list it arms. The box says what
        // cannot be undone, so it has been read before the button will take a
        // click at all.
        ui.checkbox(
            confirmed,
            RichText::new(t().delete_confirm_label)
                .color(TEXT)
                .size(window::BODY_FONT),
        );
        // The colour is picked here rather than left to `add_enabled`: an
        // explicit colour survives `ui.disable()`, so a red button would go on
        // looking live while refusing every click.
        let fill = if *confirmed { DANGER } else { theme::DISABLED };
        let delete = footer.add_enabled(
            *confirmed,
            window::action_button(t().leftovers_delete_all, Some(fill)),
        );
        if delete.clicked() && *confirmed {
            result = Some(LeftoversAction::Delete);
        }
    });
    if let Some(p) = shown.page {
        return Some(LeftoversAction::Page(p));
    }
    if shown.close {
        return Some(LeftoversAction::Close);
    }
    if shown.back {
        return Some(LeftoversAction::Back);
    }
    result
}

/// The word the panic wipe asks for. Never translated: the instruction names
/// it exactly in every language.
pub(crate) const WIPE_WORD: &str = "WIPE";

/// The name of a check-only symbol at the end of a recovery code, in the
/// language in use, or `None` when the symbol is one a reader cannot lose.
/// Which symbols those are is `crypto::recovery_code`'s decision, and its
/// English names stay there for the command-line tool.
fn check_symbol_name(symbol: char) -> Option<&'static str> {
    crate::crypto::recovery_code::check_symbol_name(symbol)?;
    let c = t();
    Some(match symbol {
        '*' => c.symbol_asterisk,
        '~' => c.symbol_tilde,
        '$' => c.symbol_dollar,
        '=' => c.symbol_equals,
        _ => c.symbol_letter_u,
    })
}

/// How a dialog behaves while the job it started is still running.
///
/// `None` is idle; `Some(kind)` is busy, and the submit button says
/// [`crate::jobs::Kind::busy_label`] instead of its own name.
///
/// The discipline is the same in every dialog that can start a job, and it is
/// deliberately blunt:
///
/// * the whole window is disabled ([`window::Spec::busy`]), so no field takes
///   input and no button takes a click;
/// * the submit button's label is replaced rather than a spinner added;
/// * and `✕`, Escape and Back are refused with a status-bar hint (decision 33).
///   A derivation cannot be cancelled: the charge has already been taken and
///   the worker will finish regardless.
pub type Busy = Option<crate::jobs::Kind>;

/// The label of a dialog's main button: its own, or the job's while one runs.
fn busy_or(busy: Busy, label: &'static str) -> &'static str {
    busy.map_or(label, crate::jobs::Kind::busy_label)
}

/// A sub-window that is **one screen** (D5): no steps, no "Step X of N", and
/// `← Back` only when it was opened from Settings, where it abandons the flow.
fn one_screen(
    title: &str,
    placement: window::Placement,
    from_settings: bool,
    busy: Busy,
) -> window::Spec<'_> {
    window::Spec::sub(
        title,
        placement,
        window::back_shown(None, from_settings),
        None,
    )
    .busy(busy)
}

/// The new password and its confirmation, with the live checklist and the
/// strength meter between them — the block every one-screen password window
/// shares (D5). Returns the new-password field's and the confirmation field's
/// responses.
///
/// The order is the order the eye needs: the field, the rules it is being held
/// to, how strong it is, and then the confirmation. The meter's row is
/// reserved, so the confirmation field does not move on the first keystroke.
#[allow(clippy::too_many_arguments)] // two fields, each with its caption, id and hint
fn new_password_block(
    ui: &mut egui::Ui,
    (new_caption, new_id, new_hint): (&str, &str, &str),
    new_buf: &mut String,
    (confirm_caption, confirm_id, confirm_hint): (&str, &str, &str),
    confirm_buf: &mut String,
    meter: fn(&mut egui::Ui, &str),
) -> (egui::Response, egui::Response) {
    let new = labelled_password_field(ui, new_caption, new_id, new_buf, new_hint);
    draw_password_requirements(ui, new_buf, AsciiNote::UnderTheRules);
    crate::ui::reserved(
        ui,
        Vec2::new(ui.available_width(), strength_bar_height(ui)),
        Layout::left_to_right(Align::Center),
        |ui| meter(ui, new_buf),
    );
    let confirm =
        labelled_password_field(ui, confirm_caption, confirm_id, confirm_buf, confirm_hint);
    (new, confirm)
}

/// F15 change-password dialog: **one screen** (D6) — the current password,
/// the new one with its checklist and strength meter, the confirmation, and
/// one action button.
///
/// There is no derivation and no charge until the submit, which is the single
/// verification (decision 17). A failure on that submit reopens the dialog
/// with the error, and the job hand-off has already wiped all three fields
/// (`crate::i18n::t().cleared_on_failure`).
///
/// `← Back` (shown when opened from Settings) is [`SubDialogAction::Back`];
/// `✕` and Escape are [`SubDialogAction::Cancel`]. The field buffers stay owned
/// by `App` so they are zeroized on every exit (`App::clean_up_window`).
///
/// Returns `Some(SubDialogAction)` once the user acts, `None` while open.
#[allow(clippy::too_many_arguments)]
pub fn show_change_password_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    current_buf: &mut String,
    new_buf: &mut String,
    confirm_buf: &mut String,
    error: Option<&str>,
    busy: Busy,
    from_settings: bool,
) -> Option<SubDialogAction> {
    let spec = one_screen(t().change_password_title, placement, from_settings, busy);
    let mut pressed = false;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        let cur = labelled_password_field(
            ui,
            t().chpw_current,
            "chpwd_current",
            current_buf,
            t().chpw_current_hint,
        );
        window::focus_first(ui, &cur, "change_password", 0);
        new_password_block(
            ui,
            (
                t().common_new_password,
                "chpwd_new",
                t().common_new_password_hint,
            ),
            new_buf,
            (t().chpw_confirm, "chpwd_confirm", t().chpw_confirm_hint),
            confirm_buf,
            draw_master_strength_meter,
        );
        // Advice, in the neutral colour — never beside the checklist, which is
        // the rules.
        password_recommendation(ui);
        window::text(ui, t().change_pw_warning, DANGER);
        window::error_slot(ui, CHANGE_PW_ERROR_ROWS, error.unwrap_or(""));
        let ready = !current_buf.is_empty()
            && password_requirements_met(new_buf)
            && !confirm_buf.is_empty();
        let button = footer.add_enabled(
            ready,
            window::action_button(busy_or(busy, t().chpw_button), Some(PRIMARY)),
        );
        pressed = ready && (button.clicked() || enter);
    });

    let result = if shown.close {
        Some(SubDialogAction::Cancel)
    } else if shown.back {
        Some(SubDialogAction::Back)
    } else if pressed {
        // A "change" that leaves the password where it was is not one, and
        // it would otherwise spend an Argon2id derivation and rewrite the
        // vault to achieve nothing.
        Some(if new_buf == current_buf {
            SubDialogAction::SameAsCurrent
        } else {
            SubDialogAction::Submit
        })
    } else {
        None
    };
    if matches!(
        result,
        Some(SubDialogAction::Cancel | SubDialogAction::Back)
    ) {
        window::release_focus(ctx, "change_password");
    }
    if busy.is_some() {
        return None;
    }
    result
}

// ── Delete confirmation ───────────────────────────────────────────────────────

/// Returns `Some(true)` if confirmed, `Some(false)` if cancelled, `None` while open.
pub fn show_delete_confirm(ctx: &egui::Context) -> Option<bool> {
    let mut result = None;
    // The title bar's `\u{2715}`, which is this dialog's only way out other than
    // the key: the [Cancel] button beside [Delete] was a pure dismissal and is
    // gone. No `\u{2190} Back` — deleting a note is not a flow opened from the
    // Settings window.
    let crossed = crate::ui::closable_dialog(
        ctx,
        t().delete_title,
        |w| w.min_width(300.0).max_width(340.0),
        |ui| {
            ui.label(
                RichText::new(t().delete_question)
                    .color(DANGER)
                    .size(15.0)
                    .strong(),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(t().delete_cannot_undo).color(GRAY).size(13.0));
            ui.add_space(12.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let confirm = ui.add(
                        egui::Button::new(
                            RichText::new(t().delete_button).color(ON_DARK).size(15.0),
                        )
                        .fill(DANGER)
                        .min_size(Vec2::new(90.0, 30.0)),
                    );
                    if confirm.clicked() {
                        result = Some(true);
                    }
                },
            );
        },
    );

    // A button that already answered this frame is not overridden by the close.
    if crossed && result.is_none() {
        result = Some(false);
    }
    result
}

// ── Unsaved changes on note switch ────────────────────────────────────────────

/// What the Unsaved Changes question was answered with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsavedAnswer {
    /// [Save]: write the edit, then switch.
    Save,
    /// [Discard]: drop the edit, then switch.
    Discard,
    /// Escape: neither — stay on the note being edited, the edit untouched.
    Stay,
}

/// Asks whether to save the open edit before switching to another note.
///
/// Returns the answer, or `None` while the dialog is still open.
///
/// **Escape is Stay** (`DEC-2`, the owner's decision of 2026-12-21). It used to
/// be Discard, on the reasoning that Escape is the way out of a modal — but here
/// that way out destroyed the edit, with no other route back: the dialog has no
/// `✕`. Escape is the key someone presses to back out, and backing out of a
/// question about losing work must not lose it; it must not be Save either,
/// which would rewrite the vault from a key pressed to back out. So it answers
/// neither: the switch is abandoned and the edit stays as it was.
pub fn show_unsaved_changes_dialog(ctx: &egui::Context) -> Option<UnsavedAnswer> {
    let mut result: Option<UnsavedAnswer> = None;

    egui::Window::new(t().unsaved_title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .min_width(280.0)
        .max_width(320.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(t().unsaved_question)
                    .size(13.0)
                    .color(TEXT)
                    .strong(),
            );
            ui.add_space(5.0);
            ui.label(RichText::new(t().unsaved_detail).size(11.5).color(GRAY));
            ui.add_space(10.0);

            // `allocate_ui_with_layout`, not a bare `with_layout`: egui fills
            // the cross axis of a vertically centred horizontal layout, so a
            // bare one claims the whole remaining height and pushes the button
            // row — and the window's own frame — off the 414 px screen.
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let save = ui.add(
                        egui::Button::new(RichText::new(t().common_save).color(ON_DARK).size(13.0))
                            .fill(PRIMARY)
                            .min_size(Vec2::new(84.0, 25.0)),
                    );
                    let discard = crate::ui::button(ui, t().unsaved_discard, 13.0, TEXT);

                    if save.clicked() {
                        result = Some(UnsavedAnswer::Save);
                    }
                    if discard.clicked() {
                        result = Some(UnsavedAnswer::Discard);
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(UnsavedAnswer::Stay);
                    }
                },
            );
        });

    result
}

// ── New note dialog ───────────────────────────────────────────────────────────

/// What the New note dialog came back with.
///
/// Two variants rather than the empty string that used to mean "cancelled":
/// that convention could not tell [Create] with an empty title from Escape, so
/// an empty submit **closed the dialog silently** (pre-release prompt 1, 1.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewNoteOutcome {
    /// Escape or the title bar's `\u{2715}`: close, with no error.
    Cancel,
    /// [Create] or Enter with a title that is not blank — trimmed by the
    /// caller, which still owns the duplicate check.
    Create(String),
}

/// The New note dialog.
///
/// [Create] and Enter with a blank title do not close it: they put
/// `t().new_note_empty_title` in `error`, in the existing error slot and colour,
/// and keep the focus in the field. Any edit of the title clears `error`.
/// Escape and the `\u{2715}` close it with no error.
pub fn show_new_note_dialog(
    ctx: &egui::Context,
    title_buf: &mut String,
    error: &mut String,
) -> Option<NewNoteOutcome> {
    let mut result: Option<NewNoteOutcome> = None;
    // The title bar's `\u{2715}`: this dialog's "no", the same thing Escape
    // produces. The [Cancel] button that said it a third time is gone.
    let crossed = crate::ui::closable_dialog(
        ctx,
        t().new_note_title,
        |w| w.min_width(340.0).max_width(380.0),
        |ui| {
            ui.label(
                RichText::new(fill(t().new_note_label, &[("max", &MAX_TITLE_LEN)]))
                    .color(TEXT)
                    .size(14.0),
            );
            ui.add_space(6.0);

            let te = egui::TextEdit::singleline(title_buf)
                .id(egui::Id::new("new_note_title"))
                .desired_width(f32::INFINITY)
                .hint_text(t().new_note_hint);
            let resp = text_edit_with_hint(ui, te);
            focus_on_open(ui, &resp, "new_note");
            if resp.changed() {
                error.clear();
            }

            // Clamp to the model's title limit. This used to be a hard-coded
            // 20, which silently truncated titles the model would have
            // accepted once MAX_TITLE_LEN was raised.
            if title_buf.chars().count() > MAX_TITLE_LEN {
                *title_buf = title_buf.chars().take(MAX_TITLE_LEN).collect();
            }

            if !error.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(error.as_str()).color(DANGER).size(13.0));
            }

            ui.add_space(12.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let ok = ui.add(
                        egui::Button::new(
                            RichText::new(t().new_note_create).color(ON_DARK).size(15.0),
                        )
                        .fill(PRIMARY)
                        .min_size(Vec2::new(90.0, 30.0)),
                    );

                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));

                    if escape {
                        result = Some(NewNoteOutcome::Cancel);
                    } else if ok.clicked() || enter {
                        // Enter makes a single-line field give up the focus,
                        // and a click on [Create] takes it: either way it goes
                        // back to the title, so a refused submit — this one or
                        // the caller's duplicate check — leaves the user typing
                        // where they were.
                        resp.request_focus();
                        let title = title_buf.trim();
                        if title.is_empty() {
                            t().new_note_empty_title.clone_into(error);
                        } else {
                            result = Some(NewNoteOutcome::Create(title.to_owned()));
                        }
                    }
                },
            );
        },
    );

    // A button that already answered this frame is not overridden by the close.
    if crossed && result.is_none() {
        result = Some(NewNoteOutcome::Cancel);
    }
    if result.is_some() {
        release_focus_marker(ctx, "new_note");
    }
    result
}

// ── Wipe confirm dialog ───────────────────────────────────────────────────────

/// Returns `Some(Ok(()))` when confirmed (user typed "WIPE" and clicked "Wipe
/// Forever"), `Some(Err(leave))` on `✕`, Escape or Back, `None` while open.
///
/// SECURITY: every way out abandons; the only thing that destroys the vault is
/// the explicit button, and only once `WIPE` has been typed — and even that only
/// arms the second confirmation.
pub fn show_wipe_confirm_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    input: &mut String,
    from_settings: bool,
) -> Option<Result<(), Leave>> {
    let at = step_of(0, 1);
    let spec = window::Spec::sub(
        t().wipe_title,
        placement,
        window::back_shown(Some(at), from_settings),
        None,
    );
    let mut result: Option<Result<(), Leave>> = None;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        ui.label(
            RichText::new(t().wipe_destroys)
                .color(DANGER)
                .size(window::BODY_FONT)
                .strong(),
        );
        // What goes and what does not — the two things someone typing WIPE
        // under pressure needs. "A huge one, only what unlocks it": see
        // `security::wipe::destroy_contents`.
        window::text(ui, t().wipe_what, TEXT);
        window::text(ui, t().wipe_not_copies, DANGER);
        window::text(ui, fill(t().wipe_type_word, &[("word", &WIPE_WORD)]), TEXT);
        let te = egui::TextEdit::singleline(input)
            .id(egui::Id::new("wipe_confirm_input"))
            .desired_width(f32::INFINITY)
            .hint_text(WIPE_WORD);
        let resp = text_edit_with_hint(ui, te);
        window::focus_first(ui, &resp, "wipe_confirm", 0);

        let confirmed = input.as_str() == WIPE_WORD;
        if window::step_footer(
            footer,
            at,
            crate::i18n::t().next_label,
            false,
            t().wipe_forever,
            confirmed,
            DANGER,
            enter,
        ) == window::Press::Action
        {
            result = Some(Ok(()));
        }
    });
    if shown.close {
        result = Some(Err(Leave::Cancel));
    } else if shown.back {
        result = Some(Err(Leave::Back));
    }
    if result.is_some() {
        window::release_focus(ctx, "wipe_confirm");
    }
    result
}

/// The Tag Names dialog: the seven tags' display names, edited together.
///
/// One tag per row, in a single column: a `#` in the tag's colour, then a text
/// box across the rest of the row — all seven on one screen. The box shows the name the vault uses now, and its
/// hint is the tag's default — so an emptied box says what it will fall back
/// to. `char_limit` is [`MAX_SECTION_NAME_LEN`], so an over-long name cannot be
/// typed. Opened from Settings, so it carries `\u{2190} Back`.
///
/// Save hands the seven back to the caller, which commits them through
/// `VaultPayload::rename_sections` — all of them or, when one is refused (a
/// duplicate name), none, with the reason in `error` and the dialog left open.
///
/// Returns `Some(Ok(()))` on Save, `Some(Err(leave))` on Back, Escape or the
/// `\u{2715}`, and `None` while open.
///
/// [`MAX_SECTION_NAME_LEN`]: crate::notes::model::MAX_SECTION_NAME_LEN
pub fn show_section_names_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    names: &mut [String; crate::notes::model::SECTION_COUNT],
    error: &str,
    from_settings: bool,
) -> Option<Result<(), Leave>> {
    use crate::notes::model::{Section, MAX_SECTION_NAME_LEN};
    let at = step_of(0, 1);
    let spec = window::Spec::sub(
        t().tag_names_title,
        placement,
        window::back_shown(Some(at), from_settings),
        None,
    );
    let mut result: Option<Result<(), Leave>> = None;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        // The instruction: one row (C3).
        window::text(ui, tag_names_instruction(), GRAY);
        // One tag per row, in one column: the `#` in the tag's colour, then the
        // name field across the rest of the row (C3).
        for section in Section::ALL {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(TAG_HASH_W, TAG_ROW_H),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_size(Vec2::new(TAG_HASH_W, TAG_ROW_H));
                        ui.label(
                            RichText::new("#")
                                .color(theme::section_color(section))
                                .size(window::BODY_FONT)
                                .strong(),
                        );
                    },
                );
                let te = egui::TextEdit::singleline(&mut names[section.index()])
                    .id(egui::Id::new(("section_name_input", section.index())))
                    .char_limit(MAX_SECTION_NAME_LEN)
                    .text_color(theme::section_color(section))
                    .desired_width(ui.available_width())
                    .hint_text(section.default_name());
                let resp = text_edit_with_hint(ui, te);
                if section == Section::Red {
                    window::focus_first(ui, &resp, "section_names", 0);
                }
            });
        }
        window::slot(ui, 1, |ui| {
            if !error.is_empty() {
                window::text(ui, error, DANGER);
            }
        });
        if window::step_footer(
            footer,
            at,
            crate::i18n::t().next_label,
            false,
            t().common_save,
            true,
            PRIMARY,
            enter,
        ) == window::Press::Action
        {
            result = Some(Ok(()));
        }
    });
    if shown.close {
        result = Some(Err(Leave::Cancel));
    } else if shown.back {
        result = Some(Err(Leave::Back));
    }
    if result.is_some() {
        window::release_focus(ctx, "section_names");
    }
    result
}

/// Width of the `#` in front of each Tag Names box.
const TAG_HASH_W: f32 = 10.0;
/// Height of one Tag Names row — a single-line field's.
const TAG_ROW_H: f32 = 20.0;

/// The one-row instruction above the Tag Names fields.
pub(crate) fn tag_names_instruction() -> String {
    fill(
        t().tag_names_instruction,
        &[("max", &crate::notes::model::MAX_SECTION_NAME_LEN)],
    )
}

/// Second and last wipe confirmation.
///
/// Typing "WIPE" is easy to do on autopilot, and the action it arms is
/// irreversible. This dialog exists purely so the destructive click is a
/// separate, deliberate one — and its button is deliberately **not** bound to
/// Enter: the previous dialog already consumed an Enter press, and inheriting it
/// here would let one keystroke fall through both confirmations.
/// How long [`show_wipe_final_confirm_dialog`]'s button stays disabled after
/// the dialog appears (`BUG-10`).
///
/// [Wipe Forever], which opens this dialog, and [Permanently Wipe] are both the
/// rightmost button of the same footer, so they overlap on screen: the second
/// click of a double-click on the first used to land on the second, and egui
/// reports it as a click — a wipe nobody decided on. Windows' default
/// double-click time is 500 ms; one second is longer than that and still
/// shorter than anyone reads the dialog's three lines in.
pub const WIPE_FINAL_ARM_DELAY: std::time::Duration = std::time::Duration::from_secs(1);

pub fn show_wipe_final_confirm_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    from_settings: bool,
    armed_in: std::time::Duration,
) -> Option<Result<(), Leave>> {
    let at = step_of(0, 1);
    let spec = window::Spec::sub(
        t().wipe_final_title,
        placement,
        window::back_shown(Some(at), from_settings),
        None,
    );
    let mut result: Option<Result<(), Leave>> = None;
    let shown = window::show(ctx, &spec, |ui, footer| {
        ui.label(
            RichText::new(t().wipe_sure)
                .color(DANGER)
                .size(window::BODY_FONT)
                .strong(),
        );
        window::text(ui, t().wipe_all_notes, TEXT);
        window::text(ui, t().wipe_cannot_undo, TEXT);
        // `BUG-10`: dead until the arming delay has passed, so the destructive
        // click cannot be the second half of the double-click that opened this.
        let armed = armed_in.is_zero();
        if !armed {
            ui.ctx().request_repaint_after(armed_in);
        }
        let wipe_btn = footer.add_enabled(
            armed,
            egui::Button::new(
                RichText::new(t().wipe_permanently)
                    .color(DANGER)
                    .size(window::BODY_FONT),
            )
            .min_size(Vec2::new(160.0, window::BUTTON_H)),
        );
        if armed && wipe_btn.clicked() {
            result = Some(Ok(()));
        }
    });
    if shown.close {
        result = Some(Err(Leave::Cancel));
    } else if shown.back {
        result = Some(Err(Leave::Back));
    }
    result
}

// ── Name migration dialog ─────────────────────────────────────────────────────

/// Shown once after opening a v1 vault to collect a display name.
///
/// Returns `Some(Ok(name))` on confirm, `Some(Err(()))` on skip, `None` while open.
pub fn show_name_migration_dialog(
    ctx: &egui::Context,
    name_buf: &mut String,
    error: &str,
) -> Option<Result<String, ()>> {
    let mut result: Option<Result<String, ()>> = None;

    egui::Window::new(t().name_title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .min_width(360.0)
        .max_width(400.0)
        .show(ctx, |ui| {
            ui.label(RichText::new(t().name_without).color(TEXT).size(14.0));
            ui.add_space(4.0);
            ui.label(RichText::new(t().name_give).color(GRAY).size(12.0));
            ui.add_space(6.0);

            let te = egui::TextEdit::singleline(name_buf)
                .desired_width(f32::INFINITY)
                .hint_text(t().name_hint);
            let resp = text_edit_with_hint(ui, te);
            focus_on_open(ui, &resp, "name_migration");

            // Filter to allowed chars and clamp length
            name_buf.retain(|c| c.is_ascii_alphanumeric() || c == '-');
            if name_buf.chars().count() > 20 {
                *name_buf = name_buf.chars().take(20).collect();
            }

            if !error.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(error).color(DANGER).size(13.0));
            }

            ui.add_space(12.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let ok = ui.add(
                        egui::Button::new(RichText::new(t().name_save).color(ON_DARK).size(15.0))
                            .fill(PRIMARY)
                            .min_size(Vec2::new(100.0, 30.0)),
                    );
                    let skip = crate::ui::button(ui, t().name_skip, 15.0, TEXT);

                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));

                    if ok.clicked() || enter {
                        result = Some(Ok(name_buf.clone()));
                    }
                    if skip.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(Err(()));
                    }
                },
            );
        });

    if result.is_some() {
        release_focus_marker(ctx, "name_migration");
    }
    result
}

// ── Restore password dialog ───────────────────────────────────────────────────

/// Everything the restore-password window shows that it does not edit.
pub struct RestorePasswordView<'a> {
    /// The vault name read from the backup file's header.
    pub vault_name: &'a str,
    /// The file's date, or empty when the filesystem will not say.
    pub file_date: &'a str,
    /// Whether the file needs its recovery code — from its own header flag.
    pub needs_recovery_code: bool,
    /// The inline error.
    pub error: &'a str,
    /// `None` = no delay; `Some(0)` = delay just expired; `Some(n)` = n seconds
    /// still remaining (forward and submit disabled, showing [`wait_label`]).
    pub delay_remaining: Option<u64>,
    /// The attempt counter, which decides the lockout warning.
    pub failed_attempts: u32,
    /// The job this window is waiting on.
    pub busy: Busy,
    /// Whether the flow was opened from Settings.
    pub from_settings: bool,
    /// Where the window goes: in the note area, or centred over the lock
    /// screen.
    pub placement: window::Placement,
}

/// Asks for the backup file's password — and, for a two-secret backup, its
/// recovery code in the field right under it — before decryption: **one
/// screen** (D9).
///
/// The file's facts, the "This will REPLACE your current vault" warning, the
/// password, the recovery code when the file's own header flag says it needs
/// one, the error and the lockout warning. While the attempt delay runs the
/// action button shows the countdown and takes no click. Nothing here derives a
/// key or charges anything: the single verification and the single charge are
/// the submit's, exactly as before (decision 17). A failure reopens the window
/// with the error.
///
/// SECURITY: the code field is a second secret, not a second password, and this
/// dialog says nothing about which of the two was wrong when a restore fails —
/// because nothing it is handed knows. One key is derived from both; see
/// `crypto::kdf::derive_recovery_master`. The throttle is untouched: the same
/// one charge per submit.
///
/// Returns `Some(Ok((password, recovery_code)))` on submit, `Some(Err(leave))`
/// on the way out, `None` while open.
#[allow(clippy::too_many_lines)]
pub fn show_restore_password_dialog(
    ctx: &egui::Context,
    view: &RestorePasswordView<'_>,
    password_buf: &mut String,
    recovery_code_buf: &mut String,
) -> Option<Result<(String, String), Leave>> {
    let spec = one_screen(
        t().restore_password_title,
        view.placement,
        view.from_settings,
        view.busy,
    );
    let delay_active = view.delay_remaining.is_some_and(|s| s > 0);
    let mut pressed = false;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        ui.label(
            RichText::new(fill(
                t().restore_vault_in_file,
                &[("name", &view.vault_name)],
            ))
            .color(TEXT)
            .size(window::BODY_FONT)
            .strong(),
        );
        // Reserved: empty when the filesystem will not say, and a window
        // one line shorter for one kind of file is a window that moves.
        window::slot(ui, 1, |ui| {
            if !view.file_date.is_empty() {
                window::text(
                    ui,
                    fill(t().restore_file_date, &[("date", &view.file_date)]),
                    GRAY,
                );
            }
        });
        ui.label(
            RichText::new(t().restore_replaces)
                .color(DANGER)
                .size(window::BODY_FONT)
                .strong(),
        );
        window::text(ui, t().restore_safety_note, GRAY);
        let resp = labelled_password_field(
            ui,
            t().common_backup_password,
            "restore_pwd",
            password_buf,
            t().common_backup_password_hint,
        );
        window::focus_first(ui, &resp, "restore_password", 0);
        if view.needs_recovery_code {
            // Not a password field: a recovery code is read off paper and
            // typed back, so masking it helps nobody type it correctly.
            field_row(ui, |ui| {
                field_caption(ui, t().restore_code);
                let code = ui.add(
                    egui::TextEdit::singleline(recovery_code_buf)
                        .id_salt("restore_recovery_code")
                        .hint_text(t().restore_code_hint)
                        .desired_width(f32::INFINITY),
                );
                // SECURITY (`SEC-01`, `SEC-04`): the code is the second secret of
                // a backup, and it gets the password box's treatment — no undo
                // history for Ctrl+Z to bring back once the buffer is wiped, and
                // no input method that sees it first.
                crate::ui::clear_undo_history(ui.ctx(), code.id);
                crate::ui::refuse_input_method(ui, &code);
            });
        }
        // The error line and the lockout warning share one reserved block,
        // under the fields and above the button: the last thing read before
        // the next guess is made.
        let warned = usize::from(lockout_warning(view.failed_attempts).is_some());
        window::error_slot_over(ui, RESTORE_PW_ERROR_ROWS + 1, view.error, warned, |ui| {
            draw_lockout_warning(ui, view.failed_attempts);
        });
        // Busy wins over the countdown, and the countdown over the name.
        let label = match (view.busy, view.delay_remaining.filter(|s| *s > 0)) {
            (Some(kind), _) => kind.busy_label().to_owned(),
            (None, Some(secs)) => wait_label(secs),
            (None, None) => t().restore_button.to_owned(),
        };
        let button =
            footer.add_enabled(!delay_active, window::action_button(&label, Some(PRIMARY)));
        pressed = !delay_active && (button.clicked() || enter);
    });

    let result = if shown.close {
        Some(Err(Leave::Cancel))
    } else if shown.back {
        Some(Err(Leave::Back))
    } else if pressed {
        Some(Ok((password_buf.clone(), recovery_code_buf.clone())))
    } else {
        None
    };
    if result.is_some() {
        window::release_focus(ctx, "restore_password");
    }
    if view.busy.is_some() {
        return None;
    }
    result
}

// ── Restore new-password dialog ───────────────────────────────────────────────

/// Shown after the backup is decrypted: the user sets the password this
/// device will open the restored vault with — **one screen** (D9): what was
/// opened, the new password with its checklist and meter, the confirmation,
/// and the acknowledgement box (`L4`, 2026-12-14) that gates [Restore]
/// exactly as the create screen's box gates [Create vault].
///
/// Returns `Some(Ok((new_pw, confirm_pw)))` on submit, `Some(Err(leave))` on
/// the way out, `None` while open.
#[allow(clippy::too_many_arguments)]
pub fn show_restore_new_password_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    vault_name: &str,
    new_pw_buf: &mut String,
    confirm_buf: &mut String,
    error: &mut String,
    understood: &mut bool,
    busy: Busy,
    from_settings: bool,
) -> Option<Result<(String, String), Leave>> {
    let spec = one_screen(
        t().restore_new_password_title,
        placement,
        from_settings,
        busy,
    );
    let mut pressed = false;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        ui.label(
            RichText::new(fill(t().restore_backup_opened, &[("name", &vault_name)]))
                .color(theme::SUCCESS)
                .size(window::BODY_FONT)
                .strong(),
        );
        window::text(ui, t().restore_new_pw_intro, GRAY);
        let (new, confirm) = new_password_block(
            ui,
            (
                t().common_new_password,
                "restore_new_pwd",
                t().common_new_password_hint,
            ),
            new_pw_buf,
            (
                t().common_confirm_password,
                "restore_new_confirm",
                t().common_confirm_password_hint,
            ),
            confirm_buf,
            draw_strength_bar,
        );
        window::focus_first(ui, &new, "restore_new_password", 0);
        if new.changed() || confirm.changed() {
            error.clear();
        }
        window::text(ui, t().restore_new_pw_warning, DANGER);
        ui.checkbox(
            understood,
            RichText::new(t().restore_understand)
                .color(TEXT)
                .size(window::BODY_FONT),
        );
        window::error_slot(ui, RESTORE_NEW_PW_ERROR_ROWS, error);
        // Gated on the checklist, like every other place a new master password
        // is chosen, and on the acknowledgement (`L4`).
        let ready = password_requirements_met(new_pw_buf) && !confirm_buf.is_empty() && *understood;
        let button = footer.add_enabled(
            ready,
            window::action_button(busy_or(busy, t().settings_restore), Some(PRIMARY)),
        );
        pressed = ready && (button.clicked() || enter);
    });

    let result = if shown.close {
        Some(Err(Leave::Cancel))
    } else if shown.back {
        Some(Err(Leave::Back))
    } else if pressed {
        Some(Ok((new_pw_buf.clone(), confirm_buf.clone())))
    } else {
        None
    };
    if matches!(result, Some(Err(_))) {
        window::release_focus(ctx, "restore_new_password");
    }
    if busy.is_some() {
        return None;
    }
    result
}

// ── Backup password dialog ────────────────────────────────────────────────────

/// Back up vault, screen 1 of 2 (D7): the explanation, the backup password and
/// its confirmation with the live checklist and the strength meter, and
/// [Choose location…], which opens the native save dialog.
///
/// Held to the same standard as every other place a new password is chosen — a
/// confirmation field, the live checklist, the strength meter, and a button
/// that stays disabled until every rule is met. A typo here is not discovered
/// for years, and when it is, this file is the only copy left.
///
/// Nothing is written from here: the file is written only from screen 2, once
/// its checkbox is ticked and [Create backup] pressed.
///
/// Returns `Some(Ok((password, confirm)))` on submit, `Some(Err(leave))` on the
/// way out, `None` while the dialog is open.
#[allow(clippy::too_many_arguments)]
pub fn show_backup_password_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    pw_buf: &mut String,
    confirm_buf: &mut String,
    error: &mut String,
    busy: Busy,
    from_settings: bool,
) -> Option<Result<(String, String), Leave>> {
    let spec = one_screen(t().backup_password_title, placement, from_settings, busy);
    let mut pressed = false;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        window::text(ui, t().backup_intro, GRAY);
        let (new, confirm) = new_password_block(
            ui,
            (
                t().common_backup_password,
                "backup_pwd",
                t().common_backup_password_hint,
            ),
            pw_buf,
            (
                t().common_confirm_password,
                "backup_pwd_confirm",
                t().common_confirm_password_hint,
            ),
            confirm_buf,
            draw_strength_bar,
        );
        window::focus_first(ui, &new, "backup_password", 0);
        if new.changed() || confirm.changed() {
            error.clear();
        }
        window::text(ui, t().backup_warning, DANGER);
        window::error_slot(ui, BACKUP_ERROR_ROWS, error);
        let ready = password_requirements_met(pw_buf) && !confirm_buf.is_empty();
        let button = footer.add_enabled(
            ready,
            window::action_button(busy_or(busy, t().backup_continue_label), Some(PRIMARY)),
        );
        pressed = ready && (button.clicked() || enter);
    });

    let result = if shown.close {
        Some(Err(Leave::Cancel))
    } else if shown.back {
        Some(Err(Leave::Back))
    } else if pressed {
        Some(Ok((pw_buf.clone(), confirm_buf.clone())))
    } else {
        None
    };
    if matches!(result, Some(Err(_))) {
        window::release_focus(ctx, "backup_password");
    }
    if busy.is_some() {
        return None;
    }
    result
}

// ── Backup recovery-code dialog ───────────────────────────────────────────────

/// Size of the code itself: large monospace (D7), the one place a window body
/// goes above [`window::HEADING_FONT`] — it is the thing being read off.
pub(crate) const RECOVERY_CODE_FONT: f32 = 18.0;

/// What screen 2 asks its caller to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryCodeAction {
    /// [Copy]: put the code on the clipboard, through
    /// `security::clipboard::write_recovery_code` and nothing else.
    Copy,
    /// [Create backup], with the box ticked: write the file.
    Create,
    /// `← Back`, with the box ticked: back to screen 1. The code and the staged
    /// backup are dropped; the next [Choose location…] draws a new code.
    Back,
    /// `✕` or Escape, with the box ticked: abandon the backup. Nothing is
    /// written.
    Cancel,
}

/// Back up vault, screen 2 of 2 (D7): the recovery code the backup is about to
/// be written under, in large monospace, with [Copy] and the mandatory
/// checkbox.
///
/// SECURITY — why this comes **before** the file is written, not after: the
/// code is an *input* to the backup's key. Shown afterwards, there is a window
/// in which the file exists and the code does not — an auto-lock mid-job wipes
/// every secret, including a code nobody had seen, for a backup that had just
/// been written.
///
/// SECURITY — **the gate.** [Create backup] is enabled only while `saved` is
/// ticked, and nothing else writes the file. While it is unticked the window
/// is *held*: `✕`, `← Back` and Escape do nothing but say why on the status
/// bar ([`window::Spec::held`]), and the main window refuses its top-bar
/// triggers, the note list, its header, the search bar and every shortcut with
/// the same line (`App::refuse_behind_window`). Lock and quit are not refused —
/// Ctrl+L, the padlock, auto-lock and closing the application all still work,
/// and every one of them drops the code and the staged backup without writing
/// anything (`App::lock`, `App::clean_up_window`).
///
/// # [Copy] (D8)
///
/// **Owner's ruling (UI pass 3).** A Copy button, as a deliberate and narrow
/// exception to "clipboard writes go only through egui's copy channel": the
/// code is written by `security::clipboard::write_recovery_code`, which marks
/// it excluded from the clipboard history and the cloud clipboard and fails
/// closed if it cannot, and it gets the 30-second auto-clear. The code label is
/// **not** selectable, so `Ctrl+C` cannot put it on egui's channel as well.
///
/// # The check symbol
///
/// A code's last character is a check symbol, and five of the thirty-seven it
/// can be never appear in the body of one. When a code ends in one, the line
/// under it says which one in words — see
/// [`crate::crypto::recovery_code::check_symbol_name`].
///
/// SECURITY — the code is rendered on **every frame** and the rendering dies
/// with the frame: `code.render()` returns a `Zeroizing<String>`. The 16 bytes
/// live in `App::backup_recovery_code`, wiped on every exit from this flow.
///
/// # While the backup is written (`DEC-11`)
///
/// [Create backup] hands the code to the job, so `code` is `None` from then on;
/// the window stays up regardless, with `busy` set: the body disabled, the code's
/// place left empty at its own height, the button reading the job's busy label
/// ("Encrypting…"), and `✕`, `← Back` and Escape refused, as every window does
/// while its own job runs (§12, decision 33). It used to close the moment the
/// job started, so nothing said a backup was being written and another window
/// could be opened over the flow. The code is **not** kept for this view:
/// `RecoveryCode` is deliberately not `Clone`, and a second copy for a progress
/// screen would be a second copy to wipe.
///
/// Returns `Some(action)` once the user acts, `None` while open.
pub fn show_backup_recovery_code_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    code: Option<&crate::crypto::recovery_code::RecoveryCode>,
    saved: &mut bool,
    busy: Busy,
) -> Option<RecoveryCodeAction> {
    let spec = window::Spec::sub(t().recovery_code_title, placement, true, None)
        .held(!*saved && busy.is_none())
        .busy(busy);
    let mut action = None;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        window::text(ui, t().recovery_code_intro, TEXT);
        // WARN-01 / disclaimer 3 (2026-12-07): uninstalling deletes the vault,
        // so it must not be the only copy. Here rather than on the password
        // step, which has no height left for it — the owner's decision.
        window::text(ui, t().backup_uninstall_warning, TEXT);
        {
            // Rendered here, used here, wiped when this scope ends. With the
            // code handed to the job, a space holds its line at the same height.
            let rendered = code.map_or_else(
                || zeroize::Zeroizing::new(" ".to_owned()),
                crate::crypto::recovery_code::RecoveryCode::render,
            );
            ui.add_space(RECOVERY_CODE_GAP);
            ui.add(
                egui::Label::new(
                    RichText::new(rendered.as_str())
                        .color(TEXT)
                        .size(RECOVERY_CODE_FONT)
                        .monospace()
                        .strong(),
                )
                // SECURITY (D8): not selectable, so the code reaches the
                // clipboard only through [Copy] — never through egui's copy
                // channel, which `Ctrl+C` on a selection would use.
                .selectable(false),
            );
            // Reserved, so the window is one height for all thirty-seven codes.
            window::slot(ui, 1, |ui| {
                if let Some(name) = rendered.chars().next_back().and_then(check_symbol_name) {
                    window::text(ui, fill(t().code_last_character, &[("name", &name)]), GRAY);
                }
            });
        }
        if ui
            .add(window::action_button(t().recovery_code_copy_label, None))
            .clicked()
        {
            action = Some(RecoveryCodeAction::Copy);
        }
        window::text(ui, t().recovery_code_keep_apart, DANGER);
        ui.add_space(RECOVERY_CODE_GAP);
        ui.checkbox(
            saved,
            RichText::new(t().recovery_code_ack)
                .color(TEXT)
                .size(window::BODY_FONT),
        );
        // The gate: nothing writes a backup until the box is ticked. Enter is
        // bound to the same condition. While the job runs the button says so,
        // and is dead.
        let live = *saved && busy.is_none() && code.is_some();
        let label = busy.map_or_else(
            || t().create_backup_label.to_owned(),
            |kind| kind.busy_label().to_owned(),
        );
        let button = footer.add_enabled(live, window::action_button(&label, Some(PRIMARY)));
        if live && (button.clicked() || enter) {
            action = Some(RecoveryCodeAction::Create);
        }
    });
    // `window::show` reports neither while the window is held.
    if shown.close {
        action = Some(RecoveryCodeAction::Cancel);
    } else if shown.back {
        action = Some(RecoveryCodeAction::Back);
    }
    action
}

/// Extra space around the code.
const RECOVERY_CODE_GAP: f32 = 4.0;

// ── Restore safety-copy notice ────────────────────────────────────────────────

/// What the user decided about the safety copy a restore just wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SafetyCopyAction {
    /// Overwrite and remove the file through `security::wipe::secure_delete`.
    SecureDelete,
    /// Leave it where it is.
    ///
    /// What Escape and the `✕` mean too: a dialog about deleting a backup must
    /// not treat the one key people press to make a window go away as consent
    /// to destroy it.
    Keep,
    /// [Copy path]: the full path is on egui's copy channel already.
    CopiedPath,
}

/// How many rows the Safety copy notice gives the path.
///
/// The path wraps across these rows and no further; a longer one is shortened
/// in the middle for display (see [`elide_middle`]) and [Copy path] still copies
/// it whole. `the_safety_copy_path_wraps_and_is_elided_beyond_its_rows` records
/// how many characters that is.
pub(crate) const SAFETY_PATH_ROWS: usize = 3;

/// Offers to destroy the safety copy a restore left behind.
///
/// SECURITY: that file is a complete, decryptable vault under the password the
/// *replaced* vault had — very often a password the user has just moved away
/// from. The path is shown because the user may want to look at the file before
/// agreeing to lose it; it wraps, it is never scrolled, and [Copy path] copies
/// it whole through egui's copy channel (`PlatformOutput::copied_text`), which
/// is what arms the 30-second clipboard auto-clear.
///
/// Returns `Some(action)` once the user answers, `None` while the window is open.
pub fn show_restore_safety_copy_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    safety_path: &str,
) -> Option<SafetyCopyAction> {
    let spec = window::Spec::sub(t().safety_copy_title, placement, false, None);
    let mut result: Option<SafetyCopyAction> = None;
    let shown = window::show(ctx, &spec, |ui, footer| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t().safety_kept_here)
                    .color(TEXT)
                    .size(window::BODY_FONT),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add(
                        window::action_button(t().copy_path_label, None)
                            .min_size(Vec2::new(0.0, window::BUTTON_H - 4.0)),
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(safety_path.to_owned());
                    result = Some(SafetyCopyAction::CopiedPath);
                }
            });
        });
        let width = ui.available_width();
        let shown_path = fit_path(ui, safety_path, width, SAFETY_PATH_ROWS);
        window::slot(ui, SAFETY_PATH_ROWS, |ui| {
            ui.add(
                egui::Label::new(
                    RichText::new(shown_path)
                        .color(TEXT)
                        .size(window::BODY_FONT)
                        .monospace(),
                )
                .wrap(),
            );
        });
        window::text(ui, t().safety_complete, DANGER);
        window::text(ui, t().safety_keep_until, GRAY);
        // Without this line the file looks like debris.
        window::text(ui, t().safety_to_open, TEXT);
        let delete = footer.add(window::action_button(
            t().safety_secure_delete,
            Some(DANGER),
        ));
        let keep = footer.add(window::action_button(t().safety_keep, None));
        if delete.clicked() {
            result = Some(SafetyCopyAction::SecureDelete);
        }
        if keep.clicked() {
            result = Some(SafetyCopyAction::Keep);
        }
    });
    if shown.close {
        return Some(SafetyCopyAction::Keep);
    }
    result
}

/// `path` as it is shown in `rows` rows of `width` monospace body text: whole if
/// it fits, otherwise shortened in the middle with an ellipsis.
///
/// For display only — the copy control always copies the whole path. The
/// middle goes because the two ends are the parts that say where the file is
/// (the drive and user folder) and which file it is (the name).
pub(crate) fn fit_path(ui: &egui::Ui, path: &str, width: f32, rows: usize) -> String {
    let char_w =
        ui.fonts_mut(|f| {
            f.layout_no_wrap(
                "0".repeat(10),
                egui::FontId::monospace(window::BODY_FONT),
                TEXT,
            )
        })
        .size()
        .x / 10.0;
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let per_row = ((width / char_w).floor() as usize).max(8);
    elide_middle(path, per_row * rows)
}

/// `text` shortened to at most `max` characters by replacing its middle with an
/// ellipsis, or unchanged when it already fits.
#[must_use]
pub(crate) fn elide_middle(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max || max < 3 {
        return text.to_owned();
    }
    let keep = max - 1;
    let head = keep.div_ceil(2);
    let tail = keep - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    format!("{start}\u{2026}{end}")
}

// ── Enable TPM Protection ─────────────────────────────────────────────────────

/// How many steps Enable TPM Protection takes: **two** (C2). Step 1 is every
/// explanation and warning — the binding and its three warnings, what it does
/// not survive, what it does not ask for and what it leaves alone — unchanged in
/// wording and colour; step 2 is the master password, its error and the Enable
/// action. Nothing is derived or charged before step 2's submit.
pub(crate) const ENABLE_TPM_STEPS: usize = 2;

/// Dialog for enabling TPM 2.0 hardware binding on the current vault.
///
/// The master password is collected on the last step; nothing is derived or
/// charged before that step's submit.
pub fn show_enable_tpm_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    step: &mut usize,
    password_buf: &mut String,
    error: Option<&str>,
    busy: Busy,
    from_settings: bool,
) -> Option<SubDialogAction> {
    use zeroize::Zeroize;
    let at = step_of(*step, ENABLE_TPM_STEPS);
    let spec = window::Spec::sub(
        t().enable_tpm_title,
        placement,
        window::back_shown(Some(at), from_settings),
        Some(at),
    )
    .busy(busy);
    let mut press = window::Press::Nothing;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        enable_tpm_step(ui, at.index, password_buf, error);
        press = window::step_footer(
            footer,
            at,
            crate::i18n::t().next_label,
            true,
            busy_or(busy, t().enable_tpm_title),
            !password_buf.is_empty(),
            PRIMARY,
            enter,
        );
    });
    let leave = navigate(step, shown.close, shown.back, |left| {
        if left + 1 == ENABLE_TPM_STEPS {
            password_buf.zeroize();
        }
    });
    let result = match (leave, press) {
        (Some(Leave::Cancel), _) => Some(SubDialogAction::Cancel),
        (Some(Leave::Back), _) => Some(SubDialogAction::Back),
        (None, window::Press::Forward) => {
            *step += 1;
            None
        }
        (None, window::Press::Action) => Some(SubDialogAction::Submit),
        (None, window::Press::Nothing) => None,
    };
    if matches!(
        result,
        Some(SubDialogAction::Cancel | SubDialogAction::Back)
    ) {
        window::release_focus(ctx, "enable_tpm");
    }
    if busy.is_some() {
        return None;
    }
    result
}

/// Gap between the paragraphs of Enable TPM's first step — see
/// [`enable_tpm_step`].
const TPM_PARAGRAPH_GAP: f32 = 0.0;

/// One step of the Enable TPM dialog's body.
fn enable_tpm_step(ui: &mut egui::Ui, step: usize, password_buf: &mut String, error: Option<&str>) {
    if step == 0 {
        // The explanation has no field to focus, so it forgets the marker:
        // arriving at the password step again — by Next after Back — focuses
        // the box, as a step's first field is focused everywhere else (§12).
        window::release_focus(ui.ctx(), "enable_tpm");
        // Seven paragraphs on one step: the rhythm between them is tighter than
        // a body's usual, so all of them fit one screen at 12 px with nothing
        // removed (`the_password_dialogs_fit_every_step`).
        ui.spacing_mut().item_spacing.y = TPM_PARAGRAPH_GAP;
        window::text(ui, t().tpm_binds, TEXT);
        window::text(ui, t().tpm_must_disable, DANGER);
        window::text(ui, t().tpm_cleared, DANGER);
        // `T-09` / `T-08`: a backup is what turns an interrupted enable from
        // a lost vault into a lost hour.
        window::text(ui, t().tpm_backup_first, DANGER);
        window::text(ui, t().tpm_account, GRAY);
        // `T-03` option A: the key has no PIN and no UI policy, so the
        // binding is a place restriction and claims no second factor.
        window::text(ui, t().tpm_not_second_factor, GRAY);
        // The one piece of good news: a backup is re-encrypted under two
        // secrets of its own and is not bound.
        window::text(ui, t().tpm_backups_unaffected, theme::SUCCESS);
    } else {
        window::text(ui, t().tpm_enter_enable, TEXT);
        let resp = password_field(
            ui,
            "enable_tpm_pwd",
            password_buf,
            t().common_master_password_hint,
            f32::INFINITY,
            true,
        );
        window::focus_first(ui, &resp, "enable_tpm", 1);
        window::error_slot(ui, TPM_ERROR_ROWS, error.unwrap_or(""));
    }
}

// ── Disable TPM Protection ────────────────────────────────────────────────────

/// How many steps Disable TPM Protection takes: one — what disabling does, the
/// warning the Settings panel used to carry, and the master password. It was
/// two at the old window size; at the full-note-area window all of it fits one
/// screen (`the_password_dialogs_fit_every_step`).
pub(crate) const DISABLE_TPM_STEPS: usize = 1;

/// Dialog for disabling TPM 2.0 hardware binding.
pub fn show_disable_tpm_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    step: &mut usize,
    password_buf: &mut String,
    error: Option<&str>,
    busy: Busy,
    from_settings: bool,
) -> Option<SubDialogAction> {
    use zeroize::Zeroize;
    let at = step_of(*step, DISABLE_TPM_STEPS);
    let spec = window::Spec::sub(
        t().disable_tpm_title,
        placement,
        window::back_shown(Some(at), from_settings),
        Some(at),
    )
    .busy(busy);
    let mut press = window::Press::Nothing;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        // One step (C1): what disabling does, the warning, and the password —
        // at the full-note-area window all of it fits one screen.
        {
            ui.label(
                RichText::new(t().tpm_enabled_state)
                    .color(theme::SUCCESS)
                    .size(window::BODY_FONT),
            );
            window::text(ui, t().tpm_disabling_allows, TEXT);
            window::text(ui, t().tpm_always, GRAY);
            ui.add(
                egui::Label::new(
                    RichText::new(t().tpm_unrecoverable_warning)
                        .color(DANGER)
                        .size(window::BODY_FONT)
                        .family(egui::FontFamily::Name(theme::FONT_MEDIUM.into())),
                )
                .wrap(),
            );
        }
        {
            window::text(ui, t().tpm_enter_disable, TEXT);
            let resp = password_field(
                ui,
                "disable_tpm_pwd",
                password_buf,
                t().common_master_password_hint,
                f32::INFINITY,
                true,
            );
            window::focus_first(ui, &resp, "disable_tpm", 0);
            window::error_slot(ui, TPM_ERROR_ROWS, error.unwrap_or(""));
        }
        press = window::step_footer(
            footer,
            at,
            crate::i18n::t().next_label,
            true,
            busy_or(busy, t().disable_tpm_title),
            !password_buf.is_empty(),
            PRIMARY,
            enter,
        );
    });
    let leave = navigate(step, shown.close, shown.back, |_| password_buf.zeroize());
    let result = match (leave, press) {
        (Some(Leave::Cancel), _) => Some(SubDialogAction::Cancel),
        (Some(Leave::Back), _) => Some(SubDialogAction::Back),
        (None, window::Press::Forward) => {
            *step += 1;
            None
        }
        (None, window::Press::Action) => Some(SubDialogAction::Submit),
        (None, window::Press::Nothing) => None,
    };
    if matches!(
        result,
        Some(SubDialogAction::Cancel | SubDialogAction::Back)
    ) {
        window::release_focus(ctx, "disable_tpm");
    }
    if busy.is_some() {
        return None;
    }
    result
}

// ── Block / Allow Screen Capture (`REL-04`) ───────────────────────────────────

/// How many steps Block and Allow Screen Capture take: one — what the change
/// does, what it cannot do, where the setting lives, and the master password.
pub(crate) const CAPTURE_STEPS: usize = 1;

/// The Block (`enable`) or Allow Screen Capture dialog (`REL-04`).
///
/// Built like Disable TPM Protection: one step, the master password last, the
/// same error slot, the same busy handling and the same wipe of the password
/// buffer on every way out. Nothing is derived before the submit, and nothing
/// is charged after it (`storage::verify_master_password`).
pub fn show_capture_dialog(
    ctx: &egui::Context,
    placement: window::Placement,
    enable: bool,
    password_buf: &mut String,
    error: Option<&str>,
    busy: Busy,
    from_settings: bool,
) -> Option<SubDialogAction> {
    use zeroize::Zeroize;
    let mut step = 0;
    let at = step_of(step, CAPTURE_STEPS);
    let title = if enable {
        t().enable_capture_title
    } else {
        t().disable_capture_title
    };
    let spec = window::Spec::sub(
        title,
        placement,
        window::back_shown(Some(at), from_settings),
        Some(at),
    )
    .busy(busy);
    let id = if enable {
        "enable_capture"
    } else {
        "disable_capture"
    };
    let mut press = window::Press::Nothing;
    let shown = window::show(ctx, &spec, |ui, footer| {
        let enter = window::enter_pressed(ui);
        if enable {
            window::text(ui, t().capture_blocks, TEXT);
            window::text(ui, t().capture_limits, GRAY);
            window::text(ui, t().capture_stored, GRAY);
            window::text(ui, t().capture_enter_enable, TEXT);
        } else {
            ui.label(
                RichText::new(t().capture_on_state)
                    .color(theme::SUCCESS)
                    .size(window::BODY_FONT),
            );
            window::text(ui, t().capture_allowing, DANGER);
            window::text(ui, t().capture_stored, GRAY);
            window::text(ui, t().capture_enter_disable, TEXT);
        }
        let resp = password_field(
            ui,
            if enable {
                "enable_capture_pwd"
            } else {
                "disable_capture_pwd"
            },
            password_buf,
            t().common_master_password_hint,
            f32::INFINITY,
            true,
        );
        window::focus_first(ui, &resp, id, 0);
        window::error_slot(ui, TPM_ERROR_ROWS, error.unwrap_or(""));
        press = window::step_footer(
            footer,
            at,
            crate::i18n::t().next_label,
            true,
            busy_or(busy, title),
            !password_buf.is_empty(),
            PRIMARY,
            enter,
        );
    });
    let leave = navigate(&mut step, shown.close, shown.back, |_| {
        password_buf.zeroize();
    });
    let result = match (leave, press) {
        (Some(Leave::Cancel), _) => Some(SubDialogAction::Cancel),
        (Some(Leave::Back), _) => Some(SubDialogAction::Back),
        (None, window::Press::Action) => Some(SubDialogAction::Submit),
        (None, window::Press::Forward | window::Press::Nothing) => None,
    };
    if matches!(
        result,
        Some(SubDialogAction::Cancel | SubDialogAction::Back)
    ) {
        window::release_focus(ctx, id);
    }
    if busy.is_some() {
        return None;
    }
    result
}

// ── Save-failed lock confirmation ─────────────────────────────────────────────

/// Shown when an auto-save before manual lock fails.
///
/// Returns `Some(true)` if the user wants to lock anyway (discarding unsaved
/// changes), `Some(false)` to cancel (stay unlocked), `None` while open.
pub fn show_save_failed_lock_dialog(ctx: &egui::Context) -> Option<bool> {
    let mut result = None;

    egui::Window::new(t().save_failed_title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .min_width(315.0)
        .max_width(350.0)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(t().save_failed_could_not)
                    .color(DANGER)
                    .size(13.0)
                    .strong(),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(t().save_failed_lock_anyway)
                    .color(GRAY)
                    .size(12.0),
            );
            ui.add_space(12.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let lock_btn = ui.add(
                        egui::Button::new(
                            RichText::new(t().save_failed_lock_button)
                                .color(ON_DARK)
                                .size(13.0),
                        )
                        .fill(DANGER)
                        .min_size(Vec2::new(110.0, 26.0)),
                    );
                    // [Cancel] is shorter than [Lock Anyway] by an odd number
                    // of pixels, so centring it in the row left it on a half
                    // pixel (Part 1.3, deviation table). It is placed the
                    // whole pixels down that centring rounds to instead.
                    let cancel_h = ui
                        .fonts_mut(|f| f.row_height(&egui::FontId::proportional(13.0)))
                        + 2.0 * ui.spacing().button_padding.y;
                    let drop = ((lock_btn.rect.height() - cancel_h) / 2.0).max(0.0).floor();
                    let cancel = ui
                        .allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), lock_btn.rect.height()),
                            Layout::top_down(Align::Max),
                            |ui| {
                                ui.add_space(drop);
                                crate::ui::button(ui, t().common_cancel, 13.0, TEXT)
                            },
                        )
                        .inner;

                    if lock_btn.clicked() {
                        result = Some(true);
                    }
                    if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                },
            );
        });

    result
}

// ── Interrupted-save promotion confirmation ──────────────────────────────────

/// Asks whether to put an interrupted save in place of a vault the typed
/// password does not open — see `vault::recovery`'s module docs for the rule and
/// `ui::lock_screen::render_promotion_confirmation` for the state around it.
///
/// Returns `Some(true)` to go ahead, `Some(false)` to leave everything alone, and
/// `None` while the window is open.
///
/// **Nothing about either vault is on this window.** It carries no note title, no
/// vault name, no date and no path: the vault is still locked while it is up, and
/// this window is on the locked side of that boundary. The one thing it says
/// about the files is which of the two the typed password opens, which is the
/// question being asked.
///
/// **Nothing here defaults to yes.** No control is focused when the window
/// opens, so no key activates the confirm button; Escape is the *cancel*, as it
/// is in [`show_restore_safety_copy_dialog`] and for the same reason — the one
/// key people press to make a window go away must not be consent to replace a
/// vault. Both buttons are drawn in the ordinary colours: the danger red is for
/// destroying something, and nothing here is destroyed.
pub fn show_promote_interrupted_save_dialog(ctx: &egui::Context) -> Option<bool> {
    let mut result: Option<bool> = None;

    egui::Window::new(t().promote_save_title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        // One width rather than a range, as the password dialogs use: content
        // deciding the window would make its shape depend on the font.
        .min_width(PROMOTE_SAVE_W)
        .max_width(PROMOTE_SAVE_W)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(t().promote_save_live_shut)
                    .color(TEXT)
                    .size(12.5)
                    .strong(),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(t().promote_save_other_opens)
                    .color(TEXT)
                    .size(12.5),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new(t().promote_save_what_happens)
                    .color(TEXT)
                    .size(12.5),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(t().promote_save_kept).color(GRAY).size(11.5));
            ui.add_space(8.0);
            ui.label(
                RichText::new(t().promote_save_way_out)
                    .color(GRAY)
                    .size(11.5),
            );
            ui.add_space(12.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let go = ui.add(
                        egui::Button::new(
                            RichText::new(t().promote_save_confirm)
                                .color(ON_DARK)
                                .size(13.0),
                        )
                        .fill(PRIMARY)
                        .min_size(Vec2::new(140.0, 26.0)),
                    );
                    let cancel = ui.add(
                        egui::Button::new(
                            RichText::new(t().promote_save_cancel)
                                .color(TEXT)
                                .size(13.0),
                        )
                        .min_size(Vec2::new(80.0, 26.0)),
                    );

                    if go.clicked() {
                        result = Some(true);
                    }
                    if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        result = Some(false);
                    }
                },
            );
        });

    result
}

/// Width of the confirmation. The widest of the five lines is
/// `t().promote_save_kept`, which carries a filename that must not be broken
/// across three rows to read.
const PROMOTE_SAVE_W: f32 = 400.0;

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    /// The Vault Info block's facts for the Settings tests: a usage figure on
    /// each count, an identifier, and a folder to copy.
    fn test_vault_info() -> crate::ui::info_screen::VaultInfo {
        crate::ui::info_screen::VaultInfo {
            notes_used: 12,
            notes_limit: crate::notes::model::MAX_NOTES,
            contacts: 3,
            contacts_limit: crate::notes::model::MAX_CONTACTS,
            uuid: Some([0xA1; 16]),
            created_at: 1_700_000_000,
            tpm_enabled: true,
            folder: Some(r"C:\Users\somebody\AgamemLock\".to_owned()),
        }
    }

    use super::*;

    // ── Delay countdown formatting ────────────────────────────────────────────

    // ── The shared lockout warning ───────────────────────────────────────────

    /// Fix 6's display table, checked band by band against the schedule it
    /// deliberately does not mirror.
    #[test]
    fn the_lockout_warning_appears_only_for_the_last_two_cheap_attempts() {
        // 1–13: nothing. Ten cheap guesses is the typo allowance, a counter
        // that starts at the first typo is alarming and useless, and the first
        // ten-minute countdowns are their own message.
        for n in 1..=13 {
            assert_eq!(lockout_warning(n), None, "failure {n} showed a warning");
        }
        // 14 and 15: the next mistake is expensive, and that is worth knowing.
        assert_eq!(
            lockout_warning(14).as_deref(),
            Some("2 attempts remaining before 8-hour lockout.")
        );
        assert_eq!(
            lockout_warning(15).as_deref(),
            Some("1 attempt remaining before 8-hour lockout.")
        );
        // 16 and beyond: the eight-hour countdown is the whole message.
        for n in [16, 17, 20, 100, u32::MAX] {
            assert_eq!(lockout_warning(n), None, "failure {n} showed a warning");
        }
        // …and nothing before the first failure.
        assert_eq!(lockout_warning(0), None);
    }

    /// The warning's wording follows the schedule: the count is how many
    /// failures are left before `delay_secs` reaches its eight-hour ceiling.
    #[test]
    fn the_warning_counts_down_to_the_first_eight_hour_delay() {
        use crate::security::attempts::delay_secs;
        const EIGHT_HOURS: u64 = 28_800;
        // The sixteenth failure is the first to cost eight hours.
        assert!(delay_secs(15) < EIGHT_HOURS);
        assert_eq!(delay_secs(16), EIGHT_HOURS);

        // So after fourteen failures two attempts remain — the fifteenth, at
        // ten minutes, and the sixteenth, the one the ceiling bites on.
        assert!(lockout_warning(14).unwrap().starts_with('2'));
        assert!(lockout_warning(15).unwrap().starts_with('1'));
    }

    /// Singular and plural, because "1 attempts" is the kind of thing a user
    /// reading a security warning notices.
    #[test]
    fn the_warning_agrees_with_itself_about_number() {
        assert!(lockout_warning(15).unwrap().contains("1 attempt remaining"));
        assert!(!lockout_warning(15).unwrap().contains("attempts"));
        assert!(lockout_warning(14)
            .unwrap()
            .contains("2 attempts remaining"));
    }

    // ── Countdown repaint frequency ──────────────────────────────────────────

    /// A countdown asks for a frame exactly when its label would change, and
    /// not before.
    ///
    /// The three screens that show one used to ask every 200 ms or 500 ms — a
    /// fixed short interval, running for as long as the delay does, which at
    /// the schedule's ceiling is eight hours of repainting the whole window
    /// several times a second to render the same unchanged string.
    #[test]
    fn a_countdown_asks_for_a_frame_only_when_its_label_moves() {
        use std::time::Duration;

        // Under a minute the label counts seconds, so the next frame is due at
        // the next whole second.
        assert_eq!(
            wait_label_refresh(Duration::from_secs(5)),
            Duration::from_secs(1)
        );
        assert_eq!(
            wait_label_refresh(Duration::from_millis(4_300)),
            Duration::from_millis(300),
            "a partial second must round to the boundary, not past it"
        );
        assert_eq!(
            wait_label_refresh(Duration::from_millis(500)),
            Duration::from_millis(500)
        );

        // Above a minute it counts whole minutes, so the next frame is a
        // *minute* away — not a second, and certainly not 200 ms.
        assert_eq!(
            wait_label_refresh(Duration::from_secs(125)),
            Duration::from_secs(5),
            "125 s reads as 3 min and becomes 2 min at 120 s"
        );
        assert_eq!(
            wait_label_refresh(Duration::from_hours(1)),
            Duration::from_mins(1)
        );
        // The schedule's ceiling: eight hours, and one frame a minute.
        assert_eq!(
            wait_label_refresh(Duration::from_hours(8)),
            Duration::from_mins(1)
        );

        // Nothing left to wait for asks for nothing.
        assert_eq!(wait_label_refresh(Duration::ZERO), Duration::ZERO);
    }

    /// …and the interval it returns always lands on a real label change, for
    /// every magnitude the schedule can produce.
    ///
    /// Swept rather than spot-checked: boundary arithmetic is the kind that is
    /// right for the cases somebody thought of and off by one for the rest.
    #[test]
    fn the_countdown_interval_lands_on_a_real_label_change() {
        use std::time::Duration;

        let label_of = |d: Duration| {
            let secs = d.as_secs() + u64::from(d.subsec_nanos() > 0);
            wait_label(secs)
        };

        for ms in (100_u64..=7_000).step_by(137).chain([
            59_500, 60_000, 60_001, 119_999, 120_000, 599_000, 600_000, 3_599_000, 3_600_000,
            28_800_000,
        ]) {
            let remaining = Duration::from_millis(ms);
            let step = wait_label_refresh(remaining);
            assert!(!step.is_zero(), "{ms} ms asked for an immediate repaint");
            assert!(
                step <= remaining,
                "{ms} ms asked for a frame after the delay had already ended"
            );

            let before = label_of(remaining);
            // `step <= remaining` was asserted above, so neither of these can
            // wrap — `saturating_sub` says so to the compiler as well.
            let at_boundary = remaining.saturating_sub(step);
            // A millisecond short of the boundary the label is unchanged…
            assert_eq!(
                label_of(at_boundary + Duration::from_millis(1)),
                before,
                "{ms} ms: the label moved before the frame was asked for"
            );
            // …and at it, it has moved.
            assert_ne!(
                label_of(at_boundary),
                before,
                "{ms} ms: the frame was asked for before the label had \
                 anything new to say"
            );
        }
    }

    /// The warning is anchored to `MAX_DELAY_TIER`, not to a literal beside it.
    ///
    /// The test above pins the wording against today's schedule using its
    /// numbers. This one pins the *wiring*: whatever `MAX_DELAY_TIER` becomes,
    /// the two warnings must land on the two failures before it and stop at it.
    /// `lockout_warning` used to do this arithmetic with a literal `7`, which
    /// was correct only for as long as nobody moved the schedule.
    #[test]
    fn the_warning_is_anchored_to_the_schedules_top_tier() {
        use crate::security::attempts::MAX_DELAY_TIER;
        assert!(lockout_warning(MAX_DELAY_TIER - 2).is_some_and(|w| w.starts_with('2')));
        assert!(lockout_warning(MAX_DELAY_TIER - 1).is_some_and(|w| w.starts_with('1')));
        assert_eq!(lockout_warning(MAX_DELAY_TIER), None);
    }

    #[test]
    fn a_sub_minute_wait_is_shown_in_seconds() {
        assert_eq!(wait_label(0), "Wait 0 s\u{2026}");
        assert_eq!(wait_label(5), "Wait 5 s\u{2026}");
        assert_eq!(wait_label(42), "Wait 42 s\u{2026}");
        assert_eq!(wait_label(59), "Wait 59 s\u{2026}");
    }

    #[test]
    fn a_sub_hour_wait_is_shown_in_whole_minutes() {
        assert_eq!(wait_label(60), "Wait 1 min\u{2026}");
        assert_eq!(
            wait_label(600),
            "Wait 10 min\u{2026}",
            "the 5th-failure delay"
        );
        assert_eq!(wait_label(840), "Wait 14 min\u{2026}");
    }

    #[test]
    fn an_hour_or_more_is_shown_in_hours_and_minutes() {
        assert_eq!(
            wait_label(28_800),
            "Wait 8 h 0 min\u{2026}",
            "the 7th-failure delay"
        );
        assert_eq!(wait_label(28_740), "Wait 7 h 59 min\u{2026}");
        assert_eq!(wait_label(3600), "Wait 1 h 0 min\u{2026}");
    }

    /// Rounding up, never down: a label must not promise a shorter wait than the
    /// one the button is actually enforcing.
    #[test]
    fn a_partial_minute_rounds_up() {
        assert_eq!(wait_label(61), "Wait 2 min\u{2026}");
        assert_eq!(wait_label(599), "Wait 10 min\u{2026}");
        assert_eq!(wait_label(3599), "Wait 1 h 0 min\u{2026}");
    }

    // ── Master password strength scale ────────────────────────────────────────

    #[test]
    fn empty_password_scores_zero_with_no_label() {
        assert_eq!(master_password_score(""), (0, ""));
    }

    /// Score 1 is reserved for what the policy will refuse, so the meter never
    /// offers a bar for a password that cannot be submitted.
    #[test]
    fn a_password_under_the_minimum_scores_one_however_varied() {
        // Eleven characters covering all four classes — still too short.
        assert_eq!(master_password_score("Ab1!cdefghi"), (1, "Too short"));
        assert!(validate_password("Ab1!cdefghi").is_some());
    }

    /// Only the long route accepts fewer than four classes, so a weak or
    /// medium rating is a 20-character password (`DEC-7`).
    #[test]
    fn single_class_on_the_long_route_is_weak() {
        assert_eq!(master_password_score("correcthorsebatterys"), (2, "Weak"));
    }

    #[test]
    fn two_or_three_classes_on_the_long_route_are_medium() {
        assert_eq!(master_password_score("Correcthorsebatterys"), (3, "Medium"));
        assert_eq!(master_password_score("Correcthorsebattery1"), (3, "Medium"));
    }

    #[test]
    fn all_four_classes_at_minimum_length_are_strong() {
        assert_eq!(master_password_score("Abcdefghi1!x"), (4, "Strong"));
    }

    #[test]
    fn the_strength_boundary_sits_at_the_policy_minimum() {
        assert_eq!(master_password_score("Abcdefgh1!x").0, 1); // 11
        assert_eq!(master_password_score("Abcdefghi1!x").0, 4); // 12
        assert_eq!(
            crate::security::password::MIN_PASSWORD_LEN,
            "Abcdefghi1!x".len()
        );
    }

    /// The meter grades; the policy gates. Score 1 is exactly "too short", and
    /// everything above it is long enough — but length is only one of the five
    /// rules, so a score above 1 still says nothing about acceptance.
    #[test]
    fn score_one_is_exactly_what_the_policy_refuses() {
        for pw in [
            "correcthorsebatterys",
            "Correcthorsebattery1",
            "Abcdefghi1!x",
        ] {
            assert!(validate_password(pw).is_none(), "{pw} should pass policy");
            assert!(master_password_score(pw).0 >= 2, "{pw}");
        }
        for pw in [
            "short1!",
            "abc",
            "A1!",
            "Abcdefgh1!x",
            "abcdefghijkl",
            "Abcdefghijkl",
            "Aaa1!aaaabbb",
        ] {
            assert_eq!(master_password_score(pw).0, 1, "{pw}");
            assert!(validate_password(pw).is_some(), "{pw} should fail policy");
        }
    }

    /// `DEC-7`: a password the policy refuses for a missing class or a run
    /// reads at the eight-segment meter's lowest level, as it does on the
    /// four-segment one — never "Medium" or "Strong" over a disabled button.
    #[test]
    fn the_eight_segment_meter_never_rates_a_refused_password_above_its_lowest() {
        let no_special = "Abcdefghij12";
        assert_eq!(
            validate_password(no_special),
            Some("Needs a special character (!@# ...)".to_owned())
        );
        assert_eq!(master_password_score(no_special), (1, "Very weak"));
        assert_eq!(master_password_score("Aaa1!aaaabbb"), (1, "Very weak"));
    }

    // ── Policy help text ──────────────────────────────────────────────────────

    /// The hint states the rules the validator enforces, and only those.
    #[test]
    fn the_password_hint_describes_the_five_real_rules() {
        let hint = password_hint().to_lowercase();
        assert!(hint.contains("12"), "{hint}");
        for rule in ["uppercase", "lowercase", "digit", "special"] {
            assert!(
                hint.contains(rule),
                "the hint omits the {rule} rule: {hint}"
            );
        }
        assert!(
            !hint.contains("identical"),
            "the hint still advertises the removed repeat-run rule: {hint}"
        );
    }

    /// The recommendation is advice, so it must not read as a requirement — and
    /// what it recommends must itself be accepted by the policy.
    #[test]
    fn the_recommendation_is_advice_and_is_itself_valid() {
        assert!(crate::i18n::t()
            .password_recommendation
            .starts_with("Recommended:"));
        // It recommends going *past* the floor, so it must name a bigger number.
        assert!(crate::i18n::t().password_recommendation.contains("16+"));
        assert!(validate_password("Sixteen Chars1!x").is_none());
    }

    /// The button and the checklist are gated on the same function, so five
    /// green ticks always means an enabled button.
    #[test]
    fn the_checklist_and_the_submit_gate_are_the_same_condition() {
        for pw in [
            "",
            "short",
            "Abcdefghi1!x",
            "abcdefghij1!",
            "Abcdefghij1!",
            "Correct horse1",
        ] {
            assert_eq!(
                password_requirements_met(pw),
                validate_password(pw).is_none(),
                "{pw:?}: the checklist and the gate disagree"
            );
        }
    }

    // ── Password strength meter (create-vault) ────────────────────────────────

    #[test]
    fn the_four_segment_meter_still_rewards_length_and_variety() {
        assert_eq!(password_strength("").score, 0);
        assert!(password_strength("abcdefgh").score < password_strength("Abcdefgh1!xyz").score);
        // Full marks needs both length thresholds and both class pairs.
        assert_eq!(password_strength("Abcdefghijklmn1!").score, 4);
    }

    /// The meter and the gate use the same rule (1.1): a password the gate
    /// refuses is never rated above the meter's lowest level — "Very weak",
    /// no segment lit — however long or varied it is. The repeat rule is the
    /// case that matters: before it, these would have read "Strong".
    #[test]
    fn the_meter_never_rates_a_refused_password_above_its_lowest_level() {
        for refused in [
            "Abcdefghijklmn1!!!",
            "Aaaaaaaaaaa1!",
            "correct horse battery stapleee",
            "Abcdefghijklmnop111",
            "abcdefghijklmn1!",
            "Abc1!",
        ] {
            assert!(validate_password(refused).is_some(), "{refused:?}");
            let strength = password_strength(refused);
            assert_eq!(strength.score, 0, "{refused:?}");
            assert_eq!(strength.label, "Very weak", "{refused:?}");
        }
        // Over every shape the policy tests use: refused means the lowest
        // level, accepted means at least one segment.
        for pw in [
            "Correct1!horse",
            "correcthorsebatterys",
            "Abcdefgh1!aa",
            "Abcdefgh1!aaa",
            "aaaaaaaaaaaaaaaaaaaa",
        ] {
            let refused = validate_password(pw).is_some();
            assert_eq!(password_strength(pw).score == 0, refused, "{pw:?}");
        }
    }

    /// The checklist draws the repeat rule's line, and it goes red the moment
    /// a third identical character is typed and green when it is removed
    /// (1.1). Outside a window, as on the lock screen; the windowed dialogs'
    /// tests require every label on screen.
    #[test]
    fn the_checklist_shows_the_repeat_rule_live() {
        let label = crate::security::password::Requirements::LABELS[5];
        for (pw, colour) in [("Abcdefgh1!aaa", DANGER), ("Abcdefgh1!aa", theme::SUCCESS)] {
            let ctx = ctx();
            let mut show = |ctx: &egui::Context| {
                egui::Area::new(egui::Id::new("repeat_rule_checklist")).show(ctx, |ui| {
                    draw_password_requirements(ui, pw, AsciiNote::UnderTheRules);
                });
            };
            let _ = run(&ctx, Vec::new(), &mut show);
            let out = run(&ctx, Vec::new(), &mut show);
            let shape = out
                .shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == label => Some(t.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{label:?} is not drawn for {pw:?}"));
            assert_eq!(shape_color(&shape), colour, "{pw:?}");
        }
    }

    // ── Auto-lock options ─────────────────────────────────────────────────────

    #[test]
    fn the_autolock_options_run_from_a_minute_to_eight_hours() {
        assert_eq!(AUTOLOCK_OPTIONS, [1, 5, 15, 30, 60, 240, 480]);
        // Ascending, so the combo reads as a scale.
        assert!(AUTOLOCK_OPTIONS.windows(2).all(|w| w[0] < w[1]));
        // The default a new vault gets is one of them.
        assert!(AUTOLOCK_OPTIONS.contains(&15));
    }

    /// Whole hours read as hours; everything else stays in minutes.
    #[test]
    fn long_timeouts_are_named_in_hours() {
        assert_eq!(autolock_label(1), "1 min");
        assert_eq!(autolock_label(5), "5 min");
        assert_eq!(autolock_label(15), "15 min");
        assert_eq!(autolock_label(30), "30 min");
        // An hour stays "60 min": it is the last of the minute-scale options
        // and reading it as "1 h" beside "30 min" would look like a jump.
        assert_eq!(autolock_label(60), "60 min");
        assert_eq!(autolock_label(240), "4 h");
        assert_eq!(autolock_label(480), "8 h");
    }

    /// The 8-hour option is the reason the field had to widen past a byte.
    #[test]
    fn the_longest_option_does_not_fit_a_byte() {
        let longest = *AUTOLOCK_OPTIONS.last().unwrap();
        assert_eq!(longest, 480);
        assert!(longest > u16::from(u8::MAX));
    }

    /// Every option is named, and no two share a name.
    #[test]
    fn every_option_has_a_distinct_label() {
        let mut labels: Vec<String> = AUTOLOCK_OPTIONS
            .iter()
            .copied()
            .map(autolock_label)
            .collect();
        labels.sort();
        let count = labels.len();
        labels.dedup();
        assert_eq!(labels.len(), count, "two options share a label");
    }

    // ── Password field: ASCII filtering and caret placement ───────────────────

    /// Runs one frame that renders `password_field` over `buf` and hands back
    /// the context, so a test can inspect what the helper did to the buffer and
    /// to the widget's stored state.
    fn render_password_field(buf: &mut String) -> egui::Context {
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                password_field(ui, "test_pw", buf, "Password", 200.0, true);
            });
        }));
        ctx
    }

    /// SECURITY: every password box in the application routes through
    /// `password_field`, and the ASCII filter lives inside it. Before, only the
    /// three lock-screen fields called the filter by hand; the change-password,
    /// TPM and import boxes accepted whatever an input method produced,
    /// so a Cyrillic or CJK IME could put characters into a masked field that
    /// the policy would later refuse — or, in the unlock box, that would simply
    /// never match the stored key.
    #[test]
    fn a_password_field_keeps_only_ascii() {
        // "secret123" with a Cyrillic с, two CJK characters and an Arabic
        // letter interleaved — everything an IME might inject. Only the ASCII
        // survives, and it survives in order.
        let mut buf = "secret\u{441}\u{4e2d}\u{6587}\u{627}123".to_owned();
        let _ = render_password_field(&mut buf);
        assert_eq!(buf, "secret123");
        assert!(buf.is_ascii());
    }

    /// …and caps the buffer, so a paste cannot grow it without bound.
    #[test]
    fn a_password_field_caps_the_buffer() {
        let mut buf = "a".repeat(crate::security::password::MAX_PASSWORD_INPUT + 500);
        let _ = render_password_field(&mut buf);
        assert_eq!(buf.len(), crate::security::password::MAX_PASSWORD_INPUT);
    }

    /// An all-ASCII buffer is left exactly as it is — the filter must not eat
    /// spaces, punctuation or anything else a valid password may contain.
    #[test]
    fn a_password_field_leaves_valid_input_alone() {
        let mut buf = "correct horse !@#$%^&*() 123".to_owned();
        let expected = buf.clone();
        let _ = render_password_field(&mut buf);
        assert_eq!(buf, expected);
    }

    /// Revealing a password shows its *end*: a singleline `TextEdit` scrolls to
    /// keep its caret in view, and a caret left at character zero would show the
    /// first characters of a password the user revealed to check what they had
    /// just typed.
    #[test]
    fn revealing_a_password_puts_the_caret_at_the_end() {
        let ctx = crate::app::test_context();
        let id = egui::Id::new("caret_test");
        let buf = "a-long-password-value";

        move_caret_to_end(&ctx, id, buf);

        let state = egui::widgets::text_edit::TextEditState::load(&ctx, id)
            .expect("the caret position was stored");
        let range = state.cursor.char_range().expect("a caret was set");
        assert_eq!(usize::from(range.primary.index), buf.chars().count());
        // A caret, not a selection.
        assert_eq!(range.primary.index, range.secondary.index);
    }

    /// Holding the eye on a field that does **not** have the keyboard focus
    /// still shows the end of the password.
    ///
    /// BUG FIX: `move_caret_to_end` put the caret in the right place, but a
    /// singleline `TextEdit` only scrolls to follow its caret while it has
    /// focus — the offset is computed from `(cursor_range, has_focus(id))` and
    /// falls back to 0.0, the start of the string, for either half missing. So
    /// revealing a password the user had not clicked into showed its *first*
    /// characters, which is the opposite of what the button is for.
    ///
    /// Measured on where the galley is actually painted: a field scrolled to
    /// the end draws its text starting left of its own rectangle.
    #[test]
    fn holding_the_eye_scrolls_an_unfocused_field_to_the_end() {
        const FIELD_W: f32 = 120.0;
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        // Far more characters than a 120 px box can show at once.
        let mut buf = "0123456789".repeat(6);
        let field_id = egui::Id::new("reveal_scroll");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 120.0));

        // Returns the text box's own rectangle and everything the frame painted.
        let frame = |events: Vec<egui::Event>, buf: &mut String| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            let mut field = egui::Rect::NOTHING;
            let out = crate::app::settled(ctx.run_ui(input, |ui| {
                ui.ctx().set_visuals(theme::build_visuals());
                egui::CentralPanel::default().show(ui, |ui| {
                    field =
                        password_field(ui, "reveal_scroll", buf, "Password", FIELD_W, true).rect;
                });
            }));
            (field, out.shapes)
        };

        // Settle the layout, with nothing focused: the field is exactly the one
        // the fix is about.
        let (field, _) = frame(Vec::new(), &mut buf);
        assert!(
            !ctx.memory(|m| m.has_focus(field_id)),
            "the field must start unfocused for this to be the case under test"
        );

        // Press and hold the eye, which sits one item-spacing right of the box.
        let eye = egui::pos2(field.right() + 8.0 + EYE_W / 2.0, field.center().y);
        let _ = frame(
            vec![
                egui::Event::PointerMoved(eye),
                egui::Event::PointerButton {
                    pos: eye,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::default(),
                },
            ],
            &mut buf,
        );
        // The frame the field first renders unmasked.
        let (field, shapes) = frame(Vec::new(), &mut buf);

        assert!(
            ctx.memory(|m| m.has_focus(field_id)),
            "the eye did not hand the field the focus its scroll depends on"
        );
        let painted = shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == buf => Some(t.pos),
                _ => None,
            })
            .expect("the revealed password was never painted");
        assert!(
            painted.x < field.left(),
            "the text is painted from x = {} with the box starting at {}: the \
             field is showing the beginning of the password, not the end",
            painted.x,
            field.left()
        );
    }

    /// The caret lands on the character count, not the byte length — the two
    /// differ the moment a password box is handed multi-byte text (a paste that
    /// arrives before the ASCII filter runs, say).
    #[test]
    fn the_caret_counts_characters_not_bytes() {
        let ctx = crate::app::test_context();
        let id = egui::Id::new("caret_multibyte");
        let buf = "\u{3b1}\u{3b2}\u{3b3}"; // 3 characters, 6 bytes
        move_caret_to_end(&ctx, id, buf);
        let state = egui::widgets::text_edit::TextEditState::load(&ctx, id).unwrap();
        assert_eq!(
            usize::from(state.cursor.char_range().unwrap().primary.index),
            3
        );
    }

    // ── Input sanitising ──────────────────────────────────────────────────────

    #[test]
    fn password_input_is_filtered_to_ascii_and_capped() {
        let mut buf = "pa\u{3b1}ss".to_owned();
        sanitize_password_input(&mut buf);
        assert_eq!(buf, "pass");

        let mut long = "x".repeat(crate::security::password::MAX_PASSWORD_INPUT + 50);
        sanitize_password_input(&mut long);
        assert_eq!(long.len(), crate::security::password::MAX_PASSWORD_INPUT);
    }

    /// The cap is 150 characters, and nothing in the UI says so.
    ///
    /// A passphrase manager whose own field stops accepting input at 100 is a
    /// passphrase manager that silently truncates a long, strong password into
    /// a shorter one — and, in the *unlock* box, into one that then never
    /// matches. The limit exists only to bound what a paste can put in the
    /// buffer.
    #[test]
    fn the_password_cap_is_a_hundred_and_fifty_characters() {
        assert_eq!(crate::security::password::MAX_PASSWORD_INPUT, 150);
    }

    // ── Rendering a timestamp ─────────────────────────────────────────────────

    /// Dates are rendered in this machine's own local time, and there is nothing
    /// left to render them in anything else.
    ///
    /// This was `no_stored_offset_falls_back_to_this_machine_s_clock`: `None` —
    /// the picker's "System (automatic)" — was one of two modes, and the test
    /// pinned that the default agreed with the OS to the second. With the setting
    /// and the payload field gone it is the only mode, and that is what is pinned
    /// here. The instant must not move either: a timezone decides how an instant
    /// is written down, never which instant it is.
    #[test]
    fn a_timestamp_renders_in_this_machine_s_local_time() {
        const TS: i64 = 1_710_027_000; // 2024-03-09 23:30:00 UTC
        let local = chrono::DateTime::from_timestamp(TS, 0)
            .unwrap()
            .with_timezone(&chrono::Local);
        let shown = display_time(TS).expect("a positive timestamp renders");
        assert_eq!(shown.naive_local(), local.naive_local());
        assert_eq!(shown.offset(), local.offset());
        assert_eq!(shown.timestamp(), TS, "the instant must not move");
    }

    /// `BUG-44`: a Windows with no rules for its own timezone gets no date, and
    /// the application goes on.
    #[test]
    fn a_timezone_without_rules_has_no_display_time() {
        use chrono::{FixedOffset, LocalResult, NaiveDate, NaiveDateTime, TimeZone};

        /// `chrono::Local` on such a machine, as the vendored `chrono` has it.
        #[derive(Clone)]
        struct NoRules;
        impl TimeZone for NoRules {
            type Offset = FixedOffset;
            fn from_offset(_: &FixedOffset) -> Self {
                Self
            }
            fn offset_from_local_date(&self, _: &NaiveDate) -> LocalResult<FixedOffset> {
                LocalResult::None
            }
            fn offset_from_local_datetime(&self, _: &NaiveDateTime) -> LocalResult<FixedOffset> {
                LocalResult::None
            }
            fn offset_from_utc_date(&self, _: &NaiveDate) -> FixedOffset {
                LocalResult::None.unwrap()
            }
            fn offset_from_utc_datetime(&self, _: &NaiveDateTime) -> FixedOffset {
                LocalResult::None.unwrap()
            }
        }

        let utc = chrono::DateTime::from_timestamp(1_710_027_000, 0).unwrap();
        assert!(in_zone(&NoRules, utc).is_none());
    }

    /// …and a machine that has them gets a date in every year, whichever hours
    /// its clocks skip.
    #[test]
    fn every_year_ahead_has_a_display_time() {
        const YEAR: i64 = 31_556_952;
        for year in 1..=150 {
            for part in 0..12 {
                let ts = year * YEAR + part * (YEAR / 12);
                assert_eq!(display_time(ts).map(|shown| shown.timestamp()), Some(ts));
            }
        }
    }

    /// A timestamp that says nothing renders as nothing — the callers paint a
    /// dash rather than 1970.
    #[test]
    fn a_non_positive_timestamp_has_no_display_time() {
        assert!(display_time(0).is_none());
        assert!(display_time(-1).is_none());
        assert!(display_time(i64::MIN).is_none());
    }

    // ── Harness ───────────────────────────────────────────────────────────────

    /// The application window everything is laid out for.
    const WINDOW: egui::Rect = egui::Rect {
        min: egui::Pos2::ZERO,
        max: egui::pos2(599.0, 414.0),
    };

    /// A password that satisfies every rule, so the strength meter — which is
    /// hidden for an empty field — is on screen in the measured state.
    const FILLED_PW: &str = "Correct-Horse-9";

    /// The placement every dialog test draws in.
    const AREA: window::Placement = window::Placement::FullArea;

    /// A context with this application's fonts, text styles and palette, and no
    /// shadows. The text styles matter: the editor's row height is measured in
    /// them, and it decides where the shared rectangle's top edge is — a
    /// harness on egui's defaults would measure every dialog in a taller window
    /// than the application gives it.
    fn ctx() -> egui::Context {
        let ctx = crate::app::test_context();
        let _ = crate::app::App::with_context(&ctx, None);
        crate::app::install_fonts(&ctx);
        ctx.all_styles_mut(|st| st.visuals.window_shadow = egui::epaint::Shadow::NONE);
        ctx
    }

    /// One frame of `show` at the window size with `events`.
    fn run(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        mut show: impl FnMut(&egui::Context),
    ) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(WINDOW),
            events,
            ..Default::default()
        };
        crate::app::settled(ctx.run_ui(input, |ui| {
            ui.ctx().set_visuals(theme::build_visuals());
            show(ui.ctx());
        }))
    }

    /// Every text run a frame painted, with its rectangle.
    fn texts(out: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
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

    /// Where `needle` was painted, exactly.
    fn at(out: &egui::FullOutput, needle: &str) -> Option<egui::Rect> {
        texts(out)
            .into_iter()
            .find(|(t, _)| t == needle)
            .map(|(_, r)| r)
    }

    /// The events of a click at `pos`: press on one frame, release on the next.
    fn click_events(pos: egui::Pos2) -> [Vec<egui::Event>; 2] {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        [
            vec![egui::Event::PointerMoved(pos), button(true)],
            vec![button(false)],
        ]
    }

    /// A key press event.
    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// The colour a painted text shape actually renders in.
    ///
    /// `RichText::color` bakes the colour into the galley's layout sections and
    /// leaves `fallback_color` holding whatever the surrounding `Ui` would have
    /// used; text with no colour of its own leaves `Color32::PLACEHOLDER` in the
    /// section and takes the fallback.
    fn shape_color(shape: &egui::epaint::TextShape) -> Color32 {
        shape
            .galley
            .job
            .sections
            .first()
            .map(|section| section.format.color)
            .filter(|color| *color != Color32::PLACEHOLDER)
            .unwrap_or(shape.fallback_color)
    }

    /// Runs four steady-state frames of a window and reports what it painted,
    /// whether a scrollbar appeared inside it, and the rectangle it occupies.
    fn dialog_frame(
        title: &str,
        mut show: impl FnMut(&egui::Context),
    ) -> (Vec<String>, bool, egui::Rect) {
        let ctx = ctx();
        let mut out = run(&ctx, Vec::new(), &mut show);
        for _ in 0..3 {
            out = run(&ctx, Vec::new(), &mut show);
        }
        let painted = texts(&out).into_iter().map(|(t, _)| t).collect();
        // A scrollbar is the only tall, narrow rectangle in a dialog.
        let scrolled = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r) => {
                r.rect.width() > 0.0 && r.rect.width() <= 12.0 && r.rect.height() > 80.0
            }
            _ => false,
        });
        let rect = crate::app::window_rect(&ctx, title)
            .unwrap_or_else(|| panic!("the {title} window was never laid out"));
        if let Some(fit) = window::fit_of(&ctx, title) {
            assert!(
                fit.fits(),
                "{title}: the content overflows its body: {fit:?}"
            );
        }
        (painted, scrolled, rect)
    }

    /// Asserts that a window neither scrolls nor overflows its body, that it is
    /// the shared rectangle when it is an in-scope window, and that every one of
    /// `controls` is on it.
    ///
    /// The last half is the one that matters when the fix for "it does not fit"
    /// is to take something off: steps and pages are allowed, losing a control
    /// is not.
    fn assert_fits_with(title: &str, controls: &[&str], show: impl FnMut(&egui::Context)) {
        let (painted, scrolled, rect) = dialog_frame(title, show);
        assert!(!scrolled, "{title} scrolls: {painted:?}");
        assert!(
            WINDOW.contains_rect(rect),
            "{title} is laid out at {rect:?}, outside the 599 x 414 window"
        );
        for control in controls {
            assert!(
                painted.iter().any(|t| t.contains(control)),
                "{title} lost {control:?}: {painted:?}"
            );
        }
    }

    /// The shared rectangle, from a context that has laid nothing out.
    fn shared_rect() -> egui::Rect {
        let ctx = ctx();
        let mut rect = egui::Rect::NOTHING;
        let _ = run(&ctx, Vec::new(), |ctx| {
            rect = window::outer_rect(ctx, AREA);
        });
        rect
    }

    /// Everything a multi-step dialog paints, step by step: `show` is handed the
    /// step to draw.
    /// The text of the forward button, as painted.
    fn next_label_text() -> &'static str {
        crate::i18n::t().next_label
    }

    fn every_step(
        title: &str,
        steps: usize,
        mut show: impl FnMut(&egui::Context, &mut usize),
    ) -> Vec<Vec<String>> {
        let shared = shared_rect();
        (0..steps)
            .map(|s| {
                let (painted, scrolled, rect) = dialog_frame(title, |ctx| {
                    let mut step = s;
                    show(ctx, &mut step);
                });
                assert!(!scrolled, "{title} step {s} scrolls");
                assert_eq!(rect, shared, "{title} step {s} is not the shared rectangle");
                let indicator = format!("Step {} of {steps}", s + 1);
                if steps > 1 {
                    assert!(
                        painted.contains(&indicator),
                        "{title} step {s} does not say {indicator:?}: {painted:?}"
                    );
                }
                painted
            })
            .collect()
    }

    /// Whether `needle` is painted on any step.
    fn on_some_step(steps: &[Vec<String>], needle: &str) -> bool {
        steps.iter().flatten().any(|t| t.contains(needle))
    }

    // ── Settings: a compact menu ──────────────────────────────────────────────

    /// Settings is one screen in every state (D3): no scrollbar, no page
    /// control, every control on it — the Security rows, the wipe, the help
    /// row and the five Vault Info facts — and the content inside the body.
    ///
    /// The states that change what a row paints are all here: TPM absent (its
    /// row then carries a note), present and off, present and on (the row is
    /// then the way back, in the danger colour); a staged Auto-lock (Save
    /// live); and a folder that did not resolve. Every row is a fixed height,
    /// so the content is the same height in all of them, and that is asserted
    /// too: there is no "tallest state" that could grow later unnoticed.
    #[test]
    fn settings_is_one_screen_in_its_tallest_state() {
        let mut heights = Vec::new();
        for tpm_available in [false, true] {
            for tpm_enabled in [false, true] {
                for staged in [15, 30] {
                    // REL-04: both states of the Screen Capture row too.
                    for (folder, capture_enabled) in [
                        (Some(r"C:\Users\somebody\AgamemLock"), false),
                        (Some(r"C:\Users\somebody\AgamemLock"), true),
                        (None, false),
                        (None, true),
                    ] {
                        let mut info = test_vault_info();
                        info.tpm_enabled = tpm_enabled;
                        info.folder = folder.map(str::to_owned);
                        let mut autolock = staged;
                        let (painted, scrolled, _) =
                            dialog_frame(crate::i18n::t().settings_title, |ctx| {
                                let _ = show_settings_dialog(
                                    ctx,
                                    SettingsView {
                                        autolock: &mut autolock,
                                        saved_autolock: 15,
                                        tpm_enabled,
                                        tpm_available,
                                        capture_enabled,
                                        info: &info,
                                        placement: AREA,
                                    },
                                );
                            });
                        let state = format!(
                            "tpm_available={tpm_available} tpm_enabled={tpm_enabled} \
                             staged={staged} folder={} capture={capture_enabled}",
                            folder.is_some()
                        );
                        assert!(!scrolled, "{state}: Settings scrolls");
                        assert!(
                            !painted.iter().any(|t| t.contains('/') && t.len() <= 5),
                            "{state}: a page control: {painted:?}"
                        );
                        let mut controls = vec![
                            "Auto-lock timeout:",
                            "Master Password",
                            "Tag Names",
                            crate::i18n::t().settings_enable_capture,
                            "Backup vault",
                            "Restore vault",
                            crate::i18n::t().delete_leftovers_label,
                            // The flame alone since 1.2: no word.
                            WIPE_GLYPH,
                            crate::i18n::t().vault_info_heading,
                        ];
                        controls.extend(crate::app::HelpPage::ALL.iter().map(|p| p.label()));
                        controls.extend(crate::ui::info_screen::vault_info_items());
                        for control in controls {
                            assert!(
                                painted.iter().any(|t| t.contains(control)),
                                "{state}: {control:?} is not on the screen: {painted:?}"
                            );
                        }
                        let ctx = ctx();
                        let mut autolock = staged;
                        for _ in 0..4 {
                            let _ = run(&ctx, Vec::new(), |ctx| {
                                let _ = show_settings_dialog(
                                    ctx,
                                    SettingsView {
                                        autolock: &mut autolock,
                                        saved_autolock: 15,
                                        tpm_enabled,
                                        tpm_available,
                                        capture_enabled,
                                        info: &info,
                                        placement: AREA,
                                    },
                                );
                            });
                        }
                        let fit = window::fit_of(&ctx, crate::i18n::t().settings_title)
                            .expect("no fit recorded");
                        assert!(fit.fits(), "{state}: {fit:?}");
                        heights.push((state, fit.content.height(), fit.body.height()));
                    }
                }
            }
        }
        let (_, used, room) = &heights[0];
        for (state, h, _) in &heights {
            assert!(
                (h - used).abs() < 0.5,
                "{state}: {h} px, where another state is {used} px"
            );
        }
        // For the design-review table.
        println!("SETTINGS_FIT used {used} px of {room} px");
    }

    /// One steady-state frame of Settings: what it painted, and whether the
    /// inline Save is live.
    fn settings_frame(
        staged: u16,
        saved: u16,
        tpm_enabled: bool,
        tpm_available: bool,
    ) -> (
        Vec<(String, Color32)>,
        Vec<egui::epaint::ClippedShape>,
        bool,
    ) {
        let ctx = ctx();
        let mut staged = staged;
        let mut show = |ctx: &egui::Context| {
            let _ = show_settings_dialog(
                ctx,
                SettingsView {
                    autolock: &mut staged,
                    saved_autolock: saved,
                    tpm_enabled,
                    tpm_available,
                    capture_enabled: false,
                    info: &test_vault_info(),
                    placement: AREA,
                },
            );
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let painted = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    Some((t.galley.text().to_owned(), shape_color(t)))
                }
                _ => None,
            })
            .collect();
        // A disabled button is painted through a `Ui` whose painter tints
        // everything towards the window fill, so the exact `PRIMARY` slab
        // appears only while the button is live.
        let save_is_live = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r) => {
                r.fill == PRIMARY && (r.rect.width() - AUTOLOCK_SAVE_W).abs() < 2.0
            }
            _ => false,
        });
        (painted, out.shapes, save_is_live)
    }

    /// Settings is a menu: one row per action, in the agreed order, and no
    /// explanatory paragraph anywhere in it (decision 22). Each row's
    /// explanation is in the sub-window it opens.
    #[test]
    fn settings_is_a_compact_menu() {
        let (painted, _, _) = settings_frame(15, 15, false, true);
        let labels: Vec<&str> = painted.iter().map(|(t, _)| t.as_str()).collect();
        let rows = [
            "Auto-lock timeout:",
            "Master Password",
            "Enable TPM",
            "Tag Names",
            "Backup vault",
            "Restore vault",
            crate::i18n::t().delete_leftovers_label,
        ];
        let mut last_y = f32::MIN;
        let (_, shapes, _) = settings_frame(15, 15, false, true);
        for row in rows {
            assert!(
                labels.contains(&row),
                "the {row:?} row is missing: {labels:?}"
            );
            let y = shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == row => Some(t.pos.y),
                    _ => None,
                })
                .unwrap();
            assert!(y > last_y, "{row:?} is out of order");
            last_y = y;
        }
        // Changed intentionally in pre-release pass A (1.2): the wipe row is
        // gone, and the control is the flame alone — no word anywhere.
        assert!(
            labels.contains(&WIPE_GLYPH),
            "the wipe flame is missing: {labels:?}"
        );
        assert!(
            !labels.iter().any(|t| *t == "Wipe" || t.ends_with("  Wipe")),
            "the wipe control has a word again: {labels:?}"
        );
        // No paragraphs: nothing in the panel wraps, and none of the sentences
        // the panel used to carry beside its buttons is left in it.
        for gone in [
            "Writes an encrypted copy",
            "Replaces this machine's vault",
            "Change the password that opens",
            "Rename the seven colour tags",
            "Binds this vault",
            "Leftover vault files",
            crate::i18n::t().delete_confirm_label,
        ] {
            assert!(
                !labels.iter().any(|t| t.contains(gone)),
                "{gone:?} is still in the Settings panel: {labels:?}"
            );
        }
    }

    /// Settings commits exactly one thing — the auto-lock timeout — so it
    /// carries one inline Save, beside the control it commits, and no
    /// dialog-wide Save or Close.
    #[test]
    fn settings_saves_per_row_rather_than_at_the_bottom() {
        let (painted, _, _) = settings_frame(15, 15, false, true);
        let labels: Vec<&str> = painted.iter().map(|(t, _)| t.as_str()).collect();
        assert!(!labels.contains(&"Save Settings"), "{labels:?}");
        assert_eq!(
            labels.iter().filter(|t| **t == "Save").count(),
            1,
            "Settings commits one row, so it carries one inline Save: {labels:?}"
        );
        assert!(!labels.contains(&"Close"), "{labels:?}");
    }

    /// The Settings dialog offers no timezone row, under any of the names the
    /// old one went by on screen.
    #[test]
    fn settings_offers_no_timezone_row() {
        let (painted, _, _) = settings_frame(15, 15, false, true);
        let labels: Vec<&str> = painted.iter().map(|(t, _)| t.as_str()).collect();
        assert!(!labels.iter().any(|t| t.starts_with("Display timezone")));
        assert!(!labels.contains(&"System (automatic)"));
        assert!(!labels
            .iter()
            .any(|t| t.starts_with("UTC+") || t.starts_with("UTC-")));
    }

    /// With nothing staged, the Save button is greyed out.
    #[test]
    fn the_autolock_save_button_is_greyed_out_until_the_value_changes() {
        let (unchanged, _, live) = settings_frame(15, 15, false, true);
        assert!(unchanged.iter().any(|(t, _)| t == "Save"));
        assert!(!live, "Save is live with nothing staged");
        let (changed, _, live) = settings_frame(60, 15, false, true);
        assert!(changed.iter().any(|(t, _)| t == "Save"));
        assert!(
            live,
            "Save is still greyed out with a different value staged"
        );
    }

    /// Drives Settings through `clicks` and returns the last action.
    fn settings_click(
        needle: &str,
        tpm_enabled: bool,
        capture_enabled: bool,
    ) -> Option<SettingsAction> {
        let ctx = ctx();
        let mut staged = 60_u16;
        let action = std::cell::RefCell::new(None);
        let mut show = |ctx: &egui::Context| {
            *action.borrow_mut() = show_settings_dialog(
                ctx,
                SettingsView {
                    autolock: &mut staged,
                    saved_autolock: 15,
                    tpm_enabled,
                    tpm_available: true,
                    capture_enabled,
                    info: &test_vault_info(),
                    placement: AREA,
                },
            );
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let pos = texts(&out)
            .into_iter()
            .find(|(t, _)| t.contains(needle))
            .map_or_else(
                || panic!("{needle:?} was never painted"),
                |(_, r)| r.center(),
            );
        let [press, release] = click_events(pos);
        let _ = run(&ctx, press, &mut show);
        let _ = run(&ctx, release, &mut show);
        action.into_inner()
    }

    /// …and once it is live, clicking it is what asks the caller to commit; and
    /// every other row asks for the sub-window it names.
    #[test]
    fn every_settings_row_reports_its_own_action() {
        assert!(matches!(
            settings_click("Save", false, false),
            Some(SettingsAction::SaveAutolock)
        ));
        assert!(matches!(
            settings_click("Master Password", false, false),
            Some(SettingsAction::OpenChangePassword)
        ));
        assert!(matches!(
            settings_click("Enable TPM", false, false),
            Some(SettingsAction::OpenEnableTpm)
        ));
        assert!(matches!(
            settings_click("Disable TPM", true, false),
            Some(SettingsAction::OpenDisableTpm)
        ));
        // REL-04 and REV-07: the Screen Capture row reads the same on and off.
        assert!(matches!(
            settings_click("Block Screen Capture", false, false),
            Some(SettingsAction::OpenEnableCapture)
        ));
        assert!(matches!(
            settings_click("Block Screen Capture", false, true),
            Some(SettingsAction::OpenDisableCapture)
        ));
        assert!(matches!(
            settings_click("Tag Names", false, false),
            Some(SettingsAction::OpenSectionNames)
        ));
        assert!(matches!(
            settings_click("Backup vault", false, false),
            Some(SettingsAction::Backup)
        ));
        assert!(matches!(
            settings_click("Restore vault", false, false),
            Some(SettingsAction::Restore)
        ));
        assert!(matches!(
            settings_click(crate::i18n::t().delete_leftovers_label, false, false),
            Some(SettingsAction::OpenDeleteLeftovers)
        ));
        assert!(matches!(
            settings_click(WIPE_GLYPH, false, false),
            Some(SettingsAction::Wipe)
        ));
    }

    /// The wipe control is the flame alone, in the bottom-right corner of the
    /// Settings body, below Vault Info (1.2) — grey at rest, red under the
    /// pointer, at the size the wipe row drew it.
    #[test]
    fn the_wipe_flame_sits_alone_in_the_bottom_right_corner() {
        let ctx = ctx();
        let mut staged = 15_u16;
        let info = test_vault_info();
        let mut show = |ctx: &egui::Context| {
            let _ = show_settings_dialog(
                ctx,
                SettingsView {
                    autolock: &mut staged,
                    saved_autolock: 15,
                    tpm_enabled: false,
                    tpm_available: true,
                    capture_enabled: false,
                    info: &info,
                    placement: AREA,
                },
            );
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let find = |out: &egui::FullOutput, text: &str| {
            out.shapes
                .iter()
                .rev()
                .find_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text() == text => Some(t.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{text:?} was never painted"))
        };
        let flame = find(&out, WIPE_GLYPH);
        let flame_rect = flame.visual_bounding_rect();
        let folder_text = find(&out, crate::i18n::t().vault_folder_label).visual_bounding_rect();
        // The Vault folder button's frame: the painted rectangle around its
        // label — what the flame must stay clear of, not just the word.
        let folder = out
            .shapes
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
        let body = window::fit_of(&ctx, crate::i18n::t().settings_title)
            .expect("Settings records its fit")
            .body;
        // Updated on purpose for REL-04: the Screen Capture row took the
        // height the flame used to have below Vault Info, so the flame now
        // stands on the line of Vault Info's last row (the Vault folder
        // button's), at the body's right-hand end — beside the button and
        // clear of it, never over it.
        assert!(
            (flame_rect.center().y - folder.center().y).abs() <= 2.0,
            "not on the Vault folder row: {flame_rect:?} vs {folder:?}"
        );
        assert!(
            flame_rect.left() - WIPE_GLYPH_PAD >= folder.right() + 4.0,
            "the flame's click target touches the Vault folder button: {flame_rect:?} vs {folder:?}"
        );
        assert!(
            body.right() - flame_rect.right() <= 2.0 * WIPE_GLYPH_PAD + 1.0,
            "not at the right edge: {flame_rect:?} in {body:?}"
        );
        assert!(
            body.bottom() - flame_rect.bottom() <= 2.0 * WIPE_GLYPH_PAD + 4.0,
            "not at the bottom edge: {flame_rect:?} in {body:?}"
        );
        // The size the row drew it at, and grey at rest.
        assert!(
            (flame.galley.job.sections[0].format.font_id.size - window::BODY_FONT).abs() < 0.01
        );
        assert_eq!(shape_color(&flame), GRAY);
        // Red under the pointer.
        let _ = run(
            &ctx,
            vec![egui::Event::PointerMoved(flame_rect.center())],
            &mut show,
        );
        let out = run(&ctx, Vec::new(), &mut show);
        assert_eq!(shape_color(&find(&out, WIPE_GLYPH)), DANGER);
    }

    /// The `✕` in the title bar's left-hand corner closes Settings, and so
    /// does Escape; neither commits the staged auto-lock value.
    #[test]
    fn the_title_bar_cross_and_escape_close_settings() {
        let ctx = ctx();
        let mut staged = 15_u16;
        let action = std::cell::RefCell::new(None);
        let mut show = |ctx: &egui::Context| {
            *action.borrow_mut() = show_settings_dialog(
                ctx,
                SettingsView {
                    autolock: &mut staged,
                    saved_autolock: 15,
                    tpm_enabled: false,
                    tpm_available: true,
                    capture_enabled: false,
                    info: &test_vault_info(),
                    placement: AREA,
                },
            );
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let cross =
            cross_of(&out, crate::i18n::t().settings_title, &ctx).expect("no cross was painted");
        let [press, release] = click_events(cross.center());
        let _ = run(&ctx, press, &mut show);
        let _ = run(&ctx, release, &mut show);
        assert!(matches!(*action.borrow(), Some(SettingsAction::Close)));

        *action.borrow_mut() = None;
        let _ = run(&ctx, vec![key(egui::Key::Escape)], &mut show);
        assert!(matches!(*action.borrow(), Some(SettingsAction::Close)));
    }

    /// The `✕` of the window titled `title`: two line segments that are the two
    /// diagonals of one small square in the top-left corner.
    fn cross_of(out: &egui::FullOutput, title: &str, ctx: &egui::Context) -> Option<egui::Rect> {
        let window = crate::app::window_rect(ctx, title)?;
        let strokes: Vec<egui::Rect> = out
            .shapes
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
                    && r.right() < window.center().x
                    && r.bottom() < window.top() + 30.0
            })
            .collect();
        (strokes.len() == 2 && strokes[0] == strokes[1]).then(|| strokes[0])
    }

    /// The auto-lock combo is wide enough for every label it can show.
    ///
    /// [`SETTINGS_COMBO_W`] stopped being shared with the display-timezone combo
    /// and was narrowed from 118 px to 48 to fit its own widest label. `48` is a
    /// number somebody measured, so this is what keeps it measured: a new entry in
    /// [`AUTOLOCK_OPTIONS`], or a change to the type scale, fails here instead of
    /// quietly widening the control or clipping a label.
    ///
    /// Two properties, and the second is the one the shared constant existed for:
    /// every label fits, **and** every label fits, so the button's width does not
    /// change with the selection and the [Save] beside it does not move.
    #[test]
    fn the_autolock_combo_fits_its_widest_label() {
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        let mut widest = 0.0_f32;
        let mut widest_label = String::new();
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.fonts_mut(|fonts| {
                for minutes in AUTOLOCK_OPTIONS {
                    let label = autolock_label(minutes);
                    let w = fonts
                        .layout_no_wrap(label.clone(), egui::FontId::proportional(12.0), TEXT)
                        .size()
                        .x;
                    assert!(
                        w <= SETTINGS_COMBO_W,
                        "{label:?} is {w} px wide and the combo is only \
                         {SETTINGS_COMBO_W}"
                    );
                    if w > widest {
                        widest = w;
                        widest_label = label;
                    }
                }
            });
        }));
        // …and the margin is a margin, not a whole second control's worth of
        // space: the constant is meant to be the widest label plus a little.
        let margin = SETTINGS_COMBO_W - widest;
        assert!(
            margin > 4.0,
            "{widest_label:?} leaves only {margin} px of margin"
        );
        assert!(
            margin < 24.0,
            "the combo is {margin} px wider than {widest_label:?} needs; it was \
             narrowed on purpose when it stopped being shared with the timezone \
             row"
        );
    }

    /// Opens the auto-lock menu the way the user opens it and hands back the
    /// combo button's rectangle, everything painted below it, and the frame's
    /// shapes.
    ///
    /// Driven by a click rather than by comparing arithmetic of the test's own
    /// with the height the menu was given. The number is not the property; what
    /// the user can see is — which is what let the computed height this row used
    /// to pass `ComboBox::height` be replaced by `f32::INFINITY` with the test
    /// unchanged.
    fn opened_autolock_menu() -> (
        egui::Rect,
        Vec<(String, egui::Rect)>,
        Vec<egui::epaint::ClippedShape>,
    ) {
        let ctx = ctx();
        let mut staged = 15_u16;
        // Read before the closure takes the borrow; the staged value is never
        // changed by the frames below, which only open the menu.
        let selected = autolock_label(staged);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(599.0, 414.0));
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            crate::app::settled(ctx.run_ui(input, |ui| {
                ui.ctx().set_visuals(theme::build_visuals());
                let _ = show_settings_dialog(
                    ui.ctx(),
                    SettingsView {
                        autolock: &mut staged,
                        saved_autolock: 15,
                        tpm_enabled: true,
                        tpm_available: true,
                        capture_enabled: false,
                        info: &test_vault_info(),
                        placement: AREA,
                    },
                );
            }))
        };

        // Two frames to settle, then find the combo button by its own label and
        // click it.
        let _ = frame(Vec::new());
        let out = frame(Vec::new());
        let button = out
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == selected => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                _ => None,
            })
            .expect("the auto-lock combo button was never painted");
        let at = button.center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = frame(vec![
            egui::Event::PointerMoved(at),
            press(true),
            press(false),
        ]);
        let out = frame(vec![egui::Event::PointerMoved(at)]);

        // Everything painted below the button it dropped out of. The selected
        // label is also painted on the button itself, so a row is identified by
        // being under it.
        let below = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    (rect.top() > button.bottom()).then(|| (t.galley.text().to_owned(), rect))
                }
                _ => None,
            })
            .collect();
        (button, below, out.shapes)
    }

    /// All seven auto-lock options are on screen at once, with no scrollbar in
    /// the menu and every label painted.
    ///
    /// Three things are asserted, and the third is the one a height alone would
    /// miss: every label is painted, no scrollbar is painted beside them, **and
    /// the rows are all inside the window** — a `ScrollArea` one row too short
    /// still lays the clipped row out, it simply clips it, and a test that only
    /// counted text shapes would pass on a menu whose last option cannot be
    /// seen.
    #[test]
    fn every_autolock_option_is_visible_at_once() {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(599.0, 414.0));
        let (button, below, shapes) = opened_autolock_menu();

        for minutes in AUTOLOCK_OPTIONS {
            let label = autolock_label(minutes);
            assert!(
                below.iter().any(|(text, _)| *text == label),
                "{label:?} is not in the open menu: {:?}",
                below.iter().map(|(t, _)| t).collect::<Vec<_>>()
            );
        }

        // The seven rows sit in one run with nothing between them, so the
        // menu's own extent is the span from the first to the last.
        let menu: Vec<&(String, egui::Rect)> = below
            .iter()
            .filter(|(text, _)| AUTOLOCK_OPTIONS.iter().any(|m| autolock_label(*m) == *text))
            .collect();
        assert_eq!(
            menu.len(),
            AUTOLOCK_OPTIONS.len(),
            "the menu painted {} rows for {} options",
            menu.len(),
            AUTOLOCK_OPTIONS.len()
        );
        let span = menu
            .iter()
            .fold(egui::Rect::NOTHING, |acc, (_, r)| acc.union(*r));

        // No scrollbar: a tall, narrow rectangle beside the rows. egui paints a
        // background and a handle for one, each a few pixels wide and most of
        // the menu high.
        let bar = shapes.iter().find(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r) => {
                r.rect.width() > 0.0
                    && r.rect.width() <= 12.0
                    && r.rect.height() > span.height() / 2.0
                    && r.rect.top() >= button.bottom() - 1.0
            }
            _ => false,
        });
        assert!(
            bar.is_none(),
            "the auto-lock menu scrolls: {:?}",
            bar.map(|c| c.shape.visual_bounding_rect())
        );

        // …and every row is inside the window, so none of them is clipped
        // away at the bottom of the screen either.
        assert!(
            screen.contains_rect(span),
            "the auto-lock menu runs off the screen: {span:?}"
        );
    }

    /// The TPM row's tick box follows the state, in all three of them: ticked
    /// only on a bound vault, never on an unbound one or a machine with no TPM.
    /// The tick is the one three-point line in [`theme::SUCCESS`] the panel
    /// draws.
    #[test]
    fn the_tpm_tick_box_is_ticked_exactly_when_the_vault_is_bound() {
        let ticked = |enabled: bool, available: bool| {
            let (_, shapes, _) = settings_frame(15, 15, enabled, available);
            shapes.iter().any(|clipped| match &clipped.shape {
                egui::epaint::Shape::Path(path) => {
                    path.stroke.color == egui::epaint::ColorMode::Solid(theme::SUCCESS)
                }
                _ => false,
            })
        };
        assert!(ticked(true, true));
        assert!(!ticked(false, true));
        assert!(!ticked(false, false));
    }

    /// The TPM row says which way it would go, not what the feature is called;
    /// on a machine with no TPM it is the feature's name, disabled, with the
    /// reason beside it.
    #[test]
    fn the_tpm_row_names_the_direction_it_would_take() {
        let labels = |enabled: bool, available: bool| -> Vec<String> {
            settings_frame(15, 15, enabled, available)
                .0
                .into_iter()
                .map(|(t, _)| t)
                .collect()
        };
        let bound = labels(true, true);
        assert!(bound.iter().any(|l| l == "Disable TPM"), "{bound:?}");
        assert!(!bound.iter().any(|l| l == "Enable TPM"), "{bound:?}");
        let unbound = labels(false, true);
        assert!(unbound.iter().any(|l| l == "Enable TPM"), "{unbound:?}");
        assert!(!unbound.iter().any(|l| l == "Disable TPM"), "{unbound:?}");
        let none = labels(false, false);
        assert!(none.iter().any(|l| l == "TPM Protection"), "{none:?}");
        assert!(
            none.iter()
                .any(|l| l == "TPM 2.0 not detected on this machine."),
            "{none:?}"
        );
    }

    /// U+1F525 comes out of a bundled monochrome face at the size the wipe row
    /// paints it, so it can change colour under the pointer and is drawn on a
    /// machine with no emoji font. Compared by atlas rectangle, which identifies
    /// the glyph, rather than by advance width, which the replacement box
    /// happens to share.
    #[test]
    fn the_flame_glyph_comes_from_a_bundled_face() {
        let ctx = egui::Context::default();
        ctx.set_fonts(crate::app::build_font_definitions(None, true));
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |_| {}));
        let atlas_rect = |glyph: &str| {
            ctx.fonts_mut(|f| {
                let galley = f.layout_no_wrap(
                    glyph.to_owned(),
                    egui::FontId::proportional(window::BODY_FONT),
                    Color32::BLACK,
                );
                let uv = galley.rows[0].glyphs[0].uv_rect;
                (uv.min, uv.max)
            })
        };
        let blank = atlas_rect("\u{E000}");
        let flame = atlas_rect(WIPE_GLYPH);
        assert_ne!(flame, blank, "no bundled face draws {WIPE_GLYPH:?}");
        assert!(flame.1[0] > flame.0[0] && flame.1[1] > flame.0[1]);
    }

    // ── Delete leftover files ─────────────────────────────────────────────────

    /// What one Delete-leftover-files frame painted, its shapes, the action a
    /// click produced, and the acknowledgement afterwards.
    type LeftoversFrame = (
        Vec<(String, Color32)>,
        Vec<egui::epaint::ClippedShape>,
        Option<LeftoversAction>,
        bool,
    );

    /// The Delete-leftover-files window with `count` files and the
    /// acknowledgement in `confirmed`: what it painted, and the action a click
    /// on `click` produced.
    fn leftovers(count: usize, confirmed: bool, click: Option<&str>) -> LeftoversFrame {
        let ctx = ctx();
        let files: Vec<std::path::PathBuf> = (0..count)
            .map(|i| format!("vault-safety-2026010{i}-000000.agamemlock").into())
            .collect();
        let mut confirmed = confirmed;
        let mut action = None;
        let mut show = |ctx: &egui::Context| {
            action = show_delete_leftovers_dialog(ctx, AREA, &files, &mut confirmed, 0);
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        if let Some(needle) = click {
            let pos = at(&out, needle).expect("nothing to click").center();
            let [press, release] = click_events(pos);
            let _ = run(&ctx, press, &mut show);
            let _ = run(&ctx, release, &mut show);
        }
        let painted = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    Some((t.galley.text().to_owned(), shape_color(t)))
                }
                _ => None,
            })
            .collect();
        (painted, out.shapes, action, confirmed)
    }

    /// A clean directory says so, quietly, with no button and no
    /// acknowledgement: there is nothing to delete.
    #[test]
    fn the_leftover_window_offers_no_button_when_there_are_none() {
        let (painted, _, _, confirmed) = leftovers(0, true, None);
        let labels: Vec<&str> = painted.iter().map(|(t, _)| t.as_str()).collect();
        assert!(
            labels.contains(&"Leftover vault files: none beside your vault."),
            "{labels:?}"
        );
        assert!(!labels.contains(&"Delete All"), "{labels:?}");
        assert!(!labels.iter().any(|t| t.contains("open with Restore")));
        // A tick cannot survive the files it was about.
        assert!(!confirmed, "the tick outlived the files it acknowledged");
    }

    /// One file is singular, several are plural, and the window lists them, says
    /// which of them open, and carries the button that removes them.
    #[test]
    fn the_leftover_window_counts_lists_and_offers_to_delete() {
        for (count, line) in [
            (1, "Leftover vault files: 1 file found."),
            (4, "Leftover vault files: 4 files found."),
        ] {
            let (painted, _, _, _) = leftovers(count, false, None);
            let labels: Vec<&str> = painted.iter().map(|(t, _)| t.as_str()).collect();
            assert!(labels.contains(&line), "{count}: {labels:?}");
            assert!(labels.contains(&"Delete All"), "{count}: {labels:?}");
            assert!(
                labels.contains(&"Complete copies open with Restore."),
                "{count}: {labels:?}"
            );
            assert!(
                labels.contains(&crate::i18n::t().delete_confirm_label),
                "{count}: {labels:?}"
            );
            assert!(
                labels
                    .iter()
                    .any(|t| t.contains("vault-safety-20260100-000000.agamemlock")),
                "{count}: the files are not listed: {labels:?}"
            );
        }
    }

    /// SECURITY: [Delete All] is dead until the box is ticked — painted
    /// dead, and refusing the click, not merely discouraging it.
    #[test]
    fn the_delete_button_is_disabled_until_the_box_is_ticked() {
        let fill_of = |confirmed: bool| {
            let (_, shapes, _, _) = leftovers(3, confirmed, None);
            shapes.iter().any(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r) => r.fill == DANGER,
                _ => false,
            })
        };
        assert!(!fill_of(false), "the unticked button is drawn armed");
        assert!(fill_of(true), "the ticked button is not drawn armed");

        let (_, _, action, _) = leftovers(3, false, Some("Delete All"));
        assert_eq!(action, None, "an unticked box still let the delete through");
        let (_, _, action, _) = leftovers(3, true, Some("Delete All"));
        assert_eq!(action, Some(LeftoversAction::Delete));
    }

    /// SECURITY: a directory holding old vaults under old passwords is a
    /// warning, not a note.
    #[test]
    fn a_leftover_file_count_is_painted_as_a_warning() {
        let color_of = |count: usize, needle: &str| {
            leftovers(count, false, None)
                .0
                .into_iter()
                .find(|(t, _)| t == needle)
                .map(|(_, c)| c)
                .unwrap()
        };
        assert_eq!(
            color_of(2, "Leftover vault files: 2 files found."),
            theme::WARNING
        );
        assert_eq!(
            color_of(0, "Leftover vault files: none beside your vault."),
            GRAY
        );
    }

    /// The list is paged, with the shared control, once it is longer than a
    /// page; and the window always offers `← Back` to Settings.
    #[test]
    fn a_long_leftover_list_is_paged_and_back_goes_to_settings() {
        let (painted, _, _, _) = leftovers(LEFTOVERS_PER_PAGE + 1, false, None);
        let labels: Vec<&str> = painted.iter().map(|(t, _)| t.as_str()).collect();
        assert!(labels.contains(&"1/2"), "{labels:?}");
        assert!(labels.contains(&crate::i18n::t().back_label), "{labels:?}");
        let (_, _, action, _) = leftovers(1, false, Some(crate::i18n::t().back_label));
        assert_eq!(action, Some(LeftoversAction::Back));
        let (painted, _, _, _) = leftovers(LEFTOVERS_PER_PAGE, false, None);
        assert!(
            !painted.iter().any(|(t, _)| t.contains('/') && t.len() <= 5),
            "a list that fits one page shows a page control"
        );
    }

    // ── The password dialogs: steps, everything on screen, nothing scrolled ──

    /// The longest error the change-password dialog can show.
    fn longest_change_error() -> String {
        crate::i18n::fill(
            crate::i18n::t().two_sentences,
            &[
                (
                    "first",
                    &crate::i18n::core_message(crate::vault::error::ERR_MALFORMED),
                ),
                ("second", &crate::i18n::t().cleared_on_failure),
            ],
        )
    }

    /// One screen of a dialog that is no longer in steps: it fits the shared
    /// rectangle, does not scroll, and shows no step indicator.
    fn one_screen_painted(title: &str, mut show: impl FnMut(&egui::Context)) -> Vec<String> {
        let painted = every_step(title, 1, |ctx, _| show(ctx)).remove(0);
        assert!(
            !painted.iter().any(|t| t.starts_with("Step ")),
            "{title} still shows a step indicator: {painted:?}"
        );
        assert!(
            !painted.iter().any(|t| t == crate::i18n::t().next_label),
            "{title} still has a forward button: {painted:?}"
        );
        painted
    }

    /// Change Master Password is one screen (D6): current, new and confirm,
    /// the whole checklist, the meter, the advice, the warning, the error slot
    /// and one button, with Back and the cross.
    #[test]
    fn the_change_password_dialog_is_one_screen() {
        let error = longest_change_error();
        let painted = one_screen_painted(crate::i18n::t().change_password_title, |ctx| {
            let (mut cur, mut new, mut confirm) = (
                FILLED_PW.to_owned(),
                FILLED_PW.to_owned(),
                FILLED_PW.to_owned(),
            );
            let _ = show_change_password_dialog(
                ctx,
                AREA,
                &mut cur,
                &mut new,
                &mut confirm,
                Some(&error),
                None,
                true,
            );
        });
        let mut controls = vec![
            "Current password:",
            "New password:",
            "Confirm new password:",
            crate::security::password::ASCII_NOTE,
            crate::i18n::t().password_recommendation,
            "cannot be recovered",
            "Change Password",
            "Strong",
            "cleared",
            crate::i18n::t().back_label,
        ];
        controls.extend(crate::security::password::Requirements::LABELS);
        for control in controls {
            assert!(
                painted.iter().any(|t| t.contains(control)),
                "{control:?} is not on the screen: {painted:?}"
            );
        }
        assert_eq!(
            painted.iter().filter(|t| *t == "Change Password").count(),
            1,
            "one action button: {painted:?}"
        );
    }

    /// Back up vault, screen 1 (D7): the intro keeps its facts, then password,
    /// confirmation, checklist, meter and the button that opens the save dialog.
    #[test]
    fn the_backup_password_dialog_is_one_screen() {
        let painted = one_screen_painted(crate::i18n::t().backup_password_title, |ctx| {
            let (mut pw, mut confirm) = (FILLED_PW.to_owned(), FILLED_PW.to_owned());
            let mut error =
                "Backup error: The system cannot find the path specified. (os error 3)".to_owned();
            let _ = show_backup_password_dialog(
                ctx,
                AREA,
                &mut pw,
                &mut confirm,
                &mut error,
                None,
                true,
            );
        });
        let mut controls = vec![
            // The intro's facts (D7): no hardware protection, both secrets,
            // reuse allowed and what reuse costs.
            "no hardware protection",
            "its own password and the recovery code",
            "Reusing your master password is allowed",
            "could open your vault as well",
            "cannot be recovered",
            "Backup password:",
            "Confirm password:",
            crate::security::password::ASCII_NOTE,
            // The four-segment meter reads "Good" for this password.
            "Good",
            crate::i18n::t().backup_continue_label,
            "Backup error",
        ];
        controls.extend(crate::security::password::Requirements::LABELS);
        for control in controls {
            assert!(
                painted.iter().any(|t| t.contains(control)),
                "{control:?} is not on the screen: {painted:?}"
            );
        }
    }

    /// The two backup screens each say what only they can say, and neither
    /// repeats the other.
    #[test]
    fn the_two_backup_dialogs_do_not_say_the_same_thing_twice() {
        let on_password = one_screen_painted(crate::i18n::t().backup_password_title, |ctx| {
            let (mut pw, mut confirm, mut error) =
                (FILLED_PW.to_owned(), FILLED_PW.to_owned(), String::new());
            let _ = show_backup_password_dialog(
                ctx,
                AREA,
                &mut pw,
                &mut confirm,
                &mut error,
                None,
                true,
            );
        });
        let code = code_with_check_residue(34);
        let on_code = one_screen_painted(crate::i18n::t().recovery_code_title, |ctx| {
            let mut saved = false;
            let _ = show_backup_recovery_code_dialog(ctx, AREA, Some(&code), &mut saved, None);
        });
        let has = |painted: &[String], phrase: &str| painted.iter().any(|t| t.contains(phrase));
        for phrase in ["opens on any computer", "Reusing your master password"] {
            assert!(has(&on_password, phrase), "{phrase:?}");
            assert!(!has(&on_code, phrase), "{phrase:?}");
        }
        for phrase in [
            "Lose either",
            "away from the backup file",
            crate::i18n::t().recovery_code_ack,
        ] {
            assert!(has(&on_code, phrase), "{phrase:?}");
            assert!(!has(&on_password, phrase), "{phrase:?}");
        }
    }

    /// The recovery-code screen (D7 screen 2) fits with and without the
    /// check-symbol line, ticked and unticked, and there is nothing to type.
    #[test]
    fn the_recovery_code_dialog_is_one_screen_in_every_state() {
        let named = code_ending_in_a_named_symbol();
        let plain = code_with_check_residue(0);
        for (label, code, ticked) in [
            ("named, unticked", &named, false),
            ("named, ticked", &named, true),
            ("plain, unticked", &plain, false),
        ] {
            let painted = one_screen_painted(crate::i18n::t().recovery_code_title, |ctx| {
                let mut saved = ticked;
                let _ = show_backup_recovery_code_dialog(ctx, AREA, Some(code), &mut saved, None);
            });
            for control in [
                crate::i18n::t().recovery_code_copy_label,
                crate::i18n::t().recovery_code_ack,
                crate::i18n::t().create_backup_label,
                crate::i18n::t().back_label,
            ] {
                assert!(
                    painted.iter().any(|t| t.contains(control)),
                    "{label}: {control:?} missing: {painted:?}"
                );
            }
            assert!(
                painted.iter().any(|t| t.contains(&*code.render())),
                "{label}: the code is not shown"
            );
            assert!(
                !painted.iter().any(|t| t.contains("Type the code back")),
                "{label}: the typing step survived"
            );
        }
    }

    /// Submit stays disabled until every rule is met *and* the confirmation is
    /// filled in — the same gate every other new-password dialog uses.
    #[test]
    fn the_backup_dialog_will_not_submit_a_weak_or_unconfirmed_password() {
        for weak in ["", "short", "alllowercase123", "NoDigitsOrSymbols"] {
            assert!(!password_requirements_met(weak), "{weak:?}");
        }
        assert!(password_requirements_met(FILLED_PW));
        // Pressed with no confirmation: nothing happens.
        let ctx = ctx();
        let (mut pw, mut confirm, mut error) = (FILLED_PW.to_owned(), String::new(), String::new());
        let mut result = None;
        let mut show = |ctx: &egui::Context| {
            result = show_backup_password_dialog(
                ctx,
                AREA,
                &mut pw,
                &mut confirm,
                &mut error,
                None,
                true,
            );
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let pos = at(&out, crate::i18n::t().backup_continue_label)
            .unwrap()
            .center();
        let [press, release] = click_events(pos);
        let _ = run(&ctx, press, &mut show);
        let _ = run(&ctx, release, &mut show);
        let _ = run(&ctx, vec![key(egui::Key::Enter)], &mut show);
        assert!(result.is_none(), "an unconfirmed password was submitted");
    }

    /// Enable TPM Protection keeps every warning it has ever carried, across its
    /// steps, and collects the master password on the last.
    #[test]
    fn the_enable_tpm_dialog_keeps_every_warning() {
        let steps = every_step(
            crate::i18n::t().enable_tpm_title,
            ENABLE_TPM_STEPS,
            |ctx, step| {
                let mut pw = String::new();
                let _ = show_enable_tpm_dialog(
                    ctx,
                    AREA,
                    step,
                    &mut pw,
                    Some("Wrong password. Something long enough to wrap onto a second line."),
                    None,
                    true,
                );
            },
        );
        for control in [
            "binds this vault to this computer",
            "MUST disable TPM Protection before moving",
            "be recovered by any means",
            // `T-09` / `T-08`.
            "Make a backup BEFORE you enable this",
            "enabling is interrupted",
            "does NOT survive reinstalling Windows",
            // `T-03`.
            "Unlocking asks for nothing extra",
            "not a second factor",
            // Backups name both secrets.
            "Backups are not affected",
            "its own password and its own recovery code",
            "opens on any computer",
            "Enter master password to enable:",
            "Enable TPM Protection",
        ] {
            assert!(on_some_step(&steps, control), "{control:?} is on no step");
        }
        // The password field is on the last step and only there.
        assert!(steps
            .last()
            .unwrap()
            .iter()
            .any(|t| t == "Enter master password to enable:"));
        // C2: exactly two steps. Step 1 is every explanation and warning and
        // `Next →`; step 2 is the password, its error and the action, and no
        // explanation at all.
        assert_eq!(ENABLE_TPM_STEPS, 2);
        let on = |step: usize, text: &str| steps[step].iter().any(|t| t.contains(text));
        for paragraph in [
            "binds this vault to this computer",
            "MUST disable TPM Protection before moving",
            "be recovered by any means",
            "Make a backup BEFORE you enable this",
            "does NOT survive reinstalling Windows",
            "Unlocking asks for nothing extra",
            "Backups are not affected",
        ] {
            assert!(on(0, paragraph), "{paragraph:?} is not on step 1");
            assert!(!on(1, paragraph), "{paragraph:?} is on step 2");
        }
        assert!(on(0, next_label_text()), "step 1 has no Next");
        assert!(
            !on(0, "Enter master password"),
            "step 1 asks for the password"
        );
        assert!(on(1, "Enter master password to enable:"));
        assert!(on(1, "Wrong password."), "step 2 has no error slot");
        assert!(on(1, "Enable TPM Protection"));
    }

    /// The backup warning is in the danger colour.
    #[test]
    fn the_enable_tpm_backup_warning_is_in_the_danger_colour() {
        let ctx = ctx();
        let mut pw = String::new();
        let mut step = 0;
        let mut show = |ctx: &egui::Context| {
            let _ = show_enable_tpm_dialog(ctx, AREA, &mut step, &mut pw, None, None, true);
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let color = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t)
                    if t.galley.text().contains("Make a backup BEFORE") =>
                {
                    Some(shape_color(t))
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(color, DANGER);
    }

    /// Disable TPM Protection carries the warning the Settings panel used to,
    /// in the danger colour, with all three unrecoverable cases — `T-10` named
    /// uninstalling — and the state it is changing.
    #[test]
    fn the_disable_tpm_dialog_states_the_unrecoverable_cases() {
        let steps = every_step(
            crate::i18n::t().disable_tpm_title,
            DISABLE_TPM_STEPS,
            |ctx, step| {
                let mut pw = String::new();
                let _ = show_disable_tpm_dialog(ctx, AREA, step, &mut pw, None, None, true);
            },
        );
        for control in [
            "Enabled \u{2014} hardware-bound to this device",
            "Disable TPM before moving this vault to a different machine",
            "reinstalling Windows",
            "uninstalling",
            "cannot be recovered",
            "Enter master password to disable:",
            "Disable TPM Protection",
        ] {
            assert!(on_some_step(&steps, control), "{control:?} is on no step");
        }
    }

    /// The restore-password window is one screen (D9 screen 1): the password,
    /// and the recovery-code field under it only when the file's header asks
    /// for one — and it fits with the longest error and the lockout warning.
    #[test]
    fn the_restore_password_dialog_is_one_screen() {
        for needs_code in [false, true] {
            let painted = one_screen_painted(crate::i18n::t().restore_password_title, |ctx| {
                let mut pw = FILLED_PW.to_owned();
                let mut code = String::new();
                let view = RestorePasswordView {
                    vault_name: "my-vault",
                    file_date: "2025-06-30 23:59 UTC",
                    needs_recovery_code: needs_code,
                    error: crate::vault::error::ERR_MALFORMED,
                    delay_remaining: None,
                    // The first count the lockout warning shows at.
                    failed_attempts: crate::security::attempts::MAX_DELAY_TIER - 2,
                    busy: None,
                    from_settings: true,
                    placement: AREA,
                };
                let _ = show_restore_password_dialog(ctx, &view, &mut pw, &mut code);
            });
            for control in [
                "Vault in file: my-vault",
                "File date:",
                "This will REPLACE your current vault",
                "safety backup",
                "Backup password:",
                "before 8-hour lockout",
                "Restore",
            ] {
                assert!(
                    painted.iter().any(|t| t.contains(control)),
                    "{control:?} ({needs_code}): {painted:?}"
                );
            }
            assert_eq!(
                painted.iter().any(|t| t.contains("Recovery code:")),
                needs_code,
                "{painted:?}"
            );
        }
    }

    /// Set new vault password is one screen (D9 screen 2).
    #[test]
    fn the_restore_new_password_dialog_is_one_screen() {
        let painted = one_screen_painted(crate::i18n::t().restore_new_password_title, |ctx| {
            let (mut pw, mut confirm) = (FILLED_PW.to_owned(), FILLED_PW.to_owned());
            let mut error = "Restore error: The process cannot access the file because \
                             it is being used by another process."
                .to_owned();
            let mut understood = false;
            let _ = show_restore_new_password_dialog(
                ctx,
                AREA,
                "my-vault",
                &mut pw,
                &mut confirm,
                &mut error,
                &mut understood,
                None,
                true,
            );
        });
        let mut controls = vec![
            "Backup opened. Vault: my-vault",
            crate::i18n::t().restore_new_pw_intro,
            "cannot be recovered",
            "New password:",
            "Confirm password:",
            crate::security::password::ASCII_NOTE,
            // The four-segment meter reads "Good" for this password.
            "Good",
            "Restore vault",
            "Restore error",
        ];
        controls.extend(crate::security::password::Requirements::LABELS);
        for control in controls {
            assert!(
                painted.iter().any(|t| t.contains(control)),
                "{control:?} is not on the screen: {painted:?}"
            );
        }
    }

    /// Panic Wipe keeps every line of what it destroys and what it cannot
    /// reach, and fits.
    #[test]
    fn the_wipe_confirmation_says_copies_elsewhere_are_untouched_and_fits() {
        let mut input = String::new();
        assert_fits_with(
            crate::i18n::t().wipe_title,
            &[
                "This will permanently destroy the vault.",
                "safety copies",
                "partly written",
                "cannot be undone",
                "NOT reached",
                "USB",
                "Type WIPE to confirm:",
                "Wipe Forever",
            ],
            |ctx| {
                let _ = show_wipe_confirm_dialog(ctx, AREA, &mut input, true);
            },
        );
        assert_fits_with(
            crate::i18n::t().wipe_final_title,
            &[
                "Are you absolutely sure?",
                "CANNOT be undone",
                "Permanently Wipe",
            ],
            |ctx| {
                let _ = show_wipe_final_confirm_dialog(ctx, AREA, true, std::time::Duration::ZERO);
            },
        );
    }

    /// Tag Names shows all seven boxes at once — in two columns — and fits with
    /// an error under them.
    #[test]
    fn the_tag_names_dialog_fits_without_scrolling() {
        let mut names: [String; crate::notes::model::SECTION_COUNT] = Default::default();
        let (painted, scrolled, _) = dialog_frame(crate::i18n::t().tag_names_title, |ctx| {
            let _ = show_section_names_dialog(
                ctx,
                AREA,
                &mut names,
                "Two tags cannot have the same name.",
                true,
            );
        });
        assert!(!scrolled);
        assert_eq!(
            painted.iter().filter(|t| *t == "#").count(),
            7,
            "{painted:?}"
        );
        for section in crate::notes::model::Section::ALL {
            assert!(
                painted.iter().any(|t| t == section.default_name()),
                "the {section:?} box is missing: {painted:?}"
            );
        }
        assert!(painted.iter().any(|t| t == "Save"));
        assert!(painted.iter().any(|t| t.contains("same name")));
    }

    /// A code whose check symbol is the symbol for `residue`.
    ///
    /// Built by arithmetic rather than by searching: the check symbol is the
    /// value modulo 37, so choosing the residue chooses the symbol. The code is
    /// rendered from the two alphabets and then *parsed through the module*,
    /// which is the only way characters can become a `RecoveryCode` — so a code
    /// these tests build is a code the encoding accepts.
    fn code_with_check_residue(residue: u128) -> crate::crypto::recovery_code::RecoveryCode {
        const DATA: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
        const CHECK: &[u8; 37] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ*~$=U";
        assert!(residue < 37, "there are 37 check symbols");

        // The top five bits stay zero, which is what canonical means here: the
        // leading symbol carries only three meaningful bits of a 128-bit value.
        let base: u128 = 0x0123_4567_89AB_CDEF_0123_4567_89AB_CDEF;
        let value = base - (base % 37) + residue;

        let mut symbols = String::new();
        for position in 0..26 {
            let shift = 5 * (25 - position);
            symbols.push(char::from(DATA[((value >> shift) & 0x1F) as usize]));
        }
        symbols.push(char::from(CHECK[(value % 37) as usize]));
        crate::crypto::recovery_code::RecoveryCode::parse(&symbols)
            .expect("a code built from the alphabets must parse")
    }

    /// A code whose check symbol is one of the five that are named — residue 34
    /// of 37 is the dollar sign, which appears nowhere in a code's body.
    fn code_ending_in_a_named_symbol() -> crate::crypto::recovery_code::RecoveryCode {
        let code = code_with_check_residue(34);
        assert!(code.render().ends_with('$'), "{}", code.render().as_str());
        code
    }
    /// The recovery-code messages a restore can show say nothing about a
    /// password, a vault or a file: the code is checked before anything is
    /// read or derived.
    #[test]
    fn the_recovery_code_messages_name_no_secret() {
        for message in [
            crate::crypto::recovery_code::RecoveryCodeError::CheckCharacter.message(),
            crate::crypto::recovery_code::RecoveryCodeError::Symbol.message(),
            crate::crypto::recovery_code::RecoveryCodeError::Length(5).message(),
        ] {
            let lower = message.to_lowercase();
            assert!(!lower.contains("password"), "{message}");
            assert!(!lower.contains("vault"), "{message}");
            assert!(!lower.contains("backup file"), "{message}");
        }
    }

    /// The promotion confirmation fits the window without scrolling, and keeps
    /// every sentence that makes it answerable.
    ///
    /// The controls listed are the whole argument: what is true of the vault in
    /// place, what is true of the other file, what continuing does, where the
    /// vault in place will be kept and how to open it there, and the way out. A
    /// fix for "it scrolls" that took any of them off would leave a window asking
    /// a user to replace their vault without telling them what happens to it.
    #[test]
    fn the_promotion_confirmation_fits_without_scrolling() {
        assert_fits_with(
            crate::i18n::t().promote_save_title,
            &[
                crate::i18n::t().promote_save_live_shut,
                crate::i18n::t().promote_save_other_opens,
                crate::i18n::t().promote_save_what_happens,
                crate::i18n::t().promote_save_kept,
                crate::i18n::t().promote_save_way_out,
                crate::i18n::t().promote_save_confirm,
                crate::i18n::t().promote_save_cancel,
            ],
            |ctx| {
                let _ = show_promote_interrupted_save_dialog(ctx);
            },
        );
    }

    /// The confirmation names the file the vault in place will be kept as, and
    /// says nothing about how the other file got there.
    ///
    /// Both halves are the decision, not a style preference. The safety of
    /// confirming rests on the vault being recoverable, so the window has to name
    /// it; and the legitimate way into this state — a save interrupted after a
    /// password change — is the common one, so a window that read like an alarm
    /// would be clicked through by exactly the people who need to read it.
    #[test]
    fn the_confirmation_names_the_copy_and_accuses_nobody() {
        assert!(
            crate::i18n::t()
                .promote_save_kept
                .contains(crate::vault::recovery::SET_ASIDE_PREFIX)
                && crate::i18n::t()
                    .promote_save_kept
                    .contains(crate::vault::recovery::SET_ASIDE_SUFFIX),
            "the confirmation does not name what is kept: {:?}",
            crate::i18n::t().promote_save_kept
        );
        assert!(
            crate::i18n::t().promote_save_kept.contains("not deleted"),
            "the confirmation does not say the vault survives: {:?}",
            crate::i18n::t().promote_save_kept
        );
        let whole = [
            crate::i18n::t().promote_save_title,
            crate::i18n::t().promote_save_live_shut,
            crate::i18n::t().promote_save_other_opens,
            crate::i18n::t().promote_save_what_happens,
            crate::i18n::t().promote_save_kept,
            crate::i18n::t().promote_save_way_out,
            crate::i18n::t().promote_save_confirm,
            crate::i18n::t().promote_save_cancel,
        ]
        .join(" ")
        .to_lowercase();
        for word in [
            "attack",
            "attacker",
            "malicious",
            "planted",
            "intrud",
            "tamper",
            "someone else",
            "may have",
            "might have",
        ] {
            assert!(
                !whole.contains(word),
                "the confirmation speculates or accuses: {word:?}"
            );
        }
    }

    // ── The title-bar ✕ of the small dialogs ────────────────────────────────

    /// Flattens a frame's shapes, opening any [`egui::Shape::Vec`].
    fn flattened(shapes: &[egui::epaint::ClippedShape]) -> Vec<egui::epaint::Shape> {
        fn push(out: &mut Vec<egui::epaint::Shape>, shape: &egui::epaint::Shape) {
            if let egui::epaint::Shape::Vec(inner) = shape {
                for shape in inner {
                    push(out, shape);
                }
            } else {
                out.push(shape.clone());
            }
        }
        let mut out = Vec::new();
        for clipped in shapes {
            push(&mut out, &clipped.shape);
        }
        out
    }

    /// Where the title-bar `✕` was painted, as its two strokes' shared box.
    ///
    /// It is two crossing line segments and nothing else, which is what this
    /// looks for: a pair of them with the same box, in the top-left of `window`.
    fn title_bar_cross(
        shapes: &[egui::epaint::ClippedShape],
        window: egui::Rect,
    ) -> Option<egui::Rect> {
        let mut boxes: Vec<egui::Rect> = flattened(shapes)
            .iter()
            .filter_map(|shape| match shape {
                egui::epaint::Shape::LineSegment { points, .. } => {
                    Some(egui::Rect::from_two_pos(points[0], points[1]))
                }
                _ => None,
            })
            .filter(|r| {
                r.width() > 1.0
                    && (r.width() - r.height()).abs() < 0.5
                    && r.right() < window.center().x
                    && r.bottom() < window.center().y
            })
            .collect();
        boxes.sort_by(|a, b| a.left().total_cmp(&b.left()));
        match boxes.as_slice() {
            [first, second] if first == second => Some(*first),
            _ => None,
        }
    }

    /// The hover highlight painted behind the `✕`, if one was.
    ///
    /// The one small [`theme::NOTE_HOVER_BG`] rectangle in the window's title
    /// bar. Bounded in size and position so that a hovered button anywhere in
    /// the body — which takes the same wash — cannot be mistaken for it.
    fn close_highlight(
        shapes: &[egui::epaint::ClippedShape],
        window: egui::Rect,
    ) -> Option<egui::Rect> {
        flattened(shapes)
            .iter()
            .filter_map(|shape| match shape {
                egui::epaint::Shape::Rect(r) if r.fill == theme::NOTE_HOVER_BG => Some(r.rect),
                _ => None,
            })
            .find(|r| {
                r.width() < 32.0
                    && r.height() < 32.0
                    && r.right() < window.center().x
                    && r.bottom() < window.center().y
            })
    }

    /// Drives the New note dialog through `frames`, each a list of events, and
    /// returns its last outcome, the error, and whether the title field has the
    /// focus after the last frame.
    fn drive_new_note(
        title: &str,
        frames: Vec<Vec<egui::Event>>,
    ) -> (Option<NewNoteOutcome>, String, bool) {
        let ctx = ctx();
        let mut buf = title.to_owned();
        let mut error = String::new();
        let mut outcome = None;
        for events in frames {
            let input = egui::RawInput {
                screen_rect: Some(WINDOW),
                events,
                ..Default::default()
            };
            let _ = crate::app::settled(ctx.run_ui(input, |ui| {
                outcome = show_new_note_dialog(ui.ctx(), &mut buf, &mut error);
            }));
            if outcome.is_some() {
                break;
            }
        }
        let focused = ctx.memory(|m| m.has_focus(egui::Id::new("new_note_title")));
        (outcome, error, focused)
    }

    /// `L4` (2026-12-14): Restore's last step sets a new master password, so
    /// it carries the create screen's acknowledgement. With a valid password
    /// and its confirmation, Enter does nothing until the box is ticked, and
    /// submits once it is; the box is drawn with the `restore_understand`
    /// sentence in every language.
    #[test]
    fn l4_restore_is_gated_on_the_acknowledgement_box() {
        let drive = |understood: bool| {
            let ctx = ctx();
            let (mut pw, mut confirm, mut error) =
                (FILLED_PW.to_owned(), FILLED_PW.to_owned(), String::new());
            let mut ticked = understood;
            let mut outcome = None;
            for events in [vec![], vec![], vec![key(egui::Key::Enter)], vec![]] {
                let _ = run(&ctx, events, |ctx| {
                    if let Some(o) = show_restore_new_password_dialog(
                        ctx,
                        AREA,
                        "v",
                        &mut pw,
                        &mut confirm,
                        &mut error,
                        &mut ticked,
                        None,
                        true,
                    ) {
                        outcome = Some(o);
                    }
                });
            }
            outcome
        };
        assert!(
            drive(false).is_none(),
            "Restore submitted without the acknowledgement"
        );
        assert!(
            matches!(drive(true), Some(Ok(_))),
            "Restore did not submit with the acknowledgement ticked"
        );
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let painted = one_screen_painted(crate::i18n::t().restore_new_password_title, |ctx| {
                let (mut a, mut b, mut e) = (String::new(), String::new(), String::new());
                let mut understood = false;
                let _ = show_restore_new_password_dialog(
                    ctx,
                    AREA,
                    "v",
                    &mut a,
                    &mut b,
                    &mut e,
                    &mut understood,
                    None,
                    true,
                );
            });
            assert!(
                painted
                    .iter()
                    .any(|t| t.contains(crate::i18n::t().restore_understand)),
                "{lang:?}: the acknowledgement is not drawn"
            );
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// 1.2: Enter with an empty or whitespace-only title keeps the dialog open,
    /// keeps the focus in the field, and shows the inline error. It used to
    /// come back as the empty string, which the caller read as "cancelled", and
    /// the dialog closed without a word.
    #[test]
    fn a_blank_new_note_title_is_refused_in_place() {
        for title in ["", "   "] {
            let (outcome, error, focused) = drive_new_note(
                title,
                vec![vec![], vec![], vec![key(egui::Key::Enter)], vec![]],
            );
            assert_eq!(outcome, None, "{title:?}: the dialog closed");
            assert_eq!(
                error,
                crate::i18n::t().new_note_empty_title,
                "{title:?}: no error"
            );
            assert!(focused, "{title:?}: the field lost the focus");
        }
    }

    /// …and a click on [Create] does the same.
    #[test]
    fn a_click_on_create_with_no_title_is_refused_in_place() {
        let ctx = crate::app::test_context();
        let mut buf = String::new();
        let mut error = String::new();
        let mut outcome = None;
        let run = |events: Vec<egui::Event>,
                   buf: &mut String,
                   error: &mut String,
                   outcome: &mut Option<NewNoteOutcome>| {
            let input = egui::RawInput {
                screen_rect: Some(WINDOW),
                events,
                ..Default::default()
            };
            let out = crate::app::settled(ctx.run_ui(input, |ui| {
                *outcome = show_new_note_dialog(ui.ctx(), buf, error);
            }));
            out
        };
        let _ = run(vec![], &mut buf, &mut error, &mut outcome);
        let out = run(vec![], &mut buf, &mut error, &mut outcome);
        let button = out
            .shapes
            .iter()
            .find_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if t.galley.text() == "Create" => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .expect("[Create] was never painted");
        let press = |pressed| egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = run(
            vec![egui::Event::PointerMoved(button), press(true)],
            &mut buf,
            &mut error,
            &mut outcome,
        );
        let _ = run(vec![press(false)], &mut buf, &mut error, &mut outcome);
        let _ = run(vec![], &mut buf, &mut error, &mut outcome);
        assert_eq!(outcome, None, "the dialog closed on an empty Create");
        assert_eq!(error, crate::i18n::t().new_note_empty_title);
        assert!(ctx.memory(|m| m.has_focus(egui::Id::new("new_note_title"))));
    }

    /// Typing clears the error; a real title is handed back trimmed.
    #[test]
    fn typing_clears_the_new_note_error_and_a_title_is_created() {
        let (outcome, error, _) = drive_new_note(
            "",
            vec![
                vec![],
                vec![],
                vec![key(egui::Key::Enter)],
                vec![egui::Event::Text("x".into())],
            ],
        );
        assert_eq!(outcome, None);
        assert!(
            error.is_empty(),
            "typing did not clear the error: {error:?}"
        );

        let (outcome, error, _) = drive_new_note(
            "  Groceries ",
            vec![vec![], vec![], vec![key(egui::Key::Enter)]],
        );
        assert_eq!(
            outcome,
            Some(NewNoteOutcome::Create("Groceries".to_owned()))
        );
        assert!(error.is_empty());
    }

    /// Escape still closes with no error, title or none.
    #[test]
    fn escape_closes_the_new_note_dialog_without_an_error() {
        for title in ["", "Draft"] {
            let (outcome, error, _) =
                drive_new_note(title, vec![vec![], vec![], vec![key(egui::Key::Escape)]]);
            assert_eq!(outcome, Some(NewNoteOutcome::Cancel), "{title:?}");
            assert!(error.is_empty(), "{title:?}: {error:?}");
        }
    }

    /// Runs the New note dialog — a centred small dialog, drawn by
    /// `crate::ui::closable_dialog` — for settled frames with the pointer at
    /// `at`, and reports where its `✕` was painted and what, if anything, was
    /// painted behind it.
    fn new_note_close_paint(at: Option<egui::Pos2>) -> (egui::Rect, Option<egui::Rect>) {
        let ctx = ctx();
        let mut title = String::new();
        let mut shapes = Vec::new();
        for _ in 0..3 {
            let out = run(
                &ctx,
                at.map(egui::Event::PointerMoved).into_iter().collect(),
                |ctx| {
                    let _ = show_new_note_dialog(ctx, &mut title, &mut String::new());
                },
            );
            shapes = out.shapes;
        }
        let window =
            crate::app::window_rect(&ctx, "New note").expect("New note was never laid out");
        let cross = title_bar_cross(&shapes, window).expect("the `✕` was never painted");
        (cross, close_highlight(&shapes, window))
    }

    /// The `✕` takes a grey wash under the pointer, and none without it.
    ///
    /// Both halves are the assertion: with no wash the control has no hover
    /// feedback, and one painted unconditionally would read as a button that is
    /// always under the pointer. The glyph itself must not move either, which is
    /// the third assertion: the strokes are in the same box in both states.
    #[test]
    fn the_close_button_lights_up_under_the_pointer() {
        let (resting, none) = new_note_close_paint(None);
        assert!(
            none.is_none(),
            "the `✕` is washed grey with the pointer nowhere near it: {none:?}"
        );

        let (hovered, highlight) = new_note_close_paint(Some(resting.center()));
        let highlight = highlight.expect("the `✕` painted no highlight under the pointer");
        assert_eq!(
            resting, hovered,
            "the `✕` glyph moved or resized when the pointer arrived: {resting:?} \
             against {hovered:?}"
        );
        assert!(
            highlight.contains_rect(hovered),
            "the highlight at {highlight:?} does not sit behind the glyph at \
             {hovered:?}"
        );
    }

    /// …and the wash is the area that answers the click, corner for corner: a
    /// press just inside each corner of it closes the dialog, one just outside
    /// does not.
    #[test]
    fn the_close_buttons_highlight_is_its_own_hit_area() {
        let (cross, _) = new_note_close_paint(None);
        let (_, highlight) = new_note_close_paint(Some(cross.center()));
        let highlight = highlight.expect("the `✕` painted no highlight under the pointer");
        assert!((highlight.center() - cross.center()).length() < 0.01);
        let closes = |at: egui::Pos2| {
            let mut frames = vec![vec![], vec![], vec![egui::Event::PointerMoved(at)]];
            frames.extend(click_events(at));
            frames.push(vec![]);
            let (outcome, _, _) = drive_new_note("", frames);
            outcome == Some(NewNoteOutcome::Cancel)
        };
        // egui gives a press up to a few pixels outside a small control to the
        // nearest one, so "outside" is past that reach.
        for (inside, outside) in [
            (
                highlight.shrink(1.0).left_top(),
                highlight.expand(12.0).left_top(),
            ),
            (
                highlight.shrink(1.0).right_bottom(),
                highlight.expand(12.0).right_bottom(),
            ),
        ] {
            assert!(closes(inside), "{inside:?} in {highlight:?} did not close");
            assert!(!closes(outside), "{outside:?} beside {highlight:?} closed");
        }
    }

    /// The `✕` stands to the left of the title in every small dialog, on its
    /// line, and the two do not touch (owner's decision, 2026-12-22) — in every
    /// language. The windows of `ui::window` have the same test there.
    #[test]
    fn the_cross_is_left_of_the_title_in_the_small_dialogs() {
        type Dialog = (&'static str, fn(&egui::Context));
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let dialogs: [Dialog; 2] = [
                (t().new_note_title, |ctx| {
                    let _ = show_new_note_dialog(ctx, &mut String::new(), &mut String::new());
                }),
                (t().delete_title, |ctx| {
                    let _ = show_delete_confirm(ctx);
                }),
            ];
            for (title, show) in dialogs {
                let ctx = ctx();
                let mut show = show;
                let _ = run(&ctx, Vec::new(), &mut show);
                let out = run(&ctx, Vec::new(), &mut show);
                let window = crate::app::window_rect(&ctx, title).expect("not laid out");
                let cross = title_bar_cross(&out.shapes, window).expect("no `✕`");
                let text = at(&out, title).expect("no title");
                assert!(
                    cross.right() < text.left(),
                    "{lang:?} {title}: {cross:?} {text:?}"
                );
                assert!(
                    text.left() - cross.right() < 16.0,
                    "{lang:?} {title}: far apart"
                );
                assert!(
                    (cross.center().y - text.center().y).abs() <= 1.5,
                    "{lang:?} {title}: not on one line: {cross:?} {text:?}"
                );
                assert!(window.contains_rect(text), "{lang:?} {title}: cut off");
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// Drives one dialog to its title-bar `\u{2715}` and reports what it
    /// returned, after the settling frames a new window needs.
    ///
    /// Generic over the outcome, because the dialogs that carry a
    /// `\u{2715}` answer with four different types.
    fn click_cross<T>(title: &str, mut show: impl FnMut(&egui::Context) -> Option<T>) -> Option<T> {
        let ctx = ctx();

        let run = |events: Vec<egui::Event>,
                   show: &mut dyn FnMut(&egui::Context) -> Option<T>|
         -> (Option<T>, Vec<egui::epaint::ClippedShape>) {
            let input = egui::RawInput {
                screen_rect: Some(WINDOW),
                events,
                ..Default::default()
            };
            let mut result = None;
            let out = crate::app::settled(ctx.run_ui(input, |ui| {
                ui.ctx().set_visuals(theme::build_visuals());
                result = show(ui.ctx());
            }));
            (result, out.shapes)
        };

        let _ = run(Vec::new(), &mut show);
        let _ = run(Vec::new(), &mut show);
        let (_, shapes) = run(Vec::new(), &mut show);
        let window = crate::app::window_rect(&ctx, title)
            .unwrap_or_else(|| panic!("the {title} window was never laid out"));
        let cross = title_bar_cross(&shapes, window)
            .unwrap_or_else(|| panic!("{title} painted no title-bar `\u{2715}`"));
        let pos = cross.center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = run(
            vec![egui::Event::PointerMoved(pos), button(true)],
            &mut show,
        );
        run(vec![button(false)], &mut show).0
    }

    /// `BUG-10`: [Permanently Wipe] cannot be pressed until the arming delay
    /// has passed — so the second click of a double-click on [Wipe Forever],
    /// which lands where this button is drawn, wipes nothing — and can be once
    /// it has.
    #[test]
    fn the_final_wipe_button_ignores_clicks_until_it_is_armed() {
        let click_on_the_button = |armed_in: std::time::Duration| {
            let ctx = ctx();
            let mut result = None;
            let mut show = |ctx: &egui::Context| {
                if let Some(r) = show_wipe_final_confirm_dialog(ctx, AREA, true, armed_in) {
                    result = Some(r);
                }
            };
            let _ = run(&ctx, Vec::new(), &mut show);
            let out = run(&ctx, Vec::new(), &mut show);
            let button = at(&out, crate::i18n::t().wipe_permanently)
                .expect("the final confirmation painted no wipe button");
            let [press, release] = click_events(button.center());
            let _ = run(&ctx, press, &mut show);
            let _ = run(&ctx, release, &mut show);
            result
        };
        assert!(
            click_on_the_button(WIPE_FINAL_ARM_DELAY).is_none(),
            "a click before the arming delay reached the wipe"
        );
        assert!(
            matches!(click_on_the_button(std::time::Duration::ZERO), Some(Ok(()))),
            "an armed button did not answer its click"
        );
        assert!(
            WIPE_FINAL_ARM_DELAY >= std::time::Duration::from_millis(500),
            "the delay is shorter than Windows' default double-click time"
        );
    }

    /// Presses Escape on one dialog and reports what it returned.
    fn press_escape<T>(mut show: impl FnMut(&egui::Context) -> Option<T>) -> Option<T> {
        let ctx = ctx();
        let mut result = None;
        for events in [
            Vec::new(),
            Vec::new(),
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
        ] {
            let input = egui::RawInput {
                screen_rect: Some(WINDOW),
                events,
                ..Default::default()
            };
            let _ = crate::app::settled(ctx.run_ui(input, |ui| {
                ui.ctx().set_visuals(theme::build_visuals());
                result = show(ui.ctx());
            }));
        }
        result
    }

    /// Every dialog's `\u{2715}` answers exactly what its Escape answers.
    ///
    /// This is the whole of what the `\u{2715}` is allowed to mean. The caller's
    /// abandon arm is where a flow's password and recovery-code buffers are
    /// zeroized, so a `\u{2715}` that reported something else — or nothing —
    /// would leave a master password, a backup password or half a recovery code
    /// sitting in `App` until something else happened to clear it. Asserting
    /// the two against each other, rather than each against a literal, is what
    /// makes that hold for a dialog whose "no" changes later.
    #[test]
    fn every_crosss_answer_is_its_escapes_answer() {
        macro_rules! same {
            ($title:expr, $show:expr) => {{
                let by_cross = click_cross($title, $show);
                let by_escape = press_escape($show);
                assert!(
                    by_cross.is_some(),
                    "{}: the `\u{2715}` reported nothing",
                    $title
                );
                assert_eq!(
                    format!("{:?}", by_cross),
                    format!("{:?}", by_escape),
                    "{}: the `\u{2715}` and Escape do not agree",
                    $title
                );
            }};
        }

        // `Confirmation` — the delete-note dialog — is deliberately not in
        // this list: it binds no Escape today and this change did not bind one,
        // so there is nothing for its `\u{2715}` to agree with. What its
        // `\u{2715}` must do is answer the dialog's own "no", which is what
        // `the_delete_confirmations_cross_is_its_no` says.
        same!("New note", |ctx| {
            let mut t = String::new();
            show_new_note_dialog(ctx, &mut t, &mut String::new())
        });
        same!(crate::i18n::t().wipe_title, |ctx| {
            let mut input = String::new();
            show_wipe_confirm_dialog(ctx, AREA, &mut input, true)
        });
        same!(crate::i18n::t().wipe_final_title, |ctx| {
            show_wipe_final_confirm_dialog(ctx, AREA, true, std::time::Duration::ZERO)
        });
        same!(crate::i18n::t().backup_password_title, |ctx| {
            let (mut a, mut b, mut e) = (String::new(), String::new(), String::new());
            show_backup_password_dialog(ctx, AREA, &mut a, &mut b, &mut e, None, true)
        });
        same!(crate::i18n::t().change_password_title, |ctx| {
            let (mut a, mut b, mut c) = (String::new(), String::new(), String::new());
            show_change_password_dialog(ctx, AREA, &mut a, &mut b, &mut c, None, None, true)
        });
        same!(crate::i18n::t().enable_tpm_title, |ctx| {
            let mut p = String::new();
            show_enable_tpm_dialog(ctx, AREA, &mut 0, &mut p, None, None, true)
        });
        same!(crate::i18n::t().disable_tpm_title, |ctx| {
            let mut p = String::new();
            show_disable_tpm_dialog(ctx, AREA, &mut 1, &mut p, None, None, true)
        });
        same!(crate::i18n::t().tag_names_title, |ctx| {
            let mut names: [String; crate::notes::model::SECTION_COUNT] = Default::default();
            show_section_names_dialog(ctx, AREA, &mut names, "", true)
        });
        same!(crate::i18n::t().safety_copy_title, |ctx| {
            show_restore_safety_copy_dialog(ctx, AREA, "C:\\vault-safety-1.agamemlock")
        });
    }

    /// The delete-note confirmation's `\u{2715}` is its "no".
    ///
    /// Its own test rather than a line in the one above, because this dialog
    /// binds no Escape key — it did not before this change and does not now —
    /// so its `\u{2715}` has nothing to be compared against but the outcome the
    /// [Cancel] button it replaced produced.
    #[test]
    fn the_delete_confirmations_cross_is_its_no() {
        assert_eq!(
            click_cross("Confirmation", show_delete_confirm),
            Some(false),
            "the delete confirmation's `\u{2715}` does not answer `no`"
        );
    }

    /// …and none of them answers at all while a job is running.
    ///
    /// The `\u{2715}` sits in the title bar, outside the body the window
    /// disables while its job runs, so it is `window::show` that refuses it —
    /// and records the refusal for the status-bar hint (decision 33). An
    /// Argon2id run cannot be cancelled once the charge has been taken.
    #[test]
    fn no_crosss_answer_survives_a_running_job() {
        const BUSY: Busy = Some(crate::jobs::Kind::Backup);

        assert!(click_cross("Back up vault", |ctx| {
            let (mut a, mut b, mut e) = (String::new(), String::new(), String::new());
            show_backup_password_dialog(ctx, AREA, &mut a, &mut b, &mut e, BUSY, true)
        })
        .is_none());
        assert!(click_cross("Change Master Password", |ctx| {
            let (mut a, mut b, mut c) = (String::new(), String::new(), String::new());
            show_change_password_dialog(ctx, AREA, &mut a, &mut b, &mut c, None, BUSY, true)
        })
        .is_none());
        assert!(click_cross("Enable TPM Protection", |ctx| {
            let mut p = String::new();
            show_enable_tpm_dialog(ctx, AREA, &mut 2, &mut p, None, BUSY, true)
        })
        .is_none());
        assert!(click_cross("Disable TPM Protection", |ctx| {
            let mut p = String::new();
            show_disable_tpm_dialog(ctx, AREA, &mut 1, &mut p, None, BUSY, true)
        })
        .is_none());
        assert!(click_cross("Restoring vault", |ctx| {
            let (mut a, mut c) = (String::new(), String::new());
            let view = RestorePasswordView {
                vault_name: "v",
                file_date: "d",
                needs_recovery_code: false,
                error: "",
                delay_remaining: None,
                failed_attempts: 0,
                busy: BUSY,
                from_settings: true,
                placement: AREA,
            };
            show_restore_password_dialog(ctx, &view, &mut a, &mut c)
        })
        .is_none());
        assert!(click_cross("Set new vault password", |ctx| {
            let (mut a, mut b, mut e) = (String::new(), String::new(), String::new());
            let mut understood = false;
            show_restore_new_password_dialog(
                ctx,
                AREA,
                "v",
                &mut a,
                &mut b,
                &mut e,
                &mut understood,
                BUSY,
                true,
            )
        })
        .is_none());
    }

    /// `\u{2190} Back` on step 1 — and in a single-step dialog — is drawn
    /// exactly when the flow was opened from Settings (decision 8):
    /// Backup is also `Ctrl+Shift+B` and Restore also `Ctrl+Shift+R` and the
    /// unlock screen, where there is no panel to go back to. Import is never
    /// opened from the panel and never has one.
    #[test]
    fn back_is_drawn_only_for_a_flow_opened_from_the_panel() {
        for from_settings in [true, false] {
            let (painted, _, _) = dialog_frame(crate::i18n::t().backup_password_title, |ctx| {
                let (mut a, mut b, mut e) = (String::new(), String::new(), String::new());
                let _ = show_backup_password_dialog(
                    ctx,
                    AREA,
                    &mut a,
                    &mut b,
                    &mut e,
                    None,
                    from_settings,
                );
            });
            assert_eq!(
                painted.iter().any(|t| t == crate::i18n::t().back_label),
                from_settings
            );
            let (painted, _, _) = dialog_frame(crate::i18n::t().restore_password_title, |ctx| {
                let (mut a, mut c) = (String::new(), String::new());
                let view = RestorePasswordView {
                    vault_name: "v",
                    file_date: "d",
                    needs_recovery_code: false,
                    error: "",
                    delay_remaining: None,
                    failed_attempts: 0,
                    busy: None,
                    from_settings,
                    placement: AREA,
                };
                let _ = show_restore_password_dialog(ctx, &view, &mut a, &mut c);
            });
            assert_eq!(
                painted.iter().any(|t| t == crate::i18n::t().back_label),
                from_settings
            );
        }
    }

    // ── Equal fields (1.8) ───────────────────────────────────────────────────

    /// The field boxes a window painted, top to bottom: each `TextEdit`'s
    /// background, and the eye toggle beside it if it has one, as one span
    /// `(left, right)` of the box and, separately, the right edge of the box
    /// or its toggle, whichever is further right.
    fn field_spans(title: &str, show: impl FnMut(&egui::Context)) -> Vec<(f32, f32, f32)> {
        let ctx = ctx();
        let mut show = show;
        let mut out = run(&ctx, Vec::new(), &mut show);
        for _ in 0..3 {
            out = run(&ctx, Vec::new(), &mut show);
        }
        let window = crate::app::window_rect(&ctx, title).expect("laid out");
        let boxes: Vec<egui::Rect> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Rect(r)
                    if window.contains_rect(r.rect)
                        && r.fill == theme::WINDOW_FIELD_BG
                        && r.rect.width() > 100.0
                        && (14.0..40.0).contains(&r.rect.height()) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        let eyes: Vec<egui::Rect> = texts(&out)
            .into_iter()
            .filter(|(t, _)| t == "\u{1F441}")
            .map(|(_, r)| r)
            .collect();
        let mut spans: Vec<(f32, f32, f32)> = boxes
            .iter()
            .map(|b| {
                let outer = eyes
                    .iter()
                    .filter(|e| (e.center().y - b.center().y).abs() < b.height() / 2.0)
                    // The toggle's button, [`EYE_W`] wide, centred on its glyph.
                    .map(|e| e.center().x + EYE_W / 2.0)
                    .fold(b.right(), f32::max);
                (b.top(), b.left(), outer)
            })
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        spans
    }

    /// Every password form's fields share one left edge and one right edge —
    /// the eye toggle included — so they come out one width (1.8): Change
    /// Master Password's three, Back up vault's two, Set new vault password's
    /// two, and Restore's password and recovery code.
    #[test]
    fn the_fields_of_each_password_form_are_one_width() {
        let check = |title: &str, expected: usize, spans: Vec<(f32, f32, f32)>| {
            assert_eq!(spans.len(), expected, "{title}: {spans:?}");
            let (_, left, right) = spans[0];
            for (top, l, r) in &spans {
                assert!(
                    (l - left).abs() < 0.5,
                    "{title}: the field at y={top} starts at {l}, not {left}"
                );
                assert!(
                    (r - right).abs() < 0.5,
                    "{title}: the field at y={top} ends at {r}, not {right}"
                );
            }
        };
        let (mut a, mut b, mut c) = (String::new(), String::new(), String::new());
        check(
            crate::i18n::t().change_password_title,
            3,
            field_spans(crate::i18n::t().change_password_title, |ctx| {
                let _ = show_change_password_dialog(
                    ctx, AREA, &mut a, &mut b, &mut c, None, None, true,
                );
            }),
        );
        let (mut a, mut b, mut e) = (String::new(), String::new(), String::new());
        check(
            crate::i18n::t().backup_password_title,
            2,
            field_spans(crate::i18n::t().backup_password_title, |ctx| {
                let _ = show_backup_password_dialog(ctx, AREA, &mut a, &mut b, &mut e, None, true);
            }),
        );
        let (mut a, mut b, mut e) = (String::new(), String::new(), String::new());
        check(
            crate::i18n::t().restore_new_password_title,
            2,
            field_spans(crate::i18n::t().restore_new_password_title, |ctx| {
                let mut understood = false;
                let _ = show_restore_new_password_dialog(
                    ctx,
                    AREA,
                    "my-vault",
                    &mut a,
                    &mut b,
                    &mut e,
                    &mut understood,
                    None,
                    true,
                );
            }),
        );
        let (mut pw, mut code) = (String::new(), String::new());
        check(
            crate::i18n::t().restore_password_title,
            2,
            field_spans(crate::i18n::t().restore_password_title, |ctx| {
                let view = RestorePasswordView {
                    vault_name: "my-vault",
                    file_date: "",
                    needs_recovery_code: true,
                    error: "",
                    delay_remaining: None,
                    failed_attempts: 0,
                    busy: None,
                    from_settings: true,
                    placement: AREA,
                };
                let _ = show_restore_password_dialog(ctx, &view, &mut pw, &mut code);
            }),
        );
    }

    /// Every caption fits the cell the fields line up behind, so no caption
    /// pushes its field off the shared left edge.
    #[test]
    fn every_field_caption_fits_its_cell() {
        let ctx = ctx();
        let _ = run(&ctx, Vec::new(), |ctx| {
            let _ = ctx;
        });
        let fonts_ctx = ctx.clone();
        for caption in [
            "Current password:",
            "New password:",
            "Confirm new password:",
            "Backup password:",
            "Confirm password:",
            "Recovery code:",
        ] {
            let w = fonts_ctx.fonts_mut(|f| {
                f.layout_no_wrap(
                    caption.to_owned(),
                    egui::FontId::proportional(window::BODY_FONT),
                    TEXT,
                )
                .size()
                .x
            });
            assert!(
                w <= PW_CAPTION_W,
                "{caption:?} is {w} px, the cell {PW_CAPTION_W}"
            );
        }
    }

    // ── The lockout warning in the restore dialog ────────────────────────────

    /// What the restore-password window paints with `failed_attempts` charged.
    fn restore_dialog_warning(failed_attempts: u32) -> Option<String> {
        let mut pw = String::new();
        let mut code = String::new();
        let (painted, _, _) = dialog_frame(crate::i18n::t().restore_password_title, |ctx| {
            let view = RestorePasswordView {
                vault_name: "my-vault",
                file_date: "2025-06-30 23:59 UTC",
                needs_recovery_code: false,
                error: "",
                delay_remaining: None,
                failed_attempts,
                busy: None,
                from_settings: true,
                placement: AREA,
            };
            let _ = show_restore_password_dialog(ctx, &view, &mut pw, &mut code);
        });
        painted
            .into_iter()
            .find(|t| t.contains("before 8-hour lockout"))
    }

    /// Restore charges the same counter the lock screen does, and says so on the
    /// last two cheap attempts — the same bands as
    /// `the_lockout_warning_appears_only_for_the_last_two_cheap_attempts`,
    /// measured on what the window paints.
    #[test]
    fn the_restore_dialog_warns_on_the_last_two_cheap_attempts() {
        for n in [0, 1, 4, 10, 13, 16, 17, 100] {
            assert_eq!(restore_dialog_warning(n), None, "failure {n} warned");
        }
        assert_eq!(
            restore_dialog_warning(14).as_deref(),
            Some("2 attempts remaining before 8-hour lockout.")
        );
        assert_eq!(
            restore_dialog_warning(15).as_deref(),
            Some("1 attempt remaining before 8-hour lockout.")
        );
    }

    /// While the attempt delay runs, the restore window's button shows the
    /// countdown and takes neither a click nor Enter.
    #[test]
    fn the_restore_forward_button_waits_out_the_delay() {
        let ctx = ctx();
        let mut pw = FILLED_PW.to_owned();
        let mut code = String::new();
        let mut result = None;
        let mut show = |ctx: &egui::Context| {
            let view = RestorePasswordView {
                vault_name: "v",
                file_date: "",
                needs_recovery_code: true,
                error: "",
                delay_remaining: Some(30),
                failed_attempts: 5,
                busy: None,
                from_settings: false,
                placement: AREA,
            };
            result = show_restore_password_dialog(ctx, &view, &mut pw, &mut code);
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let wait = at(&out, &wait_label(30)).expect("the countdown is not on the button");
        let [press, release] = click_events(wait.center());
        let _ = run(&ctx, press, &mut show);
        let _ = run(&ctx, release, &mut show);
        let _ = run(&ctx, vec![key(egui::Key::Enter)], &mut show);
        assert!(result.is_none(), "the delay let a guess through");
    }

    // ── The post-restore Safety copy notice ─────────────────────────────────

    /// A packaged build's safety copy: the longest realistic path the notice
    /// has to show.
    const MSIX_SAFETY_PATH: &str = r"C:\Users\somebody\AppData\Local\Packages\AgamemLock_8wekyb3d8bbwe\LocalState\vault-safety-20261202-101010.agamemlock";

    /// Drives the Safety copy notice: what it painted and what it answered.
    fn safety(
        path: &str,
        events: Vec<egui::Event>,
    ) -> (Vec<String>, Option<SafetyCopyAction>, String) {
        let ctx = ctx();
        let mut action = None;
        let mut show = |ctx: &egui::Context| {
            action = show_restore_safety_copy_dialog(ctx, AREA, path);
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        let painted: Vec<String> = texts(&out).into_iter().map(|(t, _)| t).collect();
        let mut copied = String::new();
        if events.is_empty() {
            return (painted, action, copied);
        }
        if let [egui::Event::Text(needle)] = events.as_slice() {
            let pos = at(&out, needle).unwrap().center();
            let [press, release] = click_events(pos);
            let _ = run(&ctx, press, &mut show);
            let out = run(&ctx, release, &mut show);
            copied = crate::app::copied_text_of(&out.platform_output);
        } else {
            let _ = run(&ctx, events, &mut show);
        }
        (painted, action, copied)
    }

    /// The notice shows the path, says what the file is and how to open one,
    /// offers both choices, and fits.
    #[test]
    fn the_safety_copy_dialog_says_how_to_open_one_and_fits() {
        assert_fits_with(
            crate::i18n::t().safety_copy_title,
            &[
                "The vault you replaced was kept here:",
                crate::i18n::t().copy_path_label,
                "vault-safety-20261202-101010.agamemlock",
                "complete encrypted vault",
                "Restore from Backup and pick this file",
                "Delete",
                "Keep",
            ],
            |ctx| {
                let _ = show_restore_safety_copy_dialog(ctx, AREA, MSIX_SAFETY_PATH);
            },
        );
    }

    /// Escape and the `✕` keep the copy: the one key people press to make a
    /// window go away is not consent to destroy a vault.
    #[test]
    fn escape_keeps_the_safety_copy() {
        let (_, action, _) = safety(MSIX_SAFETY_PATH, vec![key(egui::Key::Escape)]);
        assert_eq!(action, Some(SafetyCopyAction::Keep));
    }

    /// [Copy path] copies the whole path, through egui's copy channel — which
    /// is what arms the 30-second clipboard auto-clear — and leaves the notice
    /// open.
    #[test]
    fn copy_path_copies_the_whole_safety_path() {
        let long = format!(
            r"C:\{}\vault-safety-20261202-101010.agamemlock",
            "x".repeat(300)
        );
        let (_, action, copied) = safety(
            &long,
            vec![egui::Event::Text(
                crate::i18n::t().copy_path_label.to_owned(),
            )],
        );
        assert_eq!(copied, long, "the copy is not the whole path");
        assert_eq!(action, Some(SafetyCopyAction::CopiedPath));
    }

    /// The path wraps inside the notice — no scroll area — and one longer than
    /// [`SAFETY_PATH_ROWS`] rows can show is shortened in the middle for
    /// display, keeping where it starts and which file it is. The measured
    /// limit is printed, and pinned so that a change to it is seen.
    #[test]
    fn the_safety_copy_path_wraps_and_is_elided_beyond_its_rows() {
        // The longest realistic path wraps and is shown whole.
        let (painted, _, _) = safety(MSIX_SAFETY_PATH, Vec::new());
        assert!(
            painted.iter().any(|t| t == MSIX_SAFETY_PATH),
            "a packaged build's path is not shown whole: {painted:?}"
        );
        // The limit, measured.
        let ctx = ctx();
        let mut limit = 0;
        let _ = run(&ctx, Vec::new(), |ctx| {
            let body = window::layout(
                window::outer_rect(ctx, AREA),
                window::Nav::Sub {
                    back: false,
                    step: None,
                },
                false,
                true,
            )
            .body;
            egui::Area::new(egui::Id::new("measure")).show(ctx, |ui| {
                window::install_type_scale(ui);
                limit = fit_path(ui, &"a".repeat(1000), body.width(), SAFETY_PATH_ROWS)
                    .chars()
                    .count();
            });
        });
        println!("Safety copy path limit: {limit} characters in {SAFETY_PATH_ROWS} rows");
        assert!(
            limit >= MSIX_SAFETY_PATH.chars().count(),
            "the limit ({limit}) is shorter than a packaged build's path"
        );
        // Beyond it: the middle goes, the two ends stay.
        let long = format!(r"C:\Users\{}\vault-safety-1.agamemlock", "y".repeat(400));
        let (painted, _, _) = safety(&long, Vec::new());
        let shown = painted
            .iter()
            .find(|t| t.contains('\u{2026}'))
            .expect("an over-long path is not shortened");
        assert!(shown.starts_with(r"C:\Users\"), "{shown}");
        assert!(shown.ends_with("vault-safety-1.agamemlock"), "{shown}");
        assert!(shown.chars().count() <= limit, "{shown}");
    }

    /// The middle-elision itself.
    #[test]
    fn elide_middle_keeps_both_ends() {
        assert_eq!(elide_middle("abcdef", 10), "abcdef");
        assert_eq!(elide_middle("abcdefghij", 5), "ab\u{2026}ij");
        assert_eq!(elide_middle("abcdefghij", 6).chars().count(), 6);
    }

    // ── One screen: the button, Back, ✕, Escape, Enter ──────────────────────

    /// Drives Change Master Password with `events`, returning the action, the
    /// three buffers and what the last frame painted.
    fn drive_change(
        bufs: [&str; 3],
        events: &[Vec<egui::Event>],
        busy: Busy,
        from_settings: bool,
    ) -> (Option<SubDialogAction>, [String; 3], Vec<String>) {
        let ctx = ctx();
        let [mut cur, mut new, mut confirm] = bufs.map(str::to_owned);
        let mut action = None;
        let mut painted = Vec::new();
        let show =
            |ctx: &egui::Context, cur: &mut String, new: &mut String, confirm: &mut String| {
                show_change_password_dialog(ctx, AREA, cur, new, confirm, None, busy, from_settings)
            };
        // Two frames to settle: a new `Area` spends its first one sizing
        // itself, and takes no input until the next.
        for _ in 0..2 {
            let _ = run(&ctx, Vec::new(), |ctx| {
                let _ = show(ctx, &mut cur, &mut new, &mut confirm);
            });
        }
        for events in events {
            let out = run(&ctx, events.clone(), |ctx| {
                if let Some(a) = show(ctx, &mut cur, &mut new, &mut confirm) {
                    action = Some(a);
                }
            });
            painted = texts(&out).into_iter().map(|(t, _)| t).collect();
        }
        (action, [cur, new, confirm], painted)
    }

    /// Where `needle` is on Change Master Password.
    fn change_pos(needle: &str, from_settings: bool) -> egui::Pos2 {
        let ctx = ctx();
        let (mut a, mut b, mut c) = (FILLED_PW.to_owned(), FILLED_PW.to_owned(), String::new());
        let mut show = |ctx: &egui::Context| {
            let _ = show_change_password_dialog(
                ctx,
                AREA,
                &mut a,
                &mut b,
                &mut c,
                None,
                None,
                from_settings,
            );
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let out = run(&ctx, Vec::new(), &mut show);
        at(&out, needle)
            .unwrap_or_else(|| panic!("{needle:?} is not on the screen"))
            .center()
    }

    /// The one button is enabled only when the current password is filled in,
    /// the new one meets every rule and the confirmation is filled in, and
    /// Enter presses it then and only then; a new password equal to the
    /// current one is its own outcome (D6).
    #[test]
    fn change_submits_only_on_valid_input() {
        let enter = || vec![vec![key(egui::Key::Enter)]];
        for (label, bufs) in [
            ("nothing", ["", "", ""]),
            ("no current", ["", "Another-Horse-7", "Another-Horse-7"]),
            ("a weak new", [FILLED_PW, "weak", "weak"]),
            ("no confirmation", [FILLED_PW, "Another-Horse-7", ""]),
        ] {
            let (action, _, _) = drive_change(bufs, &enter(), None, true);
            assert_eq!(action, None, "{label} was submitted");
        }
        let (action, _, _) = drive_change(
            [FILLED_PW, "Another-Horse-7", "Another-Horse-7"],
            &enter(),
            None,
            true,
        );
        assert_eq!(action, Some(SubDialogAction::Submit));
        let (action, _, _) = drive_change([FILLED_PW, FILLED_PW, FILLED_PW], &enter(), None, true);
        assert_eq!(action, Some(SubDialogAction::SameAsCurrent));
        // …and the same by click.
        let button = change_pos("Change Password", true);
        let (action, _, _) = drive_change(
            [FILLED_PW, "Another-Horse-7", "Another-Horse-7"],
            &click_events(button),
            None,
            true,
        );
        assert_eq!(action, Some(SubDialogAction::Submit));
    }

    /// `← Back` leaves for Settings, and is drawn only for a flow opened from
    /// Settings (decision 8).
    #[test]
    fn back_leaves_for_settings() {
        let back = change_pos(crate::i18n::t().back_label, true);
        let (action, _, _) = drive_change(
            [FILLED_PW, "Another-Horse-7", ""],
            &click_events(back),
            None,
            true,
        );
        assert_eq!(action, Some(SubDialogAction::Back));
        let (_, _, from_shortcut) = drive_change(["", "", ""], &[Vec::new()], None, false);
        assert!(!from_shortcut
            .iter()
            .any(|t| t == crate::i18n::t().back_label));
        assert!(!from_shortcut.iter().any(|t| t.starts_with("Step ")));
    }

    /// `✕` and Escape cancel the flow (decision 10).
    #[test]
    fn cross_and_escape_cancel() {
        let (action, _, _) = drive_change(
            [FILLED_PW, FILLED_PW, ""],
            &[vec![key(egui::Key::Escape)]],
            None,
            true,
        );
        assert_eq!(action, Some(SubDialogAction::Cancel));
    }

    /// While the job runs nothing closes the window — not `✕`, not Escape, not
    /// Back — and the refusal is recorded for the status-bar hint (decision 33).
    #[test]
    fn nothing_closes_a_busy_window_and_the_refusal_is_reported() {
        let ctx = ctx();
        let (mut a, mut b, mut c) = (String::new(), String::new(), String::new());
        let mut action = None;
        let busy = Some(crate::jobs::Kind::ChangePassword);
        let mut show = |ctx: &egui::Context| {
            action =
                show_change_password_dialog(ctx, AREA, &mut a, &mut b, &mut c, None, busy, true);
        };
        let _ = run(&ctx, Vec::new(), &mut show);
        let _ = run(&ctx, vec![key(egui::Key::Escape)], &mut show);
        assert_eq!(action, None, "Escape acted while busy");
        assert_eq!(
            window::take_refusal(&ctx),
            busy,
            "the refusal was not recorded"
        );
        assert_eq!(
            window::take_refusal(&ctx),
            None,
            "the refusal is reported twice"
        );
    }

    // ── Hint (placeholder) text ───────────────────────────────────────────────

    /// Lays out one `TextEdit` holding `buf` with a hint, and returns every
    /// text shape it painted as `(text, fallback colour)` — the fallback is
    /// what `painter.galley` substitutes for the galley's placeholder colour,
    /// i.e. the colour the caller asked for.
    fn hint_field_shapes(buf: &str) -> Vec<(String, Color32)> {
        const HINT: &str = "Type here\u{2026}";
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        ctx.set_visuals(theme::build_visuals());
        let mut owned = buf.to_owned();
        let out = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                text_edit_with_hint(
                    ui,
                    egui::TextEdit::singleline(&mut owned)
                        .hint_text(HINT)
                        .desired_width(200.0),
                );
            });
        }));
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    Some((t.galley.text().to_owned(), t.fallback_color))
                }
                _ => None,
            })
            .collect()
    }

    /// A placeholder is a watermark: light grey, clearly not content.
    ///
    /// BUG FIX: egui paints hint text in `Visuals::weak_text_color()`, which
    /// with this palette's near-black body text is `#828282` — close enough to
    /// real input that "Contact name…", "agamem1…" and "Master password…" read
    /// as values the application had already filled in.
    #[test]
    fn hint_text_is_painted_in_the_watermark_grey() {
        let painted = hint_field_shapes("");
        let (_, color) = painted
            .iter()
            .find(|(text, _)| text.starts_with("Type here"))
            .expect("the empty field painted no hint");
        assert_eq!(*color, theme::HINT_TEXT);
    }

    /// …and the moment the field holds anything, the hint is gone and what is
    /// painted is ordinary input in the ordinary colour. The override that
    /// lightens the hint must not reach the text beside it.
    #[test]
    fn entered_text_keeps_the_body_colour_and_replaces_the_hint() {
        let painted = hint_field_shapes("secret");
        assert!(
            !painted
                .iter()
                .any(|(text, _)| text.starts_with("Type here")),
            "the hint is still painted over real input: {painted:?}"
        );
        let (_, color) = painted
            .iter()
            .find(|(text, _)| text == "secret")
            .expect("the field painted no text");
        assert_eq!(*color, theme::TEXT_PRIMARY);
    }

    // ── Undo history (`SEC-01`) ───────────────────────────────────────────────

    /// One frame of a lone [`password_field`] at `time`, with the keyboard focus
    /// on it and `events` delivered.
    fn password_field_frame(
        ctx: &egui::Context,
        buf: &mut String,
        time: f64,
        events: Vec<egui::Event>,
    ) {
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("undo_probe_pwd")));
        let input = egui::RawInput {
            time: Some(time),
            events,
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = password_field(ui, "undo_probe_pwd", buf, "", 200.0, true);
            });
        }));
    }

    /// `SEC-01`: a password box keeps no undo history, so Ctrl+Z can never put
    /// back a password that has been wiped from it.
    ///
    /// egui's `TextEdit` feeds every state of its buffer to an `Undoer` it keeps
    /// in the context's memory, and a state that has stood still for a second
    /// becomes an undo point. Before this test the master password typed on the
    /// lock screen therefore outlived the unlock that wiped the buffer, and
    /// outlived the next lock as well: clicking into the empty box on the lock
    /// screen and pressing Ctrl+Z restored it, masked, ready for Enter.
    #[test]
    fn a_password_box_cannot_undo_back_to_a_wiped_password() {
        use zeroize::Zeroize;
        let ctx = crate::app::test_context();
        let mut buf = String::new();

        // Typed, then left alone for longer than the undoer's one-second
        // `stable_time`, so a version of egui that kept a history would have
        // made the whole password an undo point.
        password_field_frame(
            &ctx,
            &mut buf,
            0.0,
            vec![egui::Event::Text("Secret-Passw0rd!".to_owned())],
        );
        assert_eq!(
            buf, "Secret-Passw0rd!",
            "the probe did not type into the box"
        );
        password_field_frame(&ctx, &mut buf, 2.0, Vec::new());
        password_field_frame(&ctx, &mut buf, 3.0, Vec::new());

        // What an unlock does to the buffer once the job has it.
        buf.zeroize();
        password_field_frame(&ctx, &mut buf, 3.5, Vec::new());

        password_field_frame(
            &ctx,
            &mut buf,
            3.7,
            vec![egui::Event::Key {
                key: egui::Key::Z,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
        );
        assert!(
            buf.is_empty(),
            "Ctrl+Z put a wiped password back into the box: {buf:?}"
        );
    }

    /// `SEC-04`: a box for a secret asks Windows for no input method, which would
    /// show, remember and perhaps send away what is typed in it. The restore window
    /// has both kinds, the password's, masked and with the eye held down, and the
    /// recovery code's. An ordinary box asks for one.
    #[test]
    fn a_box_for_a_secret_asks_for_no_input_method() {
        /// Whether that pass asked for an input method. Without the keyboard no
        /// box asks for one, so that has to be somewhere.
        fn asks(ctx: &egui::Context, out: &egui::FullOutput) -> bool {
            assert!(
                ctx.memory(egui::Memory::focused).is_some(),
                "no box has the keyboard"
            );
            out.platform_output.ime.is_some()
        }

        let context = ctx();
        let mut note = String::new();
        let mut ordinary = |ctx: &egui::Context| {
            egui::Area::new(egui::Id::new("ordinary")).show(ctx, |ui| {
                ui.text_edit_singleline(&mut note).request_focus();
            });
        };
        let _ = run(&context, Vec::new(), &mut ordinary);
        let out = run(&context, Vec::new(), &mut ordinary);
        assert!(asks(&context, &out), "an ordinary box asks for none");

        let context = ctx();
        let (mut pw, mut code) = (String::new(), String::new());
        let mut show = |ctx: &egui::Context| {
            let view = RestorePasswordView {
                vault_name: "v",
                file_date: "",
                needs_recovery_code: true,
                error: "",
                delay_remaining: None,
                failed_attempts: 0,
                busy: None,
                from_settings: false,
                placement: AREA,
            };
            let _ = show_restore_password_dialog(ctx, &view, &mut pw, &mut code);
        };
        let _ = run(&context, Vec::new(), &mut show);
        let out = run(&context, Vec::new(), &mut show);
        let hint = |hint: &str| at(&out, hint).expect("the box shows its hint").center();
        let boxes = [
            hint(crate::i18n::t().restore_code_hint),
            hint(crate::i18n::t().common_backup_password_hint),
        ];
        let eye = at(&out, "\u{1F441}").expect("the eye is there").center();
        for (what, pos) in ["the recovery code", "the password"].into_iter().zip(boxes) {
            let [press, release] = click_events(pos);
            let _ = run(&context, press, &mut show);
            let _ = run(&context, release, &mut show);
            let typed = run(
                &context,
                vec![egui::Event::Text("Abc-1".to_owned())],
                &mut show,
            );
            assert!(!asks(&context, &typed), "{what} asks for an input method");
        }
        let [hold, _] = click_events(eye);
        let _ = run(&context, hold, &mut show);
        let revealed = run(&context, Vec::new(), &mut show);
        assert!(
            at(&revealed, "Abc-1").is_some_and(|text| text.center().y < boxes[0].y - 5.0),
            "the password is not shown: {:?}",
            texts(&revealed)
        );
        assert!(
            !asks(&context, &revealed),
            "the password in plain sight asks for an input method"
        );
        assert_eq!((pw.as_str(), code.as_str()), ("Abc-1", "Abc-1"));
    }

    /// The overrides are scoped to the widget: a label added after one is still
    /// laid out in the body colour.
    #[test]
    fn the_hint_override_does_not_leak_past_the_field() {
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        ctx.set_visuals(theme::build_visuals());
        let mut buf = String::new();
        let mut after: Option<Color32> = None;
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                text_edit_with_hint(ui, egui::TextEdit::singleline(&mut buf).hint_text("hint"));
                after = Some(ui.visuals().text_color());
            });
        }));
        assert_eq!(after, Some(theme::TEXT_PRIMARY));
    }
}
