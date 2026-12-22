//! Identity & contacts dialog, Secure Send dialog, and Secure Import Preview dialog.

use eframe::egui::{self, Align, Color32, Layout, RichText, Vec2};

use crate::app::{App, IdentityTab};
use crate::crypto::identity::MAX_PUBLIC_KEY_LEN;
use crate::i18n::{core_message, fill, t};
use crate::notes::model::{Contact, IdentityKeypair, MAX_CONTACTS, MAX_CONTACT_NAME_LEN};

use crate::ui::theme;

/// Fill of a primary dialog button.
const PRIMARY: Color32 = theme::TOPBAR_BG;
const TEXT: Color32 = theme::TEXT_PRIMARY;
const GRAY: Color32 = theme::TEXT_DIM;
/// A verified contact / signature.
const VERIFIED: Color32 = theme::SUCCESS;
/// An unverified contact, or a contact key in the old broken format.
const ATTENTION: Color32 = theme::WARNING;

/// Height cap for the scrolling body of Send Note, which is not one of the
/// in-scope windows and keeps its own layout.
const BODY_MAX_H: f32 = 275.0;
/// Height of one row of the contact list.
const CONTACT_ROW_H: f32 = 20.0;
/// How many contacts one page of the list shows: as many as fit the body of the
/// full-note-area window under its header with the page control below — 11
/// since the window took the whole note area (D1) — and one more would not
/// (`a_contact_page_fits_and_one_more_would_not`).
pub(crate) const CONTACTS_PER_PAGE: usize = 11;

/// Monospace size of the public-key box in the My Identity tab.
///
/// Small on purpose: an `agamem1` key is ~95 characters and all of them have to
/// be readable at once inside the box, which is [`KEY_BOX_W`] wide and not the
/// window.
const KEY_FONT: f32 = crate::ui::window::BODY_FONT;
/// Width of that box, leaving room for the Copy button beside it inside the
/// window's body. `a_public_key_fits_the_identity_key_box` measures the key
/// against this number, not against the window's.
const KEY_BOX_W: f32 = 320.0;
/// Rows it reserves. Two hold the key at [`KEY_FONT`]; the third is headroom so
/// no key can ever push the box into scrolling. The Add Contact tab's "Their
/// public key" box has the same width and rows (1.6).
const KEY_BOX_ROWS: usize = 3;

/// The key box's height rounded up to a whole pixel: [`KEY_BOX_ROWS`] rows of
/// the monospace face are not a whole number of pixels, and everything under
/// the box — the error line, [Add] and [Clear] — sat on a fraction of one, its
/// borders smeared (Part 1.3, deviation table). One more pixel at most.
fn key_box_min(ui: &egui::Ui) -> Vec2 {
    let row = ui.fonts_mut(|f| f.row_height(&egui::FontId::monospace(KEY_FONT)));
    #[allow(clippy::cast_precision_loss)] // three rows
    let rows = KEY_BOX_ROWS as f32;
    Vec2::new(0.0, (rows * row + 2.0 * TEXT_EDIT_MARGIN_Y).ceil())
}

/// The vertical margin egui's `TextEdit` puts above and below its text.
const TEXT_EDIT_MARGIN_Y: f32 = 2.0;

/// Font size of a tab selector's label: a tab label is a heading.
const TAB_FONT: f32 = crate::ui::window::HEADING_FONT;
/// Horizontal padding either side of a tab label.
const TAB_PAD_X: f32 = 10.0;
/// Height of a tab selector.
const TAB_H: f32 = 24.0;
/// Corner rounding of a tab selector.
const TAB_ROUNDING: f32 = 3.0;
/// Border weight of a tab that is not open, in points before it is rounded to
/// whole pixels. The open tab's border is one pixel heavier: see [`tab_border`].
const TAB_STROKE: f32 = 1.0;

/// The date and time format of a received note: ISO order, which reads the
/// same in every language the interface has.
const UTC_STAMP_FORMAT: &str = "%Y-%m-%d %H:%M UTC";

/// Default filename offered by the Secure Send save dialog.
///
/// SECURITY: fixed, and it says nothing about the note inside. It used to be
/// `<title>-agasec.agasec`, which wrote the note's title into the filesystem in
/// the clear — and from there into the mail attachment, the messenger preview
/// and every other place the file passes through, none of which the encryption
/// inside it reaches. The sender already sees which note they are encrypting:
/// the dialog says `Sending: "<title>"`.
pub(crate) const DEFAULT_EXCHANGE_FILE_NAME: &str = "agamemlock-exchange.agasec";

/// Longest contact name the add-contact field accepts, in characters.
///
/// Shorter than the model's [`MAX_CONTACT_NAME_LEN`], which is what a *stored*
/// contact may carry: names are typed into this window and listed in it, and the
/// limit is enforced silently as the user types rather than explained in the UI.
const ADD_CONTACT_NAME_MAX: usize = 20;

const _: () = {
    assert!(ADD_CONTACT_NAME_MAX <= MAX_CONTACT_NAME_LEN);
};

// ── Identity dialog ───────────────────────────────────────────────────────────

/// The Identity & Contacts window's tabs, in the order of its tab strip.
const TABS: [IdentityTab; 3] = [
    IdentityTab::MyIdentity,
    IdentityTab::Contacts,
    IdentityTab::AddContact,
];

/// Shows the Identity & Contacts dialog.
///
/// Returns `true` when the caller should close the dialog.
pub fn show_identity_dialog(ctx: &egui::Context, app: &mut App) -> bool {
    let mut close = false;

    // Ensure identity exists
    if app.vault.as_ref().is_none_or(|v| v.identity.is_none()) {
        // `M-18`: generated from the one fallible randomness source. On an
        // entropy failure the vault keeps no identity, the status line says
        // why, and the next opening of this window tries again.
        match IdentityKeypair::try_generate() {
            Ok(identity) => {
                if let Some(vault) = app.vault.as_mut() {
                    vault.identity = Some(identity);
                    // BUG FIX: the save result was discarded. A generated
                    // identity that never reached disk is gone at the next
                    // lock — so the user copies a public key, shares it, and
                    // the next session generates a *different* keypair,
                    // silently making every file sent to that key
                    // undecryptable.
                    if let Err(e) = persist_vault(app) {
                        app.set_status_for(
                            fill(t().id_identity_not_saved, &[("error", &core_message(&e))]),
                            crate::app::SECURITY_NOTICE_SECS,
                        );
                    }
                }
            }
            Err(e) => app.set_status_for(
                fill(t().id_identity_not_saved, &[("error", &e)]),
                crate::app::SECURITY_NOTICE_SECS,
            ),
        }
    }

    let contact_count = app.vault.as_ref().map_or(0, |v| v.contacts.len());
    let tab = IdentityTab::from_index(app.identity_dialog_tab);
    let pages = crate::ui::window::Pages {
        index: app.dialog_page,
        count: if tab == IdentityTab::Contacts {
            crate::ui::window::page_count(contact_count, CONTACTS_PER_PAGE)
        } else {
            1
        },
    };
    let placement = crate::ui::window::Placement::for_screen(app.screen);
    let labels = TABS.map(IdentityTab::label);
    // Adding a contact is its own tab rather than a form under the list: "the
    // place you add a contact" is a destination, not a mode of the place you
    // read them.
    let spec = crate::ui::window::Spec::top_level(t().identity_title, placement)
        .without_footer()
        .paged(pages)
        .tabbed(crate::ui::window::Tabs {
            labels: &labels,
            open: TABS.iter().position(|t| *t == tab).unwrap_or(0),
        });
    let shown = crate::ui::window::show_tabbed(ctx, &spec, |ui, _footer, drawn| {
        // The tab picked this pass, if any, is drawn in this same pass — never
        // an empty body (this used to `return` on a click).
        let picked = TABS[drawn];
        if picked != tab {
            app.identity_dialog_tab = picked.index();
            // Each tab opens on its first page (decision 25).
            app.dialog_page = 0;
            if picked == IdentityTab::AddContact {
                clear_add_contact_form(app);
            }
        }
        let index = if picked == tab { pages.index } else { 0 };
        match picked {
            IdentityTab::MyIdentity => show_my_identity_tab(ui, app),
            IdentityTab::Contacts => show_contacts_tab(ui, app, index),
            IdentityTab::AddContact => show_add_contact_tab(ui, app),
        }
    });
    if let Some(page) = shown.page {
        app.dialog_page = page;
    }
    close |= shown.close;
    close
}

/// One tab selector: a bordered button with no fill in either state.
///
/// `pub(crate)` so that any tabbed window shares it with Identity & Contacts:
/// one hand-drawn tab bar, one set of constants, one test
/// (`the_tab_selectors_are_bordered_and_never_filled`) covering it. A second
/// copy elsewhere would be free to drift into the gold-slab look this
/// one exists to avoid.
///
/// BUG FIX: these were `Ui::selectable_label`s, which paint the *selected* one
/// with `visuals.selection.bg_fill` — the palette's [`theme::SELECTION_BG`],
/// which is gold. A gold slab behind "Contacts" read as a highlighted or
/// erroneous field rather than as the open tab, and the accent is reserved for
/// text selection and the one hovered primary button.
///
/// Painted by hand rather than fed to `Button::stroke`, because the whole point
/// is that the border weight — not a fill — carries the state, and egui picks a
/// widget's stroke from its interaction state, not from a flag we hold. Returns
/// `true` when clicked.
pub(crate) fn tab_button(ui: &mut egui::Ui, label: &str, active: bool) -> bool {
    let font = egui::FontId::proportional(TAB_FONT);
    let text_w = ui
        .fonts_mut(|f| f.layout_no_wrap(label.to_owned(), font.clone(), TEXT))
        .size()
        .x;
    // A whole number of pixels wide, so every tab after the first starts on a
    // pixel rather than wherever the text before it ended (Part 1.3, deviation
    // table).
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new((text_w + TAB_PAD_X * 2.0).ceil(), TAB_H),
        egui::Sense::click(),
    );

    // No fill at any state — not selected, not hovered, not pressed. The border
    // does all the work: grey for a tab that can be opened, darker under the
    // pointer, darker and a pixel heavier for the one that is open.
    let stroke_color = if active || resp.hovered() {
        theme::TEXT_DIM
    } else {
        theme::BORDER
    };
    let painter = ui.painter();
    crate::ui::even_border(
        painter,
        rect,
        TAB_ROUNDING,
        tab_border(painter.pixels_per_point(), active),
        stroke_color,
    );
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        // Not `GRAY`: a heading the user reads to navigate is not a caption.
        // See [`theme::TAB_LABEL`], which is the one source for every tab
        // heading in the application.
        if active { TEXT } else { theme::TAB_LABEL },
    );

    resp.clicked()
}

/// The weight of a tab's border in points: [`TAB_STROKE`] in whole pixels, and
/// one pixel more for the open tab at every display scale.
fn tab_border(pixels_per_point: f32, active: bool) -> f32 {
    let resting = crate::ui::whole_pixels(TAB_STROKE, pixels_per_point);
    if active {
        resting + 1.0 / pixels_per_point
    } else {
        resting
    }
}

fn show_my_identity_tab(ui: &mut egui::Ui, app: &mut App) {
    let Some(vault) = app.vault.as_ref() else {
        return;
    };
    let Some(identity) = vault.identity.as_ref() else {
        return;
    };

    let pub_key_str = crate::crypto::identity::format_public_key(
        &identity.ed25519_public,
        &identity.x25519_public,
    );
    let fp =
        crate::crypto::identity::fingerprint(&identity.ed25519_public, &identity.x25519_public);

    ui.add_space(6.0);
    ui.label(
        RichText::new(t().id_public_key_label)
            .color(TEXT)
            .size(crate::ui::window::BODY_FONT),
    );
    ui.add_space(4.0);

    // BUG FIX: the key was shown in a single-line box 360 px wide. An
    // `agamem1` key is about 95 characters, so at any readable size most of it
    // was off the right-hand end of a box the user could not scroll — and the
    // one thing this tab exists to do is show the key. It now wraps across
    // three monospace rows, which fit it whole with room to spare, at a size
    // small enough that the whole string is on screen at once.
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::multiline(&mut pub_key_str.clone())
                .font(egui::FontId::monospace(KEY_FONT))
                .desired_width(KEY_BOX_W)
                .desired_rows(KEY_BOX_ROWS)
                .min_size(key_box_min(ui))
                .interactive(false),
        );
        if ui
            .add(crate::ui::window::action_button(
                t().recovery_code_copy_label,
                None,
            ))
            .clicked()
        {
            // SECURITY: egui's own copy channel — `Context::copy_text` is what
            // `PlatformOutput::copied_text` became in egui 0.29 — so `App::ui`
            // sees it and arms the 30-second clipboard auto-clear.
            ui.ctx().copy_text(pub_key_str.clone());
            app.set_status(t().id_public_key_copied);
        }
    });

    ui.add_space(6.0);
    ui.label(
        RichText::new(fill(t().fingerprint_line, &[("fp", &fp)]))
            .color(GRAY)
            .size(crate::ui::window::BODY_FONT),
    );
}

