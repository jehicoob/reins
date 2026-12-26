//! Plan de cambios: compara lo deseado con el disco y con `state.json`.
//!
//! Las reglas de decisión están en `docs/spec/04-validacion.md`. El plan nunca escribe;
//! `apply` lo vuelve a calcular y ejecuta sus acciones.

use crate::i18n::pick;
use crate::tr;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value as Json;

use crate::error::Result;
use crate::fsutil::{is_symlink, link_text, read_optional, sha256_hex};
use crate::layer::Provider;
use crate::merge::Effective;
use crate::native::{block_get, json_array, json_get, load_json, load_toml, toml_get};
use crate::paths::Paths;
use crate::render::{Desired, Target, render};
use crate::state::{Entry, State, TargetKind};
use crate::validate::{Finding, Level};

/// Tipo de operación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum OpKind {
    /// El destino no existe y se creará.
    Create,
    /// El destino cambia.
    Update,
    /// Ya tiene el contenido esperado.
    Unchanged,
    /// Reins lo instaló y ya no está declarado.
    Remove,
    /// No se puede tocar sin pisar algo ajeno.
    Conflict,
}

/// Por qué Reins no puede tocar un destino (`docs/spec/24-resolucion-de-problemas.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictCause {
    /// Es de Reins, pero alguien lo cambió fuera.
    Changed,
    /// Ya no se declara, pero cambió fuera y por eso no se elimina.
    RemovalChanged,
    /// Ya existía y Reins nunca lo gestionó.
    Unmanaged,
    /// Hay algo de otra forma (un enlace donde va un archivo, o al revés): puede ser de otro
    /// gestor y Reins nunca lo sustituye.
    OtherManager,
}

/// Acción interna que ejecutará `apply`.
#[derive(Debug, Clone)]
pub(crate) enum Action {
    /// Escribir el destino; `previous` es el valor a restaurar si algún día se quita y
    /// `replace_hash` identifica el elemento de lista que se reemplaza.
    Write {
        target: Target,
        previous: Option<Json>,
        replace_hash: Option<String>,
    },
    /// Quitar una entrada que posee Reins.
    Remove { entry: Entry },
    /// Nada que hacer.
    Nothing,
}

/// Operación del plan.
#[derive(Debug, Clone, Serialize)]
pub struct Op {
    /// Identificador del destino.
    pub id: String,
    /// Provider.
    pub provider: Provider,
    /// Descripción legible.
    pub label: String,
    /// Archivo afectado.
    pub path: PathBuf,
    /// Operación.
    pub op: OpKind,
    /// Motivo, cuando la operación no es evidente.
    pub reason: Option<String>,
    /// Contenido que escribe Reins, para revisarlo antes de aplicar o compararlo con el disco.
    pub preview: Option<String>,
    /// Motivo tipado de un conflicto.
    pub cause: Option<ConflictCause>,
    /// Huella de lo que hay en el disco, en un conflicto que se puede resolver sustituyéndolo:
    /// quien lo resuelve devuelve la del contenido que comparó.
    pub current_sha256: Option<String>,
    #[serde(skip)]
    pub(crate) action: Action,
    /// Registro con el que Reins tomaría el control de un destino que no gestiona.
    #[serde(skip)]
    pub(crate) claim: Option<Entry>,
}

/// Plan completo.
#[derive(Debug, Clone, Serialize)]
pub struct Plan {
    /// Providers de destino.
    pub providers: Vec<Provider>,
    /// Configuración efectiva usada.
    pub effective: Effective,
    /// Hallazgos de validación.
    pub findings: Vec<Finding>,
    /// Operaciones.
    pub ops: Vec<Op>,
}

impl Plan {
    /// `true` si no hay conflictos ni errores.
    pub fn can_apply(&self) -> bool {
        !self.ops.iter().any(|o| o.op == OpKind::Conflict)
            && !self.findings.iter().any(|f| f.level == Level::Error)
    }

    /// Número de operaciones que modifican algo.
    pub fn changes(&self) -> usize {
        self.ops
            .iter()
            .filter(|o| matches!(o.op, OpKind::Create | OpKind::Update | OpKind::Remove))
            .count()
    }
}

/// Estado actual de un destino en disco.
pub(crate) enum Current {
    /// No existe.
    Absent,
    /// Existe con una forma incompatible (por ejemplo, un enlace donde va un archivo).
    Foreign(String),
    /// Existe; su representación canónica y, si es JSON/TOML, su valor.
    Value(String, Option<Json>),
}

