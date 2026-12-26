//! Despachador único de operaciones (spec 21, «`reins rpc`»).
//!
//! Cada operación que la interfaz puede pedir a un entorno tiene aquí un nombre y unos
//! argumentos JSON: **los mismos** que los comandos de Tauri de la aplicación (nombres en
//! `snake_case`; claves de argumentos en `camelCase`, como las envía `app/src/api.ts`). Lo
//! usan dos fachadas, de modo que no hay dos implementaciones:
//!
//! - Los comandos de Tauri del entorno `local` llaman a [`dispatch`] dentro del proceso.
//! - El subcomando `reins rpc` (puente WSL) lee una petición de la entrada estándar, llama a
//!   [`dispatch`] y escribe la respuesta (ver [`serve`]).
//!
//! # Comandos de la ventana
//!
//! Los que solo tienen sentido en la ventana que los pide no están en el despachador; si
//! llegan, [`dispatch`] responde con un error claro. Son los de [`WINDOW_COMMANDS`]:
//!
//! - `reveal_path`: muestra una ruta en el explorador de archivos de la ventana.
//! - `open_terminal`: abre una terminal del sistema de la ventana.
//! - `open_docs`: abre documentación oficial en el navegador de la ventana.
//! - `image_from_path`: lee una imagen elegida con el diálogo de la ventana (a otro entorno
//!   se le pasa el contenido, no la ruta).
//! - `cancel_agent`: cancela la tarea de la propia ventana (en `reins rpc` se cancela
//!   cerrando la entrada estándar).
//! - `cli_status`, `install_cli`, `uninstall_cli`: el comando de terminal `reins` que trae la
//!   propia aplicación (spec 22); en una distribución WSL el CLI ya está instalado.
//!
//! Los diálogos de archivo tampoco están: los abre la interfaz con su complemento, sin pasar
//! por un comando propio.
//!
//! # Argumentos
//!
//! Los argumentos llegan como un objeto JSON. Cada clave se lee y se valida por separado
//! (con `serde`, hacia el tipo del núcleo) para que todo error nombre la clave: falta un
//! argumento obligatorio, sobra una clave desconocida o un valor no tiene el tipo esperado.
//! Un argumento opcional ausente o `null` equivale a `None`, como en Tauri. Nada se ejecuta
//! hasta que todos los argumentos son válidos.

use crate::i18n::pick;
use crate::tr;
use std::io::{BufReader, ErrorKind, Read, Write};
use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use crate::agent::Cancel;
use crate::layer::{Layer, Origin, SecurityPolicy};
use crate::library::{OnConflict, Scope};
use crate::updates::Mode;
use crate::{
    Error, Paths, Result, adopt, browse, bundle, canvas, catalog, compose, corporate, env, history,
    library, migrate, overlap, piece, profile, render, resolve, settings, subagent,
};

/// Comandos propios de la ventana: no están en el despachador (ver la documentación del
/// módulo).
pub const WINDOW_COMMANDS: &[&str] = &[
    "reveal_path",
    "open_terminal",
    "open_docs",
    "image_from_path",
    "cancel_agent",
    "cli_status",
    "install_cli",
    "uninstall_cli",
];

/// Comandos que implementa [`dispatch`], en el orden de la documentación del módulo.
pub const COMMANDS: &[&str] = &[
    "get_status",
    "get_plan",
    "apply_plan",
    "take_over_drift",
    "claim_unmanaged",
    "forget_managed",
    "compare_target",
    "get_problems",
    "check_problems",
    "set_instructions_file",
    "rollback_last",
    "list_profiles",
    "get_profile",
    "save_profile",
    "save_profile_text",
    "save_assistant_changes",
    "create_policy",
    "validate_layer",
    "create_profile",
    "delete_profile",
    "activate_profile",
    "export_profile",
    "import_bundle",
    "inspect_bundle",
    "policy_history",
    "policy_diff",
    "restore_policy",
    "export_policy_version",
    "get_policy",
    "export_policy",
    "browse_tree",
    "browse_preview",
    "skill_location",
    "quarantine_location",
    "convert_native_agent",
    "suggested_models",
    "mcp_preview",
    "library_index",
    "import_skills",
    "approve_quarantined",
    "reject_quarantined",
    "review_quarantined",
    "propose_cleanup",
    "accept_cleanup",
    "discard_cleanup",
    "remove_skill",
    "outdated_skills",
    "update_skill",
    "explain_update",
    "reviewer_choice",
    "get_security",
    "set_security",
    "get_language",
    "set_language",
    "propose_profile",
    "chat_profile",
    "assistant_evidence",
    "verify_provider",
    "verify_delegation",
    "native_defaults",
    "instructions_preview",
    "get_canvas",
    "save_canvas",
    "clear_canvas",
    "analyze_proposal",
    "hook_script",
    "parse_layer",
    "list_corporates",
    "activate_corporate",
    "create_corporate",
    "delete_corporate",
    "edit_composition",
    "piece_overlap",
    "copy_to_corporate_catalog",
    "remove_from_profile",
    "read_piece",
    "piece_fields",
    "patch_piece_text",
    "set_piece_body",
    "save_piece",
    "catalog_index",
    "env_status",
    "env_set",
    "env_unset",
    "env_use_file",
    "discover",
    "adopt_config",
];

/// Comandos que escriben en el catálogo o en las composiciones: la aplicación los serializa
/// con su cerrojo para que dos guardados simultáneos no se intercalen. Los de la biblioteca no
/// están: descargan y revisan durante minutos, y su índice tiene su propio cerrojo.
const CATALOG_WRITES: &[&str] = &[
    "save_assistant_changes",
    "edit_composition",
    "copy_to_corporate_catalog",
    "remove_from_profile",
    "set_instructions_file",
    "save_piece",
];

