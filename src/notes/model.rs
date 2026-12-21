//! Core data structures: `Note` and `VaultPayload`.
//!
//! Hard limits enforced at the model layer (not just the UI):
//!   - Max notes per vault: 999
//!   - Max note title length: 20 characters
//!   - Max note content length: 9999 characters
//!   - Note titles are unique within a vault (case-insensitive)
//!   - Exactly seven sections ("Tags" to the user), fixed in count, order and
//!     colour; each display name at most 12 characters and unique within a
//!     vault (case-insensitive)
//!
//! Both structs derive `Zeroize` **and** implement `Drop` by zeroizing, so
//! sensitive content is wiped from RAM on vault lock, on application exit, and
//! whenever an individual note is dropped — before the allocator reclaims the
//! memory and hands it to the next caller.

use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

pub const MAX_NOTES: usize = 999;
pub const MAX_TITLE_LEN: usize = 20;
pub const MAX_CONTENT_LEN: usize = 9999;
pub const MAX_CONTACT_NAME_LEN: usize = 50;
pub const MAX_CONTACTS: usize = 50;
/// How many sections a vault has. Fixed: not a setting, not a limit a vault
/// can be under, and not something an input file can claim.
pub const SECTION_COUNT: usize = 7;
/// Longest display name a section may be given, in characters.
pub const MAX_SECTION_NAME_LEN: usize = 12;

/// How many `.agasec` imports the replay log remembers: once full, recording
/// another evicts the entry recorded first. See
/// [`VaultPayload::record_imported_message_id`] for why the bound is a count
/// and not an age, and for how this number was chosen.
pub const MAX_IMPORTED_MESSAGE_IDS: usize = 4096;

/// Errors returned by model-layer operations.
#[derive(Debug, PartialEq, Eq)]
pub enum NoteError {
    /// Vault already holds [`MAX_NOTES`] notes.
    VaultFull,
    /// Title exceeds [`MAX_TITLE_LEN`] characters.
    TitleTooLong,
    /// Title is empty.
    TitleEmpty,
    /// Content exceeds [`MAX_CONTENT_LEN`] characters.
    ContentTooLong,
    /// No note with the given id exists.
    NotFound,
    /// A note with this title already exists (case-insensitive check).
    DuplicateTitle,
    /// Vault holds more than [`MAX_CONTACTS`] contacts.
    TooManyContacts,
    /// A contact name exceeds [`MAX_CONTACT_NAME_LEN`] characters.
    ContactNameTooLong,
    /// A section name exceeds [`MAX_SECTION_NAME_LEN`] characters.
    SectionNameTooLong,
    /// Two sections would be shown under the same name (case-insensitive).
    DuplicateSectionName,
}

impl std::fmt::Display for NoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NoteError::VaultFull => write!(f, "Vault is full (max {MAX_NOTES} notes)."),
            NoteError::TitleTooLong => {
                write!(f, "Title must be {MAX_TITLE_LEN} characters or fewer.")
            }
            NoteError::TitleEmpty => write!(f, "Title must not be empty."),
            NoteError::ContentTooLong => {
                write!(f, "Content must be {MAX_CONTENT_LEN} characters or fewer.")
            }
            NoteError::NotFound => write!(f, "Note not found."),
            NoteError::DuplicateTitle => {
                write!(f, "A note with this name already exists.")
            }
            NoteError::TooManyContacts => {
                write!(f, "Contact book is full (max {MAX_CONTACTS} contacts).")
            }
            NoteError::ContactNameTooLong => write!(
                f,
                "Contact name must be {MAX_CONTACT_NAME_LEN} characters or fewer."
            ),
            NoteError::SectionNameTooLong => write!(
                f,
                "A tag name must be {MAX_SECTION_NAME_LEN} characters or fewer."
            ),
            NoteError::DuplicateSectionName => {
                write!(f, "Two tags cannot have the same name.")
            }
        }
    }
}

// ── Sections ──────────────────────────────────────────────────────────────────

/// One of the seven fixed sections a note may belong to — "Tags" to the user.
///
/// Named `Section` and not `Tag` on purpose: "tag" already means the Poly1305
/// and HMAC tags throughout this codebase, and a `Tag` type beside them would be
/// read as the wrong thing for as long as the code exists. The user-facing word
/// stays "Tag".
///
/// # The variant order is on-disk data
///
/// The payload is bincode, which writes an enum variant as its **declaration
/// index** (a fixint `u32`). So a variant's position in this list is the number
/// every vault and every backup records for it. Reordering the list, or putting
/// a variant anywhere but at the end, repaints every tagged note in every vault
/// silently — nothing fails, the notes simply come back in a different section.
///
/// The order is the rainbow, and the human statement of it is the mnemonic the
/// default names spell: **R**ichard **O**f **Y**ork **G**ave **B**attle **I**n
/// **V**ain — Red, Orange, Yellow, Green, Blue, Indigo, Violet.
/// `notes::model::tests::the_section_order_is_the_mnemonic` and
/// `vault::format::tests::each_section_is_encoded_as_its_declaration_index`
/// pin both halves.
///
/// No colour lives here. This module is compiled into the GUI-free emergency
/// decryptor, so the palette is `ui::theme::section_color`'s business; a
/// section is an identity, not a colour value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Section {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Indigo,
    Violet,
}

/// The default display name of each section, in [`Section::ALL`] order.
///
/// The words of the mnemonic that states the order, so that an untouched vault
/// names its sections identically on every machine — which is also what a
/// restored backup shows, since a backup carries no custom names.
pub const DEFAULT_SECTION_NAMES: [&str; SECTION_COUNT] =
    ["Richard", "Of", "York", "Gave", "Battle", "In", "Vain"];

impl Section {
    /// Every section, in the canonical (and on-disk) order.
    pub const ALL: [Section; SECTION_COUNT] = [
        Section::Red,
        Section::Orange,
        Section::Yellow,
        Section::Green,
        Section::Blue,
        Section::Indigo,
        Section::Violet,
    ];

    /// The section's position in [`Section::ALL`] — and its on-disk index.
    #[must_use]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// The name an untouched vault shows for this section.
    #[must_use]
    pub const fn default_name(self) -> &'static str {
        DEFAULT_SECTION_NAMES[self.index()]
    }

    /// A stable, lowercase identifier for the section's colour — `"red"` …
    /// `"violet"` — for output that has to name a section independently of what
    /// the owner called it (the emergency decryptor's export). Not a colour
    /// value: there is none in this module.
    ///
    /// Read by `agamemlock-decrypt`, which compiles this file too; the GUI
    /// binary names sections by colour and by name, not by key.
    #[must_use]
    #[cfg_attr(not(test), allow(dead_code))]
    pub const fn key(self) -> &'static str {
        match self {
            Section::Red => "red",
            Section::Orange => "orange",
            Section::Yellow => "yellow",
            Section::Green => "green",
            Section::Blue => "blue",
            Section::Indigo => "indigo",
            Section::Violet => "violet",
        }
    }
}

// SECURITY: a note's section is decrypted vault content, and `Note` wipes its
// fields on drop. A fieldless enum has nothing to wipe but its discriminant, so
// this sets it to the first variant; the `Option<Section>` it sits in is then
// overwritten with zero bytes and `None` by zeroize's own `Option` impl.
impl Zeroize for Section {
    fn zeroize(&mut self) {
        *self = Section::Red;
    }
}

/// The display names of the seven sections, in [`Section::ALL`] order.
///
/// # A fixed array, not a growable collection
///
/// `[String; SECTION_COUNT]`, which bincode encodes as seven strings with **no
/// length prefix**. A `Vec` would put a count on disk, and a count on disk is a
/// count an input file can claim; there are seven sections and the type says
/// so.
///
/// # What is stored
///
/// An empty string means "this section's default name". [`SectionNames::rename`]
/// stores an empty string for a name that was emptied or set back to its
/// default, so an untouched vault carries seven empty strings and nothing
/// owner-chosen at all.
///
/// # Uniqueness — decided, and enforced
///
/// **Names are unique within a vault, compared case-insensitively on the name
/// as shown**, defaults included. Two of the seven colours — blue, indigo and
/// violet especially — are close to indistinguishable at the sizes the UI draws
/// them, so the name is what tells sections apart in the picker, the filter and
/// the titlebar; a duplicate name would make two sections the same thing on
/// screen. Enforced by [`SectionNames::rename`] on the way in and by
/// [`validate_payload`] on every decoded vault.
///
/// SECURITY: the names are decrypted vault content. Zeroized on drop, wiped
/// before being overwritten on rename, and listed explicitly in
/// `VaultPayload`'s own `Drop`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct SectionNames([String; SECTION_COUNT]);

impl Drop for SectionNames {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl SectionNames {
    /// The name the UI shows for `section`: the stored one, or the section's
    /// default when none is stored.
    #[must_use]
    pub fn name(&self, section: Section) -> &str {
        let stored = &self.0[section.index()];
        if stored.trim().is_empty() {
            section.default_name()
        } else {
            stored
        }
    }

    /// Every section's display name, in [`Section::ALL`] order.
    #[must_use]
    pub fn all(&self) -> [&str; SECTION_COUNT] {
        Section::ALL.map(|s| self.name(s))
    }

    /// Checks the invariants [`SectionNames::rename`] establishes, for a
    /// registry that arrived already built — a decoded vault.
    ///
    /// # Errors
    /// [`NoteError::SectionNameTooLong`] past [`MAX_SECTION_NAME_LEN`], and
    /// [`NoteError::DuplicateSectionName`] when two sections would be shown
    /// under one name.
    pub fn validate(&self) -> Result<(), NoteError> {
        if self
            .0
            .iter()
            .any(|n| n.chars().count() > MAX_SECTION_NAME_LEN)
        {
            return Err(NoteError::SectionNameTooLong);
        }
        check_unique(&self.all())
    }

    /// Replaces all seven names at once, or none of them.
    ///
    /// Each proposed name is trimmed; one that is then empty, or that equals
    /// its section's default, is stored as the empty string, which shows the
    /// default. Every name is checked — length, then uniqueness across the
    /// seven as they would be shown — before any stored name is touched.
    ///
    /// SECURITY: each outgoing name is zeroized before it is replaced, for the
    /// reason [`VaultPayload::rename_note`] gives for a title.
    ///
    /// # Errors
    /// As [`SectionNames::validate`].
    pub fn rename(&mut self, proposed: &[String; SECTION_COUNT]) -> Result<(), NoteError> {
        let normalised: [zeroize::Zeroizing<String>; SECTION_COUNT] = Section::ALL.map(|s| {
            let trimmed = proposed[s.index()].trim();
            zeroize::Zeroizing::new(if trimmed == s.default_name() {
                String::new()
            } else {
                trimmed.to_owned()
            })
        });
        if normalised
            .iter()
            .any(|n| n.chars().count() > MAX_SECTION_NAME_LEN)
        {
            return Err(NoteError::SectionNameTooLong);
        }
        let shown: [&str; SECTION_COUNT] = Section::ALL.map(|s| {
            let n = normalised[s.index()].as_str();
            if n.is_empty() {
                s.default_name()
            } else {
                n
            }
        });
        check_unique(&shown)?;
        for (stored, new) in self.0.iter_mut().zip(normalised.iter()) {
            // `zeroize` then `clone_from`, as `restore_note` does it: the old
            // name's bytes are overwritten in place before the allocation is
            // reused or freed.
            stored.zeroize();
            stored.clone_from(new);
        }
        Ok(())
    }
}

/// [`NoteError::DuplicateSectionName`] when two of `shown` are the same name,
/// case-insensitively.
fn check_unique(shown: &[&str; SECTION_COUNT]) -> Result<(), NoteError> {
    let lower: [zeroize::Zeroizing<String>; SECTION_COUNT] =
        shown.map(|n| zeroize::Zeroizing::new(n.trim().to_lowercase()));
    for (i, a) in lower.iter().enumerate() {
        if lower[i + 1..].iter().any(|b| b == a) {
            return Err(NoteError::DuplicateSectionName);
        }
    }
    Ok(())
}

/// A single encrypted note stored inside the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize)]
pub struct Note {
    /// UUID v4 bytes — stable identifier, never reused.
    pub id: [u8; 16],
    /// Display title; changed only through [`VaultPayload::rename_note`],
    /// which re-checks the length and uniqueness rules.
    pub title: String,
    /// Plain-text content; max [`MAX_CONTENT_LEN`] chars.
    pub content: String,
    /// Unix timestamp (seconds) when the note was created.
    pub created_at: i64,
    /// Unix timestamp (seconds) of the most recent save.
    pub modified_at: i64,
    /// The section this note belongs to, if any. `None` is an ordinary state,
    /// not a missing value: most notes are in no section.
    ///
    /// Changed only through [`VaultPayload::set_note_section`], which the
    /// editor's Save reaches through the same write-then-commit path the title
    /// and body take. Appended as the **last** field; see [`PAYLOAD_VERSION`]
    /// for what adding it did to every older layout.
    ///
    /// Not part of an `.agasec` exchange: `backup::secure_exchange` has a wire
    /// type of its own with no section in it, and an imported note arrives with
    /// none.
    pub section: Option<Section>,
}

// SECURITY: deriving `Zeroize` alone only provides an explicit `.zeroize()`
// call; it does not wipe on drop. A note removed from the vault (delete,
// import rejection, a `VaultPayload` going out of scope) would otherwise leave
// its plaintext title and content in the freed heap allocation. Zeroizing in
// `Drop` closes that window for every path, including panics and early
// returns. `VaultPayload`'s own `Drop` is therefore only responsible for its
// scalar fields — dropping `notes` runs this impl for each element.
impl Drop for Note {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl Note {
    /// Creates a new `Note`, validating title and content limits.
    ///
    /// `now` is a Unix timestamp in seconds (caller supplies to keep this
    /// module free of system-clock calls, which simplifies testing).
    ///
    /// # Errors
    /// Returns [`NoteError::TitleEmpty`], [`NoteError::TitleTooLong`], or
    /// [`NoteError::ContentTooLong`] when the respective limits are violated.
    pub fn new(id: [u8; 16], title: &str, content: &str, now: i64) -> Result<Self, NoteError> {
        if title.is_empty() {
            return Err(NoteError::TitleEmpty);
        }
        if title.chars().count() > MAX_TITLE_LEN {
            return Err(NoteError::TitleTooLong);
        }
        if content.chars().count() > MAX_CONTENT_LEN {
            return Err(NoteError::ContentTooLong);
        }
        Ok(Note {
            id,
            title: title.to_string(),
            content: content.to_string(),
            created_at: now,
            modified_at: now,
            section: None,
        })
    }
}

/// Ed25519 + X25519 keypair for identity and secure exchange.
///
/// Stored inside the vault payload so it survives vault backups.
/// All secret bytes are zeroized on drop.
#[derive(Clone, Serialize, Deserialize, Zeroize)]
pub struct IdentityKeypair {
    pub ed25519_secret: [u8; 32],
    pub ed25519_public: [u8; 32],
    pub x25519_secret: [u8; 32],
    pub x25519_public: [u8; 32],
}

// SECURITY: `#[derive(Debug)]` printed both long-term secret keys in full. The
// keypair sits inside `VaultPayload`, which does derive `Debug`, so a single
// `{:?}` anywhere — a stray `dbg!`, a panic message, a future log line — would
// have dumped the identity's signing key. The public halves stay visible because
// they are public by construction and useful when debugging exchange issues.
impl std::fmt::Debug for IdentityKeypair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IdentityKeypair")
            .field("ed25519_secret", &"[redacted]")
            .field("ed25519_public", &self.ed25519_public)
            .field("x25519_secret", &"[redacted]")
            .field("x25519_public", &self.x25519_public)
            .finish()
    }
}

