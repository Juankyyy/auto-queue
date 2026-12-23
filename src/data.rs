//! Python-compatible settings and template storage.

use std::{
    borrow::Cow,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use serde::Serialize;
use serde_json::{Map, Value};
use tempfile::NamedTempFile;

use crate::APP_NAME;

const CONFIG: &str = "config.json";
const LEGACY_TEMPLATE: &str = "templates/accept_btn.png";
const USER_TEMPLATE: &str = "assets/templates/accept_btn.png";
const FACTORY_TEMPLATE: &[u8] = include_bytes!("../assets/templates/accept_btn.png");

pub const DELAY_RANGE: std::ops::RangeInclusive<f64> = 0.1..=3.0;
pub const THRESHOLD_RANGE: std::ops::RangeInclusive<f64> = 0.50..=0.99;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    En,
    Es,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Settings {
    pub delay: f64,
    pub threshold: f64,
    pub auto_deactivate: bool,
    pub close_to_tray: bool,
    pub log_visible: bool,
    pub lang: Language,
    pub pos: Option<[i32; 2]>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            delay: 0.5,
            threshold: 0.80,
            auto_deactivate: true,
            close_to_tray: true,
            log_visible: true,
            lang: Language::En,
            pos: None,
        }
    }
}

impl Settings {
    fn from_fields(fields: &Map<String, Value>) -> Self {
        let defaults = Self::default();
        Self {
            delay: bounded(number(fields.get("delay")), DELAY_RANGE, defaults.delay),
            threshold: bounded(
                number(fields.get("threshold")),
                THRESHOLD_RANGE,
                defaults.threshold,
            ),
            auto_deactivate: flag(fields, "auto_deactivate", defaults.auto_deactivate),
            close_to_tray: flag(fields, "close_to_tray", defaults.close_to_tray),
            log_visible: flag(fields, "log_visible", defaults.log_visible),
            lang: match fields.get("lang").and_then(Value::as_str) {
                Some(lang) if lang.eq_ignore_ascii_case("es") => Language::Es,
                _ => Language::En,
            },
            pos: fields
                .get("pos")
                .and_then(Value::as_array)
                .and_then(|values| {
                    let [x, y] = values.as_slice() else {
                        return None;
                    };
                    Some([coordinate(x)?, coordinate(y)?])
                }),
        }
    }

    pub(crate) fn normalized(self) -> Self {
        let defaults = Self::default();
        Self {
            delay: round_setting(bounded(Some(self.delay), DELAY_RANGE, defaults.delay)),
            threshold: round_setting(bounded(
                Some(self.threshold),
                THRESHOLD_RANGE,
                defaults.threshold,
            )),
            ..self
        }
    }
}

fn flag(fields: &Map<String, Value>, key: &str, default: bool) -> bool {
    fields.get(key).and_then(Value::as_bool).unwrap_or(default)
}

