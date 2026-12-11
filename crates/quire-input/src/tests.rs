use super::*;

fn ctrl(c: char) -> KeyPress {
    KeyPress { key: Key::Char(c), mods: Mods { ctrl: true, ..Default::default() } }
}

fn keys(s: &str) -> Vec<KeyPress> {
    parse_keys(s).unwrap()
}

fn map(lines: &[(&str, &str, &[&str])]) -> Keymap {
    let mut m = Keymap::default();
    for (k, c, a) in lines {
        m.bind(&keys(k), Binding::new(c, a));
    }
    m
}

fn feed_all(m: &mut Matcher, map: &Keymap, s: &str) -> Lookup {
    let mut last = Lookup::Unbound;
    for k in keys(s) {
        last = m.feed(map, k);
    }
    last
}

#[test]
fn parses_plain_characters_and_sequences() {
    assert_eq!(keys("gg"), vec![KeyPress::char('g'), KeyPress::char('g')]);
    assert_eq!(keys("G"), vec![KeyPress::char('G')]);
    assert_eq!(keys("+"), vec![KeyPress::char('+')]);
}

#[test]
fn parses_modifier_groups() {
    assert_eq!(keys("<C-d>"), vec![ctrl('d')]);
    assert_eq!(keys("<D-r>"), vec![KeyPress { key: Key::Char('r'), mods: Mods { cmd: true, ..Default::default() } }]);
    assert_eq!(keys("<A-x>"), vec![KeyPress { key: Key::Char('x'), mods: Mods { alt: true, ..Default::default() } }]);
    assert_eq!(
        keys("<C-D-f>"),
        vec![KeyPress { key: Key::Char('f'), mods: Mods { ctrl: true, cmd: true, ..Default::default() } }]
    );
    assert_eq!(keys("<S-Space>"), vec![KeyPress { key: Key::Space, mods: Mods { shift: true, ..Default::default() } }]);
}

#[test]
fn parses_named_keys_case_insensitively() {
    assert_eq!(
        keys("<Tab><CR><Esc><BS>"),
        vec![
            KeyPress::plain(Key::Tab),
            KeyPress::plain(Key::Enter),
            KeyPress::plain(Key::Esc),
            KeyPress::plain(Key::Backspace)
        ]
    );
    assert_eq!(
        keys("<space><pagedown><Up><F5><lt>"),
        vec![
            KeyPress::plain(Key::Space),
            KeyPress::plain(Key::PageDown),
            KeyPress::plain(Key::Up),
            KeyPress::plain(Key::F(5)),
            KeyPress::char('<')
        ]
    );
    assert_eq!(keys("<Return><Enter>"), vec![KeyPress::plain(Key::Enter), KeyPress::plain(Key::Enter)]);
}

#[test]
fn ctrl_with_a_letter_is_lowercase() {
    assert_eq!(keys("<C-D>"), keys("<C-d>"), "case of the letter after C- does not matter");
}

