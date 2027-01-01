use super::*;

/// (kind, text, seconds) of the events of readings fed `step` seconds apart.
fn feed_all(tracker: &mut Tracker, texts: &[&str], step: f64) -> Vec<Emitted> {
    texts
        .iter()
        .enumerate()
        .flat_map(|(index, text)| tracker.feed(index as f64 * step, text, 0.99, false, None))
        .collect()
}

fn feed(tracker: &mut Tracker, moment: f64, text: &str) -> Vec<Emitted> {
    let score = if text.is_empty() { 0.0 } else { 0.99 };
    tracker.feed(moment, text, score, false, None)
}

fn new(text: &str, at: f64) -> Emitted {
    (Kind::New, text.to_string(), at)
}

fn done(text: &str, at: f64) -> Emitted {
    (Kind::Done, text.to_string(), at)
}

fn kinds(events: &[Emitted]) -> Vec<Kind> {
    events.iter().map(|event| event.0).collect()
}

const LEAVES: &str = "The paper lanterns light the way.";
const RING: &str = "To wait beside the Iron Crown.";

#[test]
fn nothing_is_shown_before_the_readings_had_time_to_settle() {
    let mut tracker = Tracker::default();
    assert!(feed_all(&mut tracker, &["The paper lanterns."; 2], 0.25).is_empty());
    assert!(tracker.pending());
}

#[test]
fn shows_once_with_the_voted_text_and_never_changes_it() {
    let mut tracker = Tracker::default();
    let (wrong, right) = (
        "Captain isnowhere to be seen,",
        "Captain is nowhere to be seen,",
    );
    let texts = [
        "Captain to be",
        wrong,
        right,
        right,
        right,
        right,
        right,
        right,
    ];
    assert_eq!(feed_all(&mut tracker, &texts, 0.25), [new(right, 0.75)]);
    assert!(feed(&mut tracker, 2.0, wrong).is_empty());
    feed(&mut tracker, 2.9, "");
    assert_eq!(feed(&mut tracker, 3.0, ""), [done(right, 0.0)]);
}

#[test]
fn a_subtitle_that_leaves_early_is_shown_when_it_leaves() {
    let mut tracker = Tracker::default();
    assert!(feed_all(&mut tracker, &["Go now."; 3], 0.1).is_empty());
    feed(&mut tracker, 0.9, "");
    assert_eq!(
        feed(&mut tracker, 1.0, ""),
        [new("Go now.", 1.0), done("Go now.", 0.0)]
    );
}

#[test]
fn a_glimpse_read_only_once_or_twice_is_dropped() {
    let mut tracker = Tracker::default();
    assert!(feed_all(&mut tracker, &["Hal pe"; 2], 0.25).is_empty());
    assert!(feed(&mut tracker, 1.0, "").is_empty());
}

#[test]
fn the_next_subtitle_closes_the_previous_one() {
    let mut tracker = Tracker::default();
    for moment in [1.0, 1.05, 1.1] {
        feed(&mut tracker, moment, LEAVES);
    }
    assert!(feed(&mut tracker, 1.2, RING).is_empty());
    assert!(
        tracker.pending(),
        "read again at once, to know whether the text really changed"
    );
    assert_eq!(
        feed(&mut tracker, 1.25, RING),
        [new(LEAVES, 1.25), done(LEAVES, 1.0)]
    );
    feed(&mut tracker, 1.3, RING);
    assert_eq!(tracker.flush(1.4, None), [new(RING, 1.4), done(RING, 1.2)]);
    assert!(tracker.flush(1.5, None).is_empty());
}

#[test]
fn a_short_flicker_does_not_split_a_subtitle() {
    let mut tracker = Tracker::default();
    let line = "Again and again.";
    feed(&mut tracker, 0.0, line);
    for (moment, text) in [(0.1, ""), (0.2, line), (0.25, line)] {
        assert!(feed(&mut tracker, moment, text).is_empty());
    }
    feed(&mut tracker, 0.9, "");
    assert_eq!(kinds(&feed(&mut tracker, 1.0, "")), [Kind::New, Kind::Done]);
}

