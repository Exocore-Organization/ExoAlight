//! Android SDK and adb helpers ported from `tools/sdk.py`.
use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const DEFAULT_PACKAGE: &str = "org.exocore.exoalight";

pub fn package() -> String {
    env::var("EXOALIGN_PACKAGE").unwrap_or_else(|_| DEFAULT_PACKAGE.to_owned())
}

pub fn sdk_root() -> Option<PathBuf> {
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(path) = env::var_os(key).map(PathBuf::from).filter(|p| p.is_dir()) {
            return Some(path);
        }
    }
    for candidate in [
        PathBuf::from("Library/Android/sdk"),
        PathBuf::from("Android/Sdk"),
    ] {
        if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
            let path = home.join(candidate);
            if path.is_dir() {
                return Some(path);
            }
        }
    }
    None
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    env::var_os("PATH").and_then(|paths| {
        env::split_paths(&paths)
            .map(|p| p.join(name))
            .find(|p| p.is_file())
    })
}

pub fn adb_path() -> OsString {
    if let Some(path) = env::var_os("ADB") {
        return path;
    }
    if let Some(root) = sdk_root() {
        let adb = root.join("platform-tools/adb");
        if adb.is_file() {
            return adb.into_os_string();
        }
    }
    find_in_path("adb")
        .map(PathBuf::into_os_string)
        .unwrap_or_else(|| OsString::from("adb"))
}

pub fn serial() -> String {
    env::var("ANDROID_SERIAL").unwrap_or_else(|_| "emulator-5554".to_owned())
}

pub fn adb_command() -> Command {
    let mut command = Command::new(adb_path());
    command.arg("-s").arg(serial());
    command
}

fn output_text(output: Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn adb(args: &[impl AsRef<std::ffi::OsStr>], check: bool) -> Result<String, String> {
    let rendered = args
        .iter()
        .map(|a| a.as_ref().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    let output = adb_command()
        .args(args)
        .output()
        .map_err(|e| format!("cannot run adb: {e}"))?;
    if check && !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "adb {rendered} failed: {}",
            if stderr.trim().is_empty() {
                stdout.trim()
            } else {
                stderr.trim()
            }
        ));
    }
    Ok(output_text(output))
}

pub fn api_level() -> u32 {
    adb(&["shell", "getprop", "ro.build.version.sdk"], false)
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(0)
}

pub fn pull_app_file(remote: &str, local: &Path) -> Result<(), String> {
    let pull = || {
        adb_command()
            .args(["pull", remote])
            .arg(local)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    };
    if pull() {
        return Ok(());
    }
    if adb(&["shell", "getprop", "ro.debuggable"], false)
        .unwrap_or_default()
        .trim()
        == "1"
    {
        let _ = adb(&["root"], false);
        let _ = adb(&["wait-for-device"], false);
        if pull() {
            return Ok(());
        }
    }
    Err(format!("cannot read {remote} from the device: adb pull is refused and the device cannot run adb as root"))
}

#[cfg(test)]
mod tests {
    use super::DEFAULT_PACKAGE;

    #[test]
    fn defaults_to_exoalight_android_package() {
        assert_eq!(DEFAULT_PACKAGE, "org.exocore.exoalight");
    }
}
