//! Finding references in page text ("[12]", "Figure 3", "Eq. (4)", "Theorem 2.1") and
//! the text they point to. Pure string work, so it is tested on any platform.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use quire_core::PageIndex;

/// A reference in a page's text: where, and what it names.
#[derive(Clone, Debug, PartialEq)]
pub struct RefMatch {
    pub range: Range<usize>,
    pub kind: Kind,
    /// The number named: "12", "3", "2.1".
    pub number: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Cite,
    Equation,
    /// Figure, Table, Theorem, Lemma, Section ...: the word as a caption or heading starts it.
    Named(String),
}

static REFS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        \[(?P<cite>\d+)(?:\s*[,–-]\s*\d+)*\]
        | (?:Eqs?\.|Equations?)\s*\((?P<eq>\d+(?:\.\d+)*[a-z]?)\)
        | (?P<kind>Figure|Fig\.|Table|Theorem|Lemma|Corollary|Proposition|Definition|Algorithm|Section)
          \s+(?P<num>[A-Z]?\d+(?:\.\d+)*)",
    )
    .unwrap()
});

pub fn find_refs(text: &str) -> Vec<RefMatch> {
    REFS.captures_iter(text)
        .filter_map(|c| {
            let range = c.get(0)?.range();
            let (kind, number) = if let Some(n) = c.name("cite") {
                (Kind::Cite, n.as_str())
            } else if let Some(n) = c.name("eq") {
                (Kind::Equation, n.as_str())
            } else {
                let word = c.name("kind")?.as_str();
                let word = if word == "Fig." { "Figure" } else { word };
                (Kind::Named(word.to_string()), c.name("num")?.as_str())
            };
            Some(RefMatch { range, kind, number: number.to_string() })
        })
        .collect()
}

/// Where `m` (on page `from`) points: a reference list entry, a caption, a theorem's
/// statement, an equation's number or a heading. Searches every page's text; never
/// returns the reference itself.
pub fn find_target(m: &RefMatch, texts: &[String], from: PageIndex) -> Option<(PageIndex, Range<usize>)> {
    let n = regex::escape(&m.number);
    let pattern = match &m.kind {
        // An entry starting its line: "[12] A. Author ...".
        Kind::Cite => format!(r"(?m)^[ \t]*\[{n}\]"),
        // The number at the end of an equation's line: "E = mc2 (4)".
        Kind::Equation => format!(r"(?m)\({n}\)[ \t]*$"),
        // A heading: "2.1 Method" at the start of a line.
        Kind::Named(w) if w == "Section" => format!(r"(?m)^[ \t]*{n}\.?[ \t]+\p{{Lu}}"),
        // A caption or statement: "Figure 3:" or "Theorem 2.1." starting its line.
        Kind::Named(w) => {
            let w = if w == "Figure" { "(?:Figure|Fig\\.)".to_string() } else { regex::escape(w) };
            format!(r"(?m)^[ \t]*{w}[ \t]+{n}[ \t]*[.:(]")
        }
    };
    let re = Regex::new(&pattern).ok()?;
    // Reference lists are at the end: search from the last page for citations.
    let order: Vec<usize> = match m.kind {
        Kind::Cite => (0..texts.len()).rev().collect(),
        _ => (0..texts.len()).collect(),
    };
    for p in order {
        for hit in re.find_iter(&texts[p]) {
            let r = hit.range();
            let r = trim_start(&texts[p], r);
            let is_self = p as PageIndex == from && r.start < m.range.end && m.range.start < r.end;
            if !is_self {
                return Some((p as PageIndex, r));
            }
        }
    }
    None
}

fn trim_start(text: &str, r: Range<usize>) -> Range<usize> {
    let skip = text[r.clone()].len() - text[r.clone()].trim_start().len();
    let end = text[r.clone()].trim_end().len() + r.start;
    r.start + skip..end.max(r.start + skip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(pages: &[&str]) -> Vec<String> {
        pages.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn finds_each_kind_of_reference() {
        let t =
            "as [12] and [3, 4] show, see Figure 3 and Fig. 2, Eq. (4), Equation\n(2.1), Theorem 2.1 and Section 3.";
        let found: Vec<(String, Kind)> = find_refs(t).into_iter().map(|m| (m.number, m.kind)).collect();
        assert_eq!(
            found,
            vec![
                ("12".into(), Kind::Cite),
                ("3".into(), Kind::Cite),
                ("3".into(), Kind::Named("Figure".into())),
                ("2".into(), Kind::Named("Figure".into())),
                ("4".into(), Kind::Equation),
                ("2.1".into(), Kind::Equation),
                ("2.1".into(), Kind::Named("Theorem".into())),
                ("3".into(), Kind::Named("Section".into())),
            ]
        );
    }

    #[test]
    fn targets_are_entries_captions_statements_numbers_and_headings() {
        let pages = texts(&[
            "See [2], Figure 1, Eq. (3), Theorem 1 and Section 2.",
            "x = y (3)\nFigure 1: A plot.\nTheorem 1. Every bounded sequence.\n2 Method\n",
            "References\n[1] A.\n[2] B. Author.\n",
        ]);
        let target = |k: usize| {
            let m = &find_refs(&pages[0])[k];
            let (p, r) = find_target(m, &pages, 0).unwrap();
            (p, pages[p as usize][r].to_string())
        };
        assert_eq!(target(0), (2, "[2]".into()));
        assert_eq!(target(1), (1, "Figure 1:".into()));
        assert_eq!(target(2), (1, "(3)".into()));
        assert_eq!(target(3), (1, "Theorem 1.".into()));
        assert_eq!(target(4), (1, "2 M".into()));
    }

    #[test]
    fn a_reference_never_points_at_itself() {
        let pages = texts(&["Figure 1: A plot.\n[1] Only entry.\n"]);
        let refs = find_refs(&pages[0]);
        assert!(refs.iter().all(|m| find_target(m, &pages, 0).is_none()), "{refs:?}");
    }
}
