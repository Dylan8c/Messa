use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[cfg(target_os = "macos")]
use tauri::{AppHandle, Manager};

use super::{ENTRY_ID, MARKER};

#[derive(Clone, Copy)]
enum Format {
    LaunchAgent,
}

pub(super) struct Entry {
    path: PathBuf,
    executable: PathBuf,
    format: Format,
}

impl Entry {
    #[cfg(target_os = "macos")]
    pub(super) fn current(app: &AppHandle) -> io::Result<Self> {
        let home = app.path().home_dir().map_err(io::Error::other)?;
        let executable = std::env::current_exe()?;
        // Do not register a copy running from a mounted installer image.
        if executable.starts_with("/Volumes")
            || executable.to_string_lossy().contains("/AppTranslocation/")
            || !executable.to_string_lossy().contains(".app/")
        {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "install the app before enabling login startup",
            ));
        }
        Ok(Self {
            path: home
                .join("Library/LaunchAgents")
                .join(format!("{ENTRY_ID}.plist")),
            executable,
            format: Format::LaunchAgent,
        })
    }

    fn content(&self) -> io::Result<Vec<u8>> {
        let executable = self
            .executable
            .to_str()
            .ok_or_else(|| io::Error::other("non-UTF-8 executable"))?;
        match self.format {
            Format::LaunchAgent => {
                let mut dict = plist::Dictionary::new();
                dict.insert("Label".into(), ENTRY_ID.into());
                dict.insert("RunAtLoad".into(), true.into());
                dict.insert(
                    "ProgramArguments".into(),
                    plist::Value::Array(vec![executable.into(), MARKER.into()]),
                );
                let mut bytes = Vec::new();
                plist::Value::Dictionary(dict)
                    .to_writer_xml(&mut bytes)
                    .map_err(io::Error::other)?;
                Ok(bytes)
            }
        }
    }

    pub(super) fn enabled(&self) -> io::Result<bool> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e),
        };
        let registered = match self.format {
            Format::LaunchAgent => {
                let value =
                    plist::Value::from_reader_xml(bytes.as_slice()).map_err(io::Error::other)?;
                let dict = value
                    .as_dictionary()
                    .ok_or_else(|| io::Error::other("invalid login entry"))?;
                dict.get("RunAtLoad").and_then(plist::Value::as_boolean) == Some(true)
                    && dict.get("Disabled").and_then(plist::Value::as_boolean) != Some(true)
                    && dict.get("Label").and_then(plist::Value::as_string) == Some(ENTRY_ID)
                    && dict
                        .get("ProgramArguments")
                        .and_then(plist::Value::as_array)
                        .is_some_and(|args| {
                            args.len() == 2
                                && args[0].as_string() == self.executable.to_str()
                                && args[1].as_string() == Some(MARKER)
                        })
            }
        };
        #[cfg(target_os = "macos")]
        if registered && matches!(self.format, Format::LaunchAgent) {
            return Ok(!launch_agent_disabled()?);
        }
        Ok(registered)
    }

    pub(super) fn set(&self, enabled: bool) -> io::Result<()> {
        if enabled {
            atomic_write(&self.path, &self.content()?)?;
            #[cfg(target_os = "macos")]
            if matches!(self.format, Format::LaunchAgent) {
                let output = std::process::Command::new("/bin/launchctl")
                    .args(["enable", &format!("{}/{ENTRY_ID}", gui_domain()?)])
                    .output()?;
                if !output.status.success() {
                    return Err(io::Error::other("cannot enable login agent"));
                }
            }
            Ok(())
        } else {
            match fs::remove_file(&self.path) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                result => result,
            }
        }
    }
}

#[cfg(target_os = "macos")]
fn gui_domain() -> io::Result<String> {
    let output = std::process::Command::new("/usr/bin/id")
        .arg("-u")
        .output()?;
    let uid = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    let uid = uid.trim();
    if !output.status.success() || uid.is_empty() || !uid.bytes().all(|b| b.is_ascii_digit()) {
        return Err(io::Error::other("cannot resolve current user"));
    }
    Ok(format!("gui/{uid}"))
}

#[cfg(target_os = "macos")]
fn launch_agent_disabled() -> io::Result<bool> {
    let output = std::process::Command::new("/bin/launchctl")
        .args(["print-disabled", &gui_domain()?])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("cannot read login agent status"));
    }
    let text = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    Ok(text.lines().any(|line| {
        line.trim()
            .strip_prefix(&format!("\"{}\" =>", ENTRY_ID))
            .is_some_and(|value| value.trim() == "true")
    }))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| io::Error::other("missing entry directory"))?;
    fs::create_dir_all(directory)?;
    let temporary = directory.join(format!(".messa-autostart-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    let _ = fs::remove_file(temporary);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_entries_roundtrip_paths_and_disable_idempotently_without_touching_the_os() {
        let temp = tempfile::tempdir().unwrap();
        let entry = Entry {
            path: temp.path().join("nested/startup"),
            executable: PathBuf::from("/应用/Mail X & \"资料\"/messa"),
            format: Format::LaunchAgent,
        };
        assert!(!entry.enabled().unwrap());
        // Test file registration directly: never call launchctl or register
        // an actual login item on the developer's machine.
        let bytes = entry.content().unwrap();
        atomic_write(&entry.path, &bytes).unwrap();
        let value = plist::Value::from_reader_xml(bytes.as_slice()).unwrap();
        assert_eq!(
            value.as_dictionary().unwrap()["ProgramArguments"]
                .as_array()
                .unwrap()[0]
                .as_string(),
            entry.executable.to_str()
        );
        entry.set(false).unwrap();
        entry.set(false).unwrap();
        assert!(!entry.enabled().unwrap());
        assert_eq!(
            fs::read_dir(entry.path.parent().unwrap()).unwrap().count(),
            0
        );
    }
}
