//! Perfiles personales y política corporativa almacenados por Reins.
//!
//! Cada perfil vive en `profiles/<id>/profile.toml`. El perfil activo, guardado en
//! `settings.toml`, actúa como capa personal. La política corporativa vive en
//! `corporate/policy.toml`. Ver `docs/spec/07-perfiles.md`.

use crate::i18n::pick;
use crate::tr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::catalog::Catalog;
use crate::compose;
use crate::error::{Error, Result};
use crate::fsutil::{read_optional, remove_dir_if_exists, write_atomic};
use crate::history::{self, Reason};
use crate::layer::{self, Layer, Meta, SCHEMA_VERSION, is_kebab_case};
use crate::paths::Paths;
use crate::settings::Settings;

/// Resumen de un perfil para listados.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProfileSummary {
    /// Identificador (nombre de la carpeta).
    pub id: String,
    /// Nombre visible.
    pub name: String,
    /// Descripción.
    pub description: Option<String>,
    /// Si es el perfil activo.
    pub active: bool,
    /// Número de subagentes.
    pub agents: usize,
    /// Número de servidores MCP.
    pub mcp: usize,
    /// Número de skills.
    pub skills: usize,
    /// Problema al leerlo, si lo hay (el resto de campos queda vacío).
    pub problem: Option<String>,
}

/// Archivo de un perfil.
pub fn profile_file(paths: &Paths, id: &str) -> PathBuf {
    paths.profiles_dir().join(id).join("profile.toml")
}

/// Lista los perfiles ordenados por nombre.
///
/// # Errors
/// Devuelve error si no se pueden leer los ajustes.
pub fn list(paths: &Paths) -> Result<Vec<ProfileSummary>> {
    let active = Settings::load(paths)?.active_profile;
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(paths.profiles_dir()) else {
        return Ok(out);
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let id = entry.file_name().to_string_lossy().into_owned();
        if !entry.path().join("profile.toml").is_file() {
            continue;
        }
        let summary = match load(paths, &id) {
            Ok(layer) => ProfileSummary {
                name: display_name(&layer, &id),
                description: layer.meta.as_ref().and_then(|m| m.description.clone()),
                active: active.as_deref() == Some(id.as_str()),
                agents: layer.agents.len(),
                mcp: layer.mcp.len(),
                skills: layer.skills.len(),
                problem: None,
                id,
            },
            Err(err) => ProfileSummary {
                name: id.clone(),
                description: None,
                active: active.as_deref() == Some(id.as_str()),
                agents: 0,
                mcp: 0,
                skills: 0,
                problem: Some(err.to_string()),
                id,
            },
        };
        out.push(summary);
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    Ok(out)
}

/// Nombre visible: el de `[meta]` o, si falta, el identificador.
fn display_name(layer: &Layer, id: &str) -> String {
    layer
        .meta
        .as_ref()
        .map(|m| m.name.clone())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| id.to_string())
}

/// Lee un perfil. Los agentes con archivo nativo llevan la descripción de ese archivo.
///
/// # Errors
/// Devuelve error si no existe o no es válido.
pub fn load(paths: &Paths, id: &str) -> Result<Layer> {
    let path = profile_file(paths, id);
    let text = read_optional(&path)?.ok_or_else(|| {
        Error::Refused(tr!(
            "no existe el perfil «{id}»",
            "the profile “{id}” does not exist"
        ))
    })?;
    let mut layer = parse_profile_text(paths, &text, &path)?;
    // La descripción de un agente con archivo nativo es la de ese archivo (spec 02).
    crate::subagent::use_native_descriptions(&mut layer.agents);
    Ok(layer)
}

/// Texto del perfil tal como está en disco.
///
/// # Errors
/// Devuelve error si no existe.
pub fn load_text(paths: &Paths, id: &str) -> Result<String> {
    let path = profile_file(paths, id);
    read_optional(&path)?.ok_or_else(|| {
        Error::Refused(tr!(
            "no existe el perfil «{id}»",
            "the profile “{id}” does not exist"
        ))
    })
}

/// Catálogo personal de piezas.
pub fn personal_catalog(paths: &Paths) -> Catalog {
    Catalog::at(paths.catalog_dir())
}

