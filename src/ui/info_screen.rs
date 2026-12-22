//! Settings' help pages and its Vault Info block (D3).
//!
//! There is no Info window any more. What it carried is in Settings:
//!
//! * **Vault Info** — the last block of the Settings window itself
//!   ([`vault_info_block`]): Notes used, Contacts, Vault ID, Created, TPM
//!   Protection and the Vault folder button, in two columns, always on screen.
//! * **Shortcuts, Features Wiki, About** — the three buttons of Settings' help
//!   row, each opening its page inside the same full-area window with `← Back`
//!   to Settings and `✕` ([`show_help_page`]):
//!   * Shortcuts — the keyboard shortcut table, rendered from the dispatcher's
//!     own list, in two columns;
//!   * Features Wiki — one short line per control or feature;
//!   * About — what the application is and what it is built on, with a
//!     small **Licences** button at the right of its navigation row that opens the third-party licence
//!     notices ([`crate::notices`]) in a view of their own, whose `← Back`
//!     returns to About.
//!
//! # No scrolling but Licences
//!
//! No help page scrolls except Licences. Shortcuts (two columns) and About are
//! one page each, with no page control. The Features Wiki is paged: as many
//! whole sections a page as fit, packed front to back ([`WIKI_PAGES`]), each of
//! its lines one row, with the shared page control ("‹ X/N ›") in its one fixed
//! place at the foot of the window. No line on any page but Shortcuts names a
//! key combination — the wiki says what a control does. Every page opens on its
//! first page.
//!
//! **Licences** is one continuous vertical scroll over the whole notices file
//! ([`crate::notices::lines`]), in the same window, with no page control: the
//! mouse wheel, the touchpad, the scrollbar and the keyboard (arrows a line,
//! Page Up / Page Down a screen, Home / End the ends) move it, and it opens at
//! the top every time ([`licences_body`]). Only the rows in view are laid out,
//! so a frame costs the same at any position. It is the one scrolling window
//! the in-scope windows have: `no_window_in_scope_contains_a_scroll_area`
//! allows `licences_body` and nothing else in this file.

use eframe::egui;
use egui::RichText;

use crate::app::HelpPage;
use crate::ui::{theme, window};

const TEXT: egui::Color32 = theme::TEXT_PRIMARY;
const GRAY: egui::Color32 = theme::TEXT_DIM;

/// What a help page asks its caller to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelpAction {
    /// `← Back` on a help-row page: return to Settings.
    Back,
    /// `✕` or Escape: close the window.
    Close,
    /// About's **Licences** button: open the licence pages.
    ToLicences,
    /// `← Back` on the licence pages: return to About.
    ToAbout,
}

/// How many pages `page` takes.
#[must_use]
pub(crate) fn page_count(page: HelpPage) -> usize {
    match page {
        // Licences is one continuous scroll, not pages.
        HelpPage::Shortcuts | HelpPage::About | HelpPage::Licences => 1,
        HelpPage::Features => WIKI_PAGES.len(),
    }
}

/// One help page, in the full-area window, with `← Back` and `✕`.
///
/// `index` is the page of a paged help page on screen, edited in place by the
/// page control. For Licences, which has no pages, it marks the opening frame
/// instead: the caller sets it to 0 when it opens the view, the view goes to
/// the top on that frame and sets it to 1 ([`licences_body`]). Returns `None`
/// while the page is simply open.
pub fn show_help_page(
    ctx: &egui::Context,
    placement: window::Placement,
    page: HelpPage,
    index: &mut usize,
) -> Option<HelpAction> {
    let pages = window::Pages {
        index: (*index).min(page_count(page) - 1),
        count: page_count(page),
    };
    let spec = window::Spec::sub(page.label(), placement, true, None)
        .without_footer()
        .paged(pages);
    // About's Licences button sits at the right of the navigation row,
    // opposite `← Back`: small, and taking no height from the one screen About
    // has to fit.
    let spec = if page == HelpPage::About {
        spec.nav_action(crate::i18n::t().help_licences)
    } else {
        spec
    };
    let opening = *index == 0;
    let shown = window::show(ctx, &spec, |ui, _footer| match page {
        HelpPage::Shortcuts => shortcuts_body(ui),
        HelpPage::Features => features_body(ui, pages.index),
        HelpPage::About => about_body(ui),
        HelpPage::Licences => licences_body(ui, opening),
    });
    if page == HelpPage::Licences {
        *index = 1;
    } else if let Some(p) = shown.page {
        *index = p;
    }
    if shown.close {
        return Some(HelpAction::Close);
    }
    if shown.back {
        return Some(if page == HelpPage::Licences {
            HelpAction::ToAbout
        } else {
            HelpAction::Back
        });
    }
    if shown.nav_action {
        return Some(HelpAction::ToLicences);
    }
    None
}

// ── Vault Info ────────────────────────────────────────────────────────────────

/// Everything the Vault Info block reports, gathered by its caller (D3).
///
/// Exactly six facts. Last modified, Size on disk and Format version were
/// removed with the Info window, and so was the per-open sampling of the vault
/// file that only existed to produce the last two. Created came back in
/// pre-release pass A (1.7), read from inside the vault rather than from the
/// file.
pub struct VaultInfo {
    /// Notes stored.
    pub notes_used: usize,
    /// The per-vault note limit.
    pub notes_limit: usize,
    /// Contacts stored.
    pub contacts: usize,
    /// The per-vault contact limit.
    pub contacts_limit: usize,
    /// The vault UUID from its header.
    pub uuid: Option<[u8; 16]>,
    /// When the vault was created: `VaultPayload::created_at`, the Unix
    /// timestamp stored **inside** the encrypted vault when it was made — never
    /// a file-system time, which a copy, a restore or a backup tool rewrites.
    /// Zero or negative when the vault does not carry one, shown as `—`.
    pub created_at: i64,
    /// Whether the vault is TPM-bound.
    pub tpm_enabled: bool,
    /// The directory the vault file lives in, as the caller sampled it when
    /// Settings opened. `None` when it does not resolve.
    pub folder: Option<String>,
}

/// The labels of the Vault Info block, in the order they are read: down the
/// first column, then down the second.
///
/// Six since pre-release pass A (1.7 added Created after Vault ID), three a
/// column, so the block is no taller than it was with five.
pub(crate) fn vault_info_items() -> [&'static str; 6] {
    let c = crate::i18n::t();
    [
        c.info_notes_used,
        c.info_contacts,
        c.info_vault_id,
        c.info_created,
        c.info_tpm,
        c.vault_folder_label,
    ]
}

/// The Vault Info block: the six facts in two columns, three each, under a
/// heading.
///
/// Returns `true` when the Vault folder button was pressed. The path is
/// already on egui's own copy channel by then — `Context::copy_text`, which is
/// what arms the 30-second clipboard auto-clear and carries the Windows
/// clipboard-history exclusion — so all the caller owes is the status line.
///
/// The path itself is not shown (D3): the button is the whole control, and its
/// tooltip says what it does.
///
/// `room_right` is the width kept free at the right-hand end of the Vault
/// folder row, for the wipe flame Settings places there (`REL-04`): the button
/// stops that far short of the column's edge, so the two never overlap.
pub(crate) fn vault_info_block(ui: &mut egui::Ui, info: &VaultInfo, room_right: f32) -> bool {
    let on_off = |b: bool| {
        if b {
            crate::i18n::t().info_on
        } else {
            crate::i18n::t().info_off
        }
    };
    let values = [
        format!("{} / {}", info.notes_used, info.notes_limit),
        format!("{} / {}", info.contacts, info.contacts_limit),
        format_uuid_prefix(info.uuid),
        crate::ui::dialogs::local_stamp(info.created_at).unwrap_or_else(|| UNKNOWN.to_owned()),
        on_off(info.tpm_enabled).to_owned(),
    ];
    window::heading(ui, crate::i18n::t().vault_info_heading);
    let mut copied = false;
    ui.columns(2, |cols| {
        for col in cols.iter_mut() {
            col.spacing_mut().item_spacing.y = VAULT_INFO_ROW_GAP;
        }
        let (left, right) = cols.split_at_mut(1);
        let (left, right) = (&mut left[0], &mut right[0]);
        for (key, value) in vault_info_items()[..3].iter().zip(&values[..3]) {
            info_row(left, key, value);
        }
        for (key, value) in vault_info_items()[3..5].iter().zip(&values[3..5]) {
            info_row(right, key, value);
        }
        copied = vault_folder_button(right, info.folder.as_deref(), room_right);
    });
    copied
}

/// Vertical gap between two Vault Info rows.
const VAULT_INFO_ROW_GAP: f32 = 2.0;

/// One Vault Info row: the key in its fixed column, then the value.
fn info_row(ui: &mut egui::Ui, key: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.set_min_height(VAULT_INFO_ROW_H);
        let (rect, _) = ui.allocate_exact_size(
            egui::Vec2::new(VAULT_INFO_KEY_W, VAULT_INFO_ROW_H),
            egui::Sense::hover(),
        );
        ui.painter().text(
            rect.left_center(),
            egui::Align2::LEFT_CENTER,
            key,
            egui::FontId::proportional(window::BODY_FONT),
            GRAY,
        );
        ui.label(RichText::new(value).size(window::BODY_FONT).color(TEXT));
    });
}

/// Width of a Vault Info key.
const VAULT_INFO_KEY_W: f32 = 104.0;
/// Height of one Vault Info row: the Vault folder button's.
pub(crate) const VAULT_INFO_ROW_H: f32 = 18.0;

/// The Vault folder button, in the row of the second column after TPM
/// Protection. Returns `true` when pressed.
///
/// SECURITY: the path goes out through egui's own copy channel —
/// `Context::copy_text`, which is what `PlatformOutput::copied_text` became in
/// egui 0.29 — so `App::ui` arms the 30-second clipboard auto-clear from it.
///
/// # The tooltip (D3)
///
/// Under the pointer, `t().vault_folder_tip` is painted in a small box under the
/// button **on the same frame** the pointer arrives, and is gone on the frame
/// it leaves: no delay, no fade, nothing that blinks. It is painted rather
/// than shown through egui's own tooltip, which waits out
/// `Interaction::tooltip_delay` and opens a popup `Area` of its own. It is
/// painted on the tooltip layer, so the window body's clip rectangle does not
/// cut it off.
fn vault_folder_button(ui: &mut egui::Ui, folder: Option<&str>, room_right: f32) -> bool {
    // The column is justified, so the button would span all of it; it is
    // given the column's width less `room_right` instead.
    let width = (ui.available_width() - room_right).max(VAULT_FOLDER_W);
    let button = ui
        .allocate_ui_with_layout(
            egui::Vec2::new(width, VAULT_INFO_ROW_H),
            egui::Layout::top_down_justified(egui::Align::LEFT),
            |ui| {
                ui.set_max_width(width);
                ui.add_enabled(
                    folder.is_some(),
                    window::action_button(crate::i18n::t().vault_folder_label, None)
                        .min_size(egui::Vec2::new(VAULT_FOLDER_W, VAULT_INFO_ROW_H)),
                )
            },
        )
        .inner;
    if button.hovered() {
        paint_tooltip(ui.ctx(), button.rect, crate::i18n::t().vault_folder_tip);
    }
    match folder {
        Some(folder) if button.clicked() => {
            ui.ctx().copy_text(folder.to_owned());
            true
        }
        _ => false,
    }
}

/// Width of the Vault folder button.
const VAULT_FOLDER_W: f32 = 104.0;

/// The id of the layer [`paint_tooltip`] paints on.
pub(crate) fn tooltip_layer() -> egui::LayerId {
    egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("agamemlock_vault_folder_tip"),
    )
}

