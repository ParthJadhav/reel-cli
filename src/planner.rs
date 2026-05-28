use std::{collections::VecDeque, path::PathBuf};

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
    pub min_images_per_collage: usize,
    pub max_images_per_collage: usize,
    pub avoid_repeat_window: usize,
    pub seed: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ReelPlan {
    pub seed: u64,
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
    validate_options(options)?;
    anyhow::ensure!(
        !inventory.is_empty(),
        "no supported images or videos found in input folder"
    );

    let seed = options.seed.unwrap_or_else(rand::random);
    let mut rng = ChaCha8Rng::seed_from_u64(seed);
    let mut segments = Vec::new();
    let mut recent_videos = VecDeque::new();

    if let Some(count) = options.segments {
        for desired in exact_segment_durations(&mut rng, options.duration, count)? {
            let segment =
                build_segment(&mut rng, inventory, options, desired, &recent_videos, true)?;
            remember_video(&segment, options.avoid_repeat_window, &mut recent_videos);
            segments.push(segment);
        }

        let total_duration: f64 = segments.iter().map(|segment| segment.duration).sum();
        anyhow::ensure!(
            (total_duration - options.duration).abs() < 0.001,
            "available media cannot fill --duration with the requested exact --segments count"
        );
    } else {
        let mut elapsed = 0.0;
        while elapsed < options.duration {
            let remaining = options.duration - elapsed;
            let desired = random_segment_duration(&mut rng, options, remaining);
            let segment =
                build_segment(&mut rng, inventory, options, desired, &recent_videos, false)?;
            anyhow::ensure!(
                segment.duration > 0.0,
                "selected media produced a zero-length segment"
            );

            elapsed += segment.duration;
            remember_video(&segment, options.avoid_repeat_window, &mut recent_videos);
            segments.push(segment);
        }
    }

    Ok(ReelPlan { seed, segments })
}