/// Catálogo del corporativo activo (exista o no).
pub fn corporate_catalog(paths: &Paths) -> Catalog {
    Catalog::at(paths.corporate_dir().join("catalog"))
}

/// Interpreta el texto de un perfil personal: una composición (esquema 2), que se resuelve
/// con el catálogo personal y el del corporativo activo, o una capa del esquema 1.
///
/// # Errors
/// Devuelve error si no es válido o le faltan piezas.
pub fn parse_profile_text(paths: &Paths, text: &str, path: &Path) -> Result<Layer> {
    if !compose::is_composition(text) {
        return layer::parse(text, path);
    }
    let comp = compose::parse(text, path)?;
    let own = personal_catalog(paths);
    let corporate = corporate_catalog(paths);
    let active = paths.corporate_dir().join("policy.toml").is_file();
    let (mut layer, notes) = compose::resolve(
        &comp,
        &compose::Catalogs {
            own: &own,
            corporate: active.then_some(&corporate),
        },
    )
    .map_err(|e| Error::parse(path, e.to_string()))?;
    layer.notes = notes;
    Ok(layer)
}

/// Interpreta el texto de una política corporativa (esquema 1 o 2) con su propio catálogo.
///
/// # Errors
/// Devuelve error si no es válida o le faltan piezas.
pub fn parse_policy_text(paths: &Paths, text: &str, path: &Path) -> Result<Layer> {
    if !compose::is_composition(text) {
        return layer::parse(text, path);
    }
    let comp = compose::parse(text, path)?;
    let own = corporate_catalog(paths);
    let (mut layer, notes) = compose::resolve(
        &comp,
        &compose::Catalogs {
            own: &own,
            corporate: None,
        },
    )
    .map_err(|e| Error::parse(path, e.to_string()))?;
    layer.notes = notes;
    Ok(layer)
}

/// Composición de un perfil personal a partir de una capa: guarda sus piezas en el catálogo
/// personal y conserva lo que la capa no expresa de la composición actual (`existing`).
///
/// # Errors
/// Devuelve error si una pieza no se puede guardar.
pub fn profile_composition(paths: &Paths, layer: &Layer, existing: Option<&str>) -> Result<String> {
    let existing = existing
        .filter(|t| compose::is_composition(t))
        .and_then(|t| compose::parse(t, Path::new("<perfil>")).ok());
    let comp = compose::decompose(
        layer,
        &personal_catalog(paths),
        &paths.home,
        existing.as_ref(),
    )?;
    compose::to_toml(&comp)
}

/// Guarda un perfil estructurado (por ejemplo, desde los formularios): sus piezas van al
/// catálogo y el perfil queda como composición (esquema 2).
///
/// # Errors
/// Se niega si el perfil no es válido.
pub fn save(paths: &Paths, id: &str, profile: &Layer) -> Result<()> {
    let path = profile_file(paths, id);
    if !path.is_file() {
        return Err(Error::Refused(tr!(
            "no existe el perfil «{id}»",
            "the profile “{id}” does not exist"
        )));
    }
    let existing = read_optional(&path)?;
    let text = profile_composition(paths, profile, existing.as_deref())?;
    save_text(paths, id, &text)
}

/// Guarda el texto de un perfil tras validarlo. Un texto del esquema 1 se convierte en
/// composición (sus piezas van al catálogo).
///
/// # Errors
/// Se niega si el texto no es válido o si el perfil no existe.
pub fn save_text(paths: &Paths, id: &str, text: &str) -> Result<()> {
    let path = profile_file(paths, id);
    let Some(saved) = read_optional(&path)? else {
        return Err(Error::Refused(tr!(
            "no existe el perfil «{id}»",
            "the profile “{id}” does not exist"
        )));
    };
    reject_mark(Some(&saved), text)?;
    if !compose::is_composition(text) {
        let layer = layer::parse(text, &path)?;
        return save(paths, id, &layer);
    }
    parse_profile_text(paths, text, &path)?;
    write_atomic(&path, text.as_bytes())
}

