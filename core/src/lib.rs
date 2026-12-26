//! Núcleo de Reins.
//!
//! Reins combina una política corporativa y un perfil personal activo (perfiles de harness
//! en TOML) y los traduce a la configuración nativa de Claude Code y Codex. Este crate
//! contiene toda la lógica; el CLI (`src/main.rs`) y la aplicación Tauri son fachadas finas
//! que llaman a sus funciones.
//!
//! Flujo típico:
//!
//! 1. [`status`] muestra providers detectados, inventario y configuración efectiva.
//! 2. [`plan`] calcula los cambios sin escribir nada.
//! 3. [`apply`] los ejecuta con respaldo previo; [`rollback`] los deshace.
//!
//! Los perfiles, la biblioteca de skills, los paquetes `.reins` y las tareas con agentes
//! están en [`profile`], [`library`], [`bundle`] y [`ai`]. La especificación completa está
//! en `docs/spec/`.

pub mod actions;
pub mod adopt;
pub mod agent;
pub mod ai;
pub mod analysis;
pub mod apply;
pub mod browse;
pub mod bundle;
pub mod canvas;
pub mod catalog;
pub mod changes;
pub mod commands;
pub mod compose;
pub mod conflicts;
pub mod corporate;
pub mod detect;
pub mod diff;
pub mod env;
pub mod error;
pub mod evidence;
pub mod frontmatter;
pub mod fsutil;
pub mod github;
pub mod graph;
pub mod history;
pub mod i18n;
pub mod inventory;
pub mod layer;
pub mod library;
pub mod license;
pub mod media;
pub mod merge;
pub mod migrate;
pub mod native;
pub mod overlap;
pub mod paths;
pub mod piece;
pub mod plan;
pub mod plugin;
pub mod problems;
pub mod profile;
pub mod redact;
pub mod render;
pub mod resolve;
pub mod rpc;
pub mod scan;
pub mod settings;
pub mod state;
pub mod subagent;
pub mod terminal;
pub mod updates;
pub mod validate;
pub mod verify;

#[cfg(test)]
mod testutil;

use crate::i18n::pick;
use serde::Serialize;

pub use error::{Error, Result};
pub use paths::Paths;

use crate::agent::{AgentCommand, Cancel};
use crate::detect::Detection;
use crate::inventory::Inventory;
use crate::layer::{Layer, Origin, Provider};
use crate::library::{ImportOptions, ImportReport, ImportSource, Scope};
use crate::merge::Effective;
use crate::settings::{EffectiveSecurity, Settings};
use crate::state::State;
use crate::validate::Finding;

/// Versión del núcleo.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Capas que se combinan.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Layers {
    /// Política corporativa, si existe.
    pub corporate: Option<Layer>,
    /// Perfil personal activo, si hay uno.
    pub personal: Option<Layer>,
    /// Identificador del perfil activo.
    pub active_profile: Option<String>,
}

/// Lee la política corporativa y el perfil activo.
///
/// Si todavía no hay perfiles, usa la capa heredada `personal.toml` sin migrarla (la
/// migración la hace [`profile::migrate_legacy`] al arrancar el CLI o la aplicación).
///
/// # Errors
/// Devuelve error si alguna capa existe pero no es válida.
pub fn load_layers(paths: &Paths) -> Result<Layers> {
    migrate::ensure(paths)?;
    let corporate = profile::load_policy(paths)?;
    let (active_profile, personal) = match profile::active(paths)? {
        Some((id, layer)) => (Some(id), Some(layer)),
        None => (None, layer::load(&paths.personal_layer())?),
    };
    Ok(Layers {
        corporate,
        personal,
        active_profile,
    })
}

/// Seguridad efectiva: ajustes del usuario combinados con la política corporativa.
///
/// # Errors
/// Devuelve error si los ajustes o la política no son válidos.
pub fn security(paths: &Paths) -> Result<EffectiveSecurity> {
    let user = Settings::load(paths)?.security;
    let corporate = profile::load_policy(paths)?;
    Ok(settings::effective_security(&user, corporate.as_ref()))
}

/// Resumen de las variables de entorno para el estado general.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EnvSummary {
    /// Archivo de valores.
    pub store: std::path::PathBuf,
    /// Variables necesarias que no están definidas.
    pub missing: Vec<String>,
    /// Si la shell carga el archivo de valores.
    pub loaded_by_shell: bool,
}

/// Resumen de la biblioteca para el estado general.
#[derive(Debug, Clone, Default, Serialize)]
pub struct LibrarySummary {
    /// Skills aprobadas.
    pub skills: usize,
    /// Elementos en cuarentena.
    pub quarantine: usize,
}

/// Visión general del sistema.
#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// Versión de Reins.
    pub version: &'static str,
    /// Rutas en uso.
    pub paths: Paths,
    /// Providers detectados.
    pub detections: Vec<Detection>,
    /// Lo instalado en cada provider.
    pub inventories: Vec<Inventory>,
    /// Providers de destino resultantes.
    pub providers: Vec<Provider>,
    /// Perfil activo (identificador y nombre).
    pub active_profile: Option<(String, String)>,
    /// Nombre de la política corporativa, si hay una.
    pub policy: Option<String>,
    /// Seguridad efectiva.
    pub security: EffectiveSecurity,
    /// Resumen de la biblioteca.
    pub library: LibrarySummary,
    /// Resumen de las variables de entorno.
    pub env: EnvSummary,
    /// Configuración efectiva.
    pub effective: Effective,
    /// Hallazgos de validación.
    pub findings: Vec<Finding>,
    /// Conflictos estructurales entre piezas (`docs/spec/17-conflictos.md`).
    pub conflicts: Vec<conflicts::Conflict>,
    /// Hooks distintos que comparten evento: información, no conflictos.
    pub hook_companions: Vec<conflicts::HookCompanion>,
}

/// Contexto común a `status`, `plan` y `apply`.
struct Context {
    detections: Vec<Detection>,
    inventories: Vec<Inventory>,
    providers: Vec<Provider>,
    effective: Effective,
    findings: Vec<Finding>,
    state: State,
    layers: Layers,
    library: LibrarySummary,
    env: EnvSummary,
    /// Variables y programas que usa la configuración, con quién los usa.
    requirements: Vec<env::EnvRequirement>,
    commands: Vec<commands::CommandRequirement>,
    conflicts: Vec<conflicts::Conflict>,
}

impl Context {
    /// Plan de esta configuración, sin consumirla.
    fn plan(&self, paths: &Paths) -> Result<plan::Plan> {
        plan::build(
            self.effective.clone(),
            self.providers.clone(),
            paths,
            &self.state,
            self.findings.clone(),
        )
    }
}

/// Reúne capas, detección, inventario y validación.
fn context(paths: &Paths, detections: Vec<Detection>) -> Result<Context> {
    context_from(paths, detections, load_layers(paths)?)
}

/// Los agentes con archivo nativo toman la descripción de ese archivo, que es lo que se
/// instala (spec 02, `agents.files`): así la ficha y la detección de solapes no usan una copia
/// antigua de la capa.
fn use_native_descriptions(effective: &mut Effective) {
    for agent in &mut effective.agents {
        if let Some(description) = subagent::native_description(&agent.value) {
            agent.value.description = description;
        }
    }
}