/// The Contacts tab: one page of the address book.
///
/// No scrolling: the list is shown `CONTACTS_PER_PAGE` at a time, with the
/// shared page control at the foot of the window, and opens on its first page.
/// The empty state is unchanged.
#[allow(clippy::too_many_lines)]
fn show_contacts_tab(ui: &mut egui::Ui, app: &mut App, page: usize) {
    use crate::ui::window::BODY_FONT;
    let contact_count = app.vault.as_ref().map_or(0, |v| v.contacts.len());
    if contact_count == 0 {
        ui.label(
            RichText::new(t().id_no_contacts)
                .color(GRAY)
                .size(BODY_FONT),
        );
        return;
    }
    let mut to_delete: Option<[u8; 16]> = None;
    let mut to_verify: Option<[u8; 16]> = None;
    if let Some(vault) = app.vault.as_ref() {
        // Sorted for display only. The vault's own order is insertion order
        // and stays that way: sorting the stored vector would rewrite the vault
        // on the next save to change nothing an unlock can observe, and the
        // Send dialog indexes contacts by position.
        let mut order: Vec<&Contact> = vault.contacts.iter().collect();
        order.sort_by_key(|c| contact_sort_key(&c.name));
        for contact in order
            .into_iter()
            .skip(page * CONTACTS_PER_PAGE)
            .take(CONTACTS_PER_PAGE)
        {
            let fp = crate::crypto::identity::fingerprint(
                &contact.ed25519_public,
                &contact.x25519_public,
            );
            let (verified_icon, verified_color) = if contact.fingerprint_verified {
                ("\u{2713}", VERIFIED)
            } else {
                ("?", GRAY)
            };
            let is_broken = contact.ed25519_public == contact.x25519_public;
            let row = egui::Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(ui.available_width(), CONTACT_ROW_H),
            );
            ui.allocate_space(row.size());
            let mut row_ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(row)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            let ui = &mut row_ui;
            // What stands after the name, on every row in full.
            let mut after = vec![
                (verified_icon.to_owned(), verified_color),
                (format!(" \u{2014} {fp}"), GRAY),
            ];
            if is_broken {
                after.insert(0, (t().id_readd.to_owned(), ATTENTION));
            }
            // The buttons first, from the right: the text gets what they leave.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // A contact is deleted through a confirmation, not on the click
                // itself: the key behind it cannot be recovered from anything
                // the vault holds.
                let delete_btn = crate::ui::window::small_button(ui, "\u{1F5D1}");
                confirm_popup(
                    ui,
                    &delete_btn,
                    ("contact_delete_confirm", contact.id),
                    |ui| {
                        ui.label(
                            RichText::new(fill(t().id_delete_contact, &[("name", &contact.name)]))
                                .color(TEXT)
                                .size(BODY_FONT),
                        );
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if crate::ui::button(ui, t().delete_button, BODY_FONT, theme::DANGER)
                                .clicked()
                            {
                                to_delete = Some(contact.id);
                                ui.close();
                            }
                            if crate::ui::button(ui, t().common_cancel, BODY_FONT, TEXT).clicked() {
                                ui.close();
                            }
                        });
                    },
                );
                // Verify asks before it records anything (pre-release pass A,
                // 1.9): the flag says the user compared this fingerprint with
                // the one in the contact's own My Identity tab, out of band,
                // and a single click said nothing of the kind. "Yes, matches"
                // is the only thing in the application that sets it.
                if !contact.fingerprint_verified {
                    let verify_btn = crate::ui::window::small_button(ui, t().verify_label);
                    confirm_popup(
                        ui,
                        &verify_btn,
                        ("contact_verify_confirm", contact.id),
                        |ui| {
                            if verify_popup_body(ui, &contact.name, &fp) {
                                to_verify = Some(contact.id);
                            }
                        },
                    );
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    contact_name(ui, &contact.name, &after);
                    for (text, color) in after {
                        ui.label(RichText::new(text).color(color).size(BODY_FONT));
                    }
                });
            });
        }
    }
    if let Some(id) = to_delete {
        if let Some(vault) = app.vault.as_mut() {
            vault.contacts.retain(|c| c.id != id);
        }
        report_save_failure(app, t().id_contact_removed_session);
        // A delete can empty the last page.
        let remaining = app.vault.as_ref().map_or(0, |v| v.contacts.len());
        let pages = crate::ui::window::page_count(remaining, CONTACTS_PER_PAGE);
        app.dialog_page = app.dialog_page.min(pages - 1);
    }
    if let Some(id) = to_verify {
        if let Some(vault) = app.vault.as_mut() {
            if let Some(c) = vault.contacts.iter_mut().find(|c| c.id == id) {
                c.fingerprint_verified = true;
            }
        }
        report_save_failure(app, t().id_verification_not_saved);
    }
}

/// A contact's name at the start of its row, no wider than what `after` leaves
/// of the row: a longer one ends in `…` and is whole in its tooltip.
///
/// `BUG-58`: the fingerprint is what this row is read for. Behind a long name it
/// ran on under [Verify], where its last groups could not be compared.
fn contact_name(ui: &mut egui::Ui, name: &str, after: &[(String, Color32)]) {
    use crate::ui::window::BODY_FONT;
    let gap = ui.spacing().item_spacing.x;
    let after_w: f32 = ui.fonts_mut(|fonts| {
        after
            .iter()
            .map(|(text, color)| {
                let font = egui::FontId::proportional(BODY_FONT);
                let galley = fonts.layout_no_wrap(text.clone(), font, *color);
                gap + galley.size().x
            })
            .sum()
    });
    let room = (ui.available_width() - after_w).max(0.0);
    ui.scope(|ui| {
        ui.set_max_width(room);
        ui.add(egui::Label::new(RichText::new(name).color(TEXT).size(BODY_FONT)).truncate());
    });
}

/// The Verify popup's question line.
pub(crate) fn verify_question(name: &str) -> String {
    fill(t().verify_question, &[("name", &name)])
}

/// The Verify popup's instruction line.
pub(crate) fn verify_instruction(name: &str) -> String {
    fill(t().verify_instruction, &[("name", &name)])
}

/// The Verify popup's content (1.9): the question, the fingerprint in
/// monospace exactly as the list shows it, the instruction, and
/// `t().verify_yes` / `t().verify_no`. Returns `true` only for "Yes, matches";
/// both buttons close the popup.
fn verify_popup_body(ui: &mut egui::Ui, name: &str, fp: &str) -> bool {
    use crate::ui::window::BODY_FONT;
    let mut yes = false;
    ui.label(
        RichText::new(verify_question(name))
            .color(TEXT)
            .size(BODY_FONT),
    );
    ui.label(RichText::new(fp).monospace().color(TEXT).size(BODY_FONT));
    ui.label(
        RichText::new(verify_instruction(name))
            .color(GRAY)
            .size(BODY_FONT),
    );
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        if crate::ui::button(ui, t().verify_yes, BODY_FONT, VERIFIED).clicked() {
            yes = true;
            ui.close();
        }
        if crate::ui::button(ui, t().verify_no, BODY_FONT, TEXT).clicked() {
            ui.close();
        }
    });
    yes
}

/// A small confirmation popup anchored to `button`, opened and closed by it:
/// the contact list's delete and Verify confirmations.
///
/// A click outside closes it, and so does Escape — which it **takes**, so the
/// same key press does not also close the window behind it (1.9: "a click
/// outside or Escape = No"; the delete popup behaves the same since).
///
/// Fully drawn on the frame it opens (1.9), and gone on the frame it closes.
/// egui lays a popup out invisibly on
/// the first pass it is shown — a sizing pass, with only a repaint requested —
/// so left alone it would appear one frame after the click. When this pass is
/// that sizing pass, it asks for the pass to be discarded instead: the rerun,
/// inside the same frame (`ui::frame::MAX_PASSES`), draws it at its size, and
/// that is the one presented.
fn confirm_popup(
    ui: &mut egui::Ui,
    button: &egui::Response,
    id_source: impl std::hash::Hash + std::fmt::Debug,
    body: impl FnOnce(&mut egui::Ui),
) {
    let popup_id = ui.make_persistent_id(id_source);
    let ctx = ui.ctx().clone();
    let laid_out_before = ctx.read_response(popup_id).is_some();
    let shown = egui::Popup::from_toggle_button_response(button)
        .id(popup_id)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            crate::ui::window::install_type_scale(ui);
            ui.set_min_width(CONFIRM_POPUP_MIN_W);
            body(ui);
        });
    if shown.is_some() {
        if !laid_out_before {
            ctx.request_discard("a confirmation popup's sizing pass");
        }
        // Closed during this pass — a button, a click outside, Escape: this
        // pass painted it once more, so rerun the pass and present the frame
        // without it, rather than a frame that still shows a popup the click
        // already dismissed.
        if !egui::Popup::is_id_open(&ctx, popup_id) {
            ctx.request_discard("a confirmation popup closed");
        }
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    }
}

/// Narrowest a confirmation popup is drawn.
const CONFIRM_POPUP_MIN_W: f32 = 160.0;

/// Display order of one contact name: letters first, then digits.
///
/// Names are filtered to ASCII letters and digits ([`sanitize_contact_name`]),
/// so every name begins with one or the other. A plain case-insensitive sort
/// puts `"7zip"` and `"42"` *above* `"Adam"`, because digits sort below letters
/// in ASCII — which is the opposite of how an address book reads. The group byte
/// in front of the key moves them to the end; within each group the order is the
/// lower-cased name, so `"BEN"` still sits between `"Adam"` and `"molly"`.
///
/// Anything that starts with neither (a name from an older build, or one a
/// future field permits) is grouped with the letters rather than given a third
/// bucket the caller would have to reason about.
fn contact_sort_key(name: &str) -> (u8, String) {
    let group = u8::from(name.starts_with(|c: char| c.is_ascii_digit()));
    (group, name.to_lowercase())
}

/// Wipes the add-contact form.
///
/// Called when the tab is opened, so a half-typed key from a previous visit is
/// never sitting in the field when the user arrives, and after a successful add.
pub(crate) fn clear_add_contact_form(app: &mut App) {
    use zeroize::Zeroize;
    // SECURITY: a contact's name is vault content — `Contact` carries a Drop
    // that zeroizes it for exactly that reason — and `clear()` only drops the
    // length, leaving the name readable in the buffer's allocation.
    app.add_contact_name.zeroize();
    app.add_contact_name_rejected = false;
    app.add_contact_key.clear();
    app.add_contact_key_error.clear();
    app.add_contact_verified = false;
}

/// The Add Contact tab: name, public key, and the button that stores them.
///
/// This is the form that used to unfold inside the Contacts tab, moved verbatim
/// into a tab of its own. There is no toggle any more — the tab *is* the toggle
/// — so the `show_add_contact` flag that used to gate it is gone.
#[allow(clippy::too_many_lines)]
fn show_add_contact_tab(ui: &mut egui::Ui, app: &mut App) {
    let contact_count = app.vault.as_ref().map_or(0, |v| v.contacts.len());

    ui.label(
        RichText::new(t().id_name_label)
            .color(TEXT)
            .size(crate::ui::window::BODY_FONT),
    );
    let name_resp = crate::ui::dialogs::text_edit_with_hint(
        ui,
        egui::TextEdit::singleline(&mut app.add_contact_name)
            .desired_width(f32::INFINITY)
            .hint_text(t().id_contact_name_hint),
    );
    // Applied after every edit — typed and pasted alike. Letters and digits
    // only, so a name cannot carry punctuation that would be indistinguishable
    // from the "✓"/"?" and "— fingerprint" decorations the list draws around
    // it. The field still refuses anything else, but no longer silently: the
    // placeholder that names the rule is gone as soon as anything is typed, so
    // an edit that loses characters says why under the field, and the next
    // edit that is accepted whole takes the line away
    // (2026-12-19).
    let rejected = sanitize_contact_name(&mut app.add_contact_name);
    if name_resp.changed() {
        app.add_contact_name_rejected = rejected;
    }
    if app.add_contact_name_rejected {
        ui.label(
            RichText::new(t().id_contact_name_rejected)
                .color(theme::WARNING)
                .size(crate::ui::window::BODY_FONT),
        );
    }

    ui.label(
        RichText::new(t().id_their_key_label)
            .color(TEXT)
            .size(crate::ui::window::BODY_FONT),
    );
    // The My Identity key box's twin (pre-release pass A, 1.6): the same
    // monospace size, width and rows, so a pasted key is seen whole, wrapped
    // exactly as the sender's own tab shows it.
    //
    // A multi-line box must not change what the field holds. `return_key(None)`
    // keeps Enter from typing a newline, and `flatten_key_newlines` turns any
    // pasted line break into a space — exactly what the single-line field this
    // replaces did to a paste (`TextEdit` replaces `\r` and `\n` with spaces on
    // a single line). Validation, truncation and the errors are untouched.
    let key_resp = crate::ui::dialogs::text_edit_with_hint(
        ui,
        egui::TextEdit::multiline(&mut app.add_contact_key)
            .font(egui::FontId::monospace(KEY_FONT))
            .desired_width(KEY_BOX_W)
            .desired_rows(KEY_BOX_ROWS)
            .min_size(key_box_min(ui))
            .return_key(None)
            .hint_text(t().id_key_hint),
    );
    flatten_key_newlines(&mut app.add_contact_key);
    // Silently capped at the longest string the encoder can produce. A field
    // that accepts unbounded input is one a paste can fill with a megabyte of
    // text that `parse_public_key` then walks in full, and nothing longer than
    // this can ever be a valid key. Not announced in the UI: a key is pasted,
    // not typed, and a correct one never reaches the limit.
    //
    // Truncating on bytes is safe because every character the encoder emits is
    // ASCII — see `crypto::identity::a_formatted_key_is_ascii`.
    truncate_public_key(&mut app.add_contact_key);
    if key_resp.changed() {
        app.add_contact_key_error.clear();
        app.add_contact_verified = false;
    }

    if !app.add_contact_key_error.is_empty() {
        ui.label(
            RichText::new(&app.add_contact_key_error)
                .color(theme::DANGER)
                .size(crate::ui::window::BODY_FONT),
        );
    }

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let name_ok = !app.add_contact_name.trim().is_empty();
        let key_ok = !app.add_contact_key.trim().is_empty();

        let add_btn = ui.add_enabled(
            name_ok && key_ok,
            egui::Button::new(
                RichText::new(t().id_add)
                    .color(theme::TEXT_ON_DARK)
                    .size(crate::ui::window::BODY_FONT),
            )
            .fill(PRIMARY)
            .min_size(Vec2::new(70.0, crate::ui::window::BUTTON_H)),
        );
        if ui
            .add(crate::ui::window::action_button(t().id_clear, None))
            .clicked()
        {
            clear_add_contact_form(app);
        }

        if add_btn.clicked() {
            // The cap is checked here rather than by hiding or disabling the
            // button: a control that vanishes at fifty contacts leaves nothing
            // to click and nothing to read.
            if contact_count >= MAX_CONTACTS {
                app.add_contact_key_error = fill(t().id_max_contacts, &[("max", &MAX_CONTACTS)]);
                return;
            }
            match crate::crypto::identity::parse_public_key(app.add_contact_key.trim()) {
                Err(e) => {
                    app.add_contact_key_error =
                        fill(t().id_invalid_key, &[("error", &core_message(&e))]);
                }
                Ok((ed25519_pub, _))
                    if app.vault.as_ref().is_some_and(|v| {
                        v.contacts.iter().any(|c| c.ed25519_public == ed25519_pub)
                    }) =>
                {
                    // The identity key is what every send and every signature
                    // check is keyed to, so two contacts holding the same one
                    // are the same correspondent under two names — and the Send
                    // dialog would offer both, with no way to tell which
                    // verification state applies.
                    let existing = app
                        .vault
                        .as_ref()
                        .and_then(|v| {
                            v.contacts
                                .iter()
                                .find(|c| c.ed25519_public == ed25519_pub)
                                .map(|c| c.name.clone())
                        })
                        .unwrap_or_default();
                    app.add_contact_key_error = fill(t().id_key_exists, &[("name", &existing)]);
                }
                Ok((ed25519_pub, x25519_pub)) => {
                    let mut contact_id = [0u8; 16];
                    // `M-18`: the one fallible randomness source; on an entropy
                    // failure nothing is added and the form says so.
                    if crate::crypto::random::fill_random(&mut contact_id).is_err() {
                        t().job_lost.clone_into(&mut app.add_contact_key_error);
                        return;
                    }
                    let now_ts = chrono::Utc::now().timestamp();
                    if let Some(vault) = app.vault.as_mut() {
                        vault.contacts.push(Contact {
                            id: contact_id,
                            name: app.add_contact_name.trim().to_string(),
                            ed25519_public: ed25519_pub,
                            x25519_public: x25519_pub,
                            fingerprint_verified: false,
                            added_at: now_ts,
                        });
                    }
                    report_save_failure(app, t().id_contact_not_saved);
                    clear_add_contact_form(app);
                    // Straight to the list, where the new contact now is — and
                    // where its Verify button is.
                    app.identity_dialog_tab = IdentityTab::Contacts.index();
                }
            }
        }
    });
}

