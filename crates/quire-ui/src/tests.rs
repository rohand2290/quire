use super::*;

const BG: Rgba = [0.1, 0.1, 0.1, 1.0];
const FG: Rgba = [0.9, 0.9, 0.9, 1.0];
const HBG: Rgba = [0.2, 0.4, 0.6, 1.0];
const HFG: Rgba = [1.0, 1.0, 1.0, 1.0];
const CC: CompletionColors = CompletionColors { bg: BG, fg: FG, highlight_bg: HBG, highlight_fg: HFG };

fn text(x: f32, y: f32, h: f32, t: &str, color: Rgba, align: Align) -> Item {
    Item::Text { x, y, h, text: t.into(), color, align }
}

fn rows(n: usize) -> Vec<(String, String)> {
    (0..n).map(|i| (format!("item{i}"), if i % 2 == 0 { format!("desc{i}") } else { String::new() })).collect()
}

fn texts(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, align: Align::Left, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn bar_is_a_full_width_rect_with_left_and_right_text() {
    let items = bar(600.0, 780.0, 20.0, &Line { left: "~/a.pdf", right: "[1/10]  100%", bg: BG, fg: FG });
    assert_eq!(
        items,
        vec![
            Item::Rect { rect: [0.0, 780.0, 600.0, 20.0], color: BG },
            text(PAD_X, 780.0, 20.0, "~/a.pdf", FG, Align::Left),
            text(600.0 - PAD_X, 780.0, 20.0, "[1/10]  100%", FG, Align::Right),
        ]
    );
}

#[test]
fn bar_omits_empty_text() {
    let items = bar(600.0, 0.0, 20.0, &Line { left: "", right: "x", bg: BG, fg: FG });
    assert_eq!(items.len(), 2);
    let items = bar(600.0, 0.0, 20.0, &Line { left: "x", right: "", bg: BG, fg: FG });
    assert_eq!(items.len(), 2);
}

#[test]
fn input_has_text_and_a_caret_after_the_cursor_prefix() {
    let items = input(600.0, 780.0, 20.0, ":zoom 150", 3, BG, FG);
    assert_eq!(
        items,
        vec![
            Item::Rect { rect: [0.0, 780.0, 600.0, 20.0], color: BG },
            text(PAD_X, 780.0, 20.0, ":zoom 150", FG, Align::Left),
            Item::Caret { x: PAD_X, y: 780.0, h: 20.0, before: ":zo".into(), color: FG },
        ]
    );
}

#[test]
fn input_cursor_counts_characters_not_bytes() {
    let items = input(600.0, 0.0, 20.0, ":ö€x", 3, BG, FG);
    assert!(matches!(&items[2], Item::Caret { before, .. } if before == ":ö€"));
    let items = input(600.0, 0.0, 20.0, ":a", 99, BG, FG);
    assert!(matches!(&items[2], Item::Caret { before, .. } if before == ":a"), "cursor past the end is clamped");
}

#[test]
fn completion_stacks_rows_upward_from_the_bottom() {
    let items = completion(600.0, 780.0, 20.0, &rows(3), None, 15, &CC);
    assert_eq!(texts(&items), vec!["item0", "item1", "item2"]);
    let rects: Vec<_> = items
        .iter()
        .filter_map(|i| match i {
            Item::Rect { rect, .. } => Some(rect[1]),
            _ => None,
        })
        .collect();
    assert_eq!(rects, vec![720.0, 740.0, 760.0], "last row ends at the bottom");
}

#[test]
fn completion_highlights_the_selected_row_and_shows_descriptions() {
    let items = completion(600.0, 780.0, 20.0, &rows(3), Some(1), 15, &CC);
    assert!(items.contains(&Item::Rect { rect: [0.0, 740.0, 600.0, 20.0], color: HBG }));
    assert!(items.contains(&text(PAD_X, 740.0, 20.0, "item1", HFG, Align::Left)));
    assert!(items.contains(&Item::Rect { rect: [0.0, 720.0, 600.0, 20.0], color: BG }));
    assert!(items.contains(&text(600.0 - PAD_X, 720.0, 20.0, "desc0", FG, Align::Right)));
    let right = items.iter().filter(|i| matches!(i, Item::Text { align: Align::Right, .. })).count();
    assert_eq!(right, 2, "empty descriptions are omitted");
}

#[test]
fn long_completion_lists_scroll_to_keep_the_selection_visible() {
    let r = rows(40);
    let shown = |sel| texts(&completion(600.0, 780.0, 20.0, &r, sel, 5, &CC));
    assert_eq!(shown(None), vec!["item0", "item1", "item2", "item3", "item4"]);
    assert_eq!(shown(Some(0)), vec!["item0", "item1", "item2", "item3", "item4"]);
    assert_eq!(shown(Some(4)), vec!["item2", "item3", "item4", "item5", "item6"]);
    assert_eq!(shown(Some(39)), vec!["item35", "item36", "item37", "item38", "item39"]);
    assert_eq!(completion(600.0, 780.0, 20.0, &r, Some(4), 5, &CC).len(), 5 * 2 + 3, "rows + descriptions");
}

#[test]
fn empty_completion_draws_nothing() {
    assert!(completion(600.0, 780.0, 20.0, &[], None, 15, &CC).is_empty());
    assert!(completion(600.0, 780.0, 20.0, &rows(3), None, 0, &CC).is_empty());
}
