use clap::Parser;
use vid_cli::{
    cli::{Args, CliEncoder, CliTransition},
    media::discover,
    planner::{PlanOptions, SegmentKind, build_plan},
    render::{EncoderPreference, RenderOptions, Transition, render},
    safety::validate_paths,
};

fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    args.validate()?;

    let paths = validate_paths(&args.path, &args.output)?;
    let inventory = discover(&paths.input_dir)?;
    let plan = build_plan(
        &inventory,
        &PlanOptions {
            duration: args.duration,
            min_segment: args.min_segment,
            max_segment: args.max_segment,
            segments: args.segments,
            collage_chance: args.collage_chance,
            min_images_per_collage: args.min_images_per_collage,
            max_images_per_collage: args.max_images_per_collage,
            avoid_repeat_window: args.avoid_repeat_window,
            seed: args.seed,
        },
    )?;

    eprintln!(
        "Planned {} segment(s) from {} image(s) and {} video(s) with seed {}.",
        plan.segments.len(),
        inventory.images.len(),
        inventory.videos.len(),
        plan.seed
    );

    if args.dry_run {
        print_plan(&plan);
        return Ok(());
    }

    eprintln!(
        "Rendering {}x{} at {} fps for {:.1}s...",
        args.width, args.height, args.fps, args.duration
    );

    render(
        &plan,
        &RenderOptions {
            width: args.width,
            height: args.height,
            fps: args.fps,
            duration: args.duration,
            song: args.song,
            output: paths.output_file.clone(),
            encoder: encoder_preference(args.encoder),
            encoder_name: args.encoder_name,
            crf: args.crf,
            preset: args.preset,
            hardware_bitrate: args.hardware_bitrate,
            transition: transition(args.transition),
            transition_duration: args.transition_duration,
            soundtrack_volume: args.soundtrack_volume,
            clip_volume: args.clip_volume,
            normalize_audio: args.normalize_audio,
        },
    )?;

    println!("{}", paths.output_file.display());
    Ok(())
}

fn encoder_preference(encoder: CliEncoder) -> EncoderPreference {
    match encoder {
        CliEncoder::Auto => EncoderPreference::Auto,
        CliEncoder::Software => EncoderPreference::Software,
        CliEncoder::Videotoolbox => EncoderPreference::Videotoolbox,
        CliEncoder::Nvenc => EncoderPreference::Nvenc,
        CliEncoder::Qsv => EncoderPreference::Qsv,
        CliEncoder::Amf => EncoderPreference::Amf,
    }
}

fn transition(transition: CliTransition) -> Transition {
    match transition {
        CliTransition::None => Transition::None,
        CliTransition::Fade => Transition::Fade,
    }
}

fn print_plan(plan: &vid_cli::planner::ReelPlan) {
    println!("seed: {}", plan.seed);
    println!("segments: {}", plan.segments.len());
    for (index, segment) in plan.segments.iter().enumerate() {
        match &segment.kind {
            SegmentKind::Collage { images } => {
                let names = images
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                println!(
                    "{:02}. collage {:.2}s [{}]",
                    index + 1,
                    segment.duration,
                    names
                );
            }
            SegmentKind::VideoClip { video, start } => println!(
                "{:02}. video {:.2}s from {} at {:.2}s",
                index + 1,
                segment.duration,
                video.display(),
                start
            ),
        }
    }
}
