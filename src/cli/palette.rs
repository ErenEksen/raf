use std::ffi::OsString;
use std::path::Path;

use super::{FAILURE, SUCCESS, USAGE_ERROR, text};
use crate::config::check::has_errors;
use crate::config::palettes::{self, Origin, Palettes};
use crate::config::store::read;
use crate::config::{self, Config};
use crate::ui::desktop::with_desktop_colours;

const USAGE: &str = "\
Usage:
  raf palette list              list the built-in palettes and your own
  raf palette template [NAME]   print a palette to start your own from
  raf palette check [FILE]      check your palette files and list what is wrong";

pub fn file_report(shown_path: &str, text: &str) -> (Vec<String>, bool) {
    let parsed = palettes::parse(text);
    let mut lines: Vec<String> = parsed
        .diagnostics
        .iter()
        .map(|diagnostic| format!("{shown_path}: {diagnostic}"))
        .collect();
    if lines.is_empty() {
        lines.push(format!("{shown_path}: ok"));
    }
    (lines, !has_errors(&parsed.diagnostics))
}

pub fn folder_report(directory: &Path) -> (Vec<String>, bool) {
    let mut lines = Vec::new();
    let mut passed = true;
    for (_, path) in palettes::files_in(directory) {
        let (report, clean) = match read(&path) {
            Ok(text) => file_report(&path.display().to_string(), &text),
            Err(problem) => (vec![problem], false),
        };
        lines.extend(report);
        passed &= clean;
    }
    (lines, passed)
}

fn check(file: Option<&str>) -> Result<u8, String> {
    let (lines, passed) = match file {
        Some(file) => file_report(file, &read(Path::new(file))?),
        None => {
            let directory = palettes::directory();
            let found = folder_report(&directory);
            if found.0.is_empty() {
                println!("{}: no palette files", directory.display());
                return Ok(SUCCESS);
            }
            found
        }
    };
    println!("{}", lines.join("\n"));
    Ok(if passed { SUCCESS } else { FAILURE })
}

fn chosen_palette(palettes: &Palettes) -> String {
    let text = read(&config::config_file()).unwrap_or_default();
    Config::read_with(&text, palettes).0.theme.palette
}

pub fn listing(palettes: &Palettes, chosen: &str) -> String {
    let width = palettes
        .iter()
        .map(|palette| palette.name.chars().count())
        .max()
        .unwrap_or(0);
    palettes
        .iter()
        .map(|palette| {
            let mark = if palette.name == chosen { '*' } else { ' ' };
            let origin = match &palette.origin {
                Origin::BuiltIn if palette.is_system() => {
                    "built in; the colours of the desktop's GTK theme".to_string()
                }
                Origin::BuiltIn => "built in".to_string(),
                Origin::Custom(path) if palette.has_errors() => {
                    format!("{} (has errors)", path.display())
                }
                Origin::Custom(path) => path.display().to_string(),
            };
            format!("{mark} {:width$}  {origin}", palette.name)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn dispatch(arguments: &[OsString]) -> Result<u8, String> {
    let words: Vec<&str> = arguments.iter().map(text).collect::<Result<_, _>>()?;
    match words.as_slice() {
        ["list"] => {
            let palettes = Palettes::load(&palettes::directory());
            println!("{}", listing(&palettes, &chosen_palette(&palettes)));
            Ok(SUCCESS)
        }
        ["template"] => {
            print!(
                "{}",
                palettes::template(Palettes::built_in().chosen(palettes::DEFAULT))
            );
            Ok(SUCCESS)
        }
        ["template", name] => {
            let mut palettes = Palettes::load(&palettes::directory());
            if palettes
                .find(name)
                .is_some_and(palettes::Palette::is_system)
            {
                palettes = with_desktop_colours(&palettes);
            }
            let source = palettes
                .find(name)
                .ok_or_else(|| format!("no palette named {name}; `raf palette list` shows them"))?;
            print!("{}", palettes::template(source));
            Ok(SUCCESS)
        }
        ["check"] => check(None),
        ["check", file] => check(Some(file)),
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
    fn file_report_lists_problems_with_the_path() {
        let (lines, passed) =
            file_report("mine.toml", "[dark]\naccent = \"red\"\nzoom = \"#fff\"\n");
        assert_eq!(
            lines,
            [
                "mine.toml: line 2: error: dark.accent: \"red\" is not a colour; use \"#RRGGBB\" or \"#RRGGBBAA\"",
                "mine.toml: line 3: warning: unknown key dark.zoom",
            ]
        );
        assert!(!passed);
        assert_eq!(
            file_report("p", "[light]\n"),
            (vec!["p: ok".to_string()], true)
        );
    }

    #[test]
    fn listing_marks_the_chosen_palette_and_custom_files() {
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("mine.toml"), "[dark]\nground = 1\n").unwrap();
        let palettes = Palettes::load(directory.path());
        let shown = listing(&palettes, "nord");
        let lines: Vec<&str> = shown.lines().collect();
        assert_eq!(
            lines[0],
            "  system      built in; the colours of the desktop's GTK theme"
        );
        assert_eq!(lines[1], "  graphite    built in");
        assert!(lines.contains(&"* nord        built in"));
        let last = lines.last().unwrap();
        assert!(last.starts_with("  mine        "), "{last}");
        assert!(last.ends_with("mine.toml (has errors)"), "{last}");
        let (report, passed) = folder_report(directory.path());
        assert_eq!(report.len(), 1);
        assert!(!passed);
    }

    #[test]
    fn unknown_commands_print_the_usage() {
        assert_eq!(run(&[OsString::from("paint")]), USAGE_ERROR);
        assert_eq!(run(&[]), USAGE_ERROR);
    }
}
