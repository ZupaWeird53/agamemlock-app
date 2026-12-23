//! Single-instance guard: prevents a second AgamemLock window for one user.
//!
//! Creates a named Windows mutex whose name is derived from the SID of the
//! account this process runs as — `Global\AgamemLockInstance_v2_` followed by
//! the SHA-256 of the SID's raw bytes in lower-case hex. One user is therefore
//! one instance, in every session that user is signed into. If the name already
//! exists, another instance is running: show an error dialog and exit.
//!
//! SECURITY: this is per **user**, in the machine-wide `Global\` namespace, and
//! it is decision D-07 taken deliberately. The name it replaced lived in
//! `Local\`, which is per **logon session**, so one user signed in twice — a
//! console session and an RDP session, or a process launched into a new session
//! — got two mutexes and two instances over one `%APPDATA%\AgamemLock`. That is
//! the consequence this change removes.
//!
//! The argument that was once made here *against* `Global\` has not vanished.
//! It has split in two, and only one half is answered:
//!
//! * **Blocking every other user: answered.** A single well-known global name
//!   would have let one user on a shared or Terminal Services host stop every
//!   other user from starting AgamemLock. A SID-derived name cannot: each
//!   account hashes to a different name, so one user's mutex is invisible to the
//!   next.
//! * **Squatting: narrower, and still real.** The name is no longer well-known,
//!   it is derived — but it is *derivable* by anyone who knows the user's SID,
//!   and a SID is not a secret. `Global\` also widens a squat's reach: the old
//!   `Local\` name could only be taken by a process inside the same logon
//!   session, while this one can be taken from any session on the machine. A
//!   process that creates the name first makes AgamemLock report "already
//!   running" and exit, because a squatted name is indistinguishable from a
//!   genuine second instance. Note that the failure path below does **not**
//!   soften this: squatting succeeds in creating the object, so it arrives as
//!   `ERROR_ALREADY_EXISTS`, not as a creation failure. It is a
//!   denial-of-start and not a route to the vault, which is why it ships with
//!   its reach stated here rather than being closed.
//!
//! WHAT THIS GUARD IS, AND WHAT IT IS NOT. It is an interface courtesy: it stops
//! a second window appearing for the same user. It is **not** what protects
//! vault data, and nothing here should be read as if it were. That is the vault
//! file lock (`vault::storage::acquire_vault_file_lock`), `save_vault`'s salt
//! check, and recovery copying before it renames — each of which holds whether
//! or not this mutex exists. Which is exactly why [`acquire`] reports three
//! outcomes rather than two: a mutex that could not be created is not evidence
//! that this process is alone, and `main()` must not proceed as though it were.
//!
//! `Global\` creation is documented as requiring `SeCreateGlobalPrivilege`,
//! which a standard account does not hold. That was probed before this change
//! was made, rather than assumed: on Windows 11, in an ordinary non-elevated
//! shell at Medium integrity, in `BUILTIN\Users` and not `Administrators`, with
//! no such privilege in the token, the global mutex was created. The restriction
//! bites in Terminal Services / RDS multi-user environments, not on a standard
//! desktop. Under MSIX package identity it was observed on 2026-10-11, x64,
//! Windows 11: a second copy launched from the Start menu was refused, which is
//! only possible if the packaged process created the `Global\` name. It stays a
//! check of the hand-run test pass on Windows for every release rather than
//! an assumption made here.

#[cfg(target_os = "windows")]
mod imp {
    use sha2::{Digest, Sha256};

    /// `Global\`, a stem, and then the SHA-256 of this user's SID in hex.
    ///
    /// The stem carries `_v2` because this is the second naming scheme: the
    /// first was the per-logon-session `Local\AgamemLockInstance_v1` that D-07
    /// replaced. Anyone who finds the object in a kernel-object browser can tell
    /// from the name which scheme created it.
    const NAME_PREFIX: &str = "Global\\AgamemLockInstance_v2_";

