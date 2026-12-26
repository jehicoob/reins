//! Versiones nuevas de las skills importadas de GitHub
//! (`docs/spec/23-importacion-segura.md`, apartado 6).
//!
//! [`outdated`] solo consulta. [`update`] enseña las diferencias o las aplica, siempre por las
//! mismas capas de validación que una importación.

use crate::i18n::pick;
use crate::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ai::FileChange;
use crate::diff::diff_lines;
use crate::error::{Error, Result};
use crate::fsutil::{dir_hash, list_files};
use crate::github::{self, Fetch, GithubOrigin};
use crate::library::{
    self, Import, ImportAction, ImportOptions, LibrarySkill, OnConflict, Reviewer, Scope,
    Surroundings,
};
use crate::paths::Paths;
use crate::scan::FindingGroup;
use crate::settings::EffectiveSecurity;

/// Producto máximo de líneas de un archivo antes y después para calcular su diferencia, que es
/// cuadrática. Por encima solo se dice que cambió.
const MAX_DIFF_CELLS: usize = 4_000_000;

/// Situación de una skill frente a su origen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateState {
    /// Su contenido es el actual.
    Current,
    /// Hay una versión nueva.
    Outdated,
    /// No se pudo comprobar.
    Unknown,
}

/// Resultado de comprobar una skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateStatus {
    /// Nombre.
    pub name: String,
    /// Biblioteca.
    pub scope: Scope,
    /// De dónde se importó.
    pub origin: GithubOrigin,
    /// Commit actual de su rama.
    pub latest: Option<String>,
    /// Situación.
    pub state: UpdateState,
    /// Si la copia instalada tiene cambios propios.
    pub local_changes: bool,
    /// Por qué no se pudo comprobar.
    pub detail: Option<String>,
}

/// Qué hacer con la versión nueva.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Solo enseñar los cambios.
    #[default]
    Preview,
    /// Aplicarla, salvo que haya cambios propios.
    Apply,
    /// Aplicarla y perder los cambios propios.
    Discard,
}

/// Resultado de [`update`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UpdateReport {
    /// Nombre.
    pub name: String,
    /// Commit instalado.
    pub from: Option<String>,
    /// Commit nuevo.
    pub to: String,
    /// Qué pasó: instalada, en cuarentena u omitida si ya está al día. En la vista previa, lo
    /// que pasaría.
    pub action: ImportAction,
    /// Si se escribió algo.
    pub applied: bool,
    /// Si la copia instalada tiene cambios propios, que se perderían.
    pub local_changes: bool,
    /// Archivos que cambian respecto a la copia instalada.
    pub changes: Vec<FileChange>,
    /// Hallazgos de la versión nueva.
    pub findings: Vec<FindingGroup>,
    /// Observaciones (por ejemplo, que falló la revisión con agente).
    pub notes: Vec<String>,
}

/// `true` si la carpeta instalada no es exactamente lo que se importó.
fn has_local_changes(paths: &Paths, skill: &LibrarySkill) -> bool {
    let dir = library::skill_dir(paths, skill.scope, &skill.name);
    match &skill.provenance.upstream_sha256 {
        Some(upstream) => dir_hash(&dir).map_or(true, |hash| hash != *upstream),
        None => skill.modified,
    }
}

