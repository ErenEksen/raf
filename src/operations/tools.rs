use std::ffi::OsString;
use std::path::{Path, PathBuf};

use gtk::glib;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    Zip,
    Tar,
    TarGz,
    TarBz2,
    TarXz,
    TarZst,
    SevenZip,
}

pub const ARCHIVES: [Archive; 7] = [
    Archive::Zip,
    Archive::Tar,
    Archive::TarGz,
    Archive::TarBz2,
    Archive::TarXz,
    Archive::TarZst,
    Archive::SevenZip,
];

impl Archive {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Zip => ".zip",
            Self::Tar => ".tar",
            Self::TarGz => ".tar.gz",
            Self::TarBz2 => ".tar.bz2",
            Self::TarXz => ".tar.xz",
            Self::TarZst => ".tar.zst",
            Self::SevenZip => ".7z",
        }
    }

    pub fn takes_password(self) -> bool {
        matches!(self, Self::Zip | Self::SevenZip)
    }

    fn tar_flag(self) -> Option<&'static str> {
        match self {
            Self::TarGz => Some("-z"),
            Self::TarBz2 => Some("-j"),
            Self::TarXz => Some("-J"),
            Self::TarZst => Some("--zstd"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Image,
    Pdf,
    Office,
}

const IMAGE_TARGETS: &[&str] = &["jpg", "png", "webp", "avif", "heic", "tiff", "bmp", "pdf"];
const PDF_TARGETS: &[&str] = &["png", "jpg", "tiff"];
const OFFICE_TARGETS: &[&str] = &["pdf"];
const SINGLE_FRAME: &[&str] = &["jpg", "png", "avif", "heic", "bmp"];

pub const SEVEN_ZIP: &[&str] = &["7zz", "7z", "7za"];
pub const BSDTAR: &[&str] = &["bsdtar"];
pub const ANY_TAR: &[&str] = &["bsdtar", "tar"];
pub const MAGICK: &[&str] = &["magick"];
pub const PDFTOPPM: &[&str] = &["pdftoppm"];
pub const OFFICE: &[&str] = &["soffice", "libreoffice"];

pub fn source_of(content_type: &str) -> Option<Source> {
    if content_type == "application/pdf" {
        return Some(Source::Pdf);
    }
    if content_type.starts_with("image/") {
        return Some(Source::Image);
    }
    let office = content_type.starts_with("application/vnd.oasis.opendocument.")
        || content_type.starts_with("application/vnd.openxmlformats-officedocument.")
        || matches!(
            content_type,
            "application/msword"
                | "application/vnd.ms-excel"
                | "application/vnd.ms-powerpoint"
                | "application/rtf"
                | "text/rtf"
        );
    office.then_some(Source::Office)
}

pub fn targets(source: Source) -> &'static [&'static str] {
    match source {
        Source::Image => IMAGE_TARGETS,
        Source::Pdf => PDF_TARGETS,
        Source::Office => OFFICE_TARGETS,
    }
}

pub fn format_label(format: &str) -> &'static str {
    match format {
        "jpg" => "JPEG",
        "png" => "PNG",
        "webp" => "WebP",
        "avif" => "AVIF",
        "heic" => "HEIC",
        "tiff" => "TIFF",
        "bmp" => "BMP",
        "pdf" => "PDF",
        _ => "",
    }
}

fn magick_format(format: &str) -> &'static str {
    match format {
        "jpg" => "JPEG",
        "png" => "PNG",
        "webp" => "WEBP",
        "avif" => "AVIF",
        "heic" => "HEIC",
        "tiff" => "TIFF",
        "bmp" => "BMP",
        _ => "PDF",
    }
}

pub fn program(names: &[&str]) -> Option<PathBuf> {
    names.iter().find_map(glib::find_program_in_path)
}

pub fn can_compress(format: Archive, password: bool) -> bool {
    let probe = |names: &[&str]| program(names);
    compress_command(format, Path::new("a"), &[], password.then_some(""), probe).is_some()
}

pub fn can_convert(source: Source) -> bool {
    program(match source {
        Source::Image => MAGICK,
        Source::Pdf => PDFTOPPM,
        Source::Office => OFFICE,
    })
    .is_some()
}

