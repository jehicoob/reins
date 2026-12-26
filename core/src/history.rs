//! Historial local de versiones de la política corporativa.
//!
//! Cada estado de la política (texto y skills) se archiva en
//! `corporate/history/<id>/` con un `entry.json` que lo describe. Desde aquí se listan,
//! comparan, restauran y exportan las versiones. Ver `docs/spec/12-versionado.md`.
//!
//! Una entrada solo es válida cuando tiene `entry.json`: se escribe al final, de modo que
//! una copia interrumpida nunca aparece en el listado.

use crate::i18n::pick;
use crate::tr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::bundle::{self, BundleKind, ExportReport};
use crate::diff::{DiffLine, diff_lines};
use crate::error::{Error, Result};
use crate::fsutil::{
    copy_dir, dir_hash, now_secs, read_optional, remove_dir_if_exists, sha256_hex, write_atomic,
};
use crate::layer::{self, parse_version};
use crate::paths::Paths;
use crate::profile;

/// Motivo por el que se archivó una versión.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Reason {
    /// Edición desde el editor, el CLI o una operación que modifica la política.
    Save,
    /// Importación de un paquete `.reins`.
    Import,
    /// Restauración de una versión anterior.
    Restore,
    /// Estado previo que aún no estaba archivado (por ejemplo, una política de 0.3).
    Snapshot,
}

/// Descripción de una versión archivada (`entry.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    /// Identificador: nombre de la carpeta (`<seq>-<versión>`).
    pub id: String,
    /// Número de orden; la entrada más reciente tiene el mayor.
    pub seq: u64,
    /// Versión declarada en `[meta]`, si la hay.
    pub version: Option<String>,
    /// Nombre de la política en ese momento.
    pub name: String,
    /// Segundos desde 1970.
    pub created_at: u64,
    /// Motivo.
    pub reason: Reason,
    /// Origen: archivo importado o entrada restaurada.
    pub source: Option<String>,
    /// Skills incluidas en la copia.
    #[serde(default)]
    pub skills: Vec<String>,
}

/// Diferencia entre dos versiones.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionDiff {
    /// Diferencia del texto de la política, de la primera a la segunda.
    pub lines: Vec<DiffLine>,
    /// Skills que solo están en la segunda.
    pub skills_added: Vec<String>,
    /// Skills que solo están en la primera.
    pub skills_removed: Vec<String>,
    /// Skills presentes en ambas con contenido distinto.
    pub skills_changed: Vec<String>,
}

/// Carpeta del historial.
pub fn history_dir(paths: &Paths) -> PathBuf {
    paths.corporate_dir().join("history")
}

/// Catálogo del corporativo activo: se archiva entero con cada versión.
fn catalog_dir(paths: &Paths) -> PathBuf {
    paths.corporate_dir().join("catalog")
}

/// Skills de una versión archivada: en su catálogo o, en las anteriores al esquema 2, en
/// `skills/`.
fn entry_skills(dir: &Path) -> PathBuf {
    let catalog = dir.join("catalog").join("skills");
    if catalog.is_dir() {
        catalog
    } else {
        dir.join("skills")
    }
}

/// Nombre y versión de una política (de cualquier esquema), sin validarla entera.
fn meta_of(text: &str, path: &Path) -> Result<layer::Meta> {
    let table: toml::Table = toml::from_str(text).map_err(|e| Error::parse(path, e.to_string()))?;
    Ok(table
        .get("meta")
        .cloned()
        .and_then(|m| m.try_into::<layer::Meta>().ok())
        .unwrap_or_default())
}

/// Carpeta de una entrada. Se niega ante identificadores que podrían salir del historial.
fn entry_dir(paths: &Paths, id: &str) -> Result<PathBuf> {
    let valid = !id.is_empty()
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
    if !valid {
        return Err(Error::Refused(tr!(
            "identificador de versión inválido: «{id}»",
            "invalid version identifier: “{id}”"
        )));
    }
    let dir = history_dir(paths).join(id);
    if !dir.join("entry.json").is_file() {
        return Err(Error::Refused(tr!(
            "no existe la versión «{id}»",
            "version “{id}” does not exist"
        )));
    }
    Ok(dir)
}

