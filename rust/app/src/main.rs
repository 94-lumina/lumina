//! The reader's program: starting, the reader's thread and the interface. No reading logic
//! here.

// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backend;
mod entry;
mod fetching;
mod history;
mod log;
mod mode;
mod model;
mod paths;
mod pipeline;
mod restart;
mod result_file;
mod screens;
mod session;
mod source;
mod speech;
mod stats;
mod style;
mod translator;
mod tray;
mod ui;
mod updates;
mod view;

use lumina_duck::{Ducker, WindowsMixer};
use std::net::{Ipv4Addr, TcpListener};
use std::{cell::RefCell, panic, sync::Arc, thread, time::Duration};

use backend::{App, Inner, Signal};
use iced::{futures::channel::mpsc, Task};
use mode::Input;
use result_file::ResultFile;
use session::Session;
use source::screen::{self, News};
use ui::{Message, Ui};
use view::Backend;

const NAME: &str = "Lumina";

fn open() -> session::Result<Inner> {
    let session = Session::open(&paths::profiles())?;
    let mut error = session
        .set_aside()
        .map(|aside| format!("File profile bị hỏng, đã giữ lại ở {}.", aside.display()));
    let results = match ResultFile::create(&paths::results()) {
        Ok(results) => Some(results),
        Err(failed) => {
            error = Some(format!("Không ghi được result.txt: {failed}"));
            None
        }
    };
    Ok(Inner {
        session,
        source: None,
        feeds: Default::default(),
        ready: false,
        error,
        results,
        history: Default::default(),
        display: Default::default(),
    })
}

fn tell_the_user(message: &str) {
    let text = format!("{message}\n\nXem thêm: {}", paths::log().display());
    lumina_capture::alert(NAME, &text);
}

/// Panics go to app.log; one that ends the program is shown too.
fn report_panics() {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        log::write(&paths::log(), &info.to_string());
        if thread::current().name() == Some("main") {
            tell_the_user(&info.to_string());
        }
        usual(info);
    }));
}

fn main() {
    report_panics();
    if let Err(error) = start() {
        log::write(&paths::log(), &error.to_string());
        tell_the_user(&error.to_string());
        std::process::exit(1);
    }
}

fn start() -> Result<(), Box<dyn std::error::Error>> {
    let files = paths::files();
    paths::prepare_engine(&files.libraries);
    let restart = restart::parse(std::env::args().skip(1));
    if let Some(closing) = restart.after {
        lumina_overlay::wait_for_end(closing);
    }
    let (signals, inbox) = mpsc::unbounded();
    // A second start ends here and brings up the first.
    let again = signals.clone();
    let first = lumina_overlay::claim("com.lumina.reader", move || {
        // The program is ending if no one listens.
        let _ = again.unbounded_send(Signal::Input(Input::Open));
    });
    if !first {
        return Ok(());
    }
    // A package comes without its models: they are fetched first, and the app starts again.
    if cfg!(feature = "packaged") {
        let list = fetching::list()?;
        if !list.missing(files.folder()).is_empty() {
            return fetching::run(list, files.folder())
                .map_err(|error| format!("Không mở được cửa sổ: {error}").into());
        }
    }
    // The process that put a newer version in place has ended by now. Before anything of the
    // package is loaded, as one cut short is undone here.
    let updated =
        cfg!(feature = "packaged") && lumina_fetch::update::finish(&paths::program_folder());
    let missing = files.missing();
    if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(|p| p.display().to_string()).collect();
        return Err(format!(
            "Thiếu file, hãy giải nén lại cả thư mục:\n{}",
            names.join("\n")
        )
        .into());
    }
    // After the check for a running app: opening empties result.txt.
    let (voice, lines) = std::sync::mpsc::channel();
    let (translator, requests) = std::sync::mpsc::channel();
    let app = Arc::new(App::new(open()?, signals, voice, translator, paths::log()));
    let looker = app.clone();
    // Ends with the program.
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(500));
        looker.look_at_screen();
    });
    let teller = app.clone();
    let translation_files = files.translation();
    // It does nothing until the first line is handed to it.
    thread::spawn(move || {
        translator::work(
            requests,
            || translator::load(&translation_files),
            |key, source, translation| teller.translated(&key, &source, translation),
            |error| teller.heard(News::Error(error)),
        );
    });
    let teller = app.clone();
    let noted = backend::Noted(app.clone());
    let pages = app.clone();
    let voice_files = files.voice();
    // It does nothing until the first line is handed to it.
    let voice = thread::spawn(move || {
        let load =
            |chosen: &lumina_core::profiles::Speech| speech::Spoken::load(&voice_files, chosen);
        let game = Ducker::new(WindowsMixer, noted);
        speech::speak(
            lines,
            load,
            game,
            |error| teller.heard(News::Error(error)),
            |report| pages.reading(report),
        );
    });
    let teller = app.clone();
    let models = move |language| files.models(language);
    let fed = app.clone();
    match TcpListener::bind((Ipv4Addr::LOCALHOST, lumina_feed::PORT)) {
        Ok(listener) => lumina_feed::serve(listener, move |event| fed.fed(event)),
        Err(failed) => {
            let failed = format!("Không mở được cổng cho tiện ích trình duyệt: {failed}");
            log::write(&paths::log(), &failed);
            app.heard(News::Error(failed));
        }
    }
    // The window is up before the models have loaded.
    let reader = thread::spawn(move || {
        let tell = |news| teller.heard(news);
        screen::guarded(|| screen::read(teller.shared.clone(), models, tell), tell);
    });
    if let Ok(mut slot) = app.reader.lock() {
        *slot = Some(reader);
    }
    if let Some(window) = restart.watch {
        if let Err(error) = app.clone().watch(window) {
            log::write(&paths::log(), &error);
        }
    }
    if cfg!(feature = "packaged") {
        if updated {
            app.updated();
        }
        if app.lock().session.check_updates() {
            app.look_for_update(false);
        }
    }
    let ran = run(app.clone(), inbox);
    app.finish();
    // It puts the game's sound back before it ends.
    let _ = voice.join();
    ran.map_err(|error| format!("Không mở được cửa sổ: {error}").into())
}

/// The interface, until it is closed.
fn run(app: Arc<App>, inbox: mpsc::UnboundedReceiver<Signal>) -> iced::Result {
    let inbox = RefCell::new(Some(inbox));
    let boot = move || {
        let tray = tray::Tray::new(app.clone(), NAME)
            .inspect_err(|error| log::write(&paths::log(), &format!("tray: {error}")))
            .ok();
        let (ui, opened) = Ui::new(app.clone(), tray);
        // Booted once: there is one inbox.
        let heard = inbox
            .take()
            .map_or_else(Task::none, |inbox| Task::run(inbox, Message::Signal));
        (ui, Task::batch([opened, heard]))
    };
    iced::daemon(boot, Ui::update, Ui::view)
        .title(Ui::title)
        .theme(Ui::theme)
        .subscription(Ui::subscription)
        .settings(style::settings())
        .run()
}
