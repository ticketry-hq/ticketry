//! Removes `com.apple.quarantine` from a verified, unpacked tree (D-39).
//!
//! Only that one attribute is removed, with `XATTR_NOFOLLOW`, on every entry;
//! a missing attribute is success. `com.apple.provenance` is never touched,
//! and no `spctl`, `xattr` or `codesign` process is ever run. An entry
//! already made read-only gets owner write for the call and its mode back.

use std::fs;
use std::io;
use std::path::Path;

#[cfg(target_os = "macos")]
const QUARANTINE: &std::ffi::CStr = c"com.apple.quarantine";

/// Strips the quarantine attribute from `root` and everything below it.
pub(crate) fn strip_quarantine(root: &Path) -> io::Result<()> {
    strip_one(root)?;
    let meta = fs::symlink_metadata(root)?;
    if meta.is_dir() {
        for child in fs::read_dir(root)? {
            strip_quarantine(&child?.path())?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn strip_one(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    match remove_attribute(path) {
        Err(error) if error.raw_os_error() == Some(libc::EACCES) || error.raw_os_error() == Some(libc::EPERM) => {
            let meta = fs::symlink_metadata(path)?;
            let mode = meta.permissions().mode() & 0o7777;
            fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o200))?;
            let removed = remove_attribute(path);
            fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
            removed
        }
        other => other,
    }
}

#[cfg(target_os = "macos")]
fn remove_attribute(path: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(io::Error::other)?;
    // SAFETY: both strings are NUL-terminated and outlive the call.
    let result = unsafe { libc::removexattr(name.as_ptr(), QUARANTINE.as_ptr(), libc::XATTR_NOFOLLOW) };
    if result == 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    if error.raw_os_error() == Some(libc::ENOATTR) {
        Ok(())
    } else {
        Err(error)
    }
}

#[cfg(not(target_os = "macos"))]
fn strip_one(_path: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn set_quarantine(path: &Path) {
        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        let value = b"0081;00000000;Test;";
        // SAFETY: the strings are NUL-terminated and the value is readable.
        let set = unsafe {
            libc::setxattr(name.as_ptr(), QUARANTINE.as_ptr(), value.as_ptr().cast(), value.len(), 0, 0)
        };
        assert_eq!(set, 0, "{}", io::Error::last_os_error());
    }

    fn has_quarantine(path: &Path) -> bool {
        let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // SAFETY: a null buffer of size 0 asks only for the length.
        unsafe { libc::getxattr(name.as_ptr(), QUARANTINE.as_ptr(), std::ptr::null_mut(), 0, 0, libc::XATTR_NOFOLLOW) >= 0 }
    }

    #[test]
    fn the_attribute_is_removed_from_every_entry_even_read_only_ones() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("tree");
        fs::create_dir_all(root.join("lib")).unwrap();
        let (file, plain) = (root.join("lib/a.node"), root.join("t3"));
        fs::write(&file, "a").unwrap();
        fs::write(&plain, "t3").unwrap();
        for path in [&root, &root.join("lib"), &file] {
            set_quarantine(path);
        }
        fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
        strip_quarantine(&root).unwrap();
        for path in [&root, &root.join("lib"), &file, &plain] {
            assert!(!has_quarantine(path), "{}", path.display());
        }
        assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o444);
    }
}
