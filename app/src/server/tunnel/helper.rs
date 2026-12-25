//! Resolve before switching the process to its empty working directory.
//! GUI launchers often omit the user's local bin directory from PATH.
use std::{
    env,
    path::{Path, PathBuf},
};

fn executable(p: &Path) -> bool {
    if !p.is_absolute() {
        return false;
    }
    let Ok(meta) = p.metadata() else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    meta.is_file()
}

#[cfg(target_os = "android")]
pub(crate) fn binary() -> Option<PathBuf> {
    let p = PathBuf::from(env::var_os("EXOALIGHT_NATIVE_LIB_DIR")?).join("libcloudflared.so");
    executable(&p).then_some(p)
}

#[cfg(not(target_os = "android"))]
pub(crate) fn binary() -> Option<PathBuf> {
    let name = if cfg!(windows) {
        "cloudflared.exe"
    } else {
        "cloudflared"
    };
    desktop_binary(
        name,
        env::current_exe().ok().map(|p| p.with_file_name(name)),
        PathBuf::from("/usr/lib/exoalight/cloudflared"),
        env::var_os("HOME").map(PathBuf::from),
        &env::var_os("PATH").unwrap_or_default(),
    )
}

#[cfg(not(target_os = "android"))]
fn desktop_binary(
    name: &str,
    beside: Option<PathBuf>,
    packaged: PathBuf,
    local: Option<PathBuf>,
    search: &std::ffi::OsStr,
) -> Option<PathBuf> {
    beside
        .into_iter()
        .chain([packaged])
        .chain(
            local
                .iter()
                .map(|h| h.join(".local/share/ExoAlight/bin").join(name)),
        )
        .chain(local.iter().map(|h| h.join(".local/bin").join(name)))
        .chain(
            env::split_paths(search)
                .filter(|d| d.is_absolute())
                .map(|d| d.join(name)),
        )
        .find(|p| executable(p))
}

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
pub(crate) use linux::install;

#[cfg(all(
    target_os = "linux",
    any(target_arch = "x86_64", target_arch = "aarch64")
))]
mod linux {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::{
        fs,
        io::{self, Seek},
        os::unix::fs::PermissionsExt,
        process::Command,
    };

    const VERSION: &str = include_str!("../../../../packaging/cloudflared.version");
    const CHECKSUMS: &str = include_str!("../../../../packaging/linux/cloudflared.sha256");

    fn checksum(asset: &str) -> Option<&'static str> {
        CHECKSUMS
            .lines()
            .filter_map(|line| line.split_once("  "))
            .find_map(|(digest, name)| (name == asset).then_some(digest))
    }

    fn publish(
        mut file: tempfile::NamedTempFile,
        dest: &Path,
        expected: &str,
    ) -> Result<(), String> {
        file.rewind().map_err(|e| e.to_string())?;
        let mut digest = Sha256::new();
        io::copy(&mut file, &mut digest).map_err(|e| e.to_string())?;
        if format!("{:x}", digest.finalize()) != expected {
            return Err("Cloudflared checksum mismatch. The download was discarded.".into());
        }
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))
            .map_err(|e| e.to_string())?;
        file.persist(dest).map_err(|e| e.error.to_string())?;
        Ok(())
    }

    // Explicit user action only. Save a private copy without sudo or PATH changes.
    pub(crate) fn install() -> Result<(), String> {
        let home = env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or("Home directory unavailable")?;
        let dir = home.join(".local/share/ExoAlight/bin");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let tmp = tempfile::NamedTempFile::new_in(&dir).map_err(|e| e.to_string())?;
        let asset = if cfg!(target_arch = "x86_64") {
            "cloudflared-linux-amd64"
        } else {
            "cloudflared-linux-arm64"
        };
        let hash = checksum(asset).ok_or("Missing cloudflared checksum")?;
        let url = format!(
            "https://github.com/cloudflare/cloudflared/releases/download/{}/{asset}",
            VERSION.trim()
        );
        let result = Command::new("curl")
            .args([
                "-q",
                "--fail",
                "--silent",
                "--location",
                "--proto",
                "=https",
                "--proto-redir",
                "=https",
                "--connect-timeout",
                "12",
                "--max-time",
                "120",
                "--max-filesize",
                "83886080",
            ])
            .arg(url)
            .stdout(tmp.as_file().try_clone().map_err(|e| e.to_string())?)
            .status()
            .map_err(|_| "Install curl to download cloudflared.")?;
        if !result.success() {
            return Err(
                "Could not download cloudflared from GitHub. Check your connection and retry."
                    .into(),
            );
        }
        publish(tmp, &dir.join("cloudflared"), hash)
    }

    #[test]
    fn desktop_launcher_without_path_finds_executable_in_user_bin() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join(".local/bin/cloudflared");
        let adjacent = home.path().join("cloudflared");
        let find = || {
            desktop_binary(
                "cloudflared",
                Some(adjacent.clone()),
                home.path().join("missing"),
                Some(home.path().to_owned()),
                std::ffi::OsStr::new(""),
            )
        };
        fs::create_dir_all(bin.parent().unwrap()).unwrap();
        fs::write(&adjacent, b"not executable").unwrap();
        assert_eq!(find(), None);
        fs::write(&bin, b"test").unwrap();
        fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(find(), Some(bin));
        fs::set_permissions(&adjacent, fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(find(), Some(adjacent));
    }

    #[test]
    fn only_verified_downloads_become_executable() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("cloudflared");
        fs::write(&dest, b"previous").unwrap();
        assert!(!executable(&dest));
        let sample = || {
            let mut t = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
            t.write_all(b"sample").unwrap();
            t
        };
        assert!(publish(
            sample(),
            &dest,
            checksum("cloudflared-linux-amd64").unwrap()
        )
        .is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"previous");
        publish(sample(), &dest, &format!("{:x}", Sha256::digest(b"sample"))).unwrap();
        assert!(executable(&dest));
        assert!(!executable(Path::new("cloudflared")));
    }
}
