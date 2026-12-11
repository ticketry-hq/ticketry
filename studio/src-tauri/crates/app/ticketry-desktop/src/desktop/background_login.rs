//! Per-user login registration for an installed macOS application.

use std::{fs, io, path::Path};

pub(crate) const HIDDEN_LOGIN_ARGUMENT: &str = "--ticketry-background-login";
const LABEL: &str = "com.ticketry.desktop.background-login";

#[cfg(target_os = "macos")]
pub(crate) fn reconcile(application: &tauri::AppHandle, enabled: bool) -> io::Result<()> {
    use super::global_mcp_registration::{DATA_DIRECTORY_OVERRIDES, installed_packaged_app};
    use tauri::Manager;

    if !registration_allowed(
        installed_packaged_app(),
        cfg!(debug_assertions),
        DATA_DIRECTORY_OVERRIDES.map(|name| std::env::var_os(name).is_some()),
    ) {
        return Ok(());
    }
    let executable = std::env::current_exe()?;
    let home = application.path().home_dir().map_err(io::Error::other)?;
    reconcile_at(&home.join("Library/LaunchAgents"), &executable, enabled)
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn reconcile(_: &tauri::AppHandle, _: bool) -> io::Result<()> {
    Ok(())
}

fn registration_allowed(packaged: bool, development: bool, overrides: [bool; 4]) -> bool {
    packaged && !development && !overrides.into_iter().any(|present| present)
}

fn reconcile_at(directory: &Path, executable: &Path, enabled: bool) -> io::Result<()> {
    let destination = directory.join(format!("{LABEL}.plist"));
    if !enabled {
        return match fs::remove_file(destination) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
        };
    }

    let executable = executable.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid installed application path",
        )
    })?;
    let executable = executable
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let contents = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\"><dict>\n\
         <key>Label</key><string>{LABEL}</string>\n\
         <key>ProgramArguments</key><array><string>{executable}</string>\n\
         <string>{HIDDEN_LOGIN_ARGUMENT}</string></array>\n\
         <key>RunAtLoad</key><true/>\n\
         <key>LimitLoadToSessionType</key><string>Aqua</string>\n\
         <key>AssociatedBundleIdentifiers</key><array><string>com.ticketry.desktop</string></array>\n\
         </dict></plist>\n"
    );
    if fs::read_to_string(&destination).is_ok_and(|current| current == contents) {
        return Ok(());
    }
    fs::create_dir_all(directory)?;
    let temporary = directory.join(format!(".{LABEL}.{}.tmp", uuid::Uuid::new_v4()));
    let write = (|| {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temporary)?;
        file.write_all(contents.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, &destination)
    })();
    if write.is_err() {
        let _ = fs::remove_file(temporary);
    }
    write
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_packaged_installs_without_an_override_can_register() {
        assert!(registration_allowed(true, false, [false; 4]));
        assert!(!registration_allowed(false, false, [false; 4]));
        assert!(!registration_allowed(true, true, [false; 4]));
        for index in 0..4 {
            let mut overrides = [false; 4];
            overrides[index] = true;
            assert!(!registration_allowed(true, false, overrides));
        }
    }

    #[test]
    fn the_login_item_starts_one_hidden_app_and_can_be_removed() {
        let directory = tempfile::tempdir().unwrap();
        let executable = Path::new("/Applications/Ticketry & Work.app/Contents/MacOS/ticketry");
        reconcile_at(directory.path(), executable, true).unwrap();
        let path = directory.path().join(format!("{LABEL}.plist"));
        let output = fs::read_to_string(&path).unwrap();
        assert!(output.contains("Ticketry &amp; Work.app"));
        assert!(output.contains(HIDDEN_LOGIN_ARGUMENT));
        assert!(output.contains("<key>RunAtLoad</key><true/>"));
        assert!(!output.contains("KeepAlive"));
        reconcile_at(directory.path(), executable, false).unwrap();
        reconcile_at(directory.path(), executable, false).unwrap();
        assert!(!path.exists());
    }
}