/// Igual que [`context`] con unas capas dadas (por ejemplo, una propuesta sin guardar).
fn context_from(paths: &Paths, detections: Vec<Detection>, layers: Layers) -> Result<Context> {
    let state = State::load(&paths.state_file())?;
    let mut effective = merge::merge(layers.corporate.as_ref(), layers.personal.as_ref());
    resolve_skill_paths(&mut effective, paths);
    use_native_descriptions(&mut effective);
    let inventories = inventory::inventory(paths, &state);
    let providers = match &effective.providers {
        Some(declared) => declared.value.clone(),
        None => detections
            .iter()
            .filter(|d| d.detected())
            .map(|d| d.provider)
            .collect(),
    };
    let index = library::load_index(paths)?;
    let quarantined: Vec<String> = index.quarantine.values().map(|q| q.name.clone()).collect();
    let mut findings = validate::validate_system(
        &effective,
        &providers,
        paths,
        &detections,
        &inventories,
        &quarantined,
    );
    let notes: Vec<(compose::Note, Origin)> = [
        (layers.corporate.as_ref(), Origin::Corporate),
        (layers.personal.as_ref(), Origin::Personal),
    ]
    .into_iter()
    .filter_map(|(layer, origin)| layer.map(|l| (l, origin)))
    .flat_map(|(l, origin)| l.notes.iter().map(move |n| (n.clone(), origin)))
    .collect();
    findings.extend(graph::findings(&effective, &providers, &notes));
    let env_status = env::status(paths, &effective)?;
    let missing: Vec<String> = env_status
        .requirements
        .iter()
        .filter(|r| r.required && !r.pattern && !r.in_store && !r.in_environment)
        .map(|r| r.name.clone())
        .collect();
    for requirement in env_status
        .requirements
        .iter()
        .filter(|r| missing.contains(&r.name))
    {
        let users = if requirement.used_by.is_empty() {
            pick("la configuración", "the configuration").to_string()
        } else {
            requirement.used_by.join(", ")
        };
        findings.push(Finding {
            level: validate::Level::Warning,
            provider: None,
            subject: format!("env.{}", requirement.name),
            message: tr!(
                "no está definida ni en el almacén ni en el entorno; la usa {users}",
                "it is not defined in the store or in the environment; used by {users}"
            ),
            cause: validate::Cause::MissingEnv,
        });
    }
    for command in env_status
        .commands
        .iter()
        .filter(|c| c.required && c.path.is_none())
    {
        findings.push(Finding {
            level: validate::Level::Warning,
            provider: None,
            subject: format!("commands.{}", command.name),
            message: tr!(
                "no está instalado; lo usa {}",
                "it is not installed; used by {}",
                command.used_by.join(", ")
            ),
            cause: validate::Cause::MissingCommand,
        });
    }
    let conflicts = conflicts::detect(&effective, &providers, paths);
    Ok(Context {
        detections,
        inventories,
        providers,
        effective,
        findings,
        state,
        layers,
        library: LibrarySummary {
            skills: index.skills.len(),
            quarantine: index.quarantine.len(),
        },
        env: EnvSummary {
            store: env_status.store,
            missing,
            loaded_by_shell: env_status.loaded_by_shell,
        },
        requirements: env_status.requirements,
        commands: env_status.commands,
        conflicts,
    })
}

/// Completa la ruta de las skills sin `path` con su carpeta en la biblioteca.
pub(crate) fn resolve_skill_paths(effective: &mut Effective, paths: &Paths) {
    for skill in &mut effective.skills {
        if skill.value.path.is_none() {
            let scope = match skill.origin {
                Origin::Corporate => Scope::Corporate,
                Origin::Personal => Scope::Personal,
            };
            skill.value.path = Some(library::skill_dir(paths, scope, &skill.value.name));
        }
    }
}

/// Estado general: detección, inventario, configuración efectiva y validación.
///
/// # Errors
/// Devuelve error si una capa o el estado no son válidos.
pub fn status(paths: &Paths) -> Result<Status> {
    status_with(paths, detect::detect(paths))
}

/// Igual que [`status`] con una detección ya hecha (útil en pruebas).
///
/// # Errors
/// Igual que [`status`].
pub fn status_with(paths: &Paths, detections: Vec<Detection>) -> Result<Status> {
    let ctx = context(paths, detections)?;
    let active_profile = ctx.layers.active_profile.as_ref().map(|id| {
        let name = ctx
            .layers
            .personal
            .as_ref()
            .and_then(|l| l.meta.as_ref())
            .map(|m| m.name.clone())
            .unwrap_or_else(|| id.clone());
        (id.clone(), name)
    });
    let policy = ctx.layers.corporate.as_ref().map(|l| {
        l.meta
            .as_ref()
            .map(|m| m.name.clone())
            .unwrap_or_else(|| pick("Política corporativa", "Corporate policy").to_string())
    });
    let hook_companions = conflicts::hook_companions(&ctx.effective, &ctx.providers, paths);
    Ok(Status {
        version: VERSION,
        paths: paths.clone(),
        detections: ctx.detections,
        inventories: ctx.inventories,
        providers: ctx.providers,
        active_profile,
        policy,
        security: security(paths)?,
        library: ctx.library,
        env: ctx.env,
        effective: ctx.effective,
        findings: ctx.findings,
        conflicts: ctx.conflicts,
        hook_companions,
    })
}

/// Calcula el plan de cambios sin escribir nada.
///
/// # Errors
/// Devuelve error si una capa, el estado o un archivo nativo no son válidos.
pub fn plan(paths: &Paths) -> Result<plan::Plan> {
    plan_with(paths, detect::detect(paths))
}

/// Igual que [`plan`] con una detección ya hecha.
///
/// # Errors
/// Igual que [`plan`].
pub fn plan_with(paths: &Paths, detections: Vec<Detection>) -> Result<plan::Plan> {
    let ctx = context(paths, detections)?;
    plan::build(
        ctx.effective,
        ctx.providers,
        paths,
        &ctx.state,
        ctx.findings,
    )
}

/// Calcula el plan y lo aplica con respaldo previo.
///
/// # Errors
/// Se niega si hay conflictos o errores de validación.
pub fn apply(paths: &Paths) -> Result<apply::ApplyReport> {
    apply_with(paths, detect::detect(paths))
}

/// Igual que [`apply`] con una detección ya hecha.
///
/// # Errors
/// Igual que [`apply`].
pub fn apply_with(paths: &Paths, detections: Vec<Detection>) -> Result<apply::ApplyReport> {
    let ctx = context(paths, detections)?;
    let state = ctx.state.clone();
    let plan = plan::build(
        ctx.effective,
        ctx.providers,
        paths,
        &ctx.state,
        ctx.findings,
    )?;
    apply::apply(plan, paths, state)
}

/// Aplica la configuración activa a los clientes, con o sin respaldo. Lo usa el asistente
/// cuando la persona desactiva la vista previa (garantía `preview`); `backup` sigue la
/// garantía del mismo nombre.
///
/// # Errors
/// Igual que [`apply`].
pub fn apply_from_assistant(paths: &Paths, backup: bool) -> Result<apply::ApplyReport> {
    let ctx = context(paths, detect::detect(paths))?;
    let state = ctx.state.clone();
    let plan = plan::build(
        ctx.effective,
        ctx.providers,
        paths,
        &ctx.state,
        ctx.findings,
    )?;
    apply::apply_with_backup(plan, paths, state, backup)
}

/// Resuelve un archivo de Reins que cambió fuera tomando su contenido actual como punto de
/// partida (ver [`apply::take_over`]).
///
/// # Errors
/// Igual que [`apply::take_over`].
pub fn take_over(paths: &Paths, id: &str, expected_sha256: &str) -> Result<()> {
    apply::take_over(paths, id, expected_sha256)
}

/// Usa la versión de Reins en un destino que ya existía y no gestionaba (ver [`apply::claim`]).
///
/// # Errors
/// Igual que [`apply::claim`] y [`plan`].
pub fn claim_unmanaged(paths: &Paths, id: &str, expected_sha256: &str) -> Result<()> {
    apply::claim(paths, &planned_op(paths, id)?, expected_sha256)
}

/// Deja de gestionar un destino que ya no se declara, sin tocarlo (ver [`apply::forget`]).
///
/// # Errors
/// Igual que [`apply::forget`] y [`plan`].
pub fn forget_managed(paths: &Paths, id: &str) -> Result<()> {
    apply::forget(paths, &planned_op(paths, id)?)
}

/// Problemas de la configuración activa, con lo que se puede hacer ahora con cada uno
/// (`docs/spec/24-resolucion-de-problemas.md`). `target` es lo que se edita (un perfil o
/// `@policy`): desde un perfil no se ofrece cambiar lo que fija la política. `probes` son los
/// últimos informes de «Probar».
///
/// # Errors
/// Devuelve error si una capa o el estado no son válidos. Que el plan no se pueda calcular no es
/// un error: es uno de los problemas.
pub fn problems(
    paths: &Paths,
    target: Option<&str>,
    probes: &[verify::Report],
) -> Result<Vec<problems::Problem>> {
    problems_with(paths, target, probes, detect::detect(paths))
}

