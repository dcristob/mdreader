use crate::theme::Theme;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

const MAX_RECENT_FILES: usize = 10;

#[derive(Serialize, Deserialize)]
pub struct Config {
    pub theme: String,
    #[serde(default)]
    pub recent_files: Vec<String>,
    #[serde(default)]
    pub show_outline: bool,
    /// Render single line breaks inside a paragraph as line breaks (as
    /// GitHub comments / Obsidian do) instead of spaces (strict CommonMark).
    #[serde(default = "default_true")]
    pub preserve_line_breaks: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            recent_files: Vec::new(),
            show_outline: false,
            preserve_line_breaks: true,
        }
    }
}

fn config_path() -> Option<PathBuf> {
    config_path_for(cfg!(windows), |key| std::env::var(key).ok())
}

/// Where the config file lives, given the platform and an environment lookup.
///
/// Windows uses `%APPDATA%\mdreader\config.json`, the standard place for app
/// settings there. `HOME` is deliberately ignored on Windows: Git Bash and
/// similar shells set it, and preferring it would give a different config
/// file depending on how mdreader was started. Linux and macOS use
/// `~/.config/mdreader/config.json`.
fn config_path_for(windows: bool, env: impl Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let non_empty = |key: &str| env(key).filter(|v| !v.is_empty());
    if windows {
        let appdata = non_empty("APPDATA").map(PathBuf::from).or_else(|| {
            non_empty("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Roaming"))
        })?;
        Some(appdata.join("mdreader").join("config.json"))
    } else {
        let home = non_empty("HOME")?;
        Some(
            PathBuf::from(home)
                .join(".config")
                .join("mdreader")
                .join("config.json"),
        )
    }
}

fn load_config() -> Config {
    let Some(path) = config_path() else {
        return Config::default();
    };
    let Ok(data) = std::fs::read_to_string(&path) else {
        return Config::default();
    };
    serde_json::from_str::<Config>(&data).unwrap_or_default()
}

fn save_config(config: &Config) {
    let Some(path) = config_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(config) {
        let _ = std::fs::write(&path, json);
    }
}

pub fn load_theme() -> Theme {
    let config = load_config();
    match config.theme.as_str() {
        "light" => Theme::Light,
        _ => Theme::Dark,
    }
}

pub fn save_theme(theme: Theme) {
    let mut config = load_config();
    config.theme = match theme {
        Theme::Light => "light",
        Theme::Dark => "dark",
    }
    .to_string();
    save_config(&config);
}

pub fn load_recent_files() -> Vec<PathBuf> {
    let config = load_config();
    config
        .recent_files
        .iter()
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect()
}

pub fn add_recent_file(path: &std::path::Path) {
    let mut config = load_config();
    let path_str = path.to_string_lossy().to_string();

    // Remove if already present, then push to front
    config.recent_files.retain(|p| p != &path_str);
    config.recent_files.insert(0, path_str);
    config.recent_files.truncate(MAX_RECENT_FILES);

    save_config(&config);
}

pub fn load_show_outline() -> bool {
    load_config().show_outline
}

pub fn save_show_outline(show: bool) {
    let mut config = load_config();
    config.show_outline = show;
    save_config(&config);
}

pub fn load_preserve_line_breaks() -> bool {
    load_config().preserve_line_breaks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| {
            vars.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.to_string())
        }
    }

    #[test]
    fn unix_uses_dot_config_under_home() {
        let path = config_path_for(false, env(&[("HOME", "/home/ana")]));
        assert_eq!(
            path,
            Some(PathBuf::from("/home/ana/.config/mdreader/config.json"))
        );
    }

    #[test]
    fn unix_without_home_has_no_path() {
        assert_eq!(config_path_for(false, env(&[])), None);
        assert_eq!(config_path_for(false, env(&[("HOME", "")])), None);
    }

    #[test]
    fn windows_uses_appdata() {
        let path = config_path_for(true, env(&[("APPDATA", r"C:\Users\ana\AppData\Roaming")]));
        assert_eq!(
            path,
            Some(
                PathBuf::from(r"C:\Users\ana\AppData\Roaming")
                    .join("mdreader")
                    .join("config.json")
            )
        );
    }

    #[test]
    fn windows_ignores_home_set_by_git_bash() {
        let vars = [
            ("HOME", "/c/Users/ana"),
            ("APPDATA", r"C:\Users\ana\AppData\Roaming"),
        ];
        let path = config_path_for(true, env(&vars)).unwrap();
        assert!(path.starts_with(r"C:\Users\ana\AppData\Roaming"));
    }

    #[test]
    fn windows_falls_back_to_userprofile() {
        let path = config_path_for(true, env(&[("USERPROFILE", r"C:\Users\ana")]));
        assert_eq!(
            path,
            Some(
                PathBuf::from(r"C:\Users\ana")
                    .join("AppData")
                    .join("Roaming")
                    .join("mdreader")
                    .join("config.json")
            )
        );
    }

    #[test]
    fn windows_without_any_profile_has_no_path() {
        assert_eq!(
            config_path_for(true, env(&[("HOME", "/c/Users/ana")])),
            None
        );
    }
}
