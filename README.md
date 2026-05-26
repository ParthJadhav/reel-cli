# vid-cli

`vid-cli` creates short vertical reels from a folder of images and videos. It picks random visual segments, builds image collages, pulls short video clips, mixes audio, adds simple transitions, and writes an MP4 with FFmpeg.

## Features

- Works with images, videos, or a mix of both.
- Optional soundtrack from a local file or a URL supported by `yt-dlp`.
- Audio mixer controls for soundtrack volume, source clip volume, and mix normalization.
- GPU-aware encoder selection with software fallback.
- Fade or hard-cut transitions.
- Reproducible randomization with `--seed`.
- Dry-run mode that prints the generated edit plan without rendering.

## Requirements

- Rust stable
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

## Quick Start

```bash
cargo run -- \
  --path /path/to/media \
  --song ./music.mp3 \
  --duration 30 \
  --output ./reel.mp4
```

`--song` is optional. If you omit it, the reel keeps source-video audio where available and uses silence for image-only segments.

```bash
cargo run -- --path /path/to/media --duration 15 --output ./reel.mp4
```

Preview the random edit without rendering:

```bash
cargo run -- --path /path/to/media --duration 20 --dry-run --seed 42
```

## Useful Options

```bash
cargo run -- \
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

CI runs the same checks on pushes and pull requests. Pushing a tag like `v0.1.0` builds release archives for Linux, macOS Intel, macOS Apple Silicon, and Windows.
