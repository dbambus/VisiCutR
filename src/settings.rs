//! Einstellungen der egui-Oberfläche: Sprache und zuletzt geöffnete Dateien.
//! Sie liegen neben der Geräteliste im Einstellungsordner.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use visicut_core::i18n::Language;

const FILE: &str = "app-settings.json";
/// Länge der Liste „Zuletzt geöffnet“.
pub const RECENT_MAX: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// Sprachkürzel (`de`, `en`, …); fehlt es, gilt die Systemsprache.
    pub language: Option<String>,
    /// Zuletzt geöffnete Dateien, neueste zuerst.
    pub recent: Vec<PathBuf>,
    /// Alle Verfahren in einen LTT-Auftrag (Auftragsvorschau).
    pub single_job: bool,
    /// Profi-Einstellungen zeigen (Schalter „Profi“). Fehlt die Angabe in
    /// einer vorhandenen Datei, bleiben sie sichtbar (siehe [`Self::load`]).
    pub expert: Option<bool>,
    /// Keine automatische Update-Prüfung (Einstellungen).
    pub update_check_disabled: bool,
    /// EPS/PS, die der eigene Interpreter nicht liest, an Ghostscript geben
    /// (Einstellungen → Import; aus, weil Ghostscript Sicherheitslücken hatte).
    pub ghostscript_for_postscript: bool,
    /// Zeit der letzten Update-Prüfung in Sekunden seit 1970.
    pub last_update_check: u64,
    /// FabLab, dessen Einstellungen beim Start auf eine neue Fassung geprüft
    /// werden (wie VisiCuts LabSettings).
    pub lab: Option<LabSubscription>,
}

/// Übernommene FabLab-Einstellungen und ihr Stand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LabSubscription {
    pub name: String,
    pub url: String,
    /// Fingerabdruck der übernommenen Fassung (`lab::LabSettings`).
    pub fingerprint: String,
    /// Letzte Prüfung in Sekunden seit 1970.
    pub last_check: u64,
}

impl LabSubscription {
    /// Einmal am Tag prüfen.
    /// Auch wenn die Uhr zurückgestellt wurde (sonst ruhte die Prüfung, bis
    /// sie den alten Stand wieder erreicht).
    pub fn is_due(&self, now: u64) -> bool {
        now < self.last_check || now - self.last_check >= 24 * 60 * 60
    }
}

impl AppSettings {
    /// Liest die Einstellungen; fehlt die Datei oder ist sie defekt, gelten
    /// die Standardwerte.
    pub fn load() -> Self {
        std::fs::read(visicut_core::device::config_dir().join(FILE))
            .ok()
            .and_then(|bytes| Self::parse(&bytes))
            .unwrap_or_default()
    }

    /// Wer VisiCutR schon vor dem Schalter „Profi“ benutzt hat, behält alle
    /// Einstellungen im Blick; neue Anwender beginnen einfach.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let mut settings: Self = serde_json::from_slice(bytes).ok()?;
        settings.expert.get_or_insert(true);
        Some(settings)
    }

    pub fn expert(&self) -> bool {
        self.expert.unwrap_or(false)
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = visicut_core::device::config_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        crate::workspace::write_atomic(&dir.join(FILE), &bytes)
    }

    /// Gewählte Sprache oder die Systemsprache.
    pub fn language(&self) -> Language {
        self.language
            .as_deref()
            .and_then(Language::from_code)
            .unwrap_or_else(Language::system)
    }

    /// Zuletzt geöffnete Dateien im verschobenen Einstellungsordner (z. B.
    /// Zwischenstände) zeigen danach auf den neuen Ort.
    pub fn moved_config(&mut self, old: &Path, new: &Path) {
        for path in &mut self.recent {
            if let Ok(rest) = path.strip_prefix(old) {
                *path = new.join(rest);
            }
        }
    }

    /// Setzt eine Datei an den Anfang der Liste (ohne Doppelte).
    pub fn remember(&mut self, path: &Path) {
        let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        let path = strip_verbatim(path);
        self.recent.retain(|p| p != &path);
        self.recent.insert(0, path);
        self.recent.truncate(RECENT_MAX);
    }
}

/// Windows liefert kanonische Pfade als `\\?\C:\…`; für Anzeige und
/// Dateidialoge die gewohnte Form.
fn strip_verbatim(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab_check_is_due_after_a_day_or_when_the_clock_went_back() {
        let lab = LabSubscription {
            name: String::new(),
            url: String::new(),
            fingerprint: String::new(),
            last_check: 1_000_000,
        };
        assert!(!lab.is_due(1_000_000 + 3600));
        assert!(lab.is_due(1_000_000 + 24 * 3600));
        assert!(lab.is_due(999_000));
    }

    #[test]
    fn recent_files_are_unique_newest_first_and_limited() {
        let mut settings = AppSettings::default();
        for i in 0..12 {
            settings.remember(Path::new(&format!("datei-{i}.svg")));
        }
        settings.remember(Path::new("datei-5.svg"));
        assert_eq!(settings.recent.len(), RECENT_MAX);
        assert!(settings.recent[0].ends_with("datei-5.svg"));
        assert_eq!(
            settings
                .recent
                .iter()
                .filter(|p| p.ends_with("datei-5.svg"))
                .count(),
            1
        );
    }

    #[test]
    fn existing_users_keep_the_expert_settings_new_ones_start_simple() {
        assert!(!AppSettings::default().expert());
        assert!(AppSettings::parse(b"{}").unwrap().expert());
        assert!(!AppSettings::parse(br#"{"expert":false}"#).unwrap().expert());
    }

    #[test]
    fn missing_fields_use_defaults() {
        let settings: AppSettings = serde_json::from_str(r#"{"language":"fr"}"#).unwrap();
        assert_eq!(settings.language(), Language::French);
        assert!(settings.recent.is_empty());
    }
}
