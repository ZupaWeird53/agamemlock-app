//! Windows' own file windows: where a backup or an exchange file goes, which
//! file to restore or to get.
//!
//! **Each runs on a thread of its own (`SEC-03`).** Such a window is modal: it
//! runs a message loop of its own until it is answered. It used to be opened
//! from the middle of a frame, on the thread that draws the application, so for
//! as long as it was open there were no frames — and every one of the things
//! that must happen whatever the user is doing waited for it: the auto-lock
//! countdown, `Win+L`, the 30-second clipboard clear, the save at the end of a
//! Windows session. Somebody who pressed [Choose location…] and was called away
//! left the vault open and on screen for as long as that window stood there.
//!
//! So a command opens nothing. It says what a file is wanted for ([`ask`]), the
//! end of the frame opens the window ([`open_if_asked`]), and a later frame
//! takes the answer and goes on with the operation ([`take_answer`]). In
//! between, the frame loop runs as it always does.
//!
//! # What holds while one is open
//!
//! * **Nothing in the application can be touched.** Windows disables the window
//!   a file window belongs to, as it does behind any modal dialog, and
//!   [`drop_input`] covers the moments before it has. So there is one file
//!   window at a time, and what a command checked before it asked is still true
//!   when the answer comes.
//! * **A lock does not wait for it.** [`App::lock`] drops the request, and with
//!   it whatever the operation needed — a backup's password among it — and the
//!   lock screen says that no file was saved or opened. The window on screen is
//!   Windows' own and stays until somebody closes it; what is chosen in it by
//!   then goes nowhere.
//!
//! # What crosses to that thread
//!
//! A suggested file name and a file type go out, and a path comes back. What
//! the operation needs besides stays in the request, on the application's own
//! thread.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::wgpu::rwh::HasWindowHandle;
use zeroize::Zeroizing;

use crate::app::{App, AppScreen};
use crate::i18n::t;
use crate::ui::{identity_dialog, main_window};

/// The operation a file is wanted for, with what it needs to go on.
pub(crate) enum Purpose {
    /// **Back up vault**: where the backup goes.
    Backup {
        /// The password typed for it, on the screen before.
        password: Zeroizing<String>,
    },
    /// **Restore**: which backup.
    Restore,
    /// **Exchange → Get**: which exchange file.
    Get,
    /// **Exchange → Send**: where the encrypted note goes.
    Send {
        /// The exchange file, encrypted already.
        file: Vec<u8>,
        /// Whom it is for. Who the user corresponds with is vault content.
        contact: Zeroizing<String>,
    },
}

impl Purpose {
    /// What the window calls the one kind of file it offers, and its extension.
    ///
    /// `IMP-01`: Get offers the exchange format and nothing else — a backup is
    /// opened by Restore, whose attempts have a counter of their own.
    fn file_type(&self) -> (&'static str, &'static str) {
        match self {
            Self::Backup { .. } | Self::Restore => (t().vault_file_filter, "agamemlock"),
            Self::Get | Self::Send { .. } => (t().exchange_file_filter, "agasec"),
        }
    }

    /// The name suggested for the file to be written, or `None` where the
    /// window is for opening one that exists.
    ///
    /// SECURITY: both names are fixed and say nothing about the vault or the
    /// note. They travel with the file — into cloud folders, mail attachments,
    /// messenger previews — where the encryption inside it does not reach.
    fn suggested_name(&self) -> Option<String> {
        match self {
            Self::Backup { .. } => Some(crate::backup::restore::default_vault_backup_name()),
            Self::Send { .. } => Some(identity_dialog::DEFAULT_EXCHANGE_FILE_NAME.to_owned()),
            Self::Restore | Self::Get => None,
        }
    }
}

/// A file window an operation asked for, until its answer has been taken.
pub(crate) struct FileWindow {
    purpose: Purpose,
    /// What the user chose, `None` for a window they closed. No receiver until
    /// the end of the frame that asked: the window is not open yet.
    answer: Option<Receiver<Option<PathBuf>>>,
}

/// Asks the user for the file `purpose` wants, once this frame is over.
pub(crate) fn ask(app: &mut App, purpose: Purpose) {
    app.file_window = Some(FileWindow {
        purpose,
        answer: None,
    });
}

/// Opens the window this frame asked for, over `owner`, the application's own.
///
/// The owner is what makes the window modal to the application: Windows keeps it
/// in front of its owner and lets nobody click past it. Without one, the file
/// window could disappear behind the application and leave it dead to every
/// click with nothing on screen to say why.
pub(crate) fn open_if_asked(ctx: &egui::Context, app: &mut App, owner: &impl HasWindowHandle) {
    open_on(ctx, app, owner, |window| {
        std::thread::Builder::new().spawn(window).map(drop)
    });
}

