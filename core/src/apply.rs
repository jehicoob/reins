//! Aplicación del plan con respaldo previo, y reversión al último respaldo.
//!
//! Cada aplicación crea `backups/<marca>/` con una copia de cada archivo que va a tocar,
//! un `manifest.json` y el estado anterior. La reversión solo procede si nadie cambió
//! esos archivos después; si alguno cambió, no se toca nada.

use crate::i18n::pick;
use crate::tr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as Json};
use toml_edit::DocumentMut;

use crate::error::{Error, Result};
use crate::fsutil::{
    create_symlink, is_symlink, path_fingerprint, read_optional, remove_if_exists, sha256_hex,
    write_atomic,
};
use crate::native::{
    block_remove, block_set, json_array_remove, json_array_upsert, json_remove, json_set,
    load_json, load_toml, toml_remove, toml_set,
};
use crate::paths::Paths;
use crate::plan::{Action, ConflictCause, Op, OpKind, Plan};
use crate::render::Desired;
use crate::state::{Entry, State, TargetKind};

/// Cómo estaba una ruta antes de aplicar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Previous {
    /// No existía.
    Absent,
    /// Era un archivo; su copia está en `files/<copy>` dentro del respaldo.
    File {
        /// Nombre de la copia.
        copy: String,
    },
    /// Era un enlace simbólico hacia `target`.
    Symlink {
        /// Destino del enlace.
        target: PathBuf,
    },
}

/// Ruta registrada en un respaldo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackupEntry {
    /// Ruta original.
    pub path: PathBuf,
    /// Estado anterior a la aplicación.
    pub previous: Previous,
    /// Huella justo después de aplicar; la reversión exige que no haya cambiado.
    pub after: String,
}

/// Contenido de `manifest.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Identificador del respaldo (nombre de su carpeta).
    pub id: String,
    /// Rutas afectadas.
    pub entries: Vec<BackupEntry>,
    /// Si se aplicó sin copiar nada (garantía `backup` del asistente desactivada): esa
    /// aplicación no se puede deshacer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub without_backup: bool,
}

/// Resultado de una aplicación.
#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    /// Respaldo creado; `None` si no había nada que cambiar.
    pub backup: Option<String>,
    /// Operaciones ejecutadas.
    pub applied: usize,
    /// Plan que se aplicó.
    pub plan: Plan,
}

/// Resultado de una reversión.
#[derive(Debug, Clone, Serialize)]
pub struct RollbackReport {
    /// Respaldo restaurado.
    pub backup: String,
    /// Rutas restauradas.
    pub restored: Vec<PathBuf>,
}

/// Ejecuta un plan ya calculado.
///
/// # Errors
/// Se niega con [`Error::Refused`] si el plan tiene conflictos o errores; devuelve
/// error de E/S si una escritura falla (el respaldo permite revertir lo hecho).
pub fn apply(plan: Plan, paths: &Paths, state: State) -> Result<ApplyReport> {
    apply_with_backup(plan, paths, state, true)
}

/// Igual que [`apply`], pero con `backup = false` no copia nada: solo deja un manifiesto
/// que marca la aplicación como irreversible, para que [`rollback`] no restaure por error un
/// respaldo anterior. Lo usa el asistente cuando la persona desactiva esa garantía.
///
/// # Errors
/// Igual que [`apply`].
pub fn apply_with_backup(
    plan: Plan,
    paths: &Paths,
    mut state: State,
    backup: bool,
) -> Result<ApplyReport> {
    if !plan.can_apply() {
        return Err(Error::Refused(
            pick(
                "el plan tiene conflictos o errores; revísalos con `reins plan`",
                "the plan has conflicts or errors; review them with `reins plan`",
            )
            .into(),
        ));
    }
    let actions: Vec<&Action> = plan
        .ops
        .iter()
        .filter(|o| matches!(o.op, OpKind::Create | OpKind::Update | OpKind::Remove))
        .map(|o| &o.action)
        .collect();
    if actions.is_empty() {
        return Ok(ApplyReport {
            backup: None,
            applied: 0,
            plan,
        });
    }

    let backup_id = new_backup_id(paths);
    let backup_dir = paths.backups_dir().join(&backup_id);
    let touched = touched_paths(&actions);
    let mut entries = if backup {
        let entries = backup_paths(&touched, &backup_dir)?;
        state.save(&backup_dir.join("state-before.json"))?;
        entries
    } else {
        std::fs::create_dir_all(&backup_dir).map_err(|e| Error::io(&backup_dir, e))?;
        Vec::new()
    };

    // Agrupar por archivo para cargar y escribir cada archivo compartido una sola vez.
    let mut by_path: BTreeMap<PathBuf, Vec<&Action>> = BTreeMap::new();
    for action in &actions {
        if let Some(path) = action_path(action) {
            by_path.entry(path.to_path_buf()).or_default().push(action);
        }
    }
    for (path, group) in &by_path {
        execute_group(path, group)?;
    }

    for action in &actions {
        record(&mut state, action);
    }
    for entry in &mut entries {
        entry.after = path_fingerprint(&entry.path);
    }
    let manifest = Manifest {
        id: backup_id.clone(),
        entries,
        without_backup: !backup,
    };
    write_json(&backup_dir.join("manifest.json"), &manifest)?;
    state.save(&paths.state_file())?;
    // Limpieza oportunista tras la migración; si falla, la aplicación ya está hecha y se
    // reintenta en la siguiente.
    let _ = crate::migrate::cleanup_legacy(paths, &state);

    Ok(ApplyReport {
        backup: Some(backup_id),
        applied: actions.len(),
        plan,
    })
}