/// Paints `text` in a box just under `anchor`, kept inside the screen: a plain
/// fill, a 1 px border and the text, on [`tooltip_layer`]. Nothing animates.
fn paint_tooltip(ctx: &egui::Context, anchor: egui::Rect, text: &str) {
    let painter = ctx.layer_painter(tooltip_layer());
    let galley = painter.layout(
        text.to_owned(),
        egui::FontId::proportional(TOOLTIP_FONT),
        TEXT,
        TOOLTIP_MAX_W,
    );
    let size = galley.size() + egui::Vec2::splat(2.0 * TOOLTIP_PAD);
    let screen = ctx.content_rect();
    let mut min = egui::pos2(anchor.left(), anchor.bottom() + TOOLTIP_GAP);
    if min.y + size.y > screen.bottom() {
        min.y = anchor.top() - TOOLTIP_GAP - size.y;
    }
    min.x = min.x.min(screen.right() - size.x).max(screen.left());
    let rect = egui::Rect::from_min_size(min, size);
    painter.rect(
        rect,
        2.0,
        theme::WINDOW_FIELD_BG,
        egui::Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.min + egui::Vec2::splat(TOOLTIP_PAD), galley, TEXT);
}

/// Size of the tooltip's text: the 10.5 px floor secondary text keeps.
const TOOLTIP_FONT: f32 = 10.5;
/// Widest the tooltip's text runs before it wraps.
const TOOLTIP_MAX_W: f32 = 240.0;
/// Padding inside the tooltip's box.
const TOOLTIP_PAD: f32 = 4.0;
/// Gap between the button and the tooltip.
const TOOLTIP_GAP: f32 = 2.0;

/// Shown in place of a fact the vault cannot supply.
const UNKNOWN: &str = "\u{2014}";

/// The first four bytes of the vault UUID as eight uppercase hex digits.
///
/// Enough to tell two vaults apart in a support conversation, and not the whole
/// identifier — the full UUID keys the vault's failed-attempt counter on disk
/// and has no reason to be on screen.
fn format_uuid_prefix(uuid: Option<[u8; 16]>) -> String {
    uuid.map_or_else(|| UNKNOWN.to_owned(), |id| hex::encode_upper(&id[..4]))
}

// ── Keyboard shortcuts ────────────────────────────────────────────────────────

/// The shortcut table, rendered from `main_window::shortcuts()` itself, in one
/// column (pre-release pass A, 1.3), every entry on one screen.
///
/// Rendering the dispatcher's own list rather than a second copy is why the help
/// can no longer disagree with the actual bindings — and two tests in
/// `main_window` require the table and the dispatcher to agree in both
/// directions.
fn shortcuts_body(ui: &mut egui::Ui) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = SHORTCUT_ROW_GAP;
        for (key, action) in &crate::ui::main_window::shortcuts() {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    egui::Vec2::new(SHORTCUT_KEY_W, 0.0),
                    egui::Layout::left_to_right(egui::Align::Min),
                    |ui| {
                        ui.set_min_width(SHORTCUT_KEY_W);
                        ui.label(
                            RichText::new(*key)
                                .monospace()
                                .size(window::BODY_FONT)
                                .color(GRAY),
                        );
                    },
                );
                ui.add(
                    egui::Label::new(RichText::new(*action).size(window::BODY_FONT).color(TEXT))
                        .wrap(),
                );
            });
        }
    });
    ui.add_space(SHORTCUT_FOOTNOTE_GAP);
    window::text(ui, crate::i18n::t().shortcuts_footnote, GRAY);
}

/// Space between the table and its footnote, on top of the row gap.
const SHORTCUT_FOOTNOTE_GAP: f32 = 6.0;

/// Width of the key column of the shortcut table: "Ctrl+Shift+B" in the
/// monospace body face, and a gap.
const SHORTCUT_KEY_W: f32 = 92.0;
/// Vertical gap between shortcut rows.
const SHORTCUT_ROW_GAP: f32 = 2.0;

// ── Features wiki ─────────────────────────────────────────────────────────────

/// One section of the wiki: a heading, and one row per control in it.
struct WikiSection {
    /// The heading.
    title: &'static str,
    /// `(control, what it does)`, one row each.
    entries: Vec<(&'static str, &'static str)>,
}

/// The reference: the controls and features of the application, one short row
/// each.
///
/// Plain language, and only what the control itself does not already say on
/// screen. `the_features_wiki_documents_every_control` holds the list, and
/// `every_wiki_line_is_one_row` holds each entry to one row.
///
/// Set anew on 2026-12-22 (owner's request: easier to read, still two pages).
/// What two rows used to say about one control is one row now — `[Edit]` /
/// `[Save]`, the search and its Content tick, the countdown and its red last
/// minute — and the rows for the help row and for Vault Info, which only
/// repeated their own screens, gave their place to Tag Names and Delete
/// leftover files, which the wiki did not name.
fn wiki() -> [WikiSection; 6] {
    let c = crate::i18n::t();
    [
        WikiSection {
            title: c.wiki_1_title,
            entries: vec![
                (c.wiki_1_1_label, c.wiki_1_1_text),
                (c.wiki_1_2_label, c.wiki_1_2_text),
                (c.wiki_1_3_label, c.wiki_1_3_text),
                (c.wiki_1_4_label, c.wiki_1_4_text),
            ],
        },
        WikiSection {
            title: c.wiki_2_title,
            entries: vec![
                (c.wiki_2_1_label, c.wiki_2_1_text),
                (c.wiki_2_2_label, c.wiki_2_2_text),
                (c.wiki_2_3_label, c.wiki_2_3_text),
                (c.wiki_2_4_label, c.wiki_2_4_text),
                (c.wiki_2_5_label, c.wiki_2_5_text),
            ],
        },
        WikiSection {
            title: c.wiki_3_title,
            entries: vec![
                (c.wiki_3_1_label, c.wiki_3_1_text),
                (c.wiki_3_2_label, c.wiki_3_2_text),
                (c.wiki_3_3_label, c.wiki_3_3_text),
                (c.wiki_3_4_label, c.wiki_3_4_text),
                (c.wiki_3_5_label, c.wiki_3_5_text),
                // Disclaimer 5 (2026-12-07): one sentence under no term,
                // because it is about the whole exchange rather than one
                // control. `wiki_job` gives a line with an empty term no indent.
                ("", c.wiki_3_note),
            ],
        },
        // In Settings' own order.
        WikiSection {
            title: c.wiki_4_title,
            entries: vec![
                (c.wiki_4_1_label, c.wiki_4_1_text),
                (c.wiki_4_2_label, c.wiki_4_2_text),
                (c.wiki_4_3_label, c.wiki_4_3_text),
                (c.wiki_4_4_label, c.wiki_4_4_text),
                (c.wiki_4_5_label, c.wiki_4_5_text),
                (c.wiki_4_6_label, c.wiki_4_6_text),
                (c.wiki_4_7_label, c.wiki_4_7_text),
                (c.wiki_4_8_label, c.wiki_4_8_text),
                (c.wiki_4_9_label, c.wiki_4_9_text),
            ],
        },
        WikiSection {
            title: c.wiki_5_title,
            entries: vec![
                (c.wiki_5_1_label, c.wiki_5_1_text),
                (c.wiki_5_2_label, c.wiki_5_2_text),
            ],
        },
        // "Status bar" and "Always on" were two sections until pre-release pass A
        // (1.4): one heading fewer is what fits the wiki on two pages.
        WikiSection {
            title: c.wiki_6_title,
            entries: vec![
                (c.wiki_6_1_label, c.wiki_6_1_text),
                (c.wiki_6_2_label, c.wiki_6_2_text),
                (c.wiki_6_3_label, c.wiki_6_3_text),
                (c.wiki_6_4_label, c.wiki_6_4_text),
            ],
        },
    ]
}

/// The wiki's pages: which of [`wiki`]'s sections each one carries, in order.
///
/// Three whole sections a page — a section is never split across two pages —
/// and as many rows on the one as on the other, so both fill the window alike.
/// `the_wiki_pages_fit_and_none_could_take_the_next_section` holds every page to
/// fitting, in every language and at every display scale.
const WIKI_PAGES: [&[usize]; 2] = [&[0, 1, 2], &[3, 4, 5]];

/// Height of one row of the wiki.
const WIKI_ROW_H: f32 = 14.0;
/// Line pitch of the text in a row: the term's 12 px with one pixel of
/// leading, where a plain label at that size takes sixteen.
const WIKI_LINE_H: f32 = window::BODY_FONT + 1.0;
/// Height of a section's heading band.
const WIKI_HEADING_H: f32 = 18.0;
/// Line pitch of the text in a heading band.
const WIKI_HEADING_LINE_H: f32 = window::HEADING_FONT + 2.0;
/// Space above a section that is not the first on its page.
const WIKI_SECTION_GAP: f32 = 5.0;
/// Width of the gold mark at the left-hand end of a heading band.
const WIKI_MARK_W: f32 = 3.0;
/// Space between the left-hand edge of a row or a band and its text.
const WIKI_PAD: f32 = 8.0;
/// Space between the two columns.
const WIKI_COLUMN_GAP: f32 = 12.0;

/// Size of a row's description: the 10.5 px floor secondary text keeps. The
/// term, which names the control, stays at [`window::BODY_FONT`].
pub(crate) const WIKI_TEXT_FONT: f32 = 10.5;

/// One page of the wiki.
fn features_body(ui: &mut egui::Ui, page: usize) {
    if let Some(sections) = WIKI_PAGES.get(page) {
        wiki_sections(ui, sections);
    }
}

/// `sections` of [`wiki`], in order: each a heading on a band of its own, and
/// one row per control in two columns — the control, and what it does. The one
/// function that draws them, so the fit test measures exactly what a page
/// paints.
///
/// Three things tell the features apart (owner's request, 2026-12-22): the
/// descriptions all start in one column, every other row stands on white, and
/// the headings are bands rather than one more line of text. Until then a
/// description began wherever its control's name ended.
fn wiki_sections(ui: &mut egui::Ui, sections: &[usize]) {
    ui.spacing_mut().item_spacing.y = 0.0;
    // Every height on whole device pixels, rounded down (2026-12-19). epaint
    // rounds each row of text to the nearest device pixel, so at a fractional
    // display scale a 13 pt line is laid out taller than 13 pt — 20 px, not
    // 19.5, at 150 % — and over a page's rows that came to more than the page
    // has: the last line was cut off at 150 %, 175 % and 250 % (owner's report,
    // Windows at 150 %). Taken down to a whole pixel, no row is ever taller
    // than its design, at any scale.
    let line_h = whole_pixels_down(ui, WIKI_LINE_H);
    let row_h = whole_pixels_down(ui, WIKI_ROW_H);
    let heading_h = whole_pixels_down(ui, WIKI_HEADING_H);
    let gap = whole_pixels_down(ui, WIKI_SECTION_GAP);
    let wiki = wiki();
    let column = wiki_column(ui, &wiki);

    // Where everything goes, from the top down.
    let left_top = ui.cursor().left_top();
    let width = ui.available_width();
    let mut y = left_top.y;
    let mut take = |height: f32| {
        let at = egui::Rect::from_min_size(egui::pos2(left_top.x, y), egui::vec2(width, height));
        y += height;
        at
    };
    let mut headings = Vec::new();
    let mut rows = Vec::new();
    for (n, section) in sections.iter().filter_map(|i| wiki.get(*i)).enumerate() {
        if n > 0 {
            let _ = take(gap);
        }
        headings.push((take(heading_h), section.title));
        for (row, entry) in section.entries.iter().enumerate() {
            rows.push((take(row_h), *entry, row % 2 == 1));
        }
    }
    let page = egui::Rect::from_min_max(left_top, egui::pos2(left_top.x + width, y));
    ui.allocate_rect(page, egui::Sense::hover());

    // Every band and stripe before any text, so a stripe never covers the tail
    // of a letter in the row above it.
    for (at, _) in &headings {
        ui.painter().rect_filled(*at, 0.0, theme::WINDOW_HEADER_BG);
        let mark = egui::Rect::from_min_size(at.min, egui::vec2(WIKI_MARK_W, at.height()));
        ui.painter().rect_filled(mark, 0.0, theme::GOLD);
    }
    for (at, _, _) in rows.iter().filter(|(_, _, striped)| *striped) {
        ui.painter().rect_filled(*at, 0.0, theme::WINDOW_FIELD_BG);
    }
    let heading_line_h = whole_pixels_down(ui, WIKI_HEADING_LINE_H);
    for (at, title) in headings {
        wiki_label(
            ui,
            at,
            RichText::new(title)
                .size(window::HEADING_FONT)
                .line_height(Some(heading_line_h))
                .color(TEXT)
                .family(egui::FontFamily::Name(theme::FONT_MEDIUM.into())),
        );
    }
    for (at, (term, text), _) in rows {
        let job = wiki_job(ui, term, text, line_h, column);
        wiki_label(ui, at, job);
    }
}