/// Calcula el plan para la configuración efectiva.
///
/// `findings` son los hallazgos previos (validación del sistema); se añaden los del render.
///
/// # Errors
/// Devuelve error si un archivo nativo existe pero no se puede interpretar.
pub fn build(
    effective: Effective,
    providers: Vec<Provider>,
    paths: &Paths,
    state: &State,
    mut findings: Vec<Finding>,
) -> Result<Plan> {
    let (targets, render_findings) = render(&effective, &providers, paths);
    findings.extend(render_findings);

    let mut wanted = std::collections::BTreeSet::new();
    for target in &targets {
        wanted.insert(target.id());
    }
    // Enlaces y archivos de Reins, intactos, que ya no se declaran: si un destino nuevo ocupa
    // su ruta con otra forma (enlace ↔ archivo), lo sustituye en vez de chocar con él.
    let replaceable: std::collections::BTreeSet<PathBuf> = state
        .entries
        .iter()
        .filter(|(id, e)| !wanted.contains(*id) && intact_whole(e))
        .map(|(_, e)| e.path.clone())
        .collect();
    let mut ops = Vec::new();
    for target in targets {
        let id = target.id();
        let replaces = replaceable.contains(&target.path);
        ops.push(plan_target(target, id, state, replaces)?);
    }
    for (id, entry) in &state.entries {
        if !wanted.contains(id) {
            ops.push(plan_removal(id, entry)?);
        }
    }
    ops.sort_by_key(|o| (o.op != OpKind::Conflict, o.provider, o.label.clone()));
    Ok(Plan {
        providers,
        effective,
        findings,
        ops,
    })
}

/// `true` si la entrada es un enlace (o junction) o un archivo completo de Reins y sigue
/// como lo dejó.
fn intact_whole(entry: &Entry) -> bool {
    let current = match entry.kind {
        TargetKind::Symlink => std::fs::read_link(&entry.path).ok().map(|t| link_text(&t)),
        TargetKind::File if !is_symlink(&entry.path) => std::fs::read_to_string(&entry.path).ok(),
        _ => None,
    };
    current.is_some_and(|c| sha256_hex(c.as_bytes()) == entry.hash)
}

/// Motivo de sustituir por otra forma un enlace o archivo registrado como propio. Dice adónde
/// apuntaba el enlace, para que la vista previa muestre qué se deja de usar: también puede ser
/// un enlace adoptado de otra herramienta (spec 21).
fn replaced_reason(path: &Path) -> String {
    if !is_symlink(path) {
        return pick(
            "sustituye el archivo registrado como propio",
            "replaces the file registered as its own",
        )
        .to_string();
    }
    match std::fs::read_link(path) {
        Ok(dest) => tr!(
            "sustituye el enlace registrado como propio (→ {})",
            "replaces the link registered as its own (→ {})",
            dest.display()
        ),
        Err(_) => pick(
            "sustituye el enlace registrado como propio",
            "replaces the link registered as its own",
        )
        .to_string(),
    }
}

/// Decide la operación para un destino deseado. `replaces_link` indica que en su ruta hay un
/// enlace de Reins que ya no se declara y que este destino sustituye.
fn plan_target(target: Target, id: String, state: &State, replaces_link: bool) -> Result<Op> {
    let desired = target.desired.canonical();
    let owned = state.entries.get(&id);
    let current = read_current(
        target.desired.kind(),
        &target.path,
        &target.key,
        owned,
        Some(&desired),
    )?;

    let mut cause = None;
    let mut current_sha256 = None;
    let mut claim = None;
    let (op, reason, previous) = match current {
        Current::Foreign(_) if replaces_link => {
            (OpKind::Update, Some(replaced_reason(&target.path)), None)
        }
        Current::Foreign(why) => {
            cause = Some(ConflictCause::OtherManager);
            (OpKind::Conflict, Some(why), None)
        }
        Current::Absent => (OpKind::Create, None, owned.and_then(|e| e.previous.clone())),
        Current::Value(value, _) if value == desired => {
            let reason = owned.is_none().then(|| {
                pick(
                    "ya existe con el mismo contenido; no se toma como propio",
                    "it already exists with the same content; it is not taken as its own",
                )
                .to_string()
            });
            (OpKind::Unchanged, reason, None)
        }
        Current::Value(value, parsed) => match owned {
            Some(entry) if entry.hash == sha256_hex(value.as_bytes()) => {
                (OpKind::Update, None, entry.previous.clone())
            }
            Some(_) => {
                cause = Some(ConflictCause::Changed);
                current_sha256 = Some(sha256_hex(value.as_bytes()));
                (
                    OpKind::Conflict,
                    Some(
                        pick(
                            "modificado fuera de Reins (deriva)",
                            "changed outside Reins (drift)",
                        )
                        .to_string(),
                    ),
                    None,
                )
            }
            None if target.takeover => (
                OpKind::Update,
                Some(
                    pick(
                        "reemplaza un valor existente; se guarda para restaurarlo",
                        "replaces an existing value; it is saved to restore it later",
                    )
                    .to_string(),
                ),
                parsed,
            ),
            None => {
                let hash = sha256_hex(value.as_bytes());
                cause = Some(ConflictCause::Unmanaged);
                current_sha256 = Some(hash.clone());
                // Un enlace es de otro gestor: Reins nunca lo sustituye. Lo demás se puede tomar,
                // guardando el valor ajeno para restaurarlo si la pieza se quita algún día.
                claim = (target.desired.kind() != TargetKind::Symlink).then(|| Entry {
                    provider: target.provider,
                    kind: target.desired.kind(),
                    path: target.path.clone(),
                    key: target.key.clone(),
                    hash,
                    previous: parsed,
                    label: target.label.clone(),
                });
                (
                    OpKind::Conflict,
                    Some(
                        pick(
                            "ya existe y no lo gestiona Reins",
                            "it already exists and Reins does not manage it",
                        )
                        .to_string(),
                    ),
                    None,
                )
            }
        },
    };

    let action = match op {
        OpKind::Create | OpKind::Update => Action::Write {
            target: target.clone(),
            previous,
            replace_hash: owned.map(|e| e.hash.clone()),
        },
        _ => Action::Nothing,
    };
    Ok(Op {
        id,
        provider: target.provider,
        preview: (op != OpKind::Unchanged).then(|| preview(&target.desired)),
        label: target.label,
        path: target.path,
        op,
        reason,
        cause,
        current_sha256,
        action,
        claim,
    })
}

