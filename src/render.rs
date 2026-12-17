use std::{
    collections::HashMap,
    ffi::OsStr,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};

use anyhow::Context;
use tempfile::TempDir;

use crate::planner::{ReelPlan, SegmentKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EncoderPreference {
    Auto,
    Software,
    Videotoolbox,
    Nvenc,
    Qsv,
    Amf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    None,
    Fade,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum VideoEncoder {
    Software,
    Ffmpeg(String),
}

#[derive(Debug, Clone)]
pub struct RenderOptions {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration: f64,
    pub song: Option<String>,
    pub output: PathBuf,
    pub encoder: EncoderPreference,
    pub encoder_name: Option<String>,
    pub crf: u8,
    pub preset: String,
    pub hardware_bitrate: String,
    pub transition: Transition,
    pub transition_duration: f64,
    pub soundtrack_volume: f64,
    pub clip_volume: f64,
    pub normalize_audio: bool,
}

pub fn render(plan: &ReelPlan, options: &RenderOptions) -> anyhow::Result<()> {
    ensure_tool("ffmpeg")?;
    ensure_tool("ffprobe")?;

    let temp = tempfile::Builder::new()
        .prefix("reel-cli-")
        .tempdir()
        .context("failed to create temporary workspace")?;

    let song = resolve_song(options.song.as_deref(), &temp)?;
    let mut encoders = encoder_candidates(options);
    eprintln!(
        "Using encoder preference: {}",
        encoders
            .iter()
            .map(VideoEncoder::label)
            .collect::<Vec<_>>()
            .join(" -> ")
    );
    let mut segment_paths = Vec::with_capacity(plan.segments.len());
    let mut audio_cache = HashMap::new();

    for (index, segment) in plan.segments.iter().enumerate() {
        eprintln!(
            "Rendering segment {}/{} ({:.1}s)...",
            index + 1,
            plan.segments.len(),
            segment.duration
        );
        let segment_path = temp.path().join(format!("segment-{index:05}.mp4"));
        render_segment(
            segment,
            options,
            &segment_path,
            &mut encoders,
            &mut audio_cache,
        )?;
        segment_paths.push(segment_path);
    }

    let concat_file = temp.path().join("segments.ffconcat");
    write_concat_file(&concat_file, &segment_paths)?;

    let final_temp = temp.path().join("final.mp4");
    mux_segments(&concat_file, song.as_deref(), options, &final_temp)?;

    persist_output(&final_temp, &options.output)?;

    Ok(())
}

fn render_segment(
    segment: &crate::planner::Segment,
    options: &RenderOptions,
    output: &Path,
    encoders: &mut Vec<VideoEncoder>,
    audio_cache: &mut HashMap<PathBuf, bool>,
) -> anyhow::Result<()> {
    let mut last_error = None;
    while let Some(encoder) = encoders.first().cloned() {
        let result = match &segment.kind {
            SegmentKind::Collage { images } => {
                render_collage(images, segment.duration, output, options, &encoder)
            }
            SegmentKind::VideoClip { video, start } => render_video_clip(
                video,
                *start,
                segment.duration,
                options,
                output,
                &encoder,
                audio_cache,
            ),
        };

        match result {
            Ok(()) => return Ok(()),
            Err(err) => {
                eprintln!(
                    "Encoder {} failed; trying next available encoder: {err}",
                    encoder.label()
                );
                last_error = Some(err);
                encoders.remove(0);
            }
        }
    }

    Err(last_error.unwrap_or_else(|| anyhow::anyhow!("no video encoders were available")))
}

fn encoder_candidates(options: &RenderOptions) -> Vec<VideoEncoder> {
    let mut encoders = Vec::new();
    if let Some(name) = options.encoder_name.as_deref() {
        push_encoder(&mut encoders, VideoEncoder::Ffmpeg(name.trim().to_owned()));
    } else {
        match options.encoder {
            EncoderPreference::Auto => {
                for name in ["h264_videotoolbox", "h264_nvenc", "h264_qsv", "h264_amf"] {
                    if ffmpeg_encoder_available(name) {
                        push_encoder(&mut encoders, VideoEncoder::Ffmpeg(name.to_owned()));
                    }
                }
            }
            EncoderPreference::Software => {}
            EncoderPreference::Videotoolbox => push_encoder(
                &mut encoders,
                VideoEncoder::Ffmpeg("h264_videotoolbox".to_owned()),
            ),
            EncoderPreference::Nvenc => {
                push_encoder(&mut encoders, VideoEncoder::Ffmpeg("h264_nvenc".to_owned()))
            }
            EncoderPreference::Qsv => {
                push_encoder(&mut encoders, VideoEncoder::Ffmpeg("h264_qsv".to_owned()))
            }
            EncoderPreference::Amf => {
                push_encoder(&mut encoders, VideoEncoder::Ffmpeg("h264_amf".to_owned()))
            }
        }
    }

    push_encoder(&mut encoders, VideoEncoder::Software);
    encoders
}

fn push_encoder(encoders: &mut Vec<VideoEncoder>, encoder: VideoEncoder) {
    if !encoders.contains(&encoder) {
        encoders.push(encoder);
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

impl VideoEncoder {
    fn label(&self) -> &str {
        match self {
            VideoEncoder::Software => "libx264",
            VideoEncoder::Ffmpeg(name) => name.as_str(),
        }
    }
}

fn append_video_encoder(command: &mut Command, encoder: &VideoEncoder, options: &RenderOptions) {
    match encoder {
        VideoEncoder::Ffmpeg(name) => {
            command.args([
                "-c:v",
                name,
                "-b:v",
                options.hardware_bitrate.as_str(),
                "-pix_fmt",
                "yuv420p",
            ]);
        }
        VideoEncoder::Software => {
            command.args([
                "-c:v",
                "libx264",
                "-preset",
                options.preset.as_str(),
                "-crf",
                &options.crf.to_string(),
                "-pix_fmt",
                "yuv420p",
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

fn resolve_song(song: Option<&str>, temp: &TempDir) -> anyhow::Result<Option<PathBuf>> {
    let Some(song) = song else {
        return Ok(None);
    };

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

        find_downloaded_song(temp.path()).map(Some)
    } else {
        let path = PathBuf::from(song);
        anyhow::ensure!(
            path.exists(),
            "song path does not exist: {}",
            path.display()
        );
        anyhow::ensure!(
            path.is_file(),
            "song path is not a file: {}",
            path.display()
        );
        path.canonicalize()
            .with_context(|| format!("failed to canonicalize song path {}", path.display()))
            .map(Some)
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
    output: &Path,
    options: &RenderOptions,
    encoder: &VideoEncoder,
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
            &collage_filter(images.len(), duration, options),
        ])
        .args([
            "-map",
            "[outv]",
            "-map",
            &silence_map,
            "-t",
            &seconds(duration),
            "-r",
            &options.fps.to_string(),
        ])
        .args(["-c:a", "aac", "-b:a", "128k", "-shortest"]);
    append_video_encoder(&mut command, encoder, options);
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

fn collage_filter(count: usize, duration: f64, options: &RenderOptions) -> String {
    let width = options.width;
    let height = options.height;
    let finish = final_video_filter(duration, options);
    match count {
        1 => format!(
            "[0:v]scale={width}:{height}:force_original_aspect_ratio=increase,crop={width}:{height},setsar=1{finish}[outv]"
        ),
        2 => {
            let tile_h = height / 2;
            format!(
                "[0:v]scale={width}:{tile_h}:force_original_aspect_ratio=increase,crop={width}:{tile_h},setsar=1[v0];\
                 [1:v]scale={width}:{tile_h}:force_original_aspect_ratio=increase,crop={width}:{tile_h},setsar=1[v1];\
                 [v0][v1]xstack=inputs=2:layout=0_0|0_{tile_h}{finish}[outv]"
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
                 [v0][v1][v2][v3]xstack=inputs=4:layout=0_0|{tile_w}_0|0_{tile_h}|{tile_w}_{tile_h}{finish}[outv]"
            )
        }
    }
}

fn final_video_filter(duration: f64, options: &RenderOptions) -> String {
    let mut filter = format!(",fps={},format=yuv420p", options.fps);
    if options.transition == Transition::Fade && options.transition_duration > 0.0 {
        let fade_duration = options.transition_duration.min(duration / 2.0);
        if fade_duration > 0.0 {
            let fade_out_start = (duration - fade_duration).max(0.0);
            filter.push_str(&format!(
                ",fade=t=in:st=0:d={},fade=t=out:st={}:d={}",
                seconds(fade_duration),
                seconds(fade_out_start),
                seconds(fade_duration)
            ));
        }
    }
    filter
}

fn render_video_clip(
    video: &Path,
    start: f64,
    duration: f64,
    options: &RenderOptions,
    output: &Path,
    encoder: &VideoEncoder,
    audio_cache: &mut HashMap<PathBuf, bool>,
) -> anyhow::Result<()> {
    let video_filter = format!(
        "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},setsar=1{}[outv]",
        options.width,
        options.height,
        options.width,
        options.height,
        final_video_filter(duration, options)
    );
    let has_audio = match audio_cache.get(video) {
        Some(has_audio) => *has_audio,
        None => {
            let has_audio = video_has_audio(video)?;
            audio_cache.insert(video.to_path_buf(), has_audio);
            has_audio
        }
    };

    if has_audio {
        render_video_clip_with_audio(
            video,
            start,
            duration,
            &video_filter,
            output,
            options,
            encoder,
        )
    } else {
        render_video_clip_with_silence(
            video,
            start,
            duration,
            &video_filter,
            output,
            options,
            encoder,
        )
    }
}

fn render_video_clip_with_audio(
    video: &Path,
    start: f64,
    duration: f64,
    video_filter: &str,
    output: &Path,
    options: &RenderOptions,
    encoder: &VideoEncoder,
) -> anyhow::Result<()> {
    let filter = format!(
        "{video_filter};[0:a:0]volume={},aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,apad[outa]",
        options.clip_volume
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
    append_video_encoder(&mut command, encoder, options);
    command.arg(output);

    run(command, "render video segment")
}

fn render_video_clip_with_silence(
    video: &Path,
    start: f64,
    duration: f64,
    video_filter: &str,
    output: &Path,
    options: &RenderOptions,
    encoder: &VideoEncoder,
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
    append_video_encoder(&mut command, encoder, options);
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
    song: Option<&Path>,
    options: &RenderOptions,
    output: &Path,
) -> anyhow::Result<()> {
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "concat", "-safe", "0", "-i"])
        .arg(concat_file);

    if let Some(song) = song {
        let normalize = if options.normalize_audio { "1" } else { "0" };
        let filter = format!(
            "[0:a:0]aresample=48000[clipa];[1:a:0]volume={},aresample=48000[songa];[clipa][songa]amix=inputs=2:duration=first:dropout_transition=0:normalize={normalize}[aout]",
            options.soundtrack_volume
        );
        command
            .args(["-stream_loop", "-1", "-i"])
            .arg(song)
            .args(["-filter_complex", &filter])
            .args([
                "-t",
                &seconds(options.duration),
                "-map",
                "0:v:0",
                "-map",
                "[aout]",
            ]);
    } else {
        command.args([
            "-t",
            &seconds(options.duration),
            "-map",
            "0:v:0",
            "-map",
            "0:a:0",
        ]);
    }

    command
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

fn persist_output(source: &Path, destination: &Path) -> anyhow::Result<()> {
    let parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).with_context(|| format!("failed to create {}", parent.display()))?;

    let mut source_file =
        File::open(source).with_context(|| format!("failed to open {}", source.display()))?;
    let mut temp_output = tempfile::Builder::new()
        .prefix(".reel-cli-")
        .suffix(".mp4.tmp")
        .tempfile_in(parent)
        .with_context(|| format!("failed to create temporary output in {}", parent.display()))?;

    {
        let target_file = temp_output.as_file_mut();
        io::copy(&mut source_file, target_file)
            .with_context(|| format!("failed to write output {}", destination.display()))?;
        target_file
            .sync_all()
            .with_context(|| format!("failed to sync output {}", destination.display()))?;
    }

    temp_output
        .persist(destination)
        .map(|_| ())
        .map_err(|err| err.error)
        .with_context(|| format!("failed to replace output {}", destination.display()))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persist_output_replaces_existing_file_atomically() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source.mp4");
        let destination = temp.path().join("out.mp4");
        fs::write(&source, b"new video").unwrap();
        fs::write(&destination, b"old video").unwrap();

        persist_output(&source, &destination).unwrap();

        assert_eq!(fs::read(destination).unwrap(), b"new video");
    }

    #[test]
    fn resolve_song_rejects_directories() {
        let temp = tempfile::tempdir().unwrap();
        let err = resolve_song(Some(temp.path().to_str().unwrap()), &temp)
            .unwrap_err()
            .to_string();

        assert!(err.contains("song path is not a file"));
    }
}
