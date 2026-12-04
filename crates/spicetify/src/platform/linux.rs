use std::path::{Path, PathBuf};

use regex::Regex;

fn is_spotify_dir(path: &Path) -> bool {
    path.join("spotify").is_file()
}

pub(crate) fn spicetify_dir() -> PathBuf {
    super::base_dirs().config_dir().join("spicetify")
}

pub(crate) const fn spotify_binary_name() -> &'static str {
    "spotify"
}

pub(crate) fn spotify_data_dir() -> PathBuf {
    let candidates = [
        "/opt/spotify/",
        "/opt/spotify/spotify-client/",
        "/usr/share/spotify/",
        "/usr/share/spotify-client/",
        "/usr/libexec/spotify/",
        "/var/lib/flatpak/app/com.spotify.Client/x86_64/stable/active/files/extra/share/spotify/",
    ];

    for &candidate in &candidates {
        let path = Path::new(candidate);
        if is_spotify_dir(path) {
            return path.to_path_buf();
        }
    }

    let home = super::base_dirs().home_dir().to_path_buf();
    let path = home.join(
        ".local/share/flatpak/app/com.spotify.Client/x86_64/stable/active/files/extra/share/\
         spotify/",
    );
    if is_spotify_dir(&path) {
        return path;
    }
    let path = home.join(".local/share/spotify-launcher/install/usr/share/spotify/");
    if is_spotify_dir(&path) {
        return path;
    }

    PathBuf::from("/opt/spotify")
}

pub(crate) fn spotify_exec() -> PathBuf {
    spotify_data_dir().join(spotify_binary_name())
}

pub(crate) fn offline_bnk_dir() -> PathBuf {
    let home = super::base_dirs().home_dir().to_path_buf();

    let snap_home = home.join("snap/spotify/common");
    let home = if snap_home.is_dir() { snap_home } else { home };

    let flatpak_home = home.join(".var/app/com.spotify.Client");
    if flatpak_home.is_dir() {
        return flatpak_home.join("cache/spotify");
    }

    super::base_dirs().cache_dir().join("spotify")
}

pub(crate) fn portable_spicetify_dir() -> Option<PathBuf> {
    None
}

pub(crate) fn register_url_scheme() -> crate::error::Result<()> {
    use std::io::Write;

    let Some(base_dirs) = directories::BaseDirs::new() else {
        return Err(anyhow::anyhow!("could not determine home directory"));
    };
    let applications = base_dirs.home_dir().join(".local/share/applications");
    std::fs::create_dir_all(&applications)?;
    let desktop = applications.join("spicetify-protocol.desktop");
    let exe = std::env::current_exe()?;
    let contents = format!(
        "[Desktop Entry]\nName=Spicetify\nExec=\"{}\" link \
         \"%u\"\nType=Application\nNoDisplay=true\nMimeType=x-scheme-handler/spicetify;\n",
        exe.display()
    );
    let mut file = std::fs::File::create(&desktop)?;
    file.write_all(contents.as_bytes())?;

    if let Err(error) = std::process::Command::new("xdg-mime")
        .args(["default", "spicetify-protocol.desktop", "x-scheme-handler/spicetify"])
        .status()
    {
        tracing::warn!(%error, "failed to register spicetify:// with xdg-mime");
    }
    Ok(())
}

pub(crate) fn unregister_url_scheme() {
    let Some(base_dirs) = directories::BaseDirs::new() else {
        return;
    };
    let path = base_dirs.home_dir().join(".local/share/applications/spicetify-protocol.desktop");
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(error = %error, path = %path.display(), "failed to remove URL scheme");
        }
    }
}

pub(super) fn detect_version(exec_path: &Path) -> crate::error::Result<String> {
    if let Ok(output) = super::command(exec_path).arg("--version").output() {
        let stdout = String::from_utf8_lossy(&output.stdout);
        if let Some(version) = super::VERSION_RE
            .captures(&stdout)
            .and_then(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        {
            return Ok(version);
        }
    }

    let version_re = Regex::new(r"^Version:\s*(\S+)").expect("valid regex");
    if let Ok(output) = super::command("dpkg").args(["-s", "spotify-client"]).output() {
        let text = String::from_utf8_lossy(&output.stdout);
        if let Some(version) = version_re
            .captures(&text)
            .and_then(|captures| captures.get(1).map(|value| value.as_str().to_string()))
        {
            return Ok(version);
        }
    }

    if let Ok(output) =
        super::command("rpm").args(["-q", "--queryformat", "%{VERSION}", "spotify-client"]).output()
    {
        let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if !version.is_empty() {
            return Ok(version);
        }
    }

    Err(anyhow::anyhow!("unable to detect Spotify version on Linux"))
}