/// Contenido que hay ahora en el destino `entry`, si se puede sustituir, y su valor ya
/// interpretado si es una entrada de un archivo compartido.
pub(crate) fn replaceable_value(entry: &Entry) -> Result<(String, Option<serde_json::Value>)> {
    match crate::plan::read_current(entry.kind, &entry.path, &entry.key, Some(entry), None)? {
        crate::plan::Current::Value(value, parsed) => Ok((value, parsed)),
        crate::plan::Current::Absent => Err(Error::Refused(tr!(
            "{} ya no existe: el plan lo volverá a crear",
            "{} no longer exists: the plan will create it again",
            entry.path.display()
        ))),
        crate::plan::Current::Foreign(why) => Err(Error::Refused(tr!(
            "no se puede sustituir: {why}",
            "it cannot be replaced: {why}"
        ))),
    }
}

/// Se niega si `value` no es el contenido que la persona comparó.
fn check_seen(entry: &Entry, value: &str, expected_sha256: &str) -> Result<String> {
    let hash = sha256_hex(value.as_bytes());
    if hash == expected_sha256 {
        return Ok(hash);
    }
    Err(Error::Refused(tr!(
        "{} cambió desde que lo comparaste: vuelve a mirarlo antes de decidir",
        "{} changed since you compared it: look at it again before deciding",
        entry.path.display()
    )))
}

/// Toma el contenido actual de un destino de Reins que cambió fuera como punto de partida
/// (`docs/spec/24-resolucion-de-problemas.md`, 4.2). No escribe en el cliente: el siguiente
/// plan lo muestra como actualización (o eliminación), con su diferencia, y aplicar lo guarda
/// en el respaldo antes de tocarlo.
///
/// `expected_sha256` es la huella del contenido que se comparó ([`crate::plan::Op`]).
///
/// # Errors
/// Se niega si el destino no es de Reins, ya no existe, tiene una forma incompatible o cambió
/// desde que se comparó.
pub fn take_over(paths: &Paths, id: &str, expected_sha256: &str) -> Result<()> {
    let mut state = State::load(&paths.state_file())?;
    let Some(entry) = state.entries.get_mut(id) else {
        return Err(Error::Refused(tr!(
            "«{id}» no es un destino de Reins; para incorporarlo usa «Adoptar»",
            "“{id}” is not a Reins target; to bring it in, use “Adopt”"
        )));
    };
    let (value, _) = replaceable_value(entry)?;
    entry.hash = check_seen(entry, &value, expected_sha256)?;
    state.save(&paths.state_file())
}

/// Toma el control de un destino que ya existía y Reins no gestionaba (spec 24, 4.3). No escribe
/// en el cliente: lo registra con su contenido actual, y aplicar lo guarda en el respaldo antes
/// de sustituirlo.
///
/// # Errors
/// Se niega si `op` no es un destino ajeno sustituible o si cambió desde que se comparó.
pub fn claim(paths: &Paths, op: &Op, expected_sha256: &str) -> Result<()> {
    let Some(entry) = &op.claim else {
        return Err(Error::Refused(tr!(
            "«{}» no es un destino ajeno que Reins pueda sustituir",
            "“{}” is not an external target that Reins can replace",
            op.id
        )));
    };
    let (value, _) = replaceable_value(entry)?;
    check_seen(entry, &value, expected_sha256)?;
    let mut state = State::load(&paths.state_file())?;
    state.entries.insert(op.id.clone(), entry.clone());
    state.save(&paths.state_file())
}