fn validate_options(options: &PlanOptions) -> anyhow::Result<()> {
    anyhow::ensure!(options.duration > 0.0, "duration must be greater than 0");
    anyhow::ensure!(
        options.min_segment > 0.0,
        "min_segment must be greater than 0"
    );
    anyhow::ensure!(
        options.max_segment >= options.min_segment,
        "max_segment must be greater than or equal to min_segment"
    );
    anyhow::ensure!(
        (0.0..=1.0).contains(&options.collage_chance),
        "collage_chance must be between 0 and 1"
    );
    anyhow::ensure!(
        options.min_images_per_collage > 0,
        "min_images_per_collage must be greater than 0"
    );
    anyhow::ensure!(
        options.max_images_per_collage >= options.min_images_per_collage,
        "max_images_per_collage must be greater than or equal to min_images_per_collage"
    );
    Ok(())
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

fn build_segment(
    rng: &mut ChaCha8Rng,
    inventory: &MediaInventory,
    options: &PlanOptions,
    desired_duration: f64,
    recent_videos: &VecDeque<PathBuf>,
    require_full_duration: bool,
) -> anyhow::Result<Segment> {
    let use_collage = choose_collage(rng, inventory, options.collage_chance);

    if use_collage {
        return build_collage_segment(rng, &inventory.images, desired_duration, options);
    }

    build_video_segment(
        rng,
        &inventory.videos,
        desired_duration,
        recent_videos,
        require_full_duration,
    )
    .or_else(|| build_collage_segment(rng, &inventory.images, desired_duration, options).ok())
    .ok_or_else(|| {
        if require_full_duration && !inventory.videos.is_empty() && inventory.images.is_empty() {
            anyhow::anyhow!(
                "no video is long enough to fill an exact segment; reduce --segments or add longer media"
            )
        } else {
            anyhow::anyhow!("no usable videos or images found")
        }
    })
}

fn build_collage_segment(
    rng: &mut ChaCha8Rng,
    images: &[PathBuf],
    duration: f64,
    options: &PlanOptions,
) -> anyhow::Result<Segment> {
    anyhow::ensure!(!images.is_empty(), "cannot build a collage without images");

    let max_requested = options.max_images_per_collage.min(4).min(images.len());
    let min_requested = options.min_images_per_collage.min(max_requested).max(1);
    let requested = rng.random_range(min_requested..=max_requested);
    let mut pool = images.to_vec();
    let mut chosen = Vec::with_capacity(requested);
    for _ in 0..requested {
        let index = rng.random_range(0..pool.len());
        let image = pool.swap_remove(index);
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
    recent_videos: &VecDeque<PathBuf>,
    require_full_duration: bool,
) -> Option<Segment> {
    let usable_videos = videos
        .iter()
        .filter(|video| video.duration > 0.0)
        .filter(|video| !require_full_duration || video.duration + 0.001 >= desired_duration)
        .collect::<Vec<_>>();
    let fresh_videos = usable_videos
        .iter()
        .copied()
        .filter(|video| !recent_videos.contains(&video.path))
        .collect::<Vec<_>>();
    let video = fresh_videos
        .choose(rng)
        .copied()
        .or_else(|| usable_videos.choose(rng).copied())?;
    let duration = if require_full_duration {
        desired_duration
    } else {
        desired_duration.min(video.duration)
    };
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

fn remember_video(segment: &Segment, window: usize, recent_videos: &mut VecDeque<PathBuf>) {
    if window == 0 {
        recent_videos.clear();
        return;
    }

    if let SegmentKind::VideoClip { video, .. } = &segment.kind {
        recent_videos.push_back(video.clone());
        while recent_videos.len() > window {
            recent_videos.pop_front();
        }
    }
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
                min_images_per_collage: 1,
                max_images_per_collage: 4,
                avoid_repeat_window: 2,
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
                min_images_per_collage: 1,
                max_images_per_collage: 4,
                avoid_repeat_window: 2,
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
    fn short_video_only_plan_keeps_adding_clips_until_duration_is_covered() {
        let inventory = MediaInventory {
            images: vec![],
            videos: vec![VideoAsset {
                path: path("short.mp4"),
                duration: 0.4,
            }],
        };
        let plan = build_plan(
            &inventory,
            &PlanOptions {
                duration: 1.0,
                min_segment: 1.0,
                max_segment: 1.0,
                segments: None,
                collage_chance: 0.0,
                min_images_per_collage: 1,
                max_images_per_collage: 4,
                avoid_repeat_window: 2,
                seed: Some(2),
            },
        )
        .unwrap();

        assert_eq!(plan.segments.len(), 3);
        assert!((plan.total_duration() - 1.0).abs() < 0.000_001);
        assert!(plan.segments.iter().all(|segment| {
            matches!(segment.kind, SegmentKind::VideoClip { .. }) && segment.duration <= 0.4
        }));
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
                min_images_per_collage: 1,
                max_images_per_collage: 4,
                avoid_repeat_window: 2,
                seed: Some(42),
            },
        )
        .unwrap();

        assert_eq!(plan.segments.len(), 12);
        assert!((plan.total_duration() - 10.0).abs() < 0.000_001);
    }

    #[test]
    fn exact_segments_fail_when_videos_are_too_short_to_fill_them() {
        let inventory = MediaInventory {
            images: vec![],
            videos: vec![VideoAsset {
                path: path("short.mp4"),
                duration: 0.4,
            }],
        };
        let err = build_plan(
            &inventory,
            &PlanOptions {
                duration: 1.0,
                min_segment: 1.0,
                max_segment: 1.0,
                segments: Some(1),
                collage_chance: 0.0,
                min_images_per_collage: 1,
                max_images_per_collage: 4,
                avoid_repeat_window: 2,
                seed: Some(2),
            },
        )
        .unwrap_err()
        .to_string();

        assert!(err.contains("no video is long enough"));
    }

    #[test]
    fn collage_image_count_respects_config_without_duplicates_when_possible() {
        let inventory = MediaInventory {
            images: vec![path("a.jpg"), path("b.jpg"), path("c.jpg"), path("d.jpg")],
            videos: vec![],
        };
        let plan = build_plan(
            &inventory,
            &PlanOptions {
                duration: 3.0,
                min_segment: 1.0,
                max_segment: 1.0,
                segments: Some(3),
                collage_chance: 1.0,
                min_images_per_collage: 3,
                max_images_per_collage: 3,
                avoid_repeat_window: 2,
                seed: Some(4),
            },
        )
        .unwrap();

        for segment in plan.segments {
            let SegmentKind::Collage { images } = segment.kind else {
                panic!("expected collage");
            };
            let mut sorted = images.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(images.len(), 3);
            assert_eq!(sorted.len(), 3);
        }
    }

    #[test]
    fn video_selection_avoids_recent_repeats_when_possible() {
        let inventory = MediaInventory {
            images: vec![],
            videos: vec![
                VideoAsset {
                    path: path("a.mp4"),
                    duration: 30.0,
                },
                VideoAsset {
                    path: path("b.mp4"),
                    duration: 30.0,
                },
                VideoAsset {
                    path: path("c.mp4"),
                    duration: 30.0,
                },
            ],
        };
        let plan = build_plan(
            &inventory,
            &PlanOptions {
                duration: 5.0,
                min_segment: 1.0,
                max_segment: 1.0,
                segments: Some(5),
                collage_chance: 0.0,
                min_images_per_collage: 1,
                max_images_per_collage: 4,
                avoid_repeat_window: 1,
                seed: Some(10),
            },
        )
        .unwrap();

        let videos = plan
            .segments
            .iter()
            .map(|segment| match &segment.kind {
                SegmentKind::VideoClip { video, .. } => video,
                SegmentKind::Collage { .. } => panic!("expected video"),
            })
            .collect::<Vec<_>>();

        assert!(videos.windows(2).all(|pair| pair[0] != pair[1]));
    }

    #[test]
    fn invalid_collage_count_fails_cleanly() {
        let inventory = MediaInventory {
            images: vec![path("a.jpg")],
            videos: vec![],
        };
        let err = build_plan(
            &inventory,
            &PlanOptions {
                duration: 1.0,
                min_segment: 1.0,
                max_segment: 1.0,
                segments: Some(1),
                collage_chance: 1.0,
                min_images_per_collage: 2,
                max_images_per_collage: 1,
                avoid_repeat_window: 2,
                seed: Some(1),
            },
        )
        .unwrap_err()
        .to_string();

        assert!(err.contains("max_images_per_collage"));
    }
}
