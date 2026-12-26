//! Posiciones del lienzo guardadas por perfil (`docs/spec/16-lienzo.md`).
//!
//! Es estado de la interfaz, no configuración: no viaja en las exportaciones ni influye
//! en lo que se aplica. Un archivo ausente o dañado equivale a «sin posiciones»: el
//! lienzo usa entonces la disposición por filas.

use crate::tr;
use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::fsutil::{remove_if_exists, write_atomic};
use crate::layer::is_kebab_case;
use crate::paths::Paths;
use crate::profile::POLICY_TARGET;

/// Versión del formato del archivo.
const VERSION: u32 = 1;
/// Nodos como máximo en un archivo (el lienzo real tiene unas decenas).
const MAX_NODES: usize = 500;
/// Coordenada máxima admitida, en píxeles del lienzo.
const MAX_COORD: f64 = 100_000.0;

/// Punto del lienzo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Coordenada horizontal.
    pub x: f64,
    /// Coordenada vertical.
    pub y: f64,
}

/// Posiciones guardadas de un perfil o de la política.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Canvas {
    /// Versión del formato.
    #[serde(default)]
    pub version: u32,
    /// Posición por identificador de nodo (`agent:reviewer`, `mcp:context7`…).
    #[serde(default)]
    pub nodes: BTreeMap<String, Point>,
}

/// Archivo de posiciones de `target`: un identificador de perfil o `@policy`.
///
/// # Errors
/// Se niega si el identificador de perfil no es válido (evita salir de la carpeta).
pub fn file(paths: &Paths, target: &str) -> Result<PathBuf> {
    if target == POLICY_TARGET {
        return Ok(paths.corporate_dir().join("canvas.json"));
    }
    if !is_kebab_case(target) {
        return Err(Error::Refused(tr!(
            "perfil no válido: «{target}»",
            "invalid profile: “{target}”"
        )));
    }
    Ok(paths.profiles_dir().join(target).join("canvas.json"))
}

/// Lee las posiciones; si no hay o el archivo está dañado, devuelve un lienzo vacío.
///
/// # Errors
/// Solo si el identificador no es válido.
pub fn load(paths: &Paths, target: &str) -> Result<Canvas> {
    let path = file(paths, target)?;
    let canvas = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Canvas>(&text).ok())
        .filter(|c| valid(c).is_ok())
        .unwrap_or_default();
    Ok(canvas)
}

/// Guarda las posiciones (escritura atómica).
///
/// # Errors
/// Se niega si hay demasiados nodos, identificadores raros o coordenadas no finitas.
pub fn save(paths: &Paths, target: &str, canvas: &Canvas) -> Result<()> {
    valid(canvas)?;
    let path = file(paths, target)?;
    let doc = Canvas {
        version: VERSION,
        nodes: canvas.nodes.clone(),
    };
    let text = serde_json::to_string_pretty(&doc).map_err(|e| {
        Error::Refused(tr!(
            "no se pudo serializar el lienzo: {e}",
            "could not serialize the canvas: {e}"
        ))
    })?;
    write_atomic(&path, text.as_bytes())
}

/// Borra las posiciones guardadas («Ordenar»).
///
/// # Errors
/// Devuelve error si el archivo existe y no se puede borrar.
pub fn clear(paths: &Paths, target: &str) -> Result<()> {
    remove_if_exists(&file(paths, target)?)
}

/// Comprueba límites y formato antes de aceptar un lienzo.
fn valid(canvas: &Canvas) -> Result<()> {
    if canvas.nodes.len() > MAX_NODES {
        return Err(Error::Refused(tr!(
            "demasiados nodos en el lienzo ({}; máximo {MAX_NODES})",
            "too many nodes on the canvas ({}; maximum {MAX_NODES})",
            canvas.nodes.len()
        )));
    }
    for (id, point) in &canvas.nodes {
        let id_ok = !id.is_empty()
            && id.len() <= 128
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.' | '@'));
        let point_ok = [point.x, point.y]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= MAX_COORD);
        if !id_ok || !point_ok {
            return Err(Error::Refused(tr!(
                "posición no válida para «{id}»",
                "invalid position for “{id}”"
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_loads_and_clears_per_profile() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let mut canvas = Canvas::default();
        canvas
            .nodes
            .insert("agent:reviewer".into(), Point { x: 320.0, y: 480.0 });
        save(&paths, "personal", &canvas).unwrap();
        let loaded = load(&paths, "personal").unwrap();
        assert_eq!(loaded.version, VERSION);
        assert_eq!(loaded.nodes, canvas.nodes);
        assert!(load(&paths, POLICY_TARGET).unwrap().nodes.is_empty());
        clear(&paths, "personal").unwrap();
        assert!(load(&paths, "personal").unwrap().nodes.is_empty());
    }

    #[test]
    fn rejects_bad_targets_and_values_and_ignores_damaged_files() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        assert!(file(&paths, "../fuera").is_err());
        let mut bad = Canvas::default();
        bad.nodes.insert(
            "main".into(),
            Point {
                x: f64::NAN,
                y: 0.0,
            },
        );
        assert!(save(&paths, "personal", &bad).is_err());
        let path = file(&paths, "personal").unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{ no es json").unwrap();
        assert!(load(&paths, "personal").unwrap().nodes.is_empty());
    }

    #[test]
    fn rejects_too_many_nodes_bad_ids_and_huge_coordinates() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let mut many = Canvas::default();
        for i in 0..=MAX_NODES {
            many.nodes.insert(format!("n{i}"), Point { x: 0.0, y: 0.0 });
        }
        let err = save(&paths, "personal", &many).unwrap_err().to_string();
        assert!(err.contains("demasiados nodos"), "{err}");
        let mut bad_id = Canvas::default();
        bad_id
            .nodes
            .insert("con espacio".into(), Point { x: 1.0, y: 1.0 });
        assert!(save(&paths, "personal", &bad_id).is_err());
        let mut far = Canvas::default();
        far.nodes.insert(
            "main".into(),
            Point {
                x: MAX_COORD * 2.0,
                y: 0.0,
            },
        );
        assert!(save(&paths, "personal", &far).is_err());
        // Nada de lo rechazado llegó a escribirse y borrar sin archivo no falla.
        assert!(!file(&paths, "personal").unwrap().exists());
        clear(&paths, "personal").unwrap();
    }
}
