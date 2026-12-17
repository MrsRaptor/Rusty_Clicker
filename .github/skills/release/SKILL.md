---
name: release
description: Prepare a Rusty Clicker release locally - bump the version, test, build, package a zip with checksum and generate HTML + Markdown release notes in dist\. Use when the user wants to cut/prepare/package a new release or version. Never uploads; the user publishes on GitHub themselves.
---

# Release preparation

Prepares everything for a release but **never publishes**: no `git push`, no `git tag`, no `gh release create`.
The user does the GitHub part manually. Based on the "How to release" section of `src\README.md`.

## Steps

1. Ask the user for the new semver version (e.g. `0.2.0`) if not given.
2. If the UI changed, offer to run the `refresh-screenshots` skill first.
3. Always run a dry run first and show the output:

   ```powershell
   powershell -ExecutionPolicy Bypass -File .github\skills\release\release.ps1 -Version 0.2.0 -DryRun
   ```
4. Run for real (cargo from `%USERPROFILE%\.cargo\bin` is added to PATH by the script):

   ```powershell
   powershell -ExecutionPolicy Bypass -File .github\skills\release\release.ps1 -Version 0.2.0
   ```
   Options: `-SkipTests`, `-AllowDirty` (continue with uncommitted changes; they are always listed),
   `-RestoreVersion` (put `Cargo.toml`/`Cargo.lock` back afterwards - for throwaway test runs).

## What the script does

- Lists uncommitted changes (refuses a dirty tree unless `-AllowDirty`); refuses if tag `vX.Y.Z` already exists.
- Bumps `Cargo.toml`; `cargo build --release` updates `Cargo.lock`.
- Checks README / `src\README.md` / `docs\*.md` for the old version and placeholder text (TODO, TBD, lorem...), shows version references in `src\main.rs`.
- Runs `cargo test` and `cargo build --release`.
- Creates `dist\` (added to `.gitignore`) with `RustyClicker-vX.Y.Z-windows-x64.zip` (exe, README.md, LICENSE - **never `config.json`**), a `.sha256` file, `RELEASE_NOTES.md` (plain text, used as the GitHub release body) and `RELEASE_NOTES.html` (fancy, self-contained single file: gradient header, cards, commit list, download + SHA-256, SmartScreen note, links; light/dark toggle that defaults to the OS theme and is remembered in localStorage; no external dependencies). Both are generated from the same data; commit messages are HTML-escaped.
- **Commit list logic:** if no previous `v*` tag exists (first release) ALL commits in history are combined with a total count; when a previous tag exists only `vPREV..HEAD` is listed and the range is shown. Commits are grouped by conventional-commit type (`feat:`, `fix:`, ...) if present, otherwise shown as one list.
- Prints the manual checklist: commit, tag, push, create the Release at <https://github.com/MrsRaptor/Rusty_Clicker/releases>, attach `dist\*.zip` + `dist\*.zip.sha256`, paste `dist\RELEASE_NOTES.md` as the body (open `RELEASE_NOTES.html` to preview).

## Rules

- Never push, tag, or publish; never touch the user's `config.json`; never kill processes by name (PID only, and the script kills none).
- Fix any warnings the script reports (old version in docs, placeholders) before the user publishes.
- Do not commit unless the user asks; leave the bumped version in place unless the run was a throwaway.

## Re-packaging an existing tag and plain-language notes

- release.ps1 -Version X.Y.Z -Retag lists changes between the previous version tag and the existing tag vX.Y.Z (tag-to-tag). Use -FromTag vA.B.C to pick the starting tag. The zip is still built from the current working tree.
- The HTML/Markdown notes include a plain-language section read from .github\skills\release\whats-new\vX.Y.Z.md (headings, bullets, numbered steps, **bold**, backtick code). Write it for non-technical users before releasing; a warning is printed if it is missing. The commit list follows as Technical changes.

