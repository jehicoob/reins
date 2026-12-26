//! Migración al catálogo y a las composiciones (esquema 2), una sola vez y con respaldo
//! (`docs/spec/19-perfiles-modulares.md`, «Migración»).
//!
//! Copia dentro de `$REINS_HOME` todo lo que los perfiles usan desde fuera (skills con
//! `path`, archivo de instrucciones, scripts de hooks y archivos nativos de subagentes),
//! convierte cada perfil en una composición y mueve la política única a
//! `corporate/<id>/`. Las carpetas externas no se modifican.

use crate::i18n::pick;
use crate::tr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::catalog::Catalog;
use crate::compose;
use crate::error::{Error, Result};
use crate::fsutil::{copy_dir, now_secs, read_optional, remove_dir_if_exists, write_atomic};
use crate::layer;
use crate::paths::Paths;
use crate::profile;
use crate::settings::Settings;

/// Archivo que marca el catálogo como migrado.
const MARKER: &str = ".version";
/// Carpetas de `$REINS_HOME` que no se copian al respaldo.
const SKIP_IN_BACKUP: [&str; 3] = ["backups", "tmp", "sessions"];

/// Resultado de la migración.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct MigrationReport {
    /// Respaldo completo previo.
    pub backup: Option<PathBuf>,
    /// Qué se hizo, en orden.
    pub done: Vec<String>,
    /// Lo que no se pudo migrar (el resto sigue funcionando).
    pub failed: Vec<String>,
}

/// `true` si ya se migró (o la instalación es nueva y nace migrada).
pub fn is_migrated(paths: &Paths) -> bool {
    paths.catalog_dir().join(MARKER).is_file()
}

/// Migra si hace falta. Devuelve el informe si migró algo en esta llamada.
///
/// # Errors
/// Devuelve error si no se puede crear el respaldo; los fallos de un perfil concreto se
/// anotan en el informe y no detienen el resto.
pub fn ensure(paths: &Paths) -> Result<Option<MigrationReport>> {
    if is_migrated(paths) {
        return Ok(None);
    }
    let fresh = !paths.reins_home.exists()
        || std::fs::read_dir(&paths.reins_home)
            .map(|mut d| d.next().is_none())
            .unwrap_or(true);
    std::fs::create_dir_all(paths.catalog_dir()).map_err(|e| Error::io(&paths.catalog_dir(), e))?;
    if fresh {
        write_marker(paths, &MigrationReport::default())?;
        return Ok(None);
    }
    let mut report = MigrationReport {
        backup: Some(backup(paths)?),
        ..Default::default()
    };
    move_library_skills(paths, &mut report);
    if let Err(err) = migrate_policy(paths, &mut report) {
        report.failed.push(tr!(
            "política corporativa: {err}",
            "corporate policy: {err}"
        ));
    }
    match profile::list(paths) {
        Ok(list) => {
            for summary in list {
                if let Err(err) = migrate_profile(paths, &summary.id, &mut report) {
                    report.failed.push(tr!(
                        "perfil «{}»: {err}",
                        "profile “{}”: {err}",
                        summary.id
                    ));
                }
            }
        }
        Err(err) => report
            .failed
            .push(tr!("perfiles: {err}", "profiles: {err}")),
    }
    write_marker(paths, &report)?;
    Ok(Some(report))
}

/// Copia `$REINS_HOME` (salvo respaldos y temporales) a `backups/migration-<fecha>/`.
fn backup(paths: &Paths) -> Result<PathBuf> {
    let dir = paths
        .backups_dir()
        .join(format!("migration-{}", now_secs()));
    std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
    let entries =
        std::fs::read_dir(&paths.reins_home).map_err(|e| Error::io(&paths.reins_home, e))?;
    for entry in entries.filter_map(|e| e.ok()) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if SKIP_IN_BACKUP.contains(&name.as_str()) || name == "catalog" {
            continue;
        }
        let source = entry.path();
        if source.is_dir() {
            copy_dir(&source, &dir.join(&name))?;
        } else if source.is_file() {
            std::fs::copy(&source, dir.join(&name)).map_err(|e| Error::io(&source, e))?;
        }
    }
    Ok(dir)
}

/// Pasa las skills de `library/skills/` a `catalog/skills/`.
fn move_library_skills(paths: &Paths, report: &mut MigrationReport) {
    let source = paths.library_dir().join("skills");
    let Ok(entries) = std::fs::read_dir(&source) else {
        return;
    };
    let target_root = paths.catalog_dir().join("skills");
    let mut moved = 0;
    for entry in entries.filter_map(|e| e.ok()) {
        let target = target_root.join(entry.file_name());
        if target.exists() {
            continue;
        }
        if std::fs::create_dir_all(&target_root).is_ok()
            && std::fs::rename(entry.path(), &target).is_ok()
        {
            moved += 1;
        }
    }
    if moved > 0 {
        report.done.push(tr!(
            "{moved} skill(s) de la biblioteca → catalog/skills",
            "{moved} library skill(s) → catalog/skills"
        ));
    }
}

