use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

pub const DEFAULT_MODEL: &str = "openrouter/free";

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct SavedSettings {
    #[serde(default)]
    api_key: String,
    #[serde(default)]
    model: String,
}

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub api_key: String,
    pub model: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct SettingsView {
    pub api_key_configured: bool,
    pub model: String,
}

pub fn load() -> Result<AiConfig, String> {
    let saved = read_saved()?;
    let env_key = std::env::var("HOOKCODE_OPENROUTER_API_KEY").unwrap_or_default();
    let env_model = std::env::var("HOOKCODE_OPENROUTER_MODEL").unwrap_or_default();
    let api_key = if saved.api_key.trim().is_empty() {
        env_key
    } else {
        saved.api_key
    };
    let model = if saved.model.trim().is_empty() {
        if env_model.trim().is_empty() {
            DEFAULT_MODEL.to_string()
        } else {
            env_model
        }
    } else {
        saved.model
    };
    Ok(AiConfig { api_key, model })
}

pub fn view() -> Result<SettingsView, String> {
    let config = load()?;
    Ok(SettingsView {
        api_key_configured: !config.api_key.trim().is_empty(),
        model: config.model,
    })
}

pub fn save(api_key: Option<&str>, model: Option<&str>, clear_key: bool) -> Result<SettingsView, String> {
    let mut current = read_saved()?;
    if clear_key {
        current.api_key.clear();
    } else if let Some(key) = api_key {
        if !key.trim().is_empty() {
            current.api_key = key.trim().to_string();
        }
    }
    if let Some(model) = model {
        let model = model.trim();
        current.model = if model.is_empty() {
            DEFAULT_MODEL.to_string()
        } else {
            model.to_string()
        };
    }
    let path = config_path()?;
    let parent = path
        .parent()
        .ok_or_else(|| "HookCode config path has no parent directory".to_string())?;
    fs::create_dir_all(parent).map_err(|error| format!("Could not create HookCode config directory: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))
            .map_err(|error| format!("Could not protect HookCode config directory: {error}"))?;
    }
    let bytes = serde_json::to_vec_pretty(&current).map_err(|error| error.to_string())?;
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|error| format!("Could not write HookCode settings: {error}"))?;
    file.write_all(&bytes)
        .map_err(|error| format!("Could not write HookCode settings: {error}"))?;
    file.sync_all()
        .map_err(|error| format!("Could not save HookCode settings: {error}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))
            .map_err(|error| format!("Could not protect HookCode settings: {error}"))?;
    }
    view()
}

fn read_saved() -> Result<SavedSettings, String> {
    let path = config_path()?;
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|error| format!("HookCode settings file is invalid: {error}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(SavedSettings::default()),
        Err(error) => Err(format!("Could not read HookCode settings: {error}")),
    }
}

fn config_path() -> Result<PathBuf, String> {
    if let Ok(path) = std::env::var("HOOKCODE_CONFIG") {
        return Ok(PathBuf::from(path));
    }
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .ok_or_else(|| "Set HOME or XDG_CONFIG_HOME to save HookCode settings.".to_string())?;
    Ok(base.join("hookcode").join("settings.json"))
}