/// Lista las versiones archivadas, la más reciente primero.
///
/// # Errors
/// Devuelve error si un `entry.json` existe pero no se puede interpretar.
pub fn list(paths: &Paths) -> Result<Vec<HistoryEntry>> {
    let Ok(dirs) = std::fs::read_dir(history_dir(paths)) else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for dir in dirs.filter_map(|e| e.ok()).map(|e| e.path()) {
        let file = dir.join("entry.json");
        let Some(text) = read_optional(&file)? else {
            continue;
        };
        let entry: HistoryEntry =
            serde_json::from_str(&text).map_err(|e| Error::parse(&file, e.to_string()))?;
        entries.push(entry);
    }
    entries.sort_by_key(|e| std::cmp::Reverse(e.seq));
    Ok(entries)
}

/// Texto de la política archivada.
///
/// # Errors
/// Se niega si la versión no existe.
pub fn load_text(paths: &Paths, id: &str) -> Result<String> {
    let file = entry_dir(paths, id)?.join("policy.toml");
    std::fs::read_to_string(&file).map_err(|e| Error::io(&file, e))
}

/// Huella conjunta de un texto de política y una carpeta de skills.
fn fingerprint(text: &str, skills: &Path) -> Result<String> {
    let skills_hash = if skills.is_dir() {
        dir_hash(skills)?
    } else {
        String::new()
    };
    Ok(sha256_hex(
        format!("{}\n{skills_hash}", sha256_hex(text.as_bytes())).as_bytes(),
    ))
}

/// Archiva el estado actual de la política si difiere de la última versión.
///
/// Devuelve la entrada creada, o `None` si no hay política o no ha cambiado.
///
/// # Errors
/// Devuelve error si la política no es válida o no se puede copiar.
pub fn archive(
    paths: &Paths,
    reason: Reason,
    source: Option<&str>,
) -> Result<Option<HistoryEntry>> {
    let Some(text) = profile::load_policy_text(paths)? else {
        return Ok(None);
    };
    let current = fingerprint(&text, &catalog_dir(paths))?;
    let entries = list(paths)?;
    if let Some(latest) = entries.first() {
        let dir = history_dir(paths).join(&latest.id);
        let old_text = read_optional(&dir.join("policy.toml"))?.unwrap_or_default();
        let archived = if dir.join("catalog").is_dir() {
            dir.join("catalog")
        } else {
            dir.join("skills")
        };
        if fingerprint(&old_text, &archived)? == current {
            return Ok(None);
        }
    }

    let meta = meta_of(&text, &paths.corporate_policy())?;
    let seq = entries.first().map_or(1, |e| e.seq + 1);
    let id = format!(
        "{seq:04}-{}",
        meta.version.as_deref().unwrap_or("unversioned")
    );
    // Una carpeta sin `entry.json` es una copia interrumpida: se descarta.
    remove_dir_if_exists(&history_dir(paths).join(&id))?;
    let dir = history_dir(paths).join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    write_atomic(&dir.join("policy.toml"), text.as_bytes())?;
    let mut skills = Vec::new();
    if catalog_dir(paths).is_dir() {
        copy_dir(&catalog_dir(paths), &dir.join("catalog"))?;
        skills = skill_names(&entry_skills(&dir))?.into_keys().collect();
    }
    let entry = HistoryEntry {
        id,
        seq,
        version: meta.version,
        name: meta.name,
        created_at: now_secs(),
        reason,
        source: source.map(str::to_string),
        skills,
    };
    let json = serde_json::to_string_pretty(&entry)
        .map_err(|e| Error::parse(&dir.join("entry.json"), e.to_string()))?;
    write_atomic(&dir.join("entry.json"), json.as_bytes())?;
    Ok(Some(entry))
}

/// Skills de una carpeta con la huella de cada una.
fn skill_names(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let Ok(dirs) = std::fs::read_dir(root) else {
        return Ok(out);
    };
    for dir in dirs.filter_map(|e| e.ok()).map(|e| e.path()) {
        if dir.is_dir() {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            out.insert(name, dir_hash(&dir)?);
        }
    }
    Ok(out)
}

/// Compara la versión `from` con `to`, o con la política actual si `to` es `None`.
///
/// # Errors
/// Se niega si alguna versión no existe o no hay política actual.
pub fn diff(paths: &Paths, from: &str, to: Option<&str>) -> Result<VersionDiff> {
    let from_dir = entry_dir(paths, from)?;
    let from_text = load_text(paths, from)?;
    let (to_text, to_skills) = match to {
        Some(id) => (load_text(paths, id)?, entry_skills(&entry_dir(paths, id)?)),
        None => (
            profile::load_policy_text(paths)?.ok_or_else(|| {
                Error::Refused(
                    pick(
                        "no hay política corporativa actual",
                        "there is no current corporate policy",
                    )
                    .into(),
                )
            })?,
            catalog_dir(paths).join("skills"),
        ),
    };
    let old = skill_names(&entry_skills(&from_dir))?;
    let new = skill_names(&to_skills)?;
    Ok(VersionDiff {
        lines: diff_lines(&from_text, &to_text),
        skills_added: new
            .keys()
            .filter(|k| !old.contains_key(*k))
            .cloned()
            .collect(),
        skills_removed: old
            .keys()
            .filter(|k| !new.contains_key(*k))
            .cloned()
            .collect(),
        skills_changed: old
            .iter()
            .filter(|(k, hash)| new.get(*k).is_some_and(|h| h != *hash))
            .map(|(k, _)| k.clone())
            .collect(),
    })
}