/// How far from the start of a row its description begins: past the widest
/// control name of the whole wiki, so the column is the same on both pages.
fn wiki_column(ui: &egui::Ui, wiki: &[WikiSection]) -> f32 {
    wiki.iter()
        .flat_map(|s| s.entries.iter())
        .map(|(term, _)| term_width(ui, term))
        .fold(0.0, f32::max)
        .ceil()
        + WIKI_COLUMN_GAP
}

/// The width of the control name `term` as the wiki draws it.
fn term_width(ui: &egui::Ui, term: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(term.to_owned(), term_font(), TEXT)
        .size()
        .x
}

/// The font of a control name.
fn term_font() -> egui::FontId {
    egui::FontId::new(
        window::BODY_FONT,
        egui::FontFamily::Name(theme::FONT_MEDIUM.into()),
    )
}

/// `text` as a label inside `rect`, [`WIKI_PAD`] from its left-hand edge and
/// centred in its height by eye: a pixel above the centre of its line, whose
/// room for tails is mostly empty.
fn wiki_label(ui: &mut egui::Ui, rect: egui::Rect, text: impl Into<egui::WidgetText>) {
    let inside = egui::Rect::from_min_max(egui::pos2(rect.left() + WIKI_PAD, rect.top()), rect.max)
        .translate(egui::vec2(0.0, -1.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inside)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().interact_size.y = 0.0;
    child.add(egui::Label::new(text).wrap());
}

/// `points` rounded down to a whole number of device pixels at the scale `ui`
/// is drawn at: the same length at 100 % and 200 %, a fraction of a point less
/// at a fractional scale, and never more.
fn whole_pixels_down(ui: &egui::Ui, points: f32) -> f32 {
    let ppp = ui.ctx().pixels_per_point();
    if ppp > 0.0 {
        // The small allowance keeps a length that is already whole (13 pt at
        // 200 %, 26.000001 px in floating point) from losing a pixel.
        ((points * ppp) + 1e-3).floor() / ppp
    } else {
        points
    }
}

/// The layout of one row, shared with the one-row test: the control, then what
/// it does, starting `column` from the left.
///
/// A line with an empty term is a sentence about the whole section: it starts
/// at the left-hand edge, with no gap where a term would be.
///
/// `line_h` is [`WIKI_LINE_H`] on whole device pixels ([`whole_pixels_down`]).
fn wiki_job(
    ui: &egui::Ui,
    term: &str,
    text: &str,
    line_h: f32,
    column: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        term,
        0.0,
        egui::TextFormat {
            font_id: term_font(),
            line_height: Some(line_h),
            color: TEXT,
            ..Default::default()
        },
    );
    job.append(
        text,
        if term.is_empty() {
            0.0
        } else {
            column - term_width(ui, term)
        },
        egui::TextFormat {
            font_id: egui::FontId::proportional(WIKI_TEXT_FONT),
            line_height: Some(line_h),
            color: GRAY,
            valign: egui::Align::BOTTOM,
            ..Default::default()
        },
    );
    job
}

// ── About ─────────────────────────────────────────────────────────────────────

/// What the application is and what protects it, on one screen, under clear
/// headings (pre-release pass A, 1.5).
///
/// Every sentence is a fact the code or `ARCHITECTURE.md` carries, within that
/// document's honest-claims list (§16): purpose and the no-recovery trade
/// (§1), no network code (§1), what protects the vault and a backup (§5, §5.3),
/// TPM binding as a this-PC restriction rather than a second factor (§5.4), the
/// `.agasec` exchange (§5.5), and the platform, version and licence — the last
/// two read from the package metadata, so they cannot drift from `Cargo.toml`.
/// It names no emergency decryptor: that tool is the owner's, built by CI and
/// never given to users (`REL-01`, 2026-12-06), so About no longer sends anyone
/// to it. The **Licences** button in the navigation row opens the third-party
/// notices. Nothing here is a claim the application
/// cannot back: the hard-coded "Release signature: GPG VALID" it used to show
/// was one (the application verifies no signature of its own), and so was a
/// bare "VirtualLock memory protection", which §16 forbids saying without
/// "only the session key".
fn about_body(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = ABOUT_GAP;
    for (n, (title, text)) in about_sections().iter().enumerate() {
        if n > 0 {
            ui.add_space(ABOUT_SECTION_GAP);
        }
        about_section(ui, title, text);
    }
    ui.add_space(ABOUT_SECTION_GAP);
    window::text(ui, about_footer(), GRAY);
    // What the program is, the password, and the legal line, in the language
    // in use; Licences shows the licence itself.
    let c = crate::i18n::t();
    for line in [c.about_summary, c.about_password, c.about_legal] {
        window::text(ui, line, GRAY);
    }
    // The website and the source repository, on one row. Both are plain text:
    // not a link, not selectable, nothing opens, nothing is copied and nothing
    // is fetched — the program has no network code.
    //
    // The row is exactly one line of text tall, as the navigation row is
    // (`window::show`): at egui's interact height it would be a pixel taller.
    // The height is taken when the row is made, so it is set on the parent; the
    // row is About's last item and nothing after it reads the setting.
    ui.spacing_mut().interact_size.y = 0.0;
    ui.horizontal(|ui| {
        for text in [WEBSITE, "\u{00B7}", SOURCE_URL] {
            ui.add(
                egui::Label::new(RichText::new(text).size(window::BODY_FONT).color(GRAY))
                    .selectable(false)
                    .sense(egui::Sense::empty()),
            );
        }
    });
}

/// The public source repository, shown on About beside the website as plain
/// text, like the website. It is `Cargo.toml`'s
/// `repository`, so the address has one home; `release::SOURCE_URL` pins that
/// field, and `release::every_statement_of_the_licence_agrees` holds this to it.
pub(crate) const SOURCE_URL: &str = env!("CARGO_PKG_REPOSITORY");

/// The product's website, shown under About's footer as plain text — the same
/// in every language, so it is not in the catalogue. It appears nowhere else
/// in the interface and in no Store listing
/// (`tests::the_website_is_plain_text_on_about_alone`).
pub(crate) const WEBSITE: &str = "www.agamemlock.com";

/// Vertical gap between About's lines.
const ABOUT_GAP: f32 = 1.0;
/// Extra space above each About heading but the first.
const ABOUT_SECTION_GAP: f32 = 4.0;

/// About's sections, in order: `(heading, text)`.
fn about_sections() -> [(&'static str, &'static str); 5] {
    let c = crate::i18n::t();
    [
        (c.about_1_title, c.about_1_text),
        (c.about_2_title, c.about_2_text),
        (c.about_3_title, c.about_3_text),
        (c.about_4_title, c.about_4_text),
        (c.about_5_title, c.about_5_text),
    ]
}

/// One About section: its heading in the medium cut at
/// [`window::HEADING_FONT`], inline, then the text — a heading that reads as
/// one without costing a row of its own, which is what fits the page.
fn about_section(ui: &mut egui::Ui, title: &str, text: &str) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        title,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::new(
                window::HEADING_FONT,
                egui::FontFamily::Name(theme::FONT_MEDIUM.into()),
            ),
            color: TEXT,
            ..Default::default()
        },
    );
    job.append(
        text,
        8.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(window::BODY_FONT),
            color: TEXT,
            ..Default::default()
        },
    );
    ui.add(egui::Label::new(job).wrap());
}

/// About's last line: platform, version, licence and author. The version and
/// the licence are the package's own (`CARGO_PKG_VERSION`,
/// `CARGO_PKG_LICENSE`).
fn about_footer() -> String {
    crate::i18n::fill(
        crate::i18n::t().about_footer,
        &[
            ("version", &env!("CARGO_PKG_VERSION")),
            ("licence", &env!("CARGO_PKG_LICENSE")),
        ],
    )
}

// ── Licences ──────────────────────────────────────────────────────────────────

/// The id salt of the licence view's scroll area: its offset is kept under it
/// between frames, and nowhere else.
const LICENCES_SCROLL_SALT: &str = "licences_scroll";

/// The licence view: every row of the notices file ([`crate::notices::lines`]),
/// in the monospace face at [`LICENCE_FONT`] and [`LICENCE_LINE_H`], in one
/// continuous vertical scroll that fills the window body.
///
/// Only the rows in view are laid out and painted (`ScrollArea::show_rows`),
/// each one row of the font's cached layout, so the cost of a frame does not
/// grow with the file. The keyboard moves the view like the wheel does:
/// ↑ / ↓ a row, Page Up / Page Down a screen less one row, Home / End the top
/// and the bottom. `opening` is true on the frame the view opens, which puts it
/// at the top whatever offset it was left at.
fn licences_body(ui: &mut egui::Ui, opening: bool) {
    let lines = crate::notices::lines();
    // Rows sit edge to edge, so row `n` is at exactly `n * LICENCE_LINE_H`.
    ui.spacing_mut().item_spacing.y = 0.0;
    // The id `ScrollArea` keeps its state under: it salts the parent's id with
    // an `IdSalt` of the salt string (egui 0.36, `ScrollArea::show_viewport`).
    // A mismatch would read no offset, and the keyboard would move from the
    // top every time — `tests::the_keyboard_scrolls_the_licence_view` fails.
    let id = ui.make_persistent_id(egui::IdSalt::new(LICENCES_SCROLL_SALT));
    let view = ui.available_height();
    #[allow(clippy::cast_precision_loss)] // a few thousand rows
    let bottom = (LICENCE_LINE_H * lines.len() as f32 - view).max(0.0);
    let offset = egui::scroll_area::State::load(ui.ctx(), id).map_or(0.0, |s| s.offset.y);
    let target = if opening {
        Some(0.0)
    } else {
        licence_key_target(ui, offset, view, bottom)
    };
    let mut area = egui::ScrollArea::vertical()
        .id_salt(LICENCES_SCROLL_SALT)
        .auto_shrink([false; 2]);
    if let Some(target) = target {
        area = area.vertical_scroll_offset(target);
    }
    area.show_rows(ui, LICENCE_LINE_H, lines.len(), |ui, rows| {
        for row in rows {
            let galley = ui.fonts_mut(|f| f.layout_job(licence_job(&lines[row])));
            let (rect, _) = ui.allocate_exact_size(
                egui::vec2(ui.available_width(), LICENCE_LINE_H),
                egui::Sense::hover(),
            );
            ui.painter().galley(rect.min, galley, TEXT);
        }
    });
}