/// Igual que [`problems()`] con una detección ya hecha (útil en pruebas).
///
/// # Errors
/// Igual que [`problems()`].
pub fn problems_with(
    paths: &Paths,
    target: Option<&str>,
    probes: &[verify::Report],
    detections: Vec<Detection>,
) -> Result<Vec<problems::Problem>> {
    let ctx = context(paths, detections)?;
    let plan = ctx.plan(paths);
    Ok(problems::from_context(paths, &ctx, &plan, target, probes))
}

/// Vuelve a detectar y dice cómo quedaron los problemas `ids` después de guardar.
///
/// # Errors
/// Igual que [`problems()`].
pub fn check_problems(
    paths: &Paths,
    target: Option<&str>,
    ids: &[String],
) -> Result<Vec<problems::Check>> {
    let ctx = context(paths, detect::detect(paths))?;
    let plan = ctx.plan(paths);
    let now = problems::from_context(paths, &ctx, &plan, target, &[]);
    Ok(problems::check(ids, &now, plan.as_ref().ok()))
}

/// Compara un destino del plan con lo que hay en el disco (ver [`problems::Comparison`]).
///
/// # Errors
/// Se niega si el destino ya no está en el plan o no se puede comparar.
pub fn compare_target(paths: &Paths, id: &str) -> Result<problems::Comparison> {
    let ctx = context(paths, detect::detect(paths))?;
    let plan = ctx.plan(paths)?;
    problems::compare(find_op(&plan.ops, id)?, &ctx)
}

/// Cambia o quita el archivo base de instrucciones de `target` (un perfil o `@policy`).
///
/// # Errors
/// Se niega si `file` no existe; devuelve error si la capa no se puede leer o guardar.
pub fn set_instructions_file(
    paths: &Paths,
    target: &str,
    file: Option<&std::path::Path>,
) -> Result<()> {
    if let Some(file) = file.filter(|f| !f.is_file()) {
        return Err(Error::Refused(tr!(
            "no existe {}",
            "{} does not exist",
            file.display()
        )));
    }
    let policy = target == profile::POLICY_TARGET;
    let mut layer = if policy {
        profile::load_policy(paths)?.ok_or_else(|| {
            Error::Refused(
                pick(
                    "no hay política corporativa",
                    "there is no corporate policy",
                )
                .into(),
            )
        })?
    } else {
        profile::load(paths, target)?
    };
    layer.instructions_file = file.map(std::path::Path::to_path_buf);
    if policy {
        profile::save_policy(paths, &layer)
    } else {
        profile::save(paths, target, &layer)
    }
}

/// Operación con ese identificador.
fn find_op<'a>(ops: &'a [plan::Op], id: &str) -> Result<&'a plan::Op> {
    ops.iter().find(|op| op.id == id).ok_or_else(|| {
        Error::Refused(tr!(
            "«{id}» ya no está en el plan",
            "“{id}” is no longer in the plan"
        ))
    })
}

/// Operación del plan actual con ese identificador.
fn planned_op(paths: &Paths, id: &str) -> Result<plan::Op> {
    find_op(&plan(paths)?.ops, id).cloned()
}

/// Deshace la última aplicación.
///
/// # Errors
/// Se niega si no hay respaldo o si algún archivo cambió después de aplicar.
pub fn rollback(paths: &Paths) -> Result<apply::RollbackReport> {
    apply::rollback(paths)
}

/// Aplica un cambio determinista a la composición de `target` (un perfil o `@policy`) y la
/// guarda (`docs/spec/19-perfiles-modulares.md`, «Lienzo de composición»).
///
/// # Errors
/// Se niega si el cambio no está permitido o la composición resultante no es válida.
pub fn edit_composition(
    paths: &Paths,
    target: &str,
    edit: &compose::CompositionEdit,
) -> Result<()> {
    let next = composition_after(paths, target, std::slice::from_ref(edit))?;
    save_composition_text(paths, target, &next)
}

/// Texto de la composición de `target` tras aplicar `edits` en orden, sin guardarlo. Hace las
/// mismas comprobaciones que [`edit_composition`]: ninguna referencia nueva sin resolver y
/// ningún modelo sustituido sobre un archivo nativo.
///
/// # Errors
/// Se niega si un cambio no está permitido o la composición resultante no es válida.
fn composition_after(
    paths: &Paths,
    target: &str,
    edits: &[compose::CompositionEdit],
) -> Result<String> {
    migrate::ensure(paths)?;
    let policy = target == profile::POLICY_TARGET;
    let mut text = editable_text(paths, target)?;
    if !compose::is_composition(&text) {
        // Un perfil del esquema 1 se convierte primero (sus piezas van al catálogo).
        save_composition_text(paths, target, &text)?;
        text = editable_text(paths, target)?;
    }
    let mut comp = compose::parse(&text, std::path::Path::new("<perfil>"))?;
    // Un cambio nunca deja una referencia a una pieza que no se puede resolver: antes se
    // guardaba y la pieza simplemente no aparecía en el lienzo.
    let before = missing_pieces(paths, policy, &comp).unwrap_or_default();
    for edit in edits {
        let edit = if policy {
            into_policy(paths, edit)?
        } else {
            edit.clone()
        };
        if let compose::CompositionEdit::SetModel {
            name,
            provider,
            model,
            effort,
        } = &edit
            && (model.is_some() || effort.is_some())
        {
            piece::refuse_native_model(paths, policy, &comp, name, *provider)?;
        }
        comp.edit(&edit)?;
    }
    if let Some(note) = missing_pieces(paths, policy, &comp)?
        .into_iter()
        .find(|n| !before.contains(n))
    {
        return Err(Error::Refused(note));
    }
    compose::to_toml(&comp)
}

/// Guarda el texto de la composición de un perfil o de la política.
fn save_composition_text(paths: &Paths, target: &str, text: &str) -> Result<()> {
    if target == profile::POLICY_TARGET {
        profile::save_policy_text(paths, text)
    } else {
        profile::save_text(paths, target, text)
    }
}

/// Lee una pieza del catálogo que le corresponde en `target` (un perfil o `@policy`) con sus
/// archivos, su uso y quién más la usa (`docs/spec/20-vista-pieza.md`).
///
/// # Errors
/// Se niega si el nombre no es válido, el perfil no existe o la pieza no está en el catálogo.
pub fn read_piece(
    paths: &Paths,
    target: &str,
    kind: compose::PieceKind,
    name: &str,
) -> Result<piece::PieceDoc> {
    migrate::ensure(paths)?;
    piece::read(paths, target, kind, name)
}

/// Campos de la cabecera y cuerpo de un archivo de pieza. Nunca falla: una cabecera ilegible
/// se informa en [`piece::FieldsReport::error`].
pub fn piece_fields(
    format: piece::FileFormat,
    body_key: Option<&str>,
    text: &str,
) -> piece::FieldsReport {
    piece::fields(format, body_key, text)
}

/// Texto de un archivo de pieza con la clave `key` cambiada (`None` la quita), conservando el
/// resto del archivo.
///
/// # Errors
/// Se niega si la cabecera es ilegible, el formato no tiene cabecera o la clave no se puede
/// escribir.
pub fn patch_piece_text(
    format: piece::FileFormat,
    body_key: Option<&str>,
    text: &str,
    key: &str,
    value: Option<&piece::FieldValue>,
) -> Result<String> {
    piece::patch(format, body_key, text, key, value)
}

/// Texto de un archivo de pieza con el cuerpo sustituido y la cabecera intacta.
///
/// # Errors
/// Se niega si la cabecera es ilegible o el archivo TOML no tiene clave de cuerpo.
pub fn set_piece_body(
    format: piece::FileFormat,
    body_key: Option<&str>,
    text: &str,
    body: &str,
) -> Result<String> {
    piece::set_body(format, body_key, text, body)
}