/// Deja de gestionar un destino que ya no se declara y cambió fuera (spec 24, 4.2). Solo borra
/// el registro de Reins: el archivo se queda como está.
///
/// # Errors
/// Se niega si el destino sigue declarado o no está en conflicto.
pub fn forget(paths: &Paths, op: &Op) -> Result<()> {
    if op.cause != Some(ConflictCause::RemovalChanged) {
        return Err(Error::Refused(tr!(
            "«{}» sigue en tu configuración: quítalo del perfil para dejar de gestionarlo",
            "“{}” is still in your configuration: remove it from the profile to stop \
             managing it",
            op.id
        )));
    }
    let mut state = State::load(&paths.state_file())?;
    state.entries.remove(&op.id);
    state.save(&paths.state_file())
}

/// Restaura el último respaldo no revertido.
///
/// # Errors
/// Se niega si no hay respaldos o si algún archivo cambió después de la aplicación.
pub fn rollback(paths: &Paths) -> Result<RollbackReport> {
    let backup_dir = latest_backup(paths).ok_or_else(|| {
        Error::Refused(
            pick(
                "no hay respaldos que revertir",
                "there are no backups to revert",
            )
            .into(),
        )
    })?;
    let manifest_path = backup_dir.join("manifest.json");
    let text = read_optional(&manifest_path)?.ok_or_else(|| {
        Error::Refused(tr!(
            "respaldo incompleto: falta {}",
            "incomplete backup: {} is missing",
            manifest_path.display()
        ))
    })?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|e| Error::parse(&manifest_path, e.to_string()))?;
    if manifest.without_backup {
        return Err(Error::Refused(
            pick("la última aplicación se hizo sin respaldo (garantía desactivada): no se puede deshacer", "the last apply was done without a backup (safeguard turned off): it cannot be \
             undone")
                .into(),
        ));
    }

    let changed: Vec<String> = manifest
        .entries
        .iter()
        .filter(|e| path_fingerprint(&e.path) != e.after)
        .map(|e| e.path.display().to_string())
        .collect();
    if !changed.is_empty() {
        return Err(Error::Refused(tr!(
            "no se revierte: estos archivos cambiaron después de aplicar: {}",
            "not reverted: these files changed after applying: {}",
            changed.join(", ")
        )));
    }

    let mut restored = Vec::new();
    for entry in &manifest.entries {
        restore(entry, &backup_dir)?;
        restored.push(entry.path.clone());
    }
    let state_before = State::load(&backup_dir.join("state-before.json"))?;
    state_before.save(&paths.state_file())?;

    let done = backup_dir.with_file_name(format!("{}.rolled-back", manifest.id));
    std::fs::rename(&backup_dir, &done).map_err(|e| Error::io(&backup_dir, e))?;
    Ok(RollbackReport {
        backup: manifest.id,
        restored,
    })
}

/// Ruta del archivo que modifica una acción.
fn action_path(action: &Action) -> Option<&Path> {
    match action {
        Action::Write { target, .. } => Some(&target.path),
        Action::Remove { entry } => Some(&entry.path),
        Action::Nothing => None,
    }
}

/// Rutas distintas que tocará la aplicación.
fn touched_paths(actions: &[&Action]) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = actions
        .iter()
        .filter_map(|a| action_path(a))
        .map(Path::to_path_buf)
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// Copia cada ruta al respaldo y anota cómo estaba.
fn backup_paths(paths: &[PathBuf], backup_dir: &Path) -> Result<Vec<BackupEntry>> {
    let files_dir = backup_dir.join("files");
    std::fs::create_dir_all(&files_dir).map_err(|e| Error::io(&files_dir, e))?;
    paths
        .iter()
        .enumerate()
        .map(|(index, path)| {
            let previous = if is_symlink(path) {
                let target = std::fs::read_link(path).map_err(|e| Error::io(path, e))?;
                Previous::Symlink { target }
            } else if path.is_file() {
                let copy = format!("{index:04}");
                std::fs::copy(path, files_dir.join(&copy)).map_err(|e| Error::io(path, e))?;
                Previous::File { copy }
            } else {
                Previous::Absent
            };
            Ok(BackupEntry {
                path: path.clone(),
                previous,
                after: String::new(),
            })
        })
        .collect()
}

