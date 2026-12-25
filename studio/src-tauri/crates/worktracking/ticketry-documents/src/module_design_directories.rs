//! The design directories that already exist for one module, read once.
//!
//! Resolving a task's directory means looking for a renamed match among its
//! siblings. A board has hundreds of tasks per module, so a caller resolving
//! all of them reads the two directory listings here once instead of once per
//! task.

use std::path::Path;

use super::design_directory::{
    identity_prefix, module_dir_name, task_dir_name, task_key, ModuleIdentity, TaskIdentity,
    SPEC_ROOT,
};

/// Directory names under one module's folder, as they were when read.
pub(super) struct ModuleDesignDirectories {
    module_dir: String,
    /// Sorted, so resolution is deterministic when several could match.
    task_dirs: Vec<String>,
}

impl ModuleDesignDirectories {
    pub(super) fn read(root: &Path, module: &ModuleIdentity) -> Self {
        let spec = root.join(SPEC_ROOT);
        let suffix = format!("--{}", identity_prefix(&module.id));
        let existing = sorted_directory_names(&spec)
            .into_iter()
            .find(|name| name.ends_with(&suffix));
        match existing {
            Some(module_dir) => Self {
                task_dirs: sorted_directory_names(&spec.join(&module_dir)),
                module_dir,
            },
            None => Self {
                module_dir: module_dir_name(module),
                task_dirs: Vec::new(),
            },
        }
    }

    /// The task's folder-relative directory: its existing one whatever the
    /// slug says, otherwise the freshly computed canonical name.
    pub(super) fn task_dir(&self, task: &TaskIdentity) -> String {
        let prefix = format!("{}--", task_key(task));
        let first = self.task_dirs.partition_point(|name| *name < prefix);
        let name = self
            .task_dirs
            .get(first)
            .filter(|name| name.starts_with(&prefix))
            .cloned()
            .unwrap_or_else(|| task_dir_name(task));
        format!("{SPEC_ROOT}/{}/{name}", self.module_dir)
    }
}

/// Immediate child directory names, following symlinks.
fn sorted_directory_names(directory: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|entry| match entry.file_type() {
            Ok(kind) if !kind.is_symlink() => kind.is_dir(),
            _ => entry.path().is_dir(),
        })
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(sequence: i32) -> TaskIdentity {
        TaskIdentity {
            id: "877e1c31-1554-4c8c-aec7-219aa2f5abfb".to_owned(),
            name: "Plan".to_owned(),
            sequence_id: sequence.into(),
        }
    }

    #[test]
    fn one_reading_resolves_every_task_and_never_confuses_similar_numbers() {
        let root = tempfile::tempdir().unwrap();
        let module = ModuleIdentity {
            id: "cf2de16d-efbd-4106-b0e4-ceab58b90b22".to_owned(),
            name: "Platform".to_owned(),
        };
        let spec = root.path().join(SPEC_ROOT).join("old-name--cf2de16d");
        for name in ["T75--b", "T75--a", "T758--older-title", "T7-stray"] {
            std::fs::create_dir_all(spec.join(name)).unwrap();
        }
        std::fs::write(spec.join("T9--a-file"), "not a directory").unwrap();

        let directories = ModuleDesignDirectories::read(root.path(), &module);
        for (sequence, expected) in [
            (75, "T75--a"),
            (758, "T758--older-title"),
            (7, "T7--plan"),
            (9, "T9--plan"),
        ] {
            assert_eq!(
                directories.task_dir(&task(sequence)),
                format!("spec/old-name--cf2de16d/{expected}")
            );
        }
    }
}