/// Guarda los archivos de una pieza y, en la misma operación, los cambios de «En este perfil»
/// (`edits`): valida, comprueba que no cambiaron desde que se leyeron (salvo `force`),
/// respalda y escribe todo o nada.
///
/// # Errors
/// Se niega si la pieza es de solo lectura en `target`, un archivo no es válido o un id no
/// pertenece a la pieza.
pub fn save_piece(
    paths: &Paths,
    target: &str,
    kind: compose::PieceKind,
    name: &str,
    writes: &[piece::PieceWrite],
    edits: &[compose::CompositionEdit],
    force: bool,
) -> Result<piece::PieceSaveOutcome> {
    migrate::ensure(paths)?;
    // Orden: primero la pieza (solo lectura, ids, archivos, huellas), después «En este perfil»
    // y solo entonces se escribe. Un guardado rechazado no deja efectos (ni copias al catálogo
    // corporativo ni conversiones del perfil); si falla la composición tras escribir los
    // archivos, se restauran.
    let prepared = piece::prepare(paths, target, kind, name, writes, force)?;
    if let Some(stale) = prepared.stale() {
        return Ok(stale);
    }
    let next = if edits.is_empty() {
        None
    } else {
        Some(composition_after(paths, target, edits)?)
    };
    piece::commit(paths, prepared, || match &next {
        Some(text) => save_composition_text(paths, target, text),
        None => Ok(()),
    })
}

/// Adapta una conexión a la política corporativa. La política solo se resuelve con el
/// catálogo de su corporativo (así viaja completa al exportarla): una pieza del catálogo
/// personal se copia a él, salvo que ya tenga una con ese nombre, y la referencia queda como
/// propia de la política.
fn into_policy(paths: &Paths, edit: &compose::CompositionEdit) -> Result<compose::CompositionEdit> {
    let mut next = edit.clone();
    if let compose::CompositionEdit::Connect {
        kind,
        name,
        corporate,
        ..
    } = &mut next
    {
        if !*corporate {
            copy_piece(
                &profile::personal_catalog(paths),
                &profile::corporate_catalog(paths),
                *kind,
                name,
            )?;
        }
        *corporate = false;
    }
    Ok(next)
}

/// Copia una pieza del catálogo personal al del corporativo activo si este aún no la tiene,
/// sin conectarla. Se usa antes de pedir al asistente que la conecte a la política, para que
/// su propuesta se pueda resolver.
///
/// # Errors
/// Se niega si no hay corporativo activo, el nombre no es válido o la pieza no existe.
pub fn copy_to_corporate_catalog(
    paths: &Paths,
    kind: compose::PieceKind,
    name: &str,
) -> Result<()> {
    if paths.active_corporate().is_none() {
        return Err(Error::Refused(
            pick(
                "no hay corporativo activo",
                "there is no active corporate profile",
            )
            .into(),
        ));
    }
    copy_piece(
        &profile::personal_catalog(paths),
        &profile::corporate_catalog(paths),
        kind,
        name,
    )
}

/// Copia una pieza de un catálogo a otro si el destino aún no la tiene.
///
/// # Errors
/// Se niega si el nombre no es válido o la pieza no está en el catálogo de origen.
fn copy_piece(
    from: &catalog::Catalog,
    to: &catalog::Catalog,
    kind: compose::PieceKind,
    name: &str,
) -> Result<()> {
    use compose::PieceKind;
    if !layer::is_kebab_case(name) {
        return Err(Error::Refused(tr!(
            "«{name}» no es un nombre de pieza válido",
            "“{name}” is not a valid piece name"
        )));
    }
    let (source, dest) = match kind {
        PieceKind::Skill => (from.skill_dir(name), to.skill_dir(name)),
        PieceKind::Agent => (from.agent_dir(name), to.agent_dir(name)),
        PieceKind::Mcp => (from.mcp_file(name), to.mcp_file(name)),
        PieceKind::Hook => (from.hook_dir(name), to.hook_dir(name)),
        PieceKind::Instructions => (from.instructions_file(name), to.instructions_file(name)),
    };
    if dest.exists() {
        return Ok(());
    }
    if source.is_dir() {
        return fsutil::copy_dir(&source, &dest);
    }
    if !source.is_file() {
        return Err(Error::Refused(tr!(
            "«{name}» no está en tu catálogo",
            "“{name}” is not in your catalog"
        )));
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| Error::io(parent, e))?;
    }
    std::fs::copy(&source, &dest).map_err(|e| Error::io(&source, e))?;
    Ok(())
}

/// Piezas que una composición referencia y no se pueden resolver (notas «Falta …»).
fn missing_pieces(paths: &Paths, policy: bool, comp: &compose::Composition) -> Result<Vec<String>> {
    let text = compose::to_toml(comp)?;
    let origin = std::path::Path::new("<perfil>");
    let layer = if policy {
        profile::parse_policy_text(paths, &text, origin)?
    } else {
        profile::parse_profile_text(paths, &text, origin)?
    };
    Ok(layer
        .notes
        .into_iter()
        .filter(|n| n.missing.is_some())
        .map(|n| n.text)
        .collect())
}

/// Valida el texto de una capa sin guardarlo (esquema 1 o composición). Devuelve la lista
/// de problemas.
pub fn validate_layer_text(paths: &Paths, text: &str, origin: Origin) -> Vec<String> {
    match parse_target_text(paths, target_of(origin), text) {
        Ok(_) => Vec::new(),
        Err(err) => vec![err.to_string()],
    }
}

/// Destino que corresponde a una capa: la política o un perfil personal cualquiera.
fn target_of(origin: Origin) -> &'static str {
    match origin {
        Origin::Corporate => profile::POLICY_TARGET,
        Origin::Personal => "",
    }
}

/// Interpreta el texto de un perfil (`target` personal) o de la política (`@policy`), en
/// esquema 1 o como composición resuelta con su catálogo.
///
/// # Errors
/// Devuelve error si no es válido.
pub fn parse_target_text(paths: &Paths, target: &str, text: &str) -> Result<layer::Layer> {
    let path = std::path::Path::new("<propuesta>");
    if target == profile::POLICY_TARGET {
        profile::parse_policy_text(paths, text, path)
    } else {
        profile::parse_profile_text(paths, text, path)
    }
}

/// Agente que se propone para revisar una skill (spec 24, 4.8).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReviewerChoice {
    /// Agente instalado que se usaría, si hay alguno.
    pub agent: Option<Provider>,
    /// Si lo fija la política.
    pub locked: bool,
    /// Revisor fijado por la política que no está instalado: no se cambia por otro.
    pub missing: Option<Provider>,
}

/// Elige el agente que revisa skills. El primero que exista de: el revisor de «Ajustes», el
/// agente por defecto del asistente, el último usado y el primero instalado. Es el mismo orden
/// en la cuarentena y en la revisión automática al importar.
///
/// # Errors
/// Devuelve error si los ajustes o alguna capa no se pueden leer.
pub fn reviewer_choice(paths: &Paths) -> Result<ReviewerChoice> {
    let security = security(paths)?;
    let installed = |provider: &Provider| AgentCommand::locate(*provider, paths).is_ok();
    let locked = security.locked.iter().any(|field| field == "reviewer");
    if locked && let Some(fixed) = security.reviewer {
        let present = installed(&fixed);
        return Ok(ReviewerChoice {
            agent: present.then_some(fixed),
            locked,
            missing: (!present).then_some(fixed),
        });
    }
    let layers = load_layers(paths)?;
    let assistant = merge::merge(layers.corporate.as_ref(), layers.personal.as_ref()).assistant;
    let agent = security
        .reviewer
        .into_iter()
        .chain(assistant.agent.map(|a| a.value))
        .chain(Settings::load(paths)?.last_agent)
        .chain(Provider::ALL)
        .find(installed);
    Ok(ReviewerChoice {
        agent,
        locked,
        missing: None,
    })
}

/// Agente que revisa las importaciones según la seguridad efectiva, si está activado.
fn reviewer_agent(security: &EffectiveSecurity, paths: &Paths) -> Option<AgentCommand> {
    if !security.agent_review {
        return None;
    }
    let provider = reviewer_choice(paths).ok()?.agent?;
    AgentCommand::locate(provider, paths).ok()
}