pub fn stem(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[dot + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

pub fn converted_name(name: &str, format: &str) -> String {
    let same = match extension_of(name).as_str() {
        "jpeg" => format == "jpg",
        "tif" => format == "tiff",
        other => other == format,
    };
    let word = if same { "stripped" } else { "converted" };
    format!("{} ({word}).{format}", stem(name))
}

pub fn page_name(name: &str, page: usize, format: &str) -> String {
    format!("{} (page {page}).{format}", stem(name))
}

pub fn archive_name(names: &[String], fallback: &str) -> String {
    match names {
        [one] => one.clone(),
        _ => fallback.to_string(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: PathBuf,
    pub arguments: Vec<OsString>,
    pub input: Option<String>,
}

fn command(program: PathBuf, arguments: Vec<OsString>, input: Option<String>) -> Command {
    Command {
        program,
        arguments,
        input,
    }
}

fn seven_zip(
    program: PathBuf,
    kind: &str,
    archive: &Path,
    names: &[OsString],
    password: Option<&str>,
) -> Command {
    let mut arguments: Vec<OsString> = vec!["a".into(), format!("-t{kind}").into()];
    if password.is_some() {
        arguments.push("-p".into());
        arguments.push(
            if kind == "7z" {
                "-mhe=on"
            } else {
                "-mem=AES256"
            }
            .into(),
        );
    }
    for switch in ["-spd", "-y", "-bd", "-bso0", "-bsp0", "--"] {
        arguments.push(switch.into());
    }
    arguments.push(archive.into());
    arguments.extend(names.iter().cloned());
    command(program, arguments, password.map(|text| format!("{text}\n")))
}

pub fn compress_command(
    format: Archive,
    archive: &Path,
    names: &[OsString],
    password: Option<&str>,
    find: impl Fn(&[&str]) -> Option<PathBuf>,
) -> Option<Command> {
    if password.is_some() && !format.takes_password() {
        return None;
    }
    let kind = match format {
        Archive::SevenZip => Some("7z"),
        Archive::Zip if password.is_some() => Some("zip"),
        _ => None,
    };
    if let Some(kind) = kind {
        return find(SEVEN_ZIP).map(|program| seven_zip(program, kind, archive, names, password));
    }
    let tar = |program: PathBuf, extra: &[&str]| {
        let mut arguments: Vec<OsString> = vec!["-c".into(), "-f".into(), archive.into()];
        arguments.extend(extra.iter().map(OsString::from));
        arguments.push("--".into());
        arguments.extend(names.iter().cloned());
        command(program, arguments, None)
    };
    if format == Archive::Zip {
        return find(BSDTAR)
            .map(|program| tar(program, &["--format", "zip"]))
            .or_else(|| {
                find(SEVEN_ZIP).map(|program| seven_zip(program, "zip", archive, names, None))
            });
    }
    let extra: Vec<&str> = format.tar_flag().into_iter().collect();
    find(ANY_TAR).map(|program| tar(program, &extra))
}

pub fn image_command(
    input: &Path,
    output: &Path,
    format: &str,
    strip: bool,
    find: impl Fn(&[&str]) -> Option<PathBuf>,
) -> Option<Command> {
    let program = find(MAGICK)?;
    let mut arguments: Vec<OsString> = vec![
        "-define".into(),
        "filename:literal=true".into(),
        input.into(),
    ];
    if SINGLE_FRAME.contains(&format) {
        arguments.push("-delete".into());
        arguments.push("1--1".into());
    }
    if strip {
        arguments.push("-auto-orient".into());
        arguments.push("-strip".into());
    }
    let mut target = OsString::from(format!("{}:", magick_format(format)));
    target.push(output);
    arguments.push(target);
    Some(command(program, arguments, None))
}

pub fn pdf_command(
    input: &Path,
    prefix: &Path,
    format: &str,
    find: impl Fn(&[&str]) -> Option<PathBuf>,
) -> Option<Command> {
    let program = find(PDFTOPPM)?;
    let kind = match format {
        "jpg" => "-jpeg",
        "tiff" => "-tiff",
        _ => "-png",
    };
    let arguments = vec![
        "-r".into(),
        "150".into(),
        kind.into(),
        input.into(),
        prefix.into(),
    ];
    Some(command(program, arguments, None))
}

pub fn office_command(
    input: &Path,
    folder: &Path,
    profile: &Path,
    find: impl Fn(&[&str]) -> Option<PathBuf>,
) -> Option<Command> {
    let program = find(OFFICE)?;
    let profile = glib::filename_to_uri(profile, None).ok()?;
    let arguments = vec![
        format!("-env:UserInstallation={profile}").into(),
        "--headless".into(),
        "--convert-to".into(),
        "pdf".into(),
        "--outdir".into(),
        folder.into(),
        input.into(),
    ];
    Some(command(program, arguments, None))
}

pub fn page_number(name: &str) -> Option<usize> {
    let stem = stem(name);
    let digits = stem.rsplit('-').next()?;
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(names: &[&str]) -> Option<PathBuf> {
        Some(PathBuf::from(format!("/bin/{}", names[0])))
    }

    fn only(available: &'static [&'static str]) -> impl Fn(&[&str]) -> Option<PathBuf> {
        move |names: &[&str]| {
            names
                .iter()
                .find(|name| available.contains(name))
                .map(|name| PathBuf::from(format!("/bin/{name}")))
        }
    }

    fn words(command: &Command) -> Vec<String> {
        command
            .arguments
            .iter()
            .map(|word| word.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn tar_family_uses_one_flag_and_ends_options_before_names() {
        let names = [OsString::from("-dash.txt"), OsString::from("a b")];
        let made = compress_command(
            Archive::TarZst,
            Path::new("/x/.a.raf-partial"),
            &names,
            None,
            found,
        )
        .unwrap();
        assert_eq!(made.program, PathBuf::from("/bin/bsdtar"));
        assert_eq!(
            words(&made),
            [
                "-c",
                "-f",
                "/x/.a.raf-partial",
                "--zstd",
                "--",
                "-dash.txt",
                "a b"
            ]
        );
        let gnu =
            compress_command(Archive::TarGz, Path::new("o"), &names, None, only(&["tar"])).unwrap();
        assert_eq!(gnu.program, PathBuf::from("/bin/tar"));
        assert!(words(&gnu).contains(&"-z".to_string()));
    }

    #[test]
    fn zip_prefers_bsdtar_and_falls_back_to_seven_zip() {
        let names = [OsString::from("a")];
        let plain = compress_command(Archive::Zip, Path::new("o"), &names, None, found).unwrap();
        assert_eq!(
            words(&plain),
            ["-c", "-f", "o", "--format", "zip", "--", "a"]
        );
        let seven =
            compress_command(Archive::Zip, Path::new("o"), &names, None, only(&["7z"])).unwrap();
        assert_eq!(seven.program, PathBuf::from("/bin/7z"));
        assert_eq!(words(&seven)[..2], ["a", "-tzip"]);
        assert!(
            compress_command(Archive::Zip, Path::new("o"), &names, None, only(&["tar"])).is_none()
        );
    }

    #[test]
    fn passwords_go_through_stdin_never_the_command_line() {
        let names = [OsString::from("a")];
        let made = compress_command(
            Archive::SevenZip,
            Path::new("o"),
            &names,
            Some("s3cret"),
            found,
        )
        .unwrap();
        assert_eq!(made.program, PathBuf::from("/bin/7zz"));
        assert!(!words(&made).iter().any(|word| word.contains("s3cret")));
        assert!(words(&made).contains(&"-p".to_string()));
        assert!(words(&made).contains(&"-mhe=on".to_string()));
        assert_eq!(made.input.as_deref(), Some("s3cret\n"));
        let zip =
            compress_command(Archive::Zip, Path::new("o"), &names, Some("pw"), found).unwrap();
        assert!(words(&zip).contains(&"-mem=AES256".to_string()));
        assert!(
            compress_command(Archive::TarGz, Path::new("o"), &names, Some("pw"), found).is_none()
        );
    }

    #[test]
    fn images_convert_by_format_prefix_and_strip_on_request() {
        let made = image_command(
            Path::new("/p/photo[1].png"),
            Path::new("/p/.photo.raf-partial"),
            "jpg",
            true,
            found,
        )
        .unwrap();
        assert_eq!(
            words(&made),
            [
                "-define",
                "filename:literal=true",
                "/p/photo[1].png",
                "-delete",
                "1--1",
                "-auto-orient",
                "-strip",
                "JPEG:/p/.photo.raf-partial"
            ]
        );
        let kept =
            image_command(Path::new("/a.gif"), Path::new("/o"), "webp", false, found).unwrap();
        assert_eq!(
            words(&kept),
            ["-define", "filename:literal=true", "/a.gif", "WEBP:/o"]
        );
    }

    #[test]
    fn names_say_what_happened() {
        assert_eq!(converted_name("photo.png", "jpg"), "photo (converted).jpg");
        assert_eq!(converted_name("photo.JPEG", "jpg"), "photo (stripped).jpg");
        assert_eq!(converted_name(".hidden", "png"), ".hidden (converted).png");
        assert_eq!(page_name("doc.pdf", 3, "png"), "doc (page 3).png");
        assert_eq!(page_number("page-07.png"), Some(7));
        assert_eq!(archive_name(&["dir".to_string()], "Archive"), "dir");
        assert_eq!(
            archive_name(&["a".to_string(), "b".to_string()], "Archive"),
            "Archive"
        );
    }

    #[test]
    fn content_types_map_to_sources() {
        assert_eq!(source_of("image/png"), Some(Source::Image));
        assert_eq!(source_of("application/pdf"), Some(Source::Pdf));
        assert_eq!(
            source_of("application/vnd.oasis.opendocument.text"),
            Some(Source::Office)
        );
        assert_eq!(source_of("text/plain"), None);
        assert_eq!(targets(Source::Pdf), ["png", "jpg", "tiff"]);
    }
}