/// Comandos que lanzan un agente o una descarga y respetan la señal de cancelación.
const CANCELLABLE: &[&str] = &[
    "import_bundle",
    "import_skills",
    "update_skill",
    "explain_update",
    "review_quarantined",
    "propose_cleanup",
    "propose_profile",
    "chat_profile",
    "verify_provider",
    "verify_delegation",
];

/// `true` si `command` escribe en el catálogo o en las composiciones y debe ejecutarse sin
/// otra escritura del catálogo a la vez.
pub fn writes_catalog(command: &str) -> bool {
    CATALOG_WRITES.contains(&command)
}

/// `true` si `command` es una tarea cancelable (agentes, descargas).
///
/// [`dispatch`] no reinicia la señal: lo hace quien la comparte entre tareas (la aplicación,
/// antes de cada tarea nueva). En `reins rpc` cada proceso tiene su propia señal y reiniciarla
/// perdería un cierre de la entrada estándar ocurrido antes de empezar.
pub fn is_cancellable(command: &str) -> bool {
    CANCELLABLE.contains(&command)
}

/// Ejecuta la operación `command` con sus argumentos `args` (un objeto JSON, o `null` si no
/// tiene) y devuelve su resultado como JSON, el mismo que devolvería el comando de Tauri.
///
/// `cancel` es la señal que consultan las tareas con agentes; no se reinicia aquí (ver
/// [`is_cancellable`]).
///
/// # Errors
/// Se niega si el comando es desconocido o propio de la ventana, si un argumento falta, sobra
/// o no es válido (el mensaje nombra la clave) y devuelve el error del núcleo si la operación
/// falla.
pub fn dispatch(paths: &Paths, cancel: &Cancel, command: &str, args: Value) -> Result<Value> {
    if WINDOW_COMMANDS.contains(&command) {
        return Err(Error::Refused(tr!(
            "`{command}` es un comando de la ventana: lo resuelve la aplicación y no está \
             disponible en este entorno",
            "`{command}` is a window command: the application handles it and it is not \
             available in this environment"
        )));
    }
    if !COMMANDS.contains(&command) {
        return Err(Error::Refused(tr!(
            "comando desconocido: `{command}`",
            "unknown command: `{command}`"
        )));
    }
    let mut a = Args::new(command, args)?;
    match command {
        // -------------------------------------------------------------- estado y aplicación
        "get_status" => a.run(|| crate::status(paths)),
        "get_plan" => a.run(|| crate::plan(paths)),
        "apply_plan" => a.run(|| crate::apply(paths)),
        "take_over_drift" => {
            let id: String = a.req("id")?;
            let expected: String = a.req("expectedSha256")?;
            a.run(|| crate::take_over(paths, &id, &expected))
        }
        "claim_unmanaged" => {
            let id: String = a.req("id")?;
            let expected: String = a.req("expectedSha256")?;
            a.run(|| crate::claim_unmanaged(paths, &id, &expected))
        }
        "forget_managed" => {
            let id: String = a.req("id")?;
            a.run(|| crate::forget_managed(paths, &id))
        }
        "compare_target" => {
            let id: String = a.req("id")?;
            a.run(|| crate::compare_target(paths, &id))
        }
        "get_problems" => {
            let target: Option<String> = a.opt("target")?;
            let probes: Option<Vec<crate::verify::Report>> = a.opt("probes")?;
            a.run(|| crate::problems(paths, target.as_deref(), &probes.unwrap_or_default()))
        }
        "check_problems" => {
            let target: Option<String> = a.opt("target")?;
            let ids: Vec<String> = a.req("ids")?;
            a.run(|| crate::check_problems(paths, target.as_deref(), &ids))
        }
        "set_instructions_file" => {
            let id: String = a.req("id")?;
            let file: Option<PathBuf> = a.opt("file")?;
            a.run(|| crate::set_instructions_file(paths, &id, file.as_deref()))
        }
        "rollback_last" => a.run(|| crate::rollback(paths)),

        // -------------------------------------------------------------- perfiles
        "list_profiles" => a.run(|| profile::list(paths)),
        "get_profile" => {
            let id: String = a.req("id")?;
            a.run(|| get_profile(paths, id))
        }
        "save_profile" => {
            let id: String = a.req("id")?;
            let layer: Layer = a.req("layer")?;
            a.run(|| {
                if is_policy(&id) {
                    profile::save_policy(paths, &layer)
                } else {
                    profile::save(paths, &id, &layer)
                }
            })
        }
        "save_profile_text" => {
            let id: String = a.req("id")?;
            let text: String = a.req("text")?;
            a.run(|| {
                if is_policy(&id) {
                    // Se guarda el texto tal cual para conservar los comentarios.
                    profile::save_policy_text(paths, &text)
                } else {
                    profile::save_text(paths, &id, &text)
                }
            })
        }
        "save_assistant_changes" => {
            let id: String = a.req("id")?;
            let files: Vec<crate::actions::FileProposal> = a.req("files")?;
            let actions: Vec<crate::actions::ProposedAction> = a.req("actions")?;
            a.run(|| crate::actions::save(paths, &id, &files, &actions))
        }
        "create_policy" => {
            let name: String = a.req("name")?;
            a.run(|| create_policy(paths, &name))
        }
        "validate_layer" => {
            let text: String = a.req("text")?;
            a.run(|| Ok(crate::validate_layer_text(paths, &text, Origin::Personal)))
        }
        "create_profile" => {
            let name: String = a.req("name")?;
            let copy_of: Option<String> = a.opt("copyOf")?;
            a.run(|| profile::create(paths, &name, copy_of.as_deref()))
        }
        "delete_profile" => {
            let id: String = a.req("id")?;
            a.run(|| profile::delete(paths, &id))
        }
        "activate_profile" => {
            let id: Option<String> = a.opt("id")?;
            a.run(|| profile::activate(paths, id.as_deref()))
        }
        "export_profile" => {
            let id: String = a.req("id")?;
            let file: PathBuf = a.req("file")?;
            a.run(|| bundle::export(paths, Some(&id), &file))
        }
        "import_bundle" => {
            let file: PathBuf = a.req("file")?;
            let allow_downgrade: bool = a.req("allowDowngrade")?;
            a.run(|| crate::import_bundle(paths, &file, allow_downgrade, cancel))
        }
        "inspect_bundle" => {
            let file: PathBuf = a.req("file")?;
            a.run(|| bundle::inspect(paths, &file))
        }

        // -------------------------------------------------------------- historial y política
        "policy_history" => a.run(|| history::list(paths)),
        "policy_diff" => {
            let from: String = a.req("from")?;
            let to: Option<String> = a.opt("to")?;
            a.run(|| history::diff(paths, &from, to.as_deref()))
        }
        "restore_policy" => {
            let id: String = a.req("id")?;
            a.run(|| history::restore(paths, &id))
        }
        "export_policy_version" => {
            let id: String = a.req("id")?;
            let file: PathBuf = a.req("file")?;
            a.run(|| history::export(paths, &id, &file))
        }
        "get_policy" => a.run(|| {
            Ok(PolicyDetail {
                layer: profile::load_policy(paths)?,
                text: profile::load_policy_text(paths)?,
                path: paths.corporate_policy(),
            })
        }),
        "export_policy" => {
            let file: PathBuf = a.req("file")?;
            a.run(|| bundle::export(paths, None, &file))
        }

        // -------------------------------------------------------------- explorador y editor
        "browse_tree" => {
            let root: PathBuf = a.req("root")?;
            a.run(|| browse::tree(&root))
        }
        "browse_preview" => {
            let root: PathBuf = a.req("root")?;
            let relative: String = a.req("relative")?;
            a.run(|| browse::preview(&root, &relative))
        }
        "skill_location" => {
            let name: String = a.req("name")?;
            let path: Option<PathBuf> = a.opt("path")?;
            let corporate: bool = a.req("corporate")?;
            let scope = if corporate {
                Scope::Corporate
            } else {
                Scope::Personal
            };
            a.run(|| Ok(path.unwrap_or_else(|| library::skill_dir(paths, scope, &name))))
        }
        "quarantine_location" => {
            let id: String = a.req("id")?;
            a.run(|| Ok(library::quarantine_dir(paths, &id)))
        }
        "convert_native_agent" => {
            let agent: crate::layer::Agent = a.req("agent")?;
            a.run(|| subagent::convert(&agent))
        }
        "suggested_models" => a.run(|| Ok(subagent::suggested_models(paths))),
        "mcp_preview" => {
            let server: crate::layer::Mcp = a.req("server")?;
            a.run(|| Ok(render::mcp_preview(&server)))
        }
        "native_defaults" => a.run(|| Ok(resolve::native_defaults(paths))),
        "instructions_preview" => {
            let id: Option<String> = a.opt("id")?;
            let draft: Option<Layer> = a.opt("draft")?;
            a.run(|| crate::instructions_preview(paths, id.as_deref().zip(draft.as_ref())))
        }
        "get_canvas" => {
            let target: String = a.req("target")?;
            a.run(|| canvas::load(paths, &target))
        }
        "save_canvas" => {
            let target: String = a.req("target")?;
            let layout: canvas::Canvas = a.req("canvas")?;
            a.run(|| canvas::save(paths, &target, &layout))
        }
        "clear_canvas" => {
            let target: String = a.req("target")?;
            a.run(|| canvas::clear(paths, &target))
        }
        "analyze_proposal" => {
            let target: String = a.req("target")?;
            let text: String = a.req("text")?;
            a.run(|| crate::analyze_proposal(paths, &target, &text))
        }
        "hook_script" => {
            let command: String = a.req("command")?;
            a.run(|| Ok(browse::script_in_command(&command, &paths.home)))
        }
        "parse_layer" => {
            let id: Option<String> = a.opt("id")?;
            let text: String = a.req("text")?;
            a.run(|| crate::parse_target_text(paths, id.as_deref().unwrap_or(""), &text))
        }

        // -------------------------------------------------------------- biblioteca
        "library_index" => a.run(|| library::load_index(paths)),
        "import_skills" => {
            let source: library::ImportSource = a.req("source")?;
            let options: library::ImportOptions = a.req("options")?;
            a.run(|| crate::import_skills(paths, &source, &options, cancel))
        }
        "approve_quarantined" => {
            let id: String = a.req("id")?;
            let replace: bool = a.req("replace")?;
            let reason: Option<String> = a.opt("reason")?;
            let policy = if replace {
                OnConflict::Replace
            } else {
                OnConflict::Keep
            };
            a.run(|| library::approve(paths, &id, policy, reason.as_deref()))
        }
        "reject_quarantined" => {
            let id: String = a.req("id")?;
            a.run(|| library::reject(paths, &id))
        }
        "review_quarantined" => {
            let id: String = a.req("id")?;
            let agent = a.req("agent")?;
            a.run(|| crate::review_quarantined(paths, &id, agent, cancel))
        }
        "propose_cleanup" => {
            let id: String = a.req("id")?;
            let agent = a.req("agent")?;
            let goal: String = a.req("goal")?;
            a.run(|| crate::propose_cleanup(paths, &id, agent, &goal, cancel))
        }
        "accept_cleanup" => {
            let id: String = a.req("id")?;
            a.run(|| {
                let security = crate::security(paths)?;
                library::accept_cleanup(paths, &id, &security)
            })
        }
        "discard_cleanup" => {
            let id: String = a.req("id")?;
            a.run(|| library::set_cleanup(paths, &id, None))
        }
        "remove_skill" => {
            let name: String = a.req("name")?;
            a.run(|| library::remove(paths, Scope::Personal, &name))
        }

        "outdated_skills" => a.run(|| crate::outdated_skills(paths)),
        "update_skill" => {
            let scope: Scope = a.req("scope")?;
            let name: String = a.req("name")?;
            let mode: Mode = a.req("mode")?;
            let commit: Option<String> = a.opt("commit")?;
            a.run(|| {
                // Quien aplica tiene que haber visto antes esa misma versión.
                if mode != Mode::Preview && commit.is_none() {
                    return Err(Error::Refused(
                        pick(
                            "falta el commit que se enseñó en la vista previa",
                            "the commit shown in the preview is missing",
                        )
                        .into(),
                    ));
                }
                crate::update_skill(paths, scope, &name, mode, commit.as_deref(), cancel)
            })
        }

        "explain_update" => {
            let scope: Scope = a.req("scope")?;
            let name: String = a.req("name")?;
            let commit: String = a.req("commit")?;
            let agent = a.req("agent")?;
            a.run(|| crate::explain_update(paths, scope, &name, &commit, agent, cancel))
        }
        "reviewer_choice" => a.run(|| crate::reviewer_choice(paths)),

        // -------------------------------------------------------------- ajustes y asistente
        "get_security" => a.run(|| {
            Ok(SecurityDetail {
                user: settings::Settings::load(paths)?.security,
                effective: crate::security(paths)?,
            })
        }),
        "set_security" => {
            let policy: SecurityPolicy = a.req("policy")?;
            a.run(|| {
                let corporate = profile::load_policy(paths)?;
                settings::update_security(paths, policy, corporate.as_ref())
            })
        }
        "get_language" => a.run(|| crate::i18n::choice(paths)),
        "set_language" => {
            let language = a.opt("language")?;
            a.run(|| crate::i18n::choose(paths, language))
        }
        "propose_profile" => {
            let id: String = a.req("id")?;
            let request: String = a.req("request")?;
            let agent = a.req("agent")?;
            a.run(|| crate::propose_profile(paths, &id, &request, agent, cancel))
        }
        "chat_profile" => {
            let id: String = a.req("id")?;
            let base: Option<String> = a.opt("base")?;
            let turns: Vec<crate::ai::ChatTurn> = a.req("history")?;
            let message: String = a.req("message")?;
            let attachments: Option<crate::ChatAttachments> = a.opt("attachments")?;
            let agent = a.req("agent")?;
            a.run(|| {
                crate::chat_profile(
                    paths,
                    &id,
                    base.as_deref(),
                    &turns,
                    &message,
                    &attachments.unwrap_or_default(),
                    agent,
                    cancel,
                )
            })
        }
        "assistant_evidence" => {
            let id: String = a.req("id")?;
            let attachments: crate::ChatAttachments = a.req("attachments")?;
            a.run(|| crate::assistant_evidence(paths, &id, &attachments))
        }
        "verify_provider" => {
            let agent = a.req("agent")?;
            a.run(|| crate::verify(paths, agent, cancel))
        }
        "verify_delegation" => {
            let agent = a.req("agent")?;
            let target: crate::verify::DelegationTarget = a.req("target")?;
            a.run(|| crate::verify_delegation(paths, agent, target, cancel))
        }

        // -------------------------------------------------------------- corporativos y catálogo
        "list_corporates" => a.run(|| corporate::list(paths)),
        "activate_corporate" => {
            let id: Option<String> = a.opt("id")?;
            a.run(|| corporate::activate(paths, id.as_deref()))
        }
        "create_corporate" => {
            let name: String = a.req("name")?;
            a.run(|| corporate::create(paths, &name))
        }
        "delete_corporate" => {
            let id: String = a.req("id")?;
            a.run(|| corporate::delete(paths, &id))
        }
        "edit_composition" => {
            let id: String = a.req("id")?;
            let edit: compose::CompositionEdit = a.req("edit")?;
            a.run(|| crate::edit_composition(paths, &id, &edit))
        }
        "piece_overlap" => {
            let id: String = a.req("id")?;
            let kind: compose::PieceKind = a.req("kind")?;
            let name: String = a.req("name")?;
            let corporate: bool = a.req("corporate")?;
            a.run(|| overlap::check(paths, &id, kind, &name, corporate))
        }
        "copy_to_corporate_catalog" => {
            let kind: compose::PieceKind = a.req("kind")?;
            let name: String = a.req("name")?;
            a.run(|| crate::copy_to_corporate_catalog(paths, kind, &name))
        }
        "remove_from_profile" => {
            let id: String = a.req("id")?;
            let kind: compose::PieceKind = a.req("kind")?;
            let name: String = a.req("name")?;
            a.run(|| overlap::remove_from_profile(paths, &id, kind, &name))
        }
        "catalog_index" => a.run(|| catalog_index(paths)),

        // -------------------------------------------------------------- vista de pieza
        "read_piece" => {
            let target: String = a.req("target")?;
            let kind: compose::PieceKind = a.req("kind")?;
            let name: String = a.req("name")?;
            a.run(|| crate::read_piece(paths, &target, kind, &name))
        }
        "piece_fields" => {
            let format: piece::FileFormat = a.req("format")?;
            let body_key: Option<String> = a.opt("bodyKey")?;
            let text: String = a.req("text")?;
            a.run(|| Ok(crate::piece_fields(format, body_key.as_deref(), &text)))
        }
        "patch_piece_text" => {
            let format: piece::FileFormat = a.req("format")?;
            let body_key: Option<String> = a.opt("bodyKey")?;
            let text: String = a.req("text")?;
            let key: String = a.req("key")?;
            let value: Option<piece::FieldValue> = a.opt("value")?;
            a.run(|| {
                crate::patch_piece_text(format, body_key.as_deref(), &text, &key, value.as_ref())
            })
        }
        "set_piece_body" => {
            let format: piece::FileFormat = a.req("format")?;
            let body_key: Option<String> = a.opt("bodyKey")?;
            let text: String = a.req("text")?;
            let body: String = a.req("body")?;
            a.run(|| crate::set_piece_body(format, body_key.as_deref(), &text, &body))
        }
        "save_piece" => {
            let target: String = a.req("target")?;
            let kind: compose::PieceKind = a.req("kind")?;
            let name: String = a.req("name")?;
            let writes: Vec<piece::PieceWrite> = a.req("writes")?;
            let edits: Option<Vec<compose::CompositionEdit>> = a.opt("edits")?;
            let force: bool = a.req("force")?;
            let edits = edits.unwrap_or_default();
            a.run(|| crate::save_piece(paths, &target, kind, &name, &writes, &edits, force))
        }

        // -------------------------------------------------------------- variables y adopción
        "env_status" => a.run(|| crate::env_status(paths)),
        "env_set" => {
            let name: String = a.req("name")?;
            let value: String = a.req("value")?;
            a.run(|| env::set_value(paths, &name, &value))
        }
        "env_unset" => {
            let name: String = a.req("name")?;
            a.run(|| env::unset_value(paths, &name))
        }
        "env_use_file" => {
            let file: PathBuf = a.req("file")?;
            a.run(|| env::use_store(paths, &file))
        }
        "discover" => {
            let prefix: Option<String> = a.opt("prefix")?;
            a.run(|| crate::discover(paths, prefix.as_deref()))
        }
        "adopt_config" => {
            let request: adopt::AdoptRequest = a.req("request")?;
            a.run(|| crate::adopt(paths, &request))
        }

        // `COMMANDS` y este `match` deben coincidir; una prueba lo comprueba.
        other => Err(Error::Refused(tr!(
            "comando sin implementación en el despachador: `{other}`",
            "command without an implementation in the dispatcher: `{other}`"
        ))),
    }
}