fn number(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn bounded(value: Option<f64>, range: std::ops::RangeInclusive<f64>, fallback: f64) -> f64 {
    value
        .filter(|value| value.is_finite())
        .map_or(fallback, |value| value.clamp(*range.start(), *range.end()))
}

fn round_setting(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

fn coordinate(value: &Value) -> Option<i32> {
    let coordinate = value.as_f64()?.trunc();
    (f64::from(i32::MIN)..=f64::from(i32::MAX))
        .contains(&coordinate)
        .then_some(coordinate as i32)
}

#[derive(Debug, Default)]
pub struct SettingsLoad {
    pub settings: Settings,
    /// Defaults are usable for this session, but saving is blocked until the damaged file is moved.
    pub diagnostic: Option<io::Error>,
}

#[derive(Clone, Debug)]
pub struct Store {
    root: PathBuf,
    legacy_roots: Vec<PathBuf>,
}

impl Store {
    /// Selects the Python profile location independently of the working directory.
    pub fn discover() -> io::Result<Self> {
        let executable = env::current_exe()?;
        Self::for_installation(home_dir(), &executable)
    }

    fn for_installation(home: Option<PathBuf>, executable: &Path) -> io::Result<Self> {
        let exe_dir = executable
            .parent()
            .filter(|path| path.is_absolute())
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "invalid executable path")
            })?;
        let repository = exe_dir.ancestors().find(|ancestor| {
            (ancestor.join("pyproject.toml").is_file()
                && ancestor.join("src/config_store.py").is_file())
                || (ancestor.join("Cargo.toml").is_file()
                    && ancestor.join("src/data.rs").is_file()
                    && ancestor.join("LoLAutoQueue.rc").is_file())
        });
        let legacy_roots = repository
            .into_iter()
            .chain(exe_dir.ancestors().take(2))
            .map(Path::to_path_buf)
            .collect();
        let root = home
            .filter(|path| path.is_absolute())
            .map(|home| home.join("Documents").join(APP_NAME))
            .filter(|profile| fs::create_dir_all(profile).is_ok())
            .unwrap_or_else(|| exe_dir.to_path_buf());
        Self::new(root, legacy_roots)
    }

    /// Use explicit, absolute paths for development, fixtures or alternate installations.
    /// Legacy roots are tried in order.
    pub fn new(root: PathBuf, legacy_roots: Vec<PathBuf>) -> io::Result<Self> {
        if !root.is_absolute() || legacy_roots.iter().any(|path| !path.is_absolute()) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "profile and legacy roots must be absolute",
            ));
        }
        Ok(Self { root, legacy_roots })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Each migrated file is published atomically and only if the destination is absent.
    pub fn migrate_legacy(&self) -> io::Result<()> {
        let config = self.migrate_file(CONFIG, CONFIG);
        let template = self.migrate_file(LEGACY_TEMPLATE, USER_TEMPLATE);
        config.and(template)
    }

    fn migrate_file(&self, source: &str, destination: &str) -> io::Result<()> {
        let destination = self.root.join(destination);
        if destination.try_exists()? {
            return Ok(());
        }
        for root in &self.legacy_roots {
            let source = root.join(source);
            let metadata = match fs::metadata(&source) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error),
            };
            if metadata.is_file() {
                return match write_atomic(&destination, &fs::read(source)?, false) {
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
                    result => result,
                };
            }
        }
        Ok(())
    }

    pub fn load_settings(&self) -> io::Result<SettingsLoad> {
        Ok(self.read_settings_file()?.unwrap_or_default())
    }

    fn read_settings_file(&self) -> io::Result<Option<SettingsLoad>> {
        let path = self.root.join(CONFIG);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let detail = match serde_json::from_slice::<Value>(&bytes) {
            Ok(Value::Object(fields)) => {
                return Ok(Some(SettingsLoad {
                    settings: Settings::from_fields(&fields),
                    diagnostic: None,
                }));
            }
            Ok(_) => "expected a JSON object".to_owned(),
            Err(error) => error.to_string(),
        };
        Ok(Some(SettingsLoad {
            settings: Settings::default(),
            diagnostic: Some(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{}: {detail}", path.display()),
            )),
        }))
    }

    /// Preserve a malformed config on disk. Move it aside before saving fresh settings.
    pub fn save_settings(&self, settings: &Settings) -> io::Result<()> {
        let replace = match self.read_settings_file()? {
            Some(SettingsLoad {
                diagnostic: Some(error),
                ..
            }) => return Err(error),
            Some(_) => true,
            None => false,
        };
        let mut json = serde_json::to_vec_pretty(&settings.normalized())?;
        json.push(b'\n');
        write_atomic(&self.root.join(CONFIG), &json, replace)
    }

    /// Return the override verbatim; the detector decides how to handle an invalid PNG.
    pub fn template_png(&self) -> io::Result<Cow<'static, [u8]>> {
        match fs::read(self.root.join(USER_TEMPLATE)) {
            Ok(bytes) => Ok(Cow::Owned(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Ok(Cow::Borrowed(FACTORY_TEMPLATE))
            }
            Err(error) => Err(error),
        }
    }

    /// Stage a validated PNG without changing the active template.
    pub(crate) fn stage_template_png(&self, png: &[u8]) -> io::Result<StagedTemplate> {
        let destination = self.root.join(USER_TEMPLATE);
        let temporary = staged_file(&destination, png)?;
        Ok(StagedTemplate {
            temporary,
            destination,
        })
    }
}

pub(crate) struct StagedTemplate {
    temporary: NamedTempFile,
    destination: PathBuf,
}

impl StagedTemplate {
    pub(crate) fn publish(self) -> io::Result<()> {
        self.temporary
            .persist(self.destination)
            .map(|_| ())
            .map_err(|error| error.error)
    }
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .filter(|part| !part.is_empty())
        .or_else(|| {
            let mut path = env::var_os("HOMEDRIVE").unwrap_or_default();
            path.push(env::var_os("HOMEPATH")?);
            Some(path)
        })
        .map(PathBuf::from)
}

fn staged_file(path: &Path, bytes: &[u8]) -> io::Result<NamedTempFile> {
    let parent = path
        .parent()
        .expect("profile destinations are absolute file paths");
    fs::create_dir_all(parent)?;
    let mut temporary = NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    temporary.as_file().sync_all()?;
    Ok(temporary)
}

fn write_atomic(path: &Path, bytes: &[u8], replace: bool) -> io::Result<()> {
    let temporary = staged_file(path, bytes)?;
    if replace {
        temporary.persist(path).map_err(|error| error.error)?;
    } else {
        temporary
            .persist_noclobber(path)
            .map_err(|error| error.error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