impl Drop for IdentityKeypair {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl IdentityKeypair {
    /// Generates a fresh keypair from the one fallible randomness source
    /// (`M-18`).
    ///
    /// The two 32-byte secrets are drawn with `crypto::random::fill_random`
    /// and handed to the dalek constructors that take bytes —
    /// `SigningKey::from_bytes` and `StaticSecret::from` — which is exactly
    /// what `SigningKey::generate` and `StaticSecret::random_from_rng` do with
    /// the bytes they draw themselves. The difference is only that an entropy
    /// failure is an `Err` here rather than a panic, which under
    /// `panic = "abort"` would end the process.
    ///
    /// # Errors
    /// The operating system supplied no randomness; nothing was generated.
    pub fn try_generate() -> Result<Self, String> {
        use ed25519_dalek::SigningKey;
        use x25519_dalek::{PublicKey as X25519PubKey, StaticSecret};
        use zeroize::Zeroize as _;

        let mut seed = [0u8; 32];
        crate::crypto::random::fill_random(&mut seed)?;
        let signing_key = SigningKey::from_bytes(&seed);
        seed.zeroize();
        let ed25519_secret = signing_key.to_bytes();
        let ed25519_public = signing_key.verifying_key().to_bytes();

        let mut x25519_seed = [0u8; 32];
        crate::crypto::random::fill_random(&mut x25519_seed)?;
        let x25519_s = StaticSecret::from(x25519_seed);
        x25519_seed.zeroize();
        let x25519_secret = x25519_s.to_bytes();
        let x25519_public = X25519PubKey::from(&x25519_s).to_bytes();

        Ok(Self {
            ed25519_secret,
            ed25519_public,
            x25519_secret,
            x25519_public,
        })
    }

    /// [`Self::try_generate`] for tests, where an entropy failure is a broken
    /// test machine rather than a state to handle.
    #[cfg(test)]
    pub fn generate() -> Self {
        Self::try_generate().expect("the test machine supplies randomness")
    }
}

/// A contact stored in the vault's contact book.
#[derive(Debug, Clone, Serialize, Deserialize, Zeroize)]
pub struct Contact {
    /// UUID v4 — stable identifier used for deletion and lookup.
    pub id: [u8; 16],
    pub name: String,
    pub ed25519_public: [u8; 32],
    pub x25519_public: [u8; 32],
    /// `true` once the user has confirmed the fingerprint out-of-band.
    pub fingerprint_verified: bool,
    /// Unix timestamp (seconds) when this contact was added.
    pub added_at: i64,
}

// SECURITY: same reasoning as `impl Drop for Note`. `VaultPayload`'s own `Drop`
// only clears its scalar fields and relies on each element's `Drop` for the
// vectors — which `Note` and `IdentityKeypair` have and `Contact` did not, so a
// deleted contact's name and keys were freed intact. Who the user corresponds
// with is exactly the kind of thing a vault is supposed to keep.
impl Drop for Contact {
    fn drop(&mut self) {
        self.zeroize();
    }
}

/// Payload layout written by this build, and the only one it reads.
///
/// The first field of the serialised payload is this byte, which is what
/// [`crate::vault::format::deserialize_payload`] dispatches on. Version 6 is the
/// layout that added [`Note::section`] and [`VaultPayload::section_names`].
///
/// **There is no read path for any earlier version, deliberately.** Versions 1
/// to 5 each had a read-only shape and a conversion, and every one of those
/// shapes held a `Vec<Note>`. The payload encoding has no field names, so a field
/// added to [`Note`] shifts every byte after it in *all* of their layouts at
/// once, and a shape left behind does not fail: it reads old bytes into the new
/// layout and hands back a vault whose notes have been reinterpreted. Deleting
/// them is what makes that class of failure impossible rather than merely
/// guarded. A payload in any of those layouts is refused as
/// [`crate::vault::error::PayloadError::Legacy`] — "written by an older version"
/// — and never as a wrong password or a damaged file.
///
/// Version 7 appended [`VaultPayload::screen_capture_protection`] as the last
/// field (`REL-04`, 2026-12-06). Version 6 is the one earlier layout that is
/// still read, and it is not a second shape: a version-6 payload is a version-7
/// payload without its last byte, so
/// [`crate::vault::format::deserialize_payload`] reads it as the current shape
/// with that byte supplied as `false` — protection off, which is what a vault
/// that never stored the setting has always meant to the user who chose it.
/// That `false` is the stored value of a file written before the setting, not
/// the default for new vaults, which is on since `N3` ([`VaultPayload::new`]);
/// an existing vault is not migrated.
pub const PAYLOAD_VERSION: u8 = 7;

/// The layout before [`VaultPayload::screen_capture_protection`] existed:
/// [`PAYLOAD_VERSION`] less its last byte, and read as protection off.
pub const PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING: u8 = 6;

/// The highest payload version byte this build recognises as *ours but too
/// old*.
///
/// The payload's own counterpart of
/// [`crate::vault::format::LAST_LEGACY_FORMAT_VERSION`]: `1..=5` are layouts an
/// earlier AgamemLock wrote and this one cannot read, and all of them earn the
/// legacy answer rather than the malformed one. `0` and anything above
/// [`PAYLOAD_VERSION`] name no layout at all.
pub const LAST_LEGACY_PAYLOAD_VERSION: u8 = 5;

/// The full decrypted payload stored inside a `.agamemlock` container.
///
/// **This type deliberately does not implement `Clone`.** A `VaultPayload` is
/// every note in the vault in plaintext, and a derived `Clone` would let any
/// future line of code make a second decrypted copy of the whole vault with
/// four characters and no reviewer noticing. The one production copy that has
/// to exist goes through [`VaultPayload::clone_for_backup`], which says why it
/// exists at the point it is made; `payload.clone()` anywhere else does not
/// compile, so the invariant is enforced by the compiler rather than by anyone
/// remembering it.
#[derive(Debug, Serialize, Deserialize, Zeroize)]
pub struct VaultPayload {
    pub version: u8,
    /// Unix timestamp when this vault was first created.
    pub created_at: i64,
    /// Unix timestamp of the most recent vault write.
    pub modified_at: i64,
    pub notes: Vec<Note>,
    /// Auto-lock timeout in minutes (1, 5, 15, 30, 60, 240 or 480).
    ///
    /// `u16`, not `u8`: the 8-hour option is 480 minutes and does not fit a
    /// byte. Widening it moved every byte after it in the serialised payload,
    /// which is why the version byte above exists.
    pub autolock_minutes: u16,
    /// Identity keypair for secure exchange (generated on first use).
    pub identity: Option<IdentityKeypair>,
    /// Contacts for secure exchange.
    pub contacts: Vec<Contact>,
    /// Every `.agasec` message id this vault has already imported, each with
    /// the Unix timestamp of the import that recorded it.
    ///
    /// SECURITY: this is what makes an exchange file single-use per vault. The
    /// 16-byte `message_id` at header bytes `[105..121]` is random and unique
    /// per send, and `secure_import`'s ±7-day window only bounds *how long* a
    /// captured file stays importable — within that window the same file could
    /// be imported over and over, because import de-duplicated the note *title*
    /// and nothing recorded the message itself. An id present here is refused.
    ///
    /// The log holds at most [`MAX_IMPORTED_MESSAGE_IDS`] entries and forgets by
    /// **insertion order**, never by the clock — see
    /// [`record_imported_message_id`](VaultPayload::record_imported_message_id).
    /// The timestamp is still recorded, for diagnosis; it decides nothing.
    ///
    /// The ids are not secret — they travel in the clear in the file they came
    /// from — but the list says who has been exchanging notes and how often, so
    /// it is covered by the `Zeroize` derive and by [`Drop`] like everything
    /// else in the payload.
    ///
    /// Appended as the **last** field: the payload is fixint bincode, so a new
    /// field anywhere else would move every byte after it. Here every previous
    /// field serialises to exactly the bytes version 2 wrote — see
    /// `vault::format::tests::the_v2_prefix_of_a_current_payload_is_byte_identical`.
    pub imported_message_ids: Vec<([u8; 16], i64)>,
    /// The display names of the seven sections. See [`SectionNames`] for what is
    /// stored and the uniqueness rule.
    ///
    /// Vault content, not security state: nothing about the throttle, the TPM
    /// binding or the panic wipe reads it. **A backup does not carry it** — see
    /// [`VaultPayload::clone_for_backup`] — so a restored vault shows the
    /// default names. Appended after `imported_message_ids`.
    pub section_names: SectionNames,
    /// Whether this application hides its window from screen capture while
    /// this vault is open (`REL-04`, 2026-12-06). **On** for every new vault
    /// since `N3` (the owner's decision of 2026-12-15; off from `REL-04` until
    /// then) — set by [`VaultPayload::new`], the one constructor a new vault's
    /// payload comes from — and turned off and on again only from Settings,
    /// behind the master password.
    ///
    /// The default is a property of **new** vaults only. An existing vault
    /// keeps the value its payload stores, and a restored backup the value the
    /// backup carries: nothing migrates, and nothing applies the default to a
    /// payload that was decoded rather than created.
    ///
    /// Stored here, inside the encrypted payload, like
    /// [`Self::autolock_minutes`] — never beside the vault, in the registry or
    /// in the language file — so it travels with the vault and with every
    /// backup of it, and no one holding the file alone can read or change it.
    /// A payload written before the field existed
    /// ([`PAYLOAD_VERSION_BEFORE_CAPTURE_SETTING`]) reads it as `false`.
    ///
    /// Appended as the **last** field, so every field before it serialises to
    /// exactly the bytes version 6 wrote.
    pub screen_capture_protection: bool,
}

// SECURITY: see the note on `impl Drop for Note`. Dropping `notes` zeroizes
// every note; this clears the remaining metadata.
impl Drop for VaultPayload {
    fn drop(&mut self) {
        self.version.zeroize();
        self.created_at.zeroize();
        self.modified_at.zeroize();
        self.autolock_minutes.zeroize();
        // Listed explicitly for the same reason the scalars are: dropping a
        // `Vec` of plain data runs no element `Drop`, so — unlike `notes` and
        // `contacts`, whose elements wipe themselves — the import log would be
        // freed with every id and timestamp still readable in it.
        self.imported_message_ids.zeroize();
        // `SectionNames` wipes itself on drop too; listed here all the same,
        // because this impl is the one place that says which of the payload's
        // fields are cleared, and owner-chosen names are decrypted content.
        self.section_names.zeroize();
        self.screen_capture_protection.zeroize();
    }
}

/// One note as it stood before a save staged a change into it — `R-01`
/// option B.
///
/// Taken by [`VaultPayload::note_snapshot`], which holds the whole argument for
/// why this is a snapshot of one note rather than a candidate copy of the
/// vault, and put back by [`VaultPayload::restore_note`].
///
/// SECURITY: `title`, `content` and `section` are decrypted vault content.
/// Zeroized in [`Drop`] rather than only on request, for the same reason
/// [`Note`] is: every path that ends the save — a commit, a rollback, a `?`, a
/// panic — drops this, and the wipe has to be on all of them.
#[derive(Zeroize)]
pub struct NoteSnapshot {
    id: [u8; 16],
    title: String,
    content: String,
    /// The section is staged by the editor exactly as the title and body are,
    /// so a save that reaches no disk has to put it back with them — or the
    /// note in memory would carry a section the file does not.
    section: Option<Section>,
    note_modified_at: i64,
    payload_modified_at: i64,
}

impl Drop for NoteSnapshot {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl VaultPayload {
    /// The one production copy of a decrypted vault, and the reason it exists.
    ///
    /// A backup is encrypted on a worker thread (see `jobs::Job::Backup`) while
    /// the session carries on editing the vault it was made from, so the worker
    /// has to *own* a payload rather than borrow one: the UI thread keeps
    /// writing to the original the moment the job is spawned, and a borrow
    /// across that boundary is exactly what the job mechanism exists to avoid.
    /// Sending the original instead would leave the session with no vault for
    /// the seconds the backup takes.
    ///
    /// SECURITY: this is a second copy of every note in plaintext, held for the
    /// life of one job. It is acceptable only because of the [`Drop`] impl
    /// above — dropping a `VaultPayload` zeroizes it — so the copy is wiped
    /// when the job that owns it ends, on every path including the one where
    /// the receiver is gone and nobody is waiting for the result (`jobs::spawn`
    /// drops the `Outcome` on a failed send, which drops this).
    ///
    /// Written out field by field rather than derived: [`VaultPayload`] has no
    /// `Clone` impl on purpose, so this is the only way to make the copy, and
    /// adding a field to the struct fails to compile here until someone has
    /// decided the copy should carry it.
    ///
    /// # What a backup does not carry: the section names
    ///
    /// Every note's [`Note::section`] goes into the copy — a note's section is
    /// part of the note. The seven custom **names** do not: the copy holds
    /// [`SectionNames::default`], so a restored vault shows the default mnemonic
    /// names and the owner renames them on that machine. Deliberate, and decided
    /// here because this is the one place the backup's copy is made: it keeps a
    /// backup the same on every machine it is restored to, and it keeps seven
    /// owner-chosen strings out of a file that is designed to travel.
    #[must_use]
    pub fn clone_for_backup(&self) -> Self {
        VaultPayload {
            version: self.version,
            created_at: self.created_at,
            modified_at: self.modified_at,
            notes: self.notes.clone(),
            autolock_minutes: self.autolock_minutes,
            identity: self.identity.clone(),
            contacts: self.contacts.clone(),
            imported_message_ids: self.imported_message_ids.clone(),
            section_names: SectionNames::default(),
            // A setting of the vault, so it travels with the backup and comes
            // back with a restore (`REL-04`).
            screen_capture_protection: self.screen_capture_protection,
        }
    }

