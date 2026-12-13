# Quire

A macOS PDF reader in Rust. PDFKit through objc2 for parsing,
AppKit shell, wgpu on Metal for drawing, SQLite for state.

## Commands
- Build: `cargo build`
- Test: `cargo test`
- Lint: `cargo clippy -- -D warnings` and `cargo fmt --check`

## Workflow: test-driven development
1. Write a failing test for the change first. Run `cargo test`
   and confirm it fails for the expected reason.
2. Write the smallest code that makes it pass.
3. Refactor only while all tests pass.
4. Never edit or delete a test just to make it pass. Ask first.
5. Before finishing, run tests, clippy and fmt. All must pass.
6. Commit in two steps: `test: failing tests for <behavior>` (the
   tests plus stubs so they compile and fail), then `feat:`/`fix:`
   making them pass.

## Conventions
- PDFKit: one PDFDocument per worker thread, wrap each job
  in an autoreleasepool.
- Keep unsafe objc2 calls in their own module.
- Config lives at ~/.config/quire/quirerc.

## Don't
- Don't add SyncTeX or editor integration.
- Don't use zathura or sioyek names or branding.
