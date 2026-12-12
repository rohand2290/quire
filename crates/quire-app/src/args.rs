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

/// The files to open at launch. Files on the command line win; with none, and no window
/// already open (Finder, Open With and the Dock deliver their files before launch finishes),
/// the newest file in `recent` that still `exists` is reopened, so a bare `quire` or a
/// launcher such as Raycast picks up where you left off.
pub fn launch_files(
    from_args: Vec<PathBuf>,
    window_open: bool,
    recent: &[PathBuf],
    exists: impl Fn(&std::path::Path) -> bool,
) -> Vec<PathBuf> {
    if !from_args.is_empty() || window_open {
        return from_args;
    }
    recent.iter().find(|p| exists(p)).cloned().into_iter().collect()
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
            paths_from_args(args(&["-psn_0_12345", "-NSDocumentRevisionsDebugMode", "YES", "paper.pdf"])),
            vec![PathBuf::from("paper.pdf")]
        );
    }

    fn recent() -> Vec<PathBuf> {
        vec!["/gone.pdf".into(), "/p/hw1.pdf".into(), "/p/older.pdf".into()]
    }

    fn exists(p: &std::path::Path) -> bool {
        p != std::path::Path::new("/gone.pdf")
    }

    #[test]
    fn a_bare_launch_reopens_the_newest_recent_file_that_still_exists() {
        assert_eq!(launch_files(vec![], false, &recent(), exists), vec![PathBuf::from("/p/hw1.pdf")]);
    }

    #[test]
    fn files_on_the_command_line_win_over_the_recent_list() {
        assert_eq!(launch_files(vec!["a.pdf".into()], false, &recent(), exists), vec![PathBuf::from("a.pdf")]);
    }

    #[test]
    fn nothing_is_reopened_when_finder_already_opened_a_window() {
        assert!(launch_files(vec![], true, &recent(), exists).is_empty());
    }

    #[test]
    fn nothing_is_reopened_when_no_recent_file_exists() {
        assert!(launch_files(vec![], false, &[], exists).is_empty());
        assert!(launch_files(vec![], false, &["/gone.pdf".into()], exists).is_empty());
    }

    #[test]
    fn no_args_means_no_paths() {
        assert!(paths_from_args(Vec::new()).is_empty());
    }
}
