# Quire

A macOS PDF reader in Rust. PDFKit through objc2 for parsing,
AppKit shell, wgpu on Metal for drawing, SQLite for state.

## Commands
- Build: `cargo build`
- Test: `cargo test`
- Lint: `cargo clippy -- -D warnings` and `cargo fmt --check`

## Workflow: test-driven development
Every feature or fix starts with tests, even if I don't ask for them.
1. Write failing tests for the behavior. Add stubs (`todo!()`) so
   they compile. Run `cargo test` and confirm they fail for the
   expected reason, not because of a compile error or panic elsewhere.
2. Commit: `test: failing tests for <behavior>`.
3. Write the smallest code that makes them pass.
4. Refactor only while all tests pass.
5. Run tests, clippy and fmt. All must pass.
6. Commit: `feat: <behavior>` or `fix: <behavior>`.

Never edit or delete a test to make it pass. Ask me first.

## Writing tests
- Use Arrange, Act, Assert, with a blank line between each part.
- Prefer one assertion per test.
- Name tests after the behavior, e.g.
  `recolor_maps_white_to_theme_background`.
- Unit tests go in a `#[cfg(test)] mod tests` in the same file.
  Tests across modules go in `tests/`.

## Conventions
- PDFKit: one PDFDocument per worker thread, wrap each job
  in an autoreleasepool.
- Keep unsafe objc2 calls in their own module.
- Config lives at ~/.config/quire/quirerc.

## Don't
- Don't add SyncTeX or editor integration.
- Don't use zathura or sioyek names or branding.
- Don't create branches. Work and commit on `main`.