/// Replaces every `\r` and `\n` in a public-key buffer with a space.
///
/// What the single-line key field did to a paste before the field became the
/// three-row box (1.6), kept so the buffer `parse_public_key` sees is the same
/// as it always was.
fn flatten_key_newlines(key: &mut String) {
    if key.contains(['\r', '\n']) {
        *key = key.replace(['\r', '\n'], " ");
    }
}

/// Caps a public-key buffer at [`MAX_PUBLIC_KEY_LEN`] characters.
///
/// Counts characters rather than bytes so a paste of non-ASCII text — which is
/// never a valid key, but can certainly reach the field — is not cut through the
/// middle of a codepoint.
fn truncate_public_key(key: &mut String) {
    if key.chars().count() > MAX_PUBLIC_KEY_LEN {
        let end = key
            .char_indices()
            .nth(MAX_PUBLIC_KEY_LEN)
            .map_or(key.len(), |(i, _)| i);
        key.truncate(end);
    }
}

/// Filters a contact-name buffer to ASCII letters and digits, capped at
/// [`ADD_CONTACT_NAME_MAX`] characters.
///
/// Both rules are applied after every edit of the field, without an error the
/// user would have to read and dismiss: a rejected character does not appear.
/// The character rule is stated where it applies — the field's hint,
/// `t().id_contact_name_hint`, names a–z, A–Z and 0–9 in every language
/// (`I18N-03`) — and, because that hint is gone once the field holds text, an
/// edit that loses a character shows `t().id_contact_name_rejected` under the
/// field (2026-12-19). Filtering runs before the truncation so a pasted string
/// is measured by what it will keep.
///
/// Every character it accepts is ASCII, so `truncate` on the byte length is the
/// character count.
///
/// Returns `true` when a character the field does not accept was dropped — the
/// case the tab explains under the field. The length cap returns `false`: it
/// drops accepted characters, and the cap is long enough that only a paste
/// reaches it.
fn sanitize_contact_name(name: &mut String) -> bool {
    let rejected = !name.chars().all(|c| c.is_ascii_alphanumeric());
    if rejected {
        name.retain(|c: char| c.is_ascii_alphanumeric());
    }
    if name.len() > ADD_CONTACT_NAME_MAX {
        name.truncate(ADD_CONTACT_NAME_MAX);
    }
    rejected
}

// ── Secure Send dialog ────────────────────────────────────────────────────────

/// Shows the Secure Send dialog to encrypt a note for a contact.
///
/// Returns `true` when done/cancelled.
#[allow(clippy::too_many_lines)]
pub fn show_secure_send_dialog(ctx: &egui::Context, app: &mut App) -> bool {
    let mut close = false;

    let selected_id = app.selected_note_id;
    let note = selected_id.and_then(|id| {
        app.vault
            .as_ref()?
            .notes
            .iter()
            .find(|n| n.id == id)
            .cloned()
    });
    let Some(note) = note else {
        return true;
    };

    let contact_count = app.vault.as_ref().map_or(0, |v| v.contacts.len());
    // Verified *and* usable. A contact whose two public keys are identical was
    // written by a build that duplicated the Ed25519 key into the X25519 slot,
    // so the ECDH `secure_export` performs is against the wrong key material and
    // the recipient cannot decrypt what arrives. `fingerprint_verified` says
    // nothing about that — it can perfectly well be true on a broken contact —
    // so the two conditions are one here, which keeps [Send (save file)]
    // disabled and puts the existing "verify first" warning on screen pointing
    // at Identity → Contacts, where re-adding the contact fixes it.
    let selected_verified = app
        .vault
        .as_ref()
        .and_then(|v| v.contacts.get(app.secure_send_contact_idx))
        .is_some_and(|c| c.fingerprint_verified && c.ed25519_public != c.x25519_public);

    // The title bar's `\u{2715}`, which does what the [Cancel] button beside
    // [Send (save file)] used to. No `\u{2190} Back`: Send is reached from the
    // Exchange menu, not from Settings.
    let crossed = crate::ui::closable_dialog(
        ctx,
        t().send_title,
        |w| w.min_width(350.0).max_width(400.0),
        |ui| {
            // The contact list grows with the address book, so the body
            // scrolls and the buttons underneath it stay reachable.
            egui::ScrollArea::vertical()
                .max_height(BODY_MAX_H)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(fill(t().send_sending, &[("title", &note.title)]))
                            .color(TEXT)
                            .size(12.5)
                            .strong(),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(t().send_independent_of_tpm)
                            .color(GRAY)
                            .size(11.0),
                    );
                    ui.add_space(4.0);

                    if contact_count == 0 {
                        ui.label(RichText::new(t().send_no_contacts).color(GRAY).size(12.0));
                        return;
                    }

                    ui.label(RichText::new(t().send_to).color(TEXT).size(12.0));
                    ui.add_space(4.0);

                    if let Some(vault) = app.vault.as_ref() {
                        for (i, contact) in vault.contacts.iter().enumerate() {
                            let label = if contact.fingerprint_verified {
                                format!("✓ {}", contact.name)
                            } else {
                                fill(t().send_contact_unverified, &[("name", &contact.name)])
                            };
                            ui.radio_value(&mut app.secure_send_contact_idx, i, label);
                        }
                    }

                    if !selected_verified {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(t().send_not_verified_warning)
                                .color(ATTENTION)
                                .size(11.0),
                        );
                    }
                });

            // The recipient's copy refuses a file older than
            // `REPLAY_WINDOW_SECS`, and nothing else tells the sender so.
            // Outside the scroll area: a long contact list never hides it.
            if contact_count > 0 {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(t().send_open_within)
                        .color(ATTENTION)
                        .size(11.0),
                );
            }

            ui.add_space(12.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    // With no contacts there is nothing to send, so the dialog
                    // offers only a way out.
                    if contact_count == 0 {
                        if crate::ui::button(ui, t().common_close, 13.0, TEXT).clicked()
                            || ui.input(|i| i.key_pressed(egui::Key::Escape))
                        {
                            close = true;
                        }
                        return;
                    }
                    let send_btn = ui.add_enabled(
                        selected_verified,
                        egui::Button::new(
                            RichText::new(t().send_button)
                                .color(theme::TEXT_ON_DARK)
                                .size(13.0),
                        )
                        .fill(PRIMARY)
                        .min_size(Vec2::new(140.0, 26.0)),
                    );
                    if send_btn.clicked() {
                        cmd_secure_send(app, &note);
                        close = true;
                    }
                    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                },
            );
        },
    );

    if crossed {
        close = true;
    }

    close
}

fn cmd_secure_send(app: &mut App, note: &crate::notes::model::Note) {
    // Extract identity and contact before taking any mutable borrow of app.
    let has_identity = app
        .vault
        .as_ref()
        .and_then(|v| v.identity.as_ref())
        .is_some();
    let has_contact = app
        .vault
        .as_ref()
        .and_then(|v| v.contacts.get(app.secure_send_contact_idx))
        .is_some();
    if !has_identity {
        app.set_status(t().send_no_identity);
        return;
    }
    if !has_contact {
        app.set_status(t().send_no_contact);
        return;
    }
    let (identity, contact) = {
        let vault = app.vault.as_ref().expect("checked above");
        (
            vault.identity.as_ref().expect("checked above").clone(),
            vault
                .contacts
                .get(app.secure_send_contact_idx)
                .expect("checked above")
                .clone(),
        )
    };

    if !contact.fingerprint_verified {
        app.set_status(t().send_verify_first);
        return;
    }

    // SECURITY: an older build copied the Ed25519 public key into the X25519
    // slot, so `secure_export` would run ECDH against a key the recipient holds
    // no secret for and produce a file nobody can open. The unlock path already
    // warns about such contacts, but a broken one can still carry
    // `fingerprint_verified = true` — the flag records an out-of-band check of
    // the *fingerprint*, which the duplication does not disturb — so the send
    // itself has to refuse.
    if contact.ed25519_public == contact.x25519_public {
        app.set_status(t().send_outdated_key);
        return;
    }

    let bytes = match crate::backup::secure_exchange::secure_export(&identity, &contact, note) {
        Ok(b) => b,
        Err(e) => {
            app.set_status(fill(
                t().send_export_failed,
                &[("error", &core_message(&e))],
            ));
            return;
        }
    };

    // Where it goes; `save_exchange_file` writes it there.
    crate::ui::file_window::ask(
        app,
        crate::ui::file_window::Purpose::Send {
            file: bytes,
            contact: zeroize::Zeroizing::new(contact.name.clone()),
        },
    );
}

/// `P-07` — writes the exported `.agasec` to the path the user picked, and
/// returns the line the status bar shows for what happened.
///
/// Split out of [`cmd_secure_send`] so the write can be exercised without a
/// file picker, the same way [`accept_message_id`] is split out of
/// [`cmd_import_agasec_note`]. It performs **no write of its own**: the bytes
/// go through [`crate::vault::storage::write_bytes_to`], the one place in this
/// codebase that writes arbitrary bytes to an arbitrary destination, and the
/// whole of what is added here is choosing which of the three sentences below
/// is true.
///
/// This used to be `std::fs::write(&path, &bytes)`. That opens the destination
/// with `truncate(true)`, so the first byte of the export destroyed whatever
/// the user had at the path they picked — a file this application did not
/// write, cannot replace and had no business touching — and a write that then
/// failed left them with neither. An `.agasec` can be regenerated from the
/// note; the file that was at that path cannot.
///
/// **It does not and must not go through
/// [`crate::vault::storage::atomic_write`]**, which takes a directory and writes
/// the vault's own fixed name into it, and which zero-overwrites the outgoing
/// file before its rename. At an export path the outgoing file is the user's,
/// so that scrub is the destruction this finding is about rather than a
/// protection.
///
/// # What the user is told
///
/// The failure line keeps the underlying error — it is what distinguishes a
/// full disk from a path that cannot be written — and adds the fact the writer
/// now guarantees and the user cannot see: **nothing was written, so whatever
/// was at that path is still there.** The one failure that cannot promise it is
/// a panic wipe arming mid-write, which may have removed what it just put
/// there; that branch says nothing about the previous file rather than saying
/// something it cannot stand behind.
pub(crate) fn save_exchange_file(
    dest: &std::path::Path,
    bytes: &[u8],
    contact_name: &str,
) -> String {
    match crate::vault::storage::write_bytes_to(dest, bytes) {
        Ok(()) => fill(t().send_sent, &[("name", &contact_name)]),
        Err(e) if e == crate::vault::storage::ERR_VAULT_DESTROYED => {
            fill(t().send_failed_save, &[("error", &core_message(&e))])
        }
        Err(e) => fill(
            t().send_failed_nothing_written,
            &[("error", &core_message(&e))],
        ),
    }
}

// ── Secure Import Preview dialog ──────────────────────────────────────────────

/// Shows the Secure Import Preview dialog for an incoming AGASEC (`.agasec`) file.
///
/// Returns `true` when done/cancelled.
// One window's layout, top to bottom; it passed 100 lines when its strings
// became catalogue lookups, which rustfmt spreads over more lines.
#[allow(clippy::too_many_lines)]
pub fn show_secure_import_preview(ctx: &egui::Context, app: &mut App) -> bool {
    let mut close = false;
    let mut do_import = false;

    let note_title = app
        .secure_import_note
        .as_ref()
        .map_or_else(|| t().incoming_unknown_fp.to_string(), |n| n.title.clone());
    let sender_display = app
        .secure_import_sender_name
        .as_deref()
        .unwrap_or(t().incoming_unknown_sender);
    let fp = app.secure_import_sender_fp.clone();
    let verified = app.secure_import_is_verified;
    let ts = app.secure_import_timestamp;

    egui::Window::new(t().incoming_title)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .min_width(365.0)
        .max_width(400.0)
        .show(ctx, |ui| {
            if verified {
                ui.label(
                    RichText::new(t().incoming_verified)
                        .color(VERIFIED)
                        .size(12.0),
                );
            } else {
                ui.label(
                    RichText::new(t().incoming_verified_unknown)
                        .color(ATTENTION)
                        .size(12.0),
                );
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(fill(t().incoming_from, &[("name", &sender_display)]))
                    .color(TEXT)
                    .size(12.5)
                    .strong(),
            );
            if !fp.is_empty() {
                ui.label(
                    RichText::new(fill(t().fingerprint_line, &[("fp", &fp)]))
                        .color(GRAY)
                        .size(10.5),
                );
            }
            ui.add_space(4.0);

            if ts > 0 {
                let dt = chrono::DateTime::from_timestamp(ts, 0).map_or_else(
                    || ts.to_string(),
                    |d: chrono::DateTime<chrono::Utc>| d.format(UTC_STAMP_FORMAT).to_string(),
                );
                ui.label(
                    RichText::new(fill(t().incoming_sent, &[("date", &dt)]))
                        .color(GRAY)
                        .size(10.5),
                );
            }

            ui.add_space(8.0);
            ui.label(
                RichText::new(fill(t().incoming_note, &[("title", &note_title)]))
                    .color(TEXT)
                    .size(12.0),
            );
            ui.add_space(12.0);

            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 0.0),
                Layout::right_to_left(Align::Center),
                |ui| {
                    let import_btn = ui.add(
                        egui::Button::new(
                            RichText::new(t().incoming_import)
                                .color(theme::TEXT_ON_DARK)
                                .size(13.0),
                        )
                        .fill(PRIMARY)
                        .min_size(Vec2::new(120.0, 26.0)),
                    );
                    let cancel = crate::ui::button(ui, t().unsaved_discard, 13.0, TEXT);

                    if import_btn.clicked() {
                        do_import = true;
                        close = true;
                    }
                    if cancel.clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                        close = true;
                    }
                },
            );
        });

    if do_import {
        cmd_import_agasec_note(app);
    }
    if close {
        app.secure_import_note = None;
        zeroize::Zeroize::zeroize(&mut app.secure_import_sender_name);
        app.secure_import_sender_fp.clear();
        app.secure_import_is_verified = false;
        app.secure_import_timestamp = 0;
        app.secure_import_message_id = None;
    }

    close
}