/// What [`open_on`] asks for a thread to run.
type Window = Box<dyn FnOnce() + Send>;

/// [`open_if_asked`], with the starting of the thread left to `start`.
fn open_on(
    ctx: &egui::Context,
    app: &mut App,
    owner: &impl HasWindowHandle,
    start: impl FnOnce(Window) -> std::io::Result<()>,
) {
    let Some(asked) = app.file_window.as_mut() else {
        return;
    };
    if asked.answer.is_some() {
        return;
    }
    let (kind, extension) = asked.purpose.file_type();
    let suggested = asked.purpose.suggested_name();
    let window = rfd::FileDialog::new()
        .set_parent(owner)
        .add_filter(kind, &[extension]);
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    let started = start(Box::new(move || {
        let chosen = match suggested {
            Some(name) => window.set_file_name(name).save_file(),
            None => window.pick_file(),
        };
        // Nobody is left to take it once the vault has locked.
        let _ = tx.send(chosen);
        ctx.request_repaint();
    }));
    match started {
        Ok(()) => asked.answer = Some(rx),
        // As a job that gets no thread (`BUG-31`): nothing was opened, nothing
        // is waited for, and the user is told.
        Err(e) => {
            eprintln!("[debug] no thread for a file window: {e}");
            app.file_window = None;
            app.set_status_for(t().job_lost, crate::app::SECURITY_NOTICE_SECS);
            main_window::mirror_on_the_lock_screen(app);
        }
    }
}

/// Goes on with the operation whose file window has been answered.
///
/// Called at the start of a frame, before anything is drawn, as a finished
/// job is collected. A window that was closed ends the operation where it was:
/// a backup's password screen is still up, with what was typed in it.
///
/// Not while the vault is locking: the request goes with the lock, which says
/// so (`App::lock`).
pub(crate) fn take_answer(app: &mut App) {
    if app.screen == AppScreen::Locking {
        return;
    }
    let Some(answer) = app.file_window.as_ref().and_then(|w| w.answer.as_ref()) else {
        return;
    };
    let chosen = match answer.try_recv() {
        Err(TryRecvError::Empty) => return,
        // A window that went away without an answer chose nothing.
        Err(TryRecvError::Disconnected) => None,
        Ok(chosen) => chosen,
    };
    let Some(answered) = app.file_window.take() else {
        return;
    };
    let Some(path) = chosen else { return };
    match answered.purpose {
        Purpose::Backup { password } => main_window::stage_backup(app, password, path),
        Purpose::Restore => main_window::begin_restore_from(app, &path),
        Purpose::Get => main_window::import_file_at(app, &path),
        Purpose::Send { file, contact } => {
            app.set_status(identity_dialog::save_exchange_file(&path, &file, &contact));
        }
    }
}

/// Takes what the user did with the keyboard and the mouse out of `input`.
///
/// For every frame a file window is open. What only ends something stays, so
/// nothing is still held down when the window closes.
pub(crate) fn drop_input(input: &mut egui::RawInput) {
    input
        .events
        .retain(crate::ui::input_order::only_ends_something);
}

/// The operation waiting on a file window, for a test to look at.
#[cfg(test)]
pub(crate) fn asked_for(app: &App) -> Option<&Purpose> {
    app.file_window.as_ref().map(|asked| &asked.purpose)
}

