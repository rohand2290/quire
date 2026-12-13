//! The command table. Key bindings, menu items and `:` lines all run commands from here, so
//! anything bindable is also typeable and the other way round.

use quire_config::{Directive, Value};

use crate::{App, Effect, Fit, Mode};

pub type CommandFn = fn(&mut App, args: &[String], count: Option<u32>) -> Result<Vec<Effect>, String>;

/// Name, function, usage (shown in completion). Sorted by name.
pub static COMMANDS: &[(&str, CommandFn, &str)] = &[
    ("abort", cmd_abort, "abort: clear pending keys and messages"),
    ("adjust", cmd_adjust, "adjust <width|page|text|none>"),
    ("bdelete", cmd_bdelete, "bdelete <name>: remove a bookmark"),
    ("blist", cmd_blist, "list bookmarks"),
    ("bmark", cmd_bmark, "bmark <name>: bookmark this spot"),
    ("copy", cmd_copy, "copy the selected lines to the clipboard"),
    ("export_highlights", cmd_export_highlights, "write this document's highlights as Markdown"),
    ("focus_inputbar", cmd_focus_inputbar, "focus_inputbar [text]"),
    ("focus_next", cmd_focus_next, "focus the other pane"),
    ("follow", cmd_follow, "label the links on screen; type a label to follow it"),
    ("fullscreen", cmd_fullscreen, "toggle full screen"),
    ("goto", cmd_goto, "goto <top|bottom>, or page N with a count"),
    ("jumplist", cmd_jumplist, "jumplist backward|forward"),
    ("map", cmd_map, "map [mode] <keys> <command> [args]"),
    ("mark_add", cmd_mark_add, "set the mark named by the next key"),
    ("mark_evaluate", cmd_mark_evaluate, "go to the mark named by the next key"),
    ("navigate", cmd_navigate, "navigate <next|previous> page"),
    ("only", cmd_only, "close the other pane"),
    ("open", cmd_open, "open <path>"),
    ("open_recent", cmd_open_recent, "pick a recent file or a PDF in this folder"),
    (
        "outline",
        cmd_outline,
        "outline <down|up|expand|collapse|expand-all|collapse-all|top|bottom|select|search|close>",
    ),
    ("page", cmd_page, "page <n>"),
    ("peek", cmd_peek, "label the references on screen; type a label to preview its target"),
    ("quit", cmd_quit, "quit"),
    ("recolor", cmd_recolor, "toggle page recoloring"),
    ("reload", cmd_reload, "read the document's file again"),
    ("rotate", cmd_rotate, "rotate pages 90 degrees clockwise"),
    ("scroll", cmd_scroll, "scroll <down|up|left|right|half-down|half-up|full-down|full-up|page-top|page-bottom>"),
    ("search", cmd_search, "search forward|backward: next or previous match"),
    ("set", cmd_set, "set <option> <value>"),
    ("source", cmd_source, "read the rc file again"),
    ("split", cmd_split, "split [path]: a second pane, of this or another document"),
    ("theme", cmd_theme, "theme <name>: apply a theme for this session"),
    ("toggle_index", cmd_toggle_index, "show the outline"),
    ("toggle_page_mode", cmd_toggle_page_mode, "toggle two-page layout"),
    ("toggle_ruler", cmd_toggle_ruler, "reading ruler on / off"),
    ("toggle_statusbar", cmd_toggle_statusbar, "show or hide the statusbar"),
    ("unmap", cmd_unmap, "unmap [mode] <keys>"),
    ("visual", cmd_visual, "select whole lines from the ruler; h<letter> highlights them"),
    ("zoom", cmd_zoom, "zoom <in|out|reset|PCT>"),
];

type Out = Result<Vec<Effect>, String>;

fn arg(args: &[String]) -> Option<&str> {
    args.first().map(String::as_str)
}

/// Scroll the focused view so page `page` (0-based, clamped) is at the top.
fn to_page(app: &mut App, i: usize, page: usize) {
    let l = app.layout(i);
    let Some(last) = l.pages.len().checked_sub(1) else { return };
    app.views[i].scroll.1 = l.pages[page.min(last)][1];
    app.clamp(i);
}

fn cmd_scroll(app: &mut App, args: &[String], count: Option<u32>) -> Out {
    let a = arg(args);
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    let n = count.unwrap_or(1) as f64;
    let step = app.settings.scroll_step;
    let page_h = app.views[i].viewport.1 as f64;
    let l = app.layout(i);
    let cur = l.pages.get(app.current_page(i)).copied().unwrap_or_default();
    let v = &mut app.views[i];
    match a {
        Some("down") => v.scroll.1 += step * n,
        Some("up") => v.scroll.1 -= step * n,
        Some("left") => v.scroll.0 -= step * n,
        Some("right") => v.scroll.0 += step * n,
        Some("half-down") => v.scroll.1 += page_h / 2.0 * n,
        Some("half-up") => v.scroll.1 -= page_h / 2.0 * n,
        Some("full-down") => v.scroll.1 += page_h * n,
        Some("full-up") => v.scroll.1 -= page_h * n,
        Some("page-top") => v.scroll.1 = cur[1],
        Some("page-bottom") => v.scroll.1 = cur[1] + cur[3] - page_h,
        other => return Err(format!("scroll: bad argument {other:?}")),
    }
    app.clamp(i);
    Ok(vec![])
}

