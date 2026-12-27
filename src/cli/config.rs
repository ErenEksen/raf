use std::ffi::OsString;
use std::path::Path;

use super::palette;
use super::{FAILURE, SUCCESS, USAGE_ERROR, text};
use crate::config::check::{self, has_errors};
use crate::config::icon_themes;
use crate::config::palettes::{self, Palettes};
use crate::config::settings::Value;
use crate::config::store::{self, read};
use crate::config::{self, edit, template};
use crate::ui::desktop::with_desktop_colours;

const USAGE: &str = "\
Usage:
  raf config check [FILE]       check the config file and list what is wrong
  raf config get KEY            print the value of a setting
  raf config set KEY VALUE      change a setting, keeping comments and layout
  raf config unset KEY          remove a setting so its default applies
  raf config template           print a commented config with every default";

const RESTART_NOTE: &str =
    "note: service.renderer is read when the service starts; restart it with: raf quit";

pub fn check_report(shown_path: &str, text: &str, palettes: &Palettes) -> (String, bool) {
    let checked = check::check_with_palettes(text, &palettes.names());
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

fn check_file(path: &Path, with_palettes: bool) -> Result<u8, String> {
    let directory = palettes::directory();
    let palettes = Palettes::load(&directory);
    let (mut lines, mut passed) = if path.exists() {
        let (report, passed) = check_report(&path.display().to_string(), &read(path)?, &palettes);
        (vec![report], passed)
    } else {
        (
            vec![format!(
                "{}: no config file; the defaults are in use",
                path.display()
            )],
            true,
        )
    };
    if with_palettes {
        let (report, clean) = palette::folder_report(&directory);
        lines.extend(report);
        passed &= clean;
    }
    println!("{}", lines.join("\n"));
    Ok(if passed { SUCCESS } else { FAILURE })
}

fn set(path: &Path, key: &str, input: &str) -> Result<u8, String> {
    let written = store::set(path, key, input)?;
    if let Some(note) = written.note {
        eprintln!("raf: {note}");
    }
    if key == "theme.palette" {
        let palettes = Palettes::load(&palettes::directory());
        let chosen = edit::get(&written.text, key)?;
        let decoded = match check::check(&written.text).values.get(key) {
            Some(Value::Text(name)) => name.clone(),
            _ => String::new(),
        };
        if !palettes.names().contains(&decoded) {
            eprintln!("raf: there is no palette {chosen} yet; graphite is used until there is");
        }
    }
    if key == "theme.icon_theme" {
        let decoded = match check::check(&written.text).values.get(key) {
            Some(Value::Text(name)) => name.clone(),
            _ => String::new(),
        };
        let installed = icon_themes::installed();
        if decoded != icon_themes::SYSTEM && installed.iter().all(|theme| theme.id != decoded) {
            let names: Vec<&str> = installed.iter().map(|theme| theme.id.as_str()).collect();
            eprintln!(
                "raf: there is no icon theme {} installed; the system one is used until there is. Installed: {}",
                edit::get(&written.text, key)?,
                names.join(", ")
            );
        }
    }
    println!("{key} = {}", edit::get(&written.text, key)?);
    Ok(SUCCESS)
}

fn dispatch(arguments: &[OsString]) -> Result<u8, String> {
    let words: Vec<&str> = arguments.iter().map(text).collect::<Result<_, _>>()?;
    let path = config::config_file();
    match words.as_slice() {
        ["check"] => check_file(&path, true),
        ["check", file] => check_file(Path::new(file), false),
        ["get", key] => {
            let text = read(&path)?;
            let palettes = Palettes::load(&palettes::directory());
            let palettes = if shows_desktop_colours(&text, key, &palettes) {
                with_desktop_colours(&palettes)
            } else {
                palettes
            };
            let shown = match effective_colour(&text, key, &palettes) {
                Some(colour) => colour,
                None => edit::get(&text, key)?,
            };
            println!("{shown}");
            Ok(SUCCESS)
        }
        ["set", key, value @ ..] => set(&path, key, &value.join(" ")),
        ["unset", key] => {
            store::unset(&path, key)?;
            println!("{key} = {}", edit::get(&read(&path)?, key)?);
            Ok(SUCCESS)
        }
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

fn shows_desktop_colours(text: &str, key: &str, palettes: &Palettes) -> bool {
    let is_colour = ["theme.light.", "theme.dark."]
        .iter()
        .any(|prefix| key.starts_with(prefix));
    is_colour && {
        let (config, _) = config::Config::read_with(text, palettes);
        palettes.chosen(&config.theme.palette).is_system()
    }
}

fn effective_colour(text: &str, key: &str, palettes: &Palettes) -> Option<String> {
    let rest = key.strip_prefix("theme.")?;
    let (dark, token) = match rest.split_once('.')? {
        ("light", token) => (false, token),
        ("dark", token) => (true, token),
        _ => return None,
    };
    let (config, _) = config::Config::read_with(text, palettes);
    let colours = if dark {
        &config.theme.dark
    } else {
        &config.theme.light
    };
    colours
        .colours
        .iter()
        .find(|(name, _)| *name == token)
        .map(|(_, colour)| Value::Text(colour.clone()).shown())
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
    fn colours_show_what_is_used_not_the_registry_default() {
        let palettes = Palettes::built_in();
        let nord = palettes.chosen("nord").colour(true, "ground").to_string();
        assert_ne!(nord, palettes.chosen("graphite").colour(true, "ground"));
        let text = "[theme]\npalette = \"nord\"\naccent = \"#112233\"\n[theme.light]\nground = \"#fefefe\"\n";
        assert_eq!(
            effective_colour(text, "theme.dark.ground", &palettes),
            Some(format!("\"{nord}\""))
        );
        assert_eq!(
            effective_colour(text, "theme.light.ground", &palettes).as_deref(),
            Some("\"#fefefe\"")
        );
        assert_eq!(
            effective_colour(text, "theme.dark.accent", &palettes).as_deref(),
            Some("\"#112233\"")
        );
        assert_eq!(effective_colour(text, "theme.accent", &palettes), None);
        assert!(!shows_desktop_colours(text, "theme.dark.ground", &palettes));
        assert!(shows_desktop_colours("", "theme.dark.ground", &palettes));
        assert!(!shows_desktop_colours("", "theme.accent", &palettes));
        assert!(!shows_desktop_colours("", "sort.by", &palettes));
        assert_eq!(effective_colour(text, "theme.dark.nope", &palettes), None);
        assert_eq!(effective_colour(text, "view.default", &palettes), None);
    }

    #[test]
    fn check_report_lists_each_problem_with_the_path() {
        let (report, passed) = check_report(
            "config.toml",
            "[view]\nzoom = 1\ndefault = \"tree\"\n",
            &Palettes::built_in(),
        );
        assert_eq!(
            report,
            "config.toml: line 2: warning: unknown key view.zoom\nconfig.toml: line 3: error: view.default = \"tree\" is not one of \"list\" or \"grid\""
        );
        assert!(!passed);
    }

    #[test]
    fn setting_the_renderer_adds_a_restart_note() {
        let (report, passed) =
            check_report("c", "[service]\nrenderer = \"gl\"\n", &Palettes::built_in());
        assert_eq!(
            report,
            "c: ok\nc: note: service.renderer is read when the service starts; restart it with: raf quit"
        );
        assert!(passed);
        let (report, passed) = check_report(
            "c",
            "[service]\nrenderer = \"metal\"\n",
            &Palettes::built_in(),
        );
        assert_eq!(
            report,
            "c: line 2: error: service.renderer = \"metal\" is not one of \"cairo\", \"gl\", \"vulkan\" or \"auto\""
        );
        assert!(!passed);
    }

    #[test]
    fn warnings_alone_still_pass() {
        let (report, passed) =
            check_report("c", "[view]\nlist_icon_size = 1\n", &Palettes::built_in());
        assert!(report.contains("warning"));
        assert!(passed);
        assert_eq!(
            check_report("c", "", &Palettes::built_in()),
            ("c: ok".to_string(), true)
        );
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
    fn unknown_commands_print_the_usage() {
        assert_eq!(run(&[OsString::from("frobnicate")]), USAGE_ERROR);
        assert_eq!(run(&[]), USAGE_ERROR);
    }
}
