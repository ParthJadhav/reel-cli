# vid-cli

Create a short reel from a folder of images and videos. The CLI picks random video clips, random image collages, adds a soundtrack, and writes one mp4 output.

## Requirements

- Rust
- `ffmpeg` and `ffprobe`
- `yt-dlp` when `--song` is a YouTube/video URL

## Usage

```bash
cargo run -- \
  --path /path/to/media \
  --duration 30 \
  --song "https://www.youtube.com/watch?v=..." \
  --segments 12 \
  --output ./reel.mp4
```

`--song` can also be a local audio/video file:

```bash
cargo run -- --path /path/to/media --duration 15 --song ./song.mp3 --output ./reel.mp4
```

Use `--segments` to choose the exact number of visual chunks in the final reel. When it is omitted, `--min-segment` and `--max-segment` control the random segment lengths.

When a source video clip has audio, that audio is kept under the main soundtrack at a lower volume.

On macOS, `vid-cli` uses FFmpeg's `h264_videotoolbox` hardware encoder by default when available, and falls back to `libx264` if hardware encoding fails for a segment.

## Safety

- The input folder is only scanned and read.
- Intermediate files are created in a temporary directory and removed automatically.
- The output file cannot be inside the input folder.

Supported image formats: `jpg`, `jpeg`, `png`, `webp`, `bmp`, `tif`, `tiff`.

Supported video formats: `mp4`, `mov`, `m4v`, `mkv`, `webm`, `avi`.
