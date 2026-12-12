//! M2 behavior: key bindings with counts and timeouts, the `:` inputbar, completion,
//! notifications, the statusbar and live config, all driven through `App::handle`.

use std::path::Path;
use std::time::{Duration, Instant};

use quire_config::{Config, parse_text};
use quire_core::{App, Document, Effect, Event, Fit, Mode, PageInfo};
use quire_input::parse_keys;
use quire_ui::{Align, Item};

const LETTER: (f32, f32) = (612.0, 792.0);
/// "Menlo 12" gives 18 px lines.
const LINE: f32 = 18.0;

fn doc(n: usize) -> Document {
    let page = PageInfo { width: LETTER.0, height: LETTER.1, rotation: 0, label: None };
    Document { id: 0, path: "/home/r/papers/doc.pdf".into(), pages: vec![page; n] }
}

fn config(rc: &str) -> Config {
    let parsed = parse_text(rc, Path::new("quirerc"), None);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    Config::from_parsed(&parsed).0
}

/// A 612 x 800 window with the statusbar, a 10-page Letter document, and time at `t0`.
fn app_rc(rc: &str) -> (App, Instant) {
    let mut app = App::with_config(config(rc));
    app.set_home(Some("/home/r".into()));
    let t0 = Instant::now();
    app.handle(Event::Tick(t0));
    app.handle(Event::Resize { width: 612.0, height: 800.0, scale: 2.0 });
    app.handle(Event::DocOpened(doc(10)));
    (app, t0)
}

fn app() -> App {
    app_rc("").0
}

fn keys(app: &mut App, s: &str) -> Vec<Effect> {
    let mut out = Vec::new();
    for k in parse_keys(s).unwrap() {
        out.extend(app.handle(Event::Key(k)));
    }
    out
}

fn y(app: &App) -> f64 {
    app.focused_view().unwrap().scroll.1
}

fn zoom(app: &App) -> f32 {
    app.focused_view().unwrap().zoom
}

/// The page area: the window minus the statusbar line.
const PAGE_H: f64 = 800.0 - LINE as f64;
/// Top of page `i` (0-based) at zoom 1 with 1 px padding.
fn top(i: usize) -> f64 {
    i as f64 * (792.0 + 1.0)
}
const MAX_Y: f64 = 10.0 * 792.0 + 9.0 - PAGE_H;

fn texts(app: &App) -> Vec<(String, Align)> {
    app.frame()
        .ui
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, align, .. } => Some((text.clone(), *align)),
            _ => None,
        })
        .collect()
}

fn left(app: &App) -> String {
    texts(app).into_iter().find(|(_, a)| *a == Align::Left).map(|(t, _)| t).unwrap_or_default()
}

fn right(app: &App) -> String {
    texts(app).into_iter().find(|(_, a)| *a == Align::Right).map(|(t, _)| t).unwrap_or_default()
}

// --- Bindings and counts ---

#[test]
fn j_and_k_scroll_by_scroll_step() {
    let mut app = app();
    keys(&mut app, "jj");
    assert_eq!(y(&app), 80.0);
    keys(&mut app, "k");
    assert_eq!(y(&app), 40.0);
}

#[test]
fn count_prefix_repeats_scroll() {
    let mut app = app();
    keys(&mut app, "3j");
    assert_eq!(y(&app), 120.0);
    keys(&mut app, "12j");
    assert_eq!(y(&app), 600.0);
}