/// Ejecuta todas las acciones que afectan a un mismo archivo.
fn execute_group(path: &Path, group: &[&Action]) -> Result<()> {
    // Un enlace o archivo de Reins que se sustituye por otra forma en la misma ruta (por
    // ejemplo, el enlace al archivo de instrucciones que pasa a ser un archivo combinado) se
    // quita siempre antes de escribir, sea cual sea el orden del plan.
    let (removals, rest): (Vec<&Action>, Vec<&Action>) = group.iter().partition(|a| {
        matches!(a, Action::Remove { entry } if matches!(entry.kind, TargetKind::File | TargetKind::Symlink))
    });
    for action in removals {
        execute_whole(path, action)?;
    }
    let group = rest.as_slice();
    let kind = match group.first() {
        Some(Action::Write { target, .. }) => target.desired.kind(),
        Some(Action::Remove { entry }) => entry.kind,
        _ => return Ok(()),
    };
    match kind {
        TargetKind::File | TargetKind::Symlink => {
            for action in group {
                execute_whole(path, action)?;
            }
            Ok(())
        }
        TargetKind::JsonEntry | TargetKind::JsonArrayItem => {
            let mut doc = load_json(path)?.unwrap_or_else(|| Json::Object(Map::new()));
            for action in group {
                match action {
                    Action::Write {
                        target,
                        replace_hash,
                        ..
                    } => match &target.desired {
                        Desired::Json(value) => json_set(&mut doc, &target.key, value.clone())?,
                        Desired::JsonItem(value) => {
                            let list_key = &target.key[..target.key.len().saturating_sub(1)];
                            json_array_upsert(
                                &mut doc,
                                list_key,
                                replace_hash.as_deref(),
                                value.clone(),
                            )?;
                        }
                        _ => {}
                    },
                    Action::Remove { entry } if entry.kind == TargetKind::JsonArrayItem => {
                        let list_key = &entry.key[..entry.key.len().saturating_sub(1)];
                        json_array_remove(&mut doc, list_key, &entry.hash);
                    }
                    Action::Remove { entry } => match &entry.previous {
                        Some(previous) => json_set(&mut doc, &entry.key, previous.clone())?,
                        None => json_remove(&mut doc, &entry.key),
                    },
                    Action::Nothing => {}
                }
            }
            let mut text = serde_json::to_string_pretty(&doc)
                .map_err(|e| Error::parse(path, e.to_string()))?;
            text.push('\n');
            write_atomic(path, text.as_bytes())
        }
        TargetKind::TomlEntry => {
            let mut doc = load_toml(path)?.unwrap_or_else(DocumentMut::new);
            for action in group {
                match action {
                    Action::Write { target, .. } => {
                        if let Desired::Toml(value) = &target.desired {
                            toml_set(&mut doc, &target.key, value)?;
                        }
                    }
                    Action::Remove { entry } => match &entry.previous {
                        Some(previous) => toml_set(&mut doc, &entry.key, previous)?,
                        None => toml_remove(&mut doc, &entry.key),
                    },
                    Action::Nothing => {}
                }
            }
            write_atomic(path, doc.to_string().as_bytes())
        }
        TargetKind::Block => {
            let text = read_optional(path)?.unwrap_or_default();
            let mut updated = text.clone();
            for action in group {
                match action {
                    Action::Write { target, .. } => {
                        if let Desired::Block(content) = &target.desired {
                            updated = block_set(&updated, content);
                        }
                    }
                    Action::Remove { .. } => updated = block_remove(&updated),
                    Action::Nothing => {}
                }
            }
            if updated.is_empty() {
                // El archivo solo contenía el bloque de Reins: se elimina en vez de dejarlo vacío.
                remove_if_exists(path)
            } else {
                write_atomic(path, updated.as_bytes())
            }
        }
    }
}

/// Acción sobre un archivo completo o un enlace.
fn execute_whole(path: &Path, action: &Action) -> Result<()> {
    match action {
        Action::Write { target, .. } => match &target.desired {
            Desired::File(content) => write_atomic(path, content.as_bytes()),
            Desired::Symlink(dest) => {
                remove_if_exists(path)?;
                create_symlink(dest, path)
            }
            _ => Ok(()),
        },
        Action::Remove { .. } => remove_if_exists(path),
        Action::Nothing => Ok(()),
    }
}