/// Mueve la política única de `corporate/` a `corporate/<id>/` como composición y la activa.
fn migrate_policy(paths: &Paths, report: &mut MigrationReport) -> Result<()> {
    let root = paths.corporate_root();
    let legacy = root.join("policy.toml");
    let Some(text) = read_optional(&legacy)? else {
        return Ok(());
    };
    let policy = if compose::is_composition(&text) {
        None
    } else {
        Some(layer::parse(&text, &legacy)?)
    };
    let name = policy
        .as_ref()
        .and_then(|p| p.meta.as_ref())
        .map(|m| m.name.clone())
        .unwrap_or_else(|| pick("Corporativo", "Corporate").into());
    let mut id = profile::slugify(&name);
    if id.is_empty() {
        id = "corporativo".into();
    }
    let mut candidate = id.clone();
    let mut n = 2;
    while root.join(&candidate).exists() {
        candidate = format!("{id}-{n}");
        n += 1;
    }
    let dir = root.join(&candidate);
    let catalog = Catalog::at(dir.join("catalog"));
    if root.join("skills").is_dir() {
        copy_dir(&root.join("skills"), &catalog.root.join("skills"))?;
    }
    let composed = match &policy {
        Some(layer) => compose::to_toml(&compose::decompose(layer, &catalog, &paths.home, None)?)?,
        None => text.clone(),
    };
    write_atomic(&dir.join("policy.toml"), composed.as_bytes())?;
    for moved in ["history", "canvas.json"] {
        let from = root.join(moved);
        if from.exists() {
            std::fs::rename(&from, dir.join(moved)).map_err(|e| Error::io(&from, e))?;
        }
    }
    std::fs::remove_file(&legacy).map_err(|e| Error::io(&legacy, e))?;
    // `skills` y `agents` se conservan: los clientes pueden tener enlaces a ellas hasta la
    // siguiente aplicación, que las retira (`cleanup_legacy`).
    remove_dir_if_exists(&root.join(".skills-restore"))?;
    let mut settings = Settings::load(paths)?;
    settings.active_corporate = Some(candidate.clone());
    settings.save(paths)?;
    report.done.push(tr!(
        "política «{name}» → corporate/{candidate} (activa)",
        "policy “{name}” → corporate/{candidate} (active)"
    ));
    Ok(())
}

/// Convierte un perfil del esquema 1 en composición, copiando sus piezas al catálogo. El
/// texto anterior queda como `profile.v1.toml`.
fn migrate_profile(paths: &Paths, id: &str, report: &mut MigrationReport) -> Result<()> {
    let file = profile::profile_file(paths, id);
    let Some(text) = read_optional(&file)? else {
        return Ok(());
    };
    if compose::is_composition(&text) {
        return Ok(());
    }
    let layer = layer::parse(&text, &file)?;
    let composed = profile::profile_composition(paths, &layer, None)?;
    profile::parse_profile_text(paths, &composed, &file)?;
    write_atomic(&file.with_file_name("profile.v1.toml"), text.as_bytes())?;
    write_atomic(&file, composed.as_bytes())?;
    report.done.push(tr!(
        "perfil «{id}» → composición (piezas en catalog/; el anterior, en profile.v1.toml)",
        "profile “{id}” → composition (pieces in catalog/; the previous one, in \
         profile.v1.toml)"
    ));
    Ok(())
}

/// Escribe el marcador con el resumen de la migración.
fn write_marker(paths: &Paths, report: &MigrationReport) -> Result<()> {
    let mut text = String::from("2\n");
    for line in report.done.iter().chain(report.failed.iter()) {
        text.push_str(&format!("# {line}\n"));
    }
    write_atomic(&paths.catalog_dir().join(MARKER), text.as_bytes())
}

/// Ruta del marcador (para diagnósticos y pruebas).
pub fn marker(paths: &Paths) -> PathBuf {
    paths.catalog_dir().join(MARKER)
}

/// `true` si `path` está fuera de `$REINS_HOME` (sirve para comprobar la migración).
pub fn is_outside(paths: &Paths, path: &Path) -> bool {
    !path.starts_with(&paths.reins_home)
}

/// Carpetas de la política única anterior que la migración conserva para no romper los
/// enlaces ya aplicados en los clientes.
const LEGACY_DIRS: [&str; 2] = ["skills", "agents"];

