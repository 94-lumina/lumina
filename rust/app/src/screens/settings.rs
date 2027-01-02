//! What is chosen once and seldom changed.

use iced::{
    widget::{
        button, checkbox, column, container, mouse_area, pick_list, row, scrollable, slider, text,
    },
    Center, Element, Fill,
};
use lumina_core::{
    language::Language,
    names::Names,
    profiles::{Align, Overlay, Speech},
};
use lumina_speech::usual_speed;

use super::{
    areas::{asked, profiles},
    back, control, read_aloud,
};
use crate::{
    model::Update,
    style,
    updates::VERSION,
    view::{Message, Tab, View},
};

const THREADS_NOTE: &str = "2 luồng đọc nhanh hơn; 1 luồng dùng CPU thấp hơn lúc đọc.";
/// A speed this near the voice's usual one is that one.
const SAME_SPEED: f32 = 0.01;
const NAME_WIDTH: f32 = 70.0;

pub fn view(view: &View) -> Element<'_, Message> {
    let tab = |tab: Tab, label| choice(label, tab == view.tab, Message::Tab(tab));
    let head = column![
        row![back(), text("Cài đặt").size(16)]
            .spacing(8)
            .align_y(Center),
        row![
            tab(Tab::Screen, "Màn hình"),
            tab(Tab::Voice, "Giọng đọc"),
            tab(Tab::App, "Ứng dụng"),
        ]
        .spacing(8),
    ]
    .spacing(12);
    let shown = match view.tab {
        Tab::Screen => of_the_screen(view),
        Tab::Voice => of_the_voice(view),
        Tab::App => of_the_app(view),
    };
    let all = column![head, scrollable(shown).width(Fill).height(Fill)]
        .spacing(16)
        .padding(10)
        .height(Fill);
    asked(view, all.into())
}

/// Reading subtitles off a window: the profile, what is done with a line, and what is shown.
fn of_the_screen(view: &View) -> Element<'_, Message> {
    let state = &view.state;
    let mut all = column![
        section("Profile", profiles(view)),
        section("Phụ đề cần đọc", languages(state.language)),
    ]
    .spacing(16);
    // Only English is translated.
    if state.language == Language::English {
        all = all.push(translation(view));
    }
    if state.reads_aloud() {
        let shown = view.sliding.as_ref().unwrap_or(&state.speech);
        let mut aloud = column![read_aloud(shown)].spacing(8);
        if shown.on {
            aloud = aloud.push(volume(shown));
        }
        all = all.push(aloud);
    }
    let over = over_game(state.overlay, state.translating());
    all.push(section("Khung phụ đề trên cửa sổ", over)).into()
}

/// The voice and how it reads: the window's subtitles and videos alike.
fn of_the_voice(view: &View) -> Element<'_, Message> {
    let shown = view.sliding.as_ref().unwrap_or(&view.state.speech);
    column![
        note("Dùng cho cả phụ đề trên màn hình và video YouTube."),
        voice(shown),
        note("Đọc video: bật và chỉnh âm lượng bằng nút Lu trên video."),
    ]
    .spacing(16)
    .into()
}

fn of_the_app(view: &View) -> Element<'_, Message> {
    let threads = column![threads(view.state.threads), note(THREADS_NOTE)].spacing(8);
    let mut all = column![section("CPU khi đọc màn hình", threads.into())].spacing(16);
    if view.state.can_update {
        all = all.push(section("Phiên bản", version(view)));
    }
    all.into()
}

fn note<'a>(said: &'a str) -> Element<'a, Message> {
    text(said).size(style::SMALL).color(style::MUTED).into()
}

/// The app's own version and the way to a newer one.
fn version(view: &View) -> Element<'_, Message> {
    let update = &view.state.update;
    let busy = matches!(update, Update::Checking | Update::Installing(_));
    let check = control(
        text("Kiểm tra cập nhật"),
        (!busy).then_some(Message::CheckUpdates),
    );
    let named = container(text(format!("Lumina {VERSION}"))).width(Fill);
    let mut all = column![row![named, check].spacing(8).align_y(Center)].spacing(8);
    let said = match update {
        Update::Checking => Some("Đang kiểm tra…".into()),
        Update::Latest => Some("Đang dùng bản mới nhất.".into()),
        Update::Available(version) => Some(format!("Có bản {version}.")),
        Update::Installing(percent) => Some(format!("Đang tải bản mới: {percent}%")),
        Update::Failed(error) => Some(format!("Không cập nhật được. {error}")),
        Update::CheckFailed(error) => Some(format!("Không kiểm tra được. {error}")),
        Update::Idle => None,
    };
    if let Some(said) = said {
        let said = text(said).size(style::SMALL).color(style::MUTED);
        let mut line = row![container(said).width(Fill)].spacing(8).align_y(Center);
        if matches!(update, Update::Available(_)) {
            line = line.push(control("Cập nhật", Some(Message::Update)));
        }
        all = all.push(line);
    }
    let on_start = checkbox(view.state.check_on_start)
        .label("Tự kiểm tra khi mở")
        .on_toggle(Message::CheckOnStart);
    let beta = checkbox(view.state.beta_updates)
        .label("Nhận cả bản thử nghiệm")
        .on_toggle(Message::BetaUpdates);
    let warned = text("Bản thử có thể lỗi. Khi bị lỗi cần tự cài lại bản cũ.")
        .size(style::SMALL)
        .color(style::MUTED);
    all.push(on_start).push(beta).push(warned).into()
}

