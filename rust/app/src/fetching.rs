//! The first start of a package: its models are not in it and are fetched before anything else
//! runs (models.json).

use std::{path::Path, path::PathBuf, process::Command, sync::Arc, thread};

use iced::{
    futures::channel::mpsc,
    widget::{button, column, progress_bar, text},
    window, Center, Element, Fill, Size, Task,
};
use lumina_fetch::{Failed, List};

use crate::{log, paths, restart, style, ui};

const LIST: &str = include_str!("../../../models.json");
const SIZE: Size = Size::new(420.0, 220.0);

/// The files this version of the app takes.
pub fn list() -> Result<List, Failed> {
    List::parse(LIST)
}

#[derive(Debug, Clone)]
enum Message {
    Start,
    /// Bytes fetched and to be fetched.
    Told(u64, u64),
    Done(Result<(), String>),
}

#[derive(Debug, Clone, PartialEq)]
enum Phase {
    Ask,
    Loading(u64, u64),
    Failed(String),
}

struct Fetching {
    list: Arc<List>,
    folder: PathBuf,
    /// Of the files that are missing, in bytes.
    wanted: u64,
    phase: Phase,
}

impl Fetching {
    fn new(list: Arc<List>, folder: &Path) -> Self {
        let wanted = list.missing(folder).iter().map(|file| file.size).sum();
        Self {
            list,
            folder: folder.to_path_buf(),
            wanted,
            phase: Phase::Ask,
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Start => {
                if matches!(self.phase, Phase::Loading(..)) {
                    return Task::none();
                }
                self.phase = Phase::Loading(0, self.wanted);
                return self.fetch();
            }
            Message::Told(done, total) => self.phase = Phase::Loading(done, total),
            Message::Done(Err(error)) => self.phase = Phase::Failed(error),
            // The app proper starts in a new process, once this one has ended.
            Message::Done(Ok(())) => {
                let told = restart::arguments(std::process::id(), None);
                let started = std::env::current_exe()
                    .and_then(|program| Command::new(program).args(told.split(' ')).spawn());
                match started {
                    Ok(_) => return iced::exit(),
                    Err(error) => {
                        let said = format!("Đã tải xong, hãy mở lại Lumina ({error})");
                        self.phase = Phase::Failed(said);
                    }
                }
            }
        }
        Task::none()
    }

    fn fetch(&self) -> Task<Message> {
        let (said, heard) = mpsc::unbounded();
        let (list, folder) = (self.list.clone(), self.folder.clone());
        thread::spawn(move || {
            // Told once per whole percent: the window need not hear of every block.
            let mut last = None;
            let fetched = list.fetch(&folder, |done, total| {
                let percent = done * 100 / total.max(1);
                if last != Some(percent) {
                    last = Some(percent);
                    let _ = said.unbounded_send(Message::Told(done, total));
                }
            });
            let fetched = fetched.map_err(|error| error.to_string());
            if let Err(error) = &fetched {
                log::write(&paths::log(), &format!("models: {error}"));
            }
            let _ = said.unbounded_send(Message::Done(fetched));
        });
        Task::run(heard, |message| message)
    }

    fn view(&self) -> Element<'_, Message> {
        let megabytes = |bytes: u64| (bytes + 500_000) / 1_000_000;
        let again = |label| {
            button(text(label))
                .padding(style::CONTROL)
                .style(style::primary)
                .on_press(Message::Start)
        };
        let all = column![text(crate::NAME).color(style::MUTED)]
            .spacing(14)
            .padding(20)
            .width(Fill)
            .align_x(Center);
        match &self.phase {
            Phase::Ask => all
                .push(text(format!(
                    "Lần đầu chạy, Lumina cần tải model ({} MB).",
                    megabytes(self.wanted)
                )))
                .push(again("Tải")),
            Phase::Loading(done, total) => all
                .push(text(format!(
                    "Đang tải: {} / {} MB",
                    megabytes(*done),
                    megabytes(*total)
                )))
                .push(progress_bar(0.0..=*total as f32, *done as f32)),
            Phase::Failed(error) => all
                .push(text(format!("Không tải được. {error}")))
                .push(again("Thử lại")),
        }
        .into()
    }
}

/// The window that fetches them, until it is closed or the app has been started again.
pub fn run(list: List, folder: &Path) -> iced::Result {
    let list = Arc::new(list);
    let folder = folder.to_path_buf();
    iced::application(
        move || Fetching::new(list.clone(), &folder),
        Fetching::update,
        Fetching::view,
    )
    .title(crate::NAME)
    .theme(|_: &Fetching| style::theme())
    .settings(style::settings())
    .window(window::Settings {
        resizable: false,
        exit_on_close_request: true,
        ..ui::settings(SIZE)
    })
    .run()
}

#[cfg(test)]
mod tests {
    use iced_test::Simulator;
    use lumina_core::language::Language;

    use super::*;

    fn screen(phase: Phase) -> Fetching {
        let list = Arc::new(list().unwrap());
        let folder = std::env::temp_dir().join("lumina-app-nothing-here");
        Fetching {
            phase,
            ..Fetching::new(list, &folder)
        }
    }

    fn has(fetching: &Fetching, label: &str) -> bool {
        Simulator::with_size(style::settings(), SIZE, fetching.view())
            .find(label)
            .is_ok()
    }

    fn clicked(fetching: &Fetching, label: &str) -> Vec<Message> {
        let mut shown = Simulator::with_size(style::settings(), SIZE, fetching.view());
        shown
            .click(label)
            .unwrap_or_else(|error| panic!("{label}: {error}"));
        shown.into_messages().collect()
    }

    #[test]
    fn the_list_built_in_names_every_reading_model_over_https() {
        let list = list().unwrap();
        assert!(list.release.starts_with("https://"));
        for language in Language::ALL {
            let named = |file: &lumina_fetch::Entry| file.path == language.recognizer_file();
            assert!(list.files.iter().any(named), "{language:?}");
        }
    }

    #[test]
    fn it_asks_with_the_size_before_fetching() {
        let asked = screen(Phase::Ask);
        assert!(has(&asked, "Lần đầu chạy, Lumina cần tải model (205 MB)."));
        assert!(matches!(clicked(&asked, "Tải")[..], [Message::Start]));
    }

    #[test]
    fn it_shows_how_far_it_is() {
        let loading = screen(Phase::Loading(60_000_000, 205_000_000));
        assert!(has(&loading, "Đang tải: 60 / 205 MB"));
        assert!(!has(&loading, "Tải"));
    }

    #[test]
    fn a_failure_is_said_and_can_be_tried_again() {
        let mut failed = screen(Phase::Loading(0, 1));
        let _ = failed.update(Message::Done(Err("two.bin: no network".into())));
        assert!(has(&failed, "Không tải được. two.bin: no network"));
        assert!(matches!(clicked(&failed, "Thử lại")[..], [Message::Start]));
    }
}