fn cmd_navigate(app: &mut App, args: &[String], count: Option<u32>) -> Out {
    let a = arg(args);
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    let n = count.unwrap_or(1) as usize;
    let l = app.layout(i);
    let cur = app.current_page(i);
    let row = l.row_of(cur);
    let last = l.rows.len().saturating_sub(1);
    let target = match a {
        Some("next") => (row + n).min(last),
        Some("previous") => {
            // From inside a row, the first step goes to that row's own top.
            let top = l.pages.get(cur).map(|p| p[1]).unwrap_or(0.0);
            let inside = app.views[i].scroll.1 > top + 0.5;
            row.saturating_sub(if inside { n - 1 } else { n })
        }
        other => return Err(format!("navigate: bad argument {other:?}")),
    };
    if let Some(&page) = l.rows.get(target) {
        to_page(app, i, page);
    }
    Ok(vec![])
}

fn cmd_goto(app: &mut App, args: &[String], count: Option<u32>) -> Out {
    let a = arg(args);
    if !matches!(a, Some("top" | "bottom")) {
        return Err(format!("goto: bad argument {a:?}"));
    }
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    app.push_jump(i);
    match (count, a) {
        (Some(n), _) => {
            let page = app.page_for_label(i, &n.to_string()).unwrap_or(0);
            to_page(app, i, page)
        }
        (None, Some("top")) => {
            app.views[i].scroll.1 = 0.0;
            app.clamp(i);
        }
        _ => {
            app.views[i].scroll.1 = f64::INFINITY;
            app.clamp(i);
        }
    }
    Ok(vec![])
}

fn cmd_jumplist(app: &mut App, args: &[String], count: Option<u32>) -> Out {
    let back = match arg(args) {
        Some("backward") => true,
        Some("forward") => false,
        other => return Err(format!("jumplist: bad argument {other:?}")),
    };
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    for _ in 0..count.unwrap_or(1).min(1000) {
        app.walk_jumps(i, back);
    }
    Ok(vec![])
}

fn cmd_mark_add(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    app.awaiting = Some(crate::nav::Await::MarkAdd);
    Ok(vec![])
}

fn cmd_mark_evaluate(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    app.awaiting = Some(crate::nav::Await::MarkEvaluate);
    Ok(vec![])
}

fn cmd_page(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    let Some(page) = arg(args).and_then(|s| app.page_for_label(i, s)) else {
        return Err(format!("page: no page {:?}", arg(args).unwrap_or("")));
    };
    app.push_jump(i);
    to_page(app, i, page);
    Ok(vec![])
}

fn cmd_zoom(app: &mut App, args: &[String], count: Option<u32>) -> Out {
    let a = arg(args);
    let step = app.settings.zoom_step.powi(count.unwrap_or(1).min(100) as i32);
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    let cur = app.views[i].zoom;
    let zoom = match a {
        Some("in") => cur * step,
        Some("out") => cur / step,
        Some("reset") => 1.0,
        Some(pct) => match pct.trim_end_matches('%').parse::<f32>() {
            Ok(p) if p.is_finite() && p > 0.0 => p / 100.0,
            _ => return Err(format!("zoom: bad argument {pct:?}")),
        },
        None => return Err("zoom: missing argument".into()),
    };
    let (vw, vh) = app.views[i].viewport;
    app.zoom_about(i, zoom, ((vw / 2.0) as f64, (vh / 2.0) as f64));
    Ok(vec![])
}

fn cmd_adjust(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    let fit = match arg(args) {
        Some("width") => Fit::Width,
        Some("page") => Fit::Page,
        Some("none") => Fit::None,
        Some("text") => Fit::TextWidth,
        other => return Err(format!("adjust: bad argument {other:?}")),
    };
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    if fit == Fit::TextWidth {
        let mut fx = Vec::new();
        app.fit_text(i, &mut fx);
        return Ok(fx);
    }
    app.set_fit(i, fit);
    Ok(vec![])
}

fn cmd_rotate(app: &mut App, _args: &[String], count: Option<u32>) -> Out {
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    let turns = (count.unwrap_or(1) % 4) as u16;
    let rotation = (app.views[i].rotation + 90 * turns) % 360;
    app.set_rotation(i, rotation);
    Ok(vec![])
}

fn cmd_toggle_page_mode(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    let Some(i) = app.focused_index() else { return Ok(vec![]) };
    let layout = match app.views[i].layout {
        crate::Layout::Single => crate::Layout::Dual { first_alone: app.config.bool("first-page-alone") },
        crate::Layout::Dual { .. } => crate::Layout::Single,
    };
    app.set_layout(i, layout);
    Ok(vec![])
}