/// Comprueba todas las skills con origen de GitHub. Solo lee: una consulta por repositorio si
/// nada cambió y, como mucho, dos más para saber si el cambio afecta a cada skill.
///
/// # Errors
/// Devuelve error si el índice no se puede leer. Un repositorio que no responde no es un
/// error: sus skills quedan como [`UpdateState::Unknown`].
pub fn outdated(paths: &Paths, fetch: Fetch) -> Result<Vec<UpdateStatus>> {
    // Las respuestas se guardan (también los fallos) para no repetir consultas.
    let mut commits: BTreeMap<String, std::result::Result<String, String>> = BTreeMap::new();
    let mut trees: BTreeMap<String, std::result::Result<BTreeMap<String, String>, String>> =
        BTreeMap::new();
    let mut out = Vec::new();
    for skill in library::load_index(paths)?.skills.values() {
        let Some(origin) = skill.provenance.origin.clone() else {
            continue;
        };
        let reference = origin.tracked_reference().to_string();
        let latest = commits
            .entry(format!("{}@{reference}", origin.repository()))
            .or_insert_with(|| {
                github::resolve_commit(&origin, &reference, fetch).map_err(|e| e.to_string())
            })
            .clone();
        let mut folder = |commit: &str| {
            trees
                .entry(format!("{}@{commit}", origin.repository()))
                .or_insert_with(|| {
                    github::folder_shas(&origin, commit, fetch).map_err(|e| e.to_string())
                })
                .clone()
                .map(|shas| shas.get(&origin.path).cloned())
        };
        let compared = match (&latest, &origin.commit) {
            (Ok(new), Some(old)) if new == old => Ok(UpdateState::Current),
            (Ok(new), Some(old)) => folder(new).and_then(|new| match new {
                None => Err(pick(
                    "la carpeta ya no está en el repositorio",
                    "the folder is no longer in the repository",
                )
                .to_string()),
                new if folder(old)? == new => Ok(UpdateState::Current),
                _ => Ok(UpdateState::Outdated),
            }),
            (Ok(_), None) => Err(pick(
                "no se sabe qué commit se importó",
                "it is not known which commit was imported",
            )
            .to_string()),
            (Err(reason), _) => Err(reason.clone()),
        };
        out.push(UpdateStatus {
            name: skill.name.clone(),
            scope: skill.scope,
            local_changes: has_local_changes(paths, skill),
            latest: latest.ok(),
            state: compared.clone().unwrap_or(UpdateState::Unknown),
            detail: compared.err(),
            origin,
        });
    }
    Ok(out)
}

/// Compara la skill instalada con la versión actual de su rama y, según `mode`, la aplica. Si
/// las reglas encuentran algo nuevo, la versión nueva queda en cuarentena y la instalada sigue
/// en uso.
///
/// `commit` es la versión que se enseñó en la vista previa ([`UpdateReport::to`]): se aplica esa
/// aunque la rama haya avanzado. Sin él, la más reciente.
///
/// # Errors
/// Se niega si la skill no viene de GitHub, si ya no existe allí o si tiene cambios propios y no
/// se pidió descartarlos.
#[allow(clippy::too_many_arguments)]
pub fn update(
    paths: &Paths,
    scope: Scope,
    name: &str,
    mode: Mode,
    commit: Option<&str>,
    security: &EffectiveSecurity,
    reviewer: Option<Reviewer>,
    fetch: Fetch,
) -> Result<UpdateReport> {
    let index = library::load_index(paths)?;
    let skill = index
        .skills
        .get(&library::key(scope, name))
        .ok_or_else(|| {
            Error::Refused(tr!(
                "no hay ninguna skill «{name}» en la biblioteca",
                "there is no skill “{name}” in the library"
            ))
        })?;
    let previous = &skill.provenance;
    let mut origin = previous.origin.clone().ok_or_else(|| {
        Error::Refused(tr!(
            "«{name}» no se importó de GitHub: vuelve a importarla para actualizarla",
            "“{name}” was not imported from GitHub: import it again to update it"
        ))
    })?;
    let local_changes = has_local_changes(paths, skill);
    if mode == Mode::Apply && local_changes {
        return Err(Error::Refused(tr!(
            "«{name}» tiene cambios propios que se perderían; revisa las diferencias y pide descartarlos si estás de acuerdo",
            "“{name}” has changes of its own that would be lost; review the differences \
             and ask to discard them if you agree"
        )));
    }
    let from = origin.commit.clone();
    let to = match commit {
        Some(commit) if github::is_commit(commit) => commit.to_string(),
        Some(other) => {
            return Err(Error::Refused(tr!(
                "«{other}» no es un commit completo",
                "“{other}” is not a full commit"
            )));
        }
        None => github::resolve_commit(&origin, origin.tracked_reference(), fetch)?,
    };
    origin.commit = Some(to.clone());

    library::with_staging(paths, |staging| {
        let content = staging.join("content");
        let fetched = github::fetch_into(&origin, &content, fetch)?;
        library::check_limits(&content)?;
        let root = if origin.path.is_empty() {
            library::strip_single_top_dir(&content)
        } else {
            content
        };
        let files = &fetched.repository_files;
        let run = |dry_run: bool| {
            let options = ImportOptions {
                on_conflict: OnConflict::Replace,
                dry_run,
                ..Default::default()
            };
            Import {
                paths,
                options: &options,
                security,
                reviewer,
                label: library::plain_source(&skill.source).to_string(),
                scope,
                root: root.clone(),
                origin: Some(origin.clone()),
                license: fetched.license.clone().or_else(|| previous.license.clone()),
                plugin: previous.plugin.clone(),
                surroundings: if origin.path.is_empty() {
                    Surroundings::Nothing
                } else {
                    Surroundings::Repository(origin.path.clone(), files.clone())
                },
            }
            .single(name)
        };
        // Primero sin escribir: así se sabe si es válida y si de verdad cambió algo.
        let (mut item, mut report) = run(true)?;
        let current = Some(dir_hash(&root)?) == previous.upstream_sha256;
        if item.action == ImportAction::Skipped && !current {
            return Err(Error::Refused(tr!(
                "la versión nueva de «{name}» no se puede instalar: {}",
                "the new version of “{name}” cannot be installed: {}",
                item.reason.unwrap_or_default()
            )));
        }
        let changes = if current {
            item.action = ImportAction::Skipped;
            Vec::new()
        } else {
            changes(&library::skill_dir(paths, scope, name), &root)?
        };
        let applied = mode != Mode::Preview && !current;
        if applied {
            // La descarga tarda: la persona pudo editar la skill mientras tanto.
            if mode == Mode::Apply && has_local_changes(paths, skill) {
                return Err(Error::Refused(tr!(
                    "«{name}» cambió mientras se descargaba la versión nueva: revisa las diferencias",
                    "“{name}” changed while the new version was being downloaded: review the \
                     differences"
                )));
            }
            (item, report) = run(false)?;
        }
        Ok(UpdateReport {
            name: name.to_string(),
            from,
            to,
            action: item.action,
            applied,
            local_changes,
            changes,
            findings: item.findings,
            notes: report.notes,
        })
    })
}