/// Se niega si `text` añade la marca de un secreto oculto (spec 24, 6): se guardaría en lugar
/// del valor.
fn reject_mark(saved: Option<&str>, text: &str) -> Result<()> {
    match crate::redact::mark_problem(saved, text) {
        Some(why) => Err(Error::Refused(tr!("el texto {why}", "the text {why}"))),
        None => Ok(()),
    }
}

/// Crea un perfil vacío o como copia de otro. Devuelve su identificador.
///
/// # Errors
/// Se niega si el nombre queda vacío o si el perfil de origen no existe.
pub fn create(paths: &Paths, name: &str, copy_of: Option<&str>) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Refused(
            pick("el perfil necesita un nombre", "the profile needs a name").into(),
        ));
    }
    let mut profile = match copy_of {
        Some(source) => load(paths, source)?,
        None => Layer {
            schema: SCHEMA_VERSION,
            ..Default::default()
        },
    };
    let description = profile.meta.as_ref().and_then(|m| m.description.clone());
    profile.meta = Some(Meta {
        name: name.to_string(),
        description,
        version: None,
    });
    create_from_layer(paths, &profile)
}

/// Crea un perfil nuevo a partir de una capa ya validada. Devuelve su identificador.
///
/// # Errors
/// Devuelve error si no se puede escribir.
pub fn create_from_layer(paths: &Paths, profile: &Layer) -> Result<String> {
    let base = profile
        .meta
        .as_ref()
        .map(|m| m.name.as_str())
        .unwrap_or("perfil");
    let id = unique_id(paths, &slugify(base));
    let text = profile_composition(paths, profile, None)?;
    parse_profile_text(paths, &text, &profile_file(paths, &id))?;
    write_atomic(&profile_file(paths, &id), text.as_bytes())?;
    Ok(id)
}

/// Crea un perfil nuevo con el texto de una composición cuyas piezas ya están en el
/// catálogo. Devuelve su identificador.
///
/// # Errors
/// Se niega si la composición no es válida.
pub fn create_from_text(paths: &Paths, text: &str, meta: Option<Meta>) -> Result<String> {
    let base = meta.as_ref().map(|m| m.name.as_str()).unwrap_or("perfil");
    let id = unique_id(paths, &slugify(base));
    let file = profile_file(paths, &id);
    parse_profile_text(paths, text, &file)?;
    write_atomic(&file, text.as_bytes())?;
    Ok(id)
}

/// Elimina un perfil inactivo.
///
/// # Errors
/// Se niega si es el perfil activo.
pub fn delete(paths: &Paths, id: &str) -> Result<()> {
    if Settings::load(paths)?.active_profile.as_deref() == Some(id) {
        return Err(Error::Refused(
            pick(
                "no se puede eliminar el perfil activo; activa otro antes",
                "the active profile cannot be deleted; activate another one first",
            )
            .into(),
        ));
    }
    if !profile_file(paths, id).is_file() {
        return Err(Error::Refused(tr!(
            "no existe el perfil «{id}»",
            "the profile “{id}” does not exist"
        )));
    }
    remove_dir_if_exists(&paths.profiles_dir().join(id))
}

/// Activa un perfil, o ninguno con `None`. No escribe en los providers.
///
/// # Errors
/// Se niega si el perfil no existe o no es válido.
pub fn activate(paths: &Paths, id: Option<&str>) -> Result<()> {
    if let Some(id) = id {
        load(paths, id)?;
    }
    let mut settings = Settings::load(paths)?;
    settings.active_profile = id.map(str::to_string);
    settings.save(paths)
}

/// Perfil activo, si hay uno.
///
/// # Errors
/// Devuelve error si el perfil activo no existe o no es válido.
pub fn active(paths: &Paths) -> Result<Option<(String, Layer)>> {
    match Settings::load(paths)?.active_profile {
        Some(id) => {
            let layer = load(paths, &id)?;
            Ok(Some((id, layer)))
        }
        None => Ok(None),
    }
}

