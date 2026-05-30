use std::path::{Path, PathBuf};

use clap::{Parser, ValueEnum};

#[derive(Debug, Parser)]
#[command(
    name = "reel-cli",
    version,
    about = "Create a reel from random image collages, random video clips, and a song."
)]
pub struct Args {
    /// Check required runtime tools and exit.
    #[arg(long)]
    pub doctor: bool,

    /// Folder containing source images and videos. This folder is only read.
    #[arg(
        short = 'p',
        long,
        visible_alias = "input",
        value_name = "FOLDER",
        required_unless_present = "doctor"
    )]
    pub path: Option<PathBuf>,

    /// Reel duration in seconds.
    #[arg(short = 'd', long, value_name = "SECONDS", default_value_t = 30.0)]
    pub duration: f64,

    /// Local audio/video path or a YouTube/video URL to use as the soundtrack.
    #[arg(short = 's', long, value_name = "PATH_OR_URL")]
    pub song: Option<String>,

    /// Output mp4 path. It must not be inside the input folder.
    #[arg(short, long, value_name = "FILE", default_value = "reel.mp4")]
    pub output: PathBuf,

    /// Output video width. Must be even for broad codec compatibility.
    #[arg(long, default_value_t = 1080)]
    pub width: u32,

    /// Output video height. Must be even for broad codec compatibility.
    #[arg(long, default_value_t = 1920)]
    pub height: u32,

    /// Output frames per second.
    #[arg(long, default_value_t = 30)]
    pub fps: u32,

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

    /// Minimum images used when a collage segment is chosen.
    #[arg(long, default_value_t = 1)]
    pub min_images_per_collage: usize,

    /// Maximum images used when a collage segment is chosen.
    #[arg(long, default_value_t = 4)]
    pub max_images_per_collage: usize,

    /// Avoid reusing the same source video for this many recent video segments when possible.
    #[arg(long, default_value_t = 2)]
    pub avoid_repeat_window: usize,

    /// Visual treatment for segment boundaries.
    #[arg(long, value_enum, default_value_t = CliTransition::Fade)]
    pub transition: CliTransition,

    /// Fade-in/fade-out duration in seconds. Use 0 with --transition fade to disable the fade.
    #[arg(long, default_value_t = 0.25)]
    pub transition_duration: f64,

    /// Soundtrack volume multiplier.
    #[arg(long, default_value_t = 1.0)]
    pub soundtrack_volume: f64,

    /// Source-video audio volume multiplier under the soundtrack.
    #[arg(long, default_value_t = 0.35)]
    pub clip_volume: f64,

    /// Normalize mixed audio when combining soundtrack and source-video audio.
    #[arg(long)]
    pub normalize_audio: bool,

    /// Encoder preference. Auto tries available hardware encoders before libx264.
    #[arg(long, value_enum, default_value_t = CliEncoder::Auto)]
    pub encoder: CliEncoder,

    /// Use a specific FFmpeg video encoder by name. Overrides --encoder and falls back to libx264 on failure.
    #[arg(long, value_name = "FFMPEG_ENCODER")]
    pub encoder_name: Option<String>,

    /// libx264 CRF value used by the software encoder. Lower is higher quality.
    #[arg(long, default_value_t = 20)]
    pub crf: u8,

    /// libx264 preset used by the software encoder.
    #[arg(long, default_value = "veryfast")]
    pub preset: String,

    /// Target bitrate used by hardware encoders.
    #[arg(long, default_value = "8000k")]
    pub hardware_bitrate: String,

    /// Reproducible random seed.
    #[arg(long)]
    pub seed: Option<u64>,

    /// Print the generated plan and exit without invoking FFmpeg.
    #[arg(long)]
    pub dry_run: bool,
}

impl Args {
    pub fn validate(&self) -> anyhow::Result<()> {
        if self.doctor {
            return Ok(());
        }

        anyhow::ensure!(
            self.path.is_some(),
            "--path is required unless you are running --doctor"
        );
        anyhow::ensure!(self.duration > 0.0, "--duration must be greater than 0");
        anyhow::ensure!(
            self.width >= 64 && self.height >= 64,
            "--width and --height must be at least 64"
        );
        anyhow::ensure!(
            self.width % 2 == 0 && self.height % 2 == 0,
            "--width and --height must be even"
        );
        anyhow::ensure!(
            (1..=120).contains(&self.fps),
            "--fps must be between 1 and 120"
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
        anyhow::ensure!(
            self.min_images_per_collage > 0,
            "--min-images-per-collage must be greater than 0"
        );
        anyhow::ensure!(
            self.max_images_per_collage >= self.min_images_per_collage,
            "--max-images-per-collage must be greater than or equal to --min-images-per-collage"
        );
        anyhow::ensure!(
            self.transition_duration >= 0.0,
            "--transition-duration must be greater than or equal to 0"
        );
        anyhow::ensure!(
            self.soundtrack_volume >= 0.0,
            "--soundtrack-volume must be greater than or equal to 0"
        );
        anyhow::ensure!(
            self.clip_volume >= 0.0,
            "--clip-volume must be greater than or equal to 0"
        );
        anyhow::ensure!(
            (0..=51).contains(&self.crf),
            "--crf must be between 0 and 51"
        );
        anyhow::ensure!(!self.preset.trim().is_empty(), "--preset cannot be empty");
        anyhow::ensure!(
            !self.hardware_bitrate.trim().is_empty(),
            "--hardware-bitrate cannot be empty"
        );
        if let Some(encoder_name) = &self.encoder_name {
            anyhow::ensure!(
                !encoder_name.trim().is_empty(),
                "--encoder-name cannot be empty"
            );
        }

        Ok(())
    }

    pub fn input_path(&self) -> anyhow::Result<&Path> {
        self.path
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("--path is required unless you are running --doctor"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliTransition {
    None,
    Fade,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliEncoder {
    Auto,
    Software,
    Videotoolbox,
    Nvenc,
    Qsv,
    Amf,
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::Args;

    #[test]
    fn doctor_does_not_require_input_path() {
        let args = Args::try_parse_from(["reel-cli", "--doctor"]).unwrap();

        assert!(args.doctor);
        assert!(args.path.is_none());
        args.validate().unwrap();
    }

    #[test]
    fn render_requires_input_path() {
        let err = Args::try_parse_from(["reel-cli"]).unwrap_err().to_string();

        assert!(err.contains("--path <FOLDER>"));
    }

    #[test]
    fn path_aliases_parse_to_same_field() {
        let short = Args::try_parse_from(["reel-cli", "-p", "media"]).unwrap();
        let alias = Args::try_parse_from(["reel-cli", "--input", "media"]).unwrap();

        assert_eq!(short.path.unwrap(), std::path::PathBuf::from("media"));
        assert_eq!(alias.path.unwrap(), std::path::PathBuf::from("media"));
    }
}
