use std::ffi::{OsStr, OsString};
use std::os::unix::process::CommandExt;
use std::process::Command;

pub const ENVIRONMENT_VARIABLE: &str = "GSK_RENDERER";
pub const NAMES: &[&str] = &["cairo", "gl", "vulkan", "auto"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renderer {
    Cairo,
    Gl,
    Vulkan,
    Auto,
}

impl Renderer {
    pub fn from_name(name: &str) -> Self {
        match name {
            "gl" => Self::Gl,
            "vulkan" => Self::Vulkan,
            "auto" => Self::Auto,
            _ => Self::Cairo,
        }
    }

    fn gsk_name(self) -> Option<&'static str> {
        match self {
            Self::Cairo => Some("cairo"),
            Self::Gl => Some("gl"),
            Self::Vulkan => Some("vulkan"),
            Self::Auto => None,
        }
    }
}

pub fn value_to_export(configured: Renderer, inherited: Option<&OsStr>) -> Option<&'static str> {
    match inherited {
        Some(value) if !value.is_empty() => None,
        _ => configured.gsk_name(),
    }
}

pub fn restart_with(configured: Renderer) {
    let inherited = std::env::var_os(ENVIRONMENT_VARIABLE);
    let Some(name) = value_to_export(configured, inherited.as_deref()) else {
        return;
    };
    let Ok(program) = std::env::current_exe() else {
        crate::diagnostics::log::warn(
            "renderer",
            "cannot find the raf program; GTK chooses the renderer",
            &[],
        );
        return;
    };
    let mut arguments = std::env::args_os();
    let invoked_as = arguments.next().unwrap_or_else(|| OsString::from("raf"));
    let failure = Command::new(program)
        .arg0(invoked_as)
        .args(arguments)
        .env(ENVIRONMENT_VARIABLE, name)
        .env(super::restart::RENDERER_MARKER, "1")
        .exec();
    crate::diagnostics::log::warn(
        "renderer",
        "cannot restart with the configured renderer; GTK chooses the renderer",
        &[("renderer", &name), ("reason", &failure)],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_maps_to_its_renderer() {
        let parsed: Vec<Renderer> = NAMES.iter().map(|name| Renderer::from_name(name)).collect();
        assert_eq!(
            parsed,
            [
                Renderer::Cairo,
                Renderer::Gl,
                Renderer::Vulkan,
                Renderer::Auto
            ]
        );
    }

    #[test]
    fn the_setting_is_exported_when_the_environment_is_silent() {
        assert_eq!(value_to_export(Renderer::Cairo, None), Some("cairo"));
        assert_eq!(value_to_export(Renderer::Gl, None), Some("gl"));
        assert_eq!(
            value_to_export(Renderer::Vulkan, Some(OsStr::new(""))),
            Some("vulkan")
        );
    }

    #[test]
    fn auto_leaves_the_choice_to_gtk() {
        assert_eq!(value_to_export(Renderer::Auto, None), None);
    }

    #[test]
    fn an_inherited_value_wins_over_the_setting() {
        assert_eq!(
            value_to_export(Renderer::Cairo, Some(OsStr::new("gl"))),
            None
        );
        assert_eq!(
            value_to_export(Renderer::Gl, Some(OsStr::new("cairo"))),
            None
        );
    }
}