/// Política corporativa, si existe (o la capa heredada `corporate.toml`).
///
/// # Errors
/// Devuelve error si existe pero no es válida.
pub fn load_policy(paths: &Paths) -> Result<Option<Layer>> {
    let path = paths.corporate_policy();
    let mut policy = match read_optional(&path)? {
        Some(text) => Some(parse_policy_text(paths, &text, &path)?),
        None => layer::load(&paths.corporate_layer())?,
    };
    if let Some(policy) = policy.as_mut() {
        crate::subagent::use_native_descriptions(&mut policy.agents);
    }
    Ok(policy)
}

/// Guarda la política corporativa tras validarla y la archiva en el historial.
///
/// # Errors
/// Se niega si la política no es válida.
pub fn save_policy(paths: &Paths, policy: &Layer) -> Result<()> {
    ensure_corporate(paths, policy.meta.as_ref().map(|m| m.name.as_str()))?;
    let existing = read_optional(&paths.corporate_policy())?
        .filter(|t| compose::is_composition(t))
        .and_then(|t| compose::parse(&t, Path::new(pick("<política>", "<policy>"))).ok());
    let comp = compose::decompose(
        policy,
        &corporate_catalog(paths),
        &paths.home,
        existing.as_ref(),
    )?;
    save_policy_text(paths, &compose::to_toml(&comp)?)
}

/// Guarda el texto de la política tras validarlo. Es la única vía de escritura de la
/// política fuera de las importaciones y restauraciones: archiva el estado anterior si
/// aún no estaba en el historial y después el nuevo.
///
/// # Errors
/// Se niega si el texto no es una política válida.
pub fn save_policy_text(paths: &Paths, text: &str) -> Result<()> {
    reject_mark(read_optional(&paths.corporate_policy())?.as_deref(), text)?;
    let name = toml::from_str::<toml::Table>(text).ok().and_then(|t| {
        t.get("meta")
            .and_then(|m| m.get("name"))
            .and_then(|n| n.as_str().map(str::to_string))
    });
    ensure_corporate(paths, name.as_deref())?;
    if !compose::is_composition(text) {
        let policy = layer::parse(text, &paths.corporate_policy())?;
        return save_policy(paths, &policy);
    }
    parse_policy_text(paths, text, &paths.corporate_policy())?;
    history::archive(paths, Reason::Snapshot, None)?;
    write_atomic(&paths.corporate_policy(), text.as_bytes())?;
    history::archive(paths, Reason::Save, None)?;
    Ok(())
}

/// Si no hay corporativo activo (ni la política única anterior al esquema 2), crea uno
/// con el nombre de la política y lo activa, para que guardarla tenga dónde escribir.
fn ensure_corporate(paths: &Paths, name: Option<&str>) -> Result<()> {
    if paths.active_corporate().is_some() || paths.corporate_root().join("policy.toml").is_file() {
        return Ok(());
    }
    let base = slugify(name.unwrap_or("Corporativo"));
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
    let dir = paths.corporate_dir_of(&id);
    std::fs::create_dir_all(dir.join("catalog")).map_err(|e| Error::io(&dir, e))?;
    let mut settings = Settings::load(paths)?;
    settings.active_corporate = Some(id);
    settings.save(paths)
}

/// Destino especial de `attach_to` que significa «la política corporativa».
pub const POLICY_TARGET: &str = "@policy";

/// Texto de la política corporativa, si existe.
///
/// # Errors
/// Devuelve error si no se puede leer.
pub fn load_policy_text(paths: &Paths) -> Result<Option<String>> {
    read_optional(&paths.corporate_policy())
}