/// A switch, and the button that opens its list.
fn beside<'a>(
    switch: Element<'a, Message>,
    label: String,
    message: Message,
) -> Element<'a, Message> {
    row![
        container(switch).width(Fill),
        control(text(label), Some(message))
    ]
    .spacing(8)
    .align_y(Center)
    .into()
}

fn section<'a>(name: &'a str, content: Element<'a, Message>) -> Element<'a, Message> {
    column![text(name).size(style::SMALL).color(style::MUTED), content]
        .spacing(8)
        .into()
}

/// One of a row of choices; the one in use stands out.
fn choice<'a>(label: &'a str, chosen: bool, message: Message) -> Element<'a, Message> {
    button(text(label).width(Fill).center())
        .on_press(message)
        .width(Fill)
        .padding(style::CONTROL)
        .style(if chosen { style::primary } else { style::plain })
        .into()
}

fn languages<'a>(chosen: Language) -> Element<'a, Message> {
    let choices = Language::ALL.map(|language| {
        let label = match language {
            Language::English => "Tiếng Anh",
            Language::Vietnamese => "Tiếng Việt",
        };
        choice(label, language == chosen, Message::Language(language))
    });
    iced::widget::Row::with_children(choices).spacing(8).into()
}

fn threads<'a>(chosen: usize) -> Element<'a, Message> {
    let of = |count: usize, label| choice(label, count == chosen, Message::Threads(count));
    row![of(1, "1 luồng"), of(2, "2 luồng")].spacing(8).into()
}

/// What the subtitle over the game shows, and how it is aligned.
fn over_game<'a>(chosen: Overlay, translating: bool) -> Element<'a, Message> {
    let tick = |ticked: bool, label: &'a str, change: fn(Overlay, bool) -> Overlay| {
        checkbox(ticked)
            .label(label)
            .on_toggle(move |on| Message::Overlay(change(chosen, on)))
    };
    let shown = row![
        tick(chosen.text, "Sub gốc", |was, text| Overlay {
            text,
            ..was
        }),
        checkbox(chosen.translated && translating)
            .label("Bản dịch")
            .on_toggle_maybe(translating.then_some(move |translated| {
                Message::Overlay(Overlay {
                    translated,
                    ..chosen
                })
            })),
    ]
    .spacing(12)
    .wrap();
    let checked = row![
        tick(
            chosen.first_read,
            "Lần đọc đầu",
            |was, first_read| { Overlay { first_read, ..was } }
        ),
        tick(chosen.settle, "Lúc chốt", |was, settle| Overlay {
            settle,
            ..was
        }),
        tick(chosen.matching, "Số lần khớp", |was, matching| {
            Overlay { matching, ..was }
        }),
    ]
    .spacing(12)
    .wrap();
    let align = |align: Align, label| {
        let message = Message::Overlay(Overlay { align, ..chosen });
        choice(label, align == chosen.align, message)
    };
    let aligns = row![
        align(Align::Left, "Canh trái"),
        align(Align::Centre, "Canh giữa"),
        align(Align::Right, "Canh phải"),
    ]
    .spacing(8);
    column![shown, aligns, note("Thông số kiểm tra"), checked]
        .spacing(8)
        .into()
}

/// A speaking style as the list names it: the model's name, and who calls whom what.
#[derive(Clone, Copy, PartialEq)]
struct Style {
    name: &'static str,
    label: &'static str,
}

impl std::fmt::Display for Style {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(self.label)
    }
}

/// In the order of `lumina_translate::STYLES`.
const STYLE_LABELS: [&str; 7] = [
    "Trung tính · tôi / bạn",
    "Bạn bè · mình / cậu",
    "Trang trọng · tôi / quý vị",
    "Suồng sã · tao / mày",
    "Cổ trang, kỳ ảo · ta / ngươi",
    "Nam lớn tuổi hơn · anh / em",
    "Người trẻ nói với nam lớn tuổi · em / anh",
];

/// The switch for translating, and while it is on, how.
fn translation(view: &View) -> Element<'_, Message> {
    let switch = checkbox(view.state.translate)
        .label("Dịch sang tiếng Việt")
        .on_toggle(Message::Translate);
    let mut all = column![switch].spacing(8);
    if !view.state.translate {
        return all.into();
    }
    let names = &view.state.names;
    let keep = checkbox(names.keep)
        .label("Từ không dịch")
        .on_toggle(move |keep| {
            Message::Names(Names {
                keep,
                ..names.clone()
            })
        });
    let list = format!("Danh sách ({})", names.known.len());
    all = all
        .push(style_of(&view.state.style))
        .push(beside(keep.into(), list, Message::ShowNames));
    all.into()
}

