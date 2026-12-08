//! What the page may learn from the release archive chooser: one absolute
//! Unicode path, or cancellation. The file is not read here; the installer
//! copies it and decides where the copy goes.

use std::path::PathBuf;

use tauri_plugin_dialog::FilePath;

pub(crate) fn absolute_archive_path(selection: Option<FilePath>) -> Result<Option<PathBuf>, String> {
    selection
        .map(|selected| {
            let path = selected
                .into_path()
                .map_err(|error| format!("native file picker returned an invalid path: {error}"))?;
            if !path.is_absolute() {
                return Err("native file picker returned a non-absolute path".to_owned());
            }
            if path.to_str().is_none() {
                return Err("native file picker returned a non-Unicode path".to_owned());
            }
            Ok(path)
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_file_result_maps_cancellation_and_one_absolute_path() {
        assert_eq!(absolute_archive_path(None), Ok(None));
        assert_eq!(
            absolute_archive_path(Some(FilePath::from(PathBuf::from("/d/t3.tar.gz")))),
            Ok(Some(PathBuf::from("/d/t3.tar.gz")))
        );
    }

    #[test]
    fn native_file_result_rejects_a_non_absolute_path() {
        assert_eq!(
            absolute_archive_path(Some(FilePath::from(PathBuf::from("d/t3.tar.gz")))),
            Err("native file picker returned a non-absolute path".to_owned())
        );
    }

    #[test]
    fn native_file_result_rejects_a_non_unicode_path() {
        use std::os::unix::ffi::OsStrExt;
        let path = PathBuf::from(std::ffi::OsStr::from_bytes(b"/d/\xff.tar.gz"));
        assert_eq!(
            absolute_archive_path(Some(FilePath::from(path))),
            Err("native file picker returned a non-Unicode path".to_owned())
        );
    }
}
