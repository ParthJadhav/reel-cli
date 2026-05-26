use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};

use anyhow::Context;
use tempfile::TempDir;

use crate::planner::{ReelPlan, SegmentKind};

const VIDEO_AUDIO_VOLUME: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VideoEncoder {
    Hardware,
    Software,
}

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub width: u32,
    pub height: u32,
    pub duration: f64,
    pub song: String,
    pub output: PathBuf,
}

pub fn render(plan: &ReelPlan, options: &RenderOptions) -> anyhow::Result<()> {
    ensure_tool("ffmpeg")?;
    ensure_tool("ffprobe")?;

    let temp = tempfile::Builder::new()
        .prefix("vid-cli-")
        .tempdir()
        .context("failed to create temporary workspace")?;

    let song = resolve_song(&options.song, &temp)?;
    let encoder = default_video_encoder();
    let mut segment_paths = Vec::with_capacity(plan.segments.len());

    for (index, segment) in plan.segments.iter().enumerate() {
        let segment_path = temp.path().join(format!("segment-{index:05}.mp4"));
        let result = match &segment.kind {
            SegmentKind::Collage { images } => render_collage(
                images,
                segment.duration,
                options.width,
                options.height,
                &segment_path,
                encoder,
            ),
            SegmentKind::VideoClip { video, start } => render_video_clip(
                video,
                *start,
                segment.duration,
                options.width,
                options.height,
                &segment_path,
                encoder,
            ),
        };
        if let Err(err) = result {
            if encoder == VideoEncoder::Hardware {
                eprintln!(
                    "Hardware encoding failed for segment {index}; retrying with software encoder: {err}"
                );
                match &segment.kind {
                    SegmentKind::Collage { images } => render_collage(
                        images,
                        segment.duration,
                        options.width,
                        options.height,
                        &segment_path,
                        VideoEncoder::Software,
                    )?,
                    SegmentKind::VideoClip { video, start } => render_video_clip(
                        video,
                        *start,
                        segment.duration,
                        options.width,
                        options.height,
                        &segment_path,
                        VideoEncoder::Software,
                    )?,
                }
            } else {
                return Err(err);
            }
        }
        segment_paths.push(segment_path);
    }

    let concat_file = temp.path().join("segments.ffconcat");
    write_concat_file(&concat_file, &segment_paths)?;

    let final_temp = temp.path().join("final.mp4");
    mux_segments(&concat_file, &song, options.duration, &final_temp)?;

    if let Some(parent) = options.output.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::copy(&final_temp, &options.output)
        .with_context(|| format!("failed to write output {}", options.output.display()))?;

    Ok(())
}

fn default_video_encoder() -> VideoEncoder {
    if cfg!(target_os = "macos") && ffmpeg_encoder_available("h264_videotoolbox") {
        VideoEncoder::Hardware
    } else {
        VideoEncoder::Software
    }
}

fn ffmpeg_encoder_available(name: &str) -> bool {
    static ENCODERS: OnceLock<String> = OnceLock::new();
    let encoders = ENCODERS.get_or_init(|| {
        Command::new("ffmpeg")
            .args(["-hide_banner", "-encoders"])
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default()
    });
    encoders.contains(name)
}

fn append_video_encoder(command: &mut Command, encoder: VideoEncoder) {
    match encoder {
        VideoEncoder::Hardware => {
            command.args([
                "-c:v",
                "h264_videotoolbox",
                "-b:v",
                "8000k",
                "-pix_fmt",
                "yuv420p",
            ]);
        }
        VideoEncoder::Software => {
            command.args([
                "-c:v", "libx264", "-preset", "veryfast", "-pix_fmt", "yuv420p",
            ]);
        }
    }
}

fn ensure_tool(tool: &str) -> anyhow::Result<()> {
    let version_arg = if tool == "yt-dlp" {
        "--version"
    } else {
        "-version"
    };
    let status = Command::new(tool)
        .arg(version_arg)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .with_context(|| format!("{tool} is required but was not found on PATH"))?;
    anyhow::ensure!(
        status.success(),
        "{tool} is required but did not run successfully"
    );
    Ok(())
}

