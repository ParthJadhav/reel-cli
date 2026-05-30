# reel-cli

Create vertical reels from a folder of photos and videos. `reel-cli` picks clips, builds quick image collages, mixes audio, adds simple transitions, and writes an MP4 with FFmpeg.

## Install

macOS and Linux:

```bash
curl -fsSL https://raw.githubusercontent.com/ParthJadhav/reel-cli/main/install.sh | sh
```

Windows PowerShell:

```powershell
irm https://raw.githubusercontent.com/ParthJadhav/reel-cli/main/install.ps1 | iex
```

Homebrew is also one command:

```bash
brew install ParthJadhav/tap/reel-cli
```

The installer installs `reel-cli`, FFmpeg/FFprobe, and `yt-dlp`, adds the CLI to PATH when needed, then runs:

```bash
reel-cli --doctor
```

## Quick Start

```bash
reel-cli --path ./media --song ./song.mp3 --duration 30 --output ./reel.mp4
```

No soundtrack:

```bash
reel-cli -p ./media -d 15 -o ./reel.mp4
```

Preview the edit plan without rendering:

```bash
reel-cli -p ./media -d 20 --dry-run --seed 42
```

## Real-World Examples

Travel recap from a phone export:

```bash
reel-cli -p ~/Pictures/japan-trip -s ~/Music/city-pop.mp3 -d 28 -o japan-recap.mp4
```

Product launch reel with a URL soundtrack:

```bash
reel-cli \
  --path ./launch-assets \
  --song "https://www.youtube.com/watch?v=..." \
  --duration 30 \
  --segments 12 \
  --output ./launch-reel.mp4
```

Real estate walkthrough that keeps quiet source audio under music:

```bash
reel-cli -p ./listing-media -s ./ambient.mp3 -d 22 --clip-volume 0.15 -o listing-tour.mp4
```

Gym, event, or sports highlights with repeatable timing:

```bash
reel-cli -p ./game-day -d 18 --seed 2026 --transition fade -o highlights.mp4
```

## Useful Options

- `--path`, `-p`: folder of source images/videos.
- `--song`, `-s`: local audio/video file or a URL supported by `yt-dlp`.
- `--duration`, `-d`: reel length in seconds.
- `--output`, `-o`: output MP4 path.
- `--segments`: exact number of visual chunks.
- `--seed`: repeat the same random edit.
- `--dry-run`: print the generated edit plan.
- `--encoder auto`: try hardware H.264, then fall back to `libx264`.

Supported images: `jpg`, `jpeg`, `png`, `webp`, `bmp`, `tif`, `tiff`.

Supported videos: `mp4`, `mov`, `m4v`, `mkv`, `webm`, `avi`.

## Development

```bash
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features --locked
```

Release tags build Linux, macOS, and Windows archives named `reel-cli-<target>`, which the installers download from the latest GitHub release.