/// Where the licence view's keyboard keys move it from `offset`, or `None`
/// when none was pressed: `view` is the height of the view, `bottom` the
/// largest offset.
fn licence_key_target(ui: &egui::Ui, offset: f32, view: f32, bottom: f32) -> Option<f32> {
    let page = (view - LICENCE_LINE_H).max(LICENCE_LINE_H);
    let target = ui.input(|i| {
        if i.key_pressed(egui::Key::Home) {
            Some(0.0)
        } else if i.key_pressed(egui::Key::End) {
            Some(bottom)
        } else if i.key_pressed(egui::Key::PageDown) {
            Some(offset + page)
        } else if i.key_pressed(egui::Key::PageUp) {
            Some(offset - page)
        } else if i.key_pressed(egui::Key::ArrowDown) {
            Some(offset + LICENCE_LINE_H)
        } else if i.key_pressed(egui::Key::ArrowUp) {
            Some(offset - LICENCE_LINE_H)
        } else {
            None
        }
    })?;
    Some(target.clamp(0.0, bottom))
}

/// The layout of one row of the licence view, shared with the fit test.
pub(crate) fn licence_job(text: &str) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::monospace(LICENCE_FONT),
            line_height: Some(LICENCE_LINE_H),
            color: TEXT,
            ..Default::default()
        },
    );
    job
}

/// Size of the licence text: the 10.5 px floor secondary text keeps, in the
/// monospace face, so [`crate::notices::COLS`] characters always take the same
/// width — inside the body, beside the scrollbar.
pub(crate) const LICENCE_FONT: f32 = 10.5;