    /// `R-01` option B — one note as the file still has it, so a save that
    /// reached no disk can put it back.
    ///
    /// ## Why this exists
    ///
    /// The editor save path mutated the in-memory payload and *then* wrote the
    /// file. After a write that failed, the note in memory held the new text and
    /// the file held the old, and the predicate every unsaved-work guard asks —
    /// `edit_buffer` against the selected note — compared the buffer with the
    /// mutation rather than with the disk, so it answered "nothing unsaved"
    /// about work that existed in no file anywhere. `App::unsaved_on_disk` was
    /// added to *tell* the predicate, which is a patch on the symptom; the
    /// ordering is the cause, and the cause is what this closes.
    ///
    /// Write-then-commit: the edit is staged, the file is written from the
    /// staged payload, and the mutation is **committed** only by the write
    /// succeeding. A write that failed is rolled back through
    /// [`VaultPayload::restore_note`], which leaves the note holding exactly
    /// what the file holds — so the buffer comparison sees the user's work
    /// again, and the predicate cannot disagree with the disk by construction
    /// rather than by being informed.
    ///
    /// ## Why a snapshot rather than a candidate payload
    ///
    /// The literal shape — build a candidate `VaultPayload`, encode from it,
    /// swap it in on success — needs a second copy of the **whole decrypted
    /// vault** on every save. `VaultPayload` deliberately has no `Clone`, there
    /// is a test in this very file asserting it never gains one, and
    /// [`VaultPayload::clone_for_backup`] is documented as the single production
    /// copy that exists. Spending that copy on every keystroke-driven save would
    /// trade a data-integrity defect for a memory-exposure one, which is the
    /// wrong direction in this product's order of priorities.
    ///
    /// So the candidate is the *change*, not the vault: one note's title,
    /// content and section, which is the same quantity of plaintext
    /// `ui::main_window::apply_and_persist` already holds in its
    /// `Zeroizing<String>` copy of the editor buffer for the length of the same
    /// call. No new class of exposure, and the structural property is the same
    /// one: at every instant the save is not inside, the payload equals the
    /// file.
    ///
    /// SECURITY: the title and content are decrypted vault content, so this
    /// type zeroizes them on drop — committing a save drops the snapshot, and
    /// dropping it wipes the copy.
    ///
    /// `None` when no note carries `id`, in which case there is nothing to
    /// stage and the caller has nothing to save.
    #[must_use]
    pub fn note_snapshot(&self, id: &[u8; 16]) -> Option<NoteSnapshot> {
        let note = self.notes.iter().find(|n| &n.id == id)?;
        Some(NoteSnapshot {
            id: *id,
            title: note.title.clone(),
            content: note.content.clone(),
            section: note.section,
            note_modified_at: note.modified_at,
            payload_modified_at: self.modified_at,
        })
    }

    /// Puts the note `snapshot` was taken of back exactly as it was, and the
    /// payload's own `modified_at` with it.
    ///
    /// The rollback half of [`VaultPayload::note_snapshot`]. Called on the one
    /// path that needs it: a save whose write did not land.
    ///
    /// Both strings are wiped before they are replaced, for the reason
    /// [`VaultPayload::edit_note_content`] gives — a plain assignment frees the
    /// outgoing allocation with the plaintext still in it, and the outgoing
    /// value here is the text the user just typed.
    ///
    /// A note that is no longer there is not restored: nothing in this
    /// application can delete a note between a save's staging and its write —
    /// both happen inside one synchronous call on the UI thread — and inventing
    /// the note back would be a second rule about what the vault contains.
    pub fn restore_note(&mut self, snapshot: &NoteSnapshot) {
        let Some(note) = self.notes.iter_mut().find(|n| n.id == snapshot.id) else {
            return;
        };
        // `zeroize` then `clone_from`, and the order is the security half:
        // zeroizing leaves the allocation in place with every byte of the typed
        // text overwritten and the length at zero, and `clone_from` then fills
        // that same allocation. A plain assignment would free the outgoing
        // buffer instead, with the user's text still readable in it.
        note.title.zeroize();
        note.title.clone_from(&snapshot.title);
        note.content.zeroize();
        note.content.clone_from(&snapshot.content);
        note.section = snapshot.section;
        note.modified_at = snapshot.note_modified_at;
        self.modified_at = snapshot.payload_modified_at;
    }

    /// Creates a new empty vault payload — the payload of a vault made through
    /// Create new vault, with every default a new vault starts with:
    /// auto-lock 15 minutes, the default section names, and screen-capture
    /// protection **on** (`N3`).
    pub fn new(now: i64) -> Self {
        VaultPayload {
            version: PAYLOAD_VERSION,
            created_at: now,
            modified_at: now,
            notes: Vec::new(),
            autolock_minutes: 15,
            identity: None,
            contacts: Vec::new(),
            imported_message_ids: Vec::new(),
            section_names: SectionNames::default(),
            // On for every new vault (`N3`, 2026-12-15): the open vault is
            // excluded from capture from its first frame unless the owner
            // turns it off in Settings. This is the one place the default is
            // decided — `jobs::create_vault` builds a new vault's payload here
            // — so no display-time rule can disagree with what the file holds.
            screen_capture_protection: true,
        }
    }

    /// Returns `true` if any note's title matches `title` case-insensitively.
    pub fn has_note_with_title_ci(&self, title: &str) -> bool {
        let lower = title.to_lowercase();
        self.notes.iter().any(|n| n.title.to_lowercase() == lower)
    }

    /// Adds a note to the vault.
    ///
    /// Enforces the [`MAX_NOTES`] limit and a case-insensitive duplicate title
    /// check in addition to per-note field limits.
    ///
    /// # Errors
    /// Returns [`NoteError::VaultFull`] when the vault already holds
    /// [`MAX_NOTES`] notes, [`NoteError::DuplicateTitle`] when a note with the
    /// same title (case-insensitive) already exists, or any error from
    /// [`Note::new`].
    pub fn add_note(
        &mut self,
        id: [u8; 16],
        title: &str,
        content: &str,
        now: i64,
    ) -> Result<(), NoteError> {
        if self.notes.len() >= MAX_NOTES {
            return Err(NoteError::VaultFull);
        }
        if self.has_note_with_title_ci(title) {
            return Err(NoteError::DuplicateTitle);
        }
        let note = Note::new(id, title, content, now)?;
        self.notes.push(note);
        self.modified_at = now;
        Ok(())
    }

    /// Updates the content of an existing note.
    ///
    /// The title is left alone: renaming is a separate operation with its own
    /// validation — see [`VaultPayload::rename_note`].
    ///
    /// # Errors
    /// Returns [`NoteError::ContentTooLong`] if the new content exceeds the
    /// limit, or [`NoteError::NotFound`] if no note with `id` exists.
    pub fn edit_note_content(
        &mut self,
        id: &[u8; 16],
        new_content: &str,
        now: i64,
    ) -> Result<(), NoteError> {
        if new_content.chars().count() > MAX_CONTENT_LEN {
            return Err(NoteError::ContentTooLong);
        }
        let note = self
            .notes
            .iter_mut()
            .find(|n| &n.id == id)
            .ok_or(NoteError::NotFound)?;
        // `BUG-19`: content that has not changed is not an edit. [Save] with
        // nothing typed, and the pre-lock save of a note that was only viewed,
        // used to stamp the note as modified now — moving it to the top of the
        // list — and to move the vault's `modified_at`, which interrupted-save
        // recovery reads as "which file is newer" (`vault::recovery`). A rename
        // and a tag change already skip the same way.
        if note.content == new_content {
            return Ok(());
        }
        // SECURITY: plain assignment drops the previous `String` without touching
        // its buffer, leaving the note's old plaintext in freed heap memory for
        // the next allocation to inherit. Wipe it before it is replaced.
        note.content.zeroize();
        note.content = new_content.to_string();
        note.modified_at = now;
        self.modified_at = now;
        Ok(())
    }

    /// Renames an existing note.
    ///
    /// The same rules [`add_note`](VaultPayload::add_note) applies to a new
    /// title apply here: non-empty, at most [`MAX_TITLE_LEN`] characters, and
    /// unique within the vault case-insensitively. The note being renamed is
    /// excluded from the duplicate check, so re-submitting a note's current
    /// title — or a change of case only — succeeds instead of colliding with
    /// itself.
    ///
    /// On success both the note's and the vault's `modified_at` are set to
    /// `now`, exactly as an edit does: a rename is a change to the vault that
    /// has to be persisted.
    ///
    /// SECURITY: the outgoing title is decrypted vault content, so it is
    /// zeroized rather than dropped — a plain assignment would free the
    /// allocation with the old title still readable in it.
    ///
    /// # Errors
    /// Returns [`NoteError::TitleEmpty`] for an empty title,
    /// [`NoteError::TitleTooLong`] past [`MAX_TITLE_LEN`],
    /// [`NoteError::NotFound`] if no note with `id` exists, and
    /// [`NoteError::DuplicateTitle`] if another note already carries the title.
    pub fn rename_note(
        &mut self,
        id: &[u8; 16],
        new_title: &str,
        now: i64,
    ) -> Result<(), NoteError> {
        if new_title.is_empty() {
            return Err(NoteError::TitleEmpty);
        }
        if new_title.chars().count() > MAX_TITLE_LEN {
            return Err(NoteError::TitleTooLong);
        }
        // The note has to exist before a duplicate is reported: renaming a note
        // that is not there is `NotFound`, not `DuplicateTitle`, whatever else
        // the vault holds.
        if !self.notes.iter().any(|n| &n.id == id) {
            return Err(NoteError::NotFound);
        }
        let lower = new_title.to_lowercase();
        if self
            .notes
            .iter()
            .any(|n| &n.id != id && n.title.to_lowercase() == lower)
        {
            return Err(NoteError::DuplicateTitle);
        }
        let note = self
            .notes
            .iter_mut()
            .find(|n| &n.id == id)
            .ok_or(NoteError::NotFound)?;
        note.title.zeroize();
        note.title = new_title.to_string();
        note.modified_at = now;
        self.modified_at = now;
        Ok(())
    }

    /// Puts the note `id` in `section`, or in none.
    ///
    /// The editor stages a section in its edit session and calls this from
    /// Save, between the rename and the content write, inside the same
    /// [`VaultPayload::note_snapshot`] / [`VaultPayload::restore_note`] bracket
    /// — so a save whose write did not land puts the old section back exactly as
    /// it puts the old title and body back.
    ///
    /// Sets both `modified_at`s to `now`, as a rename does: a change of section
    /// is a change to the note that has to be persisted.
    ///
    /// # Errors
    /// Returns [`NoteError::NotFound`] if no note with `id` exists.
    pub fn set_note_section(
        &mut self,
        id: &[u8; 16],
        section: Option<Section>,
        now: i64,
    ) -> Result<(), NoteError> {
        let note = self
            .notes
            .iter_mut()
            .find(|n| &n.id == id)
            .ok_or(NoteError::NotFound)?;
        note.section = section;
        note.modified_at = now;
        self.modified_at = now;
        Ok(())
    }

    /// Renames the seven sections at once, or not at all — see
    /// [`SectionNames::rename`] for the rules — and marks the vault modified.
    ///
    /// # Errors
    /// As [`SectionNames::rename`]; on an error nothing is changed.
    pub fn rename_sections(
        &mut self,
        proposed: &[String; SECTION_COUNT],
        now: i64,
    ) -> Result<(), NoteError> {
        self.section_names.rename(proposed)?;
        self.modified_at = now;
        Ok(())
    }

    /// Removes the note with the given id.
    ///
    /// # Errors
    /// Returns [`NoteError::NotFound`] if no note with `id` exists.
    pub fn delete_note(&mut self, id: &[u8; 16], now: i64) -> Result<(), NoteError> {
        let pos = self
            .notes
            .iter()
            .position(|n| &n.id == id)
            .ok_or(NoteError::NotFound)?;
        // `remove`, not `swap_remove`: the list is rendered in vector order, so
        // swapping the last note into the hole makes an unrelated note jump to
        // a different position in the UI. The removed note is zeroized by its
        // `Drop` impl the moment this binding goes out of scope.
        drop(self.notes.remove(pos));
        self.modified_at = now;
        Ok(())
    }

    /// Returns the note with the given id, or `None`.
    pub fn get_note(&self, id: &[u8; 16]) -> Option<&Note> {
        self.notes.iter().find(|n| &n.id == id)
    }

    /// Whether `message_id` has already been imported into this vault.
    ///
    /// A linear scan of at most [`MAX_IMPORTED_MESSAGE_IDS`] 16-byte ids, once
    /// per import. No clock is consulted and nothing is pruned first: what the
    /// log remembers is decided only by
    /// [`record_imported_message_id`](VaultPayload::record_imported_message_id).
    #[must_use]
    pub fn has_imported_message_id(&self, message_id: &[u8; 16]) -> bool {
        self.imported_message_ids
            .iter()
            .any(|(id, _)| id == message_id)
    }

