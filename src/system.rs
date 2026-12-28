//! Differences between Linux and Windows: finding the conversion tools,
//! starting and stopping them, and opening folders.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(unix)]
pub const INSTALL_HINT: &str = "sudo pacman -S --needed ffmpeg imagemagick libreoffice img2pdf";
#[cfg(windows)]
pub const INSTALL_HINT: &str = "winget install Gyan.FFmpeg\n  \
     winget install ImageMagick.ImageMagick\n  \
     winget install TheDocumentFoundation.LibreOffice";

fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

#[cfg(unix)]
pub fn which(name: &str) -> Option<PathBuf> {
    find_in_path(name)
}

/// Looks next to the program, then in PATH, then where the installers put
/// the tools: several of them do not add themselves to PATH.
#[cfg(windows)]
pub fn which(name: &str) -> Option<PathBuf> {
    // soffice.com is the console version, which reports errors.
    let files: &[&str] = match name {
        "soffice" => &["soffice.com"],
        "gs" => &["gswin64c.exe", "gswin32c.exe", "gs.exe"],
        _ => &[],
    };
    let default = [format!("{name}.exe")];
    let files: Vec<&str> = if files.is_empty() {
        default.iter().map(String::as_str).collect()
    } else {
        files.to_vec()
    };

    let bundled = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    files
        .iter()
        .find_map(|file| {
            bundled
                .as_ref()
                .map(|dir| dir.join(file))
                .filter(|candidate| candidate.is_file())
                .or_else(|| find_in_path(file))
        })
        .or_else(|| find_installed(name, &files))
}

#[cfg(windows)]
fn find_installed(name: &str, files: &[&str]) -> Option<PathBuf> {
    let mut dirs = Vec::new();
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Some(root) = std::env::var_os(variable).map(PathBuf::from) else {
            continue;
        };
        match name {
            "soffice" => dirs.push(root.join("LibreOffice").join("program")),
            "magick" => dirs.extend(subfolders(&root, "ImageMagick-")),
            "gs" => dirs.extend(
                subfolders(&root.join("gs"), "gs")
                    .into_iter()
                    .map(|dir| dir.join("bin")),
            ),
            _ => {}
        }
    }
    // Where winget links portable packages such as ffmpeg. A program started
    // before the first such install does not have it in PATH yet.
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        dirs.push(PathBuf::from(local).join(r"Microsoft\WinGet\Links"));
    }
    dirs.iter()
        .flat_map(|dir| files.iter().map(move |file| dir.join(file)))
        .find(|candidate| candidate.is_file())
}

/// Folders in `root` whose name starts with `prefix`, highest name first.
#[cfg(windows)]
fn subfolders(root: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with(prefix))
        .map(|entry| entry.path())
        .collect();
    found.sort();
    found.reverse();
    found
}

/// A command without input, and without a console window of its own on Windows.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    #[cfg(unix)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    let mut command = {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let program = program.as_ref();
        let resolved = program
            .to_str()
            .filter(|name| !name.contains(['\\', '/', ':', '.']))
            .and_then(which)
            .unwrap_or_else(|| PathBuf::from(program));
        let mut command = Command::new(resolved);
        command.creation_flags(CREATE_NO_WINDOW);
        command
    };
    // Ghostscript and ffmpeg read the terminal's input and can wait on it.
    command.stdin(Stdio::null());
    command
}

/// Child processes and everything they started. `soffice` is a wrapper
/// script whose real worker is a grandchild, so killing the child alone
/// leaves LibreOffice running and holding the output pipes open.
#[cfg(unix)]
fn descendants(root: u32) -> Vec<u32> {
    let mut parents = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            // The command name is in parentheses and may contain spaces.
            let ppid = stat
                .rsplit_once(')')
                .and_then(|(_, rest)| rest.split_whitespace().nth(1))
                .and_then(|value| value.parse::<u32>().ok());
            if let Some(ppid) = ppid {
                parents.push((pid, ppid));
            }
        }
    }
    let mut found = Vec::new();
    let mut queue = vec![root];
    while let Some(parent) = queue.pop() {
        for (pid, ppid) in &parents {
            if *ppid == parent && !found.contains(pid) {
                found.push(*pid);
                queue.push(*pid);
            }
        }
    }
    found
}

pub fn kill_tree(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let pids = descendants(child.id());
        if !pids.is_empty() {
            let _ = command("kill")
                .arg("-KILL")
                .args(pids.iter().map(u32::to_string))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    #[cfg(windows)]
    {
        let _ = command("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn open_folder(folder: &Path) -> std::io::Result<std::process::Child> {
    let opener = if cfg!(windows) {
        "explorer"
    } else {
        "xdg-open"
    };
    command(opener).arg(folder).spawn()
}

pub fn path_to_file_uri(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = if cfg!(windows) {
        let text = text.replace('\\', "/");
        match text.strip_prefix("//") {
            Some(share) => share.to_string(),
            None => format!("/{text}"),
        }
    } else {
        text.into_owned()
    };
    let mut uri = String::from("file://");
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || "/-._~".contains(ch) || (cfg!(windows) && ch == ':') {
            uri.push(ch);
        } else {
            let mut buffer = [0u8; 4];
            for byte in ch.encode_utf8(&mut buffer).as_bytes() {
                uri.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    uri
}

/// The path in a decoded `file://` URL, without the scheme.
pub fn path_from_file_url(rest: &str) -> PathBuf {
    if cfg!(windows) {
        match rest.strip_prefix('/') {
            Some(local) => PathBuf::from(local.replace('/', "\\")),
            None => PathBuf::from(format!(r"\\{}", rest.replace('/', "\\"))),
        }
    } else {
        PathBuf::from(rest)
    }
}

/// Whether two names point at the same file. Windows ignores case.
pub fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn file_uris_escape_spaces() {
        assert_eq!(path_to_file_uri(Path::new("/tmp/a b")), "file:///tmp/a%20b");
    }

    #[cfg(windows)]
    #[test]
    fn file_uris_use_forward_slashes() {
        assert_eq!(
            path_to_file_uri(Path::new(r"C:\Users\a b")),
            "file:///C:/Users/a%20b"
        );
        assert_eq!(
            path_to_file_uri(Path::new(r"\\server\share\x")),
            "file://server/share/x"
        );
        assert_eq!(
            path_from_file_url("/C:/Users/a b"),
            PathBuf::from(r"C:\Users\a b")
        );
        assert_eq!(
            path_from_file_url("server/share/x"),
            PathBuf::from(r"\\server\share\x")
        );
    }

    #[cfg(windows)]
    #[test]
    fn output_names_ignore_case() {
        assert!(same_path(Path::new(r"C:\A.webm"), Path::new(r"c:\a.WEBM")));
    }

    #[cfg(windows)]
    #[test]
    fn finds_programs_without_the_exe_suffix() {
        assert!(which("taskkill").is_some());
        assert!(which("no-such-tool-here").is_none());
    }
}
