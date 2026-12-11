//! Command-line handling, kept pure so it is tested on any OS.

use std::path::PathBuf;

/// Files to open from `argv[1..]`. Flags (anything starting with `-`, such as the
/// `-psn_...` or `-NSDocumentRevisionsDebugMode YES` arguments macOS may pass) are skipped.
/// `-psn_...` stands alone; any other flag takes the next word as its value, following the
/// `-Key value` convention of the NSUserDefaults argument domain.
pub fn paths_from_args(args: impl IntoIterator<Item = String>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if a.starts_with("-psn_") {
            continue;
        }
        if a.starts_with('-') {
            it.next();
            continue;
        }
        out.push(PathBuf::from(a));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plain_paths_are_kept_in_order() {
        assert_eq!(
            paths_from_args(args(&["a.pdf", "dir/b.pdf"])),
            vec![PathBuf::from("a.pdf"), PathBuf::from("dir/b.pdf")]
        );
    }

    #[test]
    fn macos_flags_and_their_values_are_skipped() {
        assert_eq!(
            paths_from_args(args(&[
                "-psn_0_12345",
                "-NSDocumentRevisionsDebugMode",
                "YES",
                "paper.pdf"
            ])),
            vec![PathBuf::from("paper.pdf")]
        );
    }

    #[test]
    fn no_args_means_no_paths() {
        assert!(paths_from_args(Vec::new()).is_empty());
    }
}