/// Atiende una petición de `reins rpc` (spec 21, «`reins rpc`»).
///
/// Lee de `input` **una** petición `{ "command": "…", "args": { … } }` (hasta el final del
/// JSON, que puede ocupar una o varias líneas), la ejecuta con [`dispatch`] y escribe en
/// `output` `{ "ok": valor }` o `{ "error": "mensaje" }` en una sola línea.
///
/// Tras leer la petición, un hilo sigue leyendo `input` y descarta lo que llegue: cuando se
/// cierra (fin de archivo o error), activa la cancelación del núcleo, de modo que los agentes
/// en curso se detienen. Quien llama cancela cerrando la entrada estándar, así que debe
/// mantenerla abierta mientras espera la respuesta.
///
/// Devuelve el código de salida del proceso: `0` si la petición se pudo leer (haya ido bien
/// o mal la operación) y `2` si la petición es ilegible. Un fallo al escribir la respuesta
/// también devuelve `2`: quien llama no la recibió.
pub fn serve<R: Read + Send + 'static>(paths: &Paths, input: R, output: &mut impl Write) -> u8 {
    let mut reader = BufReader::new(input);
    let request = read_request(&mut reader);
    let (reply, code) = match request {
        Ok(request) => {
            let cancel = Cancel::default();
            watch_input(reader, cancel.clone());
            let reply = match dispatch(paths, &cancel, &request.command, request.args) {
                Ok(value) => json!({ "ok": value }),
                Err(err) => json!({ "error": err.to_string() }),
            };
            (reply, 0)
        }
        Err(message) => (json!({ "error": message }), 2),
    };
    // `Value` siempre se serializa en una línea: los saltos de línea de los textos se
    // escapan.
    match writeln!(output, "{reply}").and_then(|()| output.flush()) {
        Ok(()) => code,
        Err(_) => 2,
    }
}

