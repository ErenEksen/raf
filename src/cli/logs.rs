use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use super::{SUCCESS, USAGE, USAGE_ERROR, daemon, text};
use crate::config::{self, Config};
use crate::diagnostics::log;

const REPORT_LINES: usize = 30;

pub fn last_lines(text: &str, count: usize) -> Vec<&str> {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(count)..].to_vec()
}

fn read_log(path: &Path) -> String {
    let current = std::fs::read_to_string(path).unwrap_or_default();
    let rotated = std::fs::read_to_string(path.with_extension("log.1")).unwrap_or_default();
    rotated + &current
}

fn follow(path: &Path) -> Result<u8, String> {
    let mut position = std::fs::metadata(path).map_or(0, |meta| meta.len());
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let Ok(mut file) = std::fs::File::open(path) else {
            continue;
        };
        let length = file.metadata().map_or(0, |meta| meta.len());
        if length < position {
            position = 0;
        }
        if length == position {
            continue;
        }
        let mut added = String::new();
        file.seek(SeekFrom::Start(position))
            .and_then(|_| file.read_to_string(&mut added))
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        position = length;
        print!("{added}");
    }
}

fn os_name() -> String {
    std::fs::read_to_string("/etc/os-release")
        .unwrap_or_default()
        .lines()
        .find_map(|line| line.strip_prefix("PRETTY_NAME="))
        .map(|name| name.trim_matches('"').to_string())
        .unwrap_or_else(|| "unknown".to_string())
}

fn report(path: &Path) -> String {
    let variable = |name: &str| std::env::var(name).unwrap_or_else(|_| "unset".to_string());
    let config_text = std::fs::read_to_string(config::config_file()).unwrap_or_default();
    let config = Config::read(&config_text).0;
    let palettes = crate::config::palettes::Palettes::load(&crate::config::palettes::directory());
    let (check, _) = super::config::check_report("config.toml", &config_text, &palettes);
    let daemon = daemon::running_pid().map_or_else(
        || "not running".to_string(),
        |pid| format!("running (pid {pid})"),
    );
    let log_text = read_log(path);
    let mut block = String::from("```\n");
    let _ = writeln!(block, "raf {}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(
        block,
        "GTK {}.{}.{}",
        gtk::major_version(),
        gtk::minor_version(),
        gtk::micro_version()
    );
    let _ = writeln!(block, "OS: {}", os_name());
    let _ = writeln!(
        block,
        "desktop: {} ({})",
        variable("XDG_CURRENT_DESKTOP"),
        variable("XDG_SESSION_TYPE")
    );
    let _ = writeln!(
        block,
        "renderer: service.renderer = {:?}, GSK_RENDERER = {}",
        config.service.renderer,
        variable("GSK_RENDERER")
    );
    let _ = writeln!(block, "service: {daemon}");
    let _ = writeln!(block, "\n{check}");
    let _ = writeln!(block, "\nlast {REPORT_LINES} log lines:");
    for line in last_lines(&log_text, REPORT_LINES) {
        let _ = writeln!(block, "{line}");
    }
    block.push_str("```\n");
    block
}

pub fn run(arguments: &[OsString]) -> Result<u8, String> {
    let words: Vec<&str> = arguments.iter().map(text).collect::<Result<_, _>>()?;
    let path = log::file_path();
    let mut count = 50;
    let mut following = false;
    let mut index = 0;
    while index < words.len() {
        match words[index] {
            "--path" if words.len() == 1 => {
                println!("{}", path.display());
                return Ok(SUCCESS);
            }
            "--report" if words.len() == 1 => {
                eprintln!(
                    "raf: check the block before posting it; log lines can name your folders"
                );
                print!("{}", report(&path));
                return Ok(SUCCESS);
            }
            "--follow" | "-f" => following = true,
            "-n" => {
                index += 1;
                let Some(number) = words.get(index).and_then(|value| value.parse().ok()) else {
                    eprintln!("raf: -n takes a number of lines\n{USAGE}");
                    return Ok(USAGE_ERROR);
                };
                count = number;
            }
            _ => {
                eprintln!("{USAGE}");
                return Ok(USAGE_ERROR);
            }
        }
        index += 1;
    }
    let text = read_log(&path);
    if text.is_empty() && !following {
        println!("no log yet; the service writes {}", path.display());
        return Ok(SUCCESS);
    }
    for line in last_lines(&text, count) {
        println!("{line}");
    }
    if following {
        return follow(&path);
    }
    Ok(SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_lines_keeps_the_tail() {
        assert_eq!(last_lines("a\nb\nc\n", 2), ["b", "c"]);
        assert_eq!(last_lines("a\nb\n", 5), ["a", "b"]);
        assert!(last_lines("", 3).is_empty());
    }
}