fn cmd_toggle_statusbar(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    let shown = app.config.bool("statusbar-visible");
    set_bool(app, "statusbar-visible", !shown)?;
    Ok(vec![])
}

fn set_bool(app: &mut App, name: &str, v: bool) -> Result<(), String> {
    let mut c = app.config.clone();
    c.apply(&Directive::Set { name: name.into(), value: Value::Bool(v) })?;
    app.set_config(c);
    Ok(())
}

fn cmd_recolor(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    let on = app.config.bool("recolor");
    set_bool(app, "recolor", !on)?;
    Ok(vec![])
}

/// A theme file in `~/.config/quire/themes/<name>`, else the built-in theme of that name.
fn cmd_theme(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    let Some(name) = arg(args) else { return Err("theme: missing name".into()) };
    let user = app.home().map(|h| quire_config::rc_path(h, None).with_file_name("themes").join(name));
    let parsed = match user.filter(|p| p.is_file()) {
        Some(p) => quire_config::parse_file(&p, app.home()),
        None => match quire_config::builtin_theme(name) {
            Some(t) => quire_config::parse_text(t, std::path::Path::new(name), None),
            None => return Err(format!("theme: no theme named {name:?}")),
        },
    };
    if let Some(e) = parsed.errors.first() {
        return Err(e.to_string());
    }
    let mut c = app.config.clone();
    for d in &parsed.directives {
        c.apply(d)?;
    }
    app.set_config(c);
    Ok(vec![])
}

fn cmd_focus_inputbar(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    let text = arg(args).unwrap_or(":");
    let text = if text.starts_with([':', '/', '?']) { text.to_string() } else { format!(":{text}") };
    app.mode = Mode::Command;
    app.input.set(&text);
    Ok(vec![])
}

fn cmd_search(app: &mut App, args: &[String], count: Option<u32>) -> Out {
    let forward = match arg(args) {
        Some("forward") => true,
        Some("backward") => false,
        other => return Err(format!("search: bad argument {other:?}")),
    };
    app.step_search(forward, count.unwrap_or(1))
}

fn cmd_follow(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(app.start_hints())
}

fn cmd_peek(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(app.start_peek_hints())
}

fn cmd_toggle_index(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    let mut fx = vec![];
    app.show_outline(&mut fx);
    Ok(fx)
}

fn cmd_outline(app: &mut App, args: &[String], count: Option<u32>) -> Out {
    app.outline_action(arg(args).ok_or("outline: missing action")?, count)
}

fn cmd_bmark(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    Ok(vec![app.bookmark_here(&args.join(" "))?])
}

fn cmd_blist(_app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(vec![Effect::ListBookmarks])
}

fn cmd_bdelete(_app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    if args.is_empty() {
        return Err("bdelete: which bookmark?".into());
    }
    Ok(vec![Effect::DeleteBookmark { name: args.join(" ") }])
}

fn cmd_open_recent(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(vec![app.list_files()])
}

fn cmd_split(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    let path = (!args.is_empty()).then(|| quire_config::expand_path(&args.join(" "), None, app.home()));
    Ok(app.split(path))
}

fn cmd_only(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(app.only())
}

fn cmd_focus_next(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    app.focus_next();
    Ok(vec![])
}

fn cmd_toggle_ruler(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(app.toggle_ruler())
}

fn cmd_export_highlights(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    app.export_highlights()
}

fn cmd_copy(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    app.copy_selection()
}

fn cmd_visual(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(app.start_visual())
}

fn cmd_abort(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    app.search = None;
    app.ruler = None;
    app.visual = None;
    app.mode = Mode::Normal;
    app.input = Default::default();
    Ok(vec![])
}

fn cmd_open(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    if args.is_empty() {
        return Err("open: missing path".into());
    }
    let path = quire_config::expand_path(&args.join(" "), None, app.home());
    Ok(vec![Effect::OpenDocument(path)])
}

fn config_line(app: &mut App, cmd: &str, args: &[String]) -> Out {
    let mut words = vec![cmd.to_string()];
    words.extend(args.iter().cloned());
    app.apply_line(&words)?;
    Ok(vec![])
}

fn cmd_set(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    config_line(app, "set", args)
}

fn cmd_map(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    config_line(app, "map", args)
}

fn cmd_unmap(app: &mut App, args: &[String], _count: Option<u32>) -> Out {
    config_line(app, "unmap", args)
}

fn cmd_reload(app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    let i = app.focused_index().ok_or("no document")?;
    Ok(vec![Effect::ReloadDoc(app.views[i].doc)])
}

fn cmd_source(_app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(vec![Effect::SourceConfig])
}

fn cmd_fullscreen(_app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(vec![Effect::ToggleFullscreen])
}

fn cmd_quit(_app: &mut App, _args: &[String], _count: Option<u32>) -> Out {
    Ok(vec![Effect::Quit])
}

#[cfg(test)]
mod tests {
    #[test]
    fn table_is_sorted_and_unique() {
        let names: Vec<_> = super::COMMANDS.iter().map(|c| c.0).collect();
        let mut sorted = names.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(names, sorted);
    }
}
