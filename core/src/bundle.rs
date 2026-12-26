//! Paquetes `.reins`: exportar e importar perfiles y políticas con sus skills.
//!
//! Un paquete es un ZIP con `manifest.toml`, `profile.toml` y `skills/<nombre>/…`. Nunca
//! contiene secretos: los MCP solo guardan nombres de variables. Al importar, las skills
//! pasan por las mismas capas de validación que cualquier otra importación.

use crate::i18n::pick;
use crate::tr;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::compose;
use crate::error::{Error, Result};
use crate::fsutil::{
    list_files, read_optional, remove_dir_if_exists, sha256_hex, unique_dir, write_atomic,
};
use crate::history::{self, Reason};
use crate::layer::{self, Layer, Meta};
use crate::library::{
    self, ImportOptions, ImportReport, ImportSource, OnConflict, Reviewer, Scope,
};
use crate::paths::Paths;
use crate::profile;
use crate::settings::EffectiveSecurity;

/// Tipo de paquete.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BundleKind {
    /// Perfil personal.
    Profile,
    /// Política corporativa.
    Policy,
}

/// Contenido de `manifest.toml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Tipo de paquete.
    pub kind: BundleKind,
    /// Versión del formato de paquete.
    pub schema: u32,
    /// Versión de Reins que lo generó.
    pub reins_version: String,
    /// Huella SHA-256 de cada archivo del paquete (salvo el manifiesto).
    pub files: BTreeMap<String, String>,
}

/// Resultado de una exportación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExportReport {
    /// Archivo generado.
    pub file: PathBuf,
    /// Skills incluidas.
    pub skills: Vec<String>,
    /// Avisos (por ejemplo, skills externas que no se pudieron incluir).
    pub warnings: Vec<String>,
}

/// Resultado de una importación de paquete.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BundleImport {
    /// Tipo de paquete.
    pub kind: BundleKind,
    /// Perfil creado (solo paquetes de perfil).
    pub profile_id: Option<String>,
    /// Resultado de la importación de skills.
    pub skills: ImportReport,
    /// Variables de entorno que el perfil necesita y no están definidas.
    pub missing_env: Vec<String>,
    /// Versión importada, si la declara.
    pub version: Option<String>,
    /// Versión de la política que había antes (solo paquetes de política).
    pub previous_version: Option<String>,
    /// Entrada del historial creada (solo paquetes de política).
    pub archived: Option<String>,
    /// Corporativo creado o actualizado (solo paquetes de política).
    pub corporate: Option<ImportedCorporate>,
}

/// Corporativo de destino de un paquete de política.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ImportedCorporate {
    /// Identificador.
    pub id: String,
    /// Si quedó activo (no había ninguno o era el mismo).
    pub active: bool,
}

/// Versión del formato de paquete.
pub const BUNDLE_SCHEMA: u32 = 1;

/// Exporta un perfil (`Some(id)`) o la política corporativa (`None`) a un `.reins`.
///
/// # Errors
/// Devuelve error si el perfil o la política no existen o no se puede escribir.
pub fn export(paths: &Paths, profile_id: Option<&str>, out: &Path) -> Result<ExportReport> {
    let (kind, text, scope) = match profile_id {
        Some(id) => (
            BundleKind::Profile,
            profile::load_text(paths, id)?,
            Scope::Personal,
        ),
        None => (
            BundleKind::Policy,
            profile::load_policy_text(paths)?.ok_or_else(|| {
                Error::Refused(
                    pick(
                        "no hay política corporativa que exportar",
                        "there is no corporate policy to export",
                    )
                    .into(),
                )
            })?,
            Scope::Corporate,
        ),
    };
    let catalog = match scope {
        Scope::Personal => profile::personal_catalog(paths),
        Scope::Corporate => profile::corporate_catalog(paths),
    };
    write_bundle(
        kind,
        &text,
        &catalog,
        |name| library::skill_dir(paths, scope, name),
        out,
    )
}