#[test]
fn one_garbled_reading_does_not_show_the_subtitle_again() {
    let mut tracker = Tracker::default();
    let line = "Found dressed along hall someone's small orphanage.";
    let garbled = "Found dresed along halt conconc's emal orphange.";
    let texts = [[line; 6].as_slice(), &[garbled], &[line; 6]].concat();
    let mut events = feed_all(&mut tracker, &texts, 0.25);
    events.extend(tracker.flush(4.0, None));
    assert_eq!(events, [new(line, 0.5), done(line, 0.0)]);
}

#[test]
fn a_subtitle_unread_for_a_moment_is_not_shown_again() {
    for (pause, times_shown) in [(1.0, 1), (4.0, 2)] {
        let mut tracker = Tracker::default();
        let line = "Taping group alongside...";
        let mut events = feed_all(&mut tracker, &[line; 6], 0.25);
        events.extend(feed(&mut tracker, 1.5, ""));
        events.extend(feed(&mut tracker, 1.75, ""));
        for index in 0..6 {
            events.extend(feed(
                &mut tracker,
                1.25 + pause + f64::from(index) * 0.25,
                line,
            ));
        }
        events.extend(tracker.flush(10.0, None));
        assert_eq!(
            kinds(&events),
            [Kind::New, Kind::Done].repeat(times_shown),
            "pause {pause}"
        );
    }
}

#[test]
fn two_identical_readings_are_enough_after_a_short_wait() {
    let mut tracker = Tracker::default();
    let line = "Taping group alongside.";
    assert_eq!(feed_all(&mut tracker, &[line; 4], 0.25), [new(line, 0.5)]);
}

#[test]
fn readings_that_all_differ_are_collected_for_longer() {
    let mut tracker = Tracker::default();
    let texts =
        ["ball", "hall", "wall", "mall"].map(|end| format!("Taping group alongside the {end}."));
    let mut texts: Vec<&str> = texts.iter().map(String::as_str).collect();
    texts.extend([
        "Taping group alongside the bail.",
        "Taping group alongside the fall.",
    ]);
    assert!(feed_all(&mut tracker, &texts, 0.25).is_empty());
    let events = feed(&mut tracker, 1.5, "Taping group alongside the tall.");
    assert_eq!(kinds(&events), [Kind::New]);
}

#[test]
fn frames_are_not_averaged_while_the_text_may_be_changing() {
    let mut tracker = Tracker::default();
    feed_all(&mut tracker, &[LEAVES; 3], 0.25);
    assert_eq!(tracker.stable_since(), Some(0.0));
    feed(&mut tracker, 0.75, RING);
    assert_eq!(tracker.stable_since(), None);
}

#[test]
fn one_empty_reading_after_a_slow_step_does_not_end_the_subtitle() {
    let mut tracker = Tracker::default();
    feed_all(&mut tracker, &["Still here."; 3], 0.1);
    assert!(feed(&mut tracker, 1.0, "").is_empty());
}

#[test]
fn a_combined_reading_that_disagrees_is_ignored() {
    let mut tracker = Tracker::default();
    let line = "The gate is closed tonight.";
    feed_all(&mut tracker, &[line; 3], 0.25);
    assert!(tracker
        .feed(0.8, "Xq vv unrelated smear", 0.99, true, None)
        .is_empty());
    assert_eq!(tracker.flush(5.0, None).last().unwrap().1, line);
}

#[test]
fn a_combined_reading_does_not_keep_a_vanished_subtitle_alive() {
    let mut tracker = Tracker::default();
    let line = "The gate is closed tonight.";
    feed_all(&mut tracker, &[line; 3], 0.1);
    feed(&mut tracker, 1.0, "");
    let mut events = tracker.feed(1.1, line, 0.99, true, None);
    events.extend(feed(&mut tracker, 1.2, ""));
    assert_eq!(kinds(&events), [Kind::New, Kind::Done]);
}