#[test]
fn rejects_bad_key_syntax() {
    for bad in ["", "<C-d", "<Nope>", "<X-d>", "<C->"] {
        assert!(parse_keys(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn display_round_trips_through_parse() {
    for s in [
        "g",
        "<C-d>",
        "<S-Space>",
        "<D-r>",
        "<C-D-f>",
        "<Tab>",
        "<CR>",
        "<Esc>",
        "<PageDown>",
        "<F5>",
        "<lt>",
        "<Space>",
    ] {
        let k = keys(s);
        assert_eq!(k.len(), 1, "{s}");
        assert_eq!(k[0].to_string(), s);
    }
}

#[test]
fn single_key_fires_immediately() {
    let m = map(&[("j", "scroll", &["down"])]);
    let mut x = Matcher::default();
    assert_eq!(
        x.feed(&m, KeyPress::char('j')),
        Lookup::Fire { binding: Binding::new("scroll", &["down"]), count: None }
    );
    assert!(!x.is_pending());
}

#[test]
fn count_prefix_is_passed_to_the_binding() {
    let m = map(&[("j", "scroll", &["down"]), ("G", "goto", &["bottom"])]);
    let mut x = Matcher::default();
    assert_eq!(feed_all(&mut x, &m, "3j"), Lookup::Fire { binding: Binding::new("scroll", &["down"]), count: Some(3) });
    assert_eq!(
        feed_all(&mut x, &m, "120G"),
        Lookup::Fire { binding: Binding::new("goto", &["bottom"]), count: Some(120) }
    );
}

#[test]
fn a_leading_zero_is_a_key_not_a_count() {
    let m = map(&[("0", "goto", &["line-start"])]);
    let mut x = Matcher::default();
    assert!(matches!(x.feed(&m, KeyPress::char('0')), Lookup::Fire { .. }));
    // But 10j counts ten.
    let m = map(&[("j", "scroll", &["down"])]);
    assert_eq!(
        feed_all(&mut x, &m, "10j"),
        Lookup::Fire { binding: Binding::new("scroll", &["down"]), count: Some(10) }
    );
}

#[test]
fn prefix_waits_for_the_rest_of_the_sequence() {
    let m = map(&[("gg", "goto", &["top"]), ("zw", "adjust", &["text"])]);
    let mut x = Matcher::default();
    assert_eq!(x.feed(&m, KeyPress::char('g')), Lookup::Pending);
    assert_eq!(x.pending_text(), "g");
    assert_eq!(x.feed(&m, KeyPress::char('g')), Lookup::Fire { binding: Binding::new("goto", &["top"]), count: None });
}

#[test]
fn count_and_prefix_show_as_pending_text() {
    let m = map(&[("gg", "goto", &["top"])]);
    let mut x = Matcher::default();
    feed_all(&mut x, &m, "12g");
    assert_eq!(x.pending_text(), "12g");
}

#[test]
fn unbound_key_resets_the_pending_state() {
    let m = map(&[("gg", "goto", &["top"])]);
    let mut x = Matcher::default();
    feed_all(&mut x, &m, "5g");
    assert_eq!(x.feed(&m, KeyPress::char('x')), Lookup::Unbound);
    assert!(!x.is_pending());
    assert_eq!(x.pending_text(), "");
}

#[test]
fn a_prefix_that_is_also_bound_fires_on_timeout() {
    let m = map(&[("g", "goto", &["top"]), ("gr", "ruler", &["toggle"])]);
    let mut x = Matcher::default();
    assert_eq!(x.feed(&m, KeyPress::char('g')), Lookup::Pending);
    assert_eq!(x.timeout(&m), Some(Lookup::Fire { binding: Binding::new("goto", &["top"]), count: None }));
    assert!(!x.is_pending());
    // A prefix without a binding of its own just resets.
    let m = map(&[("gg", "goto", &["top"])]);
    x.feed(&m, KeyPress::char('g'));
    assert_eq!(x.timeout(&m), None);
    assert!(!x.is_pending());
}

#[test]
fn unbind_removes_only_that_sequence() {
    let mut m = map(&[("gg", "goto", &["top"]), ("gr", "ruler", &["toggle"]), ("q", "quit", &[])]);
    m.unbind(&keys("gg"));
    m.unbind(&keys("q"));
    let mut x = Matcher::default();
    assert_eq!(feed_all(&mut x, &m, "gg"), Lookup::Unbound);
    assert_eq!(x.feed(&m, KeyPress::char('q')), Lookup::Unbound);
    assert!(matches!(feed_all(&mut x, &m, "gr"), Lookup::Fire { .. }));
    m.unbind(&keys("gr"));
    assert!(!m.starts_with(&KeyPress::char('g')), "empty nodes are pruned");
}

#[test]
fn rebinding_replaces_the_old_command() {
    let mut m = map(&[("j", "scroll", &["down"])]);
    m.bind(&keys("j"), Binding::new("navigate", &["next"]));
    let mut x = Matcher::default();
    assert_eq!(
        x.feed(&m, KeyPress::char('j')),
        Lookup::Fire { binding: Binding::new("navigate", &["next"]), count: None }
    );
}

#[test]
fn starts_with_reports_bound_first_keys() {
    let m = map(&[("<D-r>", "recolor", &[]), ("gg", "goto", &["top"])]);
    assert!(m.starts_with(&keys("<D-r>")[0]));
    assert!(m.starts_with(&KeyPress::char('g')));
    assert!(!m.starts_with(&keys("<D-q>")[0]));
}

#[test]
fn list_shows_every_binding_with_its_keys() {
    let m = map(&[("j", "scroll", &["down"]), ("<C-d>", "scroll", &["half-down"]), ("gg", "goto", &["top"])]);
    let l = m.list();
    assert_eq!(
        l,
        vec![
            ("<C-d>".to_string(), Binding::new("scroll", &["half-down"])),
            ("gg".to_string(), Binding::new("goto", &["top"])),
            ("j".to_string(), Binding::new("scroll", &["down"])),
        ]
    );
}