/// Importa skills o un plugin con todas las capas de validación, incluida la revisión con
/// agente si los ajustes de seguridad la activan.
///
/// # Errors
/// Devuelve error si el origen no se puede leer o no contiene skills.
pub fn import_skills(
    paths: &Paths,
    source: &ImportSource,
    options: &ImportOptions,
    cancel: &Cancel,
) -> Result<ImportReport> {
    let security = security(paths)?;
    let agent = reviewer_agent(&security, paths);
    let review = |dir: &std::path::Path, findings: &[scan::ScanFinding]| match &agent {
        Some(agent) => ai::review_skill(agent, dir, findings, paths, cancel),
        None => Err(Error::Refused(
            pick("no hay agente disponible", "no agent is available").into(),
        )),
    };
    let reviewer: Option<library::Reviewer> = if agent.is_some() { Some(&review) } else { None };
    let fetch = |url: &str| fetch_unless_cancelled(url, cancel);
    library::import_with(paths, source, options, &security, reviewer, &fetch)
}

/// Descarga `url` salvo que se haya cancelado: una carpeta son muchas descargas seguidas.
fn fetch_unless_cancelled(url: &str, cancel: &Cancel) -> Result<Vec<u8>> {
    if cancel.is_cancelled() {
        return Err(Error::Refused(
            pick("descarga cancelada", "download cancelled").into(),
        ));
    }
    github::download(url)
}

/// Comprueba en GitHub si hay versiones nuevas (ver [`updates::outdated`]).
///
/// # Errors
/// Devuelve error si el índice de la biblioteca no se puede leer.
pub fn outdated_skills(paths: &Paths) -> Result<Vec<updates::UpdateStatus>> {
    updates::outdated(paths, &github::download)
}

/// Trae la versión actual de una skill importada de GitHub (ver [`updates::update`]), con las
/// mismas capas de validación que una importación. `commit` es la versión que se enseñó en la
/// vista previa.
///
/// # Errors
/// Devuelve error si no viene de GitHub, no se puede descargar o tiene cambios propios.
pub fn update_skill(
    paths: &Paths,
    scope: library::Scope,
    name: &str,
    mode: updates::Mode,
    commit: Option<&str>,
    cancel: &Cancel,
) -> Result<updates::UpdateReport> {
    let security = security(paths)?;
    let agent = reviewer_agent(&security, paths);
    let review = |dir: &std::path::Path, findings: &[scan::ScanFinding]| match &agent {
        Some(agent) => ai::review_skill(agent, dir, findings, paths, cancel),
        None => Err(Error::Refused(
            pick("no hay agente disponible", "no agent is available").into(),
        )),
    };
    let reviewer: Option<library::Reviewer> = if agent.is_some() { Some(&review) } else { None };
    let fetch = |url: &str| fetch_unless_cancelled(url, cancel);
    updates::update(
        paths, scope, name, mode, commit, &security, reviewer, &fetch,
    )
}

/// Pide a un agente que resuma los riesgos de actualizar una skill (spec 24, 4.9). Solo es un
/// informe: no instala nada. `commit` es la versión que se enseñó en la vista previa.
///
/// # Errors
/// Devuelve error si la versión no se puede descargar o el agente falla.
pub fn explain_update(
    paths: &Paths,
    scope: library::Scope,
    name: &str,
    commit: &str,
    provider: Provider,
    cancel: &Cancel,
) -> Result<ai::AgentReview> {
    let agent = AgentCommand::locate(provider, paths)?;
    let fetch = |url: &str| fetch_unless_cancelled(url, cancel);
    let report = updates::update(
        paths,
        scope,
        name,
        updates::Mode::Preview,
        Some(commit),
        &security(paths)?,
        None,
        &fetch,
    )?;
    remember_agent(paths, provider);
    ai::explain_update(&agent, &report, paths, cancel)
}

/// Importa un paquete `.reins` con las mismas capas de validación.
///
/// `allow_downgrade` autoriza reemplazar la política por una versión anterior.
///
/// # Errors
/// Devuelve error si el paquete no es válido o es una degradación no autorizada.
pub fn import_bundle(
    paths: &Paths,
    file: &std::path::Path,
    allow_downgrade: bool,
    cancel: &Cancel,
) -> Result<bundle::BundleImport> {
    let security = security(paths)?;
    let agent = reviewer_agent(&security, paths);
    let review = |dir: &std::path::Path, findings: &[scan::ScanFinding]| match &agent {
        Some(agent) => ai::review_skill(agent, dir, findings, paths, cancel),
        None => Err(Error::Refused(
            pick("no hay agente disponible", "no agent is available").into(),
        )),
    };
    let reviewer: Option<library::Reviewer> = if agent.is_some() { Some(&review) } else { None };
    bundle::import(paths, file, &security, reviewer, allow_downgrade)
}

/// Pide a un agente que revise un elemento en cuarentena y guarda su opinión.
///
/// # Errors
/// Devuelve error si el elemento no existe o el agente falla.
pub fn review_quarantined(
    paths: &Paths,
    id: &str,
    provider: Provider,
    cancel: &Cancel,
) -> Result<ai::AgentReview> {
    let index = library::load_index(paths)?;
    let item = index.quarantine.get(id).ok_or_else(|| {
        Error::Refused(tr!(
            "no hay nada en cuarentena con el id «{id}»",
            "there is nothing in quarantine with the id “{id}”"
        ))
    })?;
    let agent = AgentCommand::locate(provider, paths)?;
    remember_agent(paths, provider);
    let review = ai::review_skill(
        &agent,
        &library::quarantine_dir(paths, id),
        &item.findings,
        paths,
        cancel,
    )?;
    library::set_review(paths, id, review.clone())?;
    Ok(review)
}

/// Pide a un agente una propuesta de limpieza para un elemento en cuarentena y la guarda.
///
/// # Errors
/// Devuelve error si el elemento no existe o el agente falla.
pub fn propose_cleanup(
    paths: &Paths,
    id: &str,
    provider: Provider,
    goal: &str,
    cancel: &Cancel,
) -> Result<ai::CleanupProposal> {
    let index = library::load_index(paths)?;
    let item = index.quarantine.get(id).ok_or_else(|| {
        Error::Refused(tr!(
            "no hay nada en cuarentena con el id «{id}»",
            "there is nothing in quarantine with the id “{id}”"
        ))
    })?;
    let agent = AgentCommand::locate(provider, paths)?;
    remember_agent(paths, provider);
    let proposal = ai::propose_cleanup(
        &agent,
        &library::quarantine_dir(paths, id),
        &item.findings,
        goal,
        paths,
        cancel,
    )?;
    library::set_cleanup(paths, id, Some(proposal.clone()))?;
    Ok(proposal)
}

/// Pide al asistente un perfil completo con el cambio descrito.
///
/// # Errors
/// Devuelve error si el perfil no existe o el agente falla.
pub fn propose_profile(
    paths: &Paths,
    profile_id: &str,
    request: &str,
    provider: Provider,
    cancel: &Cancel,
) -> Result<ai::ProfileProposal> {
    let current = editable_text(paths, profile_id)?;
    let agent = AgentCommand::locate(provider, paths)?;
    remember_agent(paths, provider);
    ai::propose_profile(&agent, &current, request, &detected(paths), paths, cancel)
}