/// Petición de `reins rpc`.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    /// Nombre del comando.
    command: String,
    /// Argumentos; ausentes equivalen a ninguno.
    #[serde(default)]
    args: Value,
}

/// Lee una petición JSON de `reader` sin consumir más allá de su cierre.
fn read_request<R: Read>(reader: &mut R) -> std::result::Result<Request, String> {
    let mut stream = serde_json::Deserializer::from_reader(reader).into_iter::<Request>();
    match stream.next() {
        Some(Ok(request)) => Ok(request),
        Some(Err(err)) => Err(tr!("petición ilegible: {err}", "unreadable request: {err}")),
        None => Err(pick(
            "petición ilegible: la entrada estándar está vacía",
            "unreadable request: standard input is empty",
        )
        .into()),
    }
}

/// Lanza el hilo que activa `cancel` cuando `reader` llega al final o falla.
fn watch_input<R: Read + Send + 'static>(mut reader: R, cancel: Cancel) {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 1024];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) => break,
                Ok(_) => {}
                Err(err) if err.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        cancel.cancel();
    });
}

/// Argumentos de una petición: se consumen clave a clave y, antes de ejecutar, se comprueba
/// que no sobra ninguna.
struct Args<'c> {
    command: &'c str,
    map: Map<String, Value>,
}

