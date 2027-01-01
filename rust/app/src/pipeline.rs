//! What happens to a line, whatever it comes from: kept in the history, translated, read
//! aloud and written to result.txt.

use lumina_core::language::Language;
use lumina_translate::{names_in, without_sounds};

use crate::source::feed::Feeds;
use crate::{
    backend::{App, Signal},
    entry::Entry,
    history::Arrived,
    log,
    result_file::ResultFile,
    speech::Order,
    translator::Request,
};

impl App {
    /// A line that is shown, or, with `done`, one that has left.
    pub(crate) fn line(&self, entry: &Entry, done: bool) {
        if self.lock().history.report(entry) {
            self.tell(Signal::Subtitle);
        }
        // Once when shown, and again only if the text was put right.
        if self.translating() && (!done || entry.text != entry.shown_text) {
            let style = self.lock().session.style();
            self.ask(entry, style);
        }
        if done && self.translating() {
            self.learn_names(&entry.text);
        }
        // After asking, so that the file knows a translation is on its way.
        if done {
            self.record(|results| {
                results.line(&entry.key, entry.position, entry.area, &entry.text)
            });
        }
        if !done
            && self.shared.language() == Language::Vietnamese
            && self.lock().session.speech().on
        {
            self.order(Order::Say(entry.text.clone()));
        }
    }

    /// Writes to result.txt; a file that cannot be written is told once and left.
    fn record(&self, write: impl FnOnce(&mut ResultFile) -> std::io::Result<()>) {
        let mut inner = self.lock();
        if let Some(Err(error)) = inner.results.as_mut().map(write) {
            let failed = format!("Không ghi được result.txt: {error}");
            log::write(&self.log, &failed);
            inner.error = Some(failed);
            inner.results = None;
        }
    }

    /// English subtitles are being translated.
    pub(crate) fn translating(&self) -> bool {
        self.shared.language() == Language::English && self.lock().session.overlay().translated
    }

    /// Hands a subtitle to the translation's thread.
    pub(crate) fn ask(&self, entry: &Entry, style: String) {
        if let Some(results) = self.lock().results.as_mut() {
            results.asked(&entry.key, &entry.text);
        }
        let seen = names_in(&without_sounds(&entry.text));
        let names = self.lock().session.names_kept().to_keep(&seen);
        // It ends only with the program.
        let _ = self.translator.send(Request::Line {
            key: entry.key.clone(),
            area: entry.area,
            position: entry.position,
            text: entry.text.clone(),
            style,
            names,
        });
    }

    /// Only what was recorded is learned from: a misreading on screen is soon put right.
    fn learn_names(&self, text: &str) {
        let mut inner = self.lock();
        let mut names = inner.session.names_kept();
        if !names.keep || !names.learn(&names_in(&without_sounds(text))) {
            return;
        }
        if let Err(error) = inner.session.set_names_kept(&names) {
            log::write(&self.log, &error);
            inner.error = Some(error);
        }
    }

    pub(crate) fn forget_scene(&self) {
        let _ = self.translator.send(Request::Forget);
    }

    /// A translation has arrived; None if the line could not be translated, which then stands
    /// as it was read.
    pub fn translated(&self, key: &str, source: &str, translation: Option<String>) {
        // A video's line is kept nowhere: it is only waiting to be said.
        if Feeds::is_ours(key) {
            let orders = self.lock().feeds.translated(key, translation);
            for order in orders {
                self.order(order);
            }
            return;
        }
        self.record(|results| results.translated(key, source, translation.as_deref()));
        let translating = self.translating();
        let speak = {
            let mut inner = self.lock();
            let shown = translation.as_deref().unwrap_or(source);
            let arrived = inner.history.translated(key, source, shown);
            if arrived == Arrived::Stale {
                return;
            }
            arrived == Arrived::First
                && translating
                && inner.session.speech().on
                && !self.shared.paused()
        };
        if let Some(line) = translation.filter(|line| speak && !line.is_empty()) {
            self.order(Order::Say(line));
        }
        self.tell(Signal::Subtitle);
    }
}
