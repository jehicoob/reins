//! Pruebas de integración del historial de versiones de la política corporativa.
//!
//! Cada prueba usa un directorio personal temporal; nunca toca la configuración real.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;

use reins_core::history::{self, Reason};
use reins_core::settings::EffectiveSecurity;
use reins_core::{Paths, bundle, profile};

fn policy(version: &str, instructions: &str) -> String {
    format!(
        "schema = 1\ninstructions = \"{instructions}\"\n\n[meta]\nname = \"Acme\"\nversion = \"{version}\"\n"
    )
}

fn skill(paths: &Paths, name: &str, body: &str) {
    let dir = reins_core::library::skill_dir(paths, reins_core::library::Scope::Corporate, name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Skill {name}\n---\n{body}\n"),
    )
    .unwrap();
}

fn import(
    paths: &Paths,
    file: &Path,
    allow_downgrade: bool,
) -> reins_core::Result<bundle::BundleImport> {
    bundle::import(
        paths,
        file,
        &EffectiveSecurity::default(),
        None,
        allow_downgrade,
    )
}

#[test]
fn saves_are_archived_and_deduplicated() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Paths::for_home(dir.path());
    // PATH de búsqueda vacío: nunca se detectan ni ejecutan el `claude` o el `codex` reales.
    paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());

    // Política previa a 0.4, sin historial: el primer guardado archiva también el estado anterior.
    fs::create_dir_all(paths.corporate_root()).unwrap();
    fs::write(
        paths.corporate_root().join("policy.toml"),
        policy("1.0.0", "uno"),
    )
    .unwrap();
    profile::save_policy_text(&paths, &policy("1.1.0", "dos")).unwrap();
    let entries = history::list(&paths).unwrap();
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].version.as_deref(), Some("1.1.0"));
    assert_eq!(entries[0].reason, Reason::Save);
    assert_eq!(entries[1].reason, Reason::Snapshot);

    // Guardar lo mismo no crea otra entrada.
    profile::save_policy_text(&paths, &policy("1.1.0", "dos")).unwrap();
    assert_eq!(history::list(&paths).unwrap().len(), 2);

    // Un texto inválido se rechaza y no toca nada.
    assert!(
        profile::save_policy_text(
            &paths,
            "schema = 1\n[meta]\nname = \"x\"\nversion = \"uno\"\n"
        )
        .is_err()
    );
    assert_eq!(history::list(&paths).unwrap().len(), 2);
}

#[test]
fn diff_restore_and_export_versions() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Paths::for_home(dir.path());
    // PATH de búsqueda vacío: nunca se detectan ni ejecutan el `claude` o el `codex` reales.
    paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());
    reins_core::corporate::create(&paths, "Acme").unwrap();
    skill(&paths, "estilo", "v1");
    profile::save_policy_text(&paths, &policy("1.0.0", "uno")).unwrap();
    let first = history::list(&paths).unwrap()[0].clone();
    assert_eq!(first.skills, vec!["estilo".to_string()]);

    skill(&paths, "estilo", "v2");
    skill(&paths, "nueva", "x");
    profile::save_policy_text(&paths, &policy("2.0.0", "dos")).unwrap();

    let diff = history::diff(&paths, &first.id, None).unwrap();
    assert!(diff.lines.iter().any(|l| l.text.contains("dos")));
    assert_eq!(diff.skills_added, vec!["nueva".to_string()]);
    assert_eq!(diff.skills_changed, vec!["estilo".to_string()]);
    assert!(diff.skills_removed.is_empty());

    // Exportar la versión antigua produce un paquete con sus skills de entonces.
    let file = dir.path().join("v1.reins");
    let report = history::export(&paths, &first.id, &file).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);
    let info = bundle::inspect(&paths, &file).unwrap();
    assert_eq!(info.version.as_deref(), Some("1.0.0"));
    assert_eq!(info.current_version.as_deref(), Some("2.0.0"));
    assert!(info.downgrade);

    // Restaurar devuelve la política y las skills exactas.
    let restored = history::restore(&paths, &first.id).unwrap().unwrap();
    assert_eq!(restored.reason, Reason::Restore);
    assert_eq!(restored.source.as_deref(), Some(first.id.as_str()));
    let text = profile::load_policy_text(&paths).unwrap().unwrap();
    assert!(text.contains("uno"));
    let skills = paths.corporate_dir().join("catalog/skills");
    let body = fs::read_to_string(skills.join("estilo/SKILL.md")).unwrap();
    assert!(body.contains("v1"));
    assert!(!skills.join("nueva").exists());
}

#[test]
fn importing_an_older_version_requires_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Paths::for_home(dir.path());
    // PATH de búsqueda vacío: nunca se detectan ni ejecutan el `claude` o el `codex` reales.
    paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());
    profile::save_policy_text(&paths, &policy("1.0.0", "uno")).unwrap();
    let old = dir.path().join("v1.reins");
    bundle::export(&paths, None, &old).unwrap();
    profile::save_policy_text(&paths, &policy("1.2.0", "dos")).unwrap();

    let err = import(&paths, &old, false).unwrap_err();
    assert!(err.to_string().contains("anterior a la activa"), "{err}");
    assert!(
        profile::load_policy_text(&paths)
            .unwrap()
            .unwrap()
            .contains("dos")
    );

    let imported = import(&paths, &old, true).unwrap();
    assert_eq!(imported.version.as_deref(), Some("1.0.0"));
    assert_eq!(imported.previous_version.as_deref(), Some("1.2.0"));
    let latest = &history::list(&paths).unwrap()[0];
    assert_eq!(latest.reason, Reason::Import);
    assert_eq!(imported.archived.as_deref(), Some(latest.id.as_str()));
    assert_eq!(latest.source.as_deref(), Some("v1.reins"));
}