fn resolve_song(song: &str, temp: &TempDir) -> anyhow::Result<PathBuf> {
    if looks_like_url(song) {
        ensure_tool("yt-dlp")?;
        let template = temp.path().join("song.%(ext)s");
        let status = Command::new("yt-dlp")
            .args([
                "--no-playlist",
                "-x",
                "--audio-format",
                "mp3",
                "--audio-quality",
                "0",
                "-o",
            ])
            .arg(&template)
            .arg(song)
            .status()
            .context("failed to run yt-dlp")?;
        anyhow::ensure!(status.success(), "yt-dlp failed to download soundtrack");

        find_downloaded_song(temp.path())
    } else {
        let path = PathBuf::from(song);
        anyhow::ensure!(
            path.exists(),
            "song path does not exist: {}",
            path.display()
        );
        path.canonicalize()
            .with_context(|| format!("failed to canonicalize song path {}", path.display()))
    }
}

fn looks_like_url(value: &str) -> bool {
    value.starts_with("http://") || value.starts_with("https://")
}

fn find_downloaded_song(temp: &Path) -> anyhow::Result<PathBuf> {
    fs::read_dir(temp)
        .context("failed to read temporary song directory")?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.file_stem() == Some(OsStr::new("song")))
        .ok_or_else(|| anyhow::anyhow!("yt-dlp completed but no soundtrack file was produced"))
}

fn render_collage(
    source_images: &[PathBuf],
    duration: f64,
    width: u32,
    height: u32,
    output: &Path,
    encoder: VideoEncoder,
) -> anyhow::Result<()> {
    anyhow::ensure!(
        !source_images.is_empty(),
        "collage segment needs at least one image"
    );

    let images = normalized_collage_inputs(source_images);
    let silence_index = images.len();
    let silence_map = format!("{silence_index}:a:0");
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-loglevel", "error", "-y"]);
    for image in &images {
        command
            .args(["-loop", "1", "-t", &seconds(duration), "-i"])
            .arg(image);
    }
    command.args([
        "-f",
        "lavfi",
        "-t",
        &seconds(duration),
        "-i",
        "anullsrc=channel_layout=stereo:sample_rate=48000",
    ]);
    command
        .args([
            "-filter_complex",
            &collage_filter(images.len(), width, height),
        ])
        .args([
            "-map",
            "[outv]",
            "-map",
            &silence_map,
            "-t",
            &seconds(duration),
            "-r",
            "30",
        ])
        .args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
    append_video_encoder(&mut command, encoder);
    command.arg(output);

    run(command, "render collage segment")
}

fn normalized_collage_inputs(images: &[PathBuf]) -> Vec<PathBuf> {
    match images.len() {
        1 | 2 | 4 => images.to_vec(),
        3 => vec![
            images[0].clone(),
            images[1].clone(),
            images[2].clone(),
            images[0].clone(),
        ],
        _ => images.iter().take(4).cloned().collect(),
    }
}

fn collage_filter(count: usize, width: u32, height: u32) -> String {
    match count {
        1 => format!(
            "[0:v]scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},setsar=1,format=yuv420p[outv]"
        ),
        2 => {
            let tile_h = height / 2;
            format!(
                "[0:v]scale={width}:{tile_h}:force_original_aspect_ratio=increase,crop={width}:{tile_h},setsar=1[v0];\
                 [1:v]scale={width}:{tile_h}:force_original_aspect_ratio=increase,crop={width}:{tile_h},setsar=1[v1];\
                 [v0][v1]xstack=inputs=2:layout=0_0|0_{tile_h},format=yuv420p[outv]"
            )
        }
        _ => {
            let tile_w = width / 2;
            let tile_h = height / 2;
            format!(
                "[0:v]scale={tile_w}:{tile_h}:force_original_aspect_ratio=increase,crop={tile_w}:{tile_h},setsar=1[v0];\
                 [1:v]scale={tile_w}:{tile_h}:force_original_aspect_ratio=increase,crop={tile_w}:{tile_h},setsar=1[v1];\
                 [2:v]scale={tile_w}:{tile_h}:force_original_aspect_ratio=increase,crop={tile_w}:{tile_h},setsar=1[v2];\
                 [3:v]scale={tile_w}:{tile_h}:force_original_aspect_ratio=increase,crop={tile_w}:{tile_h},setsar=1[v3];\
                 [v0][v1][v2][v3]xstack=inputs=4:layout=0_0|{tile_w}_0|0_{tile_h}|{tile_w}_{tile_h},format=yuv420p[outv]"
            )
        }
    }
}