/// Answers the file window the way the user does — with a file, or with `None`
/// by closing it — and lets the application take the answer.
#[cfg(test)]
pub(crate) fn answer_for_test(app: &mut App, chosen: Option<&std::path::Path>) {
    let (tx, rx) = std::sync::mpsc::channel();
    tx.send(chosen.map(std::path::Path::to_path_buf)).unwrap();
    app.file_window
        .as_mut()
        .expect("no file window was asked for")
        .answer = Some(rx);
    take_answer(app);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ActiveDialog;

    /// One of each, with contents that must stay out of what Windows is shown.
    fn every_purpose() -> [Purpose; 4] {
        [
            Purpose::Backup {
                password: Zeroizing::new("Backup-Horse-9!".to_owned()),
            },
            Purpose::Restore,
            Purpose::Get,
            Purpose::Send {
                file: b"AGAMSEC1".to_vec(),
                contact: Zeroizing::new("Olena".to_owned()),
            },
        ]
    }

    fn an_open_vault(ctx: &egui::Context) -> App {
        let mut app = App::with_context(ctx, None);
        let mut vault = crate::notes::model::VaultPayload::new(0);
        vault.add_note([1u8; 16], "Note", "body", 0).unwrap();
        app.vault = Some(vault);
        app.vault_uuid = Some([7u8; 16]);
        app.screen = AppScreen::Main;
        app
    }

    /// What a frame does about a window that was asked for, up to the thread: the
    /// window is handed back unopened, or `None` if the frame opened none.
    /// Dropping it is a window that went away without an answer.
    fn open(ctx: &egui::Context, app: &mut App) -> Option<Window> {
        let mut opened = None;
        open_on(ctx, app, &eframe::Frame::_new_kittest(), |window| {
            opened = Some(window);
            Ok(())
        });
        opened
    }

    /// What Windows is told: the one file type each operation takes, a name only
    /// where a file is about to be written, and nothing out of the vault.
    #[test]
    fn each_operation_asks_for_its_own_kind_of_file() {
        let asked: Vec<(&str, Option<String>)> = every_purpose()
            .iter()
            .map(|purpose| (purpose.file_type().1, purpose.suggested_name()))
            .collect();
        let backup = crate::backup::restore::default_vault_backup_name();
        assert_eq!(
            asked,
            [
                ("agamemlock", Some(backup)),
                ("agamemlock", None),
                // `IMP-01`: Get takes an exchange file and nothing else.
                ("agasec", None),
                (
                    "agasec",
                    Some(identity_dialog::DEFAULT_EXCHANGE_FILE_NAME.to_owned())
                ),
            ]
        );
    }

    /// One window for one request, however many frames go by while it is open.
    #[test]
    fn a_window_is_opened_once() {
        let ctx = crate::app::test_context();
        for purpose in every_purpose() {
            let mut app = an_open_vault(&ctx);
            assert!(open(&ctx, &mut app).is_none(), "nothing was asked for");
            ask(&mut app, purpose);
            let window = open(&ctx, &mut app);
            assert!(window.is_some());
            for _ in 0..3 {
                take_answer(&mut app);
                assert!(asked_for(&app).is_some(), "an open window was given up on");
                assert!(open(&ctx, &mut app).is_none(), "opened a second time");
            }
        }
    }

    /// Closing the window ends the operation where it was: nothing opens,
    /// nothing is written, nothing is said, and the next one can be asked for.
    #[test]
    fn a_closed_window_changes_nothing() {
        let ctx = crate::app::test_context();
        for purpose in every_purpose() {
            let mut app = an_open_vault(&ctx);
            app.open_dialog(ActiveDialog::BackupPassword);
            app.backup_pw_buf = "Backup-Horse-9!".to_owned();
            ask(&mut app, purpose);
            answer_for_test(&mut app, None);

            assert!(app.file_window.is_none());
            assert_eq!(app.active_dialog, ActiveDialog::BackupPassword);
            assert_eq!(app.backup_pw_buf, "Backup-Horse-9!");
            assert!(app.backup_staged.is_none() && app.pending.is_none());
            assert_eq!(
                (app.status_message.as_str(), app.lock_error.as_str()),
                ("", "")
            );
        }
        // …and so does a window whose thread went away without a word.
        let mut app = an_open_vault(&ctx);
        ask(&mut app, Purpose::Get);
        drop(open(&ctx, &mut app));
        take_answer(&mut app);
        assert!(app.file_window.is_none(), "waiting for nobody");
        assert_eq!(app.status_message, "");
    }

    /// As `BUG-31` for a job: Windows will not start another thread. The user is
    /// told where they are looking, and nothing is left waiting.
    #[test]
    fn a_window_that_gets_no_thread_says_so() {
        let ctx = crate::app::test_context();
        let refuse = |_: Window| Err(std::io::ErrorKind::OutOfMemory.into());

        let mut app = an_open_vault(&ctx);
        ask(&mut app, Purpose::Get);
        open_on(&ctx, &mut app, &eframe::Frame::_new_kittest(), refuse);
        assert!(app.file_window.is_none());
        assert_eq!(app.status_message, t().job_lost);

        // The lock screen, which offers Restore too, draws no status line.
        let mut app = App::with_context(&ctx, None);
        ask(&mut app, Purpose::Restore);
        open_on(&ctx, &mut app, &eframe::Frame::_new_kittest(), refuse);
        assert!(app.file_window.is_none());
        assert_eq!(app.lock_error, t().job_lost);
    }

    /// `SEC-03`, the finding itself: the vault locks on time with a file window
    /// open. The request goes — the password in it with it — the lock screen
    /// says that nothing was saved or opened, and an answer that comes later
    /// reaches nobody.
    #[test]
    fn the_auto_lock_does_not_wait_for_a_file_window() {
        let ctx = crate::app::test_context();
        for purpose in every_purpose() {
            let mut app = an_open_vault(&ctx);
            ask(&mut app, purpose);
            let (tx, rx) = std::sync::mpsc::channel();
            app.file_window.as_mut().unwrap().answer = Some(rx);
            app.autolock = crate::security::autolock::AutoLockTimer::expired_for_test();

            let _ = ctx.run_logic(&egui::RawInput::default(), |ctx| {
                eframe::App::logic(&mut app, ctx, &mut eframe::Frame::_new_kittest());
            });

            assert_eq!(app.screen, AppScreen::Lock);
            assert!(app.vault.is_none() && app.file_window.is_none());
            assert_eq!(app.lock_error, t().lock_file_window_open);
            assert!(
                tx.send(Some(PathBuf::from("chosen-too-late"))).is_err(),
                "somebody is still waiting for the answer"
            );
            take_answer(&mut app);
            assert_eq!(app.active_dialog, ActiveDialog::None);
        }
    }

    /// While a lock waits for a job, an answer is not taken: the operation it is
    /// for would start in a session that is ending.
    #[test]
    fn an_answer_is_not_taken_while_the_vault_is_locking() {
        let ctx = crate::app::test_context();
        let mut app = an_open_vault(&ctx);
        ask(&mut app, Purpose::Restore);
        app.screen = AppScreen::Locking;
        answer_for_test(&mut app, Some(std::path::Path::new("backup.agamemlock")));
        assert!(asked_for(&app).is_some());
        assert_eq!(app.status_message, "", "the restore went on");

        app.poll_pending_job(&ctx);
        assert_eq!(app.screen, AppScreen::Lock);
        assert!(app.file_window.is_none());
        assert_eq!(app.lock_error, t().lock_file_window_open);
    }

    /// Every way out of the session drops the request, and what it holds: the
    /// list `lock`, `Drop` and the crash wipe share.
    #[test]
    fn the_crash_wipe_drops_the_request() {
        let ctx = crate::app::test_context();
        let mut app = an_open_vault(&ctx);
        ask(
            &mut app,
            Purpose::Backup {
                password: Zeroizing::new("Backup-Horse-9!".to_owned()),
            },
        );
        crate::security::crash_guard::CrashWipe::wipe_for_crash(&mut app);
        assert!(app.file_window.is_none());
    }

    /// Behind an open file window nothing can be typed, pasted or clicked, and
    /// nothing is left held down. Without one the input is the application's.
    #[test]
    fn nothing_behind_a_file_window_takes_input() {
        use egui::{Event, Key, Modifiers, PointerButton, Pos2, Vec2};

        let key = |pressed| Event::Key {
            key: Key::L,
            physical_key: Some(Key::L),
            pressed,
            repeat: false,
            modifiers: Modifiers::CTRL,
        };
        let click = |pressed| Event::PointerButton {
            pos: Pos2::new(10.0, 10.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let done = [
            key(false),
            click(false),
            Event::PointerMoved(Pos2::new(11.0, 11.0)),
            Event::PointerGone,
            Event::WindowFocused(false),
        ];
        let doing = [
            key(true),
            click(true),
            Event::Text("x".to_owned()),
            Event::Paste("pasted".to_owned()),
            Event::Copy,
            Event::Cut,
            Event::Ime(egui::ImeEvent::Commit("\u{65E5}".to_owned())),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta: Vec2::Y,
                phase: egui::TouchPhase::Move,
                modifiers: Modifiers::NONE,
            },
        ];
        let everything = || egui::RawInput {
            events: doing.iter().chain(&done).cloned().collect(),
            ..Default::default()
        };

        // What the application gets, in as many frames as it takes (`BUG-47`).
        let ctx = crate::app::test_context();
        let arrives = |app: &mut App, mut input: egui::RawInput| {
            let mut arrived = Vec::new();
            loop {
                eframe::App::raw_input_hook(app, &ctx, &mut input);
                if input.events.is_empty() {
                    return arrived;
                }
                arrived.append(&mut input.events);
            }
        };
        let mut app = an_open_vault(&ctx);
        assert_eq!(
            arrives(&mut app, everything()),
            everything().events,
            "no window was open"
        );

        ask(&mut app, Purpose::Get);
        assert_eq!(arrives(&mut app, everything()), done);

        // Nor does it get what still waited for its frame when the window opened.
        let mut app = an_open_vault(&ctx);
        eframe::App::raw_input_hook(&mut app, &ctx, &mut everything());
        ask(&mut app, Purpose::Get);
        assert_eq!(arrives(&mut app, egui::RawInput::default()), done);
    }
}
