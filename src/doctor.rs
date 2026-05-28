use std::process::{Command, Stdio};

use anyhow::Context;

#[derive(Debug, Clone, Copy)]
struct Tool {
    name: &'static str,
    required: bool,
    note: &'static str,
}

pub fn run() -> anyhow::Result<()> {
    let tools = [
        Tool {
            name: "ffmpeg",
            required: true,
            note: "required for rendering",
        },
        Tool {
            name: "ffprobe",
            required: true,
            note: "required for video discovery",
        },
        Tool {
            name: "yt-dlp",
            required: false,
            note: "needed only for URL soundtracks",
        },
    ];

    let mut missing_required = Vec::new();
    println!("vid-cli setup check");
    for tool in tools {
        match tool_version(tool.name) {
            Ok(version) => println!("[ok]   {:<7} {} ({})", tool.name, version, tool.note),
            Err(err) if tool.required => {
                println!("[fail] {:<7} {} ({})", tool.name, err, tool.note);
                missing_required.push(tool.name);
            }
            Err(err) => println!("[warn] {:<7} {} ({})", tool.name, err, tool.note),
        }
    }

    if missing_required.is_empty() {
        println!("Setup looks ready.");
        return Ok(());
    }

    anyhow::bail!(
        "missing required tool(s): {}. Install with `brew install ffmpeg` on macOS or `sudo apt-get install ffmpeg` on Debian/Ubuntu.",
        missing_required.join(", ")
    )
}

fn tool_version(name: &str) -> anyhow::Result<String> {
    let version_arg = if name == "yt-dlp" {
        "--version"
    } else {
        "-version"
    };
    let output = Command::new(name)
        .arg(version_arg)
        .stdin(Stdio::null())
        .output()
        .with_context(|| "not found on PATH")?;

    anyhow::ensure!(output.status.success(), "did not run successfully");

    let first_line = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .unwrap_or("version unavailable")
        .trim()
        .to_owned();
    Ok(first_line)
}
