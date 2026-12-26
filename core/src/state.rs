//! Registro de propiedad (`state.json`): qué escribió Reins y con qué contenido.
//!
//! Gracias a este registro Reins solo modifica lo que es suyo y detecta cuando alguien
//! editó a mano algo que gestiona (deriva).

use crate::tr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil::{read_optional, write_atomic};
use crate::layer::Provider;

/// Versión del formato de `state.json`.
pub const STATE_VERSION: u32 = 1;

/// Clase de destino que Reins gestiona.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    /// Archivo completo propiedad de Reins (por ejemplo, un subagente).
    File,
    /// Enlace simbólico propiedad de Reins (una skill).
    Symlink,
    /// Entrada concreta dentro de un JSON compartido.
    JsonEntry,
    /// Entrada concreta dentro de un TOML compartido.
    TomlEntry,
    /// Bloque delimitado dentro de un Markdown de instrucciones.
    Block,
    /// Elemento propio dentro de una lista JSON compartida (por ejemplo, un grupo de hooks).
    JsonArrayItem,
}

/// Una entrada gestionada por Reins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Provider al que pertenece.
    pub provider: Provider,
    /// Clase de destino.
    pub kind: TargetKind,
    /// Archivo afectado.
    pub path: PathBuf,
    /// Ruta de claves dentro del archivo (solo entradas JSON/TOML).
    #[serde(default)]
    pub key: Vec<String>,
    /// Huella SHA-256 del contenido que escribió Reins.
    pub hash: String,
    /// Valor que había antes de que Reins lo reemplazara (solo valores simples).
    #[serde(default)]
    pub previous: Option<serde_json::Value>,
    /// Descripción legible, por ejemplo "subagente reviewer".
    pub label: String,
}

/// Contenido de `state.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// Versión del formato.
    pub version: u32,
    /// Entradas indexadas por identificador de destino.
    pub entries: BTreeMap<String, Entry>,
}

impl Default for State {
    fn default() -> Self {
        State {
            version: STATE_VERSION,
            entries: BTreeMap::new(),
        }
    }
}

impl State {
    /// Lee el estado; si no existe devuelve uno vacío.
    ///
    /// # Errors
    /// Devuelve error si existe pero no es válido.
    pub fn load(path: &Path) -> Result<State> {
        let Some(text) = read_optional(path)? else {
            return Ok(State::default());
        };
        let state: State =
            serde_json::from_str(&text).map_err(|e| Error::parse(path, e.to_string()))?;
        if state.version != STATE_VERSION {
            return Err(Error::parse(
                path,
                tr!(
                    "versión de estado {} no admitida",
                    "state version {} is not supported",
                    state.version
                ),
            ));
        }
        Ok(state)
    }

    /// Guarda el estado de forma atómica.
    ///
    /// # Errors
    /// Devuelve error si no se puede escribir.
    pub fn save(&self, path: &Path) -> Result<()> {
        let mut text =
            serde_json::to_string_pretty(self).map_err(|e| Error::parse(path, e.to_string()))?;
        text.push('\n');
        write_atomic(path, text.as_bytes())
    }

    /// `true` si Reins posee la entrada con ese identificador.
    pub fn owns(&self, id: &str) -> bool {
        self.entries.contains_key(id)
    }
}

/// Identificador estable de un destino: ruta, clase y claves.
pub fn target_id(kind: TargetKind, path: &Path, key: &[String]) -> String {
    match kind {
        TargetKind::File => format!("{}#file", path.display()),
        TargetKind::Symlink => format!("{}#link", path.display()),
        TargetKind::Block => format!("{}#block", path.display()),
        TargetKind::JsonEntry | TargetKind::TomlEntry | TargetKind::JsonArrayItem => {
            format!("{}#{}", path.display(), key.join("."))
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn load_save_roundtrip_and_ownership() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        assert_eq!(State::load(&path).unwrap(), State::default());
        let mut state = State::default();
        let id = target_id(TargetKind::File, Path::new("/x/a.md"), &[]);
        state.entries.insert(
            id.clone(),
            Entry {
                provider: Provider::Claude,
                kind: TargetKind::File,
                path: PathBuf::from("/x/a.md"),
                key: Vec::new(),
                hash: "h".into(),
                previous: None,
                label: "subagente a".into(),
            },
        );
        state.save(&path).unwrap();
        let back = State::load(&path).unwrap();
        assert!(back.owns(&id));
        assert!(!back.owns("otro"));
        assert!(std::fs::read_to_string(&path).unwrap().ends_with('\n'));
    }

    #[test]
    fn rejects_unknown_versions_and_broken_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state.json");
        std::fs::write(&path, r#"{"version": 99, "entries": {}}"#).unwrap();
        let err = State::load(&path).unwrap_err().to_string();
        assert!(err.contains("99"), "{err}");
        std::fs::write(&path, "{ roto").unwrap();
        assert!(State::load(&path).is_err());
    }

    #[test]
    fn target_ids_depend_on_kind_and_keys() {
        let path = Path::new("/c/settings.json");
        let keys = ["mcpServers".to_string(), "docs".to_string()];
        assert_eq!(
            target_id(TargetKind::Symlink, path, &[]),
            "/c/settings.json#link"
        );
        assert_eq!(
            target_id(TargetKind::Block, path, &[]),
            "/c/settings.json#block"
        );
        assert_eq!(
            target_id(TargetKind::JsonEntry, path, &keys),
            "/c/settings.json#mcpServers.docs"
        );
        assert_eq!(
            target_id(TargetKind::TomlEntry, path, &keys),
            target_id(TargetKind::JsonArrayItem, path, &keys)
        );
    }
}