/// Restaura una versión: reemplaza la política y sus skills por la copia archivada.
///
/// No escribe en Claude Code ni en Codex; eso ocurre al aplicar. Devuelve la entrada
/// `restore` creada (o `None` si el estado ya era idéntico a la última versión).
///
/// # Errors
/// Se niega si la versión no existe o su política no es válida.
pub fn restore(paths: &Paths, id: &str) -> Result<Option<HistoryEntry>> {
    let dir = entry_dir(paths, id)?;
    let text = load_text(paths, id)?;
    if crate::compose::is_composition(&text) {
        crate::compose::parse(&text, &dir.join("policy.toml"))?;
    } else {
        layer::parse(&text, &dir.join("policy.toml"))?;
    }
    archive(paths, Reason::Snapshot, None)?;

    // El catálogo se prepara al lado y se intercambia al final para no quedar a medias.
    let staging = paths.corporate_dir().join(".catalog-restore");
    remove_dir_if_exists(&staging)?;
    if dir.join("catalog").is_dir() {
        copy_dir(&dir.join("catalog"), &staging)?;
    } else if dir.join("skills").is_dir() {
        copy_dir(&dir.join("skills"), &staging.join("skills"))?;
    } else {
        std::fs::create_dir_all(&staging).map_err(|e| Error::io(&staging, e))?;
    }
    remove_dir_if_exists(&catalog_dir(paths))?;
    std::fs::rename(&staging, catalog_dir(paths)).map_err(|e| Error::io(&staging, e))?;
    write_atomic(&paths.corporate_policy(), text.as_bytes())?;
    archive(paths, Reason::Restore, Some(id))
}

/// Exporta una versión archivada como paquete `.reins` de tipo política.
///
/// # Errors
/// Se niega si la versión no existe o no se puede escribir el paquete.
pub fn export(paths: &Paths, id: &str, out: &Path) -> Result<ExportReport> {
    let dir = entry_dir(paths, id)?;
    let text = load_text(paths, id)?;
    let catalog = crate::catalog::Catalog::at(dir.join("catalog"));
    let skills = entry_skills(&dir);
    bundle::write_bundle(
        BundleKind::Policy,
        &text,
        &catalog,
        |name| skills.join(name),
        out,
    )
}