impl<'c> Args<'c> {
    /// Acepta un objeto JSON, o `null` como «sin argumentos».
    fn new(command: &'c str, args: Value) -> Result<Self> {
        let map = match args {
            Value::Object(map) => map,
            Value::Null => Map::new(),
            other => {
                return Err(Error::Refused(tr!(
                    "los argumentos de `{command}` deben ser un objeto JSON, no {other}",
                    "the arguments of `{command}` must be a JSON object, not {other}"
                )));
            }
        };
        Ok(Args { command, map })
    }

    /// Argumento obligatorio `key`.
    fn req<T: DeserializeOwned>(&mut self, key: &str) -> Result<T> {
        let Some(value) = self.map.remove(key) else {
            return Err(Error::Refused(tr!(
                "falta el argumento `{key}` de `{}`",
                "the argument `{key}` of `{}` is missing",
                self.command
            )));
        };
        self.decode(key, value)
    }

    /// Argumento opcional `key`: ausente o `null` es `None`.
    fn opt<T: DeserializeOwned>(&mut self, key: &str) -> Result<Option<T>> {
        match self.map.remove(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => self.decode(key, value).map(Some),
        }
    }

    /// Convierte el valor de `key` a su tipo; el error nombra la clave.
    fn decode<T: DeserializeOwned>(&self, key: &str, value: Value) -> Result<T> {
        serde_json::from_value(value).map_err(|err| {
            Error::Refused(tr!(
                "el argumento `{key}` de `{}` no es válido: {err}",
                "the argument `{key}` of `{}` is not valid: {err}",
                self.command
            ))
        })
    }