/// Archivos distintos entre dos carpetas, en orden. El contenido de un archivo binario no se
/// enseña, solo que cambió.
fn changes(old: &Path, new: &Path) -> Result<Vec<FileChange>> {
    let old_files = if old.is_dir() {
        list_files(old)?
    } else {
        Vec::new()
    };
    let files: BTreeSet<_> = old_files.into_iter().chain(list_files(new)?).collect();
    let mut out = Vec::new();
    for file in files {
        let before = std::fs::read(old.join(&file)).ok();
        let after = std::fs::read(new.join(&file)).ok();
        if before == after {
            continue;
        }
        let text = |bytes: Option<Vec<u8>>| {
            bytes.map(|b| {
                String::from_utf8(b)
                    .unwrap_or_else(|_| pick("(archivo binario)", "(binary file)").into())
            })
        };
        let (before, after) = (text(before), text(after));
        let (a, b) = (
            before.as_deref().unwrap_or(""),
            after.as_deref().unwrap_or(""),
        );
        let diff = if a.lines().count() * b.lines().count() > MAX_DIFF_CELLS {
            Vec::new()
        } else {
            diff_lines(a, b)
        };
        out.push(FileChange {
            path: file.to_string_lossy().replace('\\', "/"),
            before,
            after,
            diff,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::ImportSource;
    use serde_json::json;
    use std::cell::RefCell;

    /// GitHub de mentira: un commit actual y los archivos de cada commit.
    struct Remote {
        head: RefCell<char>,
        files: RefCell<BTreeMap<char, Vec<(&'static str, String)>>>,
        calls: RefCell<Vec<String>>,
    }

    fn sha(letter: char) -> String {
        std::iter::repeat_n(letter, 40).collect()
    }

    const PDF: &str = "---\nname: pdf\ndescription: PDF\n---\n";

    impl Remote {
        fn new() -> Self {
            let remote = Remote {
                head: RefCell::new('a'),
                files: RefCell::default(),
                calls: RefCell::default(),
            };
            remote.publish('a', &[("skills/pdf/SKILL.md", PDF)]);
            remote
        }

        /// Publica un commit nuevo con esos archivos.
        fn publish(&self, commit: char, files: &[(&'static str, &str)]) {
            *self.head.borrow_mut() = commit;
            self.files.borrow_mut().insert(
                commit,
                files.iter().map(|(p, t)| (*p, t.to_string())).collect(),
            );
        }

        fn fetch(&self, url: &str) -> Result<Vec<u8>> {
            self.calls.borrow_mut().push(url.to_string());
            if url.contains("/commits/") {
                return Ok(json!({ "sha": sha(*self.head.borrow()) })
                    .to_string()
                    .into_bytes());
            }
            let all = self.files.borrow();
            let (_, files) = all.iter().find(|(c, _)| url.contains(&sha(**c))).unwrap();
            if url.contains("git/trees") {
                let mut tree: Vec<_> = files
                    .iter()
                    .map(|(p, t)| json!({"type": "blob", "path": p, "size": t.len()}))
                    .collect();
                let folder: String = files
                    .iter()
                    .filter(|(p, _)| p.starts_with("skills/pdf/"))
                    .map(|(p, t)| format!("{p}{t}"))
                    .collect();
                if !folder.is_empty() {
                    let hash = crate::fsutil::sha256_hex(folder.as_bytes());
                    tree.push(json!({"type": "tree", "path": "skills/pdf", "sha": hash}));
                }
                return Ok(json!({ "tree": tree }).to_string().into_bytes());
            }
            files
                .iter()
                .find(|(p, _)| url.ends_with(p))
                .map(|(_, t)| t.clone().into_bytes())
                .ok_or_else(|| Error::Refused(format!("no se pudo descargar {url}")))
        }
    }

    struct World {
        _dir: tempfile::TempDir,
        paths: Paths,
        remote: Remote,
    }

    impl World {
        /// Con la skill `pdf` importada del commit `a`.
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let world = World {
                paths: Paths::for_home(dir.path()),
                _dir: dir,
                remote: Remote::new(),
            };
            let report = world.import("https://github.com/o/r/tree/main/skills/pdf");
            assert_eq!(report.installed, ["pdf"]);
            world
        }

        fn import(&self, url: &str) -> library::ImportReport {
            library::import_with(
                &self.paths,
                &ImportSource::Url { url: url.into() },
                &ImportOptions::default(),
                &EffectiveSecurity::default(),
                None,
                &|url| self.remote.fetch(url),
            )
            .unwrap()
        }

        fn update(&self, mode: Mode) -> Result<UpdateReport> {
            self.update_to(mode, None)
        }

        fn update_to(&self, mode: Mode, commit: Option<&str>) -> Result<UpdateReport> {
            update(
                &self.paths,
                Scope::Personal,
                "pdf",
                mode,
                commit,
                &EffectiveSecurity::default(),
                None,
                &|url| self.remote.fetch(url),
            )
        }

        fn outdated(&self) -> UpdateStatus {
            outdated(&self.paths, &|url| self.remote.fetch(url))
                .unwrap()
                .remove(0)
        }

        fn installed(&self) -> LibrarySkill {
            library::load_index(&self.paths).unwrap().skills["personal/pdf"].clone()
        }

        fn file(&self, name: &str) -> std::path::PathBuf {
            library::skill_dir(&self.paths, Scope::Personal, "pdf").join(name)
        }
    }

    #[test]
    fn the_commit_and_folder_are_remembered() {
        let world = World::new();
        let origin = world.installed().provenance.origin.unwrap();
        assert_eq!(origin.commit, Some(sha('a')));
        assert_eq!(
            (origin.reference.as_str(), origin.path.as_str()),
            ("main", "skills/pdf")
        );
        assert!(
            world.remote.calls.borrow()[1].contains(&sha('a')),
            "descarga por commit"
        );
    }

    #[test]
    fn outdated_only_reports_changes_in_the_folder() {
        let world = World::new();
        assert_eq!(world.outdated().state, UpdateState::Current);
        world
            .remote
            .publish('b', &[("skills/pdf/SKILL.md", PDF), ("README.md", "otro")]);
        assert_eq!(world.outdated().state, UpdateState::Current);
        world
            .remote
            .publish('c', &[("skills/pdf/SKILL.md", "otra")]);
        let status = world.outdated();
        assert_eq!(status.state, UpdateState::Outdated);
        assert_eq!(status.latest, Some(sha('c')));
        assert!(!status.local_changes);
        world.remote.publish('d', &[("README.md", "vacío")]);
        let gone = world.outdated();
        assert_eq!(gone.state, UpdateState::Unknown);
        assert!(gone.detail.unwrap().contains("ya no está"));
        let down = outdated(&world.paths, &|_| Err(Error::Refused("sin red".into())));
        let down = down.unwrap().remove(0);
        assert_eq!((down.state, down.latest), (UpdateState::Unknown, None));
    }

    #[test]
    fn updates_show_the_changes_before_applying_them() {
        let world = World::new();
        let same = world.update(Mode::Apply).unwrap();
        assert_eq!((same.action, same.applied), (ImportAction::Skipped, false));
        assert!(same.changes.is_empty());
        world.remote.publish(
            'b',
            &[
                ("skills/pdf/SKILL.md", &format!("{PDF}Nuevo\n")),
                ("skills/pdf/guia.md", "Guía\n"),
            ],
        );
        let preview = world.update(Mode::Preview).unwrap();
        assert_eq!(
            (preview.action, preview.applied),
            (ImportAction::Installed, false)
        );
        let paths: Vec<&str> = preview.changes.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["SKILL.md", "guia.md"]);
        assert!(
            !world.file("guia.md").exists(),
            "la vista previa no escribe"
        );
        let applied = world.update(Mode::Apply).unwrap();
        assert!(applied.applied && world.file("guia.md").exists());
        let origin = world.installed().provenance.origin.unwrap();
        assert_eq!(origin.commit, Some(sha('b')));
        assert_eq!(world.outdated().state, UpdateState::Current);
    }

    #[test]
    fn the_previewed_commit_is_the_one_applied() {
        let world = World::new();
        let publish = |commit, text: &str| {
            let text = format!("{PDF}{text}\n");
            world
                .remote
                .publish(commit, &[("skills/pdf/SKILL.md", &text)]);
        };
        publish('b', "Visto");
        let preview = world.update(Mode::Preview).unwrap();
        publish('c', "Nunca visto");
        let applied = world.update_to(Mode::Apply, Some(&preview.to)).unwrap();
        assert_eq!((applied.to, applied.applied), (sha('b'), true));
        let text = std::fs::read_to_string(world.file("SKILL.md")).unwrap();
        assert!(text.contains("Visto"), "{text}");
        assert_eq!(world.outdated().state, UpdateState::Outdated);
        let err = world.update_to(Mode::Apply, Some("main")).unwrap_err();
        assert!(err.to_string().contains("no es un commit"), "{err}");
    }

    #[test]
    fn edits_made_during_the_download_are_not_lost() {
        let world = World::new();
        world
            .remote
            .publish('b', &[("skills/pdf/SKILL.md", &format!("{PDF}Nuevo\n"))]);
        let result = update(
            &world.paths,
            Scope::Personal,
            "pdf",
            Mode::Apply,
            None,
            &EffectiveSecurity::default(),
            None,
            &|url| {
                std::fs::write(world.file("mio.md"), "mío").unwrap();
                world.remote.fetch(url)
            },
        );
        let err = result.unwrap_err().to_string();
        assert!(err.contains("mientras se descargaba"), "{err}");
        assert!(world.file("mio.md").exists());
    }

    #[test]
    fn files_outside_the_folder_are_reported_with_the_repository_list() {
        let world = World::new();
        world.remote.publish(
            'b',
            &[
                (
                    "skills/pdf/SKILL.md",
                    &format!("{PDF}Usa ../shared/run.sh y ../no-existe.sh\n"),
                ),
                ("skills/shared/run.sh", "ls\n"),
            ],
        );
        let report = world.update(Mode::Preview).unwrap();
        assert_eq!(report.action, ImportAction::Quarantined);
        assert_eq!(report.findings.len(), 1);
        assert_eq!(report.findings[0].excerpts, ["../shared/run.sh"]);
    }

    #[test]
    fn own_changes_are_only_lost_on_request() {
        let world = World::new();
        std::fs::write(world.file("mio.md"), "mío").unwrap();
        world
            .remote
            .publish('b', &[("skills/pdf/SKILL.md", &format!("{PDF}Nuevo\n"))]);
        assert!(world.outdated().local_changes);
        let err = world.update(Mode::Apply).unwrap_err().to_string();
        assert!(err.contains("cambios propios"), "{err}");
        assert!(world.file("mio.md").exists());
        assert!(world.update(Mode::Preview).unwrap().local_changes);
        world.update(Mode::Discard).unwrap();
        assert!(!world.file("mio.md").exists());
    }

    #[test]
    fn new_findings_quarantine_the_update_and_keep_the_installed_one() {
        let world = World::new();
        world.remote.publish(
            'b',
            &[
                ("skills/pdf/SKILL.md", PDF),
                ("skills/pdf/run.sh", "#!/bin/sh\nls\n"),
            ],
        );
        let report = world.update(Mode::Apply).unwrap();
        assert_eq!(report.action, ImportAction::Quarantined);
        assert!(!world.file("run.sh").exists());
        let index = library::load_index(&world.paths).unwrap();
        let id = index.quarantine.keys().next().unwrap().clone();
        // Se aprueba sin pedir «reemplazar»: ya se sabía que sustituye a la instalada.
        library::approve(&world.paths, &id, OnConflict::Keep, None).unwrap();
        assert!(world.file("run.sh").exists());
        assert_eq!(world.outdated().state, UpdateState::Current);
    }

    #[test]
    fn skills_without_a_known_origin_cannot_be_updated() {
        let world = World::new();
        world.remote.publish('b', &[("skills/pdf/otro.md", "x")]);
        let err = world.update(Mode::Preview).unwrap_err().to_string();
        assert!(err.contains("falta SKILL.md"), "{err}");
        let unknown = update(
            &world.paths,
            Scope::Personal,
            "nada",
            Mode::Preview,
            None,
            &EffectiveSecurity::default(),
            None,
            &|_| unreachable!(),
        );
        assert!(unknown.unwrap_err().to_string().contains("no hay ninguna"));
        library::remove(&world.paths, Scope::Personal, "pdf").unwrap();
        let folder = world.paths.home.join("pdf");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("SKILL.md"), PDF).unwrap();
        library::import(
            &world.paths,
            &ImportSource::Folder { path: folder },
            &ImportOptions::default(),
            &EffectiveSecurity::default(),
            None,
        )
        .unwrap();
        let err = world.update(Mode::Preview).unwrap_err().to_string();
        assert!(err.contains("no se importó de GitHub"), "{err}");
        assert!(
            outdated(&world.paths, &|_| unreachable!())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_failed_commit_lookup_imports_without_origin() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let remote = Remote::new();
        let report = library::import_with(
            &paths,
            &ImportSource::Url {
                url: format!("https://github.com/o/r/tree/{}/skills/pdf", sha('a')),
            },
            &ImportOptions::default(),
            &EffectiveSecurity::default(),
            None,
            &|url| {
                if url.contains("/commits/") {
                    Err(Error::Refused("cuota agotada".into()))
                } else {
                    remote.fetch(url)
                }
            },
        )
        .unwrap();
        assert_eq!(report.installed, ["pdf"]);
        assert!(report.notes[0].contains("cuota agotada"));
        let index = library::load_index(&paths).unwrap();
        assert_eq!(index.skills["personal/pdf"].provenance.origin, None);
    }

    #[test]
    fn differences_cover_new_removed_binary_and_huge_files() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::create_dir_all(&new).unwrap();
        std::fs::write(old.join("fuera"), "x").unwrap();
        std::fs::write(new.join("bin"), [0xff, 0xfe]).unwrap();
        std::fs::write(old.join("igual"), "x").unwrap();
        std::fs::write(new.join("igual"), "x").unwrap();
        std::fs::write(old.join("gordo"), "a\n".repeat(3000)).unwrap();
        std::fs::write(new.join("gordo"), "b\n".repeat(3000)).unwrap();
        let found = changes(&old, &new).unwrap();
        let names: Vec<&str> = found.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(names, ["bin", "fuera", "gordo"]);
        assert_eq!(found[0].after.as_deref(), Some("(archivo binario)"));
        assert!(found[1].after.is_none());
        assert!(found[2].diff.is_empty());
        assert_eq!(changes(&dir.path().join("no"), &new).unwrap().len(), 3);
    }
}
