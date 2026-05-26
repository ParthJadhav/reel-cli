use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone)]
pub struct SafePaths {
    pub input_dir: PathBuf,
    pub output_file: PathBuf,
}

pub fn validate_paths(input: &Path, output: &Path) -> anyhow::Result<SafePaths> {
    let input_dir = input
        .canonicalize()
        .with_context(|| format!("input folder does not exist: {}", input.display()))?;
    anyhow::ensure!(
        input_dir.is_dir(),
        "input path is not a folder: {}",
        input.display()
    );

    let output_file = absolute_output(output)?;
    let output_parent = output_file
        .parent()
        .ok_or_else(|| anyhow::anyhow!("output path has no parent: {}", output.display()))?
        .canonicalize()
        .with_context(|| format!("output parent does not exist: {}", output.display()))?;

    anyhow::ensure!(
        !output_parent.starts_with(&input_dir),
        "output path must not be inside the read-only input folder"
    );
    anyhow::ensure!(
        output_parent != input_dir,
        "output path must not be the read-only input folder"
    );

    Ok(SafePaths {
        input_dir,
        output_file,
    })
}

fn absolute_output(output: &Path) -> anyhow::Result<PathBuf> {
    if output.exists() {
        return output
            .canonicalize()
            .with_context(|| format!("could not canonicalize output: {}", output.display()));
    }

    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let file_name = output
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("output path must include a file name"))?;
    let parent = fs::canonicalize(parent)
        .with_context(|| format!("output parent does not exist: {}", parent.display()))?;

    Ok(parent.join(file_name))
}

use anyhow::Context;

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn rejects_output_inside_input_folder() {
        let temp = tempdir().unwrap();
        let input = temp.path().join("input");
        fs::create_dir(&input).unwrap();

        let output = input.join("reel.mp4");
        let err = validate_paths(&input, &output).unwrap_err().to_string();

        assert!(err.contains("must not be inside"));
    }

    #[test]
    fn allows_output_outside_input_folder() {
        let temp = tempdir().unwrap();
        let input = temp.path().join("input");
        fs::create_dir(&input).unwrap();

        let safe = validate_paths(&input, &temp.path().join("reel.mp4")).unwrap();

        assert_eq!(safe.input_dir, input.canonicalize().unwrap());
    }
}