/// Archivos del catálogo que usa una composición (solo los de su propio catálogo), como
/// rutas relativas a la raíz del catálogo, y avisos de lo que no se incluye.
fn composition_files(
    comp: &compose::Composition,
    catalog: &crate::catalog::Catalog,
) -> Result<(Vec<PathBuf>, Vec<String>, Vec<String>)> {
    use compose::{PieceRef, Source};
    let mut files = Vec::new();
    let mut skills = Vec::new();
    let mut warnings = Vec::new();
    let own = |r: &PieceRef| r.from() != Some(Source::Corporate);
    let add_dir = |dir: PathBuf, files: &mut Vec<PathBuf>| -> Result<()> {
        if dir.is_dir() {
            for relative in list_files(&dir)? {
                files.push(dir.join(relative));
            }
        }
        Ok(())
    };
    for name in &comp.orchestrator.instructions {
        files.push(catalog.instructions_file(name));
    }
    let uses = std::iter::once((
        &comp.orchestrator.skills,
        &comp.orchestrator.mcp,
        &comp.orchestrator.hooks,
    ))
    .chain(comp.agents.values().map(|u| (&u.skills, &u.mcp, &u.hooks)));
    for (skill_refs, mcp_refs, hook_refs) in uses {
        for r in skill_refs.iter().filter(|r| own(r)) {
            if !skills.contains(&r.name().to_string()) {
                skills.push(r.name().to_string());
                add_dir(catalog.skill_dir(r.name()), &mut files)?;
            }
        }
        for r in mcp_refs.iter().filter(|r| own(r)) {
            files.push(catalog.mcp_file(r.name()));
        }
        for r in hook_refs.iter().filter(|r| own(r)) {
            add_dir(catalog.hook_dir(r.name()), &mut files)?;
        }
    }
    for (name, usage) in &comp.agents {
        if usage.from == Some(Source::Corporate) {
            warnings.push(tr!(
                "el subagente «{name}» viene del corporativo y no se incluye",
                "the subagent “{name}” comes from the corporate profile and is not included"
            ));
            continue;
        }
        add_dir(catalog.agent_dir(name), &mut files)?;
    }
    files.sort();
    files.dedup();
    let relative = files
        .into_iter()
        .filter(|f| f.is_file())
        .filter_map(|f| f.strip_prefix(&catalog.root).ok().map(Path::to_path_buf))
        .collect();
    Ok((relative, skills, warnings))
}

/// Escribe un paquete con el texto de la capa y las skills que declara.
///
/// `skill_dir` indica dónde está cada skill: la biblioteca para la configuración actual o
/// la copia archivada para una versión del historial.
///
/// # Errors
/// Devuelve error si la capa no es válida o no se puede escribir el paquete.
pub(crate) fn write_bundle(
    kind: BundleKind,
    text: &str,
    catalog: &crate::catalog::Catalog,
    skill_dir: impl Fn(&str) -> PathBuf,
    out: &Path,
) -> Result<ExportReport> {
    let mut entries: Vec<(String, Vec<u8>)> =
        vec![("profile.toml".into(), text.as_bytes().to_vec())];
    let mut skills = Vec::new();
    let mut warnings = Vec::new();
    // Composición (esquema 2): el texto y las piezas de su catálogo que usa.
    let legacy = if compose::is_composition(text) {
        let comp = compose::parse(text, Path::new("profile.toml"))?;
        let (files, names, notes) = composition_files(&comp, catalog)?;
        for relative in files {
            let source = catalog.root.join(&relative);
            let bytes = std::fs::read(&source).map_err(|e| Error::io(&source, e))?;
            entries.push((
                format!("catalog/{}", relative.to_string_lossy().replace('\\', "/")),
                bytes,
            ));
        }
        skills = names;
        warnings = notes;
        None
    } else {
        Some(layer::parse(text, Path::new("profile.toml"))?)
    };
    for skill in legacy.iter().flat_map(|p| p.skills.iter()) {
        if skill.path.is_some() {
            warnings.push(tr!("la skill «{}» apunta a una carpeta externa y no se incluye; impórtala antes a la biblioteca", "the skill “{}” points to an external folder and is not included; import it \
             into the library first",
                skill.name
            ));
            continue;
        }
        let dir = skill_dir(&skill.name);
        if !dir.is_dir() {
            warnings.push(tr!(
                "la skill «{}» no está en la biblioteca y no se incluye",
                "the skill “{}” is not in the library and is not included",
                skill.name
            ));
            continue;
        }
        for relative in list_files(&dir)? {
            let bytes = std::fs::read(dir.join(&relative))
                .map_err(|e| Error::io(&dir.join(&relative), e))?;
            let name = format!(
                "skills/{}/{}",
                skill.name,
                relative.to_string_lossy().replace('\\', "/")
            );
            entries.push((name, bytes));
        }
        skills.push(skill.name.clone());
    }
    let manifest = Manifest {
        kind,
        schema: BUNDLE_SCHEMA,
        reins_version: crate::VERSION.to_string(),
        files: entries
            .iter()
            .map(|(name, bytes)| (name.clone(), sha256_hex(bytes)))
            .collect(),
    };
    let manifest_text =
        toml::to_string_pretty(&manifest).map_err(|e| Error::parse(out, e.to_string()))?;

    let mut buffer = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .unix_permissions(0o644);
        let mut add = |name: &str, bytes: &[u8]| -> Result<()> {
            zip.start_file(name, options).map_err(|e| {
                Error::Refused(tr!(
                    "no se pudo crear el paquete: {e}",
                    "could not create the package: {e}"
                ))
            })?;
            zip.write_all(bytes).map_err(|e| Error::io(out, e))
        };
        add("manifest.toml", manifest_text.as_bytes())?;
        for (name, bytes) in &entries {
            add(name, bytes)?;
        }
        zip.finish().map_err(|e| {
            Error::Refused(tr!(
                "no se pudo cerrar el paquete: {e}",
                "could not close the package: {e}"
            ))
        })?;
    }
    write_atomic(out, buffer.get_ref())?;
    Ok(ExportReport {
        file: out.to_path_buf(),
        skills,
        warnings,
    })
}

