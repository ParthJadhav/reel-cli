use std::process::Command;

// Run with cargo test --test short_audio -- --ignored on hosts with FFmpeg.
#[test]
#[ignore = "requires ffmpeg and ffprobe"]
fn short_audio_does_not_truncate_video() {
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("clips");
    std::fs::create_dir(&input).unwrap();
    let output = temp.path().join("reel.mp4");
    assert!(
        Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=s=128x128:r=30:d=3",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=1",
                "-c:v",
                "mpeg4",
                "-c:a",
                "aac"
            ])
            .arg(input.join("clip.mp4"))
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(env!("CARGO_BIN_EXE_reel-cli"))
            .arg("--input")
            .arg(input)
            .args([
                "--segments",
                "1",
                "--duration",
                "3",
                "--width",
                "128",
                "--height",
                "128"
            ])
            .arg("--output")
            .arg(&output)
            .status()
            .unwrap()
            .success()
    );
    let probe = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=nb_read_frames",
            "-of",
            "csv=p=0",
        ])
        .arg(output)
        .output()
        .unwrap();
    assert!(probe.status.success());
    assert_eq!(String::from_utf8(probe.stdout).unwrap().trim(), "90");
}