#[test]
fn ctrl_d_and_space_scroll_by_half_and_full_page_area() {
    let mut app = app();
    keys(&mut app, "<C-d>");
    assert_eq!(y(&app), PAGE_H / 2.0);
    keys(&mut app, "<C-u><Space>");
    assert_eq!(y(&app), PAGE_H);
    keys(&mut app, "<S-Space>");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn shift_j_and_k_move_by_whole_pages() {
    let mut app = app();
    keys(&mut app, "J");
    assert_eq!(y(&app), top(1));
    keys(&mut app, "3J");
    assert_eq!(y(&app), top(4));
    keys(&mut app, "jK");
    assert_eq!(y(&app), top(4), "K from inside page 5 goes to its top");
    keys(&mut app, "K");
    assert_eq!(y(&app), top(3));
}

#[test]
fn gg_and_shift_g_go_to_first_and_last_page() {
    let mut app = app();
    keys(&mut app, "G");
    assert_eq!(y(&app), MAX_Y);
    keys(&mut app, "gg");
    assert_eq!(y(&app), 0.0);
}

#[test]
fn count_before_g_goes_to_that_page() {
    let mut app = app();
    keys(&mut app, "5G");
    assert_eq!(y(&app), top(4));
    keys(&mut app, "99G");
    assert_eq!(y(&app), top(9), "past the end goes to the last page");
}

#[test]
fn shift_h_and_l_go_to_top_and_bottom_of_the_current_page() {
    let mut app = app();
    keys(&mut app, "J5j");
    keys(&mut app, "L");
    assert_eq!(y(&app), top(1) + 792.0 - PAGE_H);
    keys(&mut app, "H");
    assert_eq!(y(&app), top(1));
}

#[test]
fn zoom_and_fit_keys() {
    let mut app = app();
    keys(&mut app, "+");
    assert!((zoom(&app) - 1.1).abs() < 1e-4);
    keys(&mut app, "=");
    assert_eq!(zoom(&app), 1.0);
    keys(&mut app, "2-");
    assert!((zoom(&app) - 1.0 / 1.21).abs() < 1e-4, "count repeats zoom");
    keys(&mut app, "a");
    assert_eq!(app.focused_view().unwrap().fit, Fit::Page);
    keys(&mut app, "s");
    assert_eq!(app.focused_view().unwrap().fit, Fit::Width);
}

#[test]
fn q_quits_and_f11_toggles_fullscreen() {
    let mut app = app();
    assert!(keys(&mut app, "<F11>").contains(&Effect::ToggleFullscreen));
    assert!(keys(&mut app, "q").contains(&Effect::Quit));
}

#[test]
fn unbound_keys_do_nothing() {
    let mut app = app();
    let before = y(&app);
    keys(&mut app, "x<C-z>");
    assert_eq!(y(&app), before);
    assert_eq!(app.notification(), None);
}

#[test]
fn pending_prefix_shows_in_statusbar_and_esc_clears_it() {
    let mut app = app();
    keys(&mut app, "12g");
    assert!(right(&app).starts_with("12g"), "{:?}", right(&app));
    keys(&mut app, "<Esc>");
    assert!(!right(&app).starts_with("12g"));
    keys(&mut app, "g");
    assert_eq!(y(&app), 0.0, "esc dropped the count and the prefix");
}

#[test]
fn ambiguous_prefix_fires_its_own_binding_after_the_timeout() {
    let (mut app, t0) = app_rc("map g zoom in\nmap gg goto top");
    let fx = keys(&mut app, "g");
    assert!(fx.contains(&Effect::WakeAfter(Duration::from_millis(1000))), "{fx:?}");
    app.handle(Event::Tick(t0 + Duration::from_millis(900)));
    assert_eq!(zoom(&app), 1.0);
    app.handle(Event::Tick(t0 + Duration::from_millis(1001)));
    assert!((zoom(&app) - 1.1).abs() < 1e-4);
    keys(&mut app, "gg");
    assert!((zoom(&app) - 1.1).abs() < 1e-4, "gg completes without firing g");
}

// --- Statusbar ---

#[test]
fn statusbar_shows_path_with_tilde_page_and_zoom() {
    let mut app = app();
    assert_eq!(left(&app), "~/papers/doc.pdf");
    assert_eq!(right(&app), "[1/10]  100%");
    keys(&mut app, "J");
    assert_eq!(right(&app), "[2/10]  100%");
}

#[test]
fn statusbar_shows_the_page_label_when_it_differs() {
    let mut app = App::with_config(Config::default());
    app.handle(Event::Resize { width: 612.0, height: 800.0, scale: 2.0 });
    let mut d = doc(3);
    for (p, l) in d.pages.iter_mut().zip(["i", "ii", "1"]) {
        p.label = Some(l.into());
    }
    app.handle(Event::DocOpened(d));
    assert_eq!(right(&app), "[i (1/3)]  100%");
    keys(&mut app, "G");
    assert_eq!(right(&app), "[1 (3/3)]  100%");
}

#[test]
fn statusbar_omits_a_label_equal_to_the_page_number() {
    let mut app = App::with_config(Config::default());
    app.handle(Event::Resize { width: 612.0, height: 800.0, scale: 2.0 });
    let mut d = doc(2);
    d.pages[0].label = Some("1".into());
    app.handle(Event::DocOpened(d));
    assert_eq!(right(&app), "[1/2]  100%");
}

#[test]
fn statusbar_sits_on_the_bottom_line_and_ctrl_n_hides_it() {
    let mut app = app();
    let f = app.frame();
    assert!(f.ui.contains(&Item::Rect {
        rect: [0.0, 800.0 - LINE, 612.0, LINE],
        color: [40.0 / 255.0, 40.0 / 255.0, 40.0 / 255.0, 1.0]
    }));
    keys(&mut app, "G");
    assert_eq!(y(&app), MAX_Y);
    keys(&mut app, "<C-n>");
    assert!(app.frame().ui.is_empty());
    keys(&mut app, "G");
    assert_eq!(y(&app), 10.0 * 792.0 + 9.0 - 800.0, "the page area grows to the full window");
}

// --- Inputbar ---

#[test]
fn colon_opens_the_inputbar_and_enter_runs_the_command() {
    let mut app = app();
    keys(&mut app, ":");
    assert_eq!(app.mode(), Mode::Command);
    assert_eq!(app.input_text(), Some(":"));
    keys(&mut app, "zoom 200");
    assert_eq!(app.input_text(), Some(":zoom 200"));
    assert_eq!(left(&app), ":zoom 200");
    keys(&mut app, "<CR>");
    assert_eq!(app.mode(), Mode::Normal);
    assert_eq!(zoom(&app), 2.0);
}

#[test]
fn keys_typed_in_the_inputbar_are_text_not_bindings() {
    let mut app = app();
    keys(&mut app, ":jjq");
    assert_eq!(y(&app), 0.0);
    assert_eq!(app.input_text(), Some(":jjq"));
}

#[test]
fn esc_and_backspace_past_the_prompt_leave_the_inputbar() {
    let mut app = app();
    keys(&mut app, ":ab<Esc>");
    assert_eq!(app.mode(), Mode::Normal);
    keys(&mut app, ":a<BS>");
    assert_eq!(app.input_text(), Some(":"));
    keys(&mut app, "<BS>");
    assert_eq!(app.mode(), Mode::Normal);
}

#[test]
fn cursor_moves_and_inserts_mid_line() {
    let mut app = app();
    keys(&mut app, ":zom 50<Left><Left><Left><Left>o");
    assert_eq!(app.input_text(), Some(":zoom 50"));
    let caret = app.frame().ui.iter().find_map(|i| match i {
        Item::Caret { before, .. } => Some(before.clone()),
        _ => None,
    });
    assert_eq!(caret.as_deref(), Some(":zoo"));
    keys(&mut app, "<End><CR>");
    assert_eq!(zoom(&app), 0.5);
}

#[test]
fn shift_o_opens_the_inputbar_with_open_typed() {
    let mut app = app();
    keys(&mut app, "O");
    assert_eq!(app.input_text(), Some(":open "));
    let fx = keys(&mut app, "~/b.pdf<CR>");
    assert!(fx.contains(&Effect::OpenDocument("/home/r/b.pdf".into())), "{fx:?}");
}

#[test]
fn colon_commands_quit_source_and_page() {
    let mut app = app();
    assert!(keys(&mut app, ":q<CR>").contains(&Effect::Quit));
    assert!(keys(&mut app, ":quit<CR>").contains(&Effect::Quit));
    assert!(keys(&mut app, ":source<CR>").contains(&Effect::SourceConfig));
    keys(&mut app, ":page 3<CR>");
    assert_eq!(y(&app), top(2));
}

#[test]
fn unknown_command_shows_an_error_that_clears_after_two_seconds() {
    let (mut app, t0) = app_rc("");
    keys(&mut app, ":frobnicate<CR>");
    let (msg, error) = app.notification().expect("notification");
    assert!(msg.contains("frobnicate"), "{msg}");
    assert!(error);
    assert_eq!(left(&app), msg);
    let t1 = t0 + Duration::from_millis(10);
    app.handle(Event::Tick(t1));
    app.handle(Event::Tick(t1 + Duration::from_millis(1900)));
    assert!(app.notification().is_some());
    app.handle(Event::Tick(t1 + Duration::from_millis(2100)));
    assert_eq!(app.notification(), None);
    assert_eq!(left(&app), "~/papers/doc.pdf");
}

#[test]
fn a_key_press_dismisses_the_notification() {
    let mut app = app();
    keys(&mut app, ":nope<CR>");
    assert!(app.notification().is_some());
    keys(&mut app, "j");
    assert_eq!(app.notification(), None);
}

#[test]
fn set_changes_an_option_live() {
    let mut app = app();
    keys(&mut app, ":set scroll-step 100<CR>");
    keys(&mut app, "j");
    assert_eq!(y(&app), 100.0);
    keys(&mut app, ":set page-padding 11<CR>J");
    assert_eq!(y(&app), 792.0 + 11.0);
}

#[test]
fn set_with_a_bad_option_or_value_reports_it() {
    let mut app = app();
    keys(&mut app, ":set bogus 1<CR>");
    assert!(app.notification().unwrap().0.contains("bogus"));
    keys(&mut app, ":set scroll-step lots<CR>");
    assert!(app.notification().unwrap().1);
}

#[test]
fn map_and_unmap_from_the_inputbar() {
    let mut app = app();
    keys(&mut app, ":map x zoom in<CR>x");
    assert!((zoom(&app) - 1.1).abs() < 1e-4);
    let before = y(&app);
    keys(&mut app, ":unmap j<CR>j");
    assert_eq!(y(&app), before);
}

// --- Completion ---

fn completion(app: &App) -> (Vec<String>, Option<usize>) {
    let c = app.completion().expect("completion list");
    (c.0.into_iter().map(|(t, _)| t).collect(), c.1)
}

#[test]
fn tab_completes_command_names() {
    let mut app = app();
    keys(&mut app, ":zo<Tab>");
    assert_eq!(app.input_text(), Some(":zoom"));
    assert_eq!(completion(&app), (vec!["zoom".to_string()], Some(0)));
}

#[test]
fn tab_cycles_through_matches_and_shift_tab_goes_back() {
    let mut app = app();
    keys(&mut app, ":<Tab>");
    let (all, sel) = completion(&app);
    assert!(all.len() > 5 && all.contains(&"quit".to_string()) && all.contains(&"set".to_string()));
    assert_eq!(sel, Some(0));
    assert_eq!(app.input_text().unwrap(), format!(":{}", all[0]));
    keys(&mut app, "<Tab>");
    assert_eq!(app.input_text().unwrap(), format!(":{}", all[1]));
    keys(&mut app, "<S-Tab>");
    assert_eq!(app.input_text().unwrap(), format!(":{}", all[0]));
}

#[test]
fn set_completes_option_names_with_their_values() {
    let mut app = app();
    keys(&mut app, ":set scroll-<Tab>");
    assert_eq!(app.input_text(), Some(":set scroll-step"));
    let c = app.completion().unwrap();
    assert_eq!(c.0, vec![("scroll-step".to_string(), "40".to_string())]);
}

#[test]
fn typing_after_completion_closes_the_list() {
    let mut app = app();
    keys(&mut app, ":zo<Tab>");
    keys(&mut app, " ");
    assert!(app.completion().is_none());
    assert_eq!(app.input_text(), Some(":zoom "));
}

#[test]
fn completion_list_draws_above_the_inputbar() {
    let mut app = app();
    keys(&mut app, ":<Tab>");
    let rects: Vec<[f32; 4]> = app
        .frame()
        .ui
        .iter()
        .filter_map(|i| match i {
            Item::Rect { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect();
    assert!(rects.contains(&[0.0, 800.0 - 2.0 * LINE, 612.0, LINE]), "{rects:?}");
}

// --- Config ---

#[test]
fn config_reload_applies_options_and_bindings() {
    let mut app = app();
    app.handle(Event::ConfigReloaded {
        config: Box::new(config("set scroll-step 60\nunmap j\nmap n scroll down")),
        errors: vec![],
    });
    keys(&mut app, "j");
    assert_eq!(y(&app), 0.0);
    keys(&mut app, "n");
    assert_eq!(y(&app), 60.0);
}

#[test]
fn config_reload_with_errors_reports_the_first_in_the_inputbar() {
    let mut app = app();
    let errors = vec!["quirerc:3: unknown option \"nope\"".to_string(), "quirerc:9: bad color".to_string()];
    app.handle(Event::ConfigReloaded { config: Box::new(Config::default()), errors });
    let (msg, error) = app.notification().unwrap();
    assert!(error);
    assert!(msg.starts_with("quirerc:3: unknown option"), "{msg}");
    assert!(msg.contains("1 more"), "{msg}");
}

#[test]
fn config_colors_drive_the_statusbar() {
    let (app, _) = app_rc("set statusbar-bg \"#ff0000\"");
    assert!(app.frame().ui.iter().any(|i| matches!(i, Item::Rect { color, .. } if *color == [1.0, 0.0, 0.0, 1.0])));
}

#[test]
fn statusbar_visible_false_in_the_rc_hides_it() {
    let (app, _) = app_rc("set statusbar-visible false");
    assert!(app.frame().ui.is_empty());
}

#[test]
fn keys_before_a_document_opens_still_reach_the_inputbar() {
    let mut app = App::with_config(Config::default());
    app.handle(Event::Resize { width: 612.0, height: 800.0, scale: 2.0 });
    keys(&mut app, "jG");
    assert!(keys(&mut app, ":q<CR>").contains(&Effect::Quit));
}

#[test]
fn errors_from_the_shell_show_in_the_inputbar() {
    let mut app = app();
    let fx = app.handle(Event::Error("/x.pdf: no such file".into()));
    assert_eq!(app.notification(), Some(("/x.pdf: no such file", true)));
    assert!(fx.contains(&Effect::Redraw));
}

#[test]
fn a_notification_posted_before_any_tick_asks_to_be_woken_when_it_ends() {
    let mut app = App::with_config(Config::default());
    app.handle(Event::ConfigReloaded { config: Box::new(Config::default()), errors: vec!["rc:1: bad".into()] });
    let t = Instant::now();
    let fx = app.handle(Event::Tick(t));
    assert!(fx.contains(&Effect::WakeAfter(Duration::from_secs(2))), "{fx:?}");
    app.handle(Event::Tick(t + Duration::from_millis(2001)));
    assert_eq!(app.notification(), None);
}

// --- Recolor and themes ---

#[test]
fn ctrl_r_toggles_recoloring_and_the_statusbar_shows_r() {
    let mut app = app();
    assert!(!app.config.bool("recolor"));
    keys(&mut app, "<C-r>");
    assert!(app.config.bool("recolor"));
    assert!(right(&app).ends_with("[R]"), "{:?}", right(&app));
    keys(&mut app, "<C-r>");
    assert!(!app.config.bool("recolor"));
    assert!(!right(&app).contains("[R]"));
}

#[test]
fn theme_command_applies_a_builtin_theme() {
    let mut app = app();
    keys(&mut app, ":theme nord<CR>");
    assert_eq!(app.notification(), None);
    assert_eq!(app.config.color("default-bg"), quire_config::parse_color("#2e3440").unwrap());
    keys(&mut app, ":theme paper<CR>");
    assert_eq!(app.config.color("default-bg"), quire_config::parse_color("#e8e4d8").unwrap());
}

#[test]
fn unknown_theme_is_an_error_and_changes_nothing() {
    let mut app = app();
    let before = app.config.clone();
    keys(&mut app, ":theme nope<CR>");
    assert!(app.notification().unwrap().0.contains("nope"));
    assert_eq!(app.config, before);
}

#[test]
fn theme_completes_builtin_names() {
    let mut app = app();
    keys(&mut app, ":theme <Tab>");
    let (rows, _) = app.completion().unwrap();
    let names: Vec<_> = rows.into_iter().map(|r| r.0).collect();
    assert_eq!(names, vec!["gruvbox-dark", "nord", "paper", "solarized-light"]);
    keys(&mut app, "<Esc>:theme so<Tab>");
    assert_eq!(app.input_text(), Some(":theme solarized-light"));
}

// --- Two-page mode ---

fn quads(app: &App) -> Vec<(u32, f32, f32)> {
    app.frame().pages.iter().map(|q| (q.page, q.rect.x, q.rect.y)).collect()
}

#[test]
fn d_puts_pages_side_by_side_and_back() {
    let mut app = app();
    keys(&mut app, "d");
    assert_eq!(app.focused_view().unwrap().layout, quire_core::Layout::Dual { first_alone: false });
    let q = quads(&app);
    assert_eq!(q[0].2, q[1].2, "pages 1 and 2 share a row: {q:?}");
    assert!(q[1].1 > q[0].1);
    // Fit width now fits the row: two pages and one gap in 612 px.
    assert!((zoom(&app) - 611.0 / 1224.0).abs() < 1e-4, "{}", zoom(&app));
    keys(&mut app, "d");
    assert_eq!(app.focused_view().unwrap().layout, quire_core::Layout::Single);
    assert_eq!(zoom(&app), 1.0);
}

#[test]
fn page_keys_move_by_rows_in_two_page_mode() {
    let mut app = app();
    keys(&mut app, "dJ");
    assert!(right(&app).starts_with("[3/10]"), "{}", right(&app));
    keys(&mut app, "2J");
    assert!(right(&app).starts_with("[7/10]"), "{}", right(&app));
    keys(&mut app, "K");
    assert!(right(&app).starts_with("[5/10]"), "{}", right(&app));
    keys(&mut app, "4G");
    assert!(right(&app).starts_with("[3/10]"), "page 4 is in the row starting at 3: {}", right(&app));
}

#[test]
fn first_page_alone_puts_the_cover_on_its_own_row() {
    let (mut app, _) = app_rc("set first-page-alone true");
    keys(&mut app, "d");
    let q = quads(&app);
    assert!(q[1].2 > q[0].2, "page 2 starts the second row: {q:?}");
    keys(&mut app, "J");
    assert!(right(&app).starts_with("[2/10]"));
}

#[test]
fn two_page_mode_keeps_the_reading_position() {
    let mut app = app();
    keys(&mut app, "5G");
    keys(&mut app, "d");
    assert!(right(&app).starts_with("[5/10]"), "{}", right(&app));
}

// --- Rotation ---

#[test]
fn r_turns_pages_90_degrees_and_four_turns_come_back() {
    let mut app = app();
    keys(&mut app, "r");
    let f = app.frame();
    assert_eq!(f.rotation, 90);
    let q = &f.pages[0];
    assert_eq!(q.size, LETTER, "tiles stay upright");
    // Fit width now fits the turned page: 792 pt wide in 612 px.
    assert!((q.rect.w - 612.0).abs() < 1e-3 && (q.rect.h - 612.0 * 612.0 / 792.0).abs() < 1e-2, "{:?}", q.rect);
    keys(&mut app, "3r");
    assert_eq!(app.frame().rotation, 0);
    assert_eq!(zoom(&app), 1.0);
}

#[test]
fn rotated_pages_request_tiles_of_the_upright_page() {
    let mut app = app();
    keys(&mut app, "r");
    let f = app.frame();
    let q = &f.pages[0];
    // The first page is fully visible, so every tile of its upright grid is wanted.
    let (pw, ph) = quire_core::tiles::page_px(q.size, q.scale_milli);
    let cols = pw.div_ceil(quire_core::TILE) as usize;
    let rows = ph.div_ceil(quire_core::TILE) as usize;
    assert_eq!(q.tiles.len(), cols * rows, "{:?}", q.tiles);
}

#[test]
fn rotating_keeps_the_current_page() {
    let mut app = app();
    keys(&mut app, "4Gr");
    assert!(right(&app).starts_with("[4/10]"), "{}", right(&app));
}

// --- Fit text width ---

use quire_core::RectF;

/// Text from x = 72 to 540 pt on every page.
fn text_bounds(pages: std::ops::Range<u32>) -> Event {
    Event::TextBounds {
        doc: 0,
        bounds: pages.map(|p| (p, Some(RectF { x: 72.0, y: 72.0, w: 468.0, h: 648.0 }))).collect(),
    }
}

fn x(app: &App) -> f64 {
    app.focused_view().unwrap().scroll.0
}

#[test]
fn zw_asks_for_the_text_bounds_of_pages_around_the_view() {
    let mut app = app();
    keys(&mut app, "3G");
    let fx = keys(&mut app, "zw");
    assert!(fx.contains(&Effect::FindTextBounds { doc: 0, pages: vec![0, 1, 2, 3, 4] }), "{fx:?}");
    assert_eq!(app.focused_view().unwrap().fit, Fit::TextWidth);
}

#[test]
fn text_bounds_fit_the_text_with_a_small_margin() {
    let mut app = app();
    keys(&mut app, "zw");
    app.handle(text_bounds(0..3));
    let z = (612.0 - 2.0 * 10.0) / 468.0;
    assert!((zoom(&app) as f64 - z).abs() < 1e-4, "{}", zoom(&app));
    assert!((x(&app) - (72.0 * z - 10.0)).abs() < 0.5, "{}", x(&app));
}

#[test]
fn text_width_keeps_its_left_edge_while_scrolling_down() {
    let mut app = app();
    keys(&mut app, "zw");
    app.handle(text_bounds(0..3));
    let left = x(&app);
    keys(&mut app, "5jJ");
    assert_eq!(x(&app), left);
}

#[test]
fn text_width_follows_window_resizes() {
    let mut app = app();
    keys(&mut app, "zw");
    app.handle(text_bounds(0..3));
    app.handle(Event::Resize { width: 900.0, height: 800.0, scale: 2.0 });
    let z = (900.0 - 20.0) / 468.0;
    assert!((zoom(&app) as f64 - z).abs() < 1e-4, "{}", zoom(&app));
    assert!((x(&app) - (72.0 * z - 10.0)).abs() < 0.5);
}

#[test]
fn zw_again_reuses_the_measured_bounds() {
    let mut app = app();
    keys(&mut app, "zw");
    app.handle(text_bounds(0..3));
    keys(&mut app, "s");
    let fx = keys(&mut app, "zw");
    assert!(!fx.iter().any(|e| matches!(e, Effect::FindTextBounds { .. })), "{fx:?}");
    assert_eq!(app.focused_view().unwrap().fit, Fit::TextWidth);
    assert!(zoom(&app) > 1.2);
}

#[test]
fn pages_without_text_fall_back_to_fit_width_with_a_message() {
    let mut app = app();
    keys(&mut app, "zw");
    app.handle(Event::TextBounds { doc: 0, bounds: vec![(0, None), (1, None), (2, None)] });
    assert_eq!(app.focused_view().unwrap().fit, Fit::Width);
    assert_eq!(zoom(&app), 1.0);
    assert!(app.notification().unwrap().0.contains("no text"));
}

#[test]
fn adjust_open_text_fits_text_width_once_bounds_arrive() {
    let mut app = App::with_config(config("set adjust-open text"));
    app.handle(Event::Resize { width: 612.0, height: 800.0, scale: 2.0 });
    let fx = app.handle(Event::DocOpened(doc(10)));
    assert!(fx.iter().any(|e| matches!(e, Effect::FindTextBounds { .. })), "{fx:?}");
    app.handle(text_bounds(0..3));
    assert_eq!(app.focused_view().unwrap().fit, Fit::TextWidth);
    assert!(zoom(&app) > 1.2);
}

#[test]
fn the_window_title_is_the_path_or_the_file_name() {
    let (mut app, _) = app_rc("");
    assert_eq!(app.window_title(), "~/papers/doc.pdf");
    app.handle(Event::Command {
        name: "set".into(),
        args: vec!["window-title-basename".into(), "true".into()],
        count: None,
    });
    assert_eq!(app.window_title(), "doc.pdf");
}
