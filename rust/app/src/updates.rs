//! Looking for a newer version of the app and taking it (downloads.md).

use std::{
    process::Command,
    sync::{Arc, MutexGuard, PoisonError},
    thread,
};

use lumina_fetch::{
    update::{self, Release},
    Reason,
};

use crate::{
    backend::{App, Signal},
    log,
    model::Update,
    paths,
};

const RELEASES: &str = "https://api.github.com/repos/94-lumina/lumina/releases?per_page=100";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const NOT_WRITABLE: &str = "Thư mục của Lumina không ghi được, hãy tải bản mới ở trang vừa mở.";

#[derive(Default)]
pub struct Updates {
    state: Update,
    /// This start is the first of a newer version.
    updated: bool,
    /// The newer release, once one has been seen.
    found: Option<Release>,
}

impl App {
    fn updates(&self) -> MutexGuard<'_, Updates> {
        self.updates.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn update_state(&self) -> Update {
        self.updates().state.clone()
    }

    pub fn was_updated(&self) -> bool {
        self.updates().updated
    }

    fn show_update(&self, state: Update) {
        self.updates().state = state;
        self.tell(Signal::Changed);
    }

    /// This start is the first of a newer version.
    pub fn updated(&self) {
        self.updates().updated = true;
        self.tell(Signal::Changed);
    }

    /// Asks in the background; `asked` is whether the user did.
    pub fn look_for_update(self: &Arc<Self>, asked: bool) {
        if matches!(self.update_state(), Update::Installing(_)) {
            return;
        }
        if asked {
            self.show_update(Update::Checking);
        }
        let app = self.clone();
        let previews = self.lock().session.beta_updates();
        thread::spawn(move || {
            let found = update::check(RELEASES, VERSION, previews).map_err(|error| {
                log::write(&app.log, &format!("updates: {error}"));
                said(error.reason)
            });
            app.update_checked(found, asked);
        });
    }

    /// What a look found; one the user did not ask for says nothing unless there is something
    /// to take.
    pub fn update_checked(&self, found: Result<Option<Release>, String>, asked: bool) {
        if matches!(self.update_state(), Update::Installing(_)) {
            return;
        }
        match found {
            Ok(Some(release)) => {
                let version = release.version.clone();
                self.updates().found = Some(release);
                self.show_update(Update::Available(version));
            }
            Ok(None) if asked => self.show_update(Update::Latest),
            Err(error) if asked => self.show_update(Update::CheckFailed(error)),
            Ok(None) | Err(_) => {}
        }
    }

    /// Fetches the newer version and puts it in place, then asks to be started again.
    pub fn take_update(self: &Arc<Self>) {
        let release = {
            let mut updates = self.updates();
            if matches!(updates.state, Update::Installing(_)) {
                return;
            }
            let Some(release) = updates.found.clone() else {
                return;
            };
            updates.state = Update::Installing(0);
            release
        };
        self.tell(Signal::Changed);
        let folder = paths::program_folder();
        if !update::writable(&folder) {
            // Left to the user's own hands.
            if release.page.starts_with("https://") {
                if let Err(error) = Command::new("explorer").arg(&release.page).spawn() {
                    log::write(&self.log, &format!("updates: {error}"));
                }
            }
            return self.show_update(Update::Failed(NOT_WRITABLE.into()));
        }
        let app = self.clone();
        thread::spawn(move || {
            let mut last = 0;
            let installed = update::install(&release, &folder, |done, total| {
                let percent = done * 100 / total.max(1);
                if percent != last {
                    last = percent;
                    app.show_update(Update::Installing(percent));
                }
            });
            match installed {
                Ok(()) => app.tell(Signal::Restart),
                Err(error) => {
                    log::write(&app.log, &format!("updates: {error}"));
                    app.show_update(Update::Failed(said(error.reason)));
                }
            }
        });
    }
}

/// What the user is told of a failure; the log has the details.
pub fn said(reason: Reason) -> String {
    let words = match reason {
        Reason::Network => "Không kết nối được, hãy kiểm tra mạng.",
        Reason::NotListed => "File tải về không đúng, hãy thử lại sau.",
        Reason::Disk => "Không ghi được file, hãy kiểm tra ổ đĩa.",
    };
    words.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failure_is_told_in_the_users_language() {
        for (reason, words) in [
            (Reason::Network, "mạng"),
            (Reason::NotListed, "không đúng"),
            (Reason::Disk, "ghi"),
        ] {
            assert!(said(reason).contains(words), "{}", said(reason));
        }
    }
}