/// Decide qué hacer con una entrada que Reins posee y que ya no se declara.
fn plan_removal(id: &str, entry: &Entry) -> Result<Op> {
    let current = read_current(entry.kind, &entry.path, &entry.key, Some(entry), None)?;
    let current_sha256 = match &current {
        Current::Value(value, _) => Some(sha256_hex(value.as_bytes())),
        _ => None,
    };
    let (op, reason, action) = match current {
        Current::Absent => (
            OpKind::Remove,
            Some(
                pick(
                    "ya no existe; se deja de registrar",
                    "it no longer exists; it stops being registered",
                )
                .to_string(),
            ),
            Action::Remove {
                entry: entry.clone(),
            },
        ),
        Current::Value(value, _) if sha256_hex(value.as_bytes()) == entry.hash => {
            let reason = entry.previous.as_ref().map(|p| {
                tr!(
                    "se restaura el valor anterior: {p}",
                    "the previous value is restored: {p}"
                )
            });
            (
                OpKind::Remove,
                reason,
                Action::Remove {
                    entry: entry.clone(),
                },
            )
        }
        Current::Value(..) | Current::Foreign(_) => (
            OpKind::Conflict,
            Some(
                pick(
                    "modificado fuera de Reins; no se elimina",
                    "changed outside Reins; it is not removed",
                )
                .to_string(),
            ),
            Action::Nothing,
        ),
    };
    Ok(Op {
        id: id.to_string(),
        provider: entry.provider,
        label: entry.label.clone(),
        path: entry.path.clone(),
        op,
        reason,
        preview: None,
        cause: (op == OpKind::Conflict).then_some(ConflictCause::RemovalChanged),
        current_sha256: current_sha256.filter(|_| op == OpKind::Conflict),
        action,
        claim: None,
    })
}

/// Lee el estado actual de un destino.
///
/// Para un elemento de lista, `owned` permite encontrar el elemento que escribió Reins (por
/// su huella) y `desired` reconocer uno idéntico que ya existiera.
pub(crate) fn read_current(
    kind: TargetKind,
    path: &Path,
    key: &[String],
    owned: Option<&Entry>,
    desired: Option<&str>,
) -> Result<Current> {
    match kind {
        TargetKind::File => {
            if is_symlink(path) {
                return Ok(Current::Foreign(
                    pick(
                        "es un enlace simbólico; pertenece a otro gestor",
                        "it is a symbolic link; it belongs to another manager",
                    )
                    .into(),
                ));
            }
            Ok(match read_optional(path)? {
                Some(text) => Current::Value(text, None),
                None => Current::Absent,
            })
        }
        TargetKind::Symlink => {
            if is_symlink(path) {
                let target =
                    std::fs::read_link(path).map_err(|e| crate::error::Error::io(path, e))?;
                Ok(Current::Value(link_text(&target), None))
            } else if path.exists() {
                Ok(Current::Foreign(
                    pick(
                        "existe y no es un enlace simbólico",
                        "it exists and is not a symbolic link",
                    )
                    .into(),
                ))
            } else {
                Ok(Current::Absent)
            }
        }
        TargetKind::Block => {
            if is_symlink(path) {
                return Ok(Current::Foreign(
                    pick("es un enlace simbólico; el archivo de instrucciones pertenece a otro gestor", "it is a symbolic link; the instructions file belongs to another manager")
                        .into(),
                ));
            }
            Ok(match read_optional(path)?.as_deref().and_then(block_get) {
                Some(content) => Current::Value(content, None),
                None => Current::Absent,
            })
        }
        TargetKind::JsonEntry => Ok(match load_json(path)? {
            Some(doc) => match json_get(&doc, key) {
                Some(value) => Current::Value(value.to_string(), Some(value.clone())),
                None => Current::Absent,
            },
            None => Current::Absent,
        }),
        TargetKind::JsonArrayItem => {
            let list_key = &key[..key.len().saturating_sub(1)];
            let Some(doc) = load_json(path)? else {
                return Ok(Current::Absent);
            };
            let Some(items) = json_array(&doc, list_key) else {
                return Ok(Current::Absent);
            };
            let found = items.iter().map(|item| item.to_string()).find(|text| {
                owned.is_some_and(|e| sha256_hex(text.as_bytes()) == e.hash)
                    || desired == Some(text.as_str())
            });
            Ok(match found {
                Some(text) => Current::Value(text, None),
                None => Current::Absent,
            })
        }
        TargetKind::TomlEntry => Ok(match load_toml(path)? {
            Some(doc) => match toml_get(&doc, key) {
                Some(value) => Current::Value(value.to_string(), Some(value)),
                None => Current::Absent,
            },
            None => Current::Absent,
        }),
    }
}