/// Borra las carpetas de la política única anterior cuando ningún destino aplicado apunta ya a
/// ellas. Se llama después de cada aplicación correcta.
///
/// # Errors
/// Devuelve error si una carpeta sin uso no se puede borrar.
pub fn cleanup_legacy(paths: &Paths, state: &crate::state::State) -> Result<()> {
    let root = paths.corporate_root();
    if root.join("policy.toml").is_file() {
        // Sin migrar: la política única sigue en uso.
        return Ok(());
    }
    for name in LEGACY_DIRS {
        let legacy = root.join(name);
        // Un corporativo que se llame así tiene su propia `policy.toml`: no es la carpeta antigua.
        if !legacy.is_dir() || legacy.join("policy.toml").is_file() {
            continue;
        }
        let used = state
            .entries
            .values()
            .any(|e| std::fs::read_link(&e.path).is_ok_and(|target| target.starts_with(&legacy)));
        if !used {
            remove_dir_if_exists(&legacy)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::layer::Provider;
    use crate::state::{Entry, State, TargetKind};

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn sandbox() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        (dir, paths)
    }

    #[test]
    fn fresh_installs_are_born_migrated() {
        let (_dir, paths) = sandbox();
        assert!(!is_migrated(&paths));
        assert_eq!(ensure(&paths).unwrap(), None);
        assert!(is_migrated(&paths));
        assert_eq!(std::fs::read_to_string(marker(&paths)).unwrap(), "2\n");
        assert_eq!(ensure(&paths).unwrap(), None, "una sola vez");
        assert!(is_outside(&paths, Path::new("/opt/skills")));
        assert!(!is_outside(&paths, &paths.catalog_dir()));
    }

    #[test]
    fn migrates_library_policy_and_profiles_reporting_failures() {
        let (_dir, paths) = sandbox();
        let home = &paths.reins_home;
        // Biblioteca: una skill se mueve y otra ya estaba en el catálogo.
        write(&paths.library_dir().join("skills/pdf/SKILL.md"), "pdf");
        write(&paths.library_dir().join("skills/dup/SKILL.md"), "vieja");
        write(&paths.catalog_dir().join("skills/dup/SKILL.md"), "nueva");
        // Política única sin `[meta]`, con skills, historial y lienzo; `corporativo` ya existe.
        let root = paths.corporate_root();
        write(&root.join("policy.toml"), "schema = 1\n");
        write(&root.join("skills/acme-ui/SKILL.md"), "ui");
        write(&root.join("history/0001-x/entry.json"), "{}");
        write(&root.join("canvas.json"), "{}");
        std::fs::create_dir_all(root.join("corporativo")).unwrap();
        // Perfiles: uno del esquema 1, uno roto y uno que ya es composición.
        write(
            &paths.profiles_dir().join("viejo/profile.toml"),
            "schema = 1\n[meta]\nname = \"Viejo\"\n",
        );
        write(&paths.profiles_dir().join("roto/profile.toml"), "= = =");
        write(
            &paths.profiles_dir().join("nuevo/profile.toml"),
            "schema = 2\n[meta]\nname = \"Nuevo\"\n",
        );
        // Un enlace roto en la raíz (junction en Windows) no es ni archivo ni carpeta: no se
        // respalda.
        crate::fsutil::create_symlink(&home.join("no-existe"), &home.join("roto-enlace")).unwrap();

        let report = ensure(&paths).unwrap().unwrap();
        let backup = report.backup.clone().unwrap();
        assert!(backup.join("profiles/viejo/profile.toml").is_file());
        assert!(!backup.join("roto-enlace").exists());
        assert!(paths.catalog_dir().join("skills/pdf/SKILL.md").is_file());
        assert_eq!(
            std::fs::read_to_string(paths.catalog_dir().join("skills/dup/SKILL.md")).unwrap(),
            "nueva"
        );
        assert!(paths.library_dir().join("skills/dup").is_dir());
        let target = root.join("corporativo-2");
        assert!(target.join("policy.toml").is_file());
        assert!(target.join("catalog/skills/acme-ui/SKILL.md").is_file());
        assert!(target.join("history/0001-x").is_dir() && target.join("canvas.json").is_file());
        assert!(!root.join("policy.toml").exists());
        assert!(root.join("skills").is_dir(), "se conserva para los enlaces");
        assert_eq!(paths.active_corporate().as_deref(), Some("corporativo-2"));
        let viejo =
            std::fs::read_to_string(paths.profiles_dir().join("viejo/profile.toml")).unwrap();
        assert!(compose::is_composition(&viejo));
        assert!(paths.profiles_dir().join("viejo/profile.v1.toml").is_file());
        assert!(!paths.profiles_dir().join("nuevo/profile.v1.toml").exists());
        assert_eq!(report.failed.len(), 1, "{:?}", report.failed);
        assert!(report.failed[0].contains("roto"));
        assert!(report.done.iter().any(|d| d.contains("1 skill(s)")));
        let marker_text = std::fs::read_to_string(marker(&paths)).unwrap();
        assert!(marker_text.contains("# perfil «roto»"), "{marker_text}");
    }

    #[test]
    fn composed_single_policy_moves_as_is_and_broken_one_is_reported() {
        let (_dir, paths) = sandbox();
        let text = "schema = 2\n[meta]\nname = \"Acme\"\n";
        write(&paths.corporate_root().join("policy.toml"), text);
        let report = ensure(&paths).unwrap().unwrap();
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        let moved = paths.corporate_root().join("corporativo/policy.toml");
        assert_eq!(std::fs::read_to_string(moved).unwrap(), text);

        let (_dir, paths) = sandbox();
        write(
            &paths.corporate_root().join("policy.toml"),
            "schema = 1\n[[mcp]]\n",
        );
        let report = ensure(&paths).unwrap().unwrap();
        assert!(
            report.failed[0].starts_with("política corporativa"),
            "{:?}",
            report.failed
        );
        assert!(paths.corporate_root().join("policy.toml").is_file());
    }

    #[test]
    fn blocked_catalog_or_backup_folders_stop_the_migration() {
        let (_dir, paths) = sandbox();
        write(&paths.catalog_dir(), "no es una carpeta");
        assert!(ensure(&paths).is_err());
        assert!(!is_migrated(&paths));

        let (_dir, paths) = sandbox();
        write(&paths.backups_dir(), "no es una carpeta");
        assert!(ensure(&paths).is_err());
        assert!(!is_migrated(&paths), "sin respaldo no se migra");
    }

    #[test]
    fn library_skills_already_in_the_catalog_are_not_reported() {
        let (_dir, paths) = sandbox();
        write(&paths.library_dir().join("skills/dup/SKILL.md"), "vieja");
        write(&paths.catalog_dir().join("skills/dup/SKILL.md"), "nueva");
        let report = ensure(&paths).unwrap().unwrap();
        assert!(
            report.done.iter().all(|d| !d.contains("skill(s)")),
            "{:?}",
            report.done
        );
    }

    #[test]
    fn unreadable_settings_only_fail_the_profiles_step() {
        let (_dir, paths) = sandbox();
        write(&paths.settings_file(), "no_es_un_ajuste = true\n");
        let report = ensure(&paths).unwrap().unwrap();
        assert_eq!(report.failed.len(), 1);
        assert!(
            report.failed[0].starts_with("perfiles:"),
            "{:?}",
            report.failed
        );
        assert!(is_migrated(&paths));
        let mut empty = MigrationReport::default();
        migrate_profile(&paths, "no-existe", &mut empty).unwrap();
        assert!(empty.done.is_empty());
    }

    #[test]
    fn legacy_folders_are_kept_while_links_use_them() {
        let (dir, paths) = sandbox();
        let root = paths.corporate_root();
        write(&root.join("skills/acme-ui/SKILL.md"), "ui");
        write(&root.join("agents/a.md"), "a");
        // Un corporativo llamado `agents` no es la carpeta antigua.
        write(&root.join("agents/policy.toml"), "schema = 2\n");
        // Enlace simbólico en Unix, junction en Windows: la limpieza los trata igual.
        let link = dir.path().join(".claude").join("skills").join("acme-ui");
        crate::fsutil::create_symlink(&root.join("skills").join("acme-ui"), &link).unwrap();
        let mut state = State::default();
        state.entries.insert(
            "x".into(),
            Entry {
                provider: Provider::Claude,
                kind: TargetKind::Symlink,
                path: link.clone(),
                key: Vec::new(),
                hash: String::new(),
                previous: None,
                label: String::new(),
            },
        );
        // Sin migrar (política única presente) no se toca nada.
        write(&root.join("policy.toml"), "schema = 1\n");
        cleanup_legacy(&paths, &State::default()).unwrap();
        assert!(root.join("skills").is_dir());
        std::fs::remove_file(root.join("policy.toml")).unwrap();
        cleanup_legacy(&paths, &state).unwrap();
        assert!(root.join("skills").is_dir(), "un enlace la usa");
        assert!(root.join("agents").is_dir(), "es un corporativo");
        crate::fsutil::remove_if_exists(&link).unwrap();
        cleanup_legacy(&paths, &state).unwrap();
        assert!(!root.join("skills").exists());
    }
}
