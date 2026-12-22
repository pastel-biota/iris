use std::sync::{Mutex, MutexGuard};

use crate::{
    auth::{config::AuthConfig, session::SessionsStore},
    infra::sqlite::SqliteConnection,
    repository::whitelist::WhitelistRepository,
};

pub struct AuthContext {
    pub config: AuthConfig,
    pub state: RuntimeState,
}

pub struct RuntimeState {
    pub sessions: Mutex<SessionsStore>,
    pub whitelist: WhitelistRepository,
}

impl RuntimeState {
    /// Locks the session store.
    ///
    /// Recovers from a poisoned lock instead of panicking: a panic while one request held
    /// the lock must not lock everyone out of logging in until Iris is restarted.
    pub fn sessions(&self) -> MutexGuard<'_, SessionsStore> {
        self.sessions
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl AuthContext {
    pub fn new(config: AuthConfig, db: SqliteConnection) -> Self {
        if config.unrestricted_instance.is_some_and(|x| x) {
            println!();
            println!(
                " \x1b[48;5;1;38;5;255;1m                                                 \x1b[m"
            );
            println!(
                " \x1b[48;5;1;38;5;255;1m  CAUTION REGARDING TO THE SECURITY AND PRIVACY  \x1b[m"
            );
            println!(
                " \x1b[48;5;1;38;5;255;1m                                                 \x1b[m"
            );
            println!();
            println!(
                "\x1b[38;5;9;1;4m    THIS INSTANCE IS MARKED AS UNRESTRICTED INSTANCE    \x1b[m"
            );
            println!("  This instance has `unrestricted_instance` configured as true.");
            println!("  This will bypass all authentication/authorization, making all stored");
            println!("  data visible. Do make sure this is intended behavior");
            println!();
        }

        AuthContext {
            config,
            state: RuntimeState {
                sessions: Mutex::new(Default::default()),
                whitelist: WhitelistRepository::new(db),
            },
        }
    }
}
