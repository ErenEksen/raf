use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

const PLUGIN_PATH: &str = "GST_PLUGIN_SYSTEM_PATH_1_0";
const SYSTEM_PLUGINS: &str = "/run/current-system/sw/lib/gstreamer-1.0";

fn profile_plugins(home: Option<&Path>, user: Option<&OsStr>) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if let Some(home) = home {
        found.push(home.join(".nix-profile/lib/gstreamer-1.0"));
    }
    if let Some(user) = user {
        found.push(
            Path::new("/etc/profiles/per-user")
                .join(user)
                .join("lib/gstreamer-1.0"),
        );
    }
    found.push(PathBuf::from(SYSTEM_PLUGINS));
    found
}

pub fn widened(
    current: Option<&OsStr>,
    extra: &[PathBuf],
    exists: impl Fn(&Path) -> bool,
) -> Option<OsString> {
    let current = current.filter(|value| !value.is_empty())?;
    let mut paths: Vec<PathBuf> = std::env::split_paths(current).collect();
    let before = paths.len();
    for path in extra {
        if exists(path) && !paths.contains(path) {
            paths.push(path.clone());
        }
    }
    if paths.len() == before {
        return None;
    }
    std::env::join_paths(paths).ok()
}

pub fn find_installed_plugins() {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let user = std::env::var_os("USER");
    let extra = profile_plugins(home.as_deref(), user.as_deref());
    let current = std::env::var_os(PLUGIN_PATH);
    if let Some(value) = widened(current.as_deref(), &extra, Path::is_dir) {
        unsafe { std::env::set_var(PLUGIN_PATH, value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugins_installed_by_the_user_are_added_only_to_a_path_already_set() {
        let extra = profile_plugins(Some(Path::new("/home/u")), Some(OsStr::new("u")));
        assert_eq!(widened(None, &extra, |_| true), None);
        assert_eq!(widened(Some(OsStr::new("")), &extra, |_| true), None);
        let wrapped = OsStr::new("/nix/store/good/lib/gstreamer-1.0");
        let wider = widened(Some(wrapped), &extra, |path| {
            path.starts_with("/etc") || path.starts_with("/run")
        })
        .unwrap();
        assert_eq!(
            wider,
            OsString::from(
                "/nix/store/good/lib/gstreamer-1.0:/etc/profiles/per-user/u/lib/gstreamer-1.0:/run/current-system/sw/lib/gstreamer-1.0"
            )
        );
        assert_eq!(widened(Some(&wider), &extra, |_| false), None);
        assert_eq!(
            widened(Some(&wider), &extra, |path| !path.starts_with("/home")),
            None
        );
    }
}