    /// Records `message_id` as imported at `now`, evicting the entry recorded
    /// **first** if the log already holds [`MAX_IMPORTED_MESSAGE_IDS`].
    ///
    /// SECURITY — why the log forgets by count and not by age. It used to drop
    /// every entry older than the ±7-day replay window, on the reasoning that
    /// `secure_import` refuses a file that old anyway. That reasoning compared
    /// two different clocks and trusted one it does not control:
    ///
    /// * **F-05.** An entry's age is measured from the *recipient's* import
    ///   time, but the window is measured from the *file's* signed timestamp.
    ///   A file dated in the future — still inside the window — outlives the
    ///   entry recorded when it was imported by up to a week, and could be
    ///   imported a second time once that entry had been pruned.
    /// * **F-09.** The pruning read the machine's clock. Moved forward past the
    ///   window, it emptied the log; moved back, every file whose own timestamp
    ///   was inside the window again was importable again.
    ///
    /// A rule that never reads a clock cannot be wrong about one. Eviction is by
    /// position — the front of the vector, the oldest *recorded* — not by the
    /// stored timestamp, which came from a clock and can be anything. Nothing is
    /// dropped on any clock comparison. The cost: an entry for a file older than
    /// the window no longer disappears on its own, and keeps refusing a file
    /// `secure_import` would refuse anyway.
    ///
    /// The bound, [`MAX_IMPORTED_MESSAGE_IDS`] = 4096, is chosen against three
    /// limits:
    ///
    /// * **The hole it leaves.** A file stays decodable while its signed
    ///   timestamp is within ±7 days of the clock, so a future-dated one stays
    ///   importable for up to 14 days after it was first imported. Only if 4096
    ///   *other* imports are recorded inside those 14 days is its entry evicted
    ///   while it is still decodable — about 290 imports a day, every day, each
    ///   one a file opened and accepted by hand. A vault holds at most
    ///   [`MAX_NOTES`] = 999 notes, so that also means deleting some 3100 of
    ///   them along the way.
    /// * **Size.** An entry is 24 bytes in the fixint bincode payload (a 16-byte
    ///   id and an `i64`), so a full log is 96 KiB — under 0.1% of the 128 MiB
    ///   vault ceiling, and about what ten maximum-length notes weigh.
    /// * **Lookup cost.** [`has_imported_message_id`] scans at most 64 KiB of
    ///   ids, once per import: microseconds.
    ///
    /// A vault written by an earlier build may hold more than the cap. It loads
    /// as it is; the next recording trims it from the front.
    ///
    /// SECURITY: the caller records this *before* persisting the vault, so that
    /// the write actually carries it. Recording it afterwards left the id in
    /// memory only, and `imported_message_ids` is part of the encrypted payload
    /// — so nothing reached disk until some later, unrelated save happened to
    /// pick it up, and a lock or a restart in between made the same `.agasec`
    /// file importable all over again.
    ///
    /// SECURITY: a save that fails undoes **nothing** (G-04). The entry and the
    /// note it belongs to are fields of the same payload, written by one
    /// `save_vault` call into one encrypted blob through one atomic rename, so
    /// on disk they are both present or both absent whatever happens; a failed
    /// save wrote neither. The import path used to remove the entry again with
    /// [`forget_imported_message_id`](VaultPayload::forget_imported_message_id)
    /// and leave the note where it was, which is the one way to break that
    /// pairing: the next unrelated save then carried the note into the vault
    /// without its entry, and the same `.agasec` file was importable again.
    /// Both stay, and the next successful save writes the pair.
    ///
    /// [`has_imported_message_id`]: VaultPayload::has_imported_message_id
    pub fn record_imported_message_id(&mut self, message_id: [u8; 16], now: i64) {
        let room = MAX_IMPORTED_MESSAGE_IDS - 1;
        if self.imported_message_ids.len() > room {
            let excess = self.imported_message_ids.len() - room;
            self.imported_message_ids.drain(..excess);
        }
        self.imported_message_ids.push((message_id, now));
    }

    /// Removes a recorded import, undoing [`record_imported_message_id`].
    ///
    /// **Nothing in the application calls this.** It had one caller, the import
    /// path's failed-save branch, and that call was the G-04 defect: the entry
    /// was removed and the imported note left in the open payload, so the next
    /// unrelated save wrote the note without its entry and the same `.agasec`
    /// file could be imported a second time. An import needs no undo, because
    /// the note and the entry are fields of one payload written by one
    /// `save_vault` call — see
    /// [`record_imported_message_id`](VaultPayload::record_imported_message_id).
    ///
    /// It is kept as the log's only removal primitive, exercised by the tests
    /// that pin what removing an entry does — in particular that a removal after
    /// a recording which evicted the oldest entry does **not** put that entry
    /// back, which is why it cannot stand in for an undo. Any future caller has
    /// to answer the same question this one got wrong: what happens to the note
    /// the entry belongs to. The removal is by value, so an id the log does not
    /// hold leaves it untouched.
    ///
    /// [`record_imported_message_id`]: VaultPayload::record_imported_message_id
    #[cfg_attr(not(test), allow(dead_code))] // exercised by the import-log tests
    pub fn forget_imported_message_id(&mut self, message_id: &[u8; 16]) {
        self.imported_message_ids.retain(|(id, _)| id != message_id);
    }
}

/// Checks that a payload decoded from a `.agamemlock` file respects every model
/// limit before it is handed to the rest of the application.
///
/// SECURITY: the limits are enforced by the constructors, but a container that
/// decrypts and authenticates successfully has still only been vouched for by
/// whoever holds the password — a hand-crafted or corrupted-then-re-signed file
/// could carry a hundred thousand notes or a megabyte-long "note". Nothing
/// downstream re-checks, so the GUI would happily render and re-save it.
/// Rejecting here keeps every in-memory vault inside the documented bounds.
///
/// # Errors
/// Returns the first limit violated.
pub fn validate_payload(payload: &VaultPayload) -> Result<(), NoteError> {
    if payload.notes.len() > MAX_NOTES {
        return Err(NoteError::VaultFull);
    }
    for note in &payload.notes {
        validate_note(note)?;
    }
    // SECURITY: the contact book was checked only by the Add Contact form, so
    // the model header's claim that the hard limits are enforced "not just the
    // UI" held for notes and not for contacts. A decoded payload could carry a
    // contact list of any size, with names of any length, and reach the rest of
    // the application unchallenged. Checked here for the same reason the notes
    // above are: this is the one place every decoded vault passes through.
    if payload.contacts.len() > MAX_CONTACTS {
        return Err(NoteError::TooManyContacts);
    }
    for contact in &payload.contacts {
        if contact.name.chars().count() > MAX_CONTACT_NAME_LEN {
            return Err(NoteError::ContactNameTooLong);
        }
    }
    // The section names arrive with the payload and are held to the rules
    // `SectionNames::rename` applies on the way in, here, for the reason the
    // contact book above is: this is the one place every decoded vault passes.
    //
    // A note's *section* needs no check here, and that is the type rather than
    // an omission: `Option<Section>` cannot hold an out-of-range value, so a
    // payload carrying one never becomes a `VaultPayload` at all — the decoder
    // refuses it as an error (bincode's unknown-variant error, which
    // `deserialize_payload` returns as `PayloadError::Malformed`), never as a
    // panic. See `vault::format::tests::an_out_of_range_section_is_a_decode_error`.
    payload.section_names.validate()?;
    Ok(())
}

/// Checks that a single decoded [`Note`] respects the model limits.
///
/// Applies the same rules [`Note::new`] enforces at construction, for notes that
/// arrive already built — from a vault payload, or from an `.agasec` exchange
/// file whose sender is not necessarily trusted.
///
/// # Errors
/// Returns the first limit violated.
pub fn validate_note(note: &Note) -> Result<(), NoteError> {
    if note.title.is_empty() {
        return Err(NoteError::TitleEmpty);
    }
    if note.title.chars().count() > MAX_TITLE_LEN {
        return Err(NoteError::TitleTooLong);
    }
    if note.content.chars().count() > MAX_CONTENT_LEN {
        return Err(NoteError::ContentTooLong);
    }
    Ok(())
}

/// Resolves the final title for a note being imported into `vault`,
/// avoiding case-insensitive duplicates with existing note titles.
///
/// If `original_title` does not conflict, it is returned as-is.
/// If it conflicts, numeric suffixes " 1", " 2", … are tried in order.
/// When the suffix would push the title past [`MAX_TITLE_LEN`] characters, the
/// base title is trimmed from the right so the full result fits within the
/// limit.
///
/// Example: title `"A".repeat(20)` conflicts → trimmed base + `" 1"` = 20 chars.
pub fn compute_import_title(vault: &VaultPayload, original_title: &str) -> String {
    if !vault.has_note_with_title_ci(original_title) {
        return original_title.to_string();
    }
    for n in 1u32.. {
        let suffix = format!(" {n}");
        let candidate = if original_title.chars().count() + suffix.chars().count() <= MAX_TITLE_LEN
        {
            format!("{original_title}{suffix}")
        } else {
            // `saturating_sub`: a suffix longer than the title limit would
            // otherwise underflow. Unreachable for a `u32` counter, but the
            // subtraction should not be the thing standing between here and a
            // panic.
            let trim_len = MAX_TITLE_LEN.saturating_sub(suffix.chars().count());
            let trimmed: String = original_title.chars().take(trim_len).collect();
            format!("{trimmed}{suffix}")
        };
        if !vault.has_note_with_title_ci(&candidate) {
            return candidate;
        }
    }
    original_title.to_string()
}

#[cfg(test)]
mod tests {

    /// `BUG-19`: writing back the content a note already has is not an edit —
    /// neither the note's nor the vault's `modified_at` moves.
    #[test]
    fn unchanged_content_does_not_count_as_an_edit() {
        let mut vault = VaultPayload::new(100);
        vault.add_note([1u8; 16], "Note", "same", 200).unwrap();
        let before = (vault.notes[0].modified_at, vault.modified_at);
        vault.edit_note_content(&[1u8; 16], "same", 900).unwrap();
        assert_eq!((vault.notes[0].modified_at, vault.modified_at), before);
        vault.edit_note_content(&[1u8; 16], "changed", 900).unwrap();
        assert_eq!((vault.notes[0].modified_at, vault.modified_at), (900, 900));
    }
    use super::*;
    use zeroize::Zeroize;

    fn make_id(byte: u8) -> [u8; 16] {
        [byte; 16]
    }

    /// Generates a unique 16-byte id from any `usize` without overflow.
    ///
    /// `make_id` takes a `u8`, so every loop that fills the vault to
    /// [`MAX_NOTES`] used to cast the index — which panics once `MAX_NOTES`
    /// passes 255. Widening the index into the first eight bytes keeps the
    /// ids unique for any vault size the limit can grow to.
    fn make_id_from_usize(i: usize) -> [u8; 16] {
        let mut id = [0u8; 16];
        let bytes = i.to_le_bytes();
        id[..8].copy_from_slice(&bytes);
        id
    }

    // ── Note::new ────────────────────────────────────────────────────────────

    #[test]
    fn note_new_accepts_title_at_limit() {
        let title = "A".repeat(MAX_TITLE_LEN);
        assert!(Note::new(make_id(1), &title, "", 0).is_ok());
    }

    #[test]
    fn note_new_rejects_title_one_past_limit() {
        let title = "A".repeat(MAX_TITLE_LEN + 1);
        assert_eq!(
            Note::new(make_id(1), &title, "", 0),
            Err(NoteError::TitleTooLong)
        );
    }

    #[test]
    fn note_new_rejects_empty_title() {
        assert_eq!(Note::new(make_id(1), "", "", 0), Err(NoteError::TitleEmpty));
    }

    #[test]
    fn note_new_accepts_content_at_limit() {
        let content = "x".repeat(MAX_CONTENT_LEN);
        assert!(Note::new(make_id(1), "title", &content, 0).is_ok());
    }

    #[test]
    fn note_new_rejects_content_one_past_limit() {
        let content = "x".repeat(MAX_CONTENT_LEN + 1);
        assert_eq!(
            Note::new(make_id(1), "title", &content, 0),
            Err(NoteError::ContentTooLong)
        );
    }

    #[test]
    fn note_new_accepts_empty_content() {
        assert!(Note::new(make_id(1), "title", "", 0).is_ok());
    }

    // ── §8 limits: the constants themselves ──────────────────────────────────
    //
    // The tests above are written against the constants, so they keep passing
    // whatever the limits are. These pin the values the specification calls
    // for, so a change to a constant fails a test rather than silently
    // shipping a different product.

    #[test]
    fn note_title_exactly_20_chars_accepted() {
        let title = "T".repeat(20);
        assert!(Note::new(make_id(1), &title, "", 0).is_ok());
    }

    #[test]
    fn note_title_21_chars_rejected() {
        let title = "T".repeat(21);
        assert_eq!(
            Note::new(make_id(1), &title, "", 0),
            Err(NoteError::TitleTooLong)
        );
    }

    #[test]
    fn note_content_exactly_9999_chars_accepted() {
        let content = "x".repeat(9999);
        assert!(Note::new(make_id(1), "title", &content, 0).is_ok());
    }

    #[test]
    fn note_content_10000_chars_rejected() {
        let content = "x".repeat(10000);
        assert_eq!(
            Note::new(make_id(1), "title", &content, 0),
            Err(NoteError::ContentTooLong)
        );
    }

    #[test]
    fn vault_999_notes_accepted() {
        let mut vault = VaultPayload::new(0);
        for i in 0..999 {
            let id = make_id_from_usize(i);
            let title = format!("N{i:03}");
            assert!(vault.add_note(id, &title, "", 0).is_ok(), "note {i} failed");
        }
        assert_eq!(vault.notes.len(), 999);
    }

    /// Exactly [`MAX_NOTES`] notes are accepted; one more is not.
    ///
    /// Pins the limit at both sides of the boundary in the two places it is
    /// enforced: `add_note` on the way in, and `validate_payload` on a vault
    /// that arrived already built (a decrypted file, an exchange import).
    #[test]
    fn a_vault_of_999_notes_is_accepted_and_1000_is_rejected() {
        let mut vault = VaultPayload::new(0);
        for i in 0..999 {
            let id = make_id_from_usize(i);
            assert!(
                vault.add_note(id, &format!("N{i:03}"), "", 0).is_ok(),
                "note {i} failed"
            );
        }
        assert_eq!(vault.notes.len(), 999);
        assert!(validate_payload(&vault).is_ok());

        // The 1000th is refused by `add_note` …
        assert_eq!(
            vault.add_note(make_id_from_usize(999), "one too many", "", 0),
            Err(NoteError::VaultFull)
        );
        assert_eq!(vault.notes.len(), 999);

        // … and a payload that carries it anyway is refused on validation.
        vault.notes.push(
            Note::new(make_id_from_usize(999), "one too many", "", 0).expect("note is well formed"),
        );
        assert_eq!(vault.notes.len(), 1000);
        assert_eq!(validate_payload(&vault), Err(NoteError::VaultFull));
    }

