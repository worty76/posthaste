use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard, RwLock};
use std::time::Instant;

use posthaste_core::{Db, Settings};
use posthaste_platform::PreviousApp;

use crate::error::{AppError, AppResult};
use crate::shortcuts::ShortcutReport;
use crate::windows::DetailsTarget;

pub struct AppState {
    /// `None` when the database could not be opened; see `startup_error`.
    db: Mutex<Option<Db>>,
    pub startup_error: Option<AppError>,
    pub settings: RwLock<Settings>,
    pub shortcuts: Mutex<ShortcutReport>,
    /// The application that was focused when capture was last triggered.
    pub previous_app: Mutex<Option<PreviousApp>>,
    pub capture_shown_at: Mutex<Option<Instant>>,
    /// The application that was focused when the Today window was last
    /// opened. Kept separate from capture's so neither window's focus
    /// hand-off can touch the other's.
    pub today_previous_app: Mutex<Option<PreviousApp>>,
    pub today_shown_at: Mutex<Option<Instant>>,
    /// The application that was focused when the floating Notes window was last
    /// opened, plus whether the window has already been placed once.
    pub notes_previous_app: Mutex<Option<PreviousApp>>,
    pub notes_placed: AtomicBool,
    /// Whether the floating Notes window is currently sized for the compact
    /// project picker (`true`) or the full notes list / editor (`false`).
    pub notes_compact: AtomicBool,
    pub tray_available: AtomicBool,
    /// The note the details window shows and where Esc returns to.
    pub details_target: Mutex<Option<DetailsTarget>>,
    /// The details window is placed once; after that it keeps the size and
    /// spot the user gave it.
    pub details_placed: AtomicBool,
    /// The floating focus pill is placed once at top-center; after that it
    /// keeps wherever the user dragged it.
    pub focus_placed: AtomicBool,
    /// A look file that passed every check and waits for the user's OK.
    /// One at a time: opening another file replaces it.
    pub pending_look: Mutex<Option<posthaste_core::look::package::PendingLook>>,
}

impl AppState {
    pub fn new(db: Result<Db, AppError>) -> Self {
        let (db, startup_error) = match db {
            Ok(db) => (Some(db), None),
            Err(e) => (None, Some(e)),
        };
        let settings = db
            .as_ref()
            .and_then(|db| db.load_settings().ok())
            .unwrap_or_default();
        AppState {
            db: Mutex::new(db),
            startup_error,
            settings: RwLock::new(settings),
            shortcuts: Mutex::new(ShortcutReport::default()),
            previous_app: Mutex::new(None),
            capture_shown_at: Mutex::new(None),
            today_previous_app: Mutex::new(None),
            today_shown_at: Mutex::new(None),
            notes_previous_app: Mutex::new(None),
            notes_placed: AtomicBool::new(false),
            notes_compact: AtomicBool::new(false),
            tray_available: AtomicBool::new(false),
            details_target: Mutex::new(None),
            details_placed: AtomicBool::new(false),
            focus_placed: AtomicBool::new(false),
            pending_look: Mutex::new(None),
        }
    }

    /// Runs `f` with the database, or reports why there is none.
    pub fn with_db<T>(&self, f: impl FnOnce(&mut Db) -> posthaste_core::Result<T>) -> AppResult<T> {
        let mut guard = lock(&self.db);
        match guard.as_mut() {
            Some(db) => f(db).map_err(AppError::from),
            None => Err(self
                .startup_error
                .clone()
                .unwrap_or_else(|| AppError::new("db_open", "The database is not available."))),
        }
    }

    /// Text in the language the user chose, for what the shell itself
    /// shows: the tray menu and the titles of file dialogs.
    pub fn translator(&self) -> posthaste_i18n::Translator {
        posthaste_i18n::Translator::new(&self.settings().language)
    }

    pub fn settings(&self) -> Settings {
        self.settings
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

/// Locks a mutex, recovering the data if another thread panicked while
/// holding it: a poisoned lock must never make notes unreachable.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
