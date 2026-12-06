use std::path::{Path, PathBuf};

const MARKER: &str = "portable.txt";
const LOCAL_DIR: &str = "data";

pub fn settings_dir(exe_dir: &Path, home: Option<PathBuf>) -> PathBuf {
    if exe_dir.join(MARKER).is_file() {
        return exe_dir.join(LOCAL_DIR);
    }
    match home {
        Some(home) => home.join(".opendo"),
        None => exe_dir.join(LOCAL_DIR),
    }
}

pub fn current_settings_dir() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_default();
    settings_dir(&exe_dir, std::env::var_os("HOME").map(PathBuf::from))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("opendo-portable-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn marker_keeps_settings_beside_binary() {
        let exe = temp("on");
        std::fs::write(exe.join(MARKER), "").unwrap();
        let got = settings_dir(&exe, Some(PathBuf::from("/home/u")));
        assert_eq!(got, exe.join(LOCAL_DIR));
    }

    #[test]
    fn without_marker_uses_home() {
        let exe = temp("off");
        let got = settings_dir(&exe, Some(PathBuf::from("/home/u")));
        assert_eq!(got, PathBuf::from("/home/u/.opendo"));
    }

    #[test]
    fn without_marker_or_home_falls_back_beside_binary() {
        let exe = temp("nohome");
        assert_eq!(settings_dir(&exe, None), exe.join(LOCAL_DIR));
    }
}