/// Conversación con el asistente sobre un perfil o sobre la política (`@policy`).
///
/// `base` es el perfil en discusión (la última propuesta sin guardar); si falta, se usa
/// el guardado.
///
/// # Errors
/// Devuelve error si el mensaje está vacío (sin texto ni imágenes: no se gasta una llamada
/// al agente), si el perfil no existe o si el agente falla.
#[allow(clippy::too_many_arguments)]
pub fn chat_profile(
    paths: &Paths,
    profile_id: &str,
    base: Option<&str>,
    history: &[ai::ChatTurn],
    message: &str,
    attachments: &ChatAttachments,
    provider: Provider,
    cancel: &Cancel,
) -> Result<ai::ChatReply> {
    if message.trim().is_empty() && attachments.images.is_empty() {
        return Err(Error::Refused(
            pick(
                "la petición está vacía: escribe qué quieres cambiar o preguntar",
                "the request is empty: write what you want to change or ask",
            )
            .into(),
        ));
    }
    let saved = editable_text(paths, profile_id)?;
    let base = base.unwrap_or(&saved);
    let recent: Vec<&str> = std::iter::once(message)
        .chain(history.iter().rev().take(4).map(|t| t.text.as_str()))
        .collect();
    let editables = actions::editables(paths, profile_id)?;
    let AssistantInput {
        harness,
        conflicts,
        evidence,
        gone,
    } = assistant_input(paths, profile_id, &editables, attachments)?;
    if gone && attachments.rejected.is_none() {
        // Lo que se pidió resolver ya no existe: no se gasta una llamada.
        return Ok(ai::ChatReply::resolved(provider));
    }
    let agent = AgentCommand::locate(provider, paths)?;
    remember_agent(paths, provider);
    // El agente recibe el contenido de las piezas de los problemas adjuntos y, si se habla de
    // conflictos, el de las implicadas: sin él no puede proponer el cambio exacto y tiende a
    // suponer que no son de Reins.
    let mut priority = evidence.subjects.clone();
    if talks_about_conflicts(&recent) {
        priority.extend(conflicts.iter().flat_map(|c| c.subjects.iter().cloned()));
    }
    let foreign = !evidence.sources.is_empty();
    let mut evidence_text = evidence.text;
    if let Some(rejected) = &attachments.rejected {
        let mut rejected = rejected.clone();
        evidence::recheck_files(&mut rejected.files, &editables);
        let problems: Vec<String> = rejected
            .text
            .iter()
            .filter_map(|text| proposal_problem(paths, profile_id, &saved, text))
            .collect();
        evidence_text.push_str(&evidence::rejected_text(&rejected, &problems));
    }
    let actions_context = actions::context(paths, profile_id, editables, &recent, &priority)?;
    let assistant = actions::assistant_for(paths, profile_id)?;
    let context = ai::ChatContext {
        skills: attachments
            .skills
            .iter()
            .map(|name| skill_location(paths, name))
            .collect::<Result<_>>()?,
        web: attachments.web,
        images: attachments.images.clone(),
        harness: Some(harness),
        evidence: evidence_text,
        actions: actions_context,
    };
    let mut reply = ai::chat_profile(
        &agent,
        &saved,
        base,
        history,
        message,
        &context,
        &detected(paths),
        paths,
        cancel,
    )?;
    // La propuesta se valida con el esquema del destino (una composición se resuelve con su
    // catálogo); el agente solo ve el texto.
    if let Some(proposal) = reply.proposal.as_mut() {
        match parse_target_text(paths, profile_id, &proposal.text) {
            Ok(proposed) => {
                proposal.problems.clear();
                proposal.changes = parse_target_text(paths, profile_id, &saved)
                    .map(|before| changes::between(&before, &proposed))
                    .unwrap_or_default();
            }
            Err(err) => proposal.problems = vec![err.to_string()],
        }
        if let Some(why) = redact::mark_problem(Some(&saved), &proposal.text) {
            proposal
                .problems
                .push(tr!("el perfil {why}", "the profile {why}"));
        }
    }
    // Los permisos y la existencia de lo que nombran las acciones los comprueba el núcleo.
    if let Some(proposal) = reply.proposal.as_mut()
        && !assistant.allows(layer::Permission::Profile)
    {
        proposal.problems.push(
            pick(
                "el permiso «profile» está desactivado",
                "the permission “profile” is turned off",
            )
            .into(),
        );
    }
    actions::review_actions(paths, &mut reply.actions)?;
    reply.denied = denied(&assistant, &reply);
    // El contenido ajeno puede intentar dar órdenes al agente: lo que salga de él, y sacar algo
    // de la cuarentena, siempre lo confirma una persona (spec 24, 7).
    let approves = (reply.actions.iter())
        .any(|a| matches!(a.action, Some(actions::Action::ApproveQuarantined { .. })));
    reply.foreign = foreign;
    reply.confirm = assistant.keeps(layer::Guarantee::Confirm) || foreign || approves;
    // El análisis lo hace el núcleo, no el agente: es determinista y no depende del modelo.
    if let Some(proposal) = reply.proposal.as_ref().filter(|p| p.problems.is_empty()) {
        match analyze_proposal(paths, profile_id, &proposal.text) {
            Ok(analysis) => reply.analysis = Some(analysis),
            Err(err) => reply.analysis_error = Some(err.to_string()),
        }
    }
    Ok(reply)
}

/// Problema del texto propuesto para `target`, si lo tiene.
fn proposal_problem(paths: &Paths, target: &str, saved: &str, text: &str) -> Option<String> {
    match parse_target_text(paths, target, text) {
        Err(err) => Some(err.to_string()),
        Ok(_) => redact::mark_problem(Some(saved), text),
    }
}

/// Permisos y garantías que impiden guardar lo que propone `reply`.
fn denied(assistant: &merge::EffectiveAssistant, reply: &ai::ChatReply) -> Vec<ai::Denied> {
    let mut needed: std::collections::BTreeSet<layer::Permission> =
        reply.files.iter().map(|f| f.area.permission()).collect();
    if reply.proposal.is_some() {
        needed.insert(layer::Permission::Profile);
    }
    let mut out = Vec::new();
    for action in reply.actions.iter().filter_map(|a| a.action.as_ref()) {
        match action.permission() {
            Some(permission) => {
                needed.insert(permission);
            }
            None if assistant.keeps(layer::Guarantee::HideSecrets) && out.is_empty() => {
                out.push(ai::Denied {
                    id: "hide_secrets".into(),
                    locked: (assistant.guarantees.get(&layer::Guarantee::HideSecrets))
                        .is_some_and(|s| s.origin == Origin::Corporate),
                });
            }
            None => {}
        }
    }
    out.extend(
        (needed.into_iter())
            .filter(|p| !assistant.allows(*p))
            .map(|p| ai::Denied {
                id: p.id().into(),
                locked: (assistant.permissions.get(&p))
                    .is_some_and(|s| s.origin == Origin::Corporate),
            }),
    );
    out
}

/// Lo que se enviaría al agente para los problemas adjuntos, para enseñarlo antes («Ver lo que
/// se envía»).
///
/// # Errors
/// Devuelve error si alguna capa, el estado o el almacén no se pueden leer.
pub fn assistant_evidence(
    paths: &Paths,
    target: &str,
    attachments: &ChatAttachments,
) -> Result<evidence::Evidence> {
    let editables = actions::editables(paths, target)?;
    Ok(assistant_input(paths, target, &editables, attachments)?.evidence)
}

/// Analiza una propuesta para `target` (un perfil o `@policy`) sin escribir nada: archivos
/// que cambiarían, conflictos resueltos, introducidos o que siguen, seguridad de las skills
/// nuevas o cambiadas y reglas activas (`docs/spec/09-asistente.md`).
///
/// # Errors
/// Devuelve error si la propuesta no es un perfil válido o alguna capa guardada no lo es.
pub fn analyze_proposal(
    paths: &Paths,
    target: &str,
    proposed_text: &str,
) -> Result<analysis::ProposalAnalysis> {
    analyze_proposal_with(paths, target, proposed_text, detect::detect(paths))
}

