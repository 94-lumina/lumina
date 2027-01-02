//! The texts made of what was measured and of the state.

use lumina_core::language::Language;
use lumina_core::profiles::Overlay;
use std::collections::BTreeMap;

use lumina_core::regions::Region;

use crate::{entry::Entry, model::Snapshot};

/// Seconds as minutes and seconds, to one decimal.
pub fn clock_time(seconds: f64) -> String {
    let tenths = (seconds * 10.0).round() as u64;
    let minutes = tenths / 600;
    format!("{minutes}:{:04.1}", (tenths - minutes * 600) as f64 / 10.0)
}

/// What tells how well and how fast a subtitle was read, for its row.
pub fn summary(entry: &Entry) -> String {
    measured(entry, true, true, true)
}

/// The parts of the summary that are asked for.
fn measured(entry: &Entry, first_read: bool, settle: bool, matching: bool) -> String {
    let Some(read) = &entry.measured else {
        return String::new();
    };
    let parts = [
        first_read.then(|| format!("đọc đầu {}", millis(read.first_read_seconds))),
        settle.then(|| format!("chốt {}", seconds(read.confirm_seconds))),
        matching.then(|| format!("khớp {}/{}", read.matching, read.readings)),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

fn seconds(value: f64) -> String {
    format!("{value:.2} s")
}

fn millis(value: f64) -> String {
    format!("{:.0} ms", value * 1000.0)
}

/// The measurements of one subtitle, as (name, value).
pub fn measurements(entry: &Entry) -> Vec<(&'static str, String)> {
    let appeared = ("Xuất hiện lúc", clock_time(entry.position));
    // Of a line that was not read from the screen there is nothing more.
    let Some(read) = &entry.measured else {
        return vec![appeared];
    };
    let share = (read.matching as f64 * 100.0 / read.readings.max(1) as f64).round();
    let others: Vec<String> = read
        .others
        .iter()
        .map(|other| format!("{}× {}", other.count, other.text))
        .collect();
    let decided = match read.decided {
        "agreed" => "hai lần đọc giống nhau",
        "waited" => "hết thời gian chờ (các lần đọc khác nhau)",
        _ => "phụ đề biến mất trước khi kịp xác nhận",
    };
    let mut rows = vec![
        ("Vùng", (entry.area + 1).to_string()),
        appeared,
        (
            "Ở trên màn hình",
            read.duration
                .map_or_else(|| "còn đang hiện".into(), seconds),
        ),
        ("Thời gian chốt", seconds(read.confirm_seconds)),
        ("Lần đọc đầu mất", millis(read.first_read_seconds)),
        (
            "Từ khung hình đầu đến lúc chốt",
            seconds(read.first_read_seconds + read.confirm_seconds),
        ),
        ("Chốt vì", decided.into()),
        (
            "Số lần đọc lúc chốt / tất cả",
            format!("{} / {}", read.at_show, read.readings),
        ),
        (
            "Số lần đọc khớp",
            format!("{}/{} ({share}%)", read.matching, read.readings),
        ),
        (
            "Độ tin cậy (thấp nhất / trung bình)",
            format!("{:.3} / {:.3}", read.score_min, read.score_mean),
        ),
        (
            "Thời gian OCR mỗi lần / tổng",
            format!("{} / {}", millis(read.cost_mean), seconds(read.cost_total)),
        ),
        (
            "Số ký tự / số từ",
            format!("{} / {}", read.characters, read.words),
        ),
        ("Bản đọc đầu tiên", read.first_reading.clone()),
        (
            "Các bản đọc khác",
            if others.is_empty() {
                "không có".into()
            } else {
                others.join("\n")
            },
        ),
        ("Text lúc chốt", entry.shown_text.clone()),
    ];
    if entry.done && entry.text != entry.shown_text {
        rows.push(("Text ghi cuối (đã sửa)", entry.text.clone()));
    }
    rows
}

/// The subtitles on screen now: per area, its newest if that has not left. `entries` are
/// newest first.
pub fn on_screen(entries: &[Entry]) -> impl Iterator<Item = &Entry> {
    let mut newest: BTreeMap<usize, &Entry> = BTreeMap::new();
    for entry in entries {
        newest.entry(entry.area).or_insert(entry);
    }
    newest.into_values().filter(|entry| !entry.done)
}

/// The translation to show beside the text: None if there is none, or it says the same.
pub fn translation(entry: &Entry) -> Option<&str> {
    let translation = entry.translation.as_deref()?;
    (!translation.is_empty() && translation != entry.text).then_some(translation)
}

/// Something of the subtitle over the game is wanted.
pub fn ticked(overlay: &Overlay) -> bool {
    overlay.text || overlay.translated || overlay.first_read || overlay.settle || overlay.matching
}

/// The ticks as they count: there is no translation of English to show unless it is made.
pub fn shown(state: &Snapshot) -> Overlay {
    let untranslated = state.language == Language::English && !state.translate;
    Overlay {
        translated: state.overlay.translated && !untranslated,
        ..state.overlay
    }
}

/// What goes over the game: (subtitle, small line) for each area that has something.
pub fn over_game(state: &Snapshot, entries: &[Entry]) -> Vec<(String, String)> {
    let chosen = shown(state);
    if !ticked(&chosen) {
        return Vec::new();
    }
    let translating = state.translating();
    // What is not translated is already what the ticked translation asks for.
    let original = chosen.text || (chosen.translated && !translating);
    on_screen(entries)
        .filter(|_| !state.paused)
        .map(|entry| {
            let mut lines = Vec::new();
            if original {
                lines.push(entry.text.as_str());
            }
            let translated = entry.translation.as_ref().filter(|_| translating);
            // A line that could not be translated is not written twice.
            let translated = translated.filter(|line| !(original && **line == entry.text));
            lines.extend(
                translated
                    .map(String::as_str)
                    .filter(|line| !line.is_empty()),
            );
            let note = measured(entry, chosen.first_read, chosen.settle, chosen.matching);
            (lines.join("\n"), note)
        })
        .filter(|(text, note)| !text.is_empty() || !note.is_empty())
        .collect()
}

/// Shown while there is no subtitle.
pub fn hint(state: &Snapshot) -> &'static str {
    if !state.ready {
        "Đang tải model…"
    } else if state.source.is_none() {
        "Chọn cửa sổ game để bắt đầu"
    } else if state.paused {
        "Đang tạm dừng"
    } else {
        "Đang chờ phụ đề…"
    }
}

/// Smaller drags, in shown pixels, are a click and not an area.
const MIN_DRAG: f32 = 10.0;

/// The area dragged from one point to another on a picture shown at `size`.
pub fn dragged(from: (f32, f32), to: (f32, f32), size: (f32, f32)) -> Option<Region> {
    let span = |a: f32, b: f32, limit: f32| {
        let (a, b) = (a.clamp(0.0, limit), b.clamp(0.0, limit));
        (a.min(b), a.max(b))
    };
    let (left, right) = span(from.0, to.0, size.0);
    let (top, bottom) = span(from.1, to.1, size.1);
    if right - left < MIN_DRAG || bottom - top < MIN_DRAG {
        return None;
    }
    // To four places, as the profiles keep them.
    let share =
        |part: f32, whole: f32| (f64::from(part) / f64::from(whole) * 10000.0).round() / 10000.0;
    Some([
        share(left, size.0),
        share(top, size.1),
        share(right - left, size.0),
        share(bottom - top, size.1),
    ])
}

#[cfg(test)]
pub(crate) mod tests {
    use lumina_core::{language::Language, profiles::Overlay};

    use super::*;
    use crate::entry::Measured;

    fn texts(entries: &[Entry]) -> Vec<&str> {
        on_screen(entries)
            .map(|entry| entry.text.as_str())
            .collect()
    }

    fn translating(text: bool, language: Language) -> Snapshot {
        Snapshot {
            language,
            translate: true,
            overlay: Overlay {
                text,
                translated: true,
                ..Overlay::default()
            },
            ..Snapshot::default()
        }
    }

    #[test]
    fn over_the_game_goes_the_original_the_translation_or_both() {
        let entries = [sample(|e| {
            e.done = false;
            e.text = "Hi.".into();
            e.translation = Some("Chào.".into());
        })];
        let shown = |state: Snapshot| over_game(&state, &entries)[0].0.clone();
        assert_eq!(shown(translating(true, Language::English)), "Hi.\nChào.");
        assert_eq!(shown(translating(false, Language::English)), "Chào.");
        // Vietnamese subtitles are not translated: the ticked translation shows them as read.
        assert_eq!(shown(translating(false, Language::Vietnamese)), "Hi.");
        assert_eq!(shown(translating(true, Language::Vietnamese)), "Hi.");
    }

    #[test]
    fn without_translating_the_ticked_translation_of_english_shows_nothing() {
        let entries = [sample(|e| {
            e.done = false;
            e.translation = Some("Chào.".into());
        })];
        let state = Snapshot {
            translate: false,
            ..translating(false, Language::English)
        };
        assert!(over_game(&state, &entries).is_empty());
        assert!(!crate::view::format::ticked(&crate::view::format::shown(
            &state
        )));
    }

    #[test]
    fn while_a_translation_is_awaited_nothing_empty_goes_over_the_game() {
        let entries = [sample(|e| e.done = false)];
        let state = translating(false, Language::English);
        assert!(over_game(&state, &entries).is_empty());
    }

    pub fn sample(change: impl FnOnce(&mut Entry)) -> Entry {
        let mut entry = Entry {
            key: "0:1.000000".into(),
            area: 0,
            position: 65.2,
            text: "The old bridge will not hold us both.".into(),
            shown_text: "The old bridge will not hold us both.".into(),
            translation: None,
            done: false,
            measured: Some(Measured {
                confirm_seconds: 0.31,
                first_read_seconds: 0.12,
                duration: None,
                decided: "agreed",
                at_show: 2,
                readings: 3,
                matching: 2,
                score_min: 0.91,
                score_mean: 0.95,
                cost_mean: 0.11,
                cost_total: 0.33,
                characters: 37,
                words: 8,
                first_reading: "The old bridge will not hold us both.".into(),
                others: vec![crate::entry::Variant {
                    text: "The old bridge will not hold us bolh.".into(),
                    count: 1,
                }],
            }),
        };
        change(&mut entry);
        entry
    }

    #[test]
    fn times_are_written_to_one_decimal() {
        assert_eq!(
            [clock_time(65.2), clock_time(59.96), clock_time(0.0)],
            ["1:05.2", "1:00.0", "0:00.0"]
        );
    }

    #[test]
    fn a_subtitle_is_summed_up_in_one_line() {
        let entry = sample(|e| {
            let read = e.measured.as_mut().unwrap();
            read.first_read_seconds = 0.085;
            read.confirm_seconds = 0.42;
            (read.matching, read.readings) = (5, 6);
        });
        assert_eq!(summary(&entry), "đọc đầu 85 ms · chốt 0.42 s · khớp 5/6");
    }

    #[test]
    fn a_line_not_read_from_the_screen_has_only_its_time() {
        let entry = sample(|e| e.measured = None);
        assert_eq!(summary(&entry), "");
        assert_eq!(
            measurements(&entry),
            [("Xuất hiện lúc", "1:05.2".to_string())]
        );
    }

    #[test]
    fn every_measurement_is_named() {
        let entry = sample(|e| {
            e.done = true;
            e.text = "Fixed.".into();
        });
        let rows = measurements(&entry);
        let value = |name: &str| {
            let row = rows.iter().find(|(known, _)| *known == name);
            row.map(|(_, value)| value.as_str())
        };
        assert_eq!(value("Số lần đọc khớp"), Some("2/3 (67%)"));
        assert_eq!(value("Ở trên màn hình"), Some("còn đang hiện"));
        assert_eq!(value("Text ghi cuối (đã sửa)"), Some("Fixed."));
        assert_eq!(value("Chốt vì"), Some("hai lần đọc giống nhau"));
        assert_eq!(value("Xuất hiện lúc"), Some("1:05.2"));
        assert_eq!(
            value("Các bản đọc khác"),
            Some("1× The old bridge will not hold us bolh.")
        );
    }

    #[test]
    fn what_is_on_screen_is_the_newest_of_each_area_still_there() {
        let line = |area, text: &str, done| {
            sample(|e| {
                e.area = area;
                e.text = text.into();
                e.done = done;
            })
        };
        let entries = [
            line(1, "Second area.", false),
            line(0, "Gone.", true),
            line(0, "Older, never ended.", false),
        ];
        assert_eq!(texts(&entries), ["Second area."]);
        let entries = [line(1, "B", false), line(0, "A", false)];
        assert_eq!(texts(&entries), ["A", "B"]);
    }

    #[test]
    fn the_hint_says_what_is_waited_for() {
        let mut state = Snapshot::default();
        assert_eq!(hint(&state), "Đang tải model…");
        state.ready = true;
        assert_eq!(hint(&state), "Chọn cửa sổ game để bắt đầu");
        state.source = Some(crate::source::Source::screen(crate::model::Listed {
            id: 1,
            title: "Game".into(),
            program: "game.exe".into(),
        }));
        assert_eq!(hint(&state), "Đang chờ phụ đề…");
        state.paused = true;
        assert_eq!(hint(&state), "Đang tạm dừng");
    }

    #[test]
    fn a_drag_in_any_direction_is_fractions_inside_the_picture() {
        assert_eq!(
            dragged((300.0, 90.0), (-20.0, 40.0), (400.0, 100.0)),
            Some([0.0, 0.4, 0.75, 0.5])
        );
        assert_eq!(dragged((10.0, 10.0), (15.0, 90.0), (400.0, 100.0)), None);
    }

    fn ticked(text: bool, first_read: bool, settle: bool, matching: bool) -> Snapshot {
        Snapshot {
            overlay: Overlay {
                text,
                first_read,
                settle,
                matching,
                ..Overlay::default()
            },
            ..Snapshot::default()
        }
    }

    #[test]
    fn over_the_game_goes_what_is_ticked_of_each_subtitle_on_screen() {
        let second = sample(|e| {
            e.area = 1;
            e.text = "Stay.".into();
            e.done = false;
        });
        let entries = vec![second, sample(|e| e.done = false)];
        let said = |state: &Snapshot| over_game(state, &entries);
        let text = "The old bridge will not hold us both.".to_string();
        assert_eq!(
            said(&ticked(true, false, false, false)),
            [(text, String::new()), ("Stay.".into(), String::new())]
        );
        let measured = said(&ticked(false, true, true, true));
        let note = "đọc đầu 120 ms · chốt 0.31 s · khớp 2/3".to_string();
        assert_eq!(measured[0], (String::new(), note));
        assert_eq!(said(&ticked(false, false, true, false))[1].1, "chốt 0.31 s");
        assert!(said(&ticked(false, false, false, false)).is_empty());
    }

    #[test]
    fn nothing_goes_over_the_game_when_paused_or_after_the_subtitle_left() {
        let state = ticked(true, false, false, false);
        assert!(over_game(&state, &[sample(|e| e.done = true)]).is_empty());
        let paused = Snapshot {
            paused: true,
            ..state
        };
        assert!(over_game(&paused, &[sample(|e| e.done = false)]).is_empty());
    }

    /// A made-up line over the game would only confuse.
    #[test]
    fn nothing_stands_in_for_a_subtitle_that_is_not_there() {
        assert!(over_game(&ticked(true, true, true, true), &[]).is_empty());
    }
}