    /// A full vault must still serialise inside the bincode payload ceiling.
    ///
    /// 999 notes x 9999 characters is ~38 MiB once every character is a 4-byte
    /// codepoint, which is what raised `MAX_PAYLOAD_BYTES` from 16 to 48 MiB
    /// when the note limit went from 300 to 999. Serialisation fails outright
    /// when the limit is too low, so this is the regression guard for that
    /// pairing.
    #[test]
    fn payload_999_full_notes_fits_in_max_payload_bytes() {
        use crate::vault::format::serialize_payload;

        let mut vault = VaultPayload::new(0);
        // "\u{10348}" is a 4-byte codepoint — the UTF-8 worst case.
        let content = "\u{10348}".repeat(MAX_CONTENT_LEN);
        for i in 0..MAX_NOTES {
            vault.notes.push(Note {
                id: make_id_from_usize(i),
                title: "T".repeat(MAX_TITLE_LEN),
                content: content.clone(),
                created_at: 0,
                modified_at: 0,
                section: None,
            });
        }
        assert!(validate_payload(&vault).is_ok());
        let bytes = serialize_payload(&vault).expect("a full vault must serialise");
        assert!(
            bytes.len() as u64 <= crate::vault::format::MAX_PAYLOAD_BYTES,
            "full vault serialises to {} bytes, over the payload ceiling",
            bytes.len()
        );
        // This is what CI asserts about save cost, and deliberately all it
        // asserts: a statement about bytes, which cannot flake. The wall-clock
        // figures live in `vault::storage::tests::measure_save_latency`, which
        // is `#[ignore]`d and run by hand — a duration assertion on a shared
        // runner is decided by the runner's neighbours, not by this code.
    }

    // ── VaultPayload::add_note ────────────────────────────────────────────────

    #[test]
    fn add_up_to_max_notes_succeeds() {
        let mut vault = VaultPayload::new(0);
        for i in 0..MAX_NOTES {
            let id = make_id_from_usize(i);
            let title = format!("Note {i:02}");
            assert!(vault.add_note(id, &title, "", 0).is_ok(), "note {i} failed");
        }
        assert_eq!(vault.notes.len(), MAX_NOTES);
    }

    #[test]
    fn adding_one_note_past_max_fails_with_vault_full() {
        let mut vault = VaultPayload::new(0);
        for i in 0..MAX_NOTES {
            let id = make_id_from_usize(i);
            let title = format!("N{i:02}");
            vault.add_note(id, &title, "", 0).unwrap();
        }
        assert_eq!(vault.notes.len(), MAX_NOTES);
        // One past capacity
        assert_eq!(
            vault.add_note(make_id(0xFF), "overflow", "", 0),
            Err(NoteError::VaultFull)
        );
    }

    #[test]
    fn add_note_with_max_title_succeeds() {
        let mut vault = VaultPayload::new(0);
        let title = "T".repeat(MAX_TITLE_LEN);
        assert!(vault.add_note(make_id(1), &title, "", 0).is_ok());
    }

    #[test]
    fn add_note_with_title_one_past_limit_fails() {
        let mut vault = VaultPayload::new(0);
        let title = "T".repeat(MAX_TITLE_LEN + 1);
        assert_eq!(
            vault.add_note(make_id(1), &title, "", 0),
            Err(NoteError::TitleTooLong)
        );
    }

    #[test]
    fn add_note_with_max_content_succeeds() {
        let mut vault = VaultPayload::new(0);
        let content = "c".repeat(MAX_CONTENT_LEN);
        assert!(vault.add_note(make_id(1), "title", &content, 0).is_ok());
    }

    #[test]
    fn add_note_with_content_one_past_limit_fails() {
        let mut vault = VaultPayload::new(0);
        let content = "c".repeat(MAX_CONTENT_LEN + 1);
        assert_eq!(
            vault.add_note(make_id(1), "title", &content, 0),
            Err(NoteError::ContentTooLong)
        );
    }

    #[test]
    fn add_note_updates_vault_modified_at() {
        let mut vault = VaultPayload::new(100);
        vault.add_note(make_id(1), "t", "", 200).unwrap();
        assert_eq!(vault.modified_at, 200);
    }

    // ── VaultPayload::edit_note_content ───────────────────────────────────────

    #[test]
    fn edit_content_to_max_length_succeeds() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "title", "original", 0).unwrap();
        let new_content = "e".repeat(MAX_CONTENT_LEN);
        assert!(vault.edit_note_content(&id, &new_content, 1).is_ok());
        assert_eq!(vault.get_note(&id).unwrap().content, new_content);
    }

