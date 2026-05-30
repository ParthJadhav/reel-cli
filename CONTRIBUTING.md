# Contributing

Thanks for improving `reel-cli`.

## Local Setup

Install Rust 1.85 or newer, FFmpeg, and FFprobe. Install `yt-dlp` if you want to test URL soundtracks.

```bash
cargo run -- --doctor
cargo build
cargo test --all-features --locked
```

## Checks

Run these before opening a pull request:

```bash
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features --locked
```

## Branches

Use focused feature branches:

```bash
git checkout -b codex/short-description
```

Keep changes scoped. Rendering behavior, CLI flags, documentation, and CI changes are easier to review when they are not mixed with unrelated cleanup.

## Testing Media Changes

Use small local media samples when testing render behavior. Do not commit generated videos or large media fixtures unless a test explicitly needs them.

Useful manual checks:

```bash
cargo run -- --path ./samples --duration 5 --dry-run --seed 1
cargo run -- --path ./samples --duration 5 --song ./samples/song.mp3 --output ./tmp/reel.mp4
```

## Releases

Releases are created from version tags:

```bash
git tag v0.1.0
git push origin v0.1.0
```

The release workflow builds archives for Linux, macOS, and Windows and attaches them to the GitHub release.