fn style_of<'a>(chosen: &str) -> Element<'a, Message> {
    let styles: Vec<Style> = lumina_translate::STYLES
        .into_iter()
        .zip(STYLE_LABELS)
        .map(|(name, label)| Style { name, label })
        .collect();
    let named = styles.iter().find(|style| style.name == chosen).copied();
    let style = pick_list(styles, named, |style: Style| {
        Message::Style(style.name.into())
    })
    .width(Fill)
    .padding(style::CONTROL)
    .style(style::picker);
    row![text("Xưng hô").width(NAME_WIDTH), style]
        .spacing(8)
        .align_y(Center)
        .into()
}

/// A voice as the list names it.
#[derive(Clone, Copy, PartialEq)]
struct Voice {
    name: &'static str,
    label: &'static str,
}

impl std::fmt::Display for Voice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(self.label)
    }
}

const VOICES: [Voice; 4] = [
    Voice {
        name: "vm_adam",
        label: "Adam · nam miền Nam",
    },
    Voice {
        name: "vf_kim_thanh",
        label: "Kim Thanh · nữ miền Nam",
    },
    Voice {
        name: "vm_duc_tri",
        label: "Đức Trí · nam miền Bắc",
    },
    Voice {
        name: "vf_mai_anh",
        label: "Mai Anh · nữ miền Bắc",
    },
];

/// How loud the window's subtitles are read; a video has its own, on its page.
fn volume(chosen: &Speech) -> Element<'_, Message> {
    let volume = slider(0.0..=1.0, chosen.volume, move |volume| {
        Message::SlidingSpeech(Speech {
            volume,
            ..chosen.clone()
        })
    })
    .step(0.1_f32)
    .on_release(Message::SlidSpeech);
    // Kept as the sliders of the voice are.
    let volume = mouse_area(volume).on_exit(Message::SlidSpeech);
    row![text("Âm lượng").width(NAME_WIDTH), volume]
        .spacing(8)
        .align_y(Center)
        .into()
}

fn voice(chosen: &Speech) -> Element<'_, Message> {
    let named = VOICES.into_iter().find(|voice| voice.name == chosen.voice);
    let voice = pick_list(VOICES, named, move |voice: Voice| {
        Message::Speech(Speech {
            voice: voice.name.into(),
            ..chosen.clone()
        })
    })
    .width(Fill)
    .padding(style::CONTROL)
    .style(style::picker);

    // Each voice keeps its own speed; only one that differs from its usual one is kept.
    let usual = usual_speed(&chosen.voice);
    let own = chosen.speeds.get(&chosen.voice).copied();
    let speed = own.unwrap_or(usual);
    let speeds = slider(0.8..=1.8, speed, move |speed: f32| {
        let mut speech = chosen.clone();
        if (speed - usual).abs() < SAME_SPEED {
            speech.speeds.remove(&speech.voice);
        } else {
            speech.speeds.insert(speech.voice.clone(), speed);
        }
        Message::SlidingSpeech(speech)
    })
    .step(0.1_f32)
    .default(usual)
    .on_release(Message::SlidSpeech);
    let reset = own.map(|_| {
        let mut speech = chosen.clone();
        speech.speeds.remove(&speech.voice);
        Message::Speech(speech)
    });
    let reset = control(text(format!("Mặc định {usual:.1}x")), reset);

    // Kept when let go. The arrow keys and the wheel change a slider without that, so also when
    // the pointer leaves it, which they need it over.
    let speeds = mouse_area(speeds).on_exit(Message::SlidSpeech);
    let named = |name| text(name).width(NAME_WIDTH);
    let mut all = column![]
        .spacing(8)
        .push(row![named("Giọng"), voice].spacing(8).align_y(Center))
        .push(
            row![
                named("Tốc độ"),
                speeds,
                container(text(format!("{speed:.1}x"))).width(32),
                reset,
            ]
            .spacing(8)
            .align_y(Center),
        );
    let skip = checkbox(chosen.skip_fillers)
        .label("Bỏ từ đệm")
        .on_toggle(move |skip_fillers| {
            Message::Speech(Speech {
                skip_fillers,
                ..chosen.clone()
            })
        });
    let edit = "Sửa danh sách".to_string();
    all = all.push(beside(skip.into(), edit, Message::ShowFillers));

    let lower = checkbox(chosen.duck)
        .label("Giảm âm game, video khi đọc")
        .on_toggle(move |duck| {
            Message::Speech(Speech {
                duck,
                ..chosen.clone()
            })
        });
    all = all.push(lower);
    if chosen.duck {
        let level = slider(0.1..=0.8, chosen.duck_level, move |duck_level| {
            Message::SlidingSpeech(Speech {
                duck_level,
                ..chosen.clone()
            })
        })
        .step(0.05_f32)
        .on_release(Message::SlidSpeech);
        let shown = format!("{:.0}%", chosen.duck_level * 100.0);
        all = all.push(
            row![
                text("Âm nền còn"),
                mouse_area(level).on_exit(Message::SlidSpeech),
                text(shown).width(40),
            ]
            .spacing(8)
            .align_y(Center),
        );
    }
    all.into()
}