/// Actualiza el estado tras ejecutar una acción.
fn record(state: &mut State, action: &Action) {
    match action {
        Action::Write {
            target, previous, ..
        } => {
            state.entries.insert(
                target.id(),
                Entry {
                    provider: target.provider,
                    kind: target.desired.kind(),
                    path: target.path.clone(),
                    key: target.key.clone(),
                    hash: sha256_hex(target.desired.canonical().as_bytes()),
                    previous: previous.clone(),
                    label: target.label.clone(),
                },
            );
        }
        Action::Remove { entry } => {
            let id = crate::state::target_id(entry.kind, &entry.path, &entry.key);
            state.entries.remove(&id);
        }
        Action::Nothing => {}
    }
}

/// Restaura una ruta a su estado anterior.
fn restore(entry: &BackupEntry, backup_dir: &Path) -> Result<()> {
    match &entry.previous {
        Previous::Absent => remove_if_exists(&entry.path),
        Previous::File { copy } => {
            let source = backup_dir.join("files").join(copy);
            let bytes = std::fs::read(&source).map_err(|e| Error::io(&source, e))?;
            if is_symlink(&entry.path) {
                remove_if_exists(&entry.path)?;
            }
            write_atomic(&entry.path, &bytes)
        }
        Previous::Symlink { target } => {
            remove_if_exists(&entry.path)?;
            create_symlink(target, &entry.path)
        }
    }
}

/// Identificador de respaldo: milisegundos desde 1970, ordenable y único en la práctica.
fn new_backup_id(paths: &Paths) -> String {
    let mut millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or_default();
    // Si dos aplicaciones caen en el mismo milisegundo, se avanza hasta un nombre libre.
    loop {
        let id = millis.to_string();
        let dir = paths.backups_dir();
        if !dir.join(&id).exists() && !dir.join(format!("{id}.rolled-back")).exists() {
            return id;
        }
        millis += 1;
    }
}

/// Último respaldo que aún no se ha revertido.
fn latest_backup(paths: &Paths) -> Option<PathBuf> {
    let entries = std::fs::read_dir(paths.backups_dir()).ok()?;
    entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.parse::<u128>().ok().map(|n| (n, e.path()))
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, path)| path)
}