/// Migra las capas de 0.1 al almacenamiento de perfiles. Es idempotente.
///
/// `personal.toml` se convierte en el perfil `personal` (activo) y `corporate.toml` en
/// `corporate/policy.toml`. Los originales se renombran con la extensión `.migrated`.
/// Devuelve qué se migró.
///
/// # Errors
/// Devuelve error si una capa heredada no es válida o no se puede escribir.
pub fn migrate_legacy(paths: &Paths) -> Result<Vec<String>> {
    let mut done = Vec::new();
    let legacy_personal = paths.personal_layer();
    if legacy_personal.is_file() && list(paths)?.is_empty() {
        let text = read_optional(&legacy_personal)?.unwrap_or_default();
        let mut profile = layer::parse(&text, &legacy_personal)?;
        if profile.meta.is_none() {
            profile.meta = Some(Meta {
                name: "Personal".into(),
                description: Some(
                    pick("Migrado desde personal.toml", "Migrated from personal.toml").into(),
                ),
                version: None,
            });
        }
        let id = create_from_layer(paths, &profile)?;
        activate(paths, Some(&id))?;
        rename_migrated(&legacy_personal)?;
        done.push(tr!(
            "personal.toml → perfil «{id}» (activo)",
            "personal.toml → profile “{id}” (active)"
        ));
    }
    let legacy_corporate = paths.corporate_layer();
    if legacy_corporate.is_file() && !paths.corporate_policy().is_file() {
        let text = read_optional(&legacy_corporate)?.unwrap_or_default();
        layer::parse(&text, &legacy_corporate)?;
        write_atomic(&paths.corporate_policy(), text.as_bytes())?;
        rename_migrated(&legacy_corporate)?;
        done.push("corporate.toml → corporate/policy.toml".into());
    }
    Ok(done)
}

fn rename_migrated(path: &Path) -> Result<()> {
    let target = path.with_extension("toml.migrated");
    std::fs::rename(path, &target).map_err(|e| Error::io(path, e))
}

/// Convierte un nombre en un identificador kebab-case ("Trabajo Acme" → "trabajo-acme").
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        };
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() || !is_kebab_case(&out) {
        "perfil".to_string()
    } else {
        out
    }
}