#[test]
fn a_line_differing_in_one_character_that_takes_over_is_a_new_subtitle() {
    let mut tracker = Tracker::default();
    let (first, second) = ("Collect the rune number 1.", "Collect the rune number 2.");
    let texts = [[first; 4].as_slice(), &[second; 4]].concat();
    let mut events = feed_all(&mut tracker, &texts, 0.25);
    events.extend(tracker.flush(5.0, None));
    let finals: Vec<&str> = events
        .iter()
        .filter(|e| e.0 == Kind::Done)
        .map(|e| e.1.as_str())
        .collect();
    assert_eq!(finals, [first, second]);
}

#[test]
fn a_mark_read_differently_does_not_show_the_subtitle_again() {
    let mut tracker = Tracker::default();
    tracker.speak(Language::Vietnamese);
    let (first, second) = ("Lâu rồi tùy \"thế\"", "Lâu rồi tùy \"thể\"");
    let texts = [[first; 4].as_slice(), &[second; 6]].concat();
    let mut events = feed_all(&mut tracker, &texts, 0.25);
    events.extend(tracker.flush(5.0, None));
    // Shown once with what was read then; the record has what most readings say.
    assert_eq!(events, [new(first, 0.5), done(second, 0.0)]);
}

/// Readings that each took 0.1 s, of pictures from 10 s on.
fn feed_timed(tracker: &mut Tracker, texts: &[&str], step: f64) -> Vec<(Kind, Record)> {
    for (index, text) in texts.iter().enumerate() {
        let moment = index as f64 * step;
        let timing = Timing {
            ready: moment + 0.1,
            cost: 0.1,
            position: 10.0 + moment,
        };
        let score = if text.is_empty() { 0.0 } else { 0.99 };
        tracker.feed(moment, text, score, false, Some(timing));
    }
    tracker.take_reports()
}

#[test]
fn a_shown_subtitle_reports_how_long_it_took_to_be_sure() {
    let texts = [
        "Go there now.",
        "Go there naw.",
        "Go there now.",
        "Go there now.",
    ];
    let reports = feed_timed(&mut Tracker::default(), &texts, 0.25);
    let [(Kind::New, record)] = reports.as_slice() else {
        panic!("{reports:?}");
    };
    assert_eq!(
        (record.shown_text.as_str(), record.decided),
        ("Go there now.", Decided::Agreed)
    );
    assert_eq!(record.position(), 10.0);
    assert!((record.confirm_seconds() - 0.75).abs() < 1e-9);
    assert!((record.first_read_seconds() - 0.1).abs() < 1e-9);
    let expected = [
        ("Go there now.".to_string(), 3),
        ("Go there naw.".to_string(), 1),
    ];
    assert_eq!(record.variants(), expected);
}

#[test]
fn the_report_says_when_the_text_was_not_confirmed_by_two_readings() {
    let texts = ["Go now.", "Go now.", "Go now.", "", "", "", ""];
    let left = feed_timed(&mut Tracker::default(), &texts, 0.1);
    let found: Vec<_> = left
        .iter()
        .map(|(kind, record)| (*kind, record.decided))
        .collect();
    assert_eq!(
        found,
        [(Kind::New, Decided::Left), (Kind::Done, Decided::Left)]
    );
    assert_eq!(left[1].1.final_text.as_deref(), Some("Go now."));
    let differing: Vec<String> = "abcdefg"
        .chars()
        .map(|c| format!("The paper lanterns light the way {c}"))
        .collect();
    let differing: Vec<&str> = differing.iter().map(String::as_str).collect();
    let reports = feed_timed(&mut Tracker::default(), &differing, 0.25);
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].1.decided, Decided::Waited);
}

#[test]
fn a_report_does_not_change_after_it_was_made() {
    let mut tracker = Tracker::default();
    let reports = feed_timed(&mut tracker, &["Go now."; 4], 0.25);
    tracker.feed(1.0, "Go now.", 0.99, false, None);
    assert_eq!(reports[0].1.readings.len(), 3);
}

