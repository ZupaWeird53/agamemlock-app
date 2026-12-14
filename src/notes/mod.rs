//! Note data model and in-memory CRUD operations.
//!
//! Sub-module:
//! - `model` — `Note` and `VaultPayload` structs with serde + zeroize derives,
//!   and limit-enforcing constructors/mutators; `Section`, the seven fixed
//!   sections a note may be filed in ("Tags" to the user), and `SectionNames`,
//!   their display names. No colour and no UI type: this module is compiled
//!   into the GUI-free emergency decryptor.

pub mod model;
