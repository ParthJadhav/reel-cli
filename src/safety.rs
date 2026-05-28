use std::{
    env,
    path::{Path, PathBuf},
};

use anyhow::Context;

#[derive(Debug, Clone)]
pub struct SafePaths {
    pub input_dir: PathBuf,
    pub output_file: PathBuf,
}

pub fn validate_input_dir(input: &Path) -> anyhow::Result<PathBuf> {
    let input_dir = input
        .canonicalize()
        .with_context(|| format!("input folder does not exist: {}", input.display()))?;
    anyhow::ensure!(
        input_dir.is_dir(),
        "input path is not a folder: {}",
        input.display()
    );

    Ok(input_dir)
}

pub fn validate_paths(input: &Path, output: &Path) -> anyhow::Result<SafePaths> {
    let input_dir = validate_input_dir(input)?;
    let output_file = absolute_output(output)?;
    let output_parent = output_file
        .parent()
        .ok_or_else(|| anyhow::anyhow!("output path has no parent: {}", output.display()))?;
    let existing_parent = nearest_existing_parent(output_parent)?;

    anyhow::ensure!(
        !output_file.starts_with(&input_dir),
        "output path must not be inside the read-only input folder"
    );
    anyhow::ensure!(
        output_file != input_dir,
        "output path must not be the read-only input folder"
    );
    anyhow::ensure!(
        existing_parent.is_dir(),
        "output parent is not a folder: {}",
        existing_parent.display()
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

    let file_name = output
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("output path must include a file name"))?;
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let absolute_parent = if parent.is_absolute() {
        parent.to_path_buf()
    } else {
        env::current_dir()
            .context("failed to read current working directory")?
            .join(parent)
    };
    let parent = canonicalize_existing_prefix(&absolute_parent)?;

    Ok(parent.join(file_name))
}

fn nearest_existing_parent(path: &Path) -> anyhow::Result<PathBuf> {
    for candidate in path.ancestors() {
        if candidate.exists() {
            return candidate.canonicalize().with_context(|| {
                format!(
                    "could not canonicalize output parent {}",
                    candidate.display()
                )
            });
        }
    }

    anyhow::bail!("output parent does not exist: {}", path.display())
}

fn canonicalize_existing_prefix(path: &Path) -> anyhow::Result<PathBuf> {
    let mut missing = Vec::new();
    let mut cursor = path;

    while !cursor.exists() {
        let name = cursor
            .file_name()
            .ok_or_else(|| anyhow::anyhow!("output parent does not exist: {}", path.display()))?;
        missing.push(name.to_owned());
        cursor = cursor
            .parent()
            .ok_or_else(|| anyhow::anyhow!("output parent does not exist: {}", path.display()))?;
    }

    let mut canonical = cursor
        .canonicalize()
        .with_context(|| format!("could not canonicalize output parent {}", cursor.display()))?;
    for component in missing.iter().rev() {
        canonical.push(component);
    }
    Ok(canonical)
}

#[cfg(test)]
mod tests {
    use std::fs;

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
    fn validates_input_folder_without_output_path() {
        let temp = tempdir().unwrap();
        let input = temp.path().join("input");
        fs::create_dir(&input).unwrap();

        let input_dir = validate_input_dir(&input).unwrap();

        assert_eq!(input_dir, input.canonicalize().unwrap());
    }

    #[test]
    fn allows_output_outside_input_folder() {
        let temp = tempdir().unwrap();
        let input = temp.path().join("input");
        fs::create_dir(&input).unwrap();

        let safe = validate_paths(&input, &temp.path().join("reel.mp4")).unwrap();

        assert_eq!(safe.input_dir, input.canonicalize().unwrap());
    }

    #[test]
    fn allows_creating_output_parent_outside_input_folder() {
        let temp = tempdir().unwrap();
        let input = temp.path().join("input");
        fs::create_dir(&input).unwrap();

        let safe = validate_paths(&input, &temp.path().join("new/parent/reel.mp4")).unwrap();

        assert!(safe.output_file.ends_with("new/parent/reel.mp4"));
    }

    #[test]
    fn rejects_output_inside_missing_input_subfolder() {
        let temp = tempdir().unwrap();
        let input = temp.path().join("input");
        fs::create_dir(&input).unwrap();

        let output = input.join("new/parent/reel.mp4");
        let err = validate_paths(&input, &output).unwrap_err().to_string();

        assert!(err.contains("must not be inside"));
    }
}
