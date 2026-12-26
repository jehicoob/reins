//! Varios perfiles corporativos con uno activo (`docs/spec/19-perfiles-modulares.md`,
//! «Activación»).
//!
//! Cada corporativo vive en `corporate/<id>/` con su `policy.toml` (composición), su
//! catálogo y su historial. El activo se guarda en `settings.toml` (`active_corporate`); el
//! resto de Reins trabaja sobre él a través de [`Paths::corporate_dir`].

use crate::i18n::pick;
use crate::tr;
use serde::Serialize;

use crate::compose::{self, Composition};
use crate::error::{Error, Result};
use crate::fsutil::{read_optional, remove_dir_if_exists, write_atomic};
use crate::layer::Meta;
use crate::paths::Paths;
use crate::profile;
use crate::settings::Settings;

/// Resumen de un perfil corporativo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CorporateSummary {
    /// Identificador (nombre de la carpeta).
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// Versión declarada.
    pub version: Option<String>,
    /// Si es el activo.
    pub active: bool,
}

/// Lista los perfiles corporativos.
///
/// # Errors
/// Devuelve error si la carpeta existe y no se puede leer.
pub fn list(paths: &Paths) -> Result<Vec<CorporateSummary>> {
    let active = paths.active_corporate();
    let root = paths.corporate_root();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for entry in entries.filter_map(|e| e.ok()) {
        let id = entry.file_name().to_string_lossy().into_owned();
        let policy = entry.path().join("policy.toml");
        if id.starts_with('.') || !policy.is_file() {
            continue;
        }
        let meta = read_optional(&policy)?
            .and_then(|text| toml::from_str::<toml::Table>(&text).ok())
            .and_then(|t| t.get("meta").cloned())
            .and_then(|m| m.try_into::<Meta>().ok());
        out.push(CorporateSummary {
            name: meta
                .as_ref()
                .map(|m| m.name.clone())
                .unwrap_or_else(|| id.clone()),
            version: meta.and_then(|m| m.version),
            active: active.as_deref() == Some(id.as_str()),
            id,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Activa un corporativo, o ninguno con `None`. No escribe en los clientes.
///
/// # Errors
/// Se niega si no existe.
pub fn activate(paths: &Paths, id: Option<&str>) -> Result<()> {
    if let Some(id) = id
        && !paths.corporate_dir_of(id).join("policy.toml").is_file()
    {
        return Err(Error::Refused(tr!(
            "no existe el perfil corporativo «{id}»",
            "the corporate profile “{id}” does not exist"
        )));
    }
    let mut settings = Settings::load(paths)?;
    settings.active_corporate = id.map(str::to_string);
    settings.save(paths)
}

/// Crea un corporativo vacío con ese nombre y lo activa. Devuelve su identificador.
///
/// # Errors
/// Se niega si el nombre queda vacío.
pub fn create(paths: &Paths, name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Refused(
            pick(
                "el perfil corporativo necesita un nombre",
                "the corporate profile needs a name",
            )
            .into(),
        ));
    }
    let base = profile::slugify(name);
    let base = if base.is_empty() {
        "corporativo".to_string()
    } else {
        base
    };
    let mut id = base.clone();
    let mut n = 2;
    while paths.corporate_dir_of(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    let comp = Composition {
        schema: compose::SCHEMA,
        meta: Some(Meta {
            name: name.to_string(),
            description: None,
            version: Some("1.0.0".into()),
        }),
        ..Default::default()
    };
    let dir = paths.corporate_dir_of(&id);
    std::fs::create_dir_all(dir.join("catalog")).map_err(|e| Error::io(&dir, e))?;
    write_atomic(
        &dir.join("policy.toml"),
        compose::to_toml(&comp)?.as_bytes(),
    )?;
    activate(paths, Some(&id))?;
    crate::history::archive(paths, crate::history::Reason::Save, None)?;
    Ok(id)
}

/// Borra un corporativo que no esté activo, con su catálogo e historial.
///
/// # Errors
/// Se niega si es el activo o no existe.
pub fn delete(paths: &Paths, id: &str) -> Result<()> {
    if paths.active_corporate().as_deref() == Some(id) {
        return Err(Error::Refused(
            pick(
                "no se puede borrar el corporativo activo; activa otro o ninguno antes",
                "the active corporate profile cannot be deleted; activate another one or none \
                 first",
            )
            .into(),
        ));
    }
    let dir = paths.corporate_dir_of(id);
    if id.is_empty()
        || id.contains('/')
        || id.starts_with('.')
        || !dir.join("policy.toml").is_file()
    {
        return Err(Error::Refused(tr!(
            "no existe el perfil corporativo «{id}»",
            "the corporate profile “{id}” does not exist"
        )));
    }
    remove_dir_if_exists(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn several_corporates_one_active() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        crate::migrate::ensure(&paths).unwrap();
        let acme = create(&paths, "Trabajo Acme").unwrap();
        let other = create(&paths, "Cliente X").unwrap();
        assert_eq!(paths.active_corporate().as_deref(), Some(other.as_str()));
        assert!(profile::load_policy(&paths).unwrap().is_some());
        activate(&paths, Some(&acme)).unwrap();
        let names: Vec<(String, bool)> = list(&paths)
            .unwrap()
            .into_iter()
            .map(|c| (c.id, c.active))
            .collect();
        assert_eq!(names, vec![(other.clone(), false), (acme.clone(), true)]);
        assert!(delete(&paths, &acme).is_err(), "no se borra el activo");
        activate(&paths, None).unwrap();
        assert!(
            profile::load_policy(&paths).unwrap().is_none(),
            "sin corporativo activo"
        );
        delete(&paths, &other).unwrap();
        assert_eq!(list(&paths).unwrap().len(), 1);
    }

    #[test]
    fn refusals_duplicates_and_folders_without_policy() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        assert!(list(&paths).unwrap().is_empty(), "sin carpeta corporativa");
        assert!(create(&paths, "   ").is_err());
        let err = activate(&paths, Some("fantasma")).unwrap_err().to_string();
        assert!(err.contains("fantasma"), "{err}");

        let first = create(&paths, "Acme").unwrap();
        let second = create(&paths, "Acme").unwrap();
        assert_eq!((first.as_str(), second.as_str()), ("acme", "acme-2"));
        // Carpetas que no son corporativos y uno sin `[meta]`, que usa su id como nombre.
        std::fs::create_dir_all(paths.corporate_dir_of(".oculto")).unwrap();
        std::fs::write(paths.corporate_dir_of(".oculto").join("policy.toml"), "").unwrap();
        std::fs::create_dir_all(paths.corporate_dir_of("vacio")).unwrap();
        std::fs::create_dir_all(paths.corporate_dir_of("sin-meta")).unwrap();
        std::fs::write(
            paths.corporate_dir_of("sin-meta").join("policy.toml"),
            "schema = 2\n",
        )
        .unwrap();
        let mut found: Vec<(String, String, Option<String>)> = list(&paths)
            .unwrap()
            .into_iter()
            .map(|c| (c.id, c.name, c.version))
            .collect();
        // A igual nombre, el orden depende del sistema de archivos.
        found.sort();
        assert_eq!(
            found,
            vec![
                ("acme".into(), "Acme".into(), Some("1.0.0".into())),
                ("acme-2".into(), "Acme".into(), Some("1.0.0".into())),
                ("sin-meta".into(), "sin-meta".into(), None),
            ]
        );
        for bad in ["", "a/b", ".oculto", "vacio", "no-existe"] {
            assert!(delete(&paths, bad).is_err(), "{bad}");
        }
        assert!(paths.corporate_dir_of("vacio").is_dir());
        delete(&paths, "sin-meta").unwrap();
        assert!(!paths.corporate_dir_of("sin-meta").exists());
    }

    #[test]
    fn create_fails_when_the_corporate_folder_is_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        std::fs::create_dir_all(&paths.reins_home).unwrap();
        std::fs::write(paths.corporate_root(), "no es una carpeta").unwrap();
        assert!(create(&paths, "Acme").is_err());
        assert_eq!(paths.active_corporate(), None);
    }
}