/// Igual que [`analyze_proposal`] con una detección ya hecha (útil en pruebas).
///
/// # Errors
/// Igual que [`analyze_proposal`].
pub fn analyze_proposal_with(
    paths: &Paths,
    target: &str,
    proposed_text: &str,
    detections: Vec<Detection>,
) -> Result<analysis::ProposalAnalysis> {
    let proposed = parse_target_text(paths, target, proposed_text)?;
    let problems = layer::check(&proposed);
    if !problems.is_empty() {
        return Err(Error::Refused(tr!(
            "la propuesta no es válida: {}",
            "the proposal is not valid: {}",
            problems.join("; ")
        )));
    }
    let base = load_layers(paths)?;
    let policy = target == profile::POLICY_TARGET;
    let saved = if policy {
        base.corporate.clone()
    } else {
        Some(profile::load(paths, target)?)
    };
    let current_layers = if policy {
        base.clone()
    } else {
        Layers {
            corporate: base.corporate.clone(),
            personal: saved.clone(),
            active_profile: Some(target.to_string()),
        }
    };
    let mut proposed_layers = current_layers.clone();
    if policy {
        proposed_layers.corporate = Some(proposed.clone());
    } else {
        proposed_layers.personal = Some(proposed.clone());
    }
    let current = context_from(paths, detections.clone(), current_layers)?;
    let next = context_from(paths, detections, proposed_layers)?;
    let current_plan = plan::build(
        current.effective.clone(),
        current.providers.clone(),
        paths,
        &current.state,
        current.findings.clone(),
    )?;
    let next_plan = plan::build(
        next.effective.clone(),
        next.providers.clone(),
        paths,
        &next.state,
        next.findings.clone(),
    )?;
    let (resolved, introduced, remaining) =
        analysis::compare_conflicts(&current.conflicts, &next.conflicts);
    let settings = security(paths)?;
    let before = saved.map(|l| l.skills).unwrap_or_default();
    let security = proposed
        .skills
        .iter()
        .filter(|skill| !before.contains(skill))
        .map(|skill| skill_security(paths, skill, &settings))
        .collect::<Result<Vec<_>>>()?;
    Ok(analysis::ProposalAnalysis {
        hypothetical: !policy && base.active_profile.as_deref() != Some(target),
        files: analysis::file_impacts(&current_plan.ops, &next_plan.ops),
        resolved,
        introduced,
        remaining,
        security,
        overridden: next.effective.overrides.clone(),
        rules: next.effective.assistant.active_rules().cloned().collect(),
    })
}

/// Seguridad de una skill declarada: cuarentena (sus hallazgos), biblioteca o carpeta
/// externa (se vuelve a analizar) o «sin analizar» si todavía no se importó.
fn skill_security(
    paths: &Paths,
    skill: &layer::Skill,
    settings: &EffectiveSecurity,
) -> Result<analysis::SkillSecurity> {
    let report = |state: &str, findings: Vec<scan::ScanFinding>| analysis::SkillSecurity {
        name: skill.name.clone(),
        state: state.to_string(),
        needs_decision: analysis::needs_decision(&findings),
        findings,
    };
    if let Some(path) = skill.path.as_ref().filter(|p| p.is_dir()) {
        return Ok(report(
            pick("carpeta externa", "external folder"),
            scan::scan_dir(path, settings)?,
        ));
    }
    let index = library::load_index(paths)?;
    if let Some(item) = index.quarantine.values().find(|q| q.name == skill.name) {
        return Ok(report(
            pick("en cuarentena", "in quarantine"),
            item.findings.clone(),
        ));
    }
    for (scope, state) in [
        (
            Scope::Personal,
            pick("en la biblioteca personal", "in the personal library"),
        ),
        (
            Scope::Corporate,
            pick("en la biblioteca de la política", "in the policy library"),
        ),
    ] {
        let dir = library::skill_dir(paths, scope, &skill.name);
        if dir.is_dir() {
            return Ok(report(state, scan::scan_dir(&dir, settings)?));
        }
    }
    Ok(report(
        pick(
            "sin analizar: impórtala primero",
            "not scanned: import it first",
        ),
        Vec::new(),
    ))
}

/// Conflictos actuales de la configuración efectiva.
///
/// # Errors
/// Devuelve error si una capa o el estado no son válidos.
pub fn conflicts(paths: &Paths) -> Result<Vec<conflicts::Conflict>> {
    Ok(context(paths, detect::detect(paths))?.conflicts)
}

/// Lo que el núcleo reúne para un mensaje del asistente.
struct AssistantInput {
    harness: ai::HarnessContext,
    conflicts: Vec<conflicts::Conflict>,
    evidence: evidence::Evidence,
    /// Se pidió resolver algún problema y ya no existe ninguno.
    gone: bool,
}

/// Contexto del harness que acompaña a cada mensaje del asistente: política en vigor,
/// valores anulados, reglas activas, conflictos y demás problemas, instrucciones combinadas y
/// lo ajeno que ya existe en cada cliente (`docs/spec/09-asistente.md`, «Contexto que recibe el
/// agente»), más la evidencia de los problemas adjuntos.
fn assistant_input(
    paths: &Paths,
    target: &str,
    editables: &[actions::Editable],
    attachments: &ChatAttachments,
) -> Result<AssistantInput> {
    let ctx = context(paths, detect::detect(paths))?;
    let plan = ctx.plan(paths);
    let all = problems::from_context(paths, &ctx, &plan, Some(target), &attachments.probes);
    let requested: Vec<&problems::Problem> = (all.iter())
        .filter(|p| attachments.problems.contains(&p.id))
        .collect();
    let gone = !attachments.problems.is_empty() && requested.is_empty();
    let evidence = evidence::collect(
        paths,
        &ctx,
        plan.as_ref().ok(),
        &all,
        &requested,
        &attachments.probes,
    )?;
    let assistant = &ctx.effective.assistant;
    let mut text = String::new();
    if target == profile::POLICY_TARGET {
        text.push_str(pick(
            "Conversas sobre la POLÍTICA corporativa: sus valores ganan sobre los perfiles.\n",
            "You are discussing the corporate POLICY: its values win over the profiles.\n",
        ));
    } else {
        match profile::load_policy_text(paths)? {
            Some(policy) => text.push_str(&tr!("Política corporativa en vigor (solo lectura; gana sobre el perfil):\n<<<POLITICA\n{policy}\nPOLITICA>>>\n", "Corporate policy in force (read-only; it wins over the \
             profile):\n<<<POLITICA\n{policy}\nPOLITICA>>>\n"
            )),
            None => text.push_str(pick("No hay política corporativa.\n", "There is no corporate policy.\n")),
        }
    }
    if !ctx.effective.overrides.is_empty() {
        text.push_str(pick(
            "Valores del perfil que la política anula:\n",
            "Profile values the policy overrides:\n",
        ));
        for o in &ctx.effective.overrides {
            text.push_str(&tr!(
                "- {}: gana {} (el perfil pedía {})\n",
                "- {}: {} wins (the profile asked for {})\n",
                o.subject,
                o.corporate,
                o.personal
            ));
        }
    }
    let rules: Vec<String> = assistant
        .active_rules()
        .map(|r| {
            let origin = match r.origin {
                Origin::Corporate => pick("política", "policy"),
                Origin::Personal => pick("perfil", "profile"),
            };
            format!("- [{origin}] {}: {}", r.value.name, r.value.text.trim())
        })
        .collect();
    if rules.is_empty() {
        text.push_str(pick(
            "Reglas del asistente: ninguna.\n",
            "Assistant rules: none.\n",
        ));
    } else {
        text.push_str(&tr!(
            "Reglas del asistente que DEBES cumplir:\n{}\n",
            "Assistant rules you MUST follow:\n{}\n",
            rules.join("\n")
        ));
    }
    if ctx.conflicts.is_empty() {
        text.push_str(pick(
            "Conflictos actuales: ninguno.\n",
            "Current conflicts: none.\n",
        ));
    } else {
        text.push_str(pick(
            "Conflictos actuales detectados por Reins (cada pieza indica si la gestiona Reins; las \
de Reins se pueden cambiar con reins-actions):\n",
            "Current conflicts detected by Reins (each piece says whether Reins manages \
             it; Reins' own can be changed with reins-actions):\n",
        ));
        for c in &ctx.conflicts {
            let subjects: Vec<String> = c
                .subjects
                .iter()
                .map(|s| actions::describe_subject(s, editables))
                .collect();
            text.push_str(&tr!(
                "- {} {} Piezas: {}.\n",
                "- {} {} Pieces: {}.\n",
                c.message,
                c.hint,
                subjects.join("; ")
            ));
        }
    }
    text.push_str(&evidence::summary(paths, &all)?);
    for preview in render::instructions_preview(&ctx.effective, &ctx.providers, paths) {
        if preview.text.trim().is_empty() {
            continue;
        }
        // Enteras: el asistente propone cambios sobre ellas y no debe ver solo un fragmento.
        let body = &preview.text;
        text.push_str(&tr!(
            "Instrucciones combinadas que leerá {}:\n<<<INSTRUCCIONES\n{body}\nINSTRUCCIONES>>>\n",
            "Combined instructions {} will \
             read:\n<<<INSTRUCCIONES\n{body}\nINSTRUCCIONES>>>\n",
            resolve::client_name(preview.provider)
        ));
    }
    for inv in &ctx.inventories {
        let foreign = |items: &[inventory::Item]| -> Vec<String> {
            items
                .iter()
                .filter(|i| i.owner == inventory::Owner::External)
                .map(|i| i.name.clone())
                .collect()
        };
        let (agents, skills, mcp) = (
            foreign(&inv.agents),
            foreign(&inv.skills),
            foreign(&inv.mcp),
        );
        if agents.is_empty() && skills.is_empty() && mcp.is_empty() && inv.plugins.is_empty() {
            continue;
        }
        text.push_str(&tr!("Ya existe en {} y Reins no lo gestiona: subagentes [{}], skills [{}], MCP [{}], plugins [{}], eventos con hooks [{}].\n", "Already in {} and not managed by Reins: subagents [{}], skills [{}], MCP \
         [{}], plugins [{}], events with hooks [{}].\n",
            resolve::client_name(inv.provider),
            agents.join(", "),
            skills.join(", "),
            mcp.join(", "),
            inv.plugins.join(", "),
            inv.hooks.join(", ")
        ));
    }
    Ok(AssistantInput {
        harness: ai::HarnessContext {
            text,
            check_security: assistant.checks_security(),
            check_conflicts: assistant.checks_conflicts(),
        },
        conflicts: ctx.conflicts.clone(),
        evidence,
        gone,
    })
}

