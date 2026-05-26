use clap::Parser;
use vid_cli::{
    cli::Args,
    media::discover,
    planner::{PlanOptions, build_plan},
    render::{RenderOptions, render},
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
            seed: args.seed,
        },
    )?;

    eprintln!(
        "Rendering {} segments from {} image(s) and {} video(s)...",
        plan.segments.len(),
        inventory.images.len(),
        inventory.videos.len()
    );

    render(
        &plan,
        &RenderOptions {
            width: args.width,
            height: args.height,
            duration: args.duration,
            song: args.song,
            output: paths.output_file.clone(),
        },
    )?;

    println!("{}", paths.output_file.display());
    Ok(())
}
