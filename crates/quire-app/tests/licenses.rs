//! The license files that go into Quire.app (scripts/licenses.py).
#![cfg(target_os = "macos")]

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Run the script into a fresh directory of this test's own.
fn generate(test: &str) -> PathBuf {
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out).unwrap();
    let run = Command::new("python3").arg("-I").arg(root().join("scripts/licenses.py")).arg(&out).output().unwrap();
    assert!(run.status.success(), "licenses.py failed: {}", String::from_utf8_lossy(&run.stderr));
    out
}

/// The part of the notices about one crate.
fn section(notices: &str, name: &str) -> String {
    let start = notices.find(&format!("\n== {name} ")).unwrap_or_else(|| panic!("no section for {name}"));
    let rest = &notices[start + 1..];
    rest[..rest.find("\n== ").unwrap_or(rest.len())].to_string()
}

fn notices(test: &str) -> String {
    std::fs::read_to_string(generate(test).join("THIRD-PARTY-LICENSES.txt")).unwrap()
}

#[test]
fn bundle_gets_the_gpl_text() {
    let out = generate("gpl");

    let copied = std::fs::read(out.join("LICENSE")).unwrap();

    assert_eq!(copied, std::fs::read(root().join("LICENSE")).unwrap());
}

#[test]
fn notices_carry_a_dependencys_own_license_file() {
    let text = notices("own-file");

    let wgpu = section(&text, "wgpu");

    assert!(wgpu.contains("Permission is hereby granted"), "{wgpu}");
}

#[test]
fn a_dependency_without_a_license_file_gets_the_mit_text() {
    let text = notices("no-file");

    let objc2 = section(&text, "objc2");

    assert!(objc2.contains("Permission is hereby granted"), "{objc2}");
}

#[test]
fn notices_leave_out_quires_own_crates() {
    let text = notices("own-crates");

    let listed = text.contains("\n== quire-");

    assert!(!listed);
}