/// Texto para revisar un cambio antes de aplicarlo.
fn preview(desired: &Desired) -> String {
    match desired {
        Desired::File(text) | Desired::Block(text) => text.clone(),
        Desired::Symlink(path) => format!("→ {}", path.display()),
        Desired::Json(value) | Desired::Toml(value) | Desired::JsonItem(value) => {
            serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::parse;
    use crate::merge::merge;

    fn effective(text: &str) -> Effective {
        merge(None, Some(&parse(text, Path::new("capa")).unwrap()))
    }

    fn build_plan(paths: &Paths, text: &str) -> Plan {
        let state = State::load(&paths.state_file()).unwrap();
        build(
            effective(text),
            vec![Provider::Claude],
            paths,
            &state,
            Vec::new(),
        )
        .unwrap()
    }

    #[test]
    fn identical_foreign_value_is_left_unowned() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        std::fs::create_dir_all(&paths.claude_dir).unwrap();
        std::fs::write(
            paths.claude_dir.join("settings.json"),
            "{\"model\": \"opus\"}",
        )
        .unwrap();
        let plan = build_plan(
            &paths,
            "schema = 1\n[orchestrator.claude]\nmodel = \"opus\"\n",
        );
        assert_eq!(plan.ops[0].op, OpKind::Unchanged);
        assert!(
            plan.ops[0]
                .reason
                .as_deref()
                .unwrap()
                .contains("no se toma como propio")
        );
        assert_eq!(plan.changes(), 0);
    }

    #[test]
    fn removals_of_vanished_and_modified_entries() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        std::fs::create_dir_all(&paths.claude_dir).unwrap();
        let text = "schema = 1\n[[agents]]\nname = \"a\"\ndescription = \"d\"\ninstructions = \"i\"\n[[agents]]\nname = \"b\"\ndescription = \"d\"\ninstructions = \"i\"\n";
        let plan = build_plan(&paths, text);
        let state = State::load(&paths.state_file()).unwrap();
        crate::apply::apply(plan, &paths, state).unwrap();

        // Uno desaparece a mano y el otro se edita; ninguno se declara ya.
        std::fs::remove_file(paths.claude_dir.join("agents/a.md")).unwrap();
        std::fs::write(paths.claude_dir.join("agents/b.md"), "editado").unwrap();
        let plan = build_plan(&paths, "schema = 1\n");
        let op = |label: &str| plan.ops.iter().find(|o| o.label == label).unwrap();
        let gone = op("subagente a");
        assert_eq!(gone.op, OpKind::Remove);
        assert!(gone.reason.as_deref().unwrap().contains("ya no existe"));
        let edited = op("subagente b");
        assert_eq!(edited.op, OpKind::Conflict);
        assert!(edited.reason.as_deref().unwrap().contains("no se elimina"));
        assert!(!plan.can_apply());
        assert_eq!(plan.ops[0].op, OpKind::Conflict, "los conflictos primero");
    }

    #[test]
    fn previews_show_each_kind_of_content() {
        assert_eq!(preview(&Desired::Symlink("/x".into())), "→ /x");
        assert_eq!(preview(&Desired::Block("b".into())), "b");
        assert_eq!(
            preview(&Desired::Json(serde_json::json!({"a": 1}))),
            "{\n  \"a\": 1\n}"
        );
    }
}