/// Line pitch of the licence text.
pub(crate) const LICENCE_LINE_H: f32 = 12.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{ActiveDialog, App, AppScreen};

    /// Window size the whole GUI is laid out for.
    const WIN: egui::Vec2 = egui::Vec2::new(599.0, 414.0);

    /// A packaged (Microsoft Store) build's vault folder: the longest path the
    /// Vault folder button is ever asked to copy.
    const MSIX_FOLDER: &str =
        r"C:\Users\somebody\AppData\Local\Packages\AgamemLock_8wekyb3d8bbwe\LocalState\";

    /// An unlocked application on the main screen, with `dialog` open.
    fn app_with(ctx: &egui::Context, dialog: ActiveDialog) -> App {
        let mut app = App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(1_700_000_000);
        vault
            .add_note([1u8; 16], "Note", "content", 1_700_000_000)
            .unwrap();
        app.selected_note_id = Some(vault.notes[0].id);
        app.vault = Some(vault);
        app.vault_uuid = Some([
            0xA1, 0xB2, 0xC3, 0xD4, 0xE5, 0xF6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16,
        ]);
        app.vault_folder = Some(MSIX_FOLDER.to_owned());
        app.screen = AppScreen::Main;
        app.active_dialog = dialog;
        app
    }

    /// One frame, driven the way `eframe` drives it.
    fn run(ctx: &egui::Context, app: &mut App, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            time: Some(1.0),
            events,
            ..Default::default()
        };
        crate::app::settled(ctx.run_ui(input, |ui| app.show_current_screen(ui)))
    }

    /// Three frames, the last returned: the state settled and measured.
    fn settle(ctx: &egui::Context, app: &mut App) -> egui::FullOutput {
        let _ = run(ctx, app, Vec::new());
        let _ = run(ctx, app, Vec::new());
        run(ctx, app, Vec::new())
    }

    /// Every non-empty text a frame painted, with where.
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

    /// Everything a frame painted, as one string.
    fn painted(out: &egui::FullOutput) -> String {
        texts(out)
            .into_iter()
            .map(|(t, _)| t)
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The help page `page` open on `index`, settled.
    fn help(page: HelpPage, index: usize) -> (egui::Context, App, egui::FullOutput) {
        let ctx = crate::app::test_context();
        let mut app = app_with(&ctx, ActiveDialog::Help);
        app.help_page = page;
        app.dialog_page = index;
        let out = settle(&ctx, &mut app);
        (ctx, app, out)
    }

    /// The rectangle every in-scope window shares, in the main window.
    fn shared_rect() -> egui::Rect {
        let ctx = crate::app::test_context();
        let _ = App::with_context(&ctx, None);
        let mut rect = egui::Rect::NOTHING;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            rect = window::outer_rect(ui.ctx(), window::Placement::FullArea);
        }));
        rect
    }

    // ── The help pages ────────────────────────────────────────────────────────

    /// Every page of every help page is the one rectangle every in-scope window
    /// shares, fits it, and does not scroll (D3: the pages keep their existing
    /// pagination).
    #[test]
    fn every_help_page_is_the_shared_rectangle_and_fits() {
        let shared = shared_rect();
        for page in HelpPage::ALL {
            for index in 0..page_count(page) {
                let (ctx, _, out) = help(page, index);
                let rect = crate::app::window_rect(&ctx, page.label())
                    .unwrap_or_else(|| panic!("{page:?} was never laid out"));
                assert_eq!(rect, shared, "{page:?} page {index}");
                let fit = window::fit_of(&ctx, page.label()).expect("no fit was recorded");
                assert!(fit.fits(), "{page:?} page {index} does not fit: {fit:?}");
                let scrolled = out.shapes.iter().any(|clipped| match &clipped.shape {
                    egui::epaint::Shape::Rect(r) => {
                        r.rect.width() > 0.0 && r.rect.width() <= 12.0 && r.rect.height() > 80.0
                    }
                    _ => false,
                });
                assert!(!scrolled, "{page:?} page {index} scrolls");
            }
        }
    }

    /// Each help page has `← Back` (to Settings) and `✕`, and is titled by the
    /// button that opened it.
    #[test]
    fn every_help_page_has_back_and_close_and_its_own_title() {
        assert_eq!(HelpPage::ALL.len(), 3);
        for page in HelpPage::ALL {
            let (_, _, out) = help(page, 0);
            let all = painted(&out);
            assert!(all.contains(page.label()), "{page:?}: {all}");
            assert!(
                all.contains(crate::i18n::t().back_label),
                "{page:?} has no Back"
            );
        }
        assert_eq!(
            HelpPage::ALL.map(HelpPage::label),
            ["Shortcuts", "Features Wiki", "About"]
        );
    }

    /// `← Back` returns to Settings in the same flow — nothing is wiped — and
    /// `✕` closes the window.
    #[test]
    fn back_goes_to_settings_and_close_closes() {
        let (ctx, mut app, out) = help(HelpPage::About, 0);
        let back = texts(&out)
            .into_iter()
            .find(|(t, _)| t == crate::i18n::t().back_label)
            .expect("Back was painted")
            .1
            .center();
        app.settings_autolock = 5;
        let press = |pressed| egui::Event::PointerButton {
            pos: back,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = run(&ctx, &mut app, vec![egui::Event::PointerMoved(back)]);
        let _ = run(&ctx, &mut app, vec![press(true)]);
        let _ = run(&ctx, &mut app, vec![press(false)]);
        assert_eq!(app.active_dialog, ActiveDialog::Settings);
        // Back re-enters Settings through the one function that sets it up.
        assert_eq!(app.settings_autolock, 15);

        let (ctx, mut app, _) = help(HelpPage::Shortcuts, 0);
        let _ = run(
            &ctx,
            &mut app,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        assert_eq!(app.active_dialog, ActiveDialog::None);
    }

    /// A page that fits one screen shows no page control; the wiki opens on
    /// its first page with one (decision 24).
    #[test]
    fn the_page_control_is_shown_only_for_content_that_needs_it() {
        for page in [HelpPage::Shortcuts, HelpPage::About] {
            assert_eq!(page_count(page), 1);
            let all = painted(&help(page, 0).2);
            assert!(!all.contains("1/1"), "{page:?} shows a page control");
            assert!(!all.contains('\u{2039}'), "{page:?} shows a page arrow");
        }
        let first = painted(&help(HelpPage::Features, 0).2);
        assert!(
            first.contains(&format!("1/{}", WIKI_PAGES.len())),
            "{first}"
        );
    }

    // ── About ─────────────────────────────────────────────────────────────────

    /// About is one screen with clear headings, and every fact 1.5 asks for:
    /// purpose, offline, what protects the vault and backups, TPM binding,
    /// secure exchange, platform, version and licence — and, since `REL-01`
    /// (2026-12-06), no emergency decryptor: the "Emergency recovery" section
    /// and its plaintext warning were removed intentionally, because that tool
    /// is the owner's and is never given to users.
    ///
    /// Replaces the old `about_is_one_screen_with_every_section`
    /// (intentionally, pre-release pass A): that test required "no version
    /// string" and the old Security list (VirtualLock, screenshot prevention,
    /// panic wipe); 1.5 asks for the version, and the list is replaced by the
    /// sections below.
    #[test]
    fn about_is_one_screen_with_every_required_fact() {
        let (ctx, _, out) = help(HelpPage::About, 0);
        let fit = window::fit_of(&ctx, HelpPage::About.label()).expect("About records its fit");
        assert!(fit.fits(), "{fit:?}");
        let all = painted(&out);
        for heading in [
            "What it is",
            "Offline",
            "Vault and backups",
            "TPM binding",
            "Secure exchange",
        ] {
            // Each heading starts its own paragraph, in the heading face.
            let shape = out
                .shapes
                .iter()
                .find_map(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) if t.galley.text().starts_with(heading) => {
                        Some(t.clone())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no paragraph starts with {heading:?}: {all}"));
            let first = &shape.galley.job.sections[0];
            assert!(
                (first.format.font_id.size - window::HEADING_FONT).abs() < 0.01,
                "{heading}"
            );
            assert_eq!(
                shape
                    .galley
                    .job
                    .text
                    .get(first.byte_range.start.0..first.byte_range.end.0),
                Some(heading)
            );
        }
        for fact in [
            "nobody can recover",
            "No network code",
            "Argon2id",
            "XChaCha20-Poly1305",
            "recovery code",
            "neither opens it alone",
            "TPM 2.0",
            "not a second factor",
            ".agasec",
            "X25519",
            "Ed25519",
            "Windows 10/11",
            concat!("Version ", env!("CARGO_PKG_VERSION")),
            concat!("Licence: ", env!("CARGO_PKG_LICENSE")),
            "Author: Roman Ivat",
            "Licences",
            "The program does not go online.",
            "Only you know the password, and nobody can recover it.",
            "Free of charge, GPL-3.0.",
            "\u{201C}as is\u{201D}, without an independent audit",
        ] {
            assert!(all.contains(fact), "About does not say {fact:?}: {all}");
        }
    }

    /// No About text, in any language, names the emergency decryptor or
    /// promises a way to run it: it is an owner-only tool (`REL-01`).
    /// Replaces `the_decryptor_warning_is_in_the_danger_colour` (intentionally:
    /// the warning went with the section it was under).
    #[test]
    fn about_names_no_decryptor_in_any_language() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let lower = painted(&help(HelpPage::About, 0).2).to_lowercase();
            for banned in ["agamemlock-decrypt", "--vault"] {
                assert!(!lower.contains(banned), "{lang:?}: About says {banned:?}");
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// Nothing on About is a claim ARCHITECTURE.md's honest-claims list (§16)
    /// forbids, or one the application cannot back (1.5: "no marketing").
    #[test]
    fn about_makes_no_claim_the_product_cannot_back() {
        let lower = painted(&help(HelpPage::About, 0).2).to_lowercase();
        for banned in [
            "gpg valid",
            "release signature",
            "virtuallock",
            "memory-locked",
            "always on",
            "never lost",
            "autosave",
            "dead drop",
            "deniab",
            "second factor at unlock",
            "tested",
            "military",
            "unbreakable",
            "reproducible",
        ] {
            assert!(!lower.contains(banned), "About says {banned:?}");
        }
    }

    /// The website and the repository share one row of About in every language,
    /// inside the one screen, and both are plain text (owner's decision,
    /// 2026-12-22): dragging across either, a double click and a copy select
    /// nothing, copy nothing, open nothing and change no cursor.
    #[test]
    fn the_addresses_on_about_are_not_selected_copied_or_opened() {
        assert!(SOURCE_URL.starts_with("https://github.com/"));
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let (ctx, mut app, out) = help(HelpPage::About, 0);
            let fit = window::fit_of(&ctx, crate::i18n::t().help_about).expect("fit recorded");
            assert!(fit.fits(), "{lang:?}: About does not fit: {fit:?}");
            let at = |needle: &str| {
                texts(&out)
                    .into_iter()
                    .find(|(t, _)| t == needle)
                    .unwrap_or_else(|| panic!("{lang:?}: About does not show {needle:?}"))
                    .1
            };
            let (site, url) = (at(WEBSITE), at(SOURCE_URL));
            assert!(
                url.left() >= site.right() && (url.center().y - site.center().y).abs() < 1.0,
                "{lang:?}: the address is not on the website's row, after it"
            );
            assert!(
                url.bottom() <= fit.body.bottom() + 0.5 && url.right() <= fit.body.right() + 0.5,
                "{lang:?}: the address is off the screen"
            );
            for (what, rect) in [(WEBSITE, site), (SOURCE_URL, url)] {
                let y = rect.center().y;
                let (from, to) = (
                    egui::pos2(rect.left() + 0.5, y),
                    egui::pos2(rect.right() - 0.5, y),
                );
                let button = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::default(),
                };
                for events in [
                    vec![egui::Event::PointerMoved(from)],
                    vec![button(from, true)],
                    vec![egui::Event::PointerMoved(to)],
                    vec![button(to, false)],
                    vec![button(to, true)],
                    vec![button(to, false)],
                    vec![egui::Event::Copy],
                    vec![],
                ] {
                    let out = run(&ctx, &mut app, events);
                    assert_eq!(
                        out.platform_output.cursor_icon,
                        egui::CursorIcon::Default,
                        "{lang:?}: {what} changes the cursor"
                    );
                    assert!(
                        out.platform_output.commands.is_empty(),
                        "{lang:?}: {what} asked the platform for {:?}",
                        out.platform_output.commands
                    );
                }
            }
            assert_eq!(app.active_dialog, ActiveDialog::Help, "{lang:?}");
            assert_eq!(app.help_page, HelpPage::About, "{lang:?}");
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// The website is on About in every language, identical, under the footer
    /// and inside the one screen; it is plain text — hovering, clicking and
    /// double-clicking it open nothing, change no cursor and copy nothing —
    /// and it is nowhere else: not in any catalogue, not in a Store listing,
    /// not in the privacy text, and in the sources only here.
    #[test]
    fn the_website_is_plain_text_on_about_alone() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let (ctx, mut app, out) = help(HelpPage::About, 0);
            let fit = window::fit_of(&ctx, crate::i18n::t().help_about).expect("fit recorded");
            assert!(fit.fits(), "{lang:?}: About does not fit: {fit:?}");
            let site = texts(&out)
                .into_iter()
                .find(|(t, _)| t == WEBSITE)
                .unwrap_or_else(|| panic!("{lang:?}: About does not show {WEBSITE}"))
                .1;
            let footer = texts(&out)
                .into_iter()
                .find(|(t, _)| *t == about_footer())
                .expect("the footer is painted")
                .1;
            assert!(
                site.top() >= footer.bottom(),
                "{lang:?}: not under the footer"
            );
            assert!(
                site.bottom() <= fit.body.bottom() + 0.5,
                "{lang:?}: off the screen"
            );
            let at = site.center();
            let button = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            let mut outs = vec![run(&ctx, &mut app, vec![egui::Event::PointerMoved(at)])];
            for _ in 0..2 {
                outs.push(run(&ctx, &mut app, vec![button(true)]));
                outs.push(run(&ctx, &mut app, vec![button(false)]));
            }
            for out in &outs {
                assert_eq!(
                    out.platform_output.cursor_icon,
                    egui::CursorIcon::Default,
                    "{lang:?}: the website changes the cursor"
                );
                assert!(
                    out.platform_output.commands.is_empty(),
                    "{lang:?}: the website asked the platform for {:?}",
                    out.platform_output.commands
                );
            }
            assert_eq!(app.active_dialog, ActiveDialog::Help, "{lang:?}");
            assert_eq!(app.help_page, HelpPage::About, "{lang:?}");
            for (key, forms) in lang.catalogue().entries() {
                for form in forms {
                    assert!(
                        !form.to_lowercase().contains("agamemlock.com"),
                        "{lang:?}: `{key}` names the website"
                    );
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        for rel in ["packaging/STORE_LISTING.md", "packaging/PRIVACY.md"] {
            let text = std::fs::read_to_string(root.join(rel)).expect("readable");
            assert!(
                !text.to_lowercase().contains("agamemlock.com"),
                "{rel} names the website"
            );
        }
        let mut found = Vec::new();
        for (rel, source) in [
            ("ui/info_screen.rs", include_str!("info_screen.rs")),
            ("ui/main_window.rs", include_str!("main_window.rs")),
            ("ui/dialogs.rs", include_str!("dialogs.rs")),
            ("ui/lock_screen.rs", include_str!("lock_screen.rs")),
            ("ui/window.rs", include_str!("window.rs")),
            ("ui/identity_dialog.rs", include_str!("identity_dialog.rs")),
            ("ui/note_list.rs", include_str!("note_list.rs")),
            ("ui/note_editor.rs", include_str!("note_editor.rs")),
            ("app.rs", include_str!("../app.rs")),
            ("main.rs", include_str!("../main.rs")),
        ] {
            let gated = crate::release::cfg_test_lines(source);
            for (line, _) in source.lines().zip(&gated).filter(|(_, g)| !**g) {
                if line.contains("agamemlock.com") {
                    found.push((rel, line.trim().to_owned()));
                }
            }
        }
        assert_eq!(
            found,
            vec![(
                "ui/info_screen.rs",
                format!("pub(crate) const WEBSITE: &str = \"{WEBSITE}\";")
            )],
            "the website is written somewhere other than About's constant"
        );
    }

    // ── Licences ──────────────────────────────────────────────────────────────

    /// Presses the painted text `label` in `app`, the way a pointer does.
    fn press(ctx: &egui::Context, app: &mut App, out: &egui::FullOutput, label: &str) {
        let at = texts(out)
            .into_iter()
            .rfind(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} was never painted"))
            .1
            .center();
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = run(ctx, app, vec![egui::Event::PointerMoved(at)]);
        let _ = run(ctx, app, vec![button(true)]);
        let _ = run(ctx, app, vec![button(false)]);
    }

    /// The rows of the licence view on screen in `out`, top to bottom: the
    /// notices' own lines, painted inside the view's clip.
    fn licence_rows_in_view(out: &egui::FullOutput) -> Vec<String> {
        let mut rows: Vec<(f32, String)> = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::epaint::Shape::Text(t) if !t.galley.is_empty() => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2());
                    let line = t.galley.text().to_owned();
                    let inside = c.clip_rect.intersects(rect)
                        && rect.height() > 0.0
                        && c.clip_rect.top() <= rect.top() + 1.0
                        && rect.bottom() <= c.clip_rect.bottom() + 1.0;
                    (inside && crate::notices::lines().contains(&line))
                        .then_some((rect.top(), line))
                }
                _ => None,
            })
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, l)| l).collect()
    }

    /// The index in the notices of the first row in view.
    fn first_row(out: &egui::FullOutput) -> usize {
        let rows = licence_rows_in_view(out);
        let first = rows.first().expect("no licence row in view");
        // Rows repeat (blank lines, rules), so match the whole run in view.
        let lines = crate::notices::lines();
        (0..lines.len())
            .find(|&i| lines[i..].iter().take(rows.len()).eq(rows.iter()))
            .unwrap_or_else(|| panic!("the rows in view are not a run of the notices: {first:?}"))
    }

    /// A key press, then two quiet frames.
    fn key(ctx: &egui::Context, app: &mut App, key: egui::Key) -> egui::FullOutput {
        let _ = run(
            ctx,
            app,
            vec![egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::default(),
            }],
        );
        settle(ctx, app)
    }

    /// How many rows the view shows at once.
    fn rows_in_view(out: &egui::FullOutput) -> usize {
        licence_rows_in_view(out).len()
    }

    /// The handle of the licence view's scrollbar: of the narrow rectangles
    /// inside the window `within` — the track and the handle on it — the
    /// shorter.
    fn scrollbar(out: &egui::FullOutput, within: egui::Rect) -> Option<egui::Rect> {
        out.shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::epaint::Shape::Rect(r)
                    if within.contains_rect(r.rect)
                        && r.rect.width() > 0.0
                        && r.rect.width() <= 12.0
                        && r.rect.height() > 8.0 =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .min_by(|a, b| a.height().total_cmp(&b.height()))
    }

    /// About's Licences button opens the licence view at its top, in the same
    /// window, with no page control; its `← Back` returns to About, and `✕`
    /// closes.
    #[test]
    fn the_licences_button_opens_the_notices_and_back_returns_to_about() {
        let (ctx, mut app, out) = help(HelpPage::About, 0);
        press(&ctx, &mut app, &out, crate::i18n::t().help_licences);
        assert_eq!(app.active_dialog, ActiveDialog::Help);
        assert_eq!(app.help_page, HelpPage::Licences);
        let out = settle(&ctx, &mut app);
        let all = painted(&out);
        assert!(all.contains("third-party notices"), "{all}");
        assert_eq!(first_row(&out), 0, "the view did not open at the top");
        // No page control: no "X/N", no arrows.
        assert!(
            !all.contains('\u{2039}') && !all.contains('\u{203A}'),
            "{all}"
        );
        assert!(!all.contains("1/"), "{all}");
        assert_eq!(
            crate::app::window_rect(&ctx, HelpPage::Licences.label()),
            Some(shared_rect())
        );
        press(&ctx, &mut app, &out, crate::i18n::t().back_label);
        assert_eq!(app.active_dialog, ActiveDialog::Help);
        assert_eq!(app.help_page, HelpPage::About);

        let (ctx, mut app, _) = help(HelpPage::Licences, 0);
        let _ = key(&ctx, &mut app, egui::Key::Escape);
        assert_eq!(app.active_dialog, ActiveDialog::None);
    }

    /// Every row of the licence view fits the width of the window body beside
    /// the scrollbar, at the font the view paints with, so nothing is cut and
    /// nothing scrolls sideways; and the view itself fits the window in every
    /// position — top, middle, bottom.
    #[test]
    fn every_licence_line_fits_the_window_width() {
        let ctx = crate::app::test_context();
        let _ = App::with_context(&ctx, None);
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
            ..Default::default()
        };
        let _ = crate::app::settled(ctx.run_ui(input, |ui| {
            let body = window::layout(
                window::outer_rect(ui.ctx(), window::Placement::FullArea),
                window::Nav::Sub {
                    back: true,
                    step: None,
                },
                false,
                true,
            )
            .body;
            let bar = ui.spacing().scroll.allocated_width();
            let width = body.width() - bar;
            let widest = "M".repeat(crate::notices::COLS);
            for line in crate::notices::lines().iter().chain([&widest]) {
                let size = ui.fonts_mut(|f| f.layout_job(licence_job(line)).size());
                assert!(
                    size.x <= width + 0.5,
                    "{line:?} is {} wide in a view {width} wide",
                    size.x
                );
                assert!(size.y <= LICENCE_LINE_H + 0.5, "{line:?} is {size:?}");
            }
        }));
        let (ctx, mut app, _) = help(HelpPage::Licences, 0);
        for k in [egui::Key::PageDown, egui::Key::End, egui::Key::Home] {
            let _ = key(&ctx, &mut app, k);
            let fit = window::fit_of(&ctx, HelpPage::Licences.label()).expect("fit recorded");
            assert!(fit.fits(), "after {k:?}: {fit:?}");
        }
    }

    /// The keyboard moves the view: ↓ / ↑ one row, Page Down / Page Up one
    /// screen less a row, End to the last row, Home back to the first. The
    /// view never goes past either end.
    #[test]
    fn the_keyboard_scrolls_the_licence_view() {
        let (ctx, mut app, out) = help(HelpPage::Licences, 0);
        let total = crate::notices::lines().len();
        let screen = rows_in_view(&out);
        assert!(screen > 10 && screen < total, "{screen} rows in view");
        assert_eq!(first_row(&out), 0);
        // Up at the top stays at the top.
        assert_eq!(first_row(&key(&ctx, &mut app, egui::Key::ArrowUp)), 0);
        assert_eq!(first_row(&key(&ctx, &mut app, egui::Key::ArrowDown)), 1);
        assert_eq!(first_row(&key(&ctx, &mut app, egui::Key::ArrowUp)), 0);
        let page = first_row(&key(&ctx, &mut app, egui::Key::PageDown));
        assert!(
            page + 2 >= screen - 1 && page <= screen,
            "Page Down moved {page} rows with {screen} in view"
        );
        assert_eq!(first_row(&key(&ctx, &mut app, egui::Key::PageUp)), 0);
        let out = key(&ctx, &mut app, egui::Key::End);
        let rows = licence_rows_in_view(&out);
        assert_eq!(
            rows.last(),
            crate::notices::lines().last(),
            "End does not show the last row"
        );
        // Down at the bottom stays at the bottom.
        let end = first_row(&out);
        assert_eq!(first_row(&key(&ctx, &mut app, egui::Key::ArrowDown)), end);
        assert_eq!(first_row(&key(&ctx, &mut app, egui::Key::Home)), 0);
    }

    /// The open licence view, driven a frame at a time on a clock that
    /// advances 1/60 s a frame, as eframe would run it: smooth scrolling only
    /// moves while time passes.
    struct LicenceDriver {
        ctx: egui::Context,
        app: App,
        body: egui::Rect,
        clock: f64,
    }

    impl LicenceDriver {
        /// Licences open, the pointer resting over the middle of the view.
        fn open() -> Self {
            let (ctx, app, _) = help(HelpPage::Licences, 0);
            let body = crate::app::window_rect(&ctx, HelpPage::Licences.label())
                .expect("the window was laid out");
            let mut driver = Self {
                ctx,
                app,
                body,
                clock: 2.0,
            };
            let over = driver.body.center();
            let _ = driver.settle(vec![egui::Event::PointerMoved(over)]);
            driver
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            self.clock += 1.0 / 60.0;
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                time: Some(self.clock),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            crate::app::settled(self.ctx.run_ui(input, |ui| app.show_current_screen(ui)))
        }

        /// One frame with `events`, then a second of frames without any.
        fn settle(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
            let mut out = self.frame(events);
            for _ in 0..60 {
                out = self.frame(Vec::new());
            }
            out
        }
    }

    fn wheel(unit: egui::MouseWheelUnit, y: f32, phase: egui::TouchPhase) -> egui::Event {
        egui::Event::MouseWheel {
            unit,
            delta: egui::vec2(0.0, y),
            phase,
            modifiers: egui::Modifiers::default(),
        }
    }

    /// The mouse wheel moves the view, three notches at a time in lines, and
    /// stops at the top.
    #[test]
    fn the_wheel_scrolls_the_licence_view() {
        let mut d = LicenceDriver::open();
        let line = egui::MouseWheelUnit::Line;
        let out = d.settle(vec![wheel(line, -3.0, egui::TouchPhase::Move)]);
        assert!(first_row(&out) > 0, "the wheel did not move the view");
        let out = d.settle(vec![wheel(line, 300.0, egui::TouchPhase::Move)]);
        assert_eq!(first_row(&out), 0, "the wheel went past the top");
    }

    /// The touchpad — the same wheel event, in points — moves the view: a
    /// two-finger gesture one event a frame with its phases, and, as a Windows
    /// precision touchpad reports it through winit, the same moves without them.
    #[test]
    fn the_touchpad_scrolls_the_licence_view() {
        let mut d = LicenceDriver::open();
        let point = egui::MouseWheelUnit::Point;
        let _ = d.frame(vec![wheel(point, 0.0, egui::TouchPhase::Start)]);
        for _ in 0..10 {
            let _ = d.frame(vec![wheel(point, -6.0, egui::TouchPhase::Move)]);
        }
        let out = d.settle(vec![wheel(point, 0.0, egui::TouchPhase::End)]);
        let gesture = first_row(&out);
        assert!(gesture > 0, "the touchpad did not move the view");
        for _ in 0..10 {
            let _ = d.frame(vec![wheel(point, -6.0, egui::TouchPhase::Move)]);
        }
        let out = d.settle(Vec::new());
        assert!(
            first_row(&out) > gesture,
            "phase-less touchpad moves did not move the view"
        );
    }

    /// Pressing the scrollbar's handle and dragging it down 120 px moves the
    /// view by more than a screen.
    #[test]
    fn the_scrollbar_scrolls_the_licence_view() {
        let mut d = LicenceDriver::open();
        let out = d.settle(Vec::new());
        assert_eq!(first_row(&out), 0);
        let screen = rows_in_view(&out);
        let handle = scrollbar(&out, d.body).expect("the licence view has a scrollbar");
        let from = handle.center();
        let to = from + egui::vec2(0.0, 120.0);
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = d.frame(vec![egui::Event::PointerMoved(from)]);
        let _ = d.frame(vec![button(from, true)]);
        for step in 1..=6u8 {
            let at = from + (to - from) * (f32::from(step) / 6.0);
            let _ = d.frame(vec![egui::Event::PointerMoved(at)]);
        }
        let _ = d.frame(vec![button(to, false)]);
        let dragged = first_row(&d.settle(Vec::new()));
        assert!(
            dragged > screen,
            "dragging the scrollbar 120 px moved the view only {dragged} rows"
        );
    }

    /// The view opens at the top every time: left at the bottom, closed, and
    /// opened again from About, it shows the first row.
    #[test]
    fn the_licence_view_opens_at_the_top_every_time() {
        let (ctx, mut app, _) = help(HelpPage::Licences, 0);
        let out = key(&ctx, &mut app, egui::Key::End);
        assert!(first_row(&out) > 0);
        // Back to About, then Licences again.
        press(&ctx, &mut app, &out, crate::i18n::t().back_label);
        assert_eq!(app.help_page, HelpPage::About);
        let out = settle(&ctx, &mut app);
        press(&ctx, &mut app, &out, crate::i18n::t().help_licences);
        assert_eq!(app.help_page, HelpPage::Licences);
        assert_eq!(first_row(&settle(&ctx, &mut app)), 0);
        // And after the window was closed and the flow opened again.
        let _ = key(&ctx, &mut app, egui::Key::End);
        let _ = key(&ctx, &mut app, egui::Key::Escape);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        app.active_dialog = ActiveDialog::Help;
        app.help_page = HelpPage::About;
        app.dialog_page = 0;
        let out = settle(&ctx, &mut app);
        press(&ctx, &mut app, &out, crate::i18n::t().help_licences);
        assert_eq!(first_row(&settle(&ctx, &mut app)), 0);
    }

    /// About's **Licences** and `← Back` beside it are each underlined while the
    /// pointer is over them, and only then (owner's decisions, 2026-12-19 and
    /// 2026-12-22): a filled one-pixel row, on the pixel grid, spanning the
    /// label, at the bottom of its text.
    #[test]
    fn licences_and_back_are_underlined_under_the_pointer_and_only_there() {
        let underline_under = |out: &egui::FullOutput, label: egui::Rect| {
            out.shapes.iter().any(|c| match &c.shape {
                egui::epaint::Shape::Rect(r) => {
                    (r.rect.height() - 1.0).abs() < 0.01
                        && r.fill == theme::TEXT_DIM
                        && (r.rect.left() - label.left()).abs() <= 1.0
                        && (r.rect.right() - label.right()).abs() <= 1.0
                        && (r.rect.bottom() - label.bottom()).abs() <= 1.0
                        && (r.rect.min.y - r.rect.min.y.round()).abs() < 0.01
                }
                _ => false,
            })
        };
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let c = crate::i18n::t();
            let (ctx, mut app, out) = help(HelpPage::About, 0);
            let at = |out: &egui::FullOutput, needle: &str| {
                texts(out)
                    .into_iter()
                    .find(|(t, _)| t == needle)
                    .map_or_else(
                        || panic!("{lang:?}: {needle} was never painted"),
                        |(_, r)| r,
                    )
            };
            let licences = at(&out, c.help_licences);
            assert!(
                !underline_under(&out, licences),
                "{lang:?}: underlined with no pointer over it"
            );
            let _ = run(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(licences.center())],
            );
            let out = settle(&ctx, &mut app);
            assert!(
                underline_under(&out, at(&out, c.help_licences)),
                "{lang:?}: not underlined under the pointer"
            );
            // `← Back` under the pointer: Licences loses it, Back gains it.
            let back = at(&out, c.back_label);
            assert!(!underline_under(&out, back), "{lang:?}");
            let _ = run(
                &ctx,
                &mut app,
                vec![egui::Event::PointerMoved(back.center())],
            );
            let out = settle(&ctx, &mut app);
            assert!(
                !underline_under(&out, at(&out, c.help_licences)),
                "{lang:?}"
            );
            assert!(underline_under(&out, at(&out, c.back_label)), "{lang:?}");
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// The licence view's chrome is translated in every language — its title
    /// is the catalogue's, as is the button that opens it — while the notices
    /// themselves stay in their original English; the view is the same
    /// rectangle, opens on the same first row and scrolls to the same last
    /// row in every language, Japanese included.
    #[test]
    fn the_licence_pages_chrome_is_translated_and_the_text_is_not() {
        let mut shown: Option<(Vec<String>, Vec<String>)> = None;
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let c = crate::i18n::t();
            assert_eq!(HelpPage::Licences.label(), c.help_licences);
            let (ctx, _, out) = help(HelpPage::About, 0);
            let about = painted(&out);
            assert!(about.contains(c.help_licences), "{lang:?}: {about}");
            let fit = window::fit_of(&ctx, c.help_about).expect("fit recorded");
            assert!(fit.fits(), "{lang:?}: About does not fit: {fit:?}");
            let (ctx, mut app, out) = help(HelpPage::Licences, 0);
            let all = painted(&out);
            assert!(all.contains(c.help_licences), "{lang:?}: {all}");
            assert!(all.contains(c.back_label), "{lang:?}: {all}");
            assert!(all.contains("third-party notices"), "{lang:?}: {all}");
            let fit = window::fit_of(&ctx, c.help_licences).expect("fit recorded");
            assert!(fit.fits(), "{lang:?}: {fit:?}");
            assert_eq!(
                crate::app::window_rect(&ctx, c.help_licences),
                Some(shared_rect()),
                "{lang:?}"
            );
            let top = licence_rows_in_view(&out);
            let bottom = licence_rows_in_view(&key(&ctx, &mut app, egui::Key::End));
            match &shown {
                None => shown = Some((top, bottom)),
                Some((t, b)) => {
                    assert_eq!(&top, t, "{lang:?}: a different first screen");
                    assert_eq!(&bottom, b, "{lang:?}: a different last screen");
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// The view's cost does not grow with the file or with the position: a
    /// frame lays out and paints only the rows in view. Measured on the frames
    /// of a scroll from top to bottom a screen at a time; the timing printed is
    /// this platform's (debug build, CPU tessellation not included), and the
    /// bound is a regression trip-wire, not a performance claim.
    #[test]
    fn the_licence_view_paints_only_the_rows_in_view() {
        let (ctx, mut app, out) = help(HelpPage::Licences, 0);
        let screen = rows_in_view(&out);
        let total = crate::notices::lines().len();
        let painted_rows = |out: &egui::FullOutput| {
            texts(out)
                .iter()
                .filter(|(t, _)| crate::notices::lines().contains(t))
                .count()
        };
        // `show_rows` lays out the rows in view and one beyond.
        assert!(
            painted_rows(&out) <= screen + 2,
            "{} painted",
            painted_rows(&out)
        );
        let mut frames = Vec::new();
        let mut pages = 0;
        loop {
            let start = std::time::Instant::now();
            let out = run(
                &ctx,
                &mut app,
                vec![egui::Event::Key {
                    key: egui::Key::PageDown,
                    physical_key: Some(egui::Key::PageDown),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::default(),
                }],
            );
            frames.push(start.elapsed());
            assert!(
                painted_rows(&out) <= screen + 2,
                "page {pages}: too many rows"
            );
            pages += 1;
            if licence_rows_in_view(&out).last() == crate::notices::lines().last() {
                break;
            }
            assert!(pages <= total, "Page Down never reached the end");
        }
        frames.sort();
        let median = frames[frames.len() / 2];
        let worst = frames[frames.len() - 1];
        println!(
            "licence view: {total} rows, {screen} in view, {pages} Page Downs to the end; \
             frame median {median:?}, worst {worst:?}"
        );
        assert!(
            median < std::time::Duration::from_millis(250),
            "a licence frame takes {median:?}"
        );
    }

    // ── Features Wiki ─────────────────────────────────────────────────────────

    /// Every control on the list has its row: shortening removes words, not
    /// controls. Set anew with the wiki on 2026-12-22 (see [`wiki`]).
    #[test]
    fn the_features_wiki_documents_every_control() {
        let wiki = wiki();
        let terms: Vec<&str> = wiki
            .iter()
            .flat_map(|s| s.entries.iter().map(|(t, _)| *t))
            .collect();
        for control in [
            "[+]  New note",
            "[\u{1F50D}]  Search",
            "[\u{21C5}]  Sort",
            "[\u{1F5D1}]  Delete",
            "Viewing",
            "[Edit] / [Save]",
            "[\u{21A9}] [\u{21AA}]  Undo, Redo",
            "Right-click menu",
            "Unsaved Changes",
            "Send",
            "Get",
            "My Identity",
            "Contacts",
            "Add Contact",
            "Auto-lock",
            "Master Password",
            "TPM Protection",
            "Tag Names",
            "Screen capture",
            "Backup vault",
            "Restore vault",
            "Delete leftover files",
            "The flame",
            "[\u{1F512}]  Lock",
            "Auto-lock countdown",
            "Clipboard",
            "Wrong password",
        ] {
            assert!(terms.contains(&control), "{control} is undocumented");
        }
        let all = wiki
            .iter()
            .flat_map(|s| s.entries.iter().map(|(_, t)| *t))
            .collect::<Vec<_>>()
            .join(" ");
        for fact in [
            "up to 999",
            "tick Content",
            "red in the last minute",
            "30 seconds",
            "eight hours",
            "not an idle timer",
            "recovery code",
        ] {
            assert!(all.contains(fact), "{fact:?} is missing from the wiki");
        }
        // There is no Info window to send anyone to.
        assert!(!all.contains("Info \u{2192}"), "{all}");
    }

    /// One short line per control: every wiki entry is one row at the window's
    /// width in every language, and the wiki is paged by whole sections.
    ///
    /// Every language since 2026-12-19: the check was English's alone, and the
    /// row count is what the page fit below is built on.
    #[test]
    fn every_wiki_line_is_one_row() {
        assert_eq!(page_count(HelpPage::Features), WIKI_PAGES.len());
        let order: Vec<usize> = WIKI_PAGES.iter().flat_map(|p| p.iter().copied()).collect();
        assert_eq!(
            order,
            (0..wiki().len()).collect::<Vec<_>>(),
            "every section once, in order"
        );
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let ctx = crate::app::test_context();
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                ..Default::default()
            };
            let _ = crate::app::settled(ctx.run_ui(input, |ui| {
                let width = help_body(ui.ctx()).width() - WIKI_PAD;
                let column = wiki_column(ui, &wiki());
                for section in &wiki() {
                    for (term, text) in &section.entries {
                        // The layout the page paints (`wiki_job`), so this test
                        // cannot measure a different line from the one drawn.
                        let mut job = wiki_job(ui, term, text, WIKI_LINE_H, column);
                        job.wrap.max_width = width;
                        let rows = ui.fonts_mut(|f| f.layout_job(job).rows.len());
                        assert_eq!(rows, 1, "{lang:?}: {term:?} takes {rows} rows");
                    }
                }
            }));
            let wiki = wiki();
            for (page, sections) in WIKI_PAGES.iter().enumerate() {
                let all = painted(&help(HelpPage::Features, page).2);
                for section in sections.iter().map(|i| &wiki[*i]) {
                    assert!(all.contains(section.title), "{lang:?} page {page}: {all}");
                }
                let label = format!("{}/{}", page + 1, WIKI_PAGES.len());
                assert!(
                    all.contains(&label),
                    "{lang:?} page {page} has no {label}: {all}"
                );
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// What tells the features apart (owner's request, 2026-12-22): on a page
    /// every description starts in one column, clear of every control name, the
    /// column is the same on both pages, and every section's heading stands on
    /// its band with the gold mark beside it — in every language.
    #[test]
    fn the_wiki_is_two_columns_under_marked_headings() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            let mut column: Option<f32> = None;
            for (page, sections) in WIKI_PAGES.iter().enumerate() {
                let (ctx, _, out) = help(HelpPage::Features, page);
                let body = help_body(&ctx);
                let marks = out
                    .shapes
                    .iter()
                    .filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == theme::GOLD))
                    .count();
                assert_eq!(marks, sections.len(), "{lang:?} page {page}");
                let mut rows = 0;
                for clipped in &out.shapes {
                    let egui::Shape::Text(t) = &clipped.shape else {
                        continue;
                    };
                    let job = &t.galley.job;
                    // A row: a control name, then its description.
                    if job.sections.len() != 2
                        || !body.contains(t.pos)
                        || job.sections[0].byte_range.is_empty()
                    {
                        continue;
                    }
                    rows += 1;
                    let split = job.text[..job.sections[0].byte_range.end.0].chars().count();
                    let glyphs = &t.galley.rows[0].glyphs;
                    let term_end = glyphs[split - 1].max_x();
                    let start = glyphs[split].pos.x;
                    assert!(start > term_end + 6.0, "{lang:?}: {:?} touches", job.text);
                    let first = *column.get_or_insert(start);
                    assert!(
                        (start - first).abs() < 0.6,
                        "{lang:?}: {:?} at {start}, not {first}",
                        job.text
                    );
                }
                let wiki = wiki();
                let want: usize = sections
                    .iter()
                    .flat_map(|i| &wiki[*i].entries)
                    .filter(|(term, _)| !term.is_empty())
                    .count();
                assert_eq!(rows, want, "{lang:?} page {page}");
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// The body a help page lays out in: a paged sub-window's.
    fn help_body(ctx: &egui::Context) -> egui::Rect {
        window::layout(
            window::outer_rect(ctx, window::Placement::FullArea),
            window::Nav::Sub {
                back: true,
                step: None,
            },
            false,
            true,
        )
        .body
    }

    /// Every wiki page fits, in every language and at every display scale
    /// Windows offers, and every page break is necessary — the next section
    /// would not have fitted on the page before it.
    ///
    /// The scales since 2026-12-19: at 150 % the first page was six points
    /// taller than its window and its last line was cut off (owner's report),
    /// because epaint rounds every row to a whole device pixel. The fit was
    /// only ever measured at 100 %, where that rounding does nothing.
    #[test]
    fn the_wiki_pages_fit_and_none_could_take_the_next_section() {
        let fit_of_sections = |sections: &[usize], ppp: f32| {
            let ctx = crate::app::test_context();
            let _ = App::with_context(&ctx, None);
            ctx.set_pixels_per_point(ppp);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WIN)),
                ..Default::default()
            };
            let mut fit = None;
            for _ in 0..2 {
                let _ = crate::app::settled(ctx.run_ui(input.clone(), |ui| {
                    let body = help_body(ui.ctx());
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(body));
                    window::install_type_scale(&mut child);
                    // What a page paints, by the function that paints it.
                    wiki_sections(&mut child, sections);
                    fit = Some((body.height(), child.min_rect().height()));
                }));
            }
            fit.expect("measured")
        };
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            for ppp in DISPLAY_SCALES {
                for (page, sections) in WIKI_PAGES.iter().enumerate() {
                    let (room, used) = fit_of_sections(sections, ppp);
                    assert!(
                        used <= room + 0.5,
                        "{lang:?} at {}%: page {page} does not fit: {used} of {room}",
                        ppp * 100.0
                    );
                }
            }
            for (page, sections) in WIKI_PAGES.iter().enumerate() {
                if let Some(next) = WIKI_PAGES.get(page + 1) {
                    let joined = [*sections, &next[..1]].concat();
                    let (room, used) = fit_of_sections(&joined, 1.0);
                    assert!(
                        used > room + 0.5,
                        "{lang:?}: page {page} could also have taken the next section: {used} of {room}"
                    );
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    /// Every display scale Windows' Settings offers, 100 % to 300 %.
    const DISPLAY_SCALES: [f32; 9] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 2.75, 3.0];

    /// The help pages, as the window shows them, fit at every display scale
    /// in every language — not only the wiki, whose rows are the tightest, but
    /// every page a row of text could push past its window's body.
    #[test]
    fn every_help_page_fits_at_every_display_scale() {
        for lang in crate::i18n::Lang::ALL {
            crate::i18n::set(lang);
            for ppp in DISPLAY_SCALES {
                for page in [HelpPage::Features, HelpPage::Shortcuts, HelpPage::About] {
                    for index in 0..page_count(page) {
                        let ctx = crate::app::test_context();
                        let mut app = app_with(&ctx, ActiveDialog::Help);
                        ctx.set_pixels_per_point(ppp);
                        app.help_page = page;
                        app.dialog_page = index;
                        let _ = settle(&ctx, &mut app);
                        let fit = window::fit_of(&ctx, page.label()).expect("fit recorded");
                        assert!(
                            fit.fits(),
                            "{lang:?} at {}%: {page:?} page {index} does not fit: {fit:?}",
                            ppp * 100.0
                        );
                    }
                }
            }
        }
        crate::i18n::set(crate::i18n::Lang::En);
    }

    // ── Shortcuts ─────────────────────────────────────────────────────────────

    /// All the shortcuts on one screen, in one column, in the dispatcher's
    /// order, with no page control and no scrollbar.
    ///
    /// Replaces `the_shortcuts_are_one_screen_in_two_columns` (intentionally,
    /// pre-release pass A, 1.3: "a single column").
    #[test]
    fn the_shortcuts_are_one_screen_in_one_column() {
        let (ctx, _, out) = help(HelpPage::Shortcuts, 0);
        let at = |needle: &str| {
            texts(&out)
                .into_iter()
                .find(|(t, _)| t == needle)
                .map_or_else(|| panic!("{needle} was never painted"), |(_, r)| r)
        };
        let all = crate::ui::main_window::shortcuts();
        let left = at(all[0].0).left();
        let mut last_y = f32::MIN;
        for (key, action) in all {
            let key_rect = at(key);
            assert!(
                (key_rect.left() - left).abs() < 1.0,
                "{key} is not in the one column"
            );
            assert!(key_rect.top() > last_y, "{key} is out of order");
            last_y = key_rect.top();
            // On the key's row ("Settings" is painted in the top bar too).
            assert!(
                texts(&out).iter().any(|(t, r)| t == action
                    && r.left() > key_rect.right()
                    && (r.center().y - key_rect.center().y).abs() < 2.0),
                "{action} is not beside {key}"
            );
        }
        let fit = window::fit_of(&ctx, HelpPage::Shortcuts.label()).expect("fit recorded");
        assert!(fit.fits(), "{fit:?}");
        assert_eq!(page_count(HelpPage::Shortcuts), 1);
    }

    /// The footnote says what the shortcuts actually do, and every binding in
    /// the table is painted beside it.
    #[test]
    fn the_shortcut_footnote_names_physical_key_positions() {
        let all = painted(&help(HelpPage::Shortcuts, 0).2);
        assert!(all.contains(crate::i18n::t().shortcuts_footnote), "{all}");
        for (keys, _) in &crate::ui::main_window::shortcuts() {
            assert!(all.contains(keys), "{keys} is not in the painted table");
        }
    }

    /// The footnote claims the shortcuts work on *any* layout — `egui-winit
    /// 0.36` resolves a key a layout cannot name to its scancode, and
    /// `consume_physical` matches it — and names the layouts that used to be
    /// excluded.
    #[test]
    fn the_shortcut_footnote_names_every_layout() {
        let lower = crate::i18n::t().shortcuts_footnote.to_lowercase();
        assert!(lower.contains("physical key positions"));
        assert!(lower.contains("any keyboard layout"));
        assert!(lower.contains("cyrillic"));
    }

    // ── Vault Info ────────────────────────────────────────────────────────────

    /// Settings, settled, with the pointer at `hover` if given.
    fn settings(hover: Option<egui::Pos2>) -> (egui::Context, App, egui::FullOutput) {
        let ctx = crate::app::test_context();
        let mut app = app_with(&ctx, ActiveDialog::None);
        crate::ui::main_window::cmd_open_settings(&mut app);
        app.vault_folder = Some(MSIX_FOLDER.to_owned());
        let _ = settle(&ctx, &mut app);
        let out = match hover {
            None => run(&ctx, &mut app, Vec::new()),
            Some(pos) => {
                let _ = run(&ctx, &mut app, vec![egui::Event::PointerMoved(pos)]);
                run(&ctx, &mut app, Vec::new())
            }
        };
        (ctx, app, out)
    }

    /// Vault Info holds exactly Notes used, Contacts, Vault ID, Created, TPM
    /// Protection and the Vault folder button — and none of Last modified,
    /// Size on disk or Format version.
    ///
    /// Changed intentionally in pre-release pass A: five facts became six when
    /// 1.7 added Created after Vault ID; "Created" left the list of facts that
    /// must not be shown.
    #[test]
    fn vault_info_holds_exactly_the_six_facts() {
        assert_eq!(
            vault_info_items(),
            [
                "Notes used",
                "Contacts",
                "Vault ID",
                "Created",
                "TPM Protection",
                "Vault folder"
            ]
        );
        let (_, _, out) = settings(None);
        let labels: Vec<String> = texts(&out).into_iter().map(|(t, _)| t).collect();
        for item in vault_info_items() {
            assert!(labels.iter().any(|l| l == item), "{item}: {labels:?}");
        }
        assert!(labels
            .iter()
            .any(|l| l == crate::i18n::t().vault_info_heading));
        for gone in ["Last modified", "Size on disk", "Format version"] {
            assert!(
                !labels.iter().any(|l| l.contains(gone)),
                "{gone} is still shown: {labels:?}"
            );
        }
        // Usage figures, against the limits the vault enforces.
        for figure in [
            format!("1 / {}", crate::notes::model::MAX_NOTES),
            format!("0 / {}", crate::notes::model::MAX_CONTACTS),
        ] {
            assert!(labels.contains(&figure), "{figure}: {labels:?}");
        }
        assert!(labels.iter().any(|l| l == "A1B2C3D4"), "{labels:?}");
        assert!(labels.iter().any(|l| l == "Off"), "{labels:?}");
        // Created, from the timestamp inside the vault, in the one local
        // format the titlebar uses.
        let created = crate::ui::dialogs::local_stamp(1_700_000_000).unwrap();
        assert!(labels.contains(&created), "{created}: {labels:?}");
    }

    /// Created comes from `VaultPayload::created_at` — the timestamp stored
    /// inside the vault — and nothing else (1.7): change it in the vault and
    /// the line follows; there is no file-system read for it to come from.
    #[test]
    fn created_comes_from_inside_the_vault() {
        let ctx = crate::app::test_context();
        let mut app = app_with(&ctx, ActiveDialog::None);
        app.vault.as_mut().unwrap().created_at = 1_234_567_890;
        crate::ui::main_window::cmd_open_settings(&mut app);
        let _ = settle(&ctx, &mut app);
        let out = run(&ctx, &mut app, Vec::new());
        let labels: Vec<String> = texts(&out).into_iter().map(|(t, _)| t).collect();
        let created = crate::ui::dialogs::local_stamp(1_234_567_890).unwrap();
        assert!(labels.contains(&created), "{created}: {labels:?}");
        // A vault that carries none shows the dash, never a guess.
        app.vault.as_mut().unwrap().created_at = 0;
        let _ = settle(&ctx, &mut app);
        let out = run(&ctx, &mut app, Vec::new());
        let created_value = texts(&out)
            .into_iter()
            .skip_while(|(t, _)| t != "Created")
            .nth(1)
            .map(|(t, _)| t);
        assert_eq!(created_value.as_deref(), Some(UNKNOWN));
    }

    /// Vault Info is two columns: Notes used, Contacts and Vault ID at the
    /// left; Created, TPM Protection and the Vault folder button beside them
    /// (Created added by 1.7, at the top of the second column, so reading
    /// order is still down the first column and then down the second).
    #[test]
    fn vault_info_is_two_columns() {
        let (_, _, out) = settings(None);
        // The last match: the Security rows above Vault Info name TPM
        // Protection too, and Vault Info is the panel's last block.
        let at = |label: &str| {
            texts(&out)
                .into_iter()
                .rfind(|(t, _)| t == label)
                .unwrap_or_else(|| panic!("{label} was never painted"))
                .1
        };
        let notes = at("Notes used");
        let created = at("Created");
        let tpm = at("TPM Protection");
        assert!(created.left() > notes.left() + 150.0, "one column");
        assert!((created.center().y - notes.center().y).abs() < 1.0);
        assert!((tpm.left() - created.left()).abs() < 1.0);
        assert!((tpm.center().y - at("Contacts").center().y).abs() < 1.0);
        assert!((at("Contacts").left() - notes.left()).abs() < 1.0);
        assert!((at("Vault ID").left() - notes.left()).abs() < 1.0);
    }

    /// The path is not on screen: the button is the whole control (D3).
    #[test]
    fn the_vault_folder_path_is_not_displayed() {
        let (_, _, out) = settings(None);
        let all = painted(&out);
        assert!(!all.contains("AppData"), "{all}");
        assert!(!all.contains("LocalState"), "{all}");
    }

    /// Pressing the button puts the whole path on egui's own copy channel —
    /// the sanctioned one, which arms the 30-second auto-clear — and confirms
    /// on the status bar.
    #[test]
    fn the_vault_folder_button_copies_the_path_and_confirms() {
        let (ctx, mut app, out) = settings(None);
        let button = texts(&out)
            .into_iter()
            .find(|(t, _)| t == crate::i18n::t().vault_folder_label)
            .expect("the button was painted")
            .1
            .center();
        let press = |pressed| egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = run(&ctx, &mut app, vec![egui::Event::PointerMoved(button)]);
        let _ = run(&ctx, &mut app, vec![press(true)]);
        let out = run(&ctx, &mut app, vec![press(false)]);
        assert_eq!(
            crate::app::copied_text_of(&out.platform_output),
            MSIX_FOLDER
        );
        assert_eq!(app.status_message, crate::i18n::t().vault_folder_copied);
        // Settings stays open.
        assert_eq!(app.active_dialog, ActiveDialog::Settings);
    }

    /// The tooltip is painted on the frame the pointer arrives, with the
    /// proposed wording, on the tooltip layer — and is the same on the next
    /// frame: nothing fades, nothing blinks.
    #[test]
    fn the_vault_folder_tooltip_appears_at_once_and_does_not_animate() {
        let (_, _, out) = settings(None);
        assert!(!painted(&out).contains(crate::i18n::t().vault_folder_tip));
        let button = texts(&out)
            .into_iter()
            .find(|(t, _)| t == crate::i18n::t().vault_folder_label)
            .expect("the button was painted")
            .1
            .center();
        let ctx = crate::app::test_context();
        let mut app = app_with(&ctx, ActiveDialog::None);
        crate::ui::main_window::cmd_open_settings(&mut app);
        app.vault_folder = Some(MSIX_FOLDER.to_owned());
        let _ = settle(&ctx, &mut app);
        let first = run(&ctx, &mut app, vec![egui::Event::PointerMoved(button)]);
        let tip_in = |out: &egui::FullOutput| {
            out.shapes
                .iter()
                .filter(|c| match &c.shape {
                    egui::epaint::Shape::Text(t) => {
                        t.galley.text() == crate::i18n::t().vault_folder_tip
                    }
                    _ => false,
                })
                .map(|c| c.clip_rect)
                .collect::<Vec<_>>()
        };
        assert_eq!(tip_in(&first).len(), 1, "not on the frame the pointer came");
        let second = run(&ctx, &mut app, Vec::new());
        assert_eq!(
            tip_in(&first),
            tip_in(&second),
            "the tooltip moved or faded"
        );
        assert_eq!(
            crate::i18n::t().vault_folder_tip,
            "Copies the vault folder path. Paste it into File Explorer's address bar or a \
             terminal."
        );
        // It leaves with the pointer.
        let away = run(
            &ctx,
            &mut app,
            vec![egui::Event::PointerMoved(egui::pos2(300.0, 60.0))],
        );
        assert!(tip_in(&away).is_empty());
    }

    /// No folder, nothing to copy: the button is there, and pressing it puts
    /// nothing on the clipboard and says nothing.
    #[test]
    fn an_unresolvable_folder_disables_the_button() {
        let ctx = crate::app::test_context();
        let mut app = app_with(&ctx, ActiveDialog::None);
        crate::ui::main_window::cmd_open_settings(&mut app);
        app.vault_folder = None;
        let out = settle(&ctx, &mut app);
        let button = texts(&out)
            .into_iter()
            .find(|(t, _)| t == crate::i18n::t().vault_folder_label)
            .expect("the button was painted")
            .1
            .center();
        let press = |pressed| egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        let _ = run(&ctx, &mut app, vec![egui::Event::PointerMoved(button)]);
        let _ = run(&ctx, &mut app, vec![press(true)]);
        let out = run(&ctx, &mut app, vec![press(false)]);
        assert!(crate::app::copied_text_of(&out.platform_output).is_empty());
        assert!(app.status_message.is_empty(), "{}", app.status_message);
    }

    #[test]
    fn the_vault_id_is_eight_uppercase_hex_digits() {
        let uuid = [0xA1, 0xB2, 0xC3, 0xD4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(format_uuid_prefix(Some(uuid)), "A1B2C3D4");
        assert_eq!(format_uuid_prefix(None), UNKNOWN);
    }
}