/// Datos de un paquete leídos antes de importarlo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BundleInfo {
    /// Tipo de paquete.
    pub kind: BundleKind,
    /// Nombre declarado en `[meta]`.
    pub name: Option<String>,
    /// Versión declarada en `[meta]`.
    pub version: Option<String>,
    /// Versión de la política activa (solo paquetes de política).
    pub current_version: Option<String>,
    /// La versión entrante es anterior a la activa.
    pub downgrade: bool,
    /// Skills incluidas.
    pub skills: Vec<String>,
}

/// Lee y verifica un paquete sin importarlo, para avisar antes de reemplazar la política.
///
/// # Errors
/// Devuelve error si el paquete no es válido o las huellas no coinciden.
pub fn inspect(paths: &Paths, file: &Path) -> Result<BundleInfo> {
    with_staging(paths, |staging| {
        let (manifest, _text, parsed) = read_bundle(file, staging)?;
        Ok(info(paths, &manifest, &parsed)?.0)
    })
}

/// Importa un paquete `.reins`.
///
/// Un perfil se crea siempre como perfil nuevo; una política reemplaza la actual, que
/// queda archivada en el historial (`docs/spec/12-versionado.md`). Una política más
/// antigua que la activa se rechaza salvo que `allow_downgrade` sea `true`.
///
/// # Errors
/// Devuelve error si el paquete no es válido, las huellas no coinciden, es una degradación
/// no autorizada o no se puede escribir.
pub fn import(
    paths: &Paths,
    file: &Path,
    security: &EffectiveSecurity,
    reviewer: Option<Reviewer>,
    allow_downgrade: bool,
) -> Result<BundleImport> {
    with_staging(paths, |staging| {
        import_in(paths, file, security, reviewer, allow_downgrade, staging)
    })
}

/// Ejecuta `f` con una carpeta temporal que se borra siempre al terminar.
fn with_staging<T>(paths: &Paths, f: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    std::fs::create_dir_all(paths.tmp_dir()).map_err(|e| Error::io(&paths.tmp_dir(), e))?;
    let staging = unique_dir(&paths.tmp_dir(), "bundle")?;
    let result = f(&staging);
    let _ = remove_dir_if_exists(&staging);
    result
}

/// Calcula [`BundleInfo`] y devuelve también si es una degradación.
fn info(paths: &Paths, manifest: &Manifest, parsed: &Layer) -> Result<(BundleInfo, bool)> {
    let meta = parsed.meta.clone().unwrap_or_default();
    let current_version = match manifest.kind {
        BundleKind::Policy => read_optional(
            &paths
                .corporate_dir_of(&corporate_id(parsed))
                .join("policy.toml"),
        )?
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| t.get("meta").cloned())
        .and_then(|m| m.try_into::<Meta>().ok())
        .and_then(|m| m.version),
        BundleKind::Profile => None,
    };
    let downgrade = manifest.kind == BundleKind::Policy
        && history::is_downgrade(current_version.as_deref(), meta.version.as_deref());
    let info = BundleInfo {
        kind: manifest.kind,
        name: parsed.meta.as_ref().map(|m| m.name.clone()),
        version: meta.version,
        current_version,
        downgrade,
        skills: parsed.skills.iter().map(|s| s.name.clone()).collect(),
    };
    Ok((info, downgrade))
}

/// Corporativo de destino de un paquete de política: el de su nombre.
fn corporate_id(parsed: &Layer) -> String {
    let id = profile::slugify(
        parsed
            .meta
            .as_ref()
            .map(|m| m.name.as_str())
            .unwrap_or("corporativo"),
    );
    if id.is_empty() {
        "corporativo".into()
    } else {
        id
    }
}

/// Copia al catálogo de destino las piezas del paquete que no son skills (las skills pasan
/// por las capas de validación de la biblioteca). `replace` pisa las existentes.
fn copy_pieces(
    staging: &Path,
    target: &crate::catalog::Catalog,
    replace: bool,
) -> Result<Vec<String>> {
    let source = staging.join("catalog");
    let mut kept = Vec::new();
    for kind in ["agents", "mcp", "hooks", "instructions"] {
        let Ok(entries) = std::fs::read_dir(source.join(kind)) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let to = target.root.join(kind).join(entry.file_name());
            if to.exists() && !replace {
                kept.push(format!("{kind}/{}", entry.file_name().to_string_lossy()));
                continue;
            }
            if entry.path().is_dir() {
                remove_dir_if_exists(&to)?;
                crate::fsutil::copy_dir(&entry.path(), &to)?;
            } else {
                let bytes = std::fs::read(entry.path()).map_err(|e| Error::io(&entry.path(), e))?;
                write_atomic(&to, &bytes)?;
            }
        }
    }
    Ok(kept)
}

