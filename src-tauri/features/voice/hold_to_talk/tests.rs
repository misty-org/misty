use super::*;

fn mods(f: impl FnOnce(&mut Modifiers)) -> Modifiers {
    let mut m = Modifiers::default();
    f(&mut m);
    m
}

#[test]
fn chords_report_down_once_and_up_on_release() {
    let mut tracker = Tracker::default();
    tracker.set(1, Chord::companion());
    tracker.set(2, Chord(vec![Key::Fn]));
    assert!(tracker.update(&mods(|m| m.left_control = true)).is_empty());
    assert_eq!(
        tracker.update(&mods(|m| {
            m.left_control = true;
            m.right_option = true
        })),
        vec![(1, HotkeyEvent::Down)]
    );
    assert!(tracker
        .update(&mods(|m| {
            m.left_control = true;
            m.right_option = true
        }))
        .is_empty());
    assert_eq!(
        tracker.update(&mods(|m| m.function = true)),
        vec![(1, HotkeyEvent::Up), (2, HotkeyEvent::Down)]
    );
    assert_eq!(
        tracker.update(&Modifiers::default()),
        vec![(2, HotkeyEvent::Up)]
    );
}

#[test]
fn right_keys_match_only_the_right_side() {
    let mut tracker = Tracker::default();
    tracker.set(1, Chord(vec![Key::RightOption]));
    assert!(tracker.update(&mods(|m| m.left_option = true)).is_empty());
    assert_eq!(
        tracker.update(&mods(|m| m.right_option = true)),
        vec![(1, HotkeyEvent::Down)]
    );
}

#[test]
fn changing_a_chord_resets_it() {
    let mut tracker = Tracker::default();
    tracker.set(1, Chord(vec![Key::Fn]));
    tracker.update(&mods(|m| m.function = true));
    tracker.set(1, Chord(vec![Key::RightCommand]));
    assert!(tracker.update(&mods(|m| m.function = true)).is_empty());
    tracker.remove(1);
    assert!(tracker.update(&mods(|m| m.right_command = true)).is_empty());
}

#[test]
fn parses_settings_values() {
    assert_eq!(Chord::parse("Fn"), Some(Chord(vec![Key::Fn])));
    assert_eq!(
        Chord::parse("RightAlt"),
        Some(Chord(vec![Key::RightOption]))
    );
    assert_eq!(Chord::parse("Control + Option"), Some(Chord::companion()));
    assert_eq!(Chord::parse("ctrl+ctrl"), Some(Chord(vec![Key::Control])));
    assert_eq!(Chord::parse("Hyper"), None);
    assert_eq!(Chord::parse(""), None);
}

#[test]
fn any_modifier_counts_as_held() {
    assert!(!Modifiers::default().any());
    assert!(mods(|m| m.function = true).any());
}

#[test]
fn a_chord_is_parsed_once_per_key_and_unknown_names_fail() {
    assert_eq!(
        Chord::parse("ctrl + Control + alt"),
        Some(Chord(vec![Key::Control, Key::Option]))
    );
    assert_eq!(
        Chord::parse("cmd+shift+globe+rightcmd+rightctrl+rightalt"),
        Some(Chord(vec![
            Key::Command,
            Key::Shift,
            Key::Fn,
            Key::RightCommand,
            Key::RightControl,
            Key::RightOption
        ]))
    );
    assert!(Chord::parse("ctrl+q").is_none());
    assert_eq!(Chord::companion(), Chord(vec![Key::Control, Key::Option]));
    assert_eq!(Chord::dictation_default().0.len(), 1);
}

fn tap(taps: &mut DoubleTap, at: std::time::Instant) -> bool {
    taps.modifiers(&mods(|m| m.left_control = true), at);
    taps.modifiers(
        &Modifiers::default(),
        at + std::time::Duration::from_millis(50),
    )
}

#[test]
fn two_quick_control_taps_are_a_double_tap() {
    let start = std::time::Instant::now();
    let mut taps = DoubleTap::default();
    assert!(!tap(&mut taps, start));
    assert!(tap(
        &mut taps,
        start + std::time::Duration::from_millis(200)
    ));
    assert!(!tap(
        &mut taps,
        start + std::time::Duration::from_millis(400)
    ));
}

#[test]
fn taps_too_far_apart_or_held_too_long_are_not() {
    let start = std::time::Instant::now();
    let mut taps = DoubleTap::default();
    assert!(!tap(&mut taps, start));
    assert!(!tap(
        &mut taps,
        start + std::time::Duration::from_millis(900)
    ));
    let mut held = DoubleTap::default();
    assert!(!tap(&mut held, start));
    held.modifiers(
        &mods(|m| m.right_control = true),
        start + std::time::Duration::from_millis(100),
    );
    assert!(!held.modifiers(
        &Modifiers::default(),
        start + std::time::Duration::from_millis(600)
    ));
    assert!(!held.modifiers(&Modifiers::default(), start));
}

#[test]
fn another_key_spoils_a_double_tap() {
    let start = std::time::Instant::now();
    let mut taps = DoubleTap::default();
    assert!(!tap(&mut taps, start));
    taps.modifiers(
        &mods(|m| m.left_control = true),
        start + std::time::Duration::from_millis(100),
    );
    assert!(!taps.modifiers(
        &mods(|m| {
            m.left_control = true;
            m.shift = true
        }),
        start + std::time::Duration::from_millis(120)
    ));
    assert!(!taps.modifiers(
        &Modifiers::default(),
        start + std::time::Duration::from_millis(150)
    ));
    let mut interrupted = DoubleTap::default();
    assert!(!tap(&mut interrupted, start));
    interrupted.interrupt();
    assert!(!tap(
        &mut interrupted,
        start + std::time::Duration::from_millis(100)
    ));
}

#[test]
fn removing_a_chord_stops_its_events() {
    let mut tracker = Tracker::default();
    tracker.set(7, Chord(vec![Key::Shift]));
    tracker.remove(7);
    assert!(tracker.update(&mods(|m| m.shift = true)).is_empty());
}

#[test]
fn events_reach_the_subscribers_they_belong_to() {
    let (tx, events) = mpsc::channel();
    let id = {
        let mut state = hub().lock().unwrap();
        let id = state.next + 1000;
        state.tracker.set(id, Chord(vec![Key::RightCommand]));
        state.subscribers.push((id, tx));
        id
    };
    dispatch(Input::Modifiers(mods(|m| m.right_command = true)));
    dispatch(Input::Click(1.0, 2.0));
    dispatch(Input::Escape);
    dispatch(Input::Scroll);
    dispatch(Input::Error("lost".into()));
    dispatch(Input::Modifiers(Modifiers::default()));
    let mut got = Vec::new();
    while let Ok(event) = events.try_recv() {
        got.push(event);
    }
    {
        let mut state = hub().lock().unwrap();
        state.tracker.remove(id);
        state.subscribers.retain(|(entry, _)| *entry != id);
    }
    let wanted = [
        HotkeyEvent::Down,
        HotkeyEvent::Click(1.0, 2.0),
        HotkeyEvent::Escape,
        HotkeyEvent::Error("lost".into()),
        HotkeyEvent::Up,
    ];
    let mine: Vec<HotkeyEvent> = got
        .into_iter()
        .filter(|event| wanted.contains(event))
        .collect();
    assert_eq!(mine, wanted);
}

#[test]
fn a_run_of_quick_keys_reads_as_typing() {
    for _ in 0..4 {
        dispatch(Input::Key);
    }
    assert!(typing());
}
