# Phantom Switch

A Windows tray app in pure Rust that switches the onboard profiles of the ATK Phantom Ultimate over HID. One
portable `PhantomSwitch.exe` with the C runtime inside; its own words in English and Spanish (`src/strings.rs`).
The repository is public: code, comments and commits in English.

## Rules the code follows

- **No input hooks**: it never listens to the mouse or the keyboard, and it does nothing at rest.
- **No files beside the `.exe`**: choices live in `HKCU`. Only an update writes there (`.new`, `.old`), and the
  next start deletes them.
- **The mouse is only read, but for command 10** (activate a profile), and the active one is never rewritten.
  Only the `worker` thread talks to it; the interface never waits.
- **One dependency**, `windows-sys` (`embed-resource` only builds; `tools/sign` is not shipped). Size counts:
  compare the release `.exe` before and after a change (`std::process` alone was a sixth of it).
- **The network**: one request a day at most for the latest version's number; a download only when the user
  asks, installed only if signed with the key of `assets/release-key.pub`.
- **Lints** are the workspace's, in `Cargo.toml`: no `unwrap`/`expect`/prints outside tests, every `unsafe`
  with its `// SAFETY:`, a lint silenced only with `#[expect(…, reason = "…")]`.

## Commands, from WSL

Rust is the one `rust-toolchain.toml` pins. The machine builds one thing at a time: every build takes
`flock ~/.cache/cargo-build.lock`. `--target` goes on clippy's command line, or build scripts fail.

```bash
cargo fmt --all --check
flock ~/.cache/cargo-build.lock cargo xwin clippy --target x86_64-pc-windows-msvc --workspace --all-targets -- -D warnings
flock ~/.cache/cargo-build.lock cargo xwin test --workspace
flock ~/.cache/cargo-build.lock cargo xwin build --release
```

Times with dependencies compiled: fmt under 1 s, clippy 2 s, tests 3 s, release 15 s; from an empty `target/`,
clippy and release take about 20 s. Tests run on Windows itself, with a registry key and a temporary folder of
their own; none needs the mouse. Two need GitHub and are ignored; cargo-xwin would run them under `wine`
without this runner:

```bash
CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER=env flock ~/.cache/cargo-build.lock cargo xwin test --target x86_64-pc-windows-msvc --workspace -- --ignored
```

The hook that formats what is committed is enabled once per clone: `git config core.hooksPath .githooks`.

## Icon

Drawn in code (`tools/icon`). After changing it, this writes `assets/` again; CI fails if they differ:

```bash
flock ~/.cache/cargo-build.lock cargo run -p icon --target x86_64-unknown-linux-gnu
```

## Releases

Set the version in `Cargo.toml` (and `Cargo.lock`), add its `## [X.Y.Z]` section to `CHANGELOG.md`, commit and
tag `vX.Y.Z`. Pushing the tag makes GitHub test, build, sign and publish it (`release.yml`). Installed copies
update to it, so **never push a tag without asking the owner**.