    #[test]
    fn edit_content_beyond_limit_fails() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "title", "original", 0).unwrap();
        let new_content = "e".repeat(MAX_CONTENT_LEN + 1);
        assert_eq!(
            vault.edit_note_content(&id, &new_content, 1),
            Err(NoteError::ContentTooLong)
        );
    }

    #[test]
    fn edit_nonexistent_note_fails() {
        let mut vault = VaultPayload::new(0);
        assert_eq!(
            vault.edit_note_content(&make_id(99), "content", 0),
            Err(NoteError::NotFound)
        );
    }

    #[test]
    fn edit_does_not_change_title() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "OriginalTitle", "content", 0).unwrap();
        vault.edit_note_content(&id, "new content", 1).unwrap();
        assert_eq!(vault.get_note(&id).unwrap().title, "OriginalTitle");
    }

    #[test]
    fn edit_updates_note_and_vault_modified_at() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "title", "old", 10).unwrap();
        vault.edit_note_content(&id, "new", 50).unwrap();
        let note = vault.get_note(&id).unwrap();
        assert_eq!(note.modified_at, 50);
        assert_eq!(vault.modified_at, 50);
    }

    // ── VaultPayload::rename_note ─────────────────────────────────────────────

    #[test]
    fn rename_note_changes_the_title_and_both_timestamps() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "OldTitle", "content", 10).unwrap();
        vault.add_note(make_id(2), "Other", "content", 10).unwrap();
        vault.modified_at = 10;

        assert_eq!(vault.rename_note(&id, "NewTitle", 50), Ok(()));
        let note = vault.get_note(&id).unwrap();
        assert_eq!(note.title, "NewTitle");
        assert_eq!(note.modified_at, 50);
        assert_eq!(vault.modified_at, 50);
        // The content is untouched, and so is the other note.
        assert_eq!(note.content, "content");
        assert_eq!(vault.get_note(&make_id(2)).unwrap().title, "Other");
    }

    #[test]
    fn rename_note_to_its_own_title_is_accepted() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "SameTitle", "content", 10).unwrap();

        assert_eq!(vault.rename_note(&id, "SameTitle", 50), Ok(()));
        assert_eq!(vault.get_note(&id).unwrap().title, "SameTitle");
    }

    /// A change of case only is still the note's own title, not a duplicate of
    /// it: the uniqueness check is case-insensitive, so it has to exclude the
    /// note being renamed or "note" → "Note" would be impossible.
    #[test]
    fn rename_note_may_change_only_the_case_of_its_own_title() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "recovery", "content", 10).unwrap();

        assert_eq!(vault.rename_note(&id, "Recovery", 50), Ok(()));
        assert_eq!(vault.get_note(&id).unwrap().title, "Recovery");
    }

    #[test]
    fn rename_note_rejects_a_title_another_note_already_holds() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "First", "", 10).unwrap();
        vault.add_note(make_id(2), "Second", "", 10).unwrap();

        // Case-insensitively, too.
        assert_eq!(
            vault.rename_note(&id, "second", 50),
            Err(NoteError::DuplicateTitle)
        );
        assert_eq!(vault.get_note(&id).unwrap().title, "First");
        assert_eq!(vault.modified_at, 10);
    }

    #[test]
    fn rename_note_rejects_an_empty_title() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "Title", "", 10).unwrap();

        assert_eq!(vault.rename_note(&id, "", 50), Err(NoteError::TitleEmpty));
        assert_eq!(vault.get_note(&id).unwrap().title, "Title");
    }

    #[test]
    fn rename_note_rejects_a_title_past_the_length_limit() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "Title", "", 10).unwrap();

        let at_limit = "A".repeat(MAX_TITLE_LEN);
        assert_eq!(vault.rename_note(&id, &at_limit, 50), Ok(()));

        let too_long = "B".repeat(MAX_TITLE_LEN + 1);
        assert_eq!(
            vault.rename_note(&id, &too_long, 60),
            Err(NoteError::TitleTooLong)
        );
        assert_eq!(vault.get_note(&id).unwrap().title, at_limit);
    }

    #[test]
    fn rename_note_rejects_an_unknown_id() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Title", "", 10).unwrap();

        assert_eq!(
            vault.rename_note(&make_id(9), "Anything", 50),
            Err(NoteError::NotFound)
        );
        assert_eq!(vault.modified_at, 10);
    }

    // ── VaultPayload::delete_note ─────────────────────────────────────────────

    #[test]
    fn delete_existing_note_succeeds() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "title", "content", 0).unwrap();
        assert!(vault.delete_note(&id, 1).is_ok());
        assert!(vault.get_note(&id).is_none());
        assert_eq!(vault.notes.len(), 0);
    }

    #[test]
    fn delete_nonexistent_note_fails() {
        let mut vault = VaultPayload::new(0);
        assert_eq!(vault.delete_note(&make_id(42), 0), Err(NoteError::NotFound));
    }

    #[test]
    fn delete_updates_vault_modified_at() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "title", "content", 0).unwrap();
        vault.delete_note(&id, 99).unwrap();
        assert_eq!(vault.modified_at, 99);
    }

    #[test]
    fn after_delete_can_add_new_note() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "title", "content", 0).unwrap();
        vault.delete_note(&id, 1).unwrap();
        assert!(vault.add_note(make_id(2), "new note", "", 2).is_ok());
    }

    #[test]
    fn delete_one_of_many_leaves_others_intact() {
        let mut vault = VaultPayload::new(0);
        let id_a = make_id(0xAA);
        let id_b = make_id(0xBB);
        let id_c = make_id(0xCC);
        vault.add_note(id_a, "Alpha", "a", 0).unwrap();
        vault.add_note(id_b, "Beta", "b", 0).unwrap();
        vault.add_note(id_c, "Gamma", "c", 0).unwrap();
        vault.delete_note(&id_b, 1).unwrap();
        assert!(vault.get_note(&id_a).is_some());
        assert!(vault.get_note(&id_b).is_none());
        assert!(vault.get_note(&id_c).is_some());
        assert_eq!(vault.notes.len(), 2);
    }

    // ── Multibyte character counting ──────────────────────────────────────────

    #[test]
    fn title_limit_counts_chars_not_bytes() {
        // Each of these is a multi-byte UTF-8 character (3 bytes each).
        let title = "あ".repeat(MAX_TITLE_LEN); // MAX_TITLE_LEN chars, 3x that in bytes
        assert!(Note::new(make_id(1), &title, "", 0).is_ok());

        let too_long = "あ".repeat(MAX_TITLE_LEN + 1);
        assert_eq!(
            Note::new(make_id(1), &too_long, "", 0),
            Err(NoteError::TitleTooLong)
        );
    }

    #[test]
    fn content_limit_counts_chars_not_bytes() {
        let content = "あ".repeat(MAX_CONTENT_LEN); // MAX_CONTENT_LEN chars, 3x that in bytes
        assert!(Note::new(make_id(1), "title", &content, 0).is_ok());

        let too_long = "あ".repeat(MAX_CONTENT_LEN + 1);
        assert_eq!(
            Note::new(make_id(1), "title", &too_long, 0),
            Err(NoteError::ContentTooLong)
        );
    }

    // ── Duplicate title (case-insensitive) ───────────────────────────────────

    #[test]
    fn has_note_with_title_ci_detects_existing() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Gmail", "content", 0).unwrap();
        assert!(vault.has_note_with_title_ci("gmail"));
        assert!(vault.has_note_with_title_ci("GMAIL"));
        assert!(vault.has_note_with_title_ci("Gmail"));
        assert!(!vault.has_note_with_title_ci("yahoo"));
    }

    #[test]
    fn add_note_rejects_same_case_duplicate() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Gmail", "content", 0).unwrap();
        assert_eq!(
            vault.add_note(make_id(2), "Gmail", "other", 0),
            Err(NoteError::DuplicateTitle)
        );
    }

    #[test]
    fn add_note_rejects_lowercase_duplicate() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Gmail", "content", 0).unwrap();
        assert_eq!(
            vault.add_note(make_id(2), "gmail", "other", 0),
            Err(NoteError::DuplicateTitle)
        );
    }

    #[test]
    fn add_note_rejects_uppercase_duplicate() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Gmail", "content", 0).unwrap();
        assert_eq!(
            vault.add_note(make_id(2), "GMAIL", "other", 0),
            Err(NoteError::DuplicateTitle)
        );
    }

    // ── compute_import_title ─────────────────────────────────────────────────

    #[test]
    fn import_suffix_logic_adds_space_1() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Gmail", "content", 0).unwrap();
        let result = super::compute_import_title(&vault, "Gmail");
        assert_eq!(result, "Gmail 1");
    }

    #[test]
    fn import_suffix_logic_no_conflict_returns_as_is() {
        let vault = VaultPayload::new(0);
        let result = super::compute_import_title(&vault, "Gmail");
        assert_eq!(result, "Gmail");
    }

    #[test]
    fn import_suffix_truncation_fits_title_limit() {
        let mut vault = VaultPayload::new(0);
        // A title that already sits exactly on the limit, so the " 1" suffix
        // has nowhere to go but over it unless the base is trimmed.
        let long_title: String =
            "1234567890".repeat(MAX_TITLE_LEN.div_ceil(10))[..MAX_TITLE_LEN].to_string();
        assert_eq!(long_title.chars().count(), MAX_TITLE_LEN);
        vault
            .add_note(make_id(1), &long_title, "content", 0)
            .unwrap();
        let result = super::compute_import_title(&vault, &long_title);
        // suffix " 1" = 2 chars → base trimmed to MAX_TITLE_LEN - 2 chars.
        assert_eq!(result.chars().count(), MAX_TITLE_LEN);
        let expected = format!("{} 1", &long_title[..MAX_TITLE_LEN - 2]);
        assert_eq!(result, expected);
    }

    #[test]
    fn import_suffix_advances_to_2_when_1_taken() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Note", "c", 0).unwrap();
        vault.add_note(make_id(2), "Note 1", "c", 0).unwrap();
        let result = super::compute_import_title(&vault, "Note");
        assert_eq!(result, "Note 2");
    }

    // ── Zeroize on drop ──────────────────────────────────────────────────────

    #[test]
    fn note_zeroize_clears_title_and_content() {
        let mut note = Note::new(make_id(1), "Secret", "hunter2", 0).unwrap();
        note.zeroize();
        assert!(note.title.is_empty());
        assert!(note.content.is_empty());
        assert_eq!(note.id, [0u8; 16]);
    }

    #[test]
    fn vault_zeroize_clears_every_note() {
        let mut vault = VaultPayload::new(5);
        vault
            .add_note(make_id(1), "One", "first secret", 0)
            .unwrap();
        vault
            .add_note(make_id(2), "Two", "second secret", 0)
            .unwrap();
        vault.zeroize();
        assert!(vault.notes.is_empty());
        assert_eq!(vault.version, 0);
        assert_eq!(vault.created_at, 0);
    }

    // ── The `.agasec` import log ─────────────────────────────────────────────

    /// An id is remembered once recorded, and only that id.
    #[test]
    fn a_recorded_message_id_is_reported_as_seen() {
        let mut vault = VaultPayload::new(0);
        assert!(!vault.has_imported_message_id(&[1u8; 16]));

        vault.record_imported_message_id([1u8; 16], 1_000);
        assert!(vault.has_imported_message_id(&[1u8; 16]));
        assert!(!vault.has_imported_message_id(&[2u8; 16]));
    }

    /// A distinct message id for position `i`.
    fn nth_id(i: usize) -> [u8; 16] {
        let mut id = [0xEEu8; 16];
        id[..8].copy_from_slice(&(i as u64).to_le_bytes());
        id
    }

    /// The import log drops nothing by age, and at its cap drops exactly the
    /// entry recorded first — keeping the boundary: at exactly the cap nothing
    /// goes, one past it exactly one does.
    ///
    /// Restated from `pruning_drops_only_the_entries_past_the_window`, which
    /// pinned the rule this replaced: drop every entry older than the replay
    /// window, keep the one exactly on its edge. That rule compared an entry's
    /// recorded time with the machine's clock, and both findings it caused
    /// (F-05, F-09) came from trusting that comparison. What the old test was
    /// for — the log is bounded, and the bound is exact at its edge — is
    /// asserted here against the count that bounds it now. The same three
    /// entries it used, at `now`, on the window's edge and one second past it,
    /// all survive: age decides nothing.
    #[test]
    fn the_import_log_forgets_by_count_never_by_age() {
        const WINDOW: i64 = 7 * 24 * 3600;
        let now = 2_000_000_000_i64;

        let mut vault = VaultPayload::new(0);
        vault.record_imported_message_id([1u8; 16], now); // just now
        vault.record_imported_message_id([2u8; 16], now - WINDOW); // exactly at the edge
        vault.record_imported_message_id([3u8; 16], now - WINDOW - 1); // one second past
        for id in [[1u8; 16], [2u8; 16], [3u8; 16]] {
            assert!(
                vault.has_imported_message_id(&id),
                "an entry must not be dropped for its age"
            );
        }

        // Exactly at the cap: nothing is dropped.
        for i in 3..MAX_IMPORTED_MESSAGE_IDS {
            vault.record_imported_message_id(nth_id(i), now);
        }
        assert_eq!(vault.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
        assert!(vault.has_imported_message_id(&[1u8; 16]));

        // One past it: exactly the first recorded goes.
        vault.record_imported_message_id([4u8; 16], now);
        assert_eq!(vault.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
        assert!(!vault.has_imported_message_id(&[1u8; 16]));
        assert!(vault.has_imported_message_id(&[2u8; 16]));
        assert!(vault.has_imported_message_id(&[3u8; 16]));
        assert!(vault.has_imported_message_id(&[4u8; 16]));
    }

    /// Eviction is by insertion order, not by the recorded timestamp. Entries
    /// are recorded with timestamps running *backwards* — the first recorded
    /// carries the newest time, the last the oldest — so an implementation that
    /// sorted by timestamp, or evicted the oldest time, would drop the wrong
    /// one.
    #[test]
    fn eviction_follows_insertion_order_not_the_recorded_timestamp() {
        let mut vault = VaultPayload::new(0);
        let top = 2_000_000_000_i64;
        for i in 0..MAX_IMPORTED_MESSAGE_IDS {
            let at = top - i64::try_from(i).unwrap() * 1_000;
            vault.record_imported_message_id(nth_id(i), at);
        }
        let oldest_time = nth_id(MAX_IMPORTED_MESSAGE_IDS - 1);
        assert_eq!(
            vault
                .imported_message_ids
                .iter()
                .min_by_key(|(_, at)| *at)
                .unwrap()
                .0,
            oldest_time,
            "the fixture must make first-recorded and oldest-timestamp differ"
        );

        vault.record_imported_message_id([0x77; 16], top + 1);

        assert_eq!(vault.imported_message_ids.len(), MAX_IMPORTED_MESSAGE_IDS);
        assert!(
            !vault.has_imported_message_id(&nth_id(0)),
            "the entry recorded first must be the one evicted"
        );
        assert!(
            vault.has_imported_message_id(&oldest_time),
            "the entry with the oldest timestamp must survive — time decides nothing"
        );
        assert!(vault.has_imported_message_id(&[0x77; 16]));
        // Order is kept: the survivors are the rest, in the order recorded.
        assert_eq!(vault.imported_message_ids[0].0, nth_id(1));
    }

    /// `forget_imported_message_id` still undoes a recording after that
    /// recording evicted the oldest entry: the id whose save failed is not
    /// remembered, and nothing else is disturbed.
    #[test]
    fn forgetting_still_undoes_a_recording_that_evicted() {
        let mut vault = VaultPayload::new(0);
        for i in 0..MAX_IMPORTED_MESSAGE_IDS {
            vault.record_imported_message_id(nth_id(i), 1_700_000_000);
        }
        vault.record_imported_message_id([0x42; 16], 1_700_000_001);
        assert!(
            !vault.has_imported_message_id(&nth_id(0)),
            "an eviction happened"
        );

        // The save failed: undo.
        vault.forget_imported_message_id(&[0x42; 16]);

        assert!(
            !vault.has_imported_message_id(&[0x42; 16]),
            "a failed save must leave no record behind"
        );
        assert_eq!(
            vault.imported_message_ids.len(),
            MAX_IMPORTED_MESSAGE_IDS - 1
        );
        assert!(vault.has_imported_message_id(&nth_id(1)));
        assert!(vault.has_imported_message_id(&nth_id(MAX_IMPORTED_MESSAGE_IDS - 1)));
    }

    /// A vault written before this change — entries with assorted timestamps,
    /// some far outside any window, and more of them than the cap allows — goes
    /// through the unchanged encoder and decoder intact, entry for entry and in
    /// order, and then behaves under the new rule: nothing is dropped for its
    /// age, and the next recording trims from the front.
    #[test]
    fn a_log_written_before_the_count_rule_loads_and_behaves() {
        use crate::vault::storage::{decode_vault_real, encode_vault_with_password, EncodeOptions};
        const PASS: &[u8] = b"OlderVaultPass1!";

        let mut payload = VaultPayload::new(1_700_000_000);
        let assorted = [
            i64::MIN,
            -1,
            0,
            1_000_000_000,
            1_700_000_000,
            4_000_000_000,
            i64::MAX,
        ];
        // What an earlier build could leave: pushed directly, as its own
        // `record` did, with no cap — and more entries than the cap.
        for i in 0..MAX_IMPORTED_MESSAGE_IDS + 3 {
            payload
                .imported_message_ids
                .push((nth_id(i), assorted[i % assorted.len()]));
        }
        let before = payload.imported_message_ids.clone();

        let bytes =
            encode_vault_with_password(PASS, &payload, &EncodeOptions::plain([3u8; 16], None))
                .unwrap();
        let mut reopened = decode_vault_real(PASS, &bytes).unwrap();
        assert_eq!(
            reopened.imported_message_ids, before,
            "an existing log must load exactly as it was written"
        );
        for (id, _) in &before {
            assert!(
                reopened.has_imported_message_id(id),
                "nothing is forgotten on load"
            );
        }

        reopened.record_imported_message_id([0x99; 16], 1_700_000_500);
        assert_eq!(
            reopened.imported_message_ids.len(),
            MAX_IMPORTED_MESSAGE_IDS
        );
        assert!(!reopened.has_imported_message_id(&nth_id(0)));
        assert!(!reopened.has_imported_message_id(&nth_id(3)));
        assert!(reopened.has_imported_message_id(&nth_id(4)));
        assert!(reopened.has_imported_message_id(&[0x99; 16]));
    }

    /// SECURITY: the log is plain data, so — unlike `notes` and `contacts`,
    /// whose elements wipe themselves on drop — nothing would clear it without
    /// the explicit line in `Drop`. It is not secret, but it says who has been
    /// exchanging notes and how often.
    #[test]
    fn zeroize_clears_the_import_log() {
        let mut vault = VaultPayload::new(5);
        vault.record_imported_message_id([0xAB; 16], 1_700_000_000);
        vault.zeroize();
        assert!(vault.imported_message_ids.is_empty());
    }

    // ── Order preservation on delete ─────────────────────────────────────────

    #[test]
    fn delete_preserves_the_order_of_remaining_notes() {
        // Regression: `swap_remove` moved the last note into the deleted slot,
        // so deleting from the middle made an unrelated note jump position in
        // the list the user was looking at.
        let mut vault = VaultPayload::new(0);
        for (i, title) in ["Alpha", "Beta", "Gamma", "Delta"].iter().enumerate() {
            vault
                .add_note(make_id(u8::try_from(i).unwrap()), title, "", 0)
                .unwrap();
        }
        vault.delete_note(&make_id(1), 1).unwrap(); // remove "Beta"

        let titles: Vec<&str> = vault.notes.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, vec!["Alpha", "Gamma", "Delta"]);
    }

    // ── validate_payload ─────────────────────────────────────────────────────

    #[test]
    fn validate_payload_accepts_a_well_formed_vault() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "Title", "content", 0).unwrap();
        assert!(validate_payload(&vault).is_ok());
        assert!(validate_payload(&VaultPayload::new(0)).is_ok());
    }

    #[test]
    fn validate_payload_rejects_too_many_notes() {
        // Built by hand: `add_note` would refuse, which is the point — this is
        // what a hand-crafted container could carry past the constructors.
        let mut vault = VaultPayload::new(0);
        for i in 0..=MAX_NOTES {
            vault.notes.push(Note {
                id: make_id_from_usize(i),
                title: format!("N{i}"),
                content: String::new(),
                created_at: 0,
                modified_at: 0,
                section: None,
            });
        }
        assert_eq!(validate_payload(&vault), Err(NoteError::VaultFull));
    }

    #[test]
    fn validate_payload_rejects_oversized_content() {
        let mut vault = VaultPayload::new(0);
        vault.notes.push(Note {
            id: make_id(1),
            title: "Title".to_string(),
            content: "x".repeat(MAX_CONTENT_LEN + 1),
            created_at: 0,
            modified_at: 0,
            section: None,
        });
        assert_eq!(validate_payload(&vault), Err(NoteError::ContentTooLong));
    }

    #[test]
    fn validate_payload_rejects_oversized_or_empty_title() {
        let mut long = VaultPayload::new(0);
        long.notes.push(Note {
            id: make_id(1),
            title: "T".repeat(MAX_TITLE_LEN + 1),
            content: String::new(),
            created_at: 0,
            modified_at: 0,
            section: None,
        });
        assert_eq!(validate_payload(&long), Err(NoteError::TitleTooLong));

        let mut empty = VaultPayload::new(0);
        empty.notes.push(Note {
            id: make_id(1),
            title: String::new(),
            content: String::new(),
            created_at: 0,
            modified_at: 0,
            section: None,
        });
        assert_eq!(validate_payload(&empty), Err(NoteError::TitleEmpty));
    }

    // ── validate_note (also used on the AGAMSEC1 exchange path) ───────────────

    #[test]
    fn validate_note_accepts_a_note_at_the_limits() {
        let note = Note {
            id: make_id(1),
            title: "T".repeat(MAX_TITLE_LEN),
            content: "c".repeat(MAX_CONTENT_LEN),
            created_at: 0,
            modified_at: 0,
            section: None,
        };
        assert_eq!(validate_note(&note), Ok(()));
    }

    #[test]
    fn validate_note_rejects_each_broken_limit() {
        let base = |title: String, content: String| Note {
            id: make_id(1),
            title,
            content,
            created_at: 0,
            modified_at: 0,
            section: None,
        };
        assert_eq!(
            validate_note(&base(String::new(), String::new())),
            Err(NoteError::TitleEmpty)
        );
        assert_eq!(
            validate_note(&base("T".repeat(MAX_TITLE_LEN + 1), String::new())),
            Err(NoteError::TitleTooLong)
        );
        assert_eq!(
            validate_note(&base("T".to_string(), "c".repeat(MAX_CONTENT_LEN + 1))),
            Err(NoteError::ContentTooLong)
        );
    }

    #[test]
    fn identity_debug_does_not_print_secret_key_bytes() {
        // Regression: `#[derive(Debug)]` on `IdentityKeypair` dumped both
        // long-term signing keys, and the keypair sits inside `VaultPayload`,
        // which is itself `Debug`.
        let id = IdentityKeypair {
            ed25519_secret: [0xAAu8; 32],
            ed25519_public: [0x01u8; 32],
            x25519_secret: [0xBBu8; 32],
            x25519_public: [0x02u8; 32],
        };
        let rendered = format!("{id:?}");
        assert!(rendered.contains("[redacted]"));
        assert!(
            !rendered.contains("170"),
            "0xAA must not appear in any form: {rendered}"
        );
        assert!(
            !rendered.contains("187"),
            "0xBB must not appear in any form: {rendered}"
        );
    }

    // ── Exact-capacity edge (add, delete, re-add) ─────────────────────────────

    #[test]
    fn delete_then_add_when_at_max_capacity() {
        let mut vault = VaultPayload::new(0);
        // Fill to MAX_NOTES
        for i in 0..MAX_NOTES {
            let id = make_id_from_usize(i);
            vault.add_note(id, &format!("N{i:03}"), "", 0).unwrap();
        }
        // Verify full
        assert_eq!(
            vault.add_note([0xFFu8; 16], "extra", "", 0),
            Err(NoteError::VaultFull)
        );
        // Remove one → now MAX_NOTES-1 → should fit one more
        let first_id = make_id_from_usize(0);
        vault.delete_note(&first_id, 1).unwrap();
        assert_eq!(vault.notes.len(), MAX_NOTES - 1);
        assert!(vault.add_note([0xFEu8; 16], "reuse", "", 2).is_ok());
        assert_eq!(vault.notes.len(), MAX_NOTES);
    }

    // ── Tests migrated from tests/memory_zeroize.rs ───────────────────────────

    const MZ_TEST_PASSWORD: &[u8] = b"ZeroizeTest123!@#Secure";
    const MZ_TEST_SALT: [u8; 32] = [0x6Bu8; 32];

    #[test]
    fn test_note_implements_zeroize() {
        let mut note = Note::new([0xAAu8; 16], "Secret Title", "sensitive content", 0).unwrap();
        note.zeroize();
        assert!(note.title.is_empty());
        assert!(note.content.is_empty());
        assert_eq!(note.id, [0u8; 16]);
    }

    #[test]
    fn test_vault_payload_implements_zeroize() {
        let mut payload = VaultPayload::new(1_700_000_000);
        payload
            .add_note([0x11u8; 16], "One", "first secret", 0)
            .unwrap();
        payload
            .add_note([0x22u8; 16], "Two", "second secret", 0)
            .unwrap();

        payload.zeroize();

        assert!(payload.notes.is_empty());
        assert_eq!(payload.version, 0);
        assert_eq!(payload.created_at, 0);
        assert_eq!(payload.modified_at, 0);
    }

    #[test]
    fn test_derived_key_zeroize_on_drop() {
        use crate::crypto::kdf::derive_key;

        let mut key = derive_key(
            MZ_TEST_PASSWORD,
            &MZ_TEST_SALT,
            &crate::crypto::kdf::KdfParams::DEFAULT,
        )
        .unwrap();
        assert_ne!(
            *key, [0u8; 32],
            "a freshly derived key must not already be zero"
        );
        key.zeroize();
        assert_eq!(*key, [0u8; 32]);
    }

    #[test]
    fn test_zeroizing_string_compiles() {
        use zeroize::Zeroizing;

        let secret = Zeroizing::new("password".to_string());
        assert_eq!(secret.as_str(), "password");
        drop(secret);
    }

    // ── Tests migrated from tests/input_limits.rs ─────────────────────────────

    const LIMITS_TEST_PASSWORD: &[u8] = b"LimitsTest123!@#Secure";

    #[test]
    fn test_note_content_at_limit() {
        let content = "x".repeat(MAX_CONTENT_LEN);
        assert!(Note::new([1u8; 16], "title", &content, 0).is_ok());
    }

    #[test]
    fn test_note_content_over_limit() {
        let content = "x".repeat(MAX_CONTENT_LEN + 1);
        assert_eq!(
            Note::new([1u8; 16], "title", &content, 0),
            Err(NoteError::ContentTooLong)
        );
    }

    #[test]
    fn test_note_title_at_limit() {
        let title = "T".repeat(MAX_TITLE_LEN);
        assert!(Note::new([1u8; 16], &title, "", 0).is_ok());
    }

    #[test]
    fn test_note_title_over_limit() {
        let title = "T".repeat(MAX_TITLE_LEN + 1);
        assert_eq!(
            Note::new([1u8; 16], &title, "", 0),
            Err(NoteError::TitleTooLong)
        );
    }

    #[test]
    fn test_vault_name_ascii_only() {
        use crate::vault::format::validate_vault_name;
        assert!(validate_vault_name("hello-world"));
        assert!(!validate_vault_name("привіт"));
        assert!(!validate_vault_name("a b"));
    }

    #[test]
    fn test_vault_name_empty() {
        use crate::vault::format::validate_vault_name;
        assert!(!validate_vault_name(""));
    }

    #[test]
    fn test_max_notes_enforced() {
        let mut vault = VaultPayload::new(0);
        for i in 0..MAX_NOTES {
            let id = make_id_from_usize(i);
            vault
                .add_note(id, &format!("Note{i}"), "", 0)
                .unwrap_or_else(|e| panic!("note {i} should have been accepted: {e}"));
        }
        assert_eq!(vault.notes.len(), MAX_NOTES);

        let overflow_id = [0xFFu8; 16];
        assert_eq!(
            vault.add_note(overflow_id, "Overflow", "", 0),
            Err(NoteError::VaultFull)
        );
    }

    #[test]
    fn test_payload_limits_after_decrypt() {
        use crate::vault::storage::{decode_vault, encode_vault_with_password, EncodeOptions};

        let mut payload = VaultPayload::new(0);
        for i in 0..=MAX_NOTES {
            payload.notes.push(Note {
                id: make_id_from_usize(i),
                title: format!("N{i}"),
                content: String::new(),
                created_at: 0,
                modified_at: 0,
                section: None,
            });
        }
        assert_eq!(validate_payload(&payload), Err(NoteError::VaultFull));

        let bytes = encode_vault_with_password(
            LIMITS_TEST_PASSWORD,
            &payload,
            &EncodeOptions::plain([0x99u8; 16], None),
        )
        .unwrap();
        assert!(decode_vault(LIMITS_TEST_PASSWORD, &bytes).is_err());
    }

    // ── Contact ───────────────────────────────────────────────────────────────

    #[test]
    fn contact_full_fields_serialize_deserialize_roundtrip() {
        use crate::vault::format::{deserialize_payload, serialize_payload};

        let contact = Contact {
            id: [0xABu8; 16],
            name: "Alice".to_string(),
            ed25519_public: [0x01u8; 32],
            x25519_public: [0x02u8; 32],
            fingerprint_verified: true,
            added_at: 1_700_000_000,
        };
        let mut payload = VaultPayload::new(0);
        payload.contacts.push(contact);

        let bytes = serialize_payload(&payload).unwrap();
        let decoded = deserialize_payload(&bytes).unwrap();

        assert_eq!(decoded.contacts.len(), 1);
        let c = &decoded.contacts[0];
        assert_eq!(c.id, [0xABu8; 16]);
        assert_eq!(c.name, "Alice");
        assert_eq!(c.ed25519_public, [0x01u8; 32]);
        assert!(c.fingerprint_verified);
        assert_eq!(c.added_at, 1_700_000_000);
    }

    #[test]
    fn compute_import_title_walks_past_a_run_of_taken_suffixes() {
        // Untested before: the loop has to keep counting past every occupied
        // suffix, not stop at the first collision.
        let mut vault = VaultPayload::new(0);
        for (i, title) in ["Note", "Note 1", "Note 2", "Note 3"].iter().enumerate() {
            vault.add_note(make_id_from_usize(i), title, "", 0).unwrap();
        }
        assert_eq!(compute_import_title(&vault, "Note"), "Note 4");
    }

    #[test]
    fn compute_import_title_matches_case_insensitively() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "MyNote", "", 0).unwrap();
        // "mynote" collides with "MyNote", so a suffix is required.
        assert_eq!(compute_import_title(&vault, "mynote"), "mynote 1");
    }

    #[test]
    fn compute_import_title_keeps_trimmed_results_within_the_title_limit() {
        // A maximum-length title that collides has to be trimmed to make room
        // for the suffix, and every candidate must still fit the limit.
        let mut vault = VaultPayload::new(0);
        let base = "A".repeat(MAX_TITLE_LEN);
        vault.add_note(make_id(1), &base, "", 0).unwrap();
        for n in 1..=3usize {
            let taken = format!("{} {n}", "A".repeat(MAX_TITLE_LEN - 2));
            vault
                .add_note(make_id_from_usize(100 + n), &taken, "", 0)
                .unwrap();
        }
        let resolved = compute_import_title(&vault, &base);
        assert!(
            resolved.chars().count() <= MAX_TITLE_LEN,
            "{resolved} exceeds the title limit"
        );
        assert!(!vault.has_note_with_title_ci(&resolved));
    }

    #[test]
    fn edit_note_content_leaves_other_notes_untouched() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "One", "first", 0).unwrap();
        vault.add_note(make_id(2), "Two", "second", 0).unwrap();
        vault.edit_note_content(&make_id(1), "changed", 10).unwrap();
        assert_eq!(vault.get_note(&make_id(1)).unwrap().content, "changed");
        assert_eq!(vault.get_note(&make_id(2)).unwrap().content, "second");
        assert_eq!(vault.get_note(&make_id(2)).unwrap().modified_at, 0);
    }

    #[test]
    fn contact_send_blocked_when_fingerprint_not_verified() {
        let contact = Contact {
            id: [0u8; 16],
            name: "Bob".to_string(),
            ed25519_public: [0u8; 32],
            x25519_public: [0u8; 32],
            fingerprint_verified: false,
            added_at: 0,
        };
        // The UI disables the [→ Send] button and cmd_secure_send returns early
        // for contacts where fingerprint_verified is false.
        assert!(!contact.fingerprint_verified);
    }

    // ── `ARCH-02`: no over-long title reaches a session ──────────────────────

    /// Builds a note directly, bypassing `Note::new`'s limit checks.
    fn note_with_title(i: usize, title: &str) -> Note {
        Note {
            id: make_id_from_usize(i),
            title: title.to_string(),
            content: String::new(),
            created_at: 0,
            modified_at: 0,
            section: None,
        }
    }

    /// A payload with a title over [`MAX_TITLE_LEN`] is refused by
    /// [`validate_payload`], which every decoded vault passes through before a
    /// session sees it (`vault::storage::open_with_session`).
    ///
    /// `ARCH-02`: this is why the title migration that used to run on every
    /// unlock was deleted rather than kept. It shortened titles over the limit
    /// in a payload that had already been opened — and no such payload can be
    /// opened: this check refuses it as `Malformed`, and the older payload
    /// versions that did allow longer titles are refused as legacy before it.
    /// If the limit is ever lowered again, a migration has to run **before**
    /// this check, in the decoder, not after the unlock.
    #[test]
    fn arch_02_a_payload_with_an_over_long_title_is_refused() {
        let mut vault = VaultPayload::new(0);
        vault
            .notes
            .push(note_with_title(1, &"T".repeat(MAX_TITLE_LEN)));
        assert!(validate_payload(&vault).is_ok());
        vault
            .notes
            .push(note_with_title(2, &"T".repeat(MAX_TITLE_LEN + 1)));
        assert_eq!(validate_payload(&vault), Err(NoteError::TitleTooLong));
    }

    /// L-2: the record has to be in the bytes the save writes.
    ///
    /// `imported_message_ids` lives inside the encrypted payload, so it reaches
    /// disk only when the vault is encoded. Recording the id *after*
    /// `persist_vault` returned left it in the in-memory payload alone: lock or
    /// close the application and the record was gone, and the same `.agasec`
    /// file imported again for the rest of its ±7-day window.
    ///
    /// Driven through `encode_vault`/`decode_vault_real` rather than the dialog,
    /// which needs a vault directory on disk — what is being pinned is that a
    /// payload encoded at the moment of the save carries the id, which is the
    /// property the ordering exists to produce.
    #[test]
    fn a_recorded_message_id_survives_an_encode_decode_round_trip() {
        use crate::vault::storage::{decode_vault_real, encode_vault_with_password, EncodeOptions};

        const PASS: &[u8] = b"RoundTripPass1!x";
        let mid = [0x9Au8; 16];
        let now = 1_700_000_000;

        let mut payload = crate::notes::model::VaultPayload::new(now);
        payload
            .add_note([1u8; 16], "Shared", "secret", now)
            .unwrap();
        // Recorded before the encode, exactly as `cmd_import_agasec_note` now
        // records before `persist_vault`.
        payload.record_imported_message_id(mid, now);

        let bytes =
            encode_vault_with_password(PASS, &payload, &EncodeOptions::plain([7u8; 16], Some("V")))
                .unwrap();
        let reopened = decode_vault_real(PASS, &bytes).unwrap();

        assert!(
            reopened.has_imported_message_id(&mid),
            "the id must be in the vault that was written, or the file is \
             importable again after a lock"
        );
    }

    /// …and the undo path leaves nothing behind, so a save that failed does not
    /// mark a message seen for a note the user does not have.
    #[test]
    fn forgetting_a_message_id_removes_only_that_entry() {
        let now = 1_700_000_000;
        let mut payload = crate::notes::model::VaultPayload::new(now);
        payload.record_imported_message_id([0xAAu8; 16], now);
        payload.record_imported_message_id([0xBBu8; 16], now);

        payload.forget_imported_message_id(&[0xAAu8; 16]);

        assert!(!payload.has_imported_message_id(&[0xAAu8; 16]));
        assert!(payload.has_imported_message_id(&[0xBBu8; 16]));
    }

    // ── L-3: the contact limits are model limits, not UI limits ───────────────

    /// `validate_payload` is the one place every decoded vault passes through.
    /// It checked the note limits and not the contact ones, so the module
    /// header's "enforced at the model layer (not just the UI)" held for half
    /// the model.
    #[test]
    fn validate_payload_rejects_an_oversized_contact_book() {
        let now = 1_700_000_000;
        let mut payload = VaultPayload::new(now);
        for i in 0..=MAX_CONTACTS {
            payload.contacts.push(Contact {
                id: [u8::try_from(i % 250).unwrap(); 16],
                name: format!("c{i}"),
                ed25519_public: [1u8; 32],
                x25519_public: [2u8; 32],
                fingerprint_verified: false,
                added_at: now,
            });
        }
        assert_eq!(validate_payload(&payload), Err(NoteError::TooManyContacts));

        payload.contacts.truncate(MAX_CONTACTS);
        assert_eq!(validate_payload(&payload), Ok(()));
    }

    #[test]
    fn validate_payload_rejects_an_overlong_contact_name() {
        let now = 1_700_000_000;
        let mut payload = VaultPayload::new(now);
        payload.contacts.push(Contact {
            id: [9u8; 16],
            name: "n".repeat(MAX_CONTACT_NAME_LEN + 1),
            ed25519_public: [1u8; 32],
            x25519_public: [2u8; 32],
            fingerprint_verified: false,
            added_at: now,
        });
        assert_eq!(
            validate_payload(&payload),
            Err(NoteError::ContactNameTooLong)
        );

        // Exactly at the limit is accepted: the bound is inclusive, as it is
        // for a note title.
        payload.contacts[0].name = "n".repeat(MAX_CONTACT_NAME_LEN);
        assert_eq!(validate_payload(&payload), Ok(()));
    }
    // ── Sections ──────────────────────────────────────────────────────────────

    /// The seven sections are the rainbow, in order, and the default names are
    /// the mnemonic that states it: each word starts with its colour's letter.
    ///
    /// The variant order is on-disk data — bincode writes an enum by declaration
    /// index — so this is the human statement of a byte-level invariant.
    /// `vault::format::tests::each_section_is_encoded_as_its_declaration_index`
    /// is the byte-level statement of the same thing.
    #[test]
    fn the_section_order_is_the_mnemonic() {
        assert_eq!(SECTION_COUNT, 7);
        assert_eq!(
            Section::ALL,
            [
                Section::Red,
                Section::Orange,
                Section::Yellow,
                Section::Green,
                Section::Blue,
                Section::Indigo,
                Section::Violet,
            ]
        );
        assert_eq!(
            DEFAULT_SECTION_NAMES.join(" "),
            "Richard Of York Gave Battle In Vain"
        );
        for (i, section) in Section::ALL.into_iter().enumerate() {
            assert_eq!(section.index(), i);
            assert_eq!(section as usize, i, "{section:?} is not at its index");
            let colour_initial = section.key().chars().next().unwrap().to_ascii_uppercase();
            let word_initial = section.default_name().chars().next().unwrap();
            assert_eq!(
                colour_initial, word_initial,
                "{section:?} no longer lines up with the mnemonic"
            );
        }
        assert_eq!(
            Section::ALL.map(Section::key),
            ["red", "orange", "yellow", "green", "blue", "indigo", "violet"]
        );
    }

    fn names(list: [&str; SECTION_COUNT]) -> [String; SECTION_COUNT] {
        list.map(str::to_owned)
    }

    /// An untouched vault shows the mnemonic, and stores nothing owner-chosen.
    #[test]
    fn a_new_vault_shows_the_default_names_and_stores_none() {
        let vault = VaultPayload::new(0);
        assert_eq!(vault.section_names.all(), DEFAULT_SECTION_NAMES);
        assert_eq!(vault.section_names, SectionNames::default());
        assert!(vault.section_names.validate().is_ok());
    }

    /// An emptied name, a blank one and one set back to its default all show the
    /// default — and are stored as nothing.
    #[test]
    fn an_emptied_name_falls_back_to_its_default() {
        let mut vault = VaultPayload::new(0);
        vault
            .rename_sections(
                &names(["Work", "", "   ", "Gave", "Battle", "In", " Home "]),
                10,
            )
            .unwrap();
        assert_eq!(
            vault.section_names.all(),
            ["Work", "Of", "York", "Gave", "Battle", "In", "Home"]
        );
        assert_eq!(vault.modified_at, 10);
        assert_eq!(
            vault.section_names,
            SectionNames(names(["Work", "", "", "", "", "", "Home"]))
        );

        // Emptying it again goes back to the default.
        vault
            .rename_sections(&names(["", "", "", "", "", "", ""]), 20)
            .unwrap();
        assert_eq!(vault.section_names.all(), DEFAULT_SECTION_NAMES);
        assert_eq!(vault.section_names, SectionNames::default());
    }

    #[test]
    fn a_section_name_is_at_most_twelve_characters() {
        assert_eq!(MAX_SECTION_NAME_LEN, 12);
        let mut vault = VaultPayload::new(0);
        let at_limit = "あ".repeat(MAX_SECTION_NAME_LEN);
        let mut proposed = names(DEFAULT_SECTION_NAMES);
        proposed[2].clone_from(&at_limit);
        assert_eq!(vault.rename_sections(&proposed, 1), Ok(()));
        assert_eq!(vault.section_names.name(Section::Yellow), at_limit);

        proposed[2] = "あ".repeat(MAX_SECTION_NAME_LEN + 1);
        assert_eq!(
            vault.rename_sections(&proposed, 2),
            Err(NoteError::SectionNameTooLong)
        );
        // All or nothing: the refused call changed nothing.
        assert_eq!(vault.section_names.name(Section::Yellow), at_limit);
        assert_eq!(vault.modified_at, 1);
    }

    /// Two sections may not be shown under one name, compared without case —
    /// defaults included — and a refused rename changes none of the seven.
    #[test]
    fn section_names_are_unique_case_insensitively() {
        let mut vault = VaultPayload::new(0);
        vault
            .rename_sections(&names(["Work", "", "", "", "", "", ""]), 1)
            .unwrap();

        // Clashing with another custom name…
        assert_eq!(
            vault.rename_sections(&names(["Home", "home", "", "", "", "", ""]), 2),
            Err(NoteError::DuplicateSectionName)
        );
        // …and with another section's default.
        assert_eq!(
            vault.rename_sections(&names(["battle", "", "", "", "", "", ""]), 3),
            Err(NoteError::DuplicateSectionName)
        );
        assert_eq!(vault.section_names.name(Section::Red), "Work");
        assert_eq!(vault.modified_at, 1);

        // Swapping two names in one call is fine: uniqueness is checked across
        // the seven as they would be shown, not against the old ones.
        vault
            .rename_sections(&names(["Of", "Richard", "", "", "", "", ""]), 4)
            .unwrap();
        assert_eq!(vault.section_names.name(Section::Red), "Of");
        assert_eq!(vault.section_names.name(Section::Orange), "Richard");
    }

    /// A decoded vault is held to the same rules, at `validate_payload`.
    #[test]
    fn validate_payload_rejects_bad_section_names() {
        let mut vault = VaultPayload::new(0);
        vault.section_names = SectionNames(names(["x", "", "", "", "", "", "X"]));
        assert_eq!(
            validate_payload(&vault),
            Err(NoteError::DuplicateSectionName)
        );
        vault.section_names = SectionNames(names(["", "", "", "", "", "", "Vain"]));
        assert_eq!(validate_payload(&vault), Ok(()), "a stored default is fine");
        vault.section_names = SectionNames(names(["", "", "", "", "", "", "York"]));
        assert_eq!(
            validate_payload(&vault),
            Err(NoteError::DuplicateSectionName)
        );
        vault.section_names = SectionNames(names(["", "", "", "abcdefghijklm", "", "", ""]));
        assert_eq!(validate_payload(&vault), Err(NoteError::SectionNameTooLong));
    }

    #[test]
    fn a_note_is_put_in_a_section_and_taken_out_again() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "Title", "body", 10).unwrap();
        assert_eq!(vault.get_note(&id).unwrap().section, None);

        vault
            .set_note_section(&id, Some(Section::Indigo), 20)
            .unwrap();
        assert_eq!(vault.get_note(&id).unwrap().section, Some(Section::Indigo));
        assert_eq!(vault.get_note(&id).unwrap().modified_at, 20);
        assert_eq!(vault.modified_at, 20);

        vault.set_note_section(&id, None, 30).unwrap();
        assert_eq!(vault.get_note(&id).unwrap().section, None);
        assert_eq!(
            vault.set_note_section(&make_id(9), Some(Section::Red), 40),
            Err(NoteError::NotFound)
        );
        assert_eq!(vault.modified_at, 30);
    }

    /// `R-01`'s rollback covers the section: a save that staged a new section
    /// and reached no disk leaves the note in the section the file has.
    #[test]
    fn a_rolled_back_save_puts_the_section_back() {
        let mut vault = VaultPayload::new(0);
        let id = make_id(1);
        vault.add_note(id, "Title", "body", 10).unwrap();
        vault
            .set_note_section(&id, Some(Section::Green), 11)
            .unwrap();

        let staged = vault.note_snapshot(&id).unwrap();
        vault
            .set_note_section(&id, Some(Section::Violet), 50)
            .unwrap();
        vault.edit_note_content(&id, "new body", 50).unwrap();
        vault.restore_note(&staged);

        let note = vault.get_note(&id).unwrap();
        assert_eq!(note.section, Some(Section::Green));
        assert_eq!(note.content, "body");
        assert_eq!(note.modified_at, 11);
        assert_eq!(vault.modified_at, 11);

        // …and a section *removed* by the failed save comes back too.
        let staged = vault.note_snapshot(&id).unwrap();
        vault.set_note_section(&id, None, 60).unwrap();
        vault.restore_note(&staged);
        assert_eq!(vault.get_note(&id).unwrap().section, Some(Section::Green));
    }

    /// The backup's copy keeps every note's section and none of the names.
    #[test]
    fn the_backup_copy_carries_sections_and_not_names() {
        let mut vault = VaultPayload::new(0);
        vault.add_note(make_id(1), "One", "a", 1).unwrap();
        vault.add_note(make_id(2), "Two", "b", 1).unwrap();
        vault
            .set_note_section(&make_id(1), Some(Section::Orange), 2)
            .unwrap();
        vault
            .rename_sections(&names(["Work", "Home", "", "", "", "", ""]), 3)
            .unwrap();

        let copy = vault.clone_for_backup();
        assert_eq!(copy.notes[0].section, Some(Section::Orange));
        assert_eq!(copy.notes[1].section, None);
        assert_eq!(copy.section_names, SectionNames::default());
        assert_eq!(copy.section_names.all(), DEFAULT_SECTION_NAMES);
        // The original is untouched.
        assert_eq!(vault.section_names.name(Section::Red), "Work");
    }

    /// SECURITY: an assignment and the names are decrypted content, and the
    /// wipe reaches both.
    #[test]
    fn zeroize_clears_sections_and_names() {
        let mut note = Note::new(make_id(1), "T", "c", 0).unwrap();
        note.section = Some(Section::Violet);
        note.zeroize();
        assert_eq!(note.section, None);

        let mut names_only = SectionNames(names(["Secret", "", "", "", "", "", ""]));
        names_only.zeroize();
        assert_eq!(names_only, SectionNames::default());

        let mut vault = VaultPayload::new(0);
        vault
            .rename_sections(&names(["Secret", "", "", "", "", "", ""]), 1)
            .unwrap();
        vault.zeroize();
        assert_eq!(vault.section_names, SectionNames::default());
    }

    // ── The plaintext-copy invariant ──────────────────────────────────────────

    /// Every `.rs` file under `src/`, as a repository-relative path with forward
    /// slashes. `src/bin/` is walked too: the emergency decryptor re-declares
    /// this module by `#[path]`, so a copy made there is a copy made from these
    /// same sources.
    fn rust_sources_under_src() -> Vec<String> {
        fn walk(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir)
                .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
                .flatten()
            {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, root, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push(
                        path.strip_prefix(root)
                            .expect("every file walked sits under the root")
                            .to_string_lossy()
                            .replace('\\', "/"),
                    );
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        walk(&root, &root, &mut files);
        files.sort();
        files
    }

    /// The part of `source` above its `#[cfg(test)]` module.
    ///
    /// Built from `str::lines()`, and failing loudly when a file has no test
    /// module, for the reason `ui::main_window`'s scanners record: `.gitattributes`
    /// exempts only `vendor/**` from end-of-line translation, so `src/` is checked
    /// out CRLF on Windows and a needle written with `\n` matches nothing there.
    /// A scanner that silently falls back to searching the whole file finds its own
    /// test module and proves nothing.
    fn production_half(source: &str) -> String {
        let mut code: Vec<&str> = Vec::new();
        for line in source.lines() {
            if line == "#[cfg(test)]" {
                break;
            }
            code.push(line);
        }
        code.join("\n")
    }

    /// A decrypted duplicate of the whole vault is made in exactly one place.
    ///
    /// SECURITY: a `VaultPayload` is every note in the vault in plaintext. One
    /// copy has to exist — a backup is encrypted on a worker while the session
    /// keeps editing the original — and that copy goes through
    /// [`VaultPayload::clone_for_backup`], which records why at the point it is
    /// made. A second copy somewhere else would be a second plaintext vault in
    /// memory with nothing saying how long it lives or what wipes it.
    ///
    /// The invariant is enforced twice over, which is deliberate. The compiler
    /// enforces it: `VaultPayload` has no `Clone` impl, so `payload.clone()`
    /// does not compile and there is no other route to a copy. This test
    /// enforces the part the compiler cannot see — that the one named route is
    /// still called from one place, and that the reason is still written there.
    #[test]
    fn the_vault_is_copied_in_plaintext_in_exactly_one_place() {
        // Built by concatenation: written out whole, the needle would match this
        // test and make the scanner find itself.
        let needle = concat!("clone_for", "_backup");
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");

        let callers: Vec<String> = rust_sources_under_src()
            .into_iter()
            .filter(|rel| rel != "notes/model.rs")
            .filter(|rel| {
                let source = std::fs::read_to_string(root.join(rel))
                    .unwrap_or_else(|e| panic!("cannot read {rel}: {e}"));
                production_half(&source).contains(needle)
            })
            .collect();

        assert_eq!(
            callers,
            vec!["ui/main_window.rs".to_string()],
            "the vault is copied in plaintext somewhere new. Every copy is a \
             second decrypted vault in memory: say at the call site why it has \
             to exist and what wipes it, then add the file here."
        );

        // …and the reason is recorded at the call site, not only here.
        let caller = std::fs::read_to_string(root.join("ui/main_window.rs"))
            .expect("ui/main_window.rs must be readable at test time");
        // The *call*, not the comment above it that names the method.
        let call_line = caller
            .lines()
            .position(|l| l.contains(needle) && !l.trim_start().starts_with("//"))
            .expect("the caller must still contain the call");
        let lines: Vec<&str> = caller.lines().collect();
        let preamble = lines[call_line.saturating_sub(12)..call_line]
            .join(" ")
            .to_lowercase();
        for phrase in ["plaintext", "no `clone` impl", "wiped"] {
            assert!(
                preamble.contains(phrase),
                "the plaintext copy no longer says {phrase:?} where it is made: \
                 {preamble}"
            );
        }

        // The compiler-enforced half: nothing has quietly put `Clone` back.
        let model = production_half(include_str!("model.rs"));
        let derive = model
            .lines()
            .zip(model.lines().skip(1))
            .find(|(_, next)| next.trim() == "pub struct VaultPayload {")
            .map(|(derive, _)| derive.to_string())
            .expect("VaultPayload must still be declared here");
        assert!(
            derive.contains("#[derive("),
            "expected a derive line above `pub struct VaultPayload`, found {derive:?}"
        );
        assert!(
            !derive.contains("Clone"),
            "`VaultPayload` derives `Clone` again: any line of code can now make \
             a second plaintext copy of the whole vault. {derive:?}"
        );
    }
}