/// Escribe un valor serializable como JSON legible.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let mut text =
        serde_json::to_string_pretty(value).map_err(|e| Error::parse(path, e.to_string()))?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::{Provider, parse};
    use crate::merge::{Effective, merge};
    use crate::render::Target;

    fn sandbox() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        std::fs::create_dir_all(&paths.claude_dir).unwrap();
        std::fs::create_dir_all(&paths.codex_dir).unwrap();
        (dir, paths)
    }

    fn effective(text: &str) -> Effective {
        merge(None, Some(&parse(text, Path::new("capa")).unwrap()))
    }

    /// Calcula el plan con el estado guardado y lo aplica.
    fn run(paths: &Paths, effective: Effective, providers: &[Provider]) -> ApplyReport {
        let state = State::load(&paths.state_file()).unwrap();
        let plan =
            crate::plan::build(effective, providers.to_vec(), paths, &state, Vec::new()).unwrap();
        assert!(plan.can_apply(), "{:#?}", plan.ops);
        apply(plan, paths, state).unwrap()
    }

    #[test]
    fn a_file_with_only_the_reins_block_is_deleted_when_the_block_goes() {
        let (_dir, paths) = sandbox();
        let claude_md = paths.claude_dir.join("CLAUDE.md");
        run(
            &paths,
            effective("schema = 1\ninstructions = \"Regla\"\n"),
            &[Provider::Claude],
        );
        let text = std::fs::read_to_string(&claude_md).unwrap();
        assert!(text.contains("Regla"), "{text}");

        let report = run(&paths, effective("schema = 1\n"), &[Provider::Claude]);
        assert_eq!(report.applied, 1);
        assert!(!claude_md.exists(), "solo tenía el bloque de Reins");

        // Con texto propio, al quitar el bloque se conserva el resto.
        std::fs::write(&claude_md, "# Mío\n").unwrap();
        run(
            &paths,
            effective("schema = 1\ninstructions = \"Regla\"\n"),
            &[Provider::Claude],
        );
        run(&paths, effective("schema = 1\n"), &[Provider::Claude]);
        assert_eq!(std::fs::read_to_string(&claude_md).unwrap(), "# Mío\n");
    }

    #[test]
    fn removing_a_taken_over_toml_value_restores_the_previous_one() {
        let (_dir, paths) = sandbox();
        let config = paths.codex_dir.join("config.toml");
        std::fs::write(&config, "# del usuario\nmodel = \"viejo\"\n").unwrap();
        run(
            &paths,
            effective("schema = 1\n[orchestrator.codex]\nmodel = \"nuevo\"\n"),
            &[Provider::Codex],
        );
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("model = \"nuevo\"")
        );
        run(&paths, effective("schema = 1\n"), &[Provider::Codex]);
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            "# del usuario\nmodel = \"viejo\"\n"
        );
    }

    #[test]
    fn rollback_restores_a_previous_link_and_a_replaced_file() {
        let (dir, paths) = sandbox();
        let skill = |name: &str| {
            let path = dir.path().join(name);
            std::fs::create_dir_all(&path).unwrap();
            std::fs::write(
                path.join("SKILL.md"),
                "---\nname: pdf\ndescription: d\n---\n",
            )
            .unwrap();
            path
        };
        let (first, second) = (skill("v1"), skill("v2"));
        let layer = |path: &Path| {
            effective(&format!(
                "schema = 1\n[[skills]]\nname = \"pdf\"\npath = '{}'\n",
                path.display()
            ))
        };
        let link = paths.claude_dir.join("skills").join("pdf");
        run(&paths, layer(&first), &[Provider::Claude]);
        run(&paths, layer(&second), &[Provider::Claude]);
        assert_eq!(std::fs::read_link(&link).unwrap(), second);
        let report = rollback(&paths).unwrap();
        assert_eq!(report.restored, vec![link.clone()]);
        assert_eq!(
            std::fs::read_link(&link).unwrap(),
            first,
            "vuelve el enlace anterior"
        );

        // Archivo combinado de Reins sustituido por un enlace: se revierte al archivo.
        let a = dir.path().join("a.md");
        let b = dir.path().join("b.md");
        std::fs::write(&a, "# A\n").unwrap();
        std::fs::write(&b, "# B\n").unwrap();
        let two = merge(
            Some(
                &parse(
                    &format!("schema = 1\ninstructions_file = '{}'\n", a.display()),
                    Path::new("c"),
                )
                .unwrap(),
            ),
            Some(
                &parse(
                    &format!("schema = 1\ninstructions_file = '{}'\n", b.display()),
                    Path::new("p"),
                )
                .unwrap(),
            ),
        );
        let claude_md = paths.claude_dir.join("CLAUDE.md");
        run(&paths, two, &[Provider::Claude]);
        let combined = std::fs::read_to_string(&claude_md).unwrap();
        run(
            &paths,
            effective(&format!(
                "schema = 1\ninstructions_file = '{}'\n",
                a.display()
            )),
            &[Provider::Claude],
        );
        // En Windows no hay enlaces de archivo: un solo archivo base también se importa con `@`.
        assert_eq!(crate::fsutil::is_symlink(&claude_md), !cfg!(windows));
        rollback(&paths).unwrap();
        assert!(!crate::fsutil::is_symlink(&claude_md));
        assert_eq!(std::fs::read_to_string(&claude_md).unwrap(), combined);
    }

    #[test]
    fn rollback_refuses_without_backups_or_manifest() {
        let (_dir, paths) = sandbox();
        let err = rollback(&paths).unwrap_err();
        assert!(err.to_string().contains("no hay respaldos"), "{err}");
        std::fs::create_dir_all(paths.backups_dir().join("123")).unwrap();
        std::fs::create_dir_all(paths.backups_dir().join("no-numerico")).unwrap();
        let err = rollback(&paths).unwrap_err();
        assert!(err.to_string().contains("respaldo incompleto"), "{err}");
    }

    #[test]
    fn backup_ids_skip_taken_names() {
        let (_dir, paths) = sandbox();
        let now = || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_millis()
        };
        // Se ocupan los nombres de los próximos instantes (también los ya revertidos). Si el
        // identificador devuelto es posterior al reloj tras la llamada, tuvo que saltar
        // nombres ocupados; se reintenta por si el equipo va lento.
        let mut skipped = false;
        for _ in 0..20 {
            let start = now();
            for offset in 0..50u128 {
                let name = if offset % 2 == 0 {
                    (start + offset).to_string()
                } else {
                    format!("{}.rolled-back", start + offset)
                };
                std::fs::create_dir_all(paths.backups_dir().join(name)).unwrap();
            }
            let id: u128 = new_backup_id(&paths).parse().unwrap();
            let after = now();
            assert!(!paths.backups_dir().join(id.to_string()).exists());
            if id > after {
                skipped = true;
                break;
            }
        }
        assert!(skipped, "nunca coincidió con un nombre ocupado");
    }

    fn target(path: &Path, key: &[&str], desired: Desired) -> Target {
        Target {
            provider: Provider::Claude,
            path: path.to_path_buf(),
            key: key.iter().map(|k| k.to_string()).collect(),
            desired,
            takeover: false,
            label: "prueba".into(),
        }
    }

    fn write(target: Target) -> Action {
        Action::Write {
            target,
            previous: None,
            replace_hash: None,
        }
    }

    /// Las acciones vacías o con un contenido de otra clase no alteran el archivo del grupo.
    #[test]
    fn groups_ignore_empty_and_mismatched_actions() {
        let (dir, _paths) = sandbox();
        let json = dir.path().join("a.json");
        let group = [
            write(target(&json, &["k"], Desired::Json(serde_json::json!(1)))),
            write(target(&json, &["x"], Desired::File("no".into()))),
            Action::Nothing,
        ];
        execute_group(&json, &group.iter().collect::<Vec<_>>()).unwrap();
        assert_eq!(
            std::fs::read_to_string(&json).unwrap(),
            "{\n  \"k\": 1\n}\n"
        );

        let toml = dir.path().join("c.toml");
        let group = [
            write(target(&toml, &["k"], Desired::Toml(serde_json::json!("v")))),
            write(target(&toml, &["x"], Desired::Json(serde_json::json!(2)))),
            Action::Nothing,
        ];
        execute_group(&toml, &group.iter().collect::<Vec<_>>()).unwrap();
        assert_eq!(std::fs::read_to_string(&toml).unwrap(), "k = \"v\"\n");

        let md = dir.path().join("CLAUDE.md");
        let group = [
            write(target(&md, &[], Desired::Block("Regla".into()))),
            write(target(&md, &[], Desired::File("no".into()))),
            Action::Nothing,
        ];
        execute_group(&md, &group.iter().collect::<Vec<_>>()).unwrap();
        assert_eq!(
            crate::native::block_get(&std::fs::read_to_string(&md).unwrap()).as_deref(),
            Some("Regla")
        );

        // Un grupo sin acciones útiles, o un archivo con un contenido de otra clase, no hace nada.
        let other = dir.path().join("otro");
        execute_group(&other, &[&Action::Nothing]).unwrap();
        execute_whole(
            &other,
            &write(target(&other, &[], Desired::Json(serde_json::json!(1)))),
        )
        .unwrap();
        execute_whole(&other, &Action::Nothing).unwrap();
        assert!(!other.exists());
        let mut state = State::default();
        record(&mut state, &Action::Nothing);
        assert!(state.entries.is_empty());
        assert_eq!(action_path(&Action::Nothing), None);
    }

    #[test]
    fn json_and_toml_entries_are_written_and_then_removed_or_restored() {
        let (_dir, paths) = sandbox();
        let settings = paths.claude_dir.join("settings.json");
        std::fs::write(&settings, "{\"model\": \"viejo\", \"theme\": \"dark\"}").unwrap();
        let full = "schema = 1\n[orchestrator.claude]\nmodel = \"nuevo\"\n[orchestrator.codex]\nmodel = \"gpt\"\n[[hooks]]\nname = \"fmt\"\nevent = \"Stop\"\ncommand = \"echo\"\n[[mcp]]\nname = \"docs\"\ntype = \"http\"\nurl = \"https://d.example/mcp\"\n";
        run(&paths, effective(full), &Provider::ALL);
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(doc["model"], "nuevo");
        assert_eq!(doc["hooks"]["Stop"][0]["hooks"][0]["command"], "echo");
        let claude_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        assert_eq!(claude_json["mcpServers"]["docs"]["type"], "http");
        let config = paths.codex_dir.join("config.toml");
        assert!(
            std::fs::read_to_string(&config)
                .unwrap()
                .contains("model = \"gpt\"")
        );

        // Ya no se declara nada: vuelve el valor anterior y lo demás desaparece.
        run(&paths, effective("schema = 1\n"), &Provider::ALL);
        let doc: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
        assert_eq!(doc["model"], "viejo");
        assert_eq!(doc["theme"], "dark");
        // La lista del evento se elimina, y con ella el objeto `hooks` que quedaba vacío.
        assert!(doc.get("hooks").is_none(), "{doc}");
        let claude_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&paths.claude_json).unwrap()).unwrap();
        assert!(
            claude_json["mcpServers"].get("docs").is_none(),
            "{claude_json}"
        );
        assert!(!std::fs::read_to_string(&config).unwrap().contains("model"));
    }

    #[test]
    fn rollback_removes_created_files_and_restores_replaced_ones() {
        let (_dir, paths) = sandbox();
        let settings = paths.claude_dir.join("settings.json");
        let original = "{\"model\": \"viejo\"}";
        std::fs::write(&settings, original).unwrap();
        run(
            &paths,
            effective(
                "schema = 1\n[orchestrator.claude]\nmodel = \"nuevo\"\n[[agents]]\nname = \"a\"\ndescription = \"d\"\ninstructions = \"i\"\n",
            ),
            &[Provider::Claude],
        );
        let agent = paths.claude_dir.join("agents/a.md");
        assert!(agent.is_file());
        let report = rollback(&paths).unwrap();
        assert_eq!(report.restored.len(), 2);
        assert!(!agent.exists(), "lo creado se quita");
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), original);
        assert!(State::load(&paths.state_file()).unwrap().entries.is_empty());
    }

    #[test]
    fn apply_and_rollback_refusals() {
        let (_dir, paths) = sandbox();
        let agent_text =
            "schema = 1\n[[agents]]\nname = \"a\"\ndescription = \"d\"\ninstructions = \"i\"\n";
        // Un archivo ajeno en el destino: conflicto, no se aplica.
        let agent = paths.claude_dir.join("agents/a.md");
        std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
        std::fs::write(&agent, "ajeno").unwrap();
        let plan = crate::plan::build(
            effective(agent_text),
            vec![Provider::Claude],
            &paths,
            &State::default(),
            Vec::new(),
        )
        .unwrap();
        let err = apply(plan, &paths, State::default()).unwrap_err();
        assert!(err.to_string().contains("conflictos"), "{err}");
        assert_eq!(std::fs::read_to_string(&agent).unwrap(), "ajeno");
        std::fs::remove_file(&agent).unwrap();

        // Nada que cambiar: sin respaldo.
        let report = run(&paths, effective("schema = 1\n"), &[Provider::Claude]);
        assert_eq!((report.backup, report.applied), (None, 0));

        // Sin respaldo (garantía desactivada): no se puede deshacer.
        let plan = crate::plan::build(
            effective(agent_text),
            vec![Provider::Claude],
            &paths,
            &State::default(),
            Vec::new(),
        )
        .unwrap();
        apply_with_backup(plan, &paths, State::default(), false).unwrap();
        let err = rollback(&paths).unwrap_err();
        assert!(err.to_string().contains("sin respaldo"), "{err}");

        // Con respaldo, pero el archivo cambió después: tampoco.
        run(
            &paths,
            effective(
                "schema = 1\n[[agents]]\nname = \"a\"\ndescription = \"otra\"\ninstructions = \"i\"\n",
            ),
            &[Provider::Claude],
        );
        std::fs::write(&agent, "editado a mano").unwrap();
        let err = rollback(&paths).unwrap_err();
        assert!(err.to_string().contains("cambiaron después"), "{err}");
    }

    #[test]
    fn plans_without_real_actions_write_nothing() {
        let (_dir, paths) = sandbox();
        let op = crate::plan::Op {
            id: "x".into(),
            provider: Provider::Claude,
            label: "vacía".into(),
            path: paths.claude_dir.join("x"),
            op: OpKind::Create,
            reason: None,
            preview: None,
            cause: None,
            current_sha256: None,
            action: Action::Nothing,
            claim: None,
        };
        let plan = Plan {
            providers: vec![Provider::Claude],
            effective: Effective::default(),
            findings: Vec::new(),
            ops: vec![op],
        };
        let report = apply(plan, &paths, State::default()).unwrap();
        assert_eq!(report.applied, 1);
        assert!(!paths.claude_dir.join("x").exists());
        // El respaldo queda registrado aunque no haya rutas que copiar.
        let manifest = paths
            .backups_dir()
            .join(report.backup.unwrap())
            .join("manifest.json");
        assert!(manifest.is_file());
    }
}
