use std::path::PathBuf;

use clap::Parser;

#[derive(Debug, Parser)]
#[command(
    name = "vid-cli",
    about = "Create a reel from random image collages, random video clips, and a song."
)]
pub struct Args {
    /// Folder containing source images and videos. This folder is only read.
    #[arg(long, value_name = "FOLDER")]
    pub path: PathBuf,

    /// Reel duration in seconds.
    #[arg(long, value_name = "SECONDS")]
    pub duration: f64,

    /// Local audio/video path or a YouTube/video URL to use as the soundtrack.
    #[arg(long, value_name = "PATH_OR_URL")]
    pub song: String,

    /// Output mp4 path. It must not be inside the input folder.
    #[arg(short, long, value_name = "FILE", default_value = "reel.mp4")]
    pub output: PathBuf,

    /// Output video width. Must be even for broad codec compatibility.
    #[arg(long, default_value_t = 1080)]
    pub width: u32,

    /// Output video height. Must be even for broad codec compatibility.
    #[arg(long, default_value_t = 1920)]
    pub height: u32,

    /// Minimum random segment duration in seconds.
    #[arg(long, default_value_t = 1.5)]
    pub min_segment: f64,

    /// Maximum random segment duration in seconds.
    #[arg(long, default_value_t = 4.0)]
    pub max_segment: f64,

    /// Exact number of visual segments in the final reel. Overrides min/max segment duration.
    #[arg(long, value_name = "COUNT")]
    pub segments: Option<usize>,

    /// Chance that each segment is an image collage when both images and videos exist.
    #[arg(long, default_value_t = 0.45)]
    pub collage_chance: f64,

    /// Reproducible random seed.
    #[arg(long)]
    pub seed: Option<u64>,
}

impl Args {
    pub fn validate(&self) -> anyhow::Result<()> {
        anyhow::ensure!(self.duration > 0.0, "--duration must be greater than 0");
        anyhow::ensure!(
            self.width >= 64 && self.height >= 64,
            "--width and --height must be at least 64"
        );
        anyhow::ensure!(
            self.width.is_multiple_of(2) && self.height.is_multiple_of(2),
            "--width and --height must be even"
        );
        anyhow::ensure!(
            self.min_segment > 0.0,
            "--min-segment must be greater than 0"
        );
        anyhow::ensure!(
            self.max_segment >= self.min_segment,
            "--max-segment must be greater than or equal to --min-segment"
        );
        if let Some(segments) = self.segments {
            anyhow::ensure!(segments > 0, "--segments must be greater than 0");
            anyhow::ensure!(
                self.duration / segments as f64 >= 0.1,
                "--segments is too high for --duration; keep each segment at least 0.1s"
            );
        }
        anyhow::ensure!(
            (0.0..=1.0).contains(&self.collage_chance),
            "--collage-chance must be between 0 and 1"
        );

        Ok(())
    }
}