/// Decides whether `message_id` may be imported into `vault`: it may, unless
/// the vault's import log already holds it.
///
/// Split out of [`cmd_import_agasec_note`] so the rule can be exercised without
/// a vault directory on disk: everything around it writes the vault file.
///
/// SECURITY: this used to prune the log by the clock first — drop every entry
/// older than `REPLAY_WINDOW_SECS` — on the reasoning that `secure_import`
/// refuses a file that old anyway. It compared two clocks that do not agree: an
/// entry's age runs from the recipient's import time, the window from the
/// file's own signed timestamp, so a file dated in the future outlived its
/// entry (F-05); and the machine's clock, moved forward past the window,
/// emptied the log so that moving it back made every file importable again
/// (F-09). Nothing here reads a clock any more. The log is bounded by count
/// instead, when an entry is recorded — see
/// `VaultPayload::record_imported_message_id`.
///
/// `_now` is accepted and deliberately not read. The signature is unchanged so
/// that every caller, and every test written against the old rule, still asks
/// the same question the same way — and gets the new answer.
pub(crate) fn accept_message_id(
    vault: &mut crate::notes::model::VaultPayload,
    message_id: &[u8; 16],
    _now: i64,
) -> bool {
    !vault.has_imported_message_id(message_id)
}

fn cmd_import_agasec_note(app: &mut App) {
    use crate::notes::model::compute_import_title;
    use zeroize::Zeroize;

    let Some(mut note) = app.secure_import_note.take() else {
        return;
    };
    let now = chrono::Utc::now().timestamp();
    let message_id = app.secure_import_message_id.take();

    // SECURITY: one `.agasec` file is importable once per vault. The check is
    // here rather than in `secure_import`, which decodes a file with no idea
    // which vault — if any — is going to receive it.
    if let (Some(mid), Some(vault)) = (message_id, app.vault.as_mut()) {
        if !accept_message_id(vault, &mid, now) {
            note.zeroize();
            app.set_status(t().already_imported);
            return;
        }
    }

    let final_title = {
        let Some(vault) = app.vault.as_ref() else {
            note.zeroize();
            return;
        };
        compute_import_title(vault, &note.title)
    };

    // `M-18`: the one fallible randomness source. On an entropy failure the
    // note is not imported, its plaintext is wiped, and the file stays
    // importable, since no message id was recorded.
    let mut id = [0u8; 16];
    if let Err(e) = crate::crypto::random::fill_random(&mut id) {
        note.zeroize();
        app.set_status(fill(t().incoming_import_failed, &[("error", &e)]));
        return;
    }

    let add_result = app
        .vault
        .as_mut()
        .map(|vault| vault.add_note(id, &final_title, &note.content, now));
    note.zeroize();

    match add_result {
        Some(Ok(())) => {
            // SECURITY: record the message id BEFORE the save, so the bytes
            // written carry it. It used to be recorded after `persist_vault`
            // returned `Ok`, which put it in the in-memory payload only — and
            // `imported_message_ids` lives inside the encrypted payload, so it
            // reached disk only if some later, unrelated change happened to
            // save the vault again. Lock or close the application after an
            // import and the record was simply gone, leaving the same `.agasec`
            // file importable for the rest of its ±7-day window. That is the
            // single-use guarantee this list exists to provide.
            if let (Some(mid), Some(vault)) = (message_id, app.vault.as_mut()) {
                vault.record_imported_message_id(mid, now);
            }
            // Goes through `persist_vault` so the Windows vault-file lock is
            // released around the atomic rename and no zero UUID is ever written.
            let saved = persist_vault(app);
            // The Exchange import is reachable in edit mode, so the selection
            // only moves once any unsaved edit is dealt with. The note is in the
            // open payload whether the save landed or not, so the selection
            // follows it either way.
            crate::ui::main_window::switch_to_note(app, id);
            match saved {
                Ok(()) => app.set_status(fill(t().incoming_imported, &[("title", &final_title)])),
                Err(e) => {
                    // SECURITY (G-04): nothing is undone here, and that is the
                    // point. The note and its message-id record live in the same
                    // payload and are written by one `save_vault` call, inside
                    // one encrypted blob, through one atomic rename — so on disk
                    // they are always both present or both absent, and this
                    // failed save wrote neither.
                    //
                    // This path used to call `forget_imported_message_id` here,
                    // on the reasoning that the record must not outlive a note
                    // "which is likewise left unsaved". The note was not left
                    // unsaved: `add_note` had already put it in the open payload
                    // and nothing took it out again, so the next unrelated save
                    // — a contact added, a note edited, an auto-lock save —
                    // wrote the note *without* its record, and the same
                    // `.agasec` file was importable all over again. Forgetting
                    // the record is what broke the pairing the format already
                    // guarantees.
                    //
                    // Leaving both is also what keeps #180's bound honest: if
                    // recording this id evicted the oldest entry, forgetting it
                    // again would leave the log one entry short of the imports
                    // the vault actually holds, and the next save would persist
                    // that hole.
                    //
                    // The retry the forgetting existed to protect is unharmed.
                    // Nothing reached disk, so a lock or a restart drops the note
                    // and the record together and the file is offerable again;
                    // and while this session lasts the note is *there*, so
                    // refusing the same file is the right answer, not a lost
                    // import.
                    app.set_status_for(
                        fill(
                            t().incoming_imported_session_only,
                            &[("title", &final_title), ("error", &core_message(&e))],
                        ),
                        crate::app::SECURITY_NOTICE_SECS,
                    );
                }
            }
        }
        Some(Err(e)) => app.set_status(fill(
            t().incoming_import_failed,
            &[("error", &core_message(&e))],
        )),
        None => {}
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Saves the vault and shows `context` in the status bar if the save failed.
///
/// BUG FIX: every contact add, delete and fingerprint verification discarded the
/// save result. A failed write left the change visible in the open session and
/// gone at the next unlock — including a fingerprint the user had just verified
/// out of band, which is precisely the state Secure Send trusts.
fn report_save_failure(app: &mut App, context: &str) {
    if let Err(e) = persist_vault(app) {
        app.set_status_for(
            fill(
                t().context_with_reason,
                &[("context", &context), ("reason", &core_message(&e))],
            ),
            crate::app::SECURITY_NOTICE_SECS,
        );
    }
}

/// Re-encrypts and saves the vault after an identity/contact change.
///
/// BUG FIX: this wrote the vault without first releasing the Windows vault-file
/// lock `App` holds while unlocked. That handle is opened without
/// `FILE_SHARE_DELETE`, so the atomic rename inside `atomic_write` fails with
/// "Access is denied" (os error 5) — and because the result was discarded, every
/// identity generation, contact add, contact delete and fingerprint verification
/// was silently lost on the next lock. The lock is now released around the write
/// and reacquired afterwards, the same sequence `main_window::persist_vault` and
/// the restore flow use.
fn persist_vault(app: &mut App) -> Result<(), String> {
    // SECURITY/CORRECTNESS: a missing vault UUID used to fall back to `[0u8; 16]`
    // in `cmd_import_agasec_note`, which rewrote the vault under a different
    // identity and orphaned its failed-attempt counter. Without a UUID there is
    // nothing safe to write.
    let uuid = app
        .vault_uuid
        .ok_or_else(|| t().err_session_incomplete.to_string())?;
    if app.vault.is_none() {
        return Err(t().err_vault_not_open.to_string());
    }
    if app.session_key.is_none() {
        return Err(t().err_session_incomplete.to_string());
    }
    // The vault file is **unlocked for** one encrypt-and-rename on the UI
    // thread: milliseconds, and no key derivation — this save re-uses the
    // session key. See `vault::storage::acquire_vault_file_lock` for what the
    // handle is and is not.
    let _ = app.take_vault_file_lock();
    let result = match (app.session_key.as_ref(), app.vault.as_ref()) {
        // A contact added to a TPM-bound vault must not quietly drop that
        // binding — `save_vault` carries it forward.
        (Some(key), Some(vault)) => {
            crate::vault::storage::save_vault(key, uuid, app.vault_name.as_deref(), vault)
        }
        _ => Ok(()),
    };
    app.set_vault_file_lock(crate::vault::storage::acquire_vault_file_lock());
    // `BUG-13`: the same record `main_window::persist_vault` keeps (`R-01`). An
    // imported note or a contact is in the open payload whether or not this
    // write landed, and the editor's buffers know nothing of it, so without the
    // flag a failed write here showed a few seconds of status text and then let
    // Ctrl+Q, the lock and the auto-lock go ahead as if nothing were pending.
    app.unsaved_on_disk = result.is_err();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `BUG-13`: a write from this module that does not land is recorded as
    /// work not on disk, exactly as one from the editor is — and one that does
    /// land answers it.
    #[test]
    fn a_failed_save_from_the_exchange_is_recorded_as_not_on_disk() {
        use crate::crypto::kdf::{KdfAlgorithm, KdfParams, SessionKey};
        // A directory with no vault in it: `save_vault` fails on the live file
        // it has to read first.
        crate::platform::redirect_vault_dir("bug13_exchange_save_fails");
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault
            .add_note([3u8; 16], "Imported", "from a contact", 0)
            .unwrap();
        app.vault = Some(vault);
        app.vault_uuid = Some([9u8; 16]);
        let kdf = KdfParams {
            algorithm: KdfAlgorithm::Argon2id,
            m_cost: KdfParams::MIN_M_COST,
            t_cost: KdfParams::MIN_T_COST,
            p_cost: KdfParams::MIN_P_COST,
        };
        app.session_key = Some(SessionKey::for_salt(b"bug13", [0x5A; 32], &kdf).expect("a key"));

        assert!(
            persist_vault(&mut app).is_err(),
            "the save was meant to fail"
        );
        assert!(
            app.unsaved_on_disk,
            "a failed write from the Exchange left nothing to say the work is not on disk"
        );
        assert!(
            app.has_unsaved_changes(),
            "the quit and lock guards cannot see it"
        );
    }

    /// Window size the whole GUI is laid out for.
    const WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

    /// Lays out the Identity & Contacts window on `tab` over the main window
    /// and reports its rectangle and whether its body painted a scrollbar.
    ///
    /// `contacts` is how many contacts the vault holds: the Contacts tab is the
    /// one whose content the user changes, and a list that resized the dialog
    /// is the defect the paged list exists for.
    fn identity_tab_layout(tab: IdentityTab, contacts: usize) -> (egui::Rect, bool) {
        use crate::app::{ActiveDialog, AppScreen};

        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        ctx.all_styles_mut(|st| st.visuals.window_shadow = egui::epaint::Shadow::NONE);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "content", 0).unwrap();
        for i in 0..contacts {
            #[allow(clippy::cast_possible_truncation)] // test fixture indices
            let n = i as u8;
            vault.contacts.push(Contact {
                id: [n; 16],
                name: format!("Contact {i}"),
                ed25519_public: [n; 32],
                x25519_public: [n.wrapping_add(1); 32],
                fingerprint_verified: false,
                added_at: 0,
            });
        }
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app.identity_dialog_tab = tab.index();
        app.active_dialog = ActiveDialog::IdentityDialog;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        // Two frames: the first settles the scroll areas, the second is the
        // steady state that gets measured.
        let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
            crate::ui::main_window::show(ui, &mut app);
        }));
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)));
        let rect = crate::app::window_rect(&ctx, "Identity & Contacts")
            .expect("the Identity & Contacts window was never laid out");
        let fit = crate::ui::window::fit_of(&ctx, crate::i18n::t().identity_title)
            .expect("no fit was recorded");
        assert!(
            fit.fits(),
            "{tab:?} with {contacts} contacts does not fit: {fit:?}"
        );
        assert_eq!(
            rect,
            crate::ui::window::outer_rect(&ctx, crate::ui::window::Placement::FullArea),
            "{tab:?} is not the rectangle every in-scope window shares"
        );
        // A scrollbar is the only tall, narrow rectangle inside the dialog:
        // egui paints a background and a handle for it, each a few pixels wide
        // and most of the body high.
        let scrolled = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r) => {
                rect.contains_rect(r.rect)
                    && r.rect.width() > 0.0
                    && r.rect.width() <= 12.0
                    && r.rect.height() > 80.0
            }
            _ => false,
        });
        (rect, scrolled)
    }

    /// Switching My Identity / Contacts / Add Contact moves nothing.
    ///
    /// BUG FIX: only the *width* was pinned. The height followed whichever tab
    /// was open — 220 px, 253 px, 263 px — and the window is anchored
    /// `CENTER_CENTER`, so every tab change resized the window *and* moved it,
    /// taking the tab bar out from under the pointer that had just clicked it.
    ///
    /// All three are now the one rectangle every in-scope window shares, which
    /// `identity_tab_layout` asserts. The rectangle is compared
    /// rather than only its size, because a window that is the right size in
    /// the wrong place still moves everything in it.
    #[test]
    fn the_identity_tabs_are_all_one_size() {
        let mut seen: Option<egui::Rect> = None;
        for tab in [
            IdentityTab::MyIdentity,
            IdentityTab::Contacts,
            IdentityTab::AddContact,
        ] {
            let (rect, scrolled) = identity_tab_layout(tab, 0);
            assert!(
                !scrolled,
                "the {tab:?} tab scrolls, and a scrollbar is itself a size \
                 change, and it takes width from the content beside it"
            );
            if let Some(first) = seen {
                assert_eq!(
                    rect, first,
                    "the {tab:?} tab moves the window: {rect:?} against {first:?}"
                );
            }
            seen = Some(rect);
        }
    }

    /// The window is closed by the `✕` in its own title bar.
    ///
    /// It had no `✕` at all: it was the one of the three windows the top bar
    /// opens that was closed by a button in its body, and that button is gone.
    /// Driven the way the user drives it — a press and a release on the glyph
    /// the window actually painted — rather than by reaching into egui, so what
    /// this reads is what a click produces.
    ///
    /// The close button is two crossing line segments rather than a glyph, which
    /// is what this looks for: a pair of them with the same box, at the left-hand
    /// end of the title bar.
    #[test]
    fn the_title_bar_cross_closes_identity_and_contacts() {
        use crate::app::{ActiveDialog, AppScreen};

        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        ctx.all_styles_mut(|st| st.visuals.window_shadow = egui::epaint::Shadow::NONE);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "content", 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app.active_dialog = ActiveDialog::IdentityDialog;

        let frame = |app: &mut App, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                events,
                ..Default::default()
            };
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, app)))
                .shapes
        };

        // Two frames to settle: a window anchored `CENTER_CENTER` is positioned
        // from the size it laid out to.
        let _ = frame(&mut app, Vec::new());
        let shapes = frame(&mut app, Vec::new());
        let window = crate::app::window_rect(&ctx, "Identity & Contacts")
            .expect("the Identity & Contacts window was never laid out");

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
                    && r.right() < window.center().x
                    && r.bottom() < window.center().y
            })
            .collect();
        boxes.sort_by(|a, b| a.left().total_cmp(&b.left()));
        assert_eq!(
            boxes.len(),
            2,
            "the title bar paints {} stroke(s) where the close cross's two \
             belong: {boxes:?}",
            boxes.len()
        );
        assert_eq!(
            boxes[0], boxes[1],
            "the two strokes do not share a box, so they are not one cross: \
             {boxes:?}"
        );

        let pos = boxes[0].center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = frame(&mut app, vec![egui::Event::PointerMoved(pos), button(true)]);
        let _ = frame(&mut app, vec![button(false)]);
        assert_eq!(
            app.active_dialog,
            ActiveDialog::None,
            "clicking the title bar's cross did not close Identity & Contacts"
        );
    }

    /// …and there is no [Close] button left under the body.
    ///
    /// The `✕` above arrived in place of it, not beside it: two controls for one
    /// action in a window whose body is a fixed-height slot cost a row of a
    /// 414 px screen.
    #[test]
    fn the_identity_window_has_no_close_button() {
        use crate::app::{ActiveDialog, AppScreen};

        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "content", 0).unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.screen = AppScreen::Main;
        app.active_dialog = ActiveDialog::IdentityDialog;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
            crate::ui::main_window::show(ui, &mut app);
        }));
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)));
        let painted: Vec<String> = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect();
        assert!(
            !painted.iter().any(|l| l == "Close"),
            "the bottom row's [Close] button is back: {painted:?}"
        );
    }

    /// …and it is the same rectangle as Settings and Info: the three windows
    /// the top bar opens are one window in one place (decision 1). This was
    /// `the_identity_window_is_the_size_of_the_other_panel_windows`, which held
    /// the three to the Settings window's own footprint.
    #[test]
    fn the_identity_window_is_the_rectangle_of_the_other_panel_windows() {
        use crate::app::{ActiveDialog, AppScreen};
        let rect_of = |dialog: ActiveDialog, title: &str| {
            let ctx = crate::app::test_context();
            let mut app = App::with_context(&ctx, None);
            app.vault = Some(crate::notes::model::VaultPayload::new(0));
            app.screen = AppScreen::Main;
            app.active_dialog = dialog;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                ..Default::default()
            };
            for _ in 0..2 {
                let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                    crate::ui::main_window::show(ui, &mut app);
                }));
            }
            crate::app::window_rect(&ctx, title).unwrap()
        };
        let identity = rect_of(
            ActiveDialog::IdentityDialog,
            crate::i18n::t().identity_title,
        );
        assert_eq!(identity, rect_of(ActiveDialog::Settings, "Settings"));
        assert_eq!(identity, rect_of(ActiveDialog::Help, "Shortcuts"));
    }

    /// …and filling the address book does not move it either.
    ///
    /// The list is paged inside the window's fixed body, so neither the first
    /// contact nor the fiftieth changes the window — and none of them scrolls.
    /// The empty state is inside the same rectangle, which is why nought is one
    /// of the cases.
    #[test]
    fn the_identity_window_does_not_follow_the_address_book() {
        let (empty, _) = identity_tab_layout(IdentityTab::Contacts, 0);
        for contacts in [1, 4, MAX_CONTACTS] {
            let (rect, scrolled) = identity_tab_layout(IdentityTab::Contacts, contacts);
            assert!(!scrolled, "{contacts} contacts scroll");
            assert_eq!(
                rect, empty,
                "{contacts} contacts moved or resized the window"
            );
        }
    }

    /// The My Identity tab exists to show the key, so the key has to fit the box
    /// it is shown in — all ~95 characters of it, without scrolling.
    ///
    /// Measured on the wrap width a `TextEdit` actually lays out at: its default
    /// margin is taken off `desired_width` before the text is wrapped.
    #[test]
    fn a_public_key_fits_the_identity_key_box() {
        /// `TextEdit`'s default horizontal margin, both sides.
        const TEXT_EDIT_MARGIN: f32 = 8.0;

        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        // Byte values with no leading zeros, so base58 gives the longest key
        // string the format can produce.
        let key = crate::crypto::identity::format_public_key(&[0xAB; 32], &[0xCD; 32]);
        assert!(key.starts_with("agamem1"));

        let mut rows = 0_usize;
        let _ = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let galley = ui.fonts_mut(|f| {
                    f.layout(
                        key.clone(),
                        egui::FontId::monospace(KEY_FONT),
                        Color32::BLACK,
                        KEY_BOX_W - TEXT_EDIT_MARGIN,
                    )
                });
                rows = galley.rows.len();
            });
        }));
        assert!(rows > 0, "the key laid out to nothing");
        assert!(
            rows <= KEY_BOX_ROWS,
            "a {} character key wraps to {rows} rows in a {KEY_BOX_ROWS} row box",
            key.chars().count()
        );
    }

    // ── Contact name field ────────────────────────────────────────────────────

    #[test]
    fn a_contact_name_keeps_only_ascii_letters_and_digits() {
        let mut name = "Ann-Marie O\u{2019}Neill 42!".to_owned();
        assert!(
            sanitize_contact_name(&mut name),
            "the rejection went unreported"
        );
        assert_eq!(name, "AnnMarieONeill42");
        // Cyrillic is the case met in use: every letter is dropped, and the
        // field reports that it dropped them.
        let mut cyrillic = "\u{0406}\u{0432}\u{0430}\u{043d}".to_owned();
        assert!(sanitize_contact_name(&mut cyrillic));
        assert!(cyrillic.is_empty());
    }

    #[test]
    fn a_contact_name_is_capped_at_twenty_characters() {
        let mut name = "a".repeat(60);
        sanitize_contact_name(&mut name);
        assert_eq!(name.chars().count(), ADD_CONTACT_NAME_MAX);

        // Filtering happens first, so the cap counts what survives it rather
        // than what was typed: 30 letters interleaved with 30 spaces is 20
        // letters kept, not 10.
        let mut spaced: String = "ab ".repeat(20);
        sanitize_contact_name(&mut spaced);
        assert_eq!(spaced, "a".to_owned() + &"ba".repeat(9) + "b");
        assert_eq!(spaced.chars().count(), ADD_CONTACT_NAME_MAX);
    }

    #[test]
    fn an_acceptable_contact_name_is_left_alone() {
        for ok in ["Robin", "agent007", "A", &"z9".repeat(10)] {
            let mut name = ok.to_owned();
            assert!(
                !sanitize_contact_name(&mut name),
                "{ok:?} reported a rejection"
            );
            assert_eq!(name, ok);
        }
        // The length cap is not a rejected character: it is not explained as one.
        let mut long = "a".repeat(60);
        assert!(!sanitize_contact_name(&mut long));
    }

    #[test]
    fn an_empty_contact_name_stays_empty() {
        let mut name = "\u{2014}\u{2014}\u{2014}".to_owned();
        sanitize_contact_name(&mut name);
        assert!(name.is_empty());
    }

    /// The Add Contact tab says which characters a name takes when, and only
    /// when, the last edit of the field lost some — and the tab still fits with
    /// that line and a key error both showing, in every language.
    #[test]
    fn a_rejected_contact_name_character_is_explained_under_the_field() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let c = crate::i18n::t();
            let line = c.id_contact_name_rejected;
            let shows =
                |out: &egui::FullOutput| VerifyRig::texts(out).iter().any(|(t, _)| t == line);
            let mut rig = VerifyRig::new();
            rig.app.identity_dialog_tab = IdentityTab::AddContact.index();
            let _ = rig.frame(Vec::new());
            let out = rig.frame(Vec::new());
            assert!(!shows(&out), "{lang:?}: the line shows before any edit");

            // Focus the name field by its placeholder, then type Cyrillic:
            // dropped, and explained.
            let _ = rig.click(&out, c.id_contact_name_hint, 0);
            let _ = rig.frame(vec![egui::Event::Text("\u{0406}\u{0432}".to_owned())]);
            assert!(rig.app.add_contact_name.is_empty(), "{lang:?}");
            assert!(rig.app.add_contact_name_rejected, "{lang:?}");
            let out = rig.frame(Vec::new());
            assert!(shows(&out), "{lang:?}: the rejection was not explained");

            // With a key error showing as well, the tab still fits.
            rig.app.add_contact_key_error = fill(c.id_max_contacts, &[("max", &MAX_CONTACTS)]);
            let _ = rig.frame(Vec::new());
            let fit =
                crate::ui::window::fit_of(&rig.ctx, c.identity_title).expect("no fit was recorded");
            assert!(fit.fits(), "{lang:?}: {fit:?}");
            rig.app.add_contact_key_error.clear();

            // An edit accepted whole takes the line away.
            let _ = rig.frame(vec![egui::Event::Text("Ann".to_owned())]);
            assert_eq!(rig.app.add_contact_name, "Ann", "{lang:?}");
            assert!(!rig.app.add_contact_name_rejected, "{lang:?}");
            let out = rig.frame(Vec::new());
            assert!(!shows(&out), "{lang:?}: the line outlived an accepted edit");

            // Clearing the form clears it too.
            rig.app.add_contact_name_rejected = true;
            clear_add_contact_form(&mut rig.app);
            assert!(!rig.app.add_contact_name_rejected);
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    // ── Tabs ──────────────────────────────────────────────────────────────────

    /// The three tabs, their indices and their labels are one mapping, so a tab
    /// cannot be added to the bar and forgotten in the body — or renumbered
    /// under the Exchange menu that opens it.
    #[test]
    fn the_tab_indices_round_trip() {
        for tab in [
            IdentityTab::MyIdentity,
            IdentityTab::Contacts,
            IdentityTab::AddContact,
        ] {
            assert_eq!(IdentityTab::from_index(tab.index()), tab);
            assert!(!tab.label().is_empty());
        }
        assert_eq!(IdentityTab::MyIdentity.index(), 0);
        assert_eq!(IdentityTab::Contacts.index(), 1);
        assert_eq!(IdentityTab::AddContact.index(), 2);
        assert_eq!(IdentityTab::AddContact.label(), "Add Contact");
    }

    /// An index outside the bar opens the first tab rather than panicking: the
    /// field is a plain `u8`, and a dialog that refuses to render is worse than
    /// one that opens on My Identity.
    #[test]
    fn an_unknown_tab_index_falls_back_to_the_first_tab() {
        for index in [3u8, 9, u8::MAX] {
            assert_eq!(IdentityTab::from_index(index), IdentityTab::MyIdentity);
        }
    }

    /// Opening the Add Contact tab starts from a clean form, so a half-typed key
    /// from a previous visit is never sitting in the field.
    #[test]
    fn opening_the_add_contact_tab_clears_the_form() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.add_contact_name = "stale".to_owned();
        app.add_contact_key = "agamem1stale".to_owned();
        app.add_contact_key_error = "stale".to_owned();
        app.add_contact_verified = true;

        clear_add_contact_form(&mut app);

        assert!(app.add_contact_name.is_empty());
        assert!(app.add_contact_key.is_empty());
        assert!(app.add_contact_key_error.is_empty());
        assert!(!app.add_contact_verified);
    }

    /// M-1: a contact's name is wiped, not merely dropped from the length.
    ///
    /// `Contact` carries a hand-written `Drop` that zeroizes its `name` because
    /// who the user corresponds with is vault content. The half-typed copy in
    /// the Add Contact form is the same data, and `String::clear()` only sets
    /// the length to zero — the bytes stay legible in the allocation until
    /// something else happens to reuse it.
    ///
    /// Asserted at the source level because the difference is invisible through
    /// the safe API: both `clear()` and `zeroize()` leave an empty `String` with
    /// its capacity intact, and reading past the length to tell them apart needs
    /// `unsafe`, which this crate denies. The same reasoning already backs
    /// `security::attempts`' scan of the decryptor's call sites.
    #[test]
    fn the_add_contact_name_buffer_is_zeroized_rather_than_cleared() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        app.add_contact_name = "Alice from the bookshop".to_owned();
        clear_add_contact_form(&mut app);
        assert!(app.add_contact_name.is_empty());

        // Built by concatenation so the needle cannot match this test itself.
        let needle = concat!("add_contact_name", ".clear()");
        for file in ["identity_dialog.rs", "../app.rs"] {
            let path = std::path::Path::new(file!())
                .parent()
                .expect("this file sits in a directory")
                .join(file);
            let src = std::fs::read_to_string(&path).unwrap_or_else(|e| {
                panic!("{} must be readable at test time: {e}", path.display())
            });
            assert!(
                !src.contains(needle),
                "{} clears the contact-name buffer instead of zeroizing it",
                path.display()
            );
        }
    }

    // ── Public-key field ──────────────────────────────────────────────────────

    /// The rectangles of every text field `tab` lays out, top to bottom: the
    /// filled boxes egui paints behind a `TextEdit`.
    fn field_boxes(tab: IdentityTab) -> Vec<egui::Rect> {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = vault_with_contacts(&["alice"]);
        vault.identity = Some(IdentityKeypair::generate());
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app.identity_dialog_tab = tab.index();
        app.active_dialog = crate::app::ActiveDialog::IdentityDialog;
        // A real key in the Add Contact box, so its height is what a pasted
        // key makes it.
        app.add_contact_key = crate::crypto::identity::format_public_key(&[0xFF; 32], &[0xFF; 32]);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        let mut out = None;
        for _ in 0..3 {
            out = Some(crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                crate::ui::main_window::show(ui, &mut app);
            })));
        }
        let window = crate::ui::window::outer_rect(&ctx, crate::ui::window::Placement::FullArea);
        let mut boxes: Vec<egui::Rect> = out
            .unwrap()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Rect(r)
                    if window.contains_rect(r.rect)
                        && r.rect.height() >= 18.0
                        && r.rect.width() >= 200.0
                        && r.fill != egui::Color32::TRANSPARENT
                        && r.rect.height() < 120.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .collect();
        boxes.sort_by(|a, b| a.top().total_cmp(&b.top()));
        boxes
    }

    /// "Their public key" is the My Identity key box's twin (1.6): multi-line,
    /// the same width and the same rows, and the tab still fits with no
    /// scrollbar.
    #[test]
    fn the_add_contact_key_box_matches_the_identity_key_box() {
        let identity = field_boxes(IdentityTab::MyIdentity);
        let add = field_boxes(IdentityTab::AddContact);
        let key_box = |boxes: &[egui::Rect]| {
            *boxes
                .iter()
                .find(|r| (r.width() - KEY_BOX_W).abs() < 12.0 && r.height() > 30.0)
                .unwrap_or_else(|| panic!("no key box among {boxes:?}"))
        };
        let (mine, theirs) = (key_box(&identity), key_box(&add));
        assert!(
            (mine.width() - theirs.width()).abs() < 0.5,
            "{mine:?} vs {theirs:?}"
        );
        assert!(
            (mine.height() - theirs.height()).abs() < 0.5,
            "{mine:?} vs {theirs:?}"
        );
        let (_, scrolled) = identity_tab_layout(IdentityTab::AddContact, 0);
        assert!(!scrolled, "the Add Contact tab scrolls");
    }

    /// The box is multi-line, but what it holds is what the single-line field
    /// held: Enter types nothing, and a pasted line break becomes a space —
    /// which is what `TextEdit` did to a paste on a single line.
    #[test]
    fn a_pasted_line_break_becomes_a_space_as_it_always_did() {
        let mut key = "agamem1abc\r\ndef\n".to_owned();
        flatten_key_newlines(&mut key);
        assert_eq!(key, "agamem1abc  def ");
        let real = crate::crypto::identity::format_public_key(&[7; 32], &[9; 32]);
        let mut pasted = format!("{real}\n");
        flatten_key_newlines(&mut pasted);
        // `parse_public_key` is given the trimmed buffer, as before.
        assert!(crate::crypto::identity::parse_public_key(pasted.trim()).is_ok());
    }

    /// The key field is capped at the longest string the encoder can produce.
    ///
    /// An uncapped field is one a paste can fill with a megabyte of text that
    /// `parse_public_key` then walks in full, and nothing longer than this can
    /// ever be a valid key.
    #[test]
    fn the_key_field_cap_admits_the_longest_real_key() {
        let longest = crate::crypto::identity::format_public_key(&[0xFF; 32], &[0xFF; 32]);
        assert_eq!(longest.chars().count(), MAX_PUBLIC_KEY_LEN);
        // A real key is exactly at the cap, so truncating at it cannot damage
        // one — which is what makes the limit safe to apply silently.
        assert!(crate::crypto::identity::parse_public_key(&longest).is_ok());
    }

    /// Truncation is the same operation the field performs, checked here on the
    /// two cases that matter: a key at the cap survives, anything longer is cut.
    #[test]
    fn the_key_field_truncates_only_what_is_too_long() {
        let longest = crate::crypto::identity::format_public_key(&[0xFF; 32], &[0xFF; 32]);

        let mut at_cap = longest.clone();
        truncate_public_key(&mut at_cap);
        assert_eq!(at_cap, longest, "a maximum-length key must survive intact");

        let mut over = longest.clone();
        over.push_str(&"x".repeat(5_000));
        truncate_public_key(&mut over);
        assert_eq!(over.chars().count(), MAX_PUBLIC_KEY_LEN);
        assert_eq!(over, longest);
    }

    /// Truncation counts characters, so a paste of multi-byte text cannot be cut
    /// through the middle of a codepoint.
    #[test]
    fn the_key_field_truncates_on_character_boundaries() {
        let mut buf = "\u{3b1}".repeat(MAX_PUBLIC_KEY_LEN + 20);
        truncate_public_key(&mut buf);
        assert_eq!(buf.chars().count(), MAX_PUBLIC_KEY_LEN);
        // Still valid UTF-8 with no replacement characters.
        assert!(buf.chars().all(|c| c == '\u{3b1}'));
    }

    // ── Contact list ordering ─────────────────────────────────────────────────

    /// A vault holding `names` as contacts, in the order given.
    fn vault_with_contacts(names: &[&str]) -> crate::notes::model::VaultPayload {
        let mut vault = crate::notes::model::VaultPayload::new(0);
        for (i, name) in names.iter().enumerate() {
            let mut id = [0u8; 16];
            id[..8].copy_from_slice(&i.to_le_bytes());
            vault.contacts.push(Contact {
                id,
                name: (*name).to_string(),
                ed25519_public: [u8::try_from(i % 250).unwrap(); 32],
                x25519_public: [u8::try_from((i % 250) + 5).unwrap(); 32],
                fingerprint_verified: false,
                added_at: 0,
            });
        }
        vault
    }

    /// The list is sorted for display only. The vault keeps insertion order,
    /// which is what the Send dialog indexes into and what a save would
    /// otherwise rewrite for no observable gain.
    #[test]
    fn contacts_are_listed_in_order_without_being_reordered_in_the_vault() {
        let stored = ["zoe", "Adam", "7zip", "molly", "42", "BEN"];
        let vault = vault_with_contacts(&stored);

        let mut order: Vec<&Contact> = vault.contacts.iter().collect();
        order.sort_by_key(|c| contact_sort_key(&c.name));
        assert_eq!(
            order.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            // Letters first, alphabetically and case-insensitively; then the
            // digit-initial names, in their own alphabetical order.
            ["Adam", "BEN", "molly", "zoe", "42", "7zip"]
        );
        // …and the vault itself is untouched.
        assert_eq!(
            vault
                .contacts
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            stored
        );
    }

    /// A digit-initial name sorts after *every* letter-initial one, not into the
    /// ASCII position it would otherwise take above "Adam".
    #[test]
    fn digit_initial_names_go_last_whatever_follows_the_digit() {
        for (digits, letters) in [("1a", "zz"), ("9zz", "aa"), ("0", "Z")] {
            assert!(
                contact_sort_key(letters) < contact_sort_key(digits),
                "{digits:?} sorted above {letters:?}"
            );
        }
    }

    /// Case is ignored inside each group, so "BEN" is between "Adam" and
    /// "molly" rather than above both of them.
    #[test]
    fn the_sort_is_case_insensitive_within_each_group() {
        assert!(contact_sort_key("Adam") < contact_sort_key("BEN"));
        assert!(contact_sort_key("BEN") < contact_sort_key("molly"));
        assert!(contact_sort_key("7a") < contact_sort_key("7B"));
    }

    // ── Contact list pages ───────────────────────────────────────────────────

    /// Opens the Identity dialog on its Contacts tab with `count` contacts on
    /// `page`, and reports what it painted and whether anything scrolled.
    fn contact_page(count: usize, page: usize) -> (Vec<String>, bool, crate::ui::window::Fit) {
        const WIN: Vec2 = Vec2::new(599.0, 414.0);
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        ctx.all_styles_mut(|st| st.visuals.window_shadow = egui::epaint::Shadow::NONE);
        let names: Vec<String> = (0..count).map(|i| format!("contact{i:02}")).collect();
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut vault = vault_with_contacts(&refs);
        vault.identity = Some(IdentityKeypair::generate());
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app.identity_dialog_tab = IdentityTab::Contacts.index();
        app.dialog_page = page;
        app.active_dialog = crate::app::ActiveDialog::IdentityDialog;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
            crate::ui::main_window::show(ui, &mut app);
        }));
        let out =
            crate::app::settled(ctx.run_ui(input, |ui| crate::ui::main_window::show(ui, &mut app)));
        let painted = out
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    Some(t.galley.text().to_owned())
                }
                _ => None,
            })
            .collect();
        let scrolled = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::epaint::Shape::Rect(r) => {
                r.rect.width() > 0.0 && r.rect.width() <= 12.0 && r.rect.height() > 60.0
            }
            _ => false,
        });
        let fit = crate::ui::window::fit_of(&ctx, crate::i18n::t().identity_title)
            .expect("no fit was recorded");
        (painted, scrolled, fit)
    }

    // ── The Verify confirmation (1.9) ─────────────────────────────────────────

    /// The Contacts tab with two unverified contacts, laid out and settled.
    struct VerifyRig {
        ctx: egui::Context,
        app: App,
        time: f64,
    }

    impl VerifyRig {
        fn new() -> Self {
            let ctx = crate::app::test_context();
            let mut app = App::with_context(&ctx, None);
            let mut vault = vault_with_contacts(&["alice", "bob"]);
            vault.identity = Some(IdentityKeypair::generate());
            app.vault = Some(vault);
            app.screen = crate::app::AppScreen::Main;
            app.identity_dialog_tab = IdentityTab::Contacts.index();
            app.active_dialog = crate::app::ActiveDialog::IdentityDialog;
            let mut rig = Self {
                ctx,
                app,
                time: 0.0,
            };
            for _ in 0..3 {
                let _ = rig.frame(Vec::new());
            }
            rig
        }

        /// One frame — every pass egui runs for it — returning what it
        /// presented.
        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            self.time += 0.1;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            crate::app::settled(
                self.ctx
                    .run_ui(input, |ui| crate::ui::main_window::show(ui, app)),
            )
        }

        fn texts(out: &egui::FullOutput) -> Vec<(String, egui::Rect)> {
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

        /// Clicks the `n`th painted text equal to `label`: press on one frame,
        /// release on the next, which is the frame returned.
        fn click(&mut self, out: &egui::FullOutput, label: &str, n: usize) -> egui::FullOutput {
            let pos = Self::texts(out)
                .into_iter()
                .filter(|(t, _)| t == label)
                .nth(n)
                .unwrap_or_else(|| panic!("{label:?} #{n} is not on screen"))
                .1
                .center();
            self.click_at(pos)
        }

        fn click_at(&mut self, pos: egui::Pos2) -> egui::FullOutput {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            let _ = self.frame(vec![egui::Event::PointerMoved(pos), button(true)]);
            self.frame(vec![button(false)])
        }

        fn verified(&self, name: &str) -> bool {
            self.app
                .vault
                .as_ref()
                .unwrap()
                .contacts
                .iter()
                .find(|c| c.name == name)
                .unwrap()
                .fingerprint_verified
        }

        fn fingerprint(&self, name: &str) -> String {
            let c = self
                .app
                .vault
                .as_ref()
                .unwrap()
                .contacts
                .iter()
                .find(|c| c.name == name)
                .unwrap();
            crate::crypto::identity::fingerprint(&c.ed25519_public, &c.x25519_public)
        }
    }

    /// `BUG-58`: in a contact's row the fingerprint is always whole and clear of
    /// the buttons, whatever the name and the language: the name gives way. It
    /// used to be drawn on under [Verify], where nobody could compare it.
    #[test]
    fn a_contacts_fingerprint_is_whole_beside_every_name() {
        let names = [
            "alice".to_owned(),
            "OlenaPetrenko1234567".to_owned(),
            "W".repeat(ADD_CONTACT_NAME_MAX),
            // What a vault may hold, whoever wrote it.
            "W".repeat(MAX_CONTACT_NAME_LEN),
        ];
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            for name in &names {
                for verified in [false, true] {
                    let mut rig = VerifyRig::new();
                    let contacts = &mut rig.app.vault.as_mut().unwrap().contacts;
                    contacts.truncate(1);
                    contacts[0].name.clone_from(name);
                    contacts[0].fingerprint_verified = verified;
                    // The widest there can be, or near it.
                    contacts[0].ed25519_public = [0x2D; 32];
                    let _ = rig.frame(Vec::new());
                    let out = rig.frame(Vec::new());
                    let painted = VerifyRig::texts(&out);
                    let shown = format!(" \u{2014} {}", rig.fingerprint(name));
                    let fingerprint = painted
                        .iter()
                        .find(|(text, _)| *text == shown)
                        .unwrap_or_else(|| panic!("{lang:?}, {name}: no {shown} in {painted:?}"))
                        .1;
                    let row = painted
                        .iter()
                        .filter(|(_, r)| (r.center().y - fingerprint.center().y).abs() < 8.0);
                    let mut buttons = 0;
                    for (text, r) in row {
                        if text == t().verify_label || text == "\u{1F5D1}" {
                            buttons += 1;
                            // The button's own padding is part of it.
                            assert!(
                                fingerprint.right() + 4.0 <= r.left(),
                                "{lang:?}, {name}: {text} at {r:?} is on {fingerprint:?}"
                            );
                        } else if *text != shown {
                            assert!(
                                r.right() <= fingerprint.left() + 0.01,
                                "{lang:?}, {name}: {text} at {r:?} is on {fingerprint:?}"
                            );
                        }
                    }
                    assert_eq!(buttons, if verified { 1 } else { 2 });
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// Verify opens a popup anchored to it, fully drawn on the very frame the
    /// click lands — the question, the fingerprint in monospace exactly as the
    /// list shows it, the instruction and both buttons — and the click alone
    /// verifies nothing.
    #[test]
    fn verify_asks_first_and_the_popup_is_whole_on_the_frame_it_opens() {
        let mut rig = VerifyRig::new();
        let out = rig.frame(Vec::new());
        // Sorted: alice is the first row, so hers is the first Verify.
        let verify = VerifyRig::texts(&out)
            .into_iter()
            .find(|(t, _)| t == crate::i18n::t().verify_label)
            .expect("no Verify button")
            .1;
        let opened = rig.click_at(verify.center());
        assert!(
            !rig.verified("alice"),
            "a single click verified the contact"
        );
        let fp = rig.fingerprint("alice");
        let painted = VerifyRig::texts(&opened);
        for line in [
            verify_question("alice"),
            fp.clone(),
            verify_instruction("alice"),
            crate::i18n::t().verify_yes.to_owned(),
            crate::i18n::t().verify_no.to_owned(),
        ] {
            assert!(
                painted.iter().any(|(t, _)| *t == line),
                "{line:?} is not on the frame the popup opened: {painted:?}"
            );
        }
        // The list shows the same fingerprint string.
        assert!(painted
            .iter()
            .any(|(t, _)| t.ends_with(&fp) && t.contains('\u{2014}')));
        // The fingerprint line is monospace.
        let mono = opened.shapes.iter().any(|c| match &c.shape {
            egui::epaint::Shape::Text(t) => {
                t.galley.text() == fp
                    && t.galley.job.sections[0].format.font_id.family == egui::FontFamily::Monospace
            }
            _ => false,
        });
        assert!(mono, "the fingerprint is not in monospace");
        // Anchored to the button: it opens right beside it.
        let question = painted
            .iter()
            .find(|(t, _)| *t == verify_question("alice"))
            .unwrap()
            .1;
        assert!(
            (question.top() - verify.bottom()).abs() < 40.0
                || (verify.top() - question.bottom()).abs() < 120.0,
            "the popup at {question:?} is not anchored to {verify:?}"
        );
    }

    /// "Yes, matches" marks the contact verified; the other contact is left
    /// as it was.
    #[test]
    fn yes_matches_is_what_verifies() {
        let mut rig = VerifyRig::new();
        let out = rig.frame(Vec::new());
        let opened = rig.click(&out, crate::i18n::t().verify_label, 0);
        let after = rig.click(&opened, crate::i18n::t().verify_yes, 0);
        assert!(rig.verified("alice"));
        assert!(!rig.verified("bob"));
        // The popup is gone on the frame the click lands, and alice's Verify
        // button with it.
        assert!(!VerifyRig::texts(&after)
            .iter()
            .any(|(t, _)| t == crate::i18n::t().verify_yes));
    }

    /// No, a click outside, and Escape all close the popup and change
    /// nothing — and Escape closes only the popup, not the window behind it.
    #[test]
    fn no_outside_and_escape_change_nothing() {
        // No.
        let mut rig = VerifyRig::new();
        let out = rig.frame(Vec::new());
        let opened = rig.click(&out, crate::i18n::t().verify_label, 0);
        let after = rig.click(&opened, crate::i18n::t().verify_no, 0);
        assert!(!rig.verified("alice"));
        // Gone on the frame the click lands, not one later.
        assert!(!VerifyRig::texts(&after)
            .iter()
            .any(|(t, _)| t == crate::i18n::t().verify_yes));

        // A click outside: the window's title.
        let mut rig = VerifyRig::new();
        let out = rig.frame(Vec::new());
        let opened = rig.click(&out, crate::i18n::t().verify_label, 0);
        let title = VerifyRig::texts(&opened)
            .into_iter()
            .find(|(t, _)| t == crate::i18n::t().identity_title)
            .expect("the title is painted")
            .1;
        let after = rig.click_at(title.center());
        assert!(!rig.verified("alice"));
        assert!(!VerifyRig::texts(&after)
            .iter()
            .any(|(t, _)| t == crate::i18n::t().verify_yes));

        // Escape.
        let mut rig = VerifyRig::new();
        let out = rig.frame(Vec::new());
        let _ = rig.click(&out, crate::i18n::t().verify_label, 0);
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: Some(egui::Key::Escape),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        let after = rig.frame(vec![escape]);
        assert!(!rig.verified("alice"));
        assert!(!VerifyRig::texts(&after)
            .iter()
            .any(|(t, _)| t == crate::i18n::t().verify_yes));
        assert_eq!(
            rig.app.active_dialog,
            crate::app::ActiveDialog::IdentityDialog,
            "Escape closed the window as well as the popup"
        );
    }

    /// "Yes, matches" is the only path that sets `fingerprint_verified`
    /// (1.9): outside test code, the one assignment of `true` is the one
    /// behind the popup, and no production `Contact` is ever built verified.
    #[test]
    fn the_popup_is_the_only_path_that_verifies() {
        // Line endings normalised first: a Windows checkout has CRLF, and
        // the cut below is on whole lines.
        fn production(src: &str) -> String {
            let src = src.replace("\r\n", "\n");
            let end = src.find("\n#[cfg(test)]\nmod ").unwrap_or(src.len());
            src[..end].to_owned()
        }
        fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).expect("src/ is readable") {
                let path = entry.expect("an entry").path();
                if path.is_dir() {
                    walk(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let text = std::fs::read_to_string(&path).expect("a source file");
                    out.push((path.to_string_lossy().replace('\\', "/"), text));
                }
            }
        }
        let mut files = Vec::new();
        walk(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut files,
        );
        let mut assignments = Vec::new();
        for (file, src) in files {
            if file.ends_with("_stress.rs") || file.contains("/stress/") {
                continue;
            }
            for (n, line) in production(&src).lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if code.contains("fingerprint_verified = true")
                    || code.contains("fingerprint_verified: true")
                {
                    assignments.push(format!("{file}:{}", n + 1));
                }
            }
        }
        assert_eq!(assignments.len(), 1, "{assignments:?}");
        assert!(
            assignments[0].contains("src/ui/identity_dialog.rs:"),
            "{assignments:?}"
        );
        let src = production(include_str!("identity_dialog.rs"));
        let at = src.find("c.fingerprint_verified = true").unwrap();
        let before = &src[..at];
        let guard = before.rfind("if let Some(id) = to_verify").unwrap();
        let set = before.rfind("to_verify = Some(").unwrap();
        assert!(set < guard, "to_verify is set after its use");
        // …and the one place `to_verify` is set is "Yes, matches".
        assert_eq!(src.matches("to_verify = Some(").count(), 1);
        let line = &src[..set];
        assert!(
            line[line.rfind("verify_popup_body").unwrap()..].len() < 200,
            "to_verify is not set by the popup's Yes"
        );
    }

    /// A full address book is paged, never scrolled: it opens on page 1, shows
    /// [`CONTACTS_PER_PAGE`] contacts a page, and the last page holds the rest
    /// (decision 23). This was `a_long_contact_list_shows_a_scrollbar`, which
    /// pinned the opposite while the list was a fixed-height `ScrollArea`.
    #[test]
    fn a_long_contact_list_is_paged() {
        let pages = crate::ui::window::page_count(MAX_CONTACTS, CONTACTS_PER_PAGE);
        let (first, scrolled, fit) = contact_page(MAX_CONTACTS, 0);
        assert!(!scrolled, "the contact list scrolls");
        assert!(fit.fits(), "a full page does not fit: {fit:?}");
        assert!(
            first.iter().any(|t| *t == format!("1/{pages}")),
            "{first:?}"
        );
        let shown = first.iter().filter(|t| t.starts_with("contact")).count();
        assert_eq!(shown, CONTACTS_PER_PAGE);

        let (last, _, fit) = contact_page(MAX_CONTACTS, pages - 1);
        assert!(fit.fits());
        let rest = MAX_CONTACTS - (pages - 1) * CONTACTS_PER_PAGE;
        assert_eq!(
            last.iter().filter(|t| t.starts_with("contact")).count(),
            rest
        );
        assert!(last.iter().any(|t| *t == format!("{pages}/{pages}")));
    }

    /// "As many contacts as fit": a page of [`CONTACTS_PER_PAGE`] fits the body
    /// and one more row would not.
    #[test]
    fn a_contact_page_fits_and_one_more_would_not() {
        let (_, _, fit) = contact_page(MAX_CONTACTS, 0);
        let spare = fit.body.bottom() - fit.content.bottom();
        assert!(spare >= 0.0, "a page overflows: {fit:?}");
        assert!(
            spare < CONTACT_ROW_H + crate::ui::window::ROW_GAP,
            "another contact would fit: {spare} px left over"
        );
    }

    /// …and a list that fits one page shows no page control; the empty state
    /// is unchanged.
    #[test]
    fn a_short_contact_list_shows_no_page_control() {
        let (painted, scrolled, _) = contact_page(2, 0);
        assert!(!scrolled);
        assert!(!painted.iter().any(|t| t == "1/1"), "{painted:?}");
        assert!(!painted.iter().any(|t| t == "\u{2039}"), "{painted:?}");
        let (empty, _, _) = contact_page(0, 0);
        assert!(empty.iter().any(|t| t == "No contacts yet."), "{empty:?}");
    }

    // ── Tab selectors ─────────────────────────────────────────────────────────

    /// The open tab is marked by a heavier border and nothing else — no fill at
    /// any state, so the gold `SELECTION_BG` a `selectable_label` used to paint
    /// behind it cannot come back.
    #[test]
    fn the_tab_selectors_are_bordered_and_never_filled() {
        let ctx = crate::app::test_context();
        crate::app::install_fonts(&ctx);
        ctx.set_visuals(theme::build_visuals());

        let out = crate::app::settled(ctx.run_ui(egui::RawInput::default(), |ui| {
            egui::CentralPanel::default().show(ui, |ui| {
                let _ = tab_button(ui, "My Identity", false);
                let _ = tab_button(ui, "Contacts", true);
            });
        }));

        let mut strokes: Vec<(f32, Color32)> = Vec::new();
        for clipped in &out.shapes {
            if let egui::epaint::Shape::Rect(r) = &clipped.shape {
                // The panel's own background is the only filled rectangle here.
                assert!(
                    r.fill == Color32::TRANSPARENT || r.fill == theme::BACKGROUND,
                    "a tab painted a {:?} fill",
                    r.fill
                );
                if r.stroke.width > 0.0 {
                    strokes.push((r.stroke.width, r.stroke.color));
                }
            }
        }
        assert_eq!(strokes.len(), 2, "expected one border per tab: {strokes:?}");
        assert!(strokes.iter().all(|(_, c)| *c != theme::GOLD));
        // The active tab (drawn second) carries the heavier border.
        assert!(
            strokes[1].0 > strokes[0].0,
            "the open tab is not marked by a heavier border: {strokes:?}"
        );
    }

    /// `BUG-66`: the border of a tab is alike on its four sides, resting, under
    /// the pointer and open, at every display scale. It lies inside the tab, on
    /// whole pixels and a whole number of them thick, and nothing of it is cut
    /// off by the clip of the strip.
    #[test]
    fn a_tab_border_is_even_on_all_four_sides() {
        use crate::app::{ActiveDialog, AppScreen};

        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            let ctx = crate::app::test_context();
            let mut app = App::with_context(&ctx, None);
            crate::app::install_fonts(&ctx);
            ctx.set_pixels_per_point(scale);
            app.vault = Some(crate::notes::model::VaultPayload::new(0));
            app.screen = AppScreen::Main;
            app.active_dialog = ActiveDialog::IdentityDialog;
            let mut frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                    events,
                    ..Default::default()
                };
                crate::app::settled(ctx.run_ui(input, |ui| {
                    crate::ui::main_window::show(ui, &mut app);
                }))
            };
            let borders = |out: &egui::FullOutput| -> Vec<(egui::Rect, egui::Stroke)> {
                out.shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        egui::epaint::Shape::Rect(r)
                            if r.corner_radius == egui::CornerRadius::from(TAB_ROUNDING)
                                && r.fill == Color32::TRANSPARENT
                                && (r.rect.height() - TAB_H).abs() < 1.0 =>
                        {
                            assert_eq!(r.stroke_kind, egui::StrokeKind::Inside);
                            // The renderer clips at whole pixels.
                            let clip =
                                egui::emath::GuiRounding::round_to_pixels(clipped.clip_rect, scale);
                            assert!(
                                clip.expand(0.01).contains_rect(r.rect),
                                "at {scale} a side of {:?} is cut off by {:?}",
                                r.rect,
                                clipped.clip_rect
                            );
                            Some((r.rect, r.stroke))
                        }
                        _ => None,
                    })
                    .collect()
            };
            let whole = |points: f32| {
                let pixels = points * scale;
                (pixels - pixels.round()).abs() < 0.01
            };
            let _ = frame(Vec::new());
            let resting = borders(&frame(Vec::new()));
            assert_eq!(resting.len(), 3, "at {scale}: {resting:?}");
            let at = resting[1].0.center();
            let _ = frame(vec![egui::Event::PointerMoved(at)]);
            let hovered = borders(&frame(Vec::new()));
            for (rect, stroke) in resting.iter().chain(&hovered) {
                for side in [rect.left(), rect.right(), rect.top(), rect.bottom()] {
                    assert!(whole(side), "at {scale} {rect:?} is between two pixels");
                }
                assert!(
                    stroke.width > 0.0 && whole(stroke.width),
                    "at {scale}: {stroke:?}"
                );
            }
            // The colours are the ones each state always had, and the open tab
            // is one pixel heavier than the others.
            let colours = |tabs: &[(egui::Rect, egui::Stroke)]| -> Vec<Color32> {
                tabs.iter().map(|(_, s)| s.color).collect()
            };
            assert_eq!(
                colours(&resting),
                [theme::TEXT_DIM, theme::BORDER, theme::BORDER]
            );
            assert_eq!(
                colours(&hovered),
                [theme::TEXT_DIM, theme::TEXT_DIM, theme::BORDER]
            );
            for tabs in [&resting, &hovered] {
                assert!((tabs[1].1.width - tabs[2].1.width).abs() < 0.001);
                let heavier = (tabs[0].1.width - tabs[1].1.width) * scale;
                assert!((heavier - 1.0).abs() < 0.01, "at {scale}: {tabs:?}");
            }
        }
    }

    // ── `.agasec` replay: one file, one import, per vault ────────────────────

    use crate::backup::secure_exchange::{
        message_id_of, secure_export, secure_import, REPLAY_WINDOW_SECS,
    };
    use crate::notes::model::{Note, VaultPayload};

    /// A sender identity and a contact entry for the recipient, so a test can
    /// produce a real `.agasec` file rather than a hand-built one.
    fn exchange_pair() -> (IdentityKeypair, IdentityKeypair, Contact) {
        let sender = IdentityKeypair::generate();
        let recipient = IdentityKeypair::generate();
        let recipient_contact = Contact {
            id: [0xBB; 16],
            name: "Recipient".to_owned(),
            ed25519_public: recipient.ed25519_public,
            x25519_public: recipient.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        };
        (sender, recipient, recipient_contact)
    }

    /// Runs the vault-side half of an import exactly as `cmd_import_agasec_note`
    /// does: decode, ask [`accept_message_id`], add the note, and — standing in
    /// for a successful `persist_vault`, which the real path waits for — record
    /// the id.
    ///
    /// Returns the status message the import would produce.
    fn import_into(
        vault: &mut VaultPayload,
        recipient: &IdentityKeypair,
        bytes: &[u8],
        now: i64,
    ) -> String {
        let note = secure_import(recipient, &[], bytes)
            .expect("the file must decode")
            .note;
        let mid = message_id_of(bytes).expect("a decoded file carries a message id");

        if !accept_message_id(vault, &mid, now) {
            return crate::i18n::t().already_imported.to_owned();
        }
        let title = crate::notes::model::compute_import_title(vault, &note.title);
        vault
            .add_note([0x5A; 16], &title, &note.content, now)
            .expect("the note must be accepted");
        vault.record_imported_message_id(mid, now);
        format!("Note \"{title}\" imported.")
    }

    /// SECURITY: the same file, offered twice, is imported once. Before the
    /// import log existed the second attempt succeeded: the ±7-day window bounds
    /// only how long a captured file stays importable, and import de-duplicated
    /// the note *title*, not the message.
    #[test]
    fn the_same_agasec_file_cannot_be_imported_twice() {
        let (sender, recipient, recipient_contact) = exchange_pair();
        let note = Note::new([0x11; 16], "Shared", "secret content", 1_000).unwrap();
        let bytes = secure_export(&sender, &recipient_contact, &note).unwrap();

        let now = chrono::Utc::now().timestamp();
        let mut vault = VaultPayload::new(0);

        assert_eq!(
            import_into(&mut vault, &recipient, &bytes, now),
            "Note \"Shared\" imported."
        );
        assert_eq!(vault.notes.len(), 1);

        assert_eq!(
            import_into(&mut vault, &recipient, &bytes, now + 1),
            crate::i18n::t().already_imported
        );
        assert_eq!(vault.notes.len(), 1, "the replay must add no second note");
    }

    /// Two genuinely different sends both go in: the check is on the message id,
    /// which is random per send, not on the note.
    ///
    /// The two files here carry *identical note content*, which is the case a
    /// content-based check would have got wrong — the same note sent twice on
    /// purpose is a normal thing to do.
    #[test]
    fn two_different_agasec_files_both_import() {
        let (sender, recipient, recipient_contact) = exchange_pair();
        let note = Note::new([0x11; 16], "Shared", "secret content", 1_000).unwrap();
        let first = secure_export(&sender, &recipient_contact, &note).unwrap();
        let second = secure_export(&sender, &recipient_contact, &note).unwrap();
        assert_ne!(
            message_id_of(&first),
            message_id_of(&second),
            "every send gets a fresh message id"
        );

        let now = chrono::Utc::now().timestamp();
        let mut vault = VaultPayload::new(0);

        assert!(import_into(&mut vault, &recipient, &first, now).starts_with("Note "));
        assert!(import_into(&mut vault, &recipient, &second, now).starts_with("Note "));
        assert_eq!(vault.notes.len(), 2);
        assert_eq!(vault.imported_message_ids.len(), 2);
    }

    /// The import log is bounded by a count, not by the age of its entries: an
    /// entry older than the replay window keeps refusing, and the log still
    /// never grows past `MAX_IMPORTED_MESSAGE_IDS`.
    ///
    /// Restated from `an_entry_past_the_replay_window_stops_blocking_a_re_import`.
    /// That test pinned the old rule: an entry older than the window is pruned,
    /// and stops refusing. Its reasoning was that past that age `secure_import`
    /// refuses the file on its signed timestamp anyway, so the entry guards
    /// nothing, and keeping it would only grow the log for the life of the
    /// vault. The first half was true only for a file dated at or before its
    /// import (F-05), and the pruning read a clock that can be moved (F-09).
    ///
    /// What the old test existed for — **the log does not grow without bound**
    /// — still holds, and is asserted here against the count that now bounds
    /// it. The accepted cost is asserted too: a stale entry keeps refusing a
    /// file `secure_import` would refuse anyway. Exercised on the log directly,
    /// because a file old enough to matter could not be decoded at all.
    #[test]
    fn the_import_log_is_bounded_by_count_not_by_age() {
        use crate::notes::model::MAX_IMPORTED_MESSAGE_IDS;

        let (sender, _recipient, recipient_contact) = exchange_pair();
        let note = Note::new([0x11; 16], "Shared", "secret content", 1_000).unwrap();
        let bytes = secure_export(&sender, &recipient_contact, &note).unwrap();
        let mid = message_id_of(&bytes).unwrap();

        let now = chrono::Utc::now().timestamp();
        let mut vault = VaultPayload::new(0);
        // Recorded as if imported just over a window ago: it still refuses,
        // and it is still there.
        vault.record_imported_message_id(mid, now - REPLAY_WINDOW_SECS - 1);
        assert!(
            !accept_message_id(&mut vault, &mid, now),
            "an entry is never dropped for its age"
        );
        assert_eq!(vault.imported_message_ids.len(), 1);

        // One second younger refuses too, as it always did.
        let mut younger = VaultPayload::new(0);
        younger.record_imported_message_id(mid, now - REPLAY_WINDOW_SECS);
        assert!(!accept_message_id(&mut younger, &mid, now));

        // The bound: however many imports are recorded, the log holds at most
        // the cap, and the entry that goes is the first one recorded.
        for i in 0..MAX_IMPORTED_MESSAGE_IDS {
            let mut id = [0xD0u8; 16];
            id[..8].copy_from_slice(&(i as u64).to_le_bytes());
            vault.record_imported_message_id(id, now);
        }
        assert_eq!(vault.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
        assert!(
            accept_message_id(&mut vault, &mid, now),
            "the first entry recorded is the one the cap evicts"
        );
    }

    /// The id the check uses is the one in the header, at the documented offset.
    #[test]
    fn the_message_id_comes_from_the_signed_header() {
        let (sender, _recipient, recipient_contact) = exchange_pair();
        let note = Note::new([0x11; 16], "Shared", "secret content", 1_000).unwrap();
        let bytes = secure_export(&sender, &recipient_contact, &note).unwrap();

        assert_eq!(
            message_id_of(&bytes).unwrap().as_slice(),
            &bytes[105..121],
            "the id must be read from header bytes [105..121]"
        );
        assert!(
            message_id_of(&bytes[..120]).is_none(),
            "a file too short to carry a header has no id to report"
        );
    }

    // ── Secure send: the broken-contact guard ────────────────────────────────

    /// A contact from the build that duplicated the Ed25519 key into the X25519
    /// slot: verified out of band, and unusable.
    fn broken_contact() -> Contact {
        Contact {
            id: [0xCC; 16],
            name: "Broken".to_owned(),
            ed25519_public: [0x42; 32],
            x25519_public: [0x42; 32],
            fingerprint_verified: true,
            added_at: 0,
        }
    }

    /// SECURITY: sending to such a contact runs ECDH against key material the
    /// recipient holds no secret for, so the file that arrives cannot be opened.
    /// `fingerprint_verified` says nothing about it — the duplication does not
    /// disturb the fingerprint the user checked — so the send itself refuses.
    #[test]
    fn a_broken_contact_is_refused_by_secure_send() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = VaultPayload::new(0);
        vault.identity = Some(IdentityKeypair::generate());
        vault.contacts.push(broken_contact());
        vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.secure_send_contact_idx = 0;

        let note = app.selected_note().unwrap().clone();
        cmd_secure_send(&mut app, &note);

        assert_eq!(
            app.status_message,
            "Not sent: the contact's key is outdated. \
             Re-add the contact in Identity \u{2192} Contacts."
        );
    }

    /// A send asks where the file goes and writes it there: the note, for that
    /// contact, encrypted before the window opens — so what is saved is the note
    /// as it was when the button was pressed. Closing the window writes nothing
    /// and says nothing.
    #[test]
    fn a_sent_note_is_written_where_the_user_says() {
        use crate::ui::file_window::{answer_for_test, asked_for, Purpose};

        let dir = crate::platform::redirect_vault_dir("send_asks_where");
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let recipient = IdentityKeypair::generate();
        let mut vault = VaultPayload::new(0);
        vault.identity = Some(IdentityKeypair::generate());
        vault.contacts.push(Contact {
            id: [5u8; 16],
            name: "Olena".to_owned(),
            ed25519_public: recipient.ed25519_public,
            x25519_public: recipient.x25519_public,
            fingerprint_verified: true,
            added_at: 0,
        });
        vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.secure_send_contact_idx = 0;
        let note = app.selected_note().unwrap().clone();

        cmd_secure_send(&mut app, &note);
        assert!(matches!(asked_for(&app), Some(Purpose::Send { .. })));
        answer_for_test(&mut app, None);
        assert_eq!(app.status_message, "");

        let dest = dir.join("for-olena.agasec");
        cmd_secure_send(&mut app, &note);
        assert!(!dest.exists());
        answer_for_test(&mut app, Some(&dest));
        assert_eq!(
            app.status_message,
            fill(t().send_sent, &[("name", &"Olena")])
        );
        let file = std::fs::read(&dest).unwrap();
        let received = crate::backup::secure_exchange::secure_import(&recipient, &[], &file)
            .unwrap()
            .note;
        assert_eq!(
            (received.title.as_str(), received.content.as_str()),
            ("Note", "body")
        );
        let _ = std::fs::remove_dir_all(dir.parent().unwrap());
    }

    /// …and the [Send (save file)] button is disabled for one, which is what
    /// puts the "verify first" warning — pointing at Identity → Contacts, where
    /// re-adding the contact fixes it — on screen instead.
    #[test]
    fn a_broken_contact_does_not_count_as_verified() {
        let ctx = crate::app::test_context();
        let mut app = App::with_context(&ctx, None);
        let mut vault = VaultPayload::new(0);
        vault.identity = Some(IdentityKeypair::generate());
        vault.contacts.push(broken_contact());
        vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
        app.selected_note_id = Some([1u8; 16]);
        app.vault = Some(vault);
        app.screen = crate::app::AppScreen::Main;
        app.active_dialog = crate::app::ActiveDialog::SecureSend;

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(599.0, 414.0),
            )),
            ..Default::default()
        };
        let mut painted: Vec<String> = Vec::new();
        for _ in 0..2 {
            let out = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                let _ = show_secure_send_dialog(ui.ctx(), &mut app);
            }));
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
            painted.iter().any(|t| t.contains("not verified")),
            "the unverified warning is missing: {painted:?}"
        );
    }

    /// The Send Note window says, in every language, that the file stops opening
    /// after the replay window, and it does so with a full address book: the
    /// line and [Send (save file)] are both inside the 599 x 414 window.
    #[test]
    fn the_send_window_states_the_time_limit_in_every_language() {
        let days = crate::backup::secure_exchange::REPLAY_WINDOW_SECS / (24 * 3600);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(599.0, 414.0));
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            assert!(
                t().send_open_within.contains(&days.to_string()),
                "{lang:?} does not state the {days}-day limit"
            );
            let ctx = crate::app::test_context();
            let mut app = App::with_context(&ctx, None);
            let mut vault = VaultPayload::new(0);
            vault.identity = Some(IdentityKeypair::generate());
            for _ in 0..40 {
                vault.contacts.push(broken_contact());
            }
            vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
            app.selected_note_id = Some([1u8; 16]);
            app.vault = Some(vault);

            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            let mut painted: Vec<(String, egui::Rect, egui::Rect)> = Vec::new();
            for _ in 0..3 {
                let out = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                    let _ = show_secure_send_dialog(ui.ctx(), &mut app);
                }));
                painted = out
                    .shapes
                    .iter()
                    .filter_map(|clipped| match &clipped.shape {
                        egui::epaint::Shape::Text(t) => Some((
                            t.galley.text().to_owned(),
                            t.visual_bounding_rect(),
                            clipped.clip_rect,
                        )),
                        _ => None,
                    })
                    .collect();
            }
            for wanted in [t().send_open_within, t().send_button] {
                let (_, rect, clip) = painted
                    .iter()
                    .find(|(text, ..)| text == wanted)
                    .unwrap_or_else(|| panic!("{lang:?}: {wanted:?} is not painted"));
                assert!(
                    screen.contains_rect(*rect) && clip.contains_rect(*rect),
                    "{lang:?}: {wanted:?} is cut off at {rect:?}"
                );
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// The default save name says nothing about the note.
    ///
    /// SECURITY: it used to be `<title>-agasec.agasec`, which wrote the note
    /// title into the filesystem in the clear — and from there into the mail
    /// attachment and the messenger preview, none of which the encryption inside
    /// the file reaches.
    #[test]
    fn the_default_exchange_filename_carries_no_note_title() {
        assert_eq!(DEFAULT_EXCHANGE_FILE_NAME, "agamemlock-exchange.agasec");
        assert!(DEFAULT_EXCHANGE_FILE_NAME.ends_with(".agasec"));
    }
}

// Stress run 02, S5: the replay record under a failed save. Test-only; a child
// module so it reaches the import handler.
#[cfg(test)]
#[path = "identity_dialog_stress.rs"]
mod stress;