/// `true` si `incoming` es una versión anterior a `current`. Sin versión en alguno de los
/// dos lados no se puede comparar y devuelve `false`.
pub fn is_downgrade(current: Option<&str>, incoming: Option<&str>) -> bool {
    match (
        current.and_then(parse_version),
        incoming.and_then(parse_version),
    ) {
        (Some(current), Some(incoming)) => incoming < current,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    #[test]
    fn downgrade_compares_numerically() {
        assert!(is_downgrade(Some("1.10.0"), Some("1.9.0")));
        assert!(!is_downgrade(Some("1.9.0"), Some("1.10.0")));
        assert!(is_downgrade(Some("1.0.0"), Some("1.0.0-rc1")));
        assert!(!is_downgrade(Some("1.0"), Some("1.0.0")));
        assert!(!is_downgrade(None, Some("0.1.0")));
        assert!(!is_downgrade(Some("1.0.0"), None));
    }

    #[test]
    fn invalid_ids_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        assert!(entry_dir(&paths, "../policy").is_err());
        assert!(entry_dir(&paths, ".hidden").is_err());
        assert!(entry_dir(&paths, "0001-1.0.0").is_err(), "no existe");
    }

    /// Escribe a mano una entrada del historial (por ejemplo, una anterior al esquema 2).
    fn manual_entry(paths: &Paths, seq: u64, id: &str, policy: &str) -> PathBuf {
        let dir = history_dir(paths).join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("policy.toml"), policy).unwrap();
        let entry = HistoryEntry {
            id: id.into(),
            seq,
            version: None,
            name: "Acme".into(),
            created_at: 0,
            reason: Reason::Save,
            source: None,
            skills: Vec::new(),
        };
        std::fs::write(
            dir.join("entry.json"),
            serde_json::to_string(&entry).unwrap(),
        )
        .unwrap();
        dir
    }

    #[test]
    fn legacy_entries_can_be_listed_compared_exported_and_restored() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        crate::corporate::create(&paths, "Acme").unwrap();
        let first = list(&paths).unwrap()[0].id.clone();
        // Entrada del esquema 1: la política es una capa y las skills están en `skills/`.
        let legacy = manual_entry(
            &paths,
            2,
            "0002-legacy",
            "schema = 1\n[meta]\nname = \"Acme\"\n\n[[skills]]\nname = \"pdf\"\n",
        );
        std::fs::create_dir_all(legacy.join("skills/pdf")).unwrap();
        std::fs::write(
            legacy.join("skills/pdf/SKILL.md"),
            "---\nname: pdf\ndescription: PDFs\n---\nCuerpo\n",
        )
        .unwrap();
        std::fs::write(legacy.join("skills/LEEME.txt"), "no es una skill").unwrap();
        // Copia interrumpida (sin entry.json): no aparece.
        std::fs::create_dir_all(history_dir(&paths).join("0003-roto")).unwrap();
        let ids: Vec<String> = list(&paths).unwrap().into_iter().map(|e| e.id).collect();
        assert_eq!(ids, vec!["0002-legacy".to_string(), first.clone()]);

        let changes = diff(&paths, &first, Some("0002-legacy")).unwrap();
        assert_eq!(changes.skills_added, vec!["pdf".to_string()]);
        assert!(changes.skills_removed.is_empty() && changes.skills_changed.is_empty());

        let out = dir.path().join("legacy.reins");
        let report = export(&paths, "0002-legacy", &out).unwrap();
        assert_eq!(report.skills, vec!["pdf".to_string()]);
        assert!(out.is_file());

        let restored = restore(&paths, "0002-legacy").unwrap().unwrap();
        assert_eq!(restored.reason, Reason::Restore);
        assert_eq!(restored.source.as_deref(), Some("0002-legacy"));
        assert_eq!(restored.skills, vec!["pdf".to_string()]);
        assert!(catalog_dir(&paths).join("skills/pdf/SKILL.md").is_file());
    }

    #[test]
    fn restoring_an_entry_without_pieces_empties_the_catalog() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        crate::corporate::create(&paths, "Acme").unwrap();
        std::fs::create_dir_all(catalog_dir(&paths).join("skills/vieja")).unwrap();
        std::fs::write(catalog_dir(&paths).join("skills/vieja/SKILL.md"), "x").unwrap();
        manual_entry(
            &paths,
            9,
            "0009-vacia",
            "schema = 2\n[meta]\nname = \"Acme\"\nversion = \"2.0.0\"\n",
        );
        restore(&paths, "0009-vacia").unwrap();
        assert!(catalog_dir(&paths).is_dir());
        assert!(!catalog_dir(&paths).join("skills").exists());
        assert!(
            profile::load_policy_text(&paths)
                .unwrap()
                .unwrap()
                .contains("2.0.0")
        );
    }

    #[test]
    fn diff_against_current_needs_a_policy() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        crate::corporate::create(&paths, "Acme").unwrap();
        let first = list(&paths).unwrap()[0].id.clone();
        let same = diff(&paths, &first, None).unwrap();
        assert!(
            same.lines
                .iter()
                .all(|l| l.kind == crate::diff::LineKind::Same)
        );
        std::fs::remove_file(paths.corporate_policy()).unwrap();
        let err = diff(&paths, &first, None).unwrap_err().to_string();
        assert!(err.contains("no hay política"), "{err}");
        assert_eq!(archive(&paths, Reason::Save, None).unwrap(), None);
    }

    #[test]
    fn damaged_entries_and_policies_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        crate::corporate::create(&paths, "Acme").unwrap();
        // Política que no es TOML: no se puede archivar.
        std::fs::write(paths.corporate_policy(), "= = =").unwrap();
        assert!(archive(&paths, Reason::Save, None).is_err());
        // Entrada sin policy.toml: existe, pero no se puede leer su texto.
        let broken = manual_entry(&paths, 5, "0005-sin-texto", "");
        std::fs::remove_file(broken.join("policy.toml")).unwrap();
        assert!(load_text(&paths, "0005-sin-texto").is_err());
        // entry.json dañado: el listado falla en vez de ocultarlo.
        std::fs::write(broken.join("entry.json"), "{ roto").unwrap();
        assert!(list(&paths).is_err());
    }
}