/// Extrae y verifica el paquete en `staging`; devuelve manifiesto, texto y capa.
fn read_bundle(file: &Path, staging: &Path) -> Result<(Manifest, String, Layer)> {
    let bytes = std::fs::read(file).map_err(|e| Error::io(file, e))?;
    library::extract_zip(&bytes, staging)?;
    let manifest_path = staging.join("manifest.toml");
    let manifest_text = read_optional(&manifest_path)?.ok_or_else(|| {
        Error::Refused(
            pick(
                "el paquete no tiene manifest.toml",
                "the package has no manifest.toml",
            )
            .into(),
        )
    })?;
    let manifest: Manifest =
        toml::from_str(&manifest_text).map_err(|e| Error::parse(file, e.to_string()))?;
    if manifest.schema != BUNDLE_SCHEMA {
        return Err(Error::Refused(tr!(
            "formato de paquete {} no admitido",
            "package format {} is not supported",
            manifest.schema
        )));
    }
    verify_hashes(staging, &manifest)?;

    let text = read_optional(&staging.join("profile.toml"))?.ok_or_else(|| {
        Error::Refused(
            pick(
                "el paquete no tiene profile.toml",
                "the package has no profile.toml",
            )
            .into(),
        )
    })?;
    let parsed = if compose::is_composition(&text) {
        let comp = compose::parse(&text, Path::new("profile.toml"))?;
        let catalog = crate::catalog::Catalog::at(staging.join("catalog"));
        compose::resolve(
            &comp,
            &compose::Catalogs {
                own: &catalog,
                corporate: None,
            },
        )?
        .0
    } else {
        layer::parse(&text, Path::new("profile.toml"))?
    };
    Ok((manifest, text, parsed))
}

fn import_in(
    paths: &Paths,
    file: &Path,
    security: &EffectiveSecurity,
    reviewer: Option<Reviewer>,
    allow_downgrade: bool,
    staging: &Path,
) -> Result<BundleImport> {
    let (manifest, text, mut parsed) = read_bundle(file, staging)?;
    let (details, downgrade) = info(paths, &manifest, &parsed)?;
    if downgrade && !allow_downgrade {
        return Err(Error::Refused(tr!(
            "el paquete trae la versión {} de la política, anterior a la activa ({}); \
             confirma la importación para continuar (--allow-downgrade)",
            "the package brings version {} of the policy, earlier than the active one \
             ({}); confirm the import to continue (--allow-downgrade)",
            details.version.as_deref().unwrap_or("?"),
            details.current_version.as_deref().unwrap_or("?")
        )));
    }
    let file_label = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let scope = match manifest.kind {
        BundleKind::Profile => Scope::Personal,
        BundleKind::Policy => Scope::Corporate,
    };

    let mut corporate_target: Option<(String, Option<String>)> = None;
    let mut composed_skills = ImportReport::default();
    let profile_id = match manifest.kind {
        BundleKind::Profile => {
            if parsed.meta.is_none() {
                let stem = file
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| pick("importado", "imported").into());
                parsed.meta = Some(Meta {
                    name: stem,
                    description: None,
                    version: None,
                });
            }
            if compose::is_composition(&text) {
                copy_pieces(staging, &profile::personal_catalog(paths), false)?;
                composed_skills = import_skill_dirs(
                    paths,
                    &staging.join("catalog/skills"),
                    Scope::Personal,
                    &file_label,
                    security,
                    reviewer,
                )?;
                Some(profile::create_from_text(
                    paths,
                    &text,
                    parsed.meta.clone(),
                )?)
            } else {
                Some(profile::create_from_layer(paths, &parsed)?)
            }
        }
        BundleKind::Policy => {
            // Destino: el corporativo de su nombre. Mientras se importa queda activo (todo lo
            // corporativo trabaja sobre el activo); al terminar se devuelve el anterior si era
            // otro.
            let target = corporate_id(&parsed);
            if !paths.corporate_dir_of(&target).exists() {
                std::fs::create_dir_all(paths.corporate_dir_of(&target).join("catalog"))
                    .map_err(|e| Error::io(&paths.corporate_dir_of(&target), e))?;
                write_atomic(
                    &paths.corporate_dir_of(&target).join("policy.toml"),
                    text.as_bytes(),
                )?;
            }
            corporate_target = Some((target.clone(), paths.active_corporate()));
            crate::corporate::activate(paths, Some(&target))?;
            // Se archiva el estado anterior; el nuevo se archiva tras importar sus piezas.
            history::archive(paths, Reason::Snapshot, None)?;
            if compose::is_composition(&text) {
                copy_pieces(staging, &profile::corporate_catalog(paths), true)?;
                composed_skills = import_skill_dirs(
                    paths,
                    &staging.join("catalog/skills"),
                    Scope::Corporate,
                    &file_label,
                    security,
                    reviewer,
                )?;
            }
            write_atomic(&paths.corporate_policy(), text.as_bytes())?;
            None
        }
    };

    let mut skills = composed_skills;
    let skills_dir = staging.join("skills");
    if skills_dir.is_dir() {
        let options = ImportOptions {
            scope: Some(scope),
            attach_to: None,
            // La política es la fuente de verdad corporativa; un perfil no pisa la biblioteca.
            on_conflict: if scope == Scope::Corporate {
                OnConflict::Replace
            } else {
                OnConflict::Keep
            },
            rename: None,
            source_label: Some(tr!("paquete {file_label}", "package {file_label}")),
            ..Default::default()
        };
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(&skills_dir)
            .map_err(|e| Error::io(&skills_dir, e))?
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for dir in dirs {
            let report = library::import(
                paths,
                &ImportSource::Folder { path: dir },
                &options,
                security,
                reviewer,
            )?;
            merge_reports(&mut skills, report);
        }
    }
    let archived = if manifest.kind == BundleKind::Policy {
        history::archive(paths, Reason::Import, Some(&file_label))?
    } else {
        None
    };
    let mut corporate = None;
    if let Some((target, previous)) = corporate_target {
        // El importado queda activo si no había ninguno o si era el mismo.
        let keep_active = previous.is_none() || previous.as_deref() == Some(target.as_str());
        if !keep_active {
            crate::corporate::activate(paths, previous.as_deref())?;
        }
        corporate = Some(ImportedCorporate {
            id: target,
            active: keep_active,
        });
    }
    Ok(BundleImport {
        kind: manifest.kind,
        profile_id,
        skills,
        missing_env: missing_env(&parsed),
        version: details.version,
        previous_version: details.current_version,
        archived: archived.map(|e| e.id),
        corporate,
    })
}

