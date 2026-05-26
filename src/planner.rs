use std::path::PathBuf;

use rand::{Rng, SeedableRng, prelude::IndexedRandom};
use rand_chacha::ChaCha8Rng;

use crate::media::{MediaInventory, VideoAsset};

#[derive(Debug, Clone)]
pub struct PlanOptions {
    pub duration: f64,
    pub min_segment: f64,
    pub max_segment: f64,
    pub segments: Option<usize>,
    pub collage_chance: f64,
    pub seed: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ReelPlan {
    pub segments: Vec<Segment>,
}

impl ReelPlan {
    pub fn total_duration(&self) -> f64 {
        self.segments.iter().map(|segment| segment.duration).sum()
    }
}

#[derive(Debug, Clone)]
pub struct Segment {
    pub duration: f64,
    pub kind: SegmentKind,
}

#[derive(Debug, Clone)]
pub enum SegmentKind {
    Collage { images: Vec<PathBuf> },
    VideoClip { video: PathBuf, start: f64 },
}

pub fn build_plan(inventory: &MediaInventory, options: &PlanOptions) -> anyhow::Result<ReelPlan> {
    anyhow::ensure!(
        !inventory.is_empty(),
        "no supported images or videos found in input folder"
    );

    let seed = options.seed.unwrap_or_else(rand::random);
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut segments = Vec::new();
    let durations = segment_durations(&mut rng, options)?;

    for desired in durations {
        let use_collage = choose_collage(&mut rng, inventory, options.collage_chance);

        let segment = if use_collage {
            build_collage_segment(&mut rng, &inventory.images, desired)?
        } else {
            build_video_segment(&mut rng, &inventory.videos, desired)
                .or_else(|| build_collage_segment(&mut rng, &inventory.images, desired).ok())
                .ok_or_else(|| anyhow::anyhow!("no usable videos or images found"))?
        };

        segments.push(segment);
    }

    Ok(ReelPlan { segments })
}

fn segment_durations(rng: &mut ChaCha8Rng, options: &PlanOptions) -> anyhow::Result<Vec<f64>> {
    if let Some(count) = options.segments {
        return exact_segment_durations(rng, options.duration, count);
    }

    let mut durations = Vec::new();
    let mut elapsed = 0.0;
    while elapsed < options.duration {
        let remaining = options.duration - elapsed;
        let duration = random_segment_duration(rng, options, remaining);
        elapsed += duration;
        durations.push(duration);
    }
    Ok(durations)
}

fn exact_segment_durations(
    rng: &mut ChaCha8Rng,
    duration: f64,
    count: usize,
) -> anyhow::Result<Vec<f64>> {
    anyhow::ensure!(count > 0, "--segments must be greater than 0");

    const MIN_EXACT_SEGMENT: f64 = 0.1;
    let reserved = MIN_EXACT_SEGMENT * count as f64;
    anyhow::ensure!(
        duration >= reserved,
        "--segments is too high for --duration; keep each segment at least 0.1s"
    );

    let remaining = duration - reserved;
    let mut weights = Vec::with_capacity(count);
    for _ in 0..count {
        weights.push(rng.random_range(0.5..=1.5));
    }
    let weight_sum: f64 = weights.iter().sum();

    let mut durations = weights
        .into_iter()
        .map(|weight| MIN_EXACT_SEGMENT + remaining * (weight / weight_sum))
        .collect::<Vec<_>>();

    let assigned: f64 = durations.iter().sum();
    if let Some(last) = durations.last_mut() {
        *last += duration - assigned;
    }

    Ok(durations)
}

fn random_segment_duration(rng: &mut ChaCha8Rng, options: &PlanOptions, remaining: f64) -> f64 {
    if remaining <= options.min_segment {
        return remaining;
    }

    let max = options.max_segment.min(remaining);
    rng.random_range(options.min_segment..=max)
}

fn choose_collage(rng: &mut ChaCha8Rng, inventory: &MediaInventory, collage_chance: f64) -> bool {
    match (inventory.images.is_empty(), inventory.videos.is_empty()) {
        (false, false) => rng.random_bool(collage_chance),
        (false, true) => true,
        (true, false) => false,
        (true, true) => false,
    }
}

fn build_collage_segment(
    rng: &mut ChaCha8Rng,
    images: &[PathBuf],
    duration: f64,
) -> anyhow::Result<Segment> {
    anyhow::ensure!(!images.is_empty(), "cannot build a collage without images");

    let requested = rng.random_range(1..=4).min(images.len().max(1));
    let mut chosen = Vec::with_capacity(requested);
    for _ in 0..requested {
        let image = images.choose(rng).expect("images is not empty").clone();
        chosen.push(image);
    }

    Ok(Segment {
        duration,
        kind: SegmentKind::Collage { images: chosen },
    })
}

fn build_video_segment(
    rng: &mut ChaCha8Rng,
    videos: &[VideoAsset],
    desired_duration: f64,
) -> Option<Segment> {
    let video = videos.choose(rng)?;
    let duration = desired_duration.min(video.duration).max(0.1);
    let max_start = (video.duration - duration).max(0.0);
    let start = if max_start > 0.0 {
        rng.random_range(0.0..=max_start)
    } else {
        0.0
    };

    Some(Segment {
        duration,
        kind: SegmentKind::VideoClip {
            video: video.path.clone(),
            start,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> PathBuf {
        PathBuf::from(name)
    }

    #[test]
    fn plan_covers_requested_duration() {
        let inventory = MediaInventory {
            images: vec![path("a.jpg"), path("b.jpg")],
            videos: vec![VideoAsset {
                path: path("clip.mp4"),
                duration: 30.0,
            }],
        };
        let plan = build_plan(
            &inventory,
            &PlanOptions {
                duration: 12.0,
                min_segment: 1.0,
                max_segment: 3.0,
                segments: None,
                collage_chance: 0.5,
                seed: Some(7),
            },
        )
        .unwrap();

        assert!(plan.total_duration() >= 12.0);
        assert!(plan.total_duration() <= 12.000_001);
        assert!(!plan.segments.is_empty());
    }

    #[test]
    fn video_only_plan_uses_multiple_random_clips() {
        let inventory = MediaInventory {
            images: vec![],
            videos: vec![VideoAsset {
                path: path("long.mp4"),
                duration: 120.0,
            }],
        };
        let plan = build_plan(
            &inventory,
            &PlanOptions {
                duration: 10.0,
                min_segment: 2.0,
                max_segment: 2.0,
                segments: None,
                collage_chance: 1.0,
                seed: Some(2),
            },
        )
        .unwrap();

        assert_eq!(plan.segments.len(), 5);
        assert!(
            plan.segments
                .iter()
                .all(|segment| matches!(segment.kind, SegmentKind::VideoClip { .. }))
        );
    }

    #[test]
    fn exact_segment_count_overrides_min_and_max_segment_duration() {
        let inventory = MediaInventory {
            images: vec![path("a.jpg"), path("b.jpg")],
            videos: vec![],
        };
        let plan = build_plan(
            &inventory,
            &PlanOptions {
                duration: 10.0,
                min_segment: 1.5,
                max_segment: 4.0,
                segments: Some(12),
                collage_chance: 1.0,
                seed: Some(42),
            },
        )
        .unwrap();

        assert_eq!(plan.segments.len(), 12);
        assert!((plan.total_duration() - 10.0).abs() < 0.000_001);
    }
}
