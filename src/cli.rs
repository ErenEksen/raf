use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::config::check::{self, has_errors};
use crate::config::{self, edit, template};

const USAGE: &str = "\
Usage:
  raf config check [FILE]       check the config file and list what is wrong
  raf config get KEY            print the value of a setting
  raf config set KEY VALUE      change a setting, keeping comments and layout
  raf config template           print a commented config with every default";

pub const SUCCESS: u8 = 0;
pub const FAILURE: u8 = 1;
pub const USAGE_ERROR: u8 = 2;

fn read(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(format!("cannot read {}: {error}", path.display())),
    }
}

pub fn is_managed(path: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|target| target.starts_with("/nix/store"))
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    let problem = |error: std::io::Error| format!("cannot write {}: {error}", path.display());
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory).map_err(problem)?;
    }
    let mut draft = path.as_os_str().to_os_string();
    draft.push(".new");
    let draft = PathBuf::from(draft);
    std::fs::write(&draft, text).map_err(problem)?;
    std::fs::rename(&draft, path).map_err(problem)
}

const RESTART_NOTE: &str =
    "note: service.renderer is read when the service starts; restart it with: raf --quit";

pub fn check_report(shown_path: &str, text: &str) -> (String, bool) {
    let checked = check::check(text);
    let mut lines: Vec<String> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| format!("{shown_path}: {diagnostic}"))
        .collect();
    if lines.is_empty() {
        lines.push(format!("{shown_path}: ok"));
    }
    if checked.values.contains_key("service.renderer") {
        lines.push(format!("{shown_path}: {RESTART_NOTE}"));
    }
    (lines.join("\n"), !has_errors(&checked.diagnostics))
}

fn check_file(path: &Path) -> Result<u8, String> {
    if !path.exists() {
        println!(
            "{}: no config file; the defaults are in use",
            path.display()
        );
        return Ok(SUCCESS);
    }
    let (report, passed) = check_report(&path.display().to_string(), &read(path)?);
    println!("{report}");
    Ok(if passed { SUCCESS } else { FAILURE })
}

fn set(path: &Path, key: &str, input: &str) -> Result<u8, String> {
    if is_managed(path) {
        return Err(format!(
            "{} is managed by Nix; change programs.raf.settings instead",
            path.display()
        ));
    }
    let edited = edit::set(&read(path)?, key, input)?;
    write(path, &edited.text)?;
    if let Some(note) = edited.note {
        eprintln!("raf: {note}");
    }
    println!("{key} = {}", edit::get(&edited.text, key)?);
    Ok(SUCCESS)
}

fn text(argument: &OsString) -> Result<&str, String> {
    argument
        .to_str()
        .ok_or_else(|| "arguments must be valid UTF-8".to_string())
}

fn dispatch(arguments: &[OsString]) -> Result<u8, String> {
    let words: Vec<&str> = arguments.iter().map(text).collect::<Result<_, _>>()?;
    let path = config::config_file();
    match words.as_slice() {
        ["check"] => check_file(&path),
        ["check", file] => check_file(Path::new(file)),
        ["get", key] => {
            println!("{}", edit::get(&read(&path)?, key)?);
            Ok(SUCCESS)
        }
        ["set", key, value @ ..] => set(&path, key, &value.join(" ")),
        ["template"] => {
            print!("{}", template::template());
            Ok(SUCCESS)
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(USAGE_ERROR)
        }
    }
}

pub fn run(arguments: &[OsString]) -> u8 {
    dispatch(arguments).unwrap_or_else(|problem| {
        eprintln!("raf: {problem}");
        FAILURE
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_report_lists_each_problem_with_the_path() {
        let (report, passed) =
            check_report("config.toml", "[view]\nzoom = 1\ndefault = \"tree\"\n");
        assert_eq!(
            report,
            "config.toml: line 2: warning: unknown key view.zoom\nconfig.toml: line 3: error: view.default = \"tree\" is not one of \"list\" or \"grid\""
        );
        assert!(!passed);
    }

    #[test]
    fn setting_the_renderer_adds_a_restart_note() {
        let (report, passed) = check_report("c", "[service]\nrenderer = \"gl\"\n");
        assert_eq!(
            report,
            "c: ok\nc: note: service.renderer is read when the service starts; restart it with: raf --quit"
        );
        assert!(passed);
        let (report, passed) = check_report("c", "[service]\nrenderer = \"metal\"\n");
        assert_eq!(
            report,
            "c: line 2: error: service.renderer = \"metal\" is not one of \"cairo\", \"gl\", \"vulkan\" or \"auto\""
        );
        assert!(!passed);
    }

    #[test]
    fn warnings_alone_still_pass() {
        let (report, passed) = check_report("c", "[view]\nlist_icon_size = 1\n");
        assert!(report.contains("warning"));
        assert!(passed);
        assert_eq!(check_report("c", ""), ("c: ok".to_string(), true));
    }

    #[test]
    fn set_writes_the_file_and_creates_its_folder() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("raf").join("config.toml");
        assert_eq!(set(&path, "view.default", "grid"), Ok(SUCCESS));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[view]\ndefault = \"grid\"\n"
        );
        assert_eq!(set(&path, "view.default", "list"), Ok(SUCCESS));
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[view]\ndefault = \"list\"\n"
        );
        assert!(set(&path, "view.default", "tree").is_err());
        assert!(!path.with_extension("toml.new").exists());
    }

    #[test]
    fn ordinary_files_are_not_managed() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.toml");
        assert!(!is_managed(&path));
        std::fs::write(&path, "").unwrap();
        assert!(!is_managed(&path));
    }

    #[test]
    fn unknown_commands_print_the_usage() {
        assert_eq!(run(&[OsString::from("frobnicate")]), USAGE_ERROR);
        assert_eq!(run(&[]), USAGE_ERROR);
    }
}