    /// The name existed already: another instance of *this user's* AgamemLock.
    const ERROR_ALREADY_EXISTS: u32 = 183;

    /// `Global\` was refused for want of `SeCreateGlobalPrivilege`.
    ///
    /// Named because it is the one failure this design was probed against, and
    /// because a reader of the diagnostic line should not have to look up 1314.
    /// It earns no behaviour of its own: see [`acquire`], where every creation
    /// failure is read the same way, by decision rather than by oversight.
    const ERROR_PRIVILEGE_NOT_HELD: u32 = 1314;

    /// Holds the mutex for the lifetime of the process.
    ///
    /// Deliberately neither `Send` nor `Sync`: the guard is acquired on the
    /// main thread in `main()` and dropped there when the process exits, so it
    /// never crosses a thread boundary. The `unsafe impl Send`/`Sync` that used
    /// to be here asserted a property nothing needed — and, being `unsafe`
    /// items, they tripped the crate-level `#![deny(unsafe_code)]` and broke
    /// the Windows build outright.
    pub struct SingleInstanceGuard {
        handle: winapi::um::winnt::HANDLE,
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            #[allow(unsafe_code)]
            unsafe {
                winapi::um::handleapi::CloseHandle(self.handle);
            }
        }
    }

    /// The three things [`acquire`] can find, kept apart on purpose.
    ///
    /// An `Option` cannot carry this: it has one "no" and there are two, they
    /// mean opposite things, and collapsing them is how the guarantee would go
    /// missing without anything going red.
    #[must_use]
    pub enum Acquisition {
        /// This process created the name. It is this user's only instance, and
        /// the guard holds the mutex until the process exits.
        FirstInstance(SingleInstanceGuard),
        /// The name already existed, so another instance is running — or
        /// something is squatting the name, which looks the same from here (see
        /// the module comment). `main()` shows the "already running" dialog and
        /// exits.
        AlreadyRunning,
        /// No mutex was created.
        ///
        /// This is **not** a confirmation of anything: not that this process is
        /// alone, and not that another is running. Per D-07's failure-path
        /// decision the application starts regardless — no fallback to `Local\`,
        /// no second name tried, the failure reported on stderr the way every
        /// other best-effort security step reports one, and the vault file lock
        /// left as the barrier that actually protects the data. Starting is
        /// right because this guard was never that barrier; refusing to start
        /// would turn a missing courtesy into an outage. What it must never do
        /// is read as [`Acquisition::FirstInstance`].
        Unavailable,
    }

    impl Acquisition {
        /// The guard if there is one, discarding *why* there is not.
        ///
        /// For callers to which [`Acquisition::AlreadyRunning`] and
        /// [`Acquisition::Unavailable`] genuinely mean the same thing: the
        /// stress harness's child process, which only needs to know whether it
        /// holds the mutex, and the tests.
        ///
        /// `#[cfg(test)]` is deliberate and is the point. **No production
        /// caller may have this**, because the only production caller is
        /// `main()`, and `main()` has to tell the two apart: one of them exits
        /// the process and the other starts the application. A collapse to
        /// `Option` that `main()` could reach is exactly how the guarantee
        /// would go missing with nothing going red, so the compiler is made to
        /// enforce that it cannot.
        #[cfg(test)]
        pub fn into_guard(self) -> Option<SingleInstanceGuard> {
            match self {
                Acquisition::FirstInstance(guard) => Some(guard),
                Acquisition::AlreadyRunning | Acquisition::Unavailable => None,
            }
        }
    }

    /// What `CreateMutexW` reported, before anything is done about it.
    enum CreateOutcome {
        /// The name did not exist and now does.
        First,
        /// The name existed already.
        AlreadyRunning,
        /// No object was created, with the Win32 error that said so.
        Failed(u32),
    }

    /// Reads a `CreateMutexW` result.
    ///
    /// Split out of [`acquire`] as a pure function because the branch that
    /// matters most cannot be provoked on demand: nothing a test can do will
    /// make Windows refuse a global name for want of a privilege. `created` is
    /// whether a non-null handle came back; `last_error` is the `GetLastError`
    /// taken immediately after the call.
    ///
    /// The order of the two checks is the security-relevant part. `created` is
    /// decided **first**, and a false `created` can only ever produce `Failed`,
    /// so no error code — known, unknown, or zero — can make a failed creation
    /// read as `First`.
    fn classify_create(created: bool, last_error: u32) -> CreateOutcome {
        if !created {
            return CreateOutcome::Failed(last_error);
        }
        if last_error == ERROR_ALREADY_EXISTS {
            return CreateOutcome::AlreadyRunning;
        }
        CreateOutcome::First
    }

    /// `NAME_PREFIX` plus the SHA-256 of this user's SID, NUL-terminated UTF-16.
    ///
    /// The SID is hashed rather than written out. `ConvertSidToStringSidA` would
    /// give the familiar `S-1-5-21-...` form, but it needs winapi's `sddl`
    /// feature and the `LocalFree` that matches it needs `winbase`; SHA-256 over
    /// the raw bytes needs neither, and `sha2` is already a dependency. The hash
    /// is not a secret and is not trying to be one — a SID is not secret either.
    /// It is a fixed-length encoding of one, in characters a kernel object name
    /// may contain.
    fn mutex_name() -> Option<Vec<u16>> {
        let sid = current_user_sid_bytes()?;
        let name = format!("{NAME_PREFIX}{}", hex::encode(Sha256::digest(sid)));
        Some(name.encode_utf16().chain(std::iter::once(0)).collect())
    }

    /// The raw bytes of the SID of the account this process runs as.
    ///
    /// Opens this process's token for `TOKEN_QUERY` and hands it to
    /// [`sid_bytes_from_token`], which is split out so the token is closed on
    /// every path out of the query rather than on the one that succeeds.
    #[allow(unsafe_code)]
    fn current_user_sid_bytes() -> Option<Vec<u8>> {
        use winapi::um::processthreadsapi::{GetCurrentProcess, OpenProcessToken};
        use winapi::um::winnt::{HANDLE, TOKEN_QUERY};

        let mut token: HANDLE = std::ptr::null_mut();
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle that needs no
        // closing and is valid for the call, and `token` is a live local the
        // callee writes at most once.
        let opened =
            unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } != 0;
        if !opened {
            return None;
        }
        let sid = sid_bytes_from_token(token);
        // SAFETY: `token` was opened above, is not null on this path, and is
        // used nowhere after this point.
        unsafe { winapi::um::handleapi::CloseHandle(token) };
        sid
    }

    /// The `TokenUser` query itself. See [`current_user_sid_bytes`].
    #[allow(unsafe_code)]
    fn sid_bytes_from_token(token: winapi::um::winnt::HANDLE) -> Option<Vec<u8>> {
        use winapi::um::securitybaseapi::{GetLengthSid, GetTokenInformation};
        use winapi::um::winnt::{TokenUser, TOKEN_USER};

        // Size query. It is expected to fail, and its whole job is to fill
        // `needed`, so its return value is deliberately not consulted — an
        // unchanged `needed` is what failure looks like, and that is checked.
        let mut needed: u32 = 0;
        // SAFETY: a null buffer with length 0 is the documented way to ask for
        // the required size; `needed` is a live local.
        unsafe {
            GetTokenInformation(token, TokenUser, std::ptr::null_mut(), 0, &raw mut needed);
        }
        if needed == 0 {
            return None;
        }

        // `TOKEN_USER` contains a pointer, so the buffer has to be
        // pointer-aligned, which a `Vec<u8>` is not. A `Vec<u64>` is, on both
        // Windows targets this builds for.
        let mut buf = vec![0_u64; (needed as usize).div_ceil(8)];
        // SAFETY: `buf` is at least `needed` bytes long and aligned for
        // `TOKEN_USER`; the callee writes no more than the length it is given.
        let got = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr().cast(),
                needed,
                &raw mut needed,
            )
        } != 0;
        if !got {
            return None;
        }

        // SAFETY: on success the buffer holds a `TOKEN_USER` whose `Sid` points
        // into that same buffer, so the struct and the SID are both live for as
        // long as `buf` is — which is until the end of this function.
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        if sid.is_null() {
            return None;
        }
        // SAFETY: `sid` is the SID the call above wrote into `buf`.
        let len = unsafe { GetLengthSid(sid) } as usize;
        if len == 0 {
            return None;
        }
        // SAFETY: `GetLengthSid` reports the SID's own length in bytes, and the
        // SID lies inside `buf`, which is still alive here. The slice is copied
        // out before `buf` is dropped.
        Some(unsafe { std::slice::from_raw_parts(sid.cast::<u8>(), len) }.to_vec())
    }

    /// Tries to become this user's single instance.
    ///
    /// See [`Acquisition`] for what each of the three answers means, and why a
    /// failure to create the mutex is not folded into "another instance is
    /// running".
    #[allow(unsafe_code)]
    pub fn acquire() -> Acquisition {
        let Some(name) = mutex_name() else {
            // The SID could not be read, so there is no name to create. Same
            // reading as a refused creation: no guard, and no claim either way.
            report_unavailable("this user's SID could not be read", unsafe {
                winapi::um::errhandlingapi::GetLastError()
            });
            return Acquisition::Unavailable;
        };

        // `CreateMutexW` is documented to set `ERROR_ALREADY_EXISTS` when the
        // name existed, and says nothing about clearing the thread's last error
        // when it did not. The error is therefore cleared first, so a stale 183
        // left behind by some earlier call cannot be read below as "another
        // instance is running" and stop AgamemLock starting at all. The call
        // just above this one deliberately fails with
        // `ERROR_INSUFFICIENT_BUFFER`, which makes the point less theoretical
        // than it sounds.
        //
        // SAFETY: `SetLastError` touches only the calling thread's error slot.
        unsafe { winapi::um::errhandlingapi::SetLastError(0) };
        // SAFETY: `name` is a NUL-terminated UTF-16 buffer owned by this
        // function and alive across the call, which only reads it.
        let handle =
            unsafe { winapi::um::synchapi::CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
        // SAFETY: no call intervenes between `CreateMutexW` and this, so the
        // error belongs to it. `ERROR_ALREADY_EXISTS` arrives this way even
        // though a handle was returned.
        let last_err = unsafe { winapi::um::errhandlingapi::GetLastError() };

        match classify_create(!handle.is_null(), last_err) {
            CreateOutcome::First => Acquisition::FirstInstance(SingleInstanceGuard { handle }),
            CreateOutcome::AlreadyRunning => {
                // SAFETY: a non-null handle to the existing mutex, opened by the
                // call above and not used again.
                unsafe { winapi::um::handleapi::CloseHandle(handle) };
                Acquisition::AlreadyRunning
            }
            CreateOutcome::Failed(err) => {
                let why = if err == ERROR_PRIVILEGE_NOT_HELD {
                    "the Global\\ namespace was refused for want of SeCreateGlobalPrivilege"
                } else {
                    "CreateMutexW failed"
                };
                report_unavailable(why, err);
                Acquisition::Unavailable
            }
        }
    }

    /// Notes an absent guard on stderr, the way the other best-effort security
    /// steps note theirs — `security::memlock` on a refused `VirtualLock`,
    /// `security::screenshot` on a desktop that will not take the capture
    /// affinity. It says what is gone and what still holds, because the one
    /// thing a reader of this line must not conclude is that the vault is
    /// unprotected.
    fn report_unavailable(why: &str, err: u32) {
        eprintln!(
            "[debug] single-instance mutex not created ({why}, Win32 error {err}): \
             starting without the second-window guard; the vault file lock remains \
             the data barrier"
        );
    }

    /// The box a second start shows, in the language in use — `main` sets the
    /// saved one first. A wide-character box, so every language's text is
    /// shown as written; the title is the product's name and is not translated.
    pub fn show_already_running_error(has_file: bool) {
        let c = crate::i18n::t();
        show_error_box(if has_file {
            c.already_running_with_file
        } else {
            c.already_running
        });
    }

    /// A blocking warning box titled with the product's name, for the three
    /// moments the process ends before or without a window of its own to say
    /// why: a second start, a failed cryptographic self-test
    /// (`crate::verify_crypto_or_exit`), and a window that could not be created
    /// (`BUG-21`, `main`). Wide characters, so every language's
    /// text is shown as written.
    #[allow(unsafe_code)]
    pub fn show_error_box(text: &str) {
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
        let title = wide("AgamemLock");
        let msg = wide(text);
        // SAFETY: both pointers are to NUL-terminated UTF-16 buffers that
        // outlive the call, and a null owner window is allowed.
        unsafe {
            winapi::um::winuser::MessageBoxW(
                std::ptr::null_mut(),
                msg.as_ptr(),
                title.as_ptr(),
                winapi::um::winuser::MB_OK | winapi::um::winuser::MB_ICONWARNING,
            );
        }
    }

    // ── Tests ─────────────────────────────────────────────────────────────────
    #[cfg(test)]
    mod tests {
        use super::{
            classify_create, CreateOutcome, ERROR_ALREADY_EXISTS, ERROR_PRIVILEGE_NOT_HELD,
        };

        /// A mutex refused for want of `SeCreateGlobalPrivilege` is not a
        /// confirmation of anything.
        ///
        /// Windows-only, like every other item in this module. 1314 is the
        /// failure D-07 was probed against and the one no test can provoke — the
        /// probe found that a standard Windows 11 desktop account creates the
        /// global name without holding the privilege, but a Terminal Services
        /// host may still refuse it — so what is pinned here is the *reading*,
        /// through the same pure function `acquire` uses.
        ///
        /// The property that matters is the negative one: when no handle came
        /// back, no error code produces `First`. Were that ever to change, a
        /// process that had failed to create the barrier would start up
        /// believing it holds it.
        #[test]
        fn a_mutex_refused_for_want_of_privilege_is_not_a_confirmation() {
            assert!(matches!(
                classify_create(false, ERROR_PRIVILEGE_NOT_HELD),
                CreateOutcome::Failed(ERROR_PRIVILEGE_NOT_HELD)
            ));

            // And it is not "already running" either. That answer exits the
            // process, and a guard that could not be created is no reason to
            // refuse to start.
            assert!(!matches!(
                classify_create(false, ERROR_PRIVILEGE_NOT_HELD),
                CreateOutcome::AlreadyRunning | CreateOutcome::First
            ));

            // No failed creation reads as `First`, whatever Windows reports
            // alongside it — including the code that means the opposite, and no
            // code at all.
            for err in [0, ERROR_ALREADY_EXISTS, ERROR_PRIVILEGE_NOT_HELD, u32::MAX] {
                assert!(
                    matches!(classify_create(false, err), CreateOutcome::Failed(_)),
                    "a failed creation read as something other than a failure: {err}"
                );
            }

            // The two readings that do hold, so this pins the whole function
            // rather than one arm of it.
            assert!(matches!(
                classify_create(true, ERROR_ALREADY_EXISTS),
                CreateOutcome::AlreadyRunning
            ));
            assert!(matches!(classify_create(true, 0), CreateOutcome::First));
        }
    }
}

#[cfg(target_os = "windows")]
pub use imp::{
    acquire, show_already_running_error, show_error_box, Acquisition, SingleInstanceGuard,
};
