use std::{
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::Context;
use rayon::prelude::*;
use walkdir::WalkDir;

#[derive(Debug, Clone)]
pub struct VideoAsset {
    pub path: PathBuf,
    pub duration: f64,
}

#[derive(Debug, Clone, Default)]
pub struct MediaInventory {
    pub images: Vec<PathBuf>,
    pub videos: Vec<VideoAsset>,
}

impl MediaInventory {
    pub fn is_empty(&self) -> bool {
        self.images.is_empty() && self.videos.is_empty()
    }
}

pub fn discover(input_dir: &Path) -> anyhow::Result<MediaInventory> {
    let mut images = Vec::new();
    let mut video_paths = Vec::new();

    for entry in WalkDir::new(input_dir).follow_links(false).into_iter() {
        let entry = entry.with_context(|| format!("failed to read {}", input_dir.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }

        let path = entry.path().to_path_buf();
        if is_image(&path) {
            images.push(path);
        } else if is_video(&path) {
            video_paths.push(path);
        }
    }

    let mut videos = video_paths
        .into_par_iter()
        .filter_map(|path| match probe_duration(&path) {
            Ok(duration) if duration > 0.25 => Some(VideoAsset { path, duration }),
            Ok(_) => None,
            Err(err) => {
                eprintln!("Skipping unreadable video {}: {err}", path.display());
                None
            }
        })
        .collect::<Vec<_>>();

    images.sort();
    videos.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(MediaInventory { images, videos })
}

fn is_image(path: &Path) -> bool {
    matches!(
        extension(path).as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff")
    )
}

fn is_video(path: &Path) -> bool {
    matches!(
        extension(path).as_deref(),
        Some("mp4" | "mov" | "m4v" | "mkv" | "webm" | "avi")
    )
}

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
}

pub fn probe_duration(path: &Path) -> anyhow::Result<f64> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .output()
        .context("failed to run ffprobe; install ffmpeg to use reel-cli")?;

    if !output.status.success() {
        anyhow::bail!(
            "ffprobe failed for {}: {}",
            path.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }

    let duration = String::from_utf8(output.stdout)
        .context("ffprobe returned non-utf8 output")?
        .trim()
        .parse::<f64>()
        .with_context(|| {
            format!(
                "ffprobe returned an invalid duration for {}",
                path.display()
            )
        })?;
    Ok(duration)
}