/// `true` si la conversación reciente pregunta por conflictos o solapes.
fn talks_about_conflicts(texts: &[&str]) -> bool {
    const WORDS: [&str; 10] = [
        "conflict", "solap", "choc", "choque", "interfer", "aviso", "overlap", "clash", "warning",
        "duplicat",
    ];
    texts.iter().any(|text| {
        let text = text.to_lowercase();
        WORDS.iter().any(|w| text.contains(w))
    })
}

/// Lo que la interfaz adjunta a un mensaje del asistente.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct ChatAttachments {
    /// Nombres de skills de la biblioteca o de la cuarentena para que el agente las lea.
    #[serde(default)]
    pub skills: Vec<String>,
    /// Permite leer enlaces y buscar en la web.
    #[serde(default)]
    pub web: bool,
    /// Imágenes adjuntas.
    #[serde(default)]
    pub images: Vec<media::Image>,
    /// Problemas que hay que resolver ([`problems::Problem::id`]). Su contenido lo reúne el
    /// núcleo en ese momento.
    #[serde(default)]
    pub problems: Vec<String>,
    /// Últimos informes de «Probar», que solo viven en quien los pidió.
    #[serde(default)]
    pub probes: Vec<verify::Report>,
    /// Propuesta anterior que no era válida, para que el agente la corrija.
    #[serde(default)]
    pub rejected: Option<evidence::Rejected>,
}

/// Carpeta y estado de una skill por nombre: primero la cuarentena (lo recién importado
/// para revisar), después la biblioteca personal y la de la política.
fn skill_location(paths: &Paths, name: &str) -> Result<(String, std::path::PathBuf, String)> {
    let index = library::load_index(paths)?;
    if let Some(item) = index.quarantine.values().find(|q| q.name == name) {
        return Ok((
            name.to_string(),
            library::quarantine_dir(paths, &item.id),
            pick("en cuarentena", "in quarantine").into(),
        ));
    }
    for (scope, state) in [
        (
            Scope::Personal,
            pick("en la biblioteca personal", "in the personal library"),
        ),
        (
            Scope::Corporate,
            pick("en la biblioteca de la política", "in the policy library"),
        ),
    ] {
        let dir = library::skill_dir(paths, scope, name);
        if dir.is_dir() {
            return Ok((name.to_string(), dir, state.into()));
        }
    }
    Err(Error::Refused(tr!(
        "no encuentro la skill «{name}»",
        "cannot find the skill “{name}”"
    )))
}

/// «Probar»: compara lo que `provider` dice tener cargado con lo que declara Reins.
///
/// # Errors
/// Devuelve error si las capas no son válidas o el agente falla.
pub fn verify(paths: &Paths, provider: Provider, cancel: &Cancel) -> Result<verify::Report> {
    let layers = load_layers(paths)?;
    let mut effective = merge::merge(layers.corporate.as_ref(), layers.personal.as_ref());
    resolve_skill_paths(&mut effective, paths);
    verify::run(paths, &effective, provider, cancel)
}

/// Prueba real de delegación (ver [`verify::delegation`]).
///
/// # Errors
/// Devuelve error si el cliente falla o se cancela.
pub fn verify_delegation(
    paths: &Paths,
    provider: Provider,
    target: verify::DelegationTarget,
    cancel: &Cancel,
) -> Result<verify::DelegationReport> {
    // El contrato del subagente probado (si lo tiene) también se comprueba en la respuesta.
    let contract = match &target {
        verify::DelegationTarget::Agent(name) => {
            let layers = load_layers(paths)?;
            let effective = merge::merge(layers.corporate.as_ref(), layers.personal.as_ref());
            effective
                .agents
                .iter()
                .find(|a| &a.value.name == name)
                .and_then(|a| a.value.contract.clone())
        }
        _ => None,
    };
    verify::delegation(paths, provider, target, contract.as_ref(), cancel)
}

/// Vista previa de las instrucciones combinando la política y el perfil. `draft` sustituye
/// a la capa que se está editando (`@policy` o un perfil) sin guardarla.
///
/// # Errors
/// Devuelve error si alguna capa guardada no es válida.
pub fn instructions_preview(
    paths: &Paths,
    draft: Option<(&str, &Layer)>,
) -> Result<Vec<render::InstructionsPreview>> {
    let mut layers = load_layers(paths)?;
    if let Some((id, layer)) = draft {
        if id == profile::POLICY_TARGET {
            layers.corporate = Some(layer.clone());
        } else {
            layers.personal = Some(layer.clone());
        }
    }
    let effective = merge::merge(layers.corporate.as_ref(), layers.personal.as_ref());
    Ok(render::instructions_preview(
        &effective,
        &Provider::ALL,
        paths,
    ))
}

/// Texto de un perfil o de la política, para el asistente.
fn editable_text(paths: &Paths, id: &str) -> Result<String> {
    if id == profile::POLICY_TARGET {
        return profile::load_policy_text(paths)?.ok_or_else(|| {
            Error::Refused(
                pick(
                    "no hay política corporativa",
                    "there is no corporate policy",
                )
                .into(),
            )
        });
    }
    profile::load_text(paths, id)
}

/// Providers con el CLI instalado.
fn detected(paths: &Paths) -> Vec<Provider> {
    detect::detect(paths)
        .iter()
        .filter(|d| d.detected())
        .map(|d| d.provider)
        .collect()
}

/// Estado completo de las variables de entorno.
///
/// # Errors
/// Devuelve error si una capa, los ajustes o el almacén no son válidos.
pub fn env_status(paths: &Paths) -> Result<env::EnvStatus> {
    let layers = load_layers(paths)?;
    let mut effective = merge::merge(layers.corporate.as_ref(), layers.personal.as_ref());
    resolve_skill_paths(&mut effective, paths);
    env::status(paths, &effective)
}

/// Descubre la configuración existente para adoptarla.
///
/// # Errors
/// Devuelve error si un archivo nativo no se puede interpretar.
pub fn discover(paths: &Paths, corporate_prefix: Option<&str>) -> Result<adopt::Discovery> {
    adopt::discover(paths, corporate_prefix)
}

/// Adopta la configuración existente según las decisiones.
///
/// # Errors
/// Devuelve error si no se pueden escribir el perfil, la política o el estado.
pub fn adopt(paths: &Paths, request: &adopt::AdoptRequest) -> Result<adopt::AdoptReport> {
    adopt::apply(paths, request, &detect::detect(paths))
}

/// Recuerda el último agente elegido (no es crítico si falla).
fn remember_agent(paths: &Paths, provider: Provider) {
    if let Ok(mut settings) = Settings::load(paths) {
        settings.last_agent = Some(provider);
        let _ = settings.save(paths);
    }
}