    /// Comprueba que no sobra ningún argumento, ejecuta `work` y serializa su resultado.
    fn run<T: Serialize>(self, work: impl FnOnce() -> Result<T>) -> Result<Value> {
        if let Some(key) = self.map.keys().next() {
            return Err(Error::Refused(tr!(
                "argumento desconocido `{key}` en `{}`",
                "unknown argument `{key}` in `{}`",
                self.command
            )));
        }
        let value = work()?;
        serde_json::to_value(value).map_err(|err| {
            Error::Refused(tr!(
                "no se pudo serializar la respuesta de `{}`: {err}",
                "could not serialize the answer of `{}`: {err}",
                self.command
            ))
        })
    }
}

/// `true` si el identificador designa la política corporativa en lugar de un perfil.
fn is_policy(id: &str) -> bool {
    id == profile::POLICY_TARGET
}

/// Perfil completo para el editor: estructura y texto.
#[derive(Serialize)]
struct ProfileDetail {
    id: String,
    path: PathBuf,
    layer: Layer,
    text: String,
}

/// Perfil (o la política, con `@policy`) con su texto y su ruta.
fn get_profile(paths: &Paths, id: String) -> Result<ProfileDetail> {
    if is_policy(&id) {
        let layer = profile::load_policy(paths)?.ok_or_else(|| {
            Error::Refused(
                pick(
                    "no hay política corporativa",
                    "there is no corporate policy",
                )
                .into(),
            )
        })?;
        return Ok(ProfileDetail {
            text: profile::load_policy_text(paths)?.unwrap_or_default(),
            path: paths.corporate_policy(),
            layer,
            id,
        });
    }
    Ok(ProfileDetail {
        layer: profile::load(paths, &id)?,
        text: profile::load_text(paths, &id)?,
        path: profile::profile_file(paths, &id),
        id,
    })
}

/// Crea una política corporativa vacía con ese nombre (si no existe ya).
fn create_policy(paths: &Paths, name: &str) -> Result<()> {
    if profile::load_policy(paths)?.is_some() {
        return Err(Error::Refused(
            pick(
                "ya existe una política corporativa",
                "a corporate policy already exists",
            )
            .into(),
        ));
    }
    let policy = Layer {
        schema: crate::layer::SCHEMA_VERSION,
        meta: Some(crate::layer::Meta {
            name: name.trim().to_string(),
            description: None,
            version: None,
        }),
        ..Default::default()
    };
    profile::save_policy(paths, &policy)
}

/// Política corporativa para la interfaz.
#[derive(Serialize)]
struct PolicyDetail {
    path: PathBuf,
    layer: Option<Layer>,
    text: Option<String>,
}

/// Ajustes de seguridad: los del usuario y los efectivos (con los campos bloqueados).
#[derive(Serialize)]
struct SecurityDetail {
    user: SecurityPolicy,
    effective: settings::EffectiveSecurity,
}

/// Piezas del catálogo personal y del corporativo activo.
#[derive(Serialize)]
struct CatalogListing {
    personal: catalog::CatalogIndex,
    corporate: Option<catalog::CatalogIndex>,
}