#[test]
fn reading_noise_does_not_split_a_subtitle() {
    let (now, mow) = ("I can do it now.", "I can do it mow.");
    let cases = [
        // comes back
        [[now; 6].as_slice(), &[mow; 2], &[now; 4]].concat(),
        [[now; 4].as_slice(), &[mow, now], &[mow; 3]].concat(),
        // never steady before
        [[mow, now].repeat(2).as_slice(), &[mow; 5]].concat(),
        // punctuation only
        [["Wait here, friend."; 6], ["Wait here friend."; 6]].concat(),
    ];
    for texts in cases {
        let mut tracker = Tracker::default();
        let mut events = feed_all(&mut tracker, &texts, 0.25);
        events.extend(tracker.flush(9.0, None));
        assert_eq!(kinds(&events), [Kind::New, Kind::Done], "{texts:?}");
    }
}

#[test]
fn readings_that_ever_differed_wait_longer_than_identical_ones() {
    let (line, noisy) = ("Go there now.", "Go there naw.");
    let clean = feed_all(&mut Tracker::default(), &[line; 3], 0.15);
    assert_eq!(clean, [new(line, 0.3)]);
    let mut tracker = Tracker::default();
    assert!(feed_all(&mut tracker, &[line, noisy, line, line, line], 0.15).is_empty());
    assert_eq!(feed(&mut tracker, 0.75, line), [new(line, 0.75)]);
}

/// Typed out, then read once with a piece missing: the whole line that follows is new to the
/// screen, not the half line again.
#[test]
fn the_whole_line_is_not_a_repeat_of_its_typed_out_start() {
    let mut tracker = Tracker::default();
    let part = "Cul cabbage jeans pastel mermaid";
    let whole = "Cul cabbage jeans pastel mermaid examining press produced.";
    let mut events = feed_all(&mut tracker, &[part; 3], 0.1);
    tracker.flush(0.3, None);
    for step in 0..6 {
        events.extend(feed(&mut tracker, 0.4 + f64::from(step) * 0.2, whole));
    }
    assert!(
        events
            .iter()
            .any(|event| event.0 == Kind::New && event.1 == whole),
        "{events:?}"
    );
}

#[test]
fn a_line_once_read_further_is_not_shown_cut_short() {
    let mut tracker = Tracker::default();
    let start = "Limited details assimilation,";
    let whole = "Limited details assimilation, Tothgoldil Mirder!";
    assert!(feed_all(&mut tracker, &[start; 2], 0.2).is_empty());
    assert!(feed(&mut tracker, 0.5, whole).is_empty());
    assert!(feed(&mut tracker, 1.0, start).is_empty());
    assert_eq!(feed(&mut tracker, 1.2, whole), [new(whole, 1.2)]);
}

/// The longer reading may have been noise: the wait is bounded.
#[test]
fn a_longer_reading_holds_a_line_back_only_so_long() {
    let mut tracker = Tracker::default();
    let start = "Stay here with me.";
    assert!(feed_all(&mut tracker, &[start; 2], 0.2).is_empty());
    assert!(feed(&mut tracker, 0.5, "Stay here with me. ii ii").is_empty());
    assert!(feed(&mut tracker, 1.0, start).is_empty());
    assert_eq!(feed(&mut tracker, 1.6, start), [new(start, 1.6)]);
}

/// The second half alone, read right after, does not say the line is as short as its start.
#[test]
fn a_part_read_after_the_longer_reading_still_holds_the_line_back() {
    let mut tracker = Tracker::default();
    let start = "Limited details assimilation,";
    let whole = "Limited details assimilation, Tothgoldil Mirder!";
    assert!(feed_all(&mut tracker, &[start; 2], 0.2).is_empty());
    assert!(feed(&mut tracker, 0.5, whole).is_empty());
    assert!(feed(&mut tracker, 0.9, "Tothgoldil Mirder!").is_empty());
    assert_eq!(feed(&mut tracker, 1.1, whole), [new(whole, 1.1)]);
}