fn render_video_clip(
    video: &Path,
    start: f64,
    duration: f64,
    width: u32,
    height: u32,
    output: &Path,
    encoder: VideoEncoder,
) -> anyhow::Result<()> {
    let video_filter = format!(
        "scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},setsar=1,fps=30,format=yuv420p[outv]"
    );
    if video_has_audio(video)? {
        render_video_clip_with_audio(video, start, duration, &video_filter, output, encoder)
    } else {
        render_video_clip_with_silence(video, start, duration, &video_filter, output, encoder)
    }
}

fn render_video_clip_with_audio(
    video: &Path,
    start: f64,
    duration: f64,
    video_filter: &str,
    output: &Path,
    encoder: VideoEncoder,
) -> anyhow::Result<()> {
    let filter = format!(
        "{video_filter};[0:a:0]volume={VIDEO_AUDIO_VOLUME},aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo[outa]"
    );
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-ss", &seconds(start), "-t", &seconds(duration), "-i"])
        .arg(video)
        .args([
            "-filter_complex",
            &filter,
            "-map",
            "[outv]",
            "-map",
            "[outa]",
        ])
        .args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
    append_video_encoder(&mut command, encoder);
    command.arg(output);

    run(command, "render video segment")
}

fn render_video_clip_with_silence(
    video: &Path,
    start: f64,
    duration: f64,
    video_filter: &str,
    output: &Path,
    encoder: VideoEncoder,
) -> anyhow::Result<()> {
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-ss", &seconds(start), "-t", &seconds(duration), "-i"])
        .arg(video)
        .args([
            "-f",
            "lavfi",
            "-t",
            &seconds(duration),
            "-i",
            "anullsrc=channel_layout=stereo:sample_rate=48000",
        ])
        .args([
            "-filter_complex",
            video_filter,
            "-map",
            "[outv]",
            "-map",
            "1:a:0",
        ])
        .args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
    append_video_encoder(&mut command, encoder);
    command.arg(output);

    run(command, "render silent video segment")
}

fn video_has_audio(video: &Path) -> anyhow::Result<bool> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=index",
            "-of",
            "csv=p=0",
        ])
        .arg(video)
        .output()
        .with_context(|| format!("failed to inspect audio streams in {}", video.display()))?;

    if !output.status.success() {
        anyhow::bail!(
            "ffprobe failed while inspecting audio streams in {}: {}",
            video.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    Ok(!String::from_utf8_lossy(&output.stdout).trim().is_empty())
}

fn write_concat_file(path: &Path, segments: &[PathBuf]) -> anyhow::Result<()> {
    let mut body = String::from("ffconcat version 1.0\n");
    for segment in segments {
        body.push_str("file '");
        body.push_str(&escape_concat_path(segment));
        body.push_str("'\n");
    }

    fs::write(path, body).with_context(|| format!("failed to write {}", path.display()))
}

fn escape_concat_path(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "\\\\")
        .replace('\'', "\\'")
}

fn mux_segments(
    concat_file: &Path,
    song: &Path,
    duration: f64,
    output: &Path,
) -> anyhow::Result<()> {
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "concat", "-safe", "0", "-i"])
        .arg(concat_file)
        .args(["-stream_loop", "-1", "-i"])
        .arg(song)
        .args([
            "-filter_complex",
            "[0:a:0]aresample=48000[clipa];[1:a:0]aresample=48000[songa];[songa][clipa]amix=inputs=2:duration=first:dropout_transition=0:normalize=0[aout]",
        ])
        .args(["-t", &seconds(duration), "-map", "0:v:0", "-map", "[aout]"])
        .args([
            "-c:v",
            "copy",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
        ])
        .arg(output);

    run(command, "combine rendered segments and soundtrack")
}

fn run(mut command: Command, label: &str) -> anyhow::Result<()> {
    let output = command
        .output()
        .with_context(|| format!("failed to {label}"))?;
    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    anyhow::bail!("{label} failed: {}", stderr.trim());
}

fn seconds(value: f64) -> String {
    format!("{value:.3}")
}