/// Identificador libre: añade un sufijo numérico si ya existe.
fn unique_id(paths: &Paths, base: &str) -> String {
    let mut id = base.to_string();
    let mut n = 2;
    while paths.profiles_dir().join(&id).exists() {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slugify_handles_accents_and_symbols() {
        assert_eq!(slugify("Trabajo Acme"), "trabajo-acme");
        assert_eq!(slugify("  Diseño & UI!! "), "diseno-ui");
        assert_eq!(slugify("***"), "perfil");
    }

    #[test]
    fn create_activate_and_delete() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let id = create(&paths, "Trabajo", None).unwrap();
        assert_eq!(id, "trabajo");
        assert_eq!(
            create(&paths, "Trabajo", Some("trabajo")).unwrap(),
            "trabajo-2"
        );
        activate(&paths, Some("trabajo")).unwrap();
        assert!(delete(&paths, "trabajo").is_err(), "no se borra el activo");
        delete(&paths, "trabajo-2").unwrap();
        let profiles = list(&paths).unwrap();
        assert_eq!(profiles.len(), 1);
        assert!(profiles[0].active);
        assert_eq!(active(&paths).unwrap().unwrap().0, "trabajo");
    }

    #[test]
    fn migrates_legacy_layers_once() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        std::fs::create_dir_all(&paths.reins_home).unwrap();
        std::fs::write(
            paths.personal_layer(),
            include_str!("../tests/fixtures/personal.toml"),
        )
        .unwrap();
        std::fs::write(paths.corporate_layer(), "schema = 1\n").unwrap();
        let done = migrate_legacy(&paths).unwrap();
        assert_eq!(done.len(), 2);
        assert!(migrate_legacy(&paths).unwrap().is_empty(), "idempotente");
        let (id, profile) = active(&paths).unwrap().unwrap();
        assert_eq!(id, "personal");
        assert_eq!(profile.agents.len(), 1);
        assert!(paths.corporate_policy().is_file());
        assert!(!paths.personal_layer().exists());
    }

    #[test]
    fn slugify_folds_every_accent_family() {
        assert_eq!(
            slugify("Àrea Éxito Íñigo Ópalo Úrsula"),
            "area-exito-inigo-opalo-ursula"
        );
    }

    #[test]
    fn list_reports_broken_profiles_and_skips_foreign_folders() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        assert!(list(&paths).unwrap().is_empty(), "sin carpeta de perfiles");
        let id = create(&paths, "Bueno", None).unwrap();
        std::fs::create_dir_all(paths.profiles_dir().join("vacio")).unwrap();
        std::fs::create_dir_all(paths.profiles_dir().join("roto")).unwrap();
        std::fs::write(profile_file(&paths, "roto"), "esto no es = = toml").unwrap();
        let found = list(&paths).unwrap();
        let ids: Vec<&str> = found.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec![id.as_str(), "roto"]);
        let broken = &found[1];
        assert!(broken.problem.is_some());
        assert_eq!((broken.name.as_str(), broken.skills), ("roto", 0));
        assert!(!broken.active);
    }

    #[test]
    fn missing_profiles_and_empty_names_are_refused() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let layer = Layer {
            schema: SCHEMA_VERSION,
            ..Default::default()
        };
        assert!(
            load(&paths, "nada")
                .unwrap_err()
                .to_string()
                .contains("nada")
        );
        assert!(load_text(&paths, "nada").is_err());
        assert!(save(&paths, "nada", &layer).is_err());
        assert!(save_text(&paths, "nada", "schema = 1\n").is_err());
        assert!(create(&paths, "  ", None).is_err());
        assert!(create(&paths, "Copia", Some("nada")).is_err());
        assert!(delete(&paths, "nada").is_err());
        assert!(activate(&paths, Some("nada")).is_err());
        assert_eq!(Settings::load(&paths).unwrap().active_profile, None);
        assert!(!paths.profiles_dir().exists());
    }

    #[test]
    fn invalid_compositions_are_parse_errors() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        // Se interpreta como composición, pero la capa resultante no pasa la validación.
        let text = "schema = 2\n[[env]]\nname = \"no-vale\"\n";
        let path = Path::new("profile.toml");
        assert!(parse_profile_text(&paths, text, path).is_err());
        assert!(parse_policy_text(&paths, text, path).is_err());
        let id = create(&paths, "Perfil", None).unwrap();
        assert!(save_text(&paths, &id, text).is_err());
        assert!(save_policy_text(&paths, text).is_err());
    }

    #[test]
    fn saving_a_policy_creates_a_free_corporate_id() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        // Una carpeta `acme` sin política ocupa el nombre: se usa `acme-2`.
        std::fs::create_dir_all(paths.corporate_dir_of("acme")).unwrap();
        save_policy_text(&paths, "schema = 1\n[meta]\nname = \"Acme\"\n").unwrap();
        assert_eq!(paths.active_corporate().as_deref(), Some("acme-2"));
        let policy = load_policy(&paths).unwrap().unwrap();
        assert_eq!(policy.meta.unwrap().name, "Acme");
        assert!(
            load_policy_text(&paths)
                .unwrap()
                .unwrap()
                .contains("schema = 2")
        );
    }

    #[test]
    fn legacy_personal_layer_without_meta_gets_a_default_name() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        std::fs::create_dir_all(&paths.reins_home).unwrap();
        std::fs::write(paths.personal_layer(), "schema = 1\n").unwrap();
        let done = migrate_legacy(&paths).unwrap();
        assert_eq!(done.len(), 1);
        let (id, layer) = active(&paths).unwrap().unwrap();
        assert_eq!(id, "personal");
        let meta = layer.meta.unwrap();
        assert_eq!(meta.name, "Personal");
        assert!(paths.reins_home.join("personal.toml.migrated").is_file());
        // Desactivar deja sin perfil activo.
        activate(&paths, None).unwrap();
        assert!(active(&paths).unwrap().is_none());
    }

    #[test]
    fn legacy_personal_layer_keeps_its_own_name() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        std::fs::create_dir_all(&paths.reins_home).unwrap();
        std::fs::write(
            paths.personal_layer(),
            "schema = 1\n[meta]\nname = \"Mío\"\n",
        )
        .unwrap();
        assert_eq!(migrate_legacy(&paths).unwrap().len(), 1);
        let (id, layer) = active(&paths).unwrap().unwrap();
        assert_eq!(id, "mio");
        assert_eq!(layer.meta.unwrap().name, "Mío");
    }

    #[test]
    fn saving_a_policy_fails_when_the_corporate_folder_is_a_file() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        std::fs::create_dir_all(&paths.reins_home).unwrap();
        std::fs::write(paths.corporate_root(), "x").unwrap();
        assert!(save_policy_text(&paths, "schema = 1\n").is_err());
        assert_eq!(paths.active_corporate(), None);
    }
}