/// Catálogo personal y, si hay un corporativo activo, el suyo (migrando antes si hace falta).
fn catalog_index(paths: &Paths) -> Result<CatalogListing> {
    migrate::ensure(paths)?;
    let corporate = paths
        .active_corporate()
        .map(|_| profile::corporate_catalog(paths).index());
    Ok(CatalogListing {
        personal: profile::personal_catalog(paths).index(),
        corporate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Rutas dentro de un directorio temporal, sin `PATH` de búsqueda útil.
    fn sandbox() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(dir.path());
        let bin = dir.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        paths.search_path = Some(bin.into_os_string());
        (dir, paths)
    }

    fn call(paths: &Paths, command: &str, args: Value) -> Result<Value> {
        dispatch(paths, &Cancel::default(), command, args)
    }

    fn err(paths: &Paths, command: &str, args: Value) -> String {
        match call(paths, command, args) {
            Ok(value) => panic!("{command} debía fallar y devolvió {value}"),
            Err(err) => err.to_string(),
        }
    }

    #[test]
    fn every_listed_command_is_implemented_and_window_commands_are_refused() {
        let (_dir, paths) = sandbox();
        // Con `{}`, cada comando del despachador o funciona o se niega por un argumento:
        // nunca llega a la rama de «sin implementación».
        for command in COMMANDS {
            // Sin idioma aplicaría el del sistema a todo el proceso, y con él a las demás pruebas.
            let args = match *command {
                "set_language" => json!({ "language": "no" }),
                _ => json!({}),
            };
            if let Err(e) = call(&paths, command, args) {
                let e = e.to_string();
                assert!(!e.contains("sin implementación"), "{command}: {e}");
            }
        }
        for command in WINDOW_COMMANDS {
            let e = err(&paths, command, json!({}));
            assert!(e.contains("comando de la ventana"), "{command}: {e}");
            assert!(e.contains(&format!("`{command}`")), "{e}");
        }
        assert!(err(&paths, "no_such_command", json!({})).contains("comando desconocido"));
        // Ningún comando está en las dos listas y no hay repetidos.
        let mut all: Vec<&str> = COMMANDS.iter().chain(WINDOW_COMMANDS).copied().collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), COMMANDS.len() + WINDOW_COMMANDS.len());
        for command in CATALOG_WRITES.iter().chain(CANCELLABLE) {
            assert!(COMMANDS.contains(command), "{command}");
        }
    }

    #[test]
    fn arguments_are_validated_by_key_before_running() {
        let (_dir, paths) = sandbox();
        let missing = err(&paths, "get_profile", json!({}));
        assert!(missing.contains("falta el argumento `id`"), "{missing}");
        let unknown = err(&paths, "get_status", json!({ "extra": 1 }));
        assert!(
            unknown.contains("argumento desconocido `extra`"),
            "{unknown}"
        );
        let wrong = err(
            &paths,
            "create_profile",
            json!({ "name": "x", "copyOf": 5 }),
        );
        assert!(wrong.contains("`copyOf`"), "{wrong}");
        let optional = err(&paths, "activate_profile", json!({ "id": 5 }));
        assert!(optional.contains("`id`"), "{optional}");
        let not_object = err(&paths, "get_status", json!([1]));
        assert!(not_object.contains("objeto JSON"), "{not_object}");
        // Las claves van en camelCase, como las envía la interfaz: la forma snake_case sobra.
        let snake = err(
            &paths,
            "import_bundle",
            json!({ "file": "x.reins", "allow_downgrade": false }),
        );
        assert!(snake.contains("`allowDowngrade`"), "{snake}");
        // Un argumento desconocido detiene la ejecución: no se crea el perfil.
        let e = err(
            &paths,
            "create_profile",
            json!({ "name": "x", "otro": true }),
        );
        assert!(e.contains("`otro`"), "{e}");
        assert_eq!(
            call(&paths, "list_profiles", Value::Null).unwrap(),
            json!([])
        );
    }

    #[test]
    fn profiles_round_trip_through_the_dispatcher() {
        let (_dir, paths) = sandbox();
        let id = call(&paths, "create_profile", json!({ "name": "Personal" })).unwrap();
        let id = id.as_str().unwrap().to_string();
        let text = "schema = 1\n\n[meta]\nname = \"Personal\"\n";
        call(
            &paths,
            "save_profile_text",
            json!({ "id": id, "text": text }),
        )
        .unwrap();
        call(&paths, "activate_profile", json!({ "id": id })).unwrap();
        let detail = call(&paths, "get_profile", json!({ "id": id })).unwrap();
        assert_eq!(detail["id"], id.as_str());
        assert_eq!(detail["layer"]["meta"]["name"], "Personal");
        let status = call(&paths, "get_status", json!({})).unwrap();
        assert_eq!(status["active_profile"][0], id.as_str(), "{status}");
        // La política: sin ella, un error del núcleo; creada, se lee y se guarda.
        assert!(err(&paths, "get_profile", json!({ "id": "@policy" })).contains("política"));
        call(&paths, "create_policy", json!({ "name": " Acme " })).unwrap();
        assert!(err(&paths, "create_policy", json!({ "name": "Otra" })).contains("ya existe"));
        let policy = call(&paths, "get_profile", json!({ "id": "@policy" })).unwrap();
        assert_eq!(policy["layer"]["meta"]["name"], "Acme");
        let layer = policy["layer"].clone();
        call(
            &paths,
            "save_profile",
            json!({ "id": "@policy", "layer": layer }),
        )
        .unwrap();
        call(
            &paths,
            "save_profile_text",
            json!({ "id": "@policy", "text": "schema = 1\n# nota\n[meta]\nname = \"Acme\"\n" }),
        )
        .unwrap();
        let detail = call(&paths, "get_policy", json!({})).unwrap();
        assert!(
            detail["text"].is_string() && detail["path"].is_string(),
            "{detail}"
        );
        let layer = call(&paths, "get_profile", json!({ "id": id })).unwrap()["layer"].clone();
        call(&paths, "save_profile", json!({ "id": id, "layer": layer })).unwrap();
        let catalog = call(&paths, "catalog_index", json!({})).unwrap();
        // Crear la política activó su corporativo: se lista también su catálogo.
        assert!(catalog["corporate"].is_object(), "{catalog}");
        let security = call(&paths, "get_security", json!({})).unwrap();
        assert!(security["user"].is_object() && security["effective"].is_object());
    }

    #[test]
    fn helpers_return_the_same_json_as_the_window_commands() {
        let (dir, paths) = sandbox();
        let location = call(
            &paths,
            "skill_location",
            json!({ "name": "demo", "path": null, "corporate": false }),
        )
        .unwrap();
        assert_eq!(
            location,
            json!(library::skill_dir(&paths, Scope::Personal, "demo"))
        );
        let corporate = call(
            &paths,
            "skill_location",
            json!({ "name": "demo", "corporate": true }),
        )
        .unwrap();
        assert_eq!(
            corporate,
            json!(library::skill_dir(&paths, Scope::Corporate, "demo"))
        );
        assert_eq!(
            call(&paths, "hook_script", json!({ "command": "echo hola" })).unwrap(),
            Value::Null
        );
        let script = dir.path().join("hook.sh");
        std::fs::write(&script, "#!/bin/sh\n").unwrap();
        let found = call(
            &paths,
            "hook_script",
            json!({ "command": format!("sh {}", script.display()) }),
        )
        .unwrap();
        assert_eq!(found, json!(script));
        let fields = call(
            &paths,
            "piece_fields",
            json!({ "format": "markdown", "bodyKey": null, "text": "---\nname: a\n---\nCuerpo\n" }),
        )
        .unwrap();
        assert!(fields.is_object(), "{fields}");
        let problems = call(&paths, "validate_layer", json!({ "text": "schema = [" })).unwrap();
        assert!(!problems.as_array().unwrap().is_empty(), "{problems}");
        assert!(
            err(
                &paths,
                "approve_quarantined",
                json!({ "id": "nada", "replace": true })
            )
            .len()
                > 1
        );
        assert!(
            err(
                &paths,
                "approve_quarantined",
                json!({ "id": "nada", "replace": false })
            )
            .len()
                > 1
        );
    }

    #[test]
    fn agent_tasks_honour_the_cancel_signal() {
        let (_dir, paths) = sandbox();
        let cancel = Cancel::default();
        cancel.cancel();
        // Sin agente instalado, el núcleo explica qué falta.
        let e = dispatch(
            &paths,
            &cancel,
            "verify_provider",
            json!({ "agent": "claude" }),
        )
        .unwrap_err()
        .to_string();
        assert!(e.contains("no está instalado"), "{e}");
        assert!(is_cancellable("chat_profile") && !is_cancellable("get_status"));
        assert!(writes_catalog("save_piece") && !writes_catalog("get_plan"));
    }

    #[test]
    fn serve_answers_one_request_per_line() {
        let (_dir, paths) = sandbox();
        let mut out = Vec::new();
        let input = Cursor::new(b"{\"command\":\"list_profiles\"}\n".to_vec());
        assert_eq!(serve(&paths, input, &mut out), 0);
        assert_eq!(String::from_utf8(out).unwrap(), "{\"ok\":[]}\n");

        // Una petición en varias líneas, sin salto final.
        let mut out = Vec::new();
        let input = Cursor::new(b"{\n \"command\": \"get_profile\",\n \"args\": {}\n}".to_vec());
        assert_eq!(serve(&paths, input, &mut out), 0);
        let reply: Value = serde_json::from_slice(&out).unwrap();
        assert!(reply["error"].as_str().unwrap().contains("`id`"), "{reply}");
        assert_eq!(out.iter().filter(|b| **b == b'\n').count(), 1);
    }

    #[test]
    fn serve_rejects_unreadable_requests_with_code_two() {
        let (_dir, paths) = sandbox();
        for input in [
            "",
            "no es json",
            "{\"command\": 5}",
            "{\"command\":\"x\",\"otro\":1}",
        ] {
            let mut out = Vec::new();
            assert_eq!(
                serve(&paths, Cursor::new(input.as_bytes().to_vec()), &mut out),
                2
            );
            let reply: Value = serde_json::from_slice(&out).unwrap();
            assert!(
                reply["error"]
                    .as_str()
                    .unwrap()
                    .starts_with("petición ilegible"),
                "{input}: {reply}"
            );
        }
    }

    /// Salida que siempre falla al escribir.
    struct Broken;

    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("cerrada"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn updates_are_only_applied_after_their_preview() {
        let (_dir, paths) = sandbox();
        let run = |args| {
            dispatch(&paths, &Cancel::default(), "update_skill", args)
                .unwrap_err()
                .to_string()
        };
        let blind = run(json!({ "scope": "personal", "name": "x", "mode": "apply" }));
        assert!(blind.contains("vista previa"), "{blind}");
        let seen = run(
            json!({ "scope": "personal", "name": "x", "mode": "apply", "commit": "a".repeat(40) }),
        );
        assert!(seen.contains("no hay ninguna skill"), "{seen}");
        assert!(!writes_catalog("update_skill"));
    }

    #[test]
    fn serve_reports_a_reply_that_could_not_be_written() {
        let (_dir, paths) = sandbox();
        let input = Cursor::new(b"{\"command\":\"list_profiles\"}".to_vec());
        assert_eq!(serve(&paths, input, &mut Broken), 2);
    }

    /// Entrada que falla al leer después de la petición.
    struct FailingTail(Cursor<Vec<u8>>, bool);

    impl Read for FailingTail {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.0.read(buf)? {
                0 if !self.1 => {
                    self.1 = true;
                    Err(std::io::Error::from(ErrorKind::Interrupted))
                }
                0 => Err(std::io::Error::other("rota")),
                n => Ok(n),
            }
        }
    }

    #[test]
    fn the_input_watcher_cancels_on_end_or_error() {
        let cancel = Cancel::default();
        watch_input(Cursor::new(b"resto".to_vec()), cancel.clone());
        let failing = Cancel::default();
        watch_input(FailingTail(Cursor::new(Vec::new()), false), failing.clone());
        let started = std::time::Instant::now();
        while !(cancel.is_cancelled() && failing.is_cancelled()) {
            assert!(started.elapsed().as_secs() < 5, "el vigilante no canceló");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