/// Pasa por las capas de validación de la biblioteca las skills de un paquete.
fn import_skill_dirs(
    paths: &Paths,
    root: &Path,
    scope: Scope,
    label: &str,
    security: &EffectiveSecurity,
    reviewer: Option<Reviewer>,
) -> Result<ImportReport> {
    let mut report = ImportReport::default();
    let Ok(entries) = std::fs::read_dir(root) else {
        return Ok(report);
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    let options = ImportOptions {
        scope: Some(scope),
        attach_to: None,
        on_conflict: if scope == Scope::Corporate {
            OnConflict::Replace
        } else {
            OnConflict::Keep
        },
        rename: None,
        source_label: Some(tr!("paquete {label}", "package {label}")),
        ..Default::default()
    };
    for dir in dirs {
        let one = library::import(
            paths,
            &ImportSource::Folder { path: dir },
            &options,
            security,
            reviewer,
        )?;
        merge_reports(&mut report, one);
    }
    Ok(report)
}

/// Comprueba que cada archivo coincide con su huella y que no hay archivos sin declarar.
fn verify_hashes(root: &Path, manifest: &Manifest) -> Result<()> {
    let present: Vec<String> = list_files(root)?
        .into_iter()
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .filter(|p| p != "manifest.toml")
        .collect();
    for name in &present {
        let expected = manifest.files.get(name).ok_or_else(|| {
            Error::Refused(tr!(
                "el paquete contiene un archivo no declarado: {name}",
                "the package contains an undeclared file: {name}"
            ))
        })?;
        let bytes = std::fs::read(root.join(name)).map_err(|e| Error::io(&root.join(name), e))?;
        if &sha256_hex(&bytes) != expected {
            return Err(Error::Refused(tr!(
                "la huella de {name} no coincide: el paquete está alterado",
                "the fingerprint of {name} does not match: the package has been altered"
            )));
        }
    }
    if let Some(missing) = manifest.files.keys().find(|k| !present.contains(k)) {
        return Err(Error::Refused(tr!(
            "falta {missing} en el paquete",
            "{missing} is missing from the package"
        )));
    }
    Ok(())
}

/// Variables de entorno que usa la capa y no están definidas en este proceso.
pub fn missing_env(layer: &Layer) -> Vec<String> {
    let mut names: Vec<String> = layer
        .mcp
        .iter()
        .flat_map(|m| m.bearer_env.iter().chain(m.env_vars.iter()).cloned())
        .filter(|name| std::env::var_os(name).is_none())
        .collect();
    names.sort();
    names.dedup();
    names
}

fn merge_reports(into: &mut ImportReport, from: ImportReport) {
    into.items.extend(from.items);
    into.installed.extend(from.installed);
    into.quarantined.extend(from.quarantined);
    into.skipped.extend(from.skipped);
    into.agents_added.extend(from.agents_added);
    into.mcp_added.extend(from.mcp_added);
    into.details.extend(from.details);
    into.notes.extend(from.notes);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::layer::{Agent, Hook, Mcp, McpType};

    /// Variable que ninguna prueba define: sirve para comprobar `missing_env`.
    const UNSET_VAR: &str = "REINS_TEST_BUNDLE_TOKEN_SIN_DEFINIR";

    struct Sandbox {
        _dir: tempfile::TempDir,
        paths: Paths,
    }

    impl Sandbox {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::for_home(dir.path());
            Sandbox { _dir: dir, paths }
        }

        fn write(&self, path: &Path, text: &str) {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn skill(&self, dir: &Path, name: &str) {
            self.write(
                &dir.join("SKILL.md"),
                &format!("---\nname: {name}\ndescription: Skill {name}\n---\nCuerpo\n"),
            );
        }

        /// Llena un catálogo con una pieza de cada tipo.
        fn pieces(&self, catalog: &crate::catalog::Catalog) {
            self.skill(&catalog.skill_dir("pdf"), "pdf");
            catalog
                .save_mcp(&Mcp {
                    name: "docs".into(),
                    kind: McpType::Http,
                    url: Some("https://docs.example/mcp".into()),
                    bearer_env: Some(UNSET_VAR.into()),
                    ..Default::default()
                })
                .unwrap();
            let hook = Hook {
                name: "fmt".into(),
                event: "Stop".into(),
                matcher: None,
                command: "echo listo".into(),
                timeout: None,
                providers: Vec::new(),
                exclusive: false,
            };
            catalog.save_hook(&hook, &self.paths.home).unwrap();
            catalog.save_instructions("base", "# Base\n").unwrap();
            catalog
                .save_agent(&Agent {
                    name: "reviewer".into(),
                    description: "Revisa".into(),
                    instructions: "Revisa diffs.".into(),
                    ..Default::default()
                })
                .unwrap();
        }
    }

    const COMPOSED: &str = "schema = 2\n[meta]\nname = \"Compuesto\"\n[orchestrator]\ninstructions = [\"base\"]\nskills = [\"pdf\", \"fantasma\", { name = \"corp-skill\", from = \"corporate\" }]\nmcp = [\"docs\"]\nhooks = [\"fmt\"]\n[agents.reviewer]\nskills = [\"pdf\"]\nmcp = [\"docs\"]\nhooks = [\"fmt\"]\n[agents.ajeno]\nfrom = \"corporate\"\n";

    #[test]
    fn composed_profile_round_trip_keeps_existing_pieces() {
        let origin = Sandbox::new();
        origin.pieces(&profile::personal_catalog(&origin.paths));
        origin.write(&profile::profile_file(&origin.paths, "compuesto"), COMPOSED);
        let file = origin.paths.home.join("compuesto.reins");
        let report = export(&origin.paths, Some("compuesto"), &file).unwrap();
        assert_eq!(
            report.skills,
            vec!["pdf".to_string(), "fantasma".to_string()]
        );
        assert_eq!(report.warnings.len(), 1, "{:?}", report.warnings);
        assert!(report.warnings[0].contains("ajeno"));

        let target = Sandbox::new();
        let own = profile::personal_catalog(&target.paths);
        let kept = "kind = \"http\"\nurl = \"https://otro.example/mcp\"\n";
        target.write(&own.mcp_file("docs"), kept);
        let info = inspect(&target.paths, &file).unwrap();
        assert_eq!(info.kind, BundleKind::Profile);
        assert_eq!(info.name.as_deref(), Some("Compuesto"));
        let imported = import(
            &target.paths,
            &file,
            &EffectiveSecurity::default(),
            None,
            false,
        )
        .unwrap();
        assert_eq!(imported.profile_id.as_deref(), Some("compuesto"));
        assert_eq!(imported.skills.installed, vec!["pdf".to_string()]);
        assert_eq!(imported.missing_env, vec![UNSET_VAR.to_string()]);
        assert!(own.agent_dir("reviewer").join("agent.toml").is_file());
        assert!(own.hook_dir("fmt").join("hook.toml").is_file());
        assert!(own.instructions_file("base").is_file());
        assert_eq!(std::fs::read_to_string(own.mcp_file("docs")).unwrap(), kept);
        assert!(
            !target.paths.tmp_dir().read_dir().unwrap().any(|_| true),
            "sin restos"
        );
    }

    #[test]
    fn legacy_profile_bundle_includes_library_skills_and_names_itself() {
        let origin = Sandbox::new();
        origin.skill(
            &library::skill_dir(&origin.paths, Scope::Personal, "pdf"),
            "pdf",
        );
        origin.write(
            &profile::profile_file(&origin.paths, "viejo"),
            "schema = 1\n\n[[skills]]\nname = \"pdf\"\n",
        );
        let file = origin.paths.home.join("sin-meta.reins");
        let report = export(&origin.paths, Some("viejo"), &file).unwrap();
        assert_eq!(report.skills, vec!["pdf".to_string()]);
        assert!(report.warnings.is_empty());

        let target = Sandbox::new();
        let imported = import(
            &target.paths,
            &file,
            &EffectiveSecurity::default(),
            None,
            false,
        )
        .unwrap();
        let id = imported.profile_id.unwrap();
        assert_eq!(id, "sin-meta", "sin [meta] se usa el nombre del archivo");
        assert_eq!(imported.skills.installed, vec!["pdf".to_string()]);
        let layer = profile::load(&target.paths, &id).unwrap();
        assert_eq!(layer.meta.unwrap().name, "sin-meta");
        assert_eq!(layer.skills[0].name, "pdf");
    }

    #[test]
    fn legacy_skills_outside_the_library_are_warned_about() {
        let sb = Sandbox::new();
        let out = sb.paths.home.join("x.reins");
        let text = "schema = 1\n\n[[skills]]\nname = \"externa\"\npath = \"/opt/skills/externa\"\n\n[[skills]]\nname = \"falta\"\n";
        let catalog = profile::personal_catalog(&sb.paths);
        let report = write_bundle(
            BundleKind::Profile,
            text,
            &catalog,
            |name| sb.paths.home.join("lib").join(name),
            &out,
        )
        .unwrap();
        assert!(report.skills.is_empty());
        assert_eq!(report.warnings.len(), 2);
        assert!(report.warnings[0].contains("carpeta externa"));
        assert!(report.warnings[1].contains("no está en la biblioteca"));
    }

    #[test]
    fn policy_bundles_restore_the_previously_active_corporate() {
        let origin = Sandbox::new();
        assert!(export(&origin.paths, None, &origin.paths.home.join("x.reins")).is_err());
        // Política única anterior al esquema 2, con su skill en el catálogo corporativo.
        let root = origin.paths.corporate_root();
        origin.write(
            &root.join("policy.toml"),
            "schema = 1\n[meta]\nname = \"Acme\"\nversion = \"1.0.0\"\n\n[[skills]]\nname = \"acme-ui\"\n",
        );
        origin.skill(&root.join("catalog/skills/acme-ui"), "acme-ui");
        let file = origin.paths.home.join("acme.reins");
        let report = export(&origin.paths, None, &file).unwrap();
        assert_eq!(report.skills, vec!["acme-ui".to_string()]);

        let target = Sandbox::new();
        let other = crate::corporate::create(&target.paths, "Otro").unwrap();
        let imported = import(
            &target.paths,
            &file,
            &EffectiveSecurity::default(),
            None,
            false,
        )
        .unwrap();
        assert_eq!(imported.kind, BundleKind::Policy);
        assert_eq!(
            imported.corporate,
            Some(ImportedCorporate {
                id: "acme".into(),
                active: false
            })
        );
        assert_eq!(target.paths.active_corporate(), Some(other));
        assert_eq!(imported.skills.installed, vec!["acme-ui".to_string()]);
        assert!(
            target
                .paths
                .corporate_dir_of("acme")
                .join("catalog/skills/acme-ui/SKILL.md")
                .is_file()
        );
        assert!(imported.archived.is_some());
    }

    #[test]
    fn composed_policy_bundle_replaces_corporate_pieces() {
        let origin = Sandbox::new();
        crate::corporate::create(&origin.paths, "Acme").unwrap();
        origin.pieces(&profile::corporate_catalog(&origin.paths));
        let text = "schema = 2\n[meta]\nname = \"Acme\"\nversion = \"2.0.0\"\n[orchestrator]\nskills = [\"pdf\"]\nmcp = [\"docs\"]\n[agents.reviewer]\n";
        origin.write(&origin.paths.corporate_policy(), text);
        let file = origin.paths.home.join("acme.reins");
        export(&origin.paths, None, &file).unwrap();

        let target = Sandbox::new();
        crate::corporate::create(&target.paths, "Acme").unwrap();
        let corp = profile::corporate_catalog(&target.paths);
        target.write(
            &corp.mcp_file("docs"),
            "kind = \"http\"\nurl = \"https://viejo.example\"\n",
        );
        target.skill(&corp.skill_dir("pdf"), "pdf");
        target.write(&corp.skill_dir("pdf").join("viejo.md"), "versión anterior");
        let imported = import(
            &target.paths,
            &file,
            &EffectiveSecurity::default(),
            None,
            false,
        )
        .unwrap();
        assert_eq!(imported.previous_version.as_deref(), Some("1.0.0"));
        assert_eq!(imported.version.as_deref(), Some("2.0.0"));
        assert_eq!(
            imported.corporate,
            Some(ImportedCorporate {
                id: "acme".into(),
                active: true
            })
        );
        assert!(
            std::fs::read_to_string(corp.mcp_file("docs"))
                .unwrap()
                .contains("docs.example"),
            "la política reemplaza sus piezas"
        );
        assert!(!corp.skill_dir("pdf").join("viejo.md").exists());
        assert!(corp.agent_dir("reviewer").join("agent.toml").is_file());
    }

    /// ZIP en memoria con las entradas dadas.
    fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buffer = std::io::Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buffer);
            for (name, bytes) in entries {
                zip.start_file(*name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                zip.write_all(bytes).unwrap();
            }
            zip.finish().unwrap();
        }
        buffer.into_inner()
    }

    fn manifest(schema: u32, files: &[(&str, &[u8])]) -> String {
        let manifest = Manifest {
            kind: BundleKind::Profile,
            schema,
            reins_version: "0.0.0".into(),
            files: files
                .iter()
                .map(|(name, bytes)| (name.to_string(), sha256_hex(bytes)))
                .collect(),
        };
        toml::to_string(&manifest).unwrap()
    }

    #[test]
    fn malformed_bundles_are_refused() {
        let sb = Sandbox::new();
        let profile_text: &[u8] = b"schema = 1\n";
        let ok_manifest = manifest(BUNDLE_SCHEMA, &[("profile.toml", profile_text)]);
        let cases: Vec<(&str, Vec<u8>, &str)> = vec![
            (
                "sin-manifiesto",
                zip_of(&[("profile.toml", profile_text)]),
                "manifest.toml",
            ),
            (
                "esquema",
                zip_of(&[("manifest.toml", manifest(99, &[]).as_bytes())]),
                "formato de paquete 99",
            ),
            (
                "sin-perfil",
                zip_of(&[("manifest.toml", manifest(BUNDLE_SCHEMA, &[]).as_bytes())]),
                "profile.toml",
            ),
            (
                "no-declarado",
                zip_of(&[
                    ("manifest.toml", ok_manifest.as_bytes()),
                    ("profile.toml", profile_text),
                    ("extra.txt", b"x"),
                ]),
                "no declarado",
            ),
            (
                "falta",
                zip_of(&[("manifest.toml", ok_manifest.as_bytes())]),
                "falta profile.toml",
            ),
        ];
        for (name, bytes, expected) in cases {
            let file = sb.paths.home.join(format!("{name}.reins"));
            std::fs::write(&file, bytes).unwrap();
            let err = inspect(&sb.paths, &file).unwrap_err().to_string();
            assert!(err.contains(expected), "{name}: {err}");
        }
        assert!(inspect(&sb.paths, &sb.paths.home.join("no-existe.reins")).is_err());
        assert!(profile::list(&sb.paths).unwrap().is_empty());
    }

    #[test]
    fn missing_skill_folders_import_nothing() {
        let sb = Sandbox::new();
        let report = import_skill_dirs(
            &sb.paths,
            &sb.paths.home.join("no-existe"),
            Scope::Corporate,
            "x",
            &EffectiveSecurity::default(),
            None,
        )
        .unwrap();
        assert_eq!(report, ImportReport::default());
        assert_eq!(corporate_id(&Layer::default()), "corporativo");
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_pieces_stop_export_and_copy() {
        use std::os::unix::fs::PermissionsExt;
        let sb = Sandbox::new();
        let catalog = profile::personal_catalog(&sb.paths);
        sb.pieces(&catalog);
        sb.write(&profile::profile_file(&sb.paths, "compuesto"), COMPOSED);
        let mcp = catalog.mcp_file("docs");
        std::fs::set_permissions(&mcp, std::fs::Permissions::from_mode(0o000)).unwrap();
        let export_result = export(&sb.paths, Some("compuesto"), &sb.paths.home.join("x.reins"));
        // Copiar piezas desde una carpeta con un archivo ilegible también falla.
        let staging = sb.paths.home.join("staging");
        sb.write(&staging.join("catalog/mcp/docs.toml"), "kind = \"http\"\n");
        let piece = staging.join("catalog/mcp/docs.toml");
        std::fs::set_permissions(&piece, std::fs::Permissions::from_mode(0o000)).unwrap();
        let target = crate::catalog::Catalog::at(sb.paths.home.join("destino"));
        let copy_result = copy_pieces(&staging, &target, true);
        std::fs::set_permissions(&mcp, std::fs::Permissions::from_mode(0o644)).unwrap();
        std::fs::set_permissions(&piece, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(export_result.is_err());
        assert!(copy_result.is_err());
        assert!(!sb.paths.home.join("x.reins").exists());
    }

    #[test]
    fn unparseable_manifests_and_blocked_staging_are_errors() {
        let sb = Sandbox::new();
        let file = sb.paths.home.join("roto.reins");
        std::fs::write(&file, zip_of(&[("manifest.toml", b"kind = = 1")])).unwrap();
        assert!(inspect(&sb.paths, &file).is_err());
        // La carpeta temporal no se puede crear: no se lee nada.
        std::fs::remove_dir_all(sb.paths.tmp_dir()).unwrap();
        sb.write(&sb.paths.tmp_dir(), "no es una carpeta");
        assert!(inspect(&sb.paths, &file).is_err());
        assert!(import(&sb.paths, &file, &EffectiveSecurity::default(), None, false).is_err());
    }
}
