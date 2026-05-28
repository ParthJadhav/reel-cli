# vid-cli

`vid-cli` creates short vertical reels from a folder of images and videos. It picks random visual segments, builds image collages, pulls short video clips, mixes audio, adds simple transitions, and writes an MP4 with FFmpeg.

## Features

- Works with images, videos, or a mix of both.
- Optional soundtrack from a local file or a URL supported by `yt-dlp`.
- Audio mixer controls for soundtrack volume, source clip volume, and mix normalization.
- GPU-aware encoder selection with software fallback.
- Per-segment fade in/out or hard cuts.
- Reproducible randomization with `--seed`.
- Dry-run mode that prints the generated edit plan without rendering.

## Requirements

- Rust 1.85 or newer
- `ffmpeg` and `ffprobe`
- `yt-dlp` only when `--song` is a URL

Install FFmpeg with your package manager:

```bash
brew install ffmpeg yt-dlp
```

```bash
sudo apt-get install ffmpeg
python3 -m pip install yt-dlp
```

Check your local setup:

```bash
vid-cli --doctor
```

When running from a source checkout, use `cargo run -- --doctor`.

## Install

### Homebrew

The Homebrew formula lives in `ParthJadhav/homebrew-tap`.

Because this repository is private, make sure GitHub CLI has set up Git credentials before installing from the tap:

```bash
gh auth login
gh auth setup-git
brew tap ParthJadhav/tap
brew install ParthJadhav/tap/vid-cli
```

### Prebuilt Release

Download the right archive from the latest GitHub release:

```bash
gh release download v0.1.1 \
  --repo ParthJadhav/vid-cli \
  --pattern 'vid-cli-v0.1.1-aarch64-apple-darwin.tar.gz'

tar -xzf vid-cli-v0.1.1-aarch64-apple-darwin.tar.gz
install -m 0755 vid-cli ~/.local/bin/vid-cli
```

Use `x86_64-apple-darwin`, `x86_64-unknown-linux-gnu`, or `x86_64-pc-windows-msvc.zip` for other platforms.

### Cargo

```bash
cargo install --git https://github.com/ParthJadhav/vid-cli --tag v0.1.1
```

For private repository access, run `gh auth setup-git` first.

### From Source

```bash
git clone https://github.com/ParthJadhav/vid-cli.git
cd vid-cli
cargo install --path .
```

For one-off source checkout runs, prefix examples with `cargo run --`.

## Quick Start

```bash
vid-cli \
  --path /path/to/media \
  --song ./music.mp3 \
  --duration 30 \
  --output ./reel.mp4
```

`--song` is optional. If you omit it, the reel keeps source-video audio where available and uses silence for image-only segments.

```bash
vid-cli --path /path/to/media --duration 15 --output ./reel.mp4
```

Preview the random edit without rendering:

```bash
vid-cli --path /path/to/media --duration 20 --dry-run --seed 42
```

Short aliases are available for common flags:

```bash
vid-cli -p /path/to/media -s ./music.mp3 -d 30 -o ./reel.mp4
```

## Useful Options

```bash
vid-cli \
  --path /path/to/media \
  --song "https://www.youtube.com/watch?v=..." \
  --duration 30 \
  --width 1080 \
  --height 1920 \
  --fps 30 \
  --segments 12 \
  --transition fade \
  --transition-duration 0.25 \
  --soundtrack-volume 0.9 \
  --clip-volume 0.25 \
  --encoder auto \
  --output ./reel.mp4
```

Segment controls:

- `--segments COUNT` sets an exact number of visual chunks.
- `--min-segment` and `--max-segment` control random segment length when `--segments` is omitted.
- `--collage-chance 0.45` controls how often collages are chosen when both images and videos exist.
- `--min-images-per-collage` and `--max-images-per-collage` control collage density.
- `--avoid-repeat-window` reduces repeated source videos in nearby segments when enough videos exist.
- `--transition fade` applies a fade in and fade out to each segment; use `--transition none` for hard cuts.

Audio controls:

- `--soundtrack-volume` adjusts the main song.
- `--clip-volume` adjusts audio from source videos.
- `--normalize-audio` enables FFmpeg `amix` normalization.

Encoder controls:

- `--encoder auto` tries available hardware H.264 encoders, then falls back to `libx264`.
- `--encoder software` uses `libx264`.
- `--encoder videotoolbox`, `--encoder nvenc`, `--encoder qsv`, and `--encoder amf` target Apple, NVIDIA, Intel Quick Sync, and AMD encoders.
- `--encoder-name h264_vaapi` lets advanced users try any FFmpeg encoder name, still with software fallback.
- `--crf`, `--preset`, and `--hardware-bitrate` tune quality and speed.

## Safety

- The input folder is scanned read-only.
- Temporary render files are created in a system temp directory and removed automatically.
- The output file cannot be inside the input folder, even if the output subfolder does not exist yet.

Supported image formats: `jpg`, `jpeg`, `png`, `webp`, `bmp`, `tif`, `tiff`.

Supported video formats: `mp4`, `mov`, `m4v`, `mkv`, `webm`, `avi`.

## Development

```bash
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features --locked
```

CI runs the same checks on pushes and pull requests. Pushing a tag like `v0.1.1` builds release archives for Linux, macOS Intel, macOS Apple Silicon, and Windows.
