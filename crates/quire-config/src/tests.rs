use super::*;
use quire_input::parse_keys;

fn w(line: &str) -> Vec<String> {
    tokenize(line)
}

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("quire-config-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn set(name: &str, value: Value) -> Directive {
    Directive::Set { name: name.into(), value }
}

#[test]
fn tokenizes_words_quotes_escapes_and_comments() {
    assert_eq!(w("set scroll-step 60"), vec!["set", "scroll-step", "60"]);
    assert_eq!(w(r#"set font   "JetBrains Mono 12"  "#), vec!["set", "font", "JetBrains Mono 12"]);
    assert_eq!(w(r#"set x "a \"q\" b""#), vec!["set", "x", r#"a "q" b"#]);
    assert_eq!(w(r"map a\ b x"), vec!["map", "a b", "x"]);
    assert_eq!(w("set recolor true # trailing"), vec!["set", "recolor", "true"]);
    assert_eq!(w(r##"set default-bg "#282828""##), vec!["set", "default-bg", "#282828"]);
    assert_eq!(w("map # goto top"), vec!["map"], "a word starting with # starts a comment");
    assert_eq!(w(r"map \# goto top"), vec!["map", "#", "goto", "top"], "escaped # is a key");
    assert_eq!(w("map a# goto"), vec!["map", "a#", "goto"], "# inside a word is kept");
    assert!(w("   ").is_empty());
    assert!(w("# just a comment").is_empty());
    assert_eq!(w(r#"set x """#), vec!["set", "x", ""], "empty quoted string is a word");
    assert_eq!(w(r#"set x "unterminated"#), vec!["set", "x", "unterminated"]);
}

#[test]
fn parses_colors() {
    assert_eq!(parse_color("#ff0080"), Some([1.0, 0.0, 128.0 / 255.0, 1.0]));
    assert_eq!(parse_color("#ff008000"), Some([1.0, 0.0, 128.0 / 255.0, 0.0]));
    assert_eq!(parse_color(" rgba(255, 0, 0, 0.5) "), Some([1.0, 0.0, 0.0, 0.5]));
    assert_eq!(parse_color("#FFF"), None);
    assert_eq!(parse_color("#gggggg"), None);
    assert_eq!(parse_color("rgba(1,2,3)"), None);
    assert_eq!(parse_color("red"), None);
    assert_eq!(parse_color("#+fffff"), None);
}

#[test]
fn every_option_default_parses_as_its_kind() {
    for o in OPTIONS {
        assert!(parse_value(o, o.default).is_ok(), "{} default {:?}", o.name, o.default);
    }
    let mut names: Vec<_> = OPTIONS.iter().map(|o| o.name).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), OPTIONS.len(), "option names are unique");
}

#[test]
fn values_are_type_and_range_checked() {
    let o = |n| find_option(n).unwrap();
    assert_eq!(parse_value(o("scroll-step"), "60"), Ok(Value::Int(60)));
    assert!(parse_value(o("scroll-step"), "0").is_err(), "below min");
    assert!(parse_value(o("scroll-step"), "abc").is_err());
    assert_eq!(parse_value(o("recolor"), "true"), Ok(Value::Bool(true)));
    assert_eq!(parse_value(o("recolor"), "false"), Ok(Value::Bool(false)));
    assert!(parse_value(o("recolor"), "yes").is_err());
    assert_eq!(parse_value(o("recolor-gamma"), "1.5"), Ok(Value::Float(1.5)));
    assert!(parse_value(o("recolor-gamma"), "nan").is_err());
    assert_eq!(parse_value(o("adjust-open"), "page"), Ok(Value::Str("page".into())));
    let e = parse_value(o("adjust-open"), "best-fit").unwrap_err();
    assert!(e.contains("width"), "error lists the choices: {e}");
    assert_eq!(parse_value(o("default-bg"), "#000000"), Ok(Value::Color([0.0, 0.0, 0.0, 1.0])));
    assert!(parse_value(o("default-bg"), "black").is_err());
}

#[test]
fn values_display_in_rc_syntax() {
    assert_eq!(Value::Bool(true).to_string(), "true");
    assert_eq!(Value::Int(40).to_string(), "40");
    assert_eq!(Value::Float(1.5).to_string(), "1.5");
    assert_eq!(Value::Str("Menlo 12".into()).to_string(), "Menlo 12");
    assert_eq!(Value::Color([1.0, 0.0, 128.0 / 255.0, 1.0]).to_string(), "#ff0080");
    assert_eq!(Value::Color([1.0, 0.0, 0.0, 0.5]).to_string(), "#ff000080");
}

#[test]
fn parses_set_lines() {
    assert_eq!(parse_words(&w("set scroll-step 60")), Ok(Some(set("scroll-step", Value::Int(60)))));
    assert_eq!(parse_words(&w("set recolor")), Ok(Some(set("recolor", Value::Bool(true)))), "bare bool is true");
    assert_eq!(parse_words(&w(r#"set font "Iosevka 13""#)), Ok(Some(set("font", Value::Str("Iosevka 13".into())))));
    assert_eq!(
        parse_words(&w("set font Iosevka Term 13")),
        Ok(Some(set("font", Value::Str("Iosevka Term 13".into())))),
        "unquoted string words are joined"
    );
    assert!(parse_words(&w("set nope 1")).unwrap_err().contains("unknown option"));
    assert!(parse_words(&w("set scroll-step 1 2")).is_err());
    assert!(parse_words(&w("set scroll-step")).is_err(), "only bools may omit the value");
    assert!(parse_words(&w("set")).is_err());
}

#[test]
fn parses_map_and_unmap_lines() {
    assert_eq!(
        parse_words(&w("map <C-d> scroll half-down")),
        Ok(Some(Directive::Map {
            mode: Mode::Normal,
            keys: parse_keys("<C-d>").unwrap(),
            command: "scroll".into(),
            args: vec!["half-down".into()]
        }))
    );
    assert_eq!(
        parse_words(&w("map [fullscreen] gg goto top")),
        Ok(Some(Directive::Map {
            mode: Mode::Fullscreen,
            keys: parse_keys("gg").unwrap(),
            command: "goto".into(),
            args: vec!["top".into()]
        }))
    );
    assert_eq!(
        parse_words(&w("map : focus_inputbar \":open \"")),
        Ok(Some(Directive::Map {
            mode: Mode::Normal,
            keys: parse_keys(":").unwrap(),
            command: "focus_inputbar".into(),
            args: vec![":open ".into()]
        }))
    );
    assert_eq!(
        parse_words(&w("unmap q")),
        Ok(Some(Directive::Unmap { mode: Mode::Normal, keys: parse_keys("q").unwrap() }))
    );
    assert_eq!(
        parse_words(&w("unmap [index] q")),
        Ok(Some(Directive::Unmap { mode: Mode::Index, keys: parse_keys("q").unwrap() }))
    );
    assert_eq!(parse_words(&w("unmap-all")), Ok(Some(Directive::UnmapAll)));
    assert!(parse_words(&w("map [bogus] q quit")).unwrap_err().contains("mode"));
    assert!(parse_words(&w("map <Nope> quit")).is_err());
    assert!(parse_words(&w("map q")).is_err(), "map needs a command");
    assert!(parse_words(&w("unmap")).is_err());
    assert!(parse_words(&w("unmap-all x")).is_err());
}

#[test]
fn parses_include_and_rejects_unknown_commands() {
    assert_eq!(parse_words(&w("include themes/dark")), Ok(Some(Directive::Include("themes/dark".into()))));
    assert!(parse_words(&w("include")).is_err());
    assert!(parse_words(&w("frobnicate 1")).unwrap_err().contains("frobnicate"));
    assert_eq!(parse_words(&w("# comment")), Ok(None));
    assert_eq!(parse_words(&[]), Ok(None));
}

#[test]
fn expands_home_and_relative_paths() {
    let home = Path::new("/Users/me");
    let base = Path::new("/etc/quire");
    assert_eq!(expand_path("~/x/y", Some(base), Some(home)), PathBuf::from("/Users/me/x/y"));
    assert_eq!(expand_path("~", Some(base), Some(home)), PathBuf::from("/Users/me"));
    assert_eq!(expand_path("themes/dark", Some(base), Some(home)), PathBuf::from("/etc/quire/themes/dark"));
    assert_eq!(expand_path("/abs", Some(base), Some(home)), PathBuf::from("/abs"));
    assert_eq!(expand_path("~/x", None, None), PathBuf::from("~/x"), "no home: left alone");
}

#[test]
fn rc_path_prefers_xdg() {
    assert_eq!(rc_path(Path::new("/Users/me"), None), PathBuf::from("/Users/me/.config/quire/quirerc"));
    assert_eq!(rc_path(Path::new("/Users/me"), Some(Path::new("/x"))), PathBuf::from("/x/quire/quirerc"));
}

#[test]
fn errors_carry_line_numbers_and_do_not_stop_parsing() {
    let p = parse_text(
        "set scroll-step 60\nbogus line\n\nset recolor maybe\nset page-padding 3\n",
        Path::new("/r/quirerc"),
        None,
    );
    assert_eq!(p.directives, vec![set("scroll-step", Value::Int(60)), set("page-padding", Value::Int(3))]);
    assert_eq!(p.errors.iter().map(|e| e.line).collect::<Vec<_>>(), vec![2, 4]);
    assert_eq!(p.errors[0].file, PathBuf::from("/r/quirerc"));
    assert!(p.errors[0].to_string().starts_with("quirerc:2: "), "{}", p.errors[0]);
}

#[test]
fn includes_are_followed_in_place_relative_to_the_including_file() {
    let d = tmpdir("include");
    std::fs::create_dir_all(d.join("themes")).unwrap();
    std::fs::write(d.join("themes/dark"), "set default-bg \"#000000\"\nset nope 1\n").unwrap();
    std::fs::write(d.join("quirerc"), "set scroll-step 10\ninclude themes/dark\nset scroll-step 20\n").unwrap();
    let p = parse_file(&d.join("quirerc"), None);
    assert_eq!(
        p.directives,
        vec![
            set("scroll-step", Value::Int(10)),
            set("default-bg", Value::Color([0.0, 0.0, 0.0, 1.0])),
            set("scroll-step", Value::Int(20)),
        ]
    );
    assert_eq!(p.errors.len(), 1);
    assert_eq!((p.errors[0].file.file_name().unwrap().to_str().unwrap(), p.errors[0].line), ("dark", 2));
    assert_eq!(p.files, vec![d.join("quirerc"), d.join("themes/dark")]);
}

#[test]
fn include_cycles_and_missing_includes_are_errors() {
    let d = tmpdir("cycle");
    std::fs::write(d.join("a"), "include b\nset scroll-step 5\n").unwrap();
    std::fs::write(d.join("b"), "include a\ninclude missing\n").unwrap();
    let p = parse_file(&d.join("a"), None);
    assert_eq!(p.directives, vec![set("scroll-step", Value::Int(5))]);
    let msgs: Vec<_> = p.errors.iter().map(|e| e.msg.clone()).collect();
    assert_eq!(msgs.len(), 2, "{msgs:?}");
    assert!(msgs[0].contains("cycle"), "{msgs:?}");
    assert!(msgs[1].contains("missing"), "{msgs:?}");
    assert!(p.files.contains(&d.join("missing")), "missing includes are watched too");
}

#[test]
fn a_missing_rc_is_not_an_error_but_is_watched() {
    let d = tmpdir("missing");
    let p = parse_file(&d.join("quirerc"), None);
    assert!(p.errors.is_empty());
    assert!(p.directives.is_empty());
    assert_eq!(p.files, vec![d.join("quirerc")]);
}

#[test]
fn defaults_have_every_option_and_the_built_in_bindings() {
    let c = Config::default();
    for o in OPTIONS {
        assert_eq!(c.get(o.name), parse_value(o, o.default).ok().as_ref(), "{}", o.name);
    }
    assert_eq!(c.int("scroll-step"), 40);
    assert_eq!(c.str("adjust-open"), "width");
    assert!(c.bool("statusbar-visible"));
    assert_eq!(c.get("window-titlebar-visible"), Some(&Value::Bool(false)), "no title bar by default");
    assert_eq!(c.binding(Mode::Normal, "j"), Some(&Binding::new("scroll", &["down"])));
    assert_eq!(c.binding(Mode::Normal, "gg"), Some(&Binding::new("goto", &["top"])));
    assert_eq!(c.binding(Mode::Normal, ":"), Some(&Binding::new("focus_inputbar", &[":"])));
}

#[test]
fn the_built_in_rc_has_no_errors() {
    let p = parse_text(DEFAULT_RC, Path::new("default.quirerc"), None);
    assert_eq!(p.errors, vec![]);
    assert!(p.directives.len() > 30);
}

#[test]
fn directives_apply_in_order_over_the_defaults() {
    let p = parse_text(
        "set scroll-step 60\nset scroll-step 70\nmap j navigate next\nunmap q\nmap [index] q quit\n",
        Path::new("quirerc"),
        None,
    );
    let (c, errs) = Config::from_parsed(&p);
    assert!(errs.is_empty());
    assert_eq!(c.int("scroll-step"), 70);
    assert_eq!(c.binding(Mode::Normal, "j"), Some(&Binding::new("navigate", &["next"])));
    assert_eq!(c.binding(Mode::Normal, "q"), None);
    assert_eq!(c.binding(Mode::Index, "q"), Some(&Binding::new("quit", &[])));
    assert_eq!(c.binding(Mode::Normal, "k"), Some(&Binding::new("scroll", &["up"])), "untouched defaults stay");
}

#[test]
fn unmap_all_clears_every_mode() {
    let mut c = Config::default();
    c.apply(&Directive::UnmapAll).unwrap();
    assert_eq!(c.binding(Mode::Normal, "j"), None);
    assert!(c.keymap(Mode::Normal).list().is_empty());
}

#[test]
fn apply_rejects_bad_values_without_changing_anything() {
    let mut c = Config::default();
    assert!(c.apply(&set("nope", Value::Int(1))).is_err());
    assert!(c.apply(&set("scroll-step", Value::Str("x".into()))).is_err(), "wrong kind");
    assert_eq!(c.int("scroll-step"), 40);
}

#[test]
fn load_merges_the_rc_over_defaults_and_lists_files_to_watch() {
    let d = tmpdir("load");
    std::fs::write(d.join("theme"), "set statusbar-bg \"#ff0000\"\n").unwrap();
    std::fs::write(d.join("quirerc"), "include theme\nset scroll-step 60\nset nope 1\nmap n scroll down\n").unwrap();
    let l = load(&d.join("quirerc"), None);
    assert_eq!(l.config.int("scroll-step"), 60);
    assert_eq!(l.config.color("statusbar-bg"), [1.0, 0.0, 0.0, 1.0]);
    assert!(l.config.binding(Mode::Normal, "n").is_some());
    assert!(l.config.binding(Mode::Normal, "j").is_some(), "built-in bindings stay");
    assert_eq!(l.errors, vec!["quirerc:3: set: unknown option \"nope\"".to_string()]);
    assert_eq!(l.files, vec![d.join("quirerc"), d.join("theme")]);
}

#[test]
fn load_without_an_rc_gives_the_defaults() {
    let d = tmpdir("load-missing");
    let l = load(&d.join("quirerc"), None);
    assert_eq!(l.config, Config::default());
    assert!(l.errors.is_empty());
    assert_eq!(l.files, vec![d.join("quirerc")]);
}

#[test]
fn errors_without_a_file_show_just_the_message() {
    let e = ParseError { file: PathBuf::new(), line: 0, msg: "bad".into() };
    assert_eq!(e.to_string(), "bad");
}

#[test]
fn builtin_themes_parse_cleanly_and_set_the_main_colors() {
    let names: Vec<_> = THEMES.iter().map(|t| t.0).collect();
    assert_eq!(names, vec!["gruvbox-dark", "nord", "paper", "solarized-light"]);
    for (name, text) in THEMES {
        let p = parse_text(text, Path::new(name), None);
        assert!(p.errors.is_empty(), "{name}: {:?}", p.errors);
        let set: Vec<_> = p
            .directives
            .iter()
            .filter_map(|d| match d {
                Directive::Set { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect();
        for opt in [
            "default-bg",
            "statusbar-bg",
            "statusbar-fg",
            "inputbar-bg",
            "completion-highlight-bg",
            "recolor-darkcolor",
            "recolor-lightcolor",
        ] {
            assert!(set.contains(&opt), "{name} does not set {opt}");
        }
        assert!(builtin_theme(name).is_some());
    }
    assert!(builtin_theme("nope").is_none());
}

#[test]
fn including_a_missing_themes_file_uses_the_builtin_theme() {
    let d = tmpdir("theme-fallback");
    std::fs::write(d.join("quirerc"), "include themes/nord\nset scroll-step 7\n").unwrap();
    let l = load(&d.join("quirerc"), None);
    assert!(l.errors.is_empty(), "{:?}", l.errors);
    assert_eq!(l.config.color("default-bg"), parse_color("#2e3440").unwrap());
    assert_eq!(l.config.int("scroll-step"), 7);
}

#[test]
fn a_themes_file_on_disk_wins_over_the_builtin() {
    let d = tmpdir("theme-file");
    std::fs::create_dir_all(d.join("themes")).unwrap();
    std::fs::write(d.join("themes/nord"), "set default-bg \"#010203\"\n").unwrap();
    std::fs::write(d.join("quirerc"), "include themes/nord\n").unwrap();
    let l = load(&d.join("quirerc"), None);
    assert_eq!(l.config.color("default-bg"), parse_color("#010203").unwrap());
}

#[test]
fn recolor_reverse_video_is_read_as_the_opposite_of_recolor_images() {
    let p = |line: &str| parse_words(&w(line));
    assert_eq!(p("set recolor-reverse-video true"), Ok(Some(set("recolor-images", Value::Bool(false)))));
    assert_eq!(p("set recolor-reverse-video"), Ok(Some(set("recolor-images", Value::Bool(false)))));
    assert_eq!(p("set recolor-reverse-video false"), Ok(Some(set("recolor-images", Value::Bool(true)))));
    assert!(p("set recolor-reverse-video maybe").is_err_and(|e| e.contains("recolor-reverse-video")));
}

#[test]
fn a_pasted_recolor_reverse_video_line_keeps_images_in_true_color() {
    let parsed = parse_text("set recolor true\nset recolor-reverse-video true\n", Path::new("quirerc"), None);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let (config, errors) = Config::from_parsed(&parsed);
    assert!(errors.is_empty(), "{errors:?}");
    assert!(!config.bool("recolor-images"));
}

#[test]
fn window_opacity_defaults_to_opaque() {
    let c = Config::default();

    let opacity = c.float("window-opacity");

    assert_eq!(opacity, 1.0);
}

#[test]
fn window_opacity_above_one_is_out_of_range() {
    let line = w("set window-opacity 1.5");

    let e = parse_words(&line).unwrap_err();

    assert!(e.contains("outside"), "{e}");
}

#[test]
fn window_blur_defaults_to_off() {
    let c = Config::default();

    let blur = c.get("window-blur");

    assert_eq!(blur, Some(&Value::Int(0)));
}

#[test]
fn a_negative_window_blur_is_out_of_range() {
    let line = w("set window-blur -1");

    let e = parse_words(&line).unwrap_err();

    assert!(e.contains("outside"), "{e}");
}
