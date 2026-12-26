//! Traducción de la configuración efectiva al contenido nativo de cada provider.
//!
//! El resultado es una lista de [`Target`]: qué debe existir y dónde. Solo lee los archivos
//! nativos que el perfil referencia (subagentes e instrucciones); el módulo `plan` compara
//! estos destinos con lo que hay en disco.

use crate::i18n::{generated, pick};
use crate::tr;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value as Json, json};

use crate::layer::{Agent, Effort, Hook, Mcp, McpType, Origin, Provider, supports_hook_event};
use crate::merge::Effective;
use crate::paths::Paths;
use crate::state::{TargetKind, target_id};
use crate::validate::{Cause, Finding, Level};

/// Contenido deseado de un destino.
#[derive(Debug, Clone, PartialEq)]
pub enum Desired {
    /// Archivo completo.
    File(String),
    /// Enlace simbólico hacia esta ruta.
    Symlink(PathBuf),
    /// Valor de una entrada JSON.
    Json(Json),
    /// Valor de una entrada TOML (representado como JSON).
    Toml(Json),
    /// Contenido del bloque de instrucciones.
    Block(String),
    /// Elemento propio dentro de una lista JSON compartida (por ejemplo, un grupo de hooks).
    JsonItem(Json),
}

impl Desired {
    /// Clase de destino correspondiente.
    pub fn kind(&self) -> TargetKind {
        match self {
            Desired::File(_) => TargetKind::File,
            Desired::Symlink(_) => TargetKind::Symlink,
            Desired::Json(_) => TargetKind::JsonEntry,
            Desired::Toml(_) => TargetKind::TomlEntry,
            Desired::Block(_) => TargetKind::Block,
            Desired::JsonItem(_) => TargetKind::JsonArrayItem,
        }
    }

    /// Representación canónica usada para comparar y calcular huellas.
    pub fn canonical(&self) -> String {
        match self {
            Desired::File(text) | Desired::Block(text) => text.clone(),
            Desired::Symlink(path) => crate::fsutil::link_text(path),
            Desired::Json(value) | Desired::Toml(value) | Desired::JsonItem(value) => {
                value.to_string()
            }
        }
    }
}

/// Algo que Reins quiere que exista en un provider.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// Provider de destino.
    pub provider: Provider,
    /// Archivo afectado.
    pub path: PathBuf,
    /// Ruta de claves dentro del archivo. En un elemento de lista, el último segmento es
    /// el nombre del elemento y el resto es la ruta de la lista.
    pub key: Vec<String>,
    /// Contenido deseado.
    pub desired: Desired,
    /// Si puede reemplazar un valor existente que no es de Reins (valores simples).
    pub takeover: bool,
    /// Descripción legible.
    pub label: String,
}

impl Target {
    /// Identificador estable, el mismo que se guarda en `state.json`.
    pub fn id(&self) -> String {
        target_id(self.desired.kind(), &self.path, &self.key)
    }
}

/// Calcula los destinos para los providers indicados.
///
/// Devuelve también avisos sobre lo que un provider no admite y errores de archivos
/// nativos que no se pueden leer.
pub fn render(
    effective: &Effective,
    providers: &[Provider],
    paths: &Paths,
) -> (Vec<Target>, Vec<Finding>) {
    let mut targets = Vec::new();
    let mut findings = Vec::new();
    let delegation_off = effective
        .delegation_enabled
        .as_ref()
        .is_some_and(|d| !d.value);

    for &provider in providers {
        render_instructions(effective, provider, paths, &mut targets, &mut findings);
        render_orchestrator(effective, provider, paths, &mut targets, &mut findings);
        render_privacy(effective, provider, paths, &mut targets);

        if let Some(enabled) = &effective.delegation_enabled {
            match provider {
                Provider::Codex => targets.push(toml_target(
                    provider,
                    paths.codex_dir.join("config.toml"),
                    &["agents", "enabled"],
                    json!(enabled.value),
                    true,
                    pick("delegación (agents.enabled)", "delegation (agents.enabled)"),
                )),
                // Denegar la herramienta `Agent` quita a Claude Code la capacidad de lanzar
                // cualquier subagente, incluidos los integrados. Se añade a la lista sin
                // tocar el resto de reglas del usuario.
                Provider::Claude if !enabled.value => targets.push(Target {
                    provider,
                    path: paths.claude_dir.join("settings.json"),
                    key: vec![
                        "permissions".into(),
                        "deny".into(),
                        "reins-delegation".into(),
                    ],
                    desired: Desired::JsonItem(json!("Agent")),
                    takeover: false,
                    label: pick(
                        "delegación desactivada (permissions.deny: Agent)",
                        "delegation turned off (permissions.deny: Agent)",
                    )
                    .into(),
                }),
                Provider::Claude => {}
            }
        }

        // Claude Code → Codex: se activa o desactiva el plugin oficial si está instalado.
        if provider == Provider::Claude
            && let Some(cross) = &effective.claude_to_codex
            && let Some(plugin) = installed_codex_plugin(paths)
        {
            targets.push(Target {
                provider,
                path: paths.claude_dir.join("settings.json"),
                key: vec!["enabledPlugins".into(), plugin],
                desired: Desired::Json(json!(cross.value)),
                takeover: true,
                label: pick(
                    "delegación en Codex (plugin)",
                    "delegation to Codex (plugin)",
                )
                .into(),
            });
        }

        if !delegation_off {
            for agent in &effective.agents {
                let agent = &agent.value;
                if applies(&agent.providers, provider) {
                    match agent_target(agent, provider, paths, effective) {
                        Ok(target) => targets.push(target),
                        Err(message) => findings.push(Finding {
                            level: Level::Error,
                            provider: Some(provider),
                            subject: format!("agents.{}", agent.name),
                            message,
                            cause: Cause::Invalid,
                        }),
                    }
                }
            }
        }

        for server in &effective.mcp {
            let server = &server.value;
            if !applies(&server.providers, provider) {
                continue;
            }
            // Desactivar es no instalar: nunca se escribe un interruptor en el cliente (spec 19).
            if server.enabled == Some(false) {
                findings.push(Finding {
                    level: Level::Info,
                    provider: Some(provider),
                    subject: format!("mcp.{}", server.name),
                    message: pick(
                        "desactivado: no se instala",
                        "turned off: it is not installed",
                    )
                    .into(),
                    cause: Cause::Invalid,
                });
                continue;
            }
            // Un MCP exclusivo va en el archivo de sus subagentes (Claude Code); Codex no lo
            // admite y solo lo instala para todos si así se eligió.
            if server.exclusive
                && (provider == Provider::Claude
                    || server.codex_fallback != Some(crate::layer::CodexFallback::Global))
            {
                continue;
            }
            targets.push(mcp_target(server, provider, paths));
        }

        for skill in &effective.skills {
            let skill = &skill.value;
            if !applies(&skill.providers, provider) {
                continue;
            }
            let link = match provider {
                Provider::Claude => paths.claude_dir.join("skills").join(&skill.name),
                Provider::Codex => paths.agents_skills_dir.join(&skill.name),
            };
            targets.push(Target {
                provider,
                path: link,
                key: Vec::new(),
                desired: Desired::Symlink(skill.path.clone().unwrap_or_default()),
                takeover: false,
                label: format!("skill {}", skill.name),
            });
        }

        let mut codex_hooks = 0;
        for hook in &effective.hooks {
            let hook = &hook.value;
            // Un hook exclusivo va en el archivo de sus subagentes (solo Claude Code).
            if !applies(&hook.providers, provider) || hook.exclusive {
                continue;
            }
            if !supports_hook_event(provider, &hook.event) {
                if !hook.providers.is_empty() {
                    findings.push(Finding {
                        level: Level::Warning,
                        provider: Some(provider),
                        subject: format!("hooks.{}", hook.name),
                        message: tr!(
                            "{} no admite el evento «{}»; no se instala",
                            "{} does not support the event “{}”; it is not installed",
                            provider.id(),
                            hook.event
                        ),
                        cause: Cause::Invalid,
                    });
                }
                continue;
            }
            if provider == Provider::Codex {
                codex_hooks += 1;
            }
            targets.push(hook_target(hook, provider, paths));
        }
        let depth = crate::graph::depth(effective);
        if provider == Provider::Codex && depth >= 2 && !delegation_off {
            targets.push(toml_target(
                provider,
                paths.codex_dir.join("config.toml"),
                &["agents", "max_depth"],
                json!(depth),
                true,
                pick("profundidad de delegación", "delegation depth"),
            ));
        }
        if codex_hooks > 0 {
            findings.push(Finding {
                level: Level::Info,
                provider: Some(Provider::Codex),
                subject: "hooks".into(),
                message: pick("Codex pide revisar y confiar en los hooks que no son gestionados por la empresa antes de ejecutarlos", "Codex asks you to review and trust hooks that are not managed by the company \
                 before running them").into(),
                cause: Cause::Invalid,
            });
        }
    }
    (targets, findings)
}

/// `true` si una lista de providers vacía (todos) o explícita incluye este provider.
pub(crate) fn applies(list: &[Provider], provider: Provider) -> bool {
    list.is_empty() || list.contains(&provider)
}

/// Instrucciones comunes.
///
/// - Sin archivo base, las instrucciones en línea se escriben en un bloque delimitado
///   dentro de `CLAUDE.md` y `AGENTS.md`, respetando el resto del archivo.
/// - Con **un** archivo base, `CLAUDE.md` y `AGENTS.md` pasan a ser enlaces a él.
/// - Con **dos** (política y perfil) se combinan, primero el corporativo: en Claude Code,
///   `CLAUDE.md` importa ambos con `@ruta` (siguen vivos); en Codex, que no tiene
///   importaciones, `AGENTS.md` se genera con los dos textos y se actualiza al aplicar.
/// - En Windows no hay enlaces de archivo (`docs/spec/21-windows-y-wsl.md`): aunque haya un
///   solo archivo base se usa la forma combinada (`@ruta` en Claude Code, copia gestionada
///   en Codex).
/// - Con archivo base, las instrucciones en línea van por canales propios:
///   `~/.claude/rules/reins.md` en Claude y `developer_instructions` en Codex.
fn render_instructions(
    effective: &Effective,
    provider: Provider,
    paths: &Paths,
    targets: &mut Vec<Target>,
    findings: &mut Vec<Finding>,
) {
    let entry_point = match provider {
        Provider::Claude => paths.claude_dir.join("CLAUDE.md"),
        Provider::Codex => paths.codex_dir.join("AGENTS.md"),
    };
    let content = inline_instructions(effective);

    if effective.instructions_files.is_empty() {
        if let Some(content) = content {
            targets.push(Target {
                provider,
                path: entry_point,
                key: Vec::new(),
                desired: Desired::Block(content),
                takeover: false,
                label: pick("instrucciones", "instructions").into(),
            });
        }
        return;
    }

    let mut files = Vec::new();
    for file in &effective.instructions_files {
        if file.value.is_file() {
            files.push(file);
        } else {
            findings.push(Finding {
                level: Level::Error,
                provider: Some(provider),
                subject: "instructions_file".into(),
                message: tr!("no existe {}", "{} does not exist", file.value.display()),
                cause: Cause::FileMissing,
            });
        }
    }
    if files.len() != effective.instructions_files.len() {
        return;
    }
    let desired = match files.as_slice() {
        [single] if !cfg!(windows) => Desired::Symlink(single.value.clone()),
        _ => match combined_instructions(&files, provider) {
            Ok(text) => Desired::File(text),
            Err(message) => {
                findings.push(Finding {
                    level: Level::Error,
                    provider: Some(provider),
                    subject: "instructions_file".into(),
                    message,
                    cause: Cause::Invalid,
                });
                return;
            }
        },
    };
    targets.push(Target {
        provider,
        path: entry_point,
        key: Vec::new(),
        desired,
        takeover: false,
        label: if files.len() > 1 {
            pick(
                "archivos de instrucciones combinados",
                "combined instructions files",
            )
            .into()
        } else {
            pick("archivo de instrucciones", "instructions file").into()
        },
    });
    if let Some(content) = content {
        targets.push(match provider {
            Provider::Claude => Target {
                provider,
                path: paths.claude_dir.join("rules").join("reins.md"),
                key: Vec::new(),
                desired: Desired::File(generated(|| {
 tr!("<!-- Gestionado por Reins: las ediciones manuales se detectan como deriva. -->\n{content}\n", "<!-- Managed by Reins: manual edits are detected as drift. -->\n{content}\n")
 })),
                takeover: false,
                label: pick("instrucciones adicionales", "additional instructions").into(),
            },
            Provider::Codex => toml_target(
                provider,
                paths.codex_dir.join("config.toml"),
                &["developer_instructions"],
                json!(content),
                true,
                pick("instrucciones adicionales", "additional instructions"),
            ),
        });
    }
}

/// Identificador del plugin oficial de Codex instalado en Claude Code (`codex@…`), si lo hay.
pub fn installed_codex_plugin(paths: &Paths) -> Option<String> {
    let text =
        std::fs::read_to_string(paths.claude_dir.join("plugins/installed_plugins.json")).ok()?;
    let doc: Json = serde_json::from_str(&text).ok()?;
    doc.get("plugins")?
        .as_object()?
        .keys()
        .find(|k| k.starts_with("codex@"))
        .cloned()
}

/// Contenido de `CLAUDE.md`/`AGENTS.md` cuando hay varios archivos base.
fn combined_instructions(
    files: &[&crate::merge::Sourced<PathBuf>],
    provider: Provider,
) -> std::result::Result<String, String> {
    let label = |origin: Origin| {
        generated(|| match origin {
            Origin::Corporate => pick("política corporativa", "corporate policy"),
            Origin::Personal => pick("perfil personal", "personal profile"),
        })
    };
    let mut out = String::from(generated(|| {
        pick(
            "<!-- Gestionado por Reins: combina los archivos base de la política y del perfil. -->\n",
            "<!-- Managed by Reins: combines the base files of the policy and the profile. -->\n",
        )
    }));
    for file in files {
        match provider {
            Provider::Claude => {
                out.push_str(&format!(
                    "\n<!-- {} -->\n{}\n",
                    label(file.origin),
                    import_line(&file.value)
                ));
            }
            Provider::Codex => {
                let text = read_native(&file.value)?;
                out.push_str(&format!(
                    "\n<!-- {}: {} -->\n{}\n",
                    label(file.origin),
                    file.value.display(),
                    text.trim_end()
                ));
            }
        }
    }
    Ok(out)
}

/// Línea `@ruta` con la que `CLAUDE.md` importa un archivo.
///
/// La documentación de Claude Code admite rutas absolutas en las importaciones, pero no
/// detalla el formato de Windows. Ahí la ruta va con barras normales (`@C:/Users/…`), que
/// Node.js resuelve igual, para que el analizador no tome la barra invertida por un escape
/// (pendiente de comprobar en un Windows real; ver `docs/spec/21-windows-y-wsl.md`).
pub(crate) fn import_line(path: &Path) -> String {
    format!(
        "@{}",
        import_text(&path.display().to_string(), cfg!(windows))
    )
}

/// Texto de la ruta de una importación; `windows` cambia `\` por `/`.
fn import_text(path: &str, windows: bool) -> String {
    if windows {
        path.replace('\\', "/")
    } else {
        path.to_string()
    }
}

/// Texto de las instrucciones en línea de todas las capas, o `None` si no hay.
fn inline_instructions(effective: &Effective) -> Option<String> {
    let block = crate::compose::delegation_block(effective);
    if effective.instructions.is_empty() {
        return block;
    }
    let text = Some(
        effective
            .instructions
            .iter()
            .map(|block| {
                let layer = generated(|| match block.origin {
                    Origin::Corporate => pick("capa corporativa", "corporate layer"),
                    Origin::Personal => pick("capa personal", "personal layer"),
                });
                format!("<!-- {layer} -->\n{}", block.value.trim())
            })
            .collect::<Vec<_>>()
            .join("\n\n"),
    );
    match (text, block) {
        (Some(text), Some(block)) => Some(format!("{text}\n\n{block}")),
        (text, block) => text.or(block),
    }
}

/// Pieza que compone las instrucciones finales.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InstructionPart {
    /// Capa de la que sale.
    pub origin: Origin,
    /// `file` (archivo base) o `text` (instrucciones escritas en el perfil o la política).
    pub kind: &'static str,
    /// Ruta del archivo base, si lo es.
    pub path: Option<PathBuf>,
    /// Número de caracteres.
    pub chars: usize,
    /// Si el archivo base no existe.
    pub missing: bool,
}

/// Lo que leerá un cliente como instrucciones y de dónde sale cada parte.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InstructionsPreview {
    /// Cliente.
    pub provider: Provider,
    /// Partes en el orden en que el cliente las lee.
    pub parts: Vec<InstructionPart>,
    /// Archivos que escribe Reins para este cliente.
    pub destinations: Vec<PathBuf>,
    /// Texto completo tal como lo leerá el agente (importaciones resueltas).
    pub text: String,
}

/// Vista previa de las instrucciones de cada cliente a partir de la configuración efectiva.
pub fn instructions_preview(
    effective: &Effective,
    providers: &[Provider],
    paths: &Paths,
) -> Vec<InstructionsPreview> {
    let mut parts = Vec::new();
    let mut text = Vec::new();
    for file in &effective.instructions_files {
        let content = std::fs::read_to_string(&file.value).ok();
        parts.push(InstructionPart {
            origin: file.origin,
            kind: "file",
            path: Some(file.value.clone()),
            chars: content.as_ref().map_or(0, |c| c.chars().count()),
            missing: content.is_none(),
        });
        if let Some(content) = content {
            text.push(content.trim_end().to_string());
        }
    }
    for block in &effective.instructions {
        parts.push(InstructionPart {
            origin: block.origin,
            kind: "text",
            path: None,
            chars: block.value.chars().count(),
            missing: false,
        });
        text.push(block.value.trim().to_string());
    }
    let joined = text.join("\n\n");
    providers
        .iter()
        .map(|&provider| {
            let entry = match provider {
                Provider::Claude => paths.claude_dir.join("CLAUDE.md"),
                Provider::Codex => paths.codex_dir.join("AGENTS.md"),
            };
            let mut destinations = vec![entry];
            if !effective.instructions_files.is_empty() && !effective.instructions.is_empty() {
                destinations.push(match provider {
                    Provider::Claude => paths.claude_dir.join("rules").join("reins.md"),
                    Provider::Codex => paths.codex_dir.join("config.toml"),
                });
            }
            InstructionsPreview {
                provider,
                parts: parts.clone(),
                destinations,
                text: joined.clone(),
            }
        })
        .collect()
}

/// Modelo y esfuerzo del agente principal.
fn render_orchestrator(
    effective: &Effective,
    provider: Provider,
    paths: &Paths,
    targets: &mut Vec<Target>,
    findings: &mut Vec<Finding>,
) {
    let Some((_, choice)) = effective.orchestrator.iter().find(|(p, _)| *p == provider) else {
        return;
    };
    let choice = &choice.value;
    match provider {
        Provider::Claude => {
            if let Some(model) = &choice.model {
                targets.push(Target {
                    provider,
                    path: paths.claude_dir.join("settings.json"),
                    key: vec!["model".into()],
                    desired: Desired::Json(json!(model)),
                    takeover: true,
                    label: pick("modelo del orquestador", "orchestrator model").into(),
                });
            }
            match choice.effort {
                // `effortLevel` de settings.json admite de low a xhigh; `max` solo existe
                // como variable de entorno o por sesión.
                Some(Effort::Max) => findings.push(Finding {
                    level: Level::Warning,
                    provider: Some(provider),
                    subject: "orchestrator.claude.effort".into(),
                    message: pick("«máximo» no se admite en la configuración de Claude Code (effortLevel); se usa el que tenga el cliente. Elige «muy alto» o define CLAUDE_CODE_EFFORT_LEVEL=max", "“maximum” is not supported in Claude Code's configuration (effortLevel); the \
                     client's own is used. Choose “very high” or define \
                     CLAUDE_CODE_EFFORT_LEVEL=max").into(),
                    cause: Cause::Invalid,
                }),
                Some(effort) => targets.push(Target {
                    provider,
                    path: paths.claude_dir.join("settings.json"),
                    key: vec!["effortLevel".into()],
                    desired: Desired::Json(json!(effort.as_str())),
                    takeover: true,
                    label: pick("esfuerzo del orquestador", "orchestrator effort").into(),
                }),
                None => {}
            }
        }
        Provider::Codex => {
            let config = paths.codex_dir.join("config.toml");
            if let Some(model) = &choice.model {
                targets.push(toml_target(
                    provider,
                    config.clone(),
                    &["model"],
                    json!(model),
                    true,
                    pick("modelo del orquestador", "orchestrator model"),
                ));
            }
            if let Some(effort) = choice.effort {
                targets.push(toml_target(
                    provider,
                    config,
                    &["model_reasoning_effort"],
                    json!(effort.as_str()),
                    true,
                    pick("esfuerzo del orquestador", "orchestrator effort"),
                ));
            }
        }
    }
}

/// Apaga los envíos que pide la configuración. Lo que nadie pide no se escribe: en Claude Code
/// cualquier valor no vacío apaga el envío, incluso `0`.
fn render_privacy(
    effective: &Effective,
    provider: Provider,
    paths: &Paths,
    targets: &mut Vec<Target>,
) {
    let privacy = &effective.privacy;
    let settings = [
        (
            privacy.disable_telemetry,
            "DISABLE_TELEMETRY",
            Some("analytics"),
            pick("sin métricas de uso", "no usage metrics"),
        ),
        (
            privacy.disable_reports,
            "DISABLE_ERROR_REPORTING",
            Some("feedback"),
            pick(
                "sin envío de errores ni comentarios",
                "no error reports or feedback",
            ),
        ),
        (
            privacy.disable_nonessential_traffic,
            "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
            None,
            pick("sin tráfico no esencial", "no nonessential traffic"),
        ),
    ];
    for (asked, variable, table, label) in settings {
        if asked.is_none() {
            continue;
        }
        match (provider, table) {
            (Provider::Claude, _) => targets.push(Target {
                provider,
                path: paths.claude_dir.join("settings.json"),
                key: vec!["env".into(), variable.into()],
                desired: Desired::Json(json!("1")),
                takeover: true,
                label: label.into(),
            }),
            (Provider::Codex, Some(table)) => targets.push(toml_target(
                provider,
                paths.codex_dir.join("config.toml"),
                &[table, "enabled"],
                json!(false),
                true,
                label,
            )),
            (Provider::Codex, None) => {}
        }
    }
}

/// Construye un destino TOML.
fn toml_target(
    provider: Provider,
    path: PathBuf,
    key: &[&str],
    value: Json,
    takeover: bool,
    label: &str,
) -> Target {
    Target {
        provider,
        path,
        key: key.iter().map(|s| s.to_string()).collect(),
        desired: Desired::Toml(value),
        takeover,
        label: label.into(),
    }
}

/// Archivo de subagente en el formato de cada provider.
///
/// Si el subagente tiene un archivo nativo para el provider, se instala tal cual.
fn agent_target(
    agent: &Agent,
    provider: Provider,
    paths: &Paths,
    effective: &Effective,
) -> std::result::Result<Target, String> {
    let path = match provider {
        Provider::Claude => paths
            .claude_dir
            .join("agents")
            .join(format!("{}.md", agent.name)),
        Provider::Codex => paths
            .codex_dir
            .join("agents")
            .join(format!("{}.toml", agent.name)),
    };
    let content = match agent.files.get(&provider) {
        Some(file) => read_native(file)?,
        None => {
            let choice = agent.models.get(&provider).cloned().unwrap_or_default();
            let extra = agent.extra.get(&provider);
            match provider {
                Provider::Claude => {
                    claude_agent_markdown(agent, choice.model.as_deref(), choice.effort, extra)
                }
                Provider::Codex => {
                    codex_agent_toml(agent, choice.model.as_deref(), choice.effort, extra)
                }
            }
        }
    };
    let content = match provider {
        Provider::Claude => compose_claude_agent(&content, agent, effective),
        Provider::Codex => compose_codex_agent(&content, agent, effective),
    };
    Ok(Target {
        provider,
        path,
        key: Vec::new(),
        desired: Desired::File(content),
        takeover: false,
        label: tr!("subagente {}", "subagent {}", agent.name),
    })
}

/// `true` si el archivo nativo `file` (con el texto `content`) de `agent` llega tal cual al
/// cliente: el subagente se instala en ese cliente con ese archivo y la composición no le
/// añade nada (skills, MCP, hooks, delegación ni contrato). Lo usa la vista de pieza para
/// ofrecer «Traer lo del disco a la pieza» (D11 de `docs/spec/20-vista-pieza.md`).
pub(crate) fn native_installed_as_is(
    file: &Path,
    content: &str,
    agent: &Agent,
    provider: Provider,
    effective: &Effective,
) -> bool {
    let delegation_off = effective
        .delegation_enabled
        .as_ref()
        .is_some_and(|d| !d.value);
    if delegation_off
        || !applies(&agent.providers, provider)
        || agent.files.get(&provider).map(PathBuf::as_path) != Some(file)
    {
        return false;
    }
    let composed = match provider {
        Provider::Claude => compose_claude_agent(content, agent, effective),
        Provider::Codex => compose_codex_agent(content, agent, effective),
    };
    composed == content
}

/// Añade al archivo de un subagente de Claude Code lo que define la composición: skills
/// precargadas, MCP y hooks propios, a quién puede delegar y su contrato. Las claves que el
/// archivo ya declara se respetan; si no hay nada que añadir, el texto queda igual.
fn compose_claude_agent(content: &str, agent: &Agent, effective: &Effective) -> String {
    let mut add: Vec<(String, Json)> = Vec::new();
    if !agent.skills.is_empty() {
        add.push(("skills".into(), json!(agent.skills)));
    }
    let servers: Vec<Json> = agent
        .mcp
        .iter()
        .filter_map(|name| effective.mcp.iter().find(|m| &m.value.name == name))
        .map(|m| {
            if m.value.exclusive {
                json!({ m.value.name.clone(): claude_mcp_value(&m.value) })
            } else {
                json!(m.value.name)
            }
        })
        .collect();
    if !servers.is_empty() {
        add.push(("mcpServers".into(), Json::Array(servers)));
    }
    let mut hooks = Map::new();
    for hook in agent
        .hooks
        .iter()
        .filter_map(|name| effective.hooks.iter().find(|h| &h.value.name == name))
        .filter(|h| supports_hook_event(Provider::Claude, &h.value.event))
    {
        let groups = hooks
            .entry(hook.value.event.clone())
            .or_insert_with(|| Json::Array(Vec::new()));
        if let Json::Array(list) = groups {
            list.push(hook_group(&hook.value));
        }
    }
    if !hooks.is_empty() {
        add.push(("hooks".into(), Json::Object(hooks)));
    }
    let section = crate::compose::contract_section(agent, effective);
    if add.is_empty() && section.is_none() && agent.delegates.is_none() {
        return content.to_string();
    }
    let Some(rest) = content.strip_prefix("---\n") else {
        return content.to_string();
    };
    let Some(end) = rest.find("\n---") else {
        return content.to_string();
    };
    let mut front: Vec<String> = rest[..end].lines().map(str::to_string).collect();
    let body = &rest[end + 4..];
    let has = |front: &[String], key: &str| front.iter().any(|l| l.starts_with(&format!("{key}:")));
    for (key, value) in add {
        if !has(&front, &key) {
            front.push(format!("{key}: {value}"));
        }
    }
    // Delegación: sin delegados se retira la herramienta Agent; con delegados se limita a ellos
    // si el archivo ya enumera sus herramientas (sin lista, hereda todas).
    match &agent.delegates {
        Some(list) if list.is_empty() => append_tool(&mut front, "disallowedTools", "Agent"),
        Some(list) if has(&front, "tools") => {
            append_tool(&mut front, "tools", &format!("Agent({})", list.join(", ")));
        }
        _ => {}
    }
    let mut out = format!("---\n{}\n---", front.join("\n"));
    out.push_str(body.trim_end());
    if let Some(section) = section {
        out.push_str("\n\n");
        out.push_str(&section);
    }
    out.push('\n');
    out
}

/// Añade `item` a la clave de herramientas `key` del frontmatter (cadena con comas o lista
/// JSON en una línea), o crea la clave.
fn append_tool(front: &mut Vec<String>, key: &str, item: &str) {
    let prefix = format!("{key}:");
    match front.iter_mut().find(|l| l.starts_with(&prefix)) {
        Some(line) => {
            let value = line[prefix.len()..].trim().to_string();
            if value.contains(item) {
                return;
            }
            *line = if let Ok(Json::Array(mut list)) = serde_json::from_str::<Json>(&value) {
                list.push(json!(item));
                format!("{key}: {}", Json::Array(list))
            } else {
                let bare = value.trim_matches('"');
                if bare.is_empty() {
                    format!("{key}: {}", quoted(item))
                } else {
                    format!("{key}: {}", quoted(&format!("{bare}, {item}")))
                }
            };
        }
        None => front.push(format!("{key}: {}", quoted(item))),
    }
}

/// Añade al archivo de un rol de Codex lo que define la composición: desactiva las skills
/// exclusivas de otros subagentes y anexa el contrato a `developer_instructions`. Si no hay
/// nada que añadir, el texto queda igual.
fn compose_codex_agent(content: &str, agent: &Agent, effective: &Effective) -> String {
    let others: Vec<&str> = effective
        .skills
        .iter()
        .map(|s| &s.value)
        .filter(|s| s.exclusive && !agent.skills.contains(&s.name))
        .map(|s| s.name.as_str())
        .collect();
    let section = crate::compose::contract_section(agent, effective);
    if others.is_empty() && section.is_none() {
        return content.to_string();
    }
    let header: String = content
        .lines()
        .take_while(|l| l.starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect();
    let Ok(mut table) = toml::from_str::<toml::Table>(content) else {
        return content.to_string();
    };
    if !others.is_empty() {
        let entries: Vec<toml::Value> = others
            .iter()
            .map(|name| {
                let mut entry = toml::Table::new();
                entry.insert("name".into(), toml::Value::String(name.to_string()));
                entry.insert("enabled".into(), toml::Value::Boolean(false));
                toml::Value::Table(entry)
            })
            .collect();
        let mut skills = toml::Table::new();
        skills.insert("config".into(), toml::Value::Array(entries));
        table.insert("skills".into(), toml::Value::Table(skills));
    }
    if let Some(section) = section {
        let current = table
            .get("developer_instructions")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim_end()
            .to_string();
        table.insert(
            "developer_instructions".into(),
            toml::Value::String(format!("{current}\n\n{section}\n")),
        );
    }
    format!(
        "{header}{}",
        toml::to_string_pretty(&table).unwrap_or_default()
    )
}

/// Lee un archivo nativo referenciado por el perfil.
fn read_native(file: &Path) -> std::result::Result<String, String> {
    std::fs::read_to_string(file).map_err(|e| {
        tr!(
            "no se puede leer {}: {e}",
            "cannot read {}: {e}",
            file.display()
        )
    })
}

/// Cadena entre comillas dobles con escapes JSON: válida en YAML y en TOML.
fn quoted(text: &str) -> String {
    Json::String(text.to_string()).to_string()
}

/// Subagente de Claude Code: frontmatter YAML y las instrucciones como cuerpo.
///
/// Los campos adicionales se escriben como valores JSON, que también son YAML válido.
pub fn claude_agent_markdown(
    agent: &Agent,
    model: Option<&str>,
    effort: Option<Effort>,
    extra: Option<&toml::Table>,
) -> String {
    let mut out = String::from("---\n");
    out.push_str(&format!("name: {}\n", quoted(&agent.name)));
    out.push_str(&format!(
        "description: {}\n",
        quoted(agent.description.trim())
    ));
    out.push_str(&format!("model: {}\n", quoted(model.unwrap_or("inherit"))));
    if let Some(effort) = effort {
        out.push_str(&format!("effort: {}\n", quoted(effort.as_str())));
    }
    for (key, value) in extra.into_iter().flatten() {
        if matches!(key.as_str(), "name" | "description" | "model" | "effort") {
            continue;
        }
        let json = serde_json::to_string(value).unwrap_or_else(|_| "null".into());
        out.push_str(&format!("{key}: {json}\n"));
    }
    out.push_str("---\n\n");
    out.push_str(agent.instructions.trim());
    out.push('\n');
    out
}

/// Subagente de Codex: TOML con `developer_instructions` y los campos adicionales.
pub fn codex_agent_toml(
    agent: &Agent,
    model: Option<&str>,
    effort: Option<Effort>,
    extra: Option<&toml::Table>,
) -> String {
    let mut table = toml::Table::new();
    table.insert("name".into(), toml::Value::String(agent.name.clone()));
    table.insert(
        "description".into(),
        toml::Value::String(agent.description.trim().to_string()),
    );
    if let Some(model) = model {
        table.insert("model".into(), toml::Value::String(model.to_string()));
    }
    if let Some(effort) = effort {
        table.insert(
            "model_reasoning_effort".into(),
            toml::Value::String(effort.as_str().to_string()),
        );
    }
    table.insert(
        "developer_instructions".into(),
        toml::Value::String(format!("{}\n", agent.instructions.trim())),
    );
    if let Some(extra) = extra {
        for (key, value) in extra {
            table.insert(key.clone(), value.clone());
        }
    }
    let body = toml::to_string_pretty(&table).unwrap_or_default();
    generated(|| {
        tr!(
            "# Gestionado por Reins: las ediciones manuales se detectan como deriva.\n{body}",
            "# Managed by Reins: manual edits are detected as drift.\n{body}"
        )
    })
}

/// Entrada de servidor MCP en el formato de cada provider.
fn mcp_target(server: &Mcp, provider: Provider, paths: &Paths) -> Target {
    let label = format!("MCP {}", server.name);
    match provider {
        Provider::Claude => Target {
            provider,
            path: paths.claude_json.clone(),
            key: vec!["mcpServers".into(), server.name.clone()],
            desired: Desired::Json(claude_mcp_value(server)),
            takeover: false,
            label,
        },
        Provider::Codex => Target {
            provider,
            path: paths.codex_dir.join("config.toml"),
            key: vec!["mcp_servers".into(), server.name.clone()],
            desired: Desired::Toml(codex_mcp_value(server)),
            takeover: false,
            label,
        },
    }
}

/// Valor de `mcpServers.<nombre>` en `~/.claude.json`.
pub fn claude_mcp_value(server: &Mcp) -> Json {
    let mut object = Map::new();
    match server.kind {
        McpType::Http => {
            object.insert("type".into(), json!("http"));
            object.insert("url".into(), json!(server.url.clone().unwrap_or_default()));
            let mut headers = Map::new();
            if let Some(env) = &server.bearer_env {
                headers.insert("Authorization".into(), json!(format!("Bearer ${{{env}}}")));
            }
            for (header, var) in &server.header_env {
                headers.insert(header.clone(), json!(format!("${{{var}}}")));
            }
            if !headers.is_empty() {
                object.insert("headers".into(), Json::Object(headers));
            }
        }
        McpType::Stdio => {
            object.insert("type".into(), json!("stdio"));
            object.insert(
                "command".into(),
                json!(server.command.clone().unwrap_or_default()),
            );
            object.insert("args".into(), json!(server.args));
            let mut env = Map::new();
            for (key, value) in &server.env {
                env.insert(key.clone(), json!(value));
            }
            for name in &server.env_vars {
                env.insert(name.clone(), json!(format!("${{{name}}}")));
            }
            if !env.is_empty() {
                object.insert("env".into(), Json::Object(env));
            }
        }
    }
    add_extra(&mut object, server.extra.get(&Provider::Claude));
    Json::Object(object)
}

/// Valor de `[mcp_servers.<nombre>]` en `~/.codex/config.toml`.
pub fn codex_mcp_value(server: &Mcp) -> Json {
    let mut object = Map::new();
    match server.kind {
        McpType::Http => {
            object.insert("url".into(), json!(server.url.clone().unwrap_or_default()));
            if let Some(env) = &server.bearer_env {
                object.insert("bearer_token_env_var".into(), json!(env));
            }
            if !server.header_env.is_empty() {
                object.insert("env_http_headers".into(), json!(server.header_env));
            }
        }
        McpType::Stdio => {
            object.insert(
                "command".into(),
                json!(server.command.clone().unwrap_or_default()),
            );
            object.insert("args".into(), json!(server.args));
            if !server.env.is_empty() {
                object.insert("env".into(), json!(server.env));
            }
            if !server.env_vars.is_empty() {
                object.insert("env_vars".into(), json!(server.env_vars));
            }
        }
    }
    object.insert("enabled".into(), json!(server.enabled.unwrap_or(true)));
    add_extra(&mut object, server.extra.get(&Provider::Codex));
    Json::Object(object)
}

/// Lo que se escribirá para un servidor MCP en cada cliente, como texto para la
/// interfaz: el fragmento de `~/.claude.json` y el de `~/.codex/config.toml`.
pub fn mcp_preview(server: &Mcp) -> BTreeMap<Provider, String> {
    let mut out = BTreeMap::new();
    let claude = json!({ "mcpServers": { server.name.clone(): claude_mcp_value(server) } });
    out.insert(
        Provider::Claude,
        serde_json::to_string_pretty(&claude).unwrap_or_default(),
    );
    let codex = toml::Value::try_from(codex_mcp_value(server))
        .map(|value| {
            let mut servers = toml::Table::new();
            servers.insert(server.name.clone(), value);
            let mut root = toml::Table::new();
            root.insert("mcp_servers".into(), toml::Value::Table(servers));
            toml::to_string_pretty(&root).unwrap_or_default()
        })
        .unwrap_or_else(|e| tr!("# no se pudo generar: {e}", "# could not be generated: {e}"));
    out.insert(Provider::Codex, codex);
    out
}

/// Añade los campos nativos adicionales sin pisar los que genera Reins.
fn add_extra(object: &mut Map<String, Json>, extra: Option<&toml::Table>) {
    for (key, value) in extra.into_iter().flatten() {
        if !object.contains_key(key)
            && let Ok(json) = serde_json::to_value(value)
        {
            object.insert(key.clone(), json);
        }
    }
}

/// Grupo de hooks propio dentro de `hooks.<evento>` (mismo formato en Claude y Codex).
fn hook_target(hook: &Hook, provider: Provider, paths: &Paths) -> Target {
    let path = match provider {
        Provider::Claude => paths.claude_dir.join("settings.json"),
        Provider::Codex => paths.codex_dir.join("hooks.json"),
    };
    Target {
        provider,
        path,
        key: vec!["hooks".into(), hook.event.clone(), hook.name.clone()],
        desired: Desired::JsonItem(hook_group(hook)),
        takeover: false,
        label: format!("hook {} ({})", hook.name, hook.event),
    }
}

/// Grupo nativo de un hook: `{ matcher?, hooks: [{ type, command, timeout? }] }`.
pub fn hook_group(hook: &Hook) -> Json {
    let mut handler = Map::new();
    handler.insert("type".into(), json!("command"));
    handler.insert("command".into(), json!(hook.command));
    if let Some(timeout) = hook.timeout {
        handler.insert("timeout".into(), json!(timeout));
    }
    let mut group = Map::new();
    if let Some(matcher) = &hook.matcher {
        group.insert("matcher".into(), json!(matcher));
    }
    group.insert("hooks".into(), json!([Json::Object(handler)]));
    Json::Object(group)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent() -> Agent {
        Agent {
            name: "reviewer".into(),
            description: "Revisa \"diffs\"".into(),
            instructions: "Línea 1\nLínea 2".into(),
            ..Default::default()
        }
    }

    #[test]
    fn codex_agent_is_valid_toml_with_extras() {
        let mut extra = toml::Table::new();
        extra.insert(
            "sandbox_mode".into(),
            toml::Value::String("read-only".into()),
        );
        let text = codex_agent_toml(&agent(), Some("gpt-5.6"), Some(Effort::High), Some(&extra));
        let parsed: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(parsed["description"].as_str(), Some("Revisa \"diffs\""));
        assert_eq!(
            parsed["developer_instructions"].as_str(),
            Some("Línea 1\nLínea 2\n")
        );
        assert_eq!(parsed["model_reasoning_effort"].as_str(), Some("high"));
        assert_eq!(parsed["sandbox_mode"].as_str(), Some("read-only"));
    }

    #[test]
    fn claude_agent_defaults_to_inherit_and_writes_extras() {
        let mut extra = toml::Table::new();
        extra.insert(
            "skills".into(),
            toml::Value::Array(vec![toml::Value::String("ui-design".into())]),
        );
        let text = claude_agent_markdown(&agent(), None, None, Some(&extra));
        assert!(text.contains("model: \"inherit\""));
        assert!(text.contains("description: \"Revisa \\\"diffs\\\"\""));
        assert!(text.contains("skills: [\"ui-design\"]"));
        assert!(text.ends_with("Línea 2\n"));
    }

    #[test]
    fn mcp_values_reference_variables_not_secrets() {
        let mut header_env = std::collections::BTreeMap::new();
        header_env.insert("X-Goog-Api-Key".to_string(), "GOOGLE_KEY".to_string());
        let server = Mcp {
            name: "docs".into(),
            kind: McpType::Http,
            url: Some("https://docs.example/mcp".into()),
            bearer_env: Some("DOCS_TOKEN".into()),
            header_env,
            ..Default::default()
        };
        let claude = claude_mcp_value(&server);
        assert_eq!(claude["headers"]["Authorization"], "Bearer ${DOCS_TOKEN}");
        assert_eq!(claude["headers"]["X-Goog-Api-Key"], "${GOOGLE_KEY}");
        let codex = codex_mcp_value(&server);
        assert_eq!(codex["bearer_token_env_var"], "DOCS_TOKEN");
        assert_eq!(codex["env_http_headers"]["X-Goog-Api-Key"], "GOOGLE_KEY");
    }

    #[test]
    fn hook_group_has_native_shape() {
        let hook = Hook {
            name: "fmt".into(),
            event: "PostToolUse".into(),
            matcher: Some("Edit".into()),
            command: "cargo fmt".into(),
            timeout: Some(30),
            providers: vec![],
            exclusive: false,
        };
        assert_eq!(
            hook_group(&hook).to_string(),
            r#"{"matcher":"Edit","hooks":[{"type":"command","command":"cargo fmt","timeout":30}]}"#
        );
    }

    /// Las rutas de Windows (`C:\…`) se escriben escapadas en JSON y en TOML y se leen igual.
    #[test]
    fn windows_paths_are_escaped_in_json_and_toml() {
        let command = r#"C:\Users\ana\.config\reins\catalog\hooks\fmt\fmt.cmd --dir "C:\a b""#;
        let hook = Hook {
            name: "fmt".into(),
            event: "Stop".into(),
            matcher: None,
            command: command.into(),
            timeout: None,
            providers: vec![],
            exclusive: false,
        };
        let json = hook_group(&hook).to_string();
        assert!(json.contains(r"C:\\Users\\ana"), "{json}");
        let parsed: Json = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["hooks"][0]["command"], command);

        let mut doc = toml_edit::DocumentMut::new();
        let key = ["mcp_servers".to_string(), "x".into(), "command".into()];
        crate::native::toml_set(&mut doc, &key, &json!(r"C:\Program Files\mcp\mcp.exe")).unwrap();
        let text = doc.to_string();
        let reread: toml_edit::DocumentMut = text.parse().unwrap();
        assert_eq!(
            crate::native::toml_get(&reread, &key),
            Some(json!(r"C:\Program Files\mcp\mcp.exe")),
            "{text}"
        );
    }

    use crate::layer::{Layer, parse};
    use crate::merge::merge;

    fn layer(text: &str) -> Layer {
        parse(text, Path::new("capa")).unwrap()
    }

    fn sandbox() -> (tempfile::TempDir, Paths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        (dir, paths)
    }

    fn find<'a>(targets: &'a [Target], path: &Path, key: &[&str]) -> Option<&'a Target> {
        targets
            .iter()
            .find(|t| t.path == path && t.key.iter().map(String::as_str).eq(key.iter().copied()))
    }

    #[test]
    fn missing_instruction_file_is_an_error_and_writes_nothing() {
        let (dir, paths) = sandbox();
        let missing = dir.path().join("no-existe.md");
        let eff = merge(
            None,
            Some(&layer(&format!(
                "schema = 1\ninstructions_file = '{}'\n",
                missing.display()
            ))),
        );
        let (targets, findings) = render(&eff, &Provider::ALL, &paths);
        assert!(targets.is_empty(), "{targets:#?}");
        assert_eq!(findings.len(), 2);
        assert!(findings.iter().all(|f| f.level == Level::Error
            && f.subject == "instructions_file"
            && f.message.contains("no-existe.md")));
    }

    #[test]
    fn two_instruction_files_are_combined_and_inline_text_gets_its_own_channel() {
        let (dir, paths) = sandbox();
        let corp_file = dir.path().join("acme.md");
        let pers_file = dir.path().join("personal.md");
        std::fs::write(&corp_file, "# Acme\n").unwrap();
        std::fs::write(&pers_file, "# Personal\n").unwrap();
        let corp = layer(&format!(
            "schema = 1\ninstructions_file = '{}'\n",
            corp_file.display()
        ));
        let pers = layer(&format!(
            "schema = 1\ninstructions = \"Responde breve.\"\ninstructions_file = '{}'\n[delegation]\ndelegates = [\"qa\"]\n[[agents]]\nname = \"qa\"\ndescription = \"Revisa.\"\ninstructions = \"i\"\n",
            pers_file.display()
        ));
        let eff = merge(Some(&corp), Some(&pers));
        let (targets, findings) = render(&eff, &Provider::ALL, &paths);
        assert!(
            !findings.iter().any(|f| f.level == Level::Error),
            "{findings:#?}"
        );

        let claude = find(&targets, &paths.claude_dir.join("CLAUDE.md"), &[]).unwrap();
        assert_eq!(claude.desired.kind(), TargetKind::File);
        let text = claude.desired.canonical();
        assert!(text.contains(&import_line(&corp_file)), "{text}");
        assert!(text.find("acme.md").unwrap() < text.find("personal.md").unwrap());
        assert_eq!(claude.label, "archivos de instrucciones combinados");
        let codex = find(&targets, &paths.codex_dir.join("AGENTS.md"), &[]).unwrap();
        assert_eq!(codex.desired.kind(), TargetKind::File);
        let text = codex.desired.canonical();
        assert!(
            text.contains("# Acme") && text.contains("# Personal"),
            "{text}"
        );
        assert!(text.contains("<!-- política corporativa:"), "{text}");

        // El texto en línea y el bloque de delegación van por canales propios.
        let rules = find(&targets, &paths.claude_dir.join("rules/reins.md"), &[]).unwrap();
        assert_eq!(rules.desired.kind(), TargetKind::File);
        let text = rules.desired.canonical();
        assert!(
            text.contains("<!-- capa personal -->\nResponde breve."),
            "{text}"
        );
        assert!(
            text.contains("## Delegación (generado por Reins)"),
            "{text}"
        );
        let developer = find(
            &targets,
            &paths.codex_dir.join("config.toml"),
            &["developer_instructions"],
        )
        .unwrap();
        assert!(developer.desired.canonical().contains("Responde breve."));
    }

    #[test]
    fn unreadable_instruction_file_for_codex_is_reported() {
        let (dir, paths) = sandbox();
        let good = dir.path().join("a.md");
        let bad = dir.path().join("b.md");
        std::fs::write(&good, "# A\n").unwrap();
        std::fs::write(&bad, [0xff, 0xfe, 0xfd]).unwrap();
        let corp = layer(&format!(
            "schema = 1\ninstructions_file = '{}'\n",
            good.display()
        ));
        let pers = layer(&format!(
            "schema = 1\ninstructions_file = '{}'\n",
            bad.display()
        ));
        let eff = merge(Some(&corp), Some(&pers));
        let (targets, findings) = render(&eff, &Provider::ALL, &paths);
        // Claude Code solo importa las rutas; Codex necesita leer el texto.
        assert!(find(&targets, &paths.claude_dir.join("CLAUDE.md"), &[]).is_some());
        assert!(find(&targets, &paths.codex_dir.join("AGENTS.md"), &[]).is_none());
        assert!(
            findings
                .iter()
                .any(|f| f.provider == Some(Provider::Codex)
                    && f.message.contains("no se puede leer"))
        );
    }

    #[test]
    fn orchestrator_models_and_efforts_per_client() {
        let (_dir, paths) = sandbox();
        let eff = merge(
            None,
            Some(&layer(
                "schema = 1\n[orchestrator.claude]\nmodel = \"opus\"\neffort = \"max\"\n[orchestrator.codex]\nmodel = \"gpt-x\"\neffort = \"high\"\n",
            )),
        );
        let (targets, findings) = render(&eff, &Provider::ALL, &paths);
        let settings = paths.claude_dir.join("settings.json");
        assert_eq!(
            find(&targets, &settings, &["model"]).unwrap().desired,
            Desired::Json(json!("opus"))
        );
        assert!(find(&targets, &settings, &["effortLevel"]).is_none());
        assert!(
            findings
                .iter()
                .any(|f| f.level == Level::Warning && f.subject == "orchestrator.claude.effort")
        );
        let config = paths.codex_dir.join("config.toml");
        assert_eq!(
            find(&targets, &config, &["model"]).unwrap().desired,
            Desired::Toml(json!("gpt-x"))
        );
        assert_eq!(
            find(&targets, &config, &["model_reasoning_effort"])
                .unwrap()
                .desired,
            Desired::Toml(json!("high"))
        );

        let eff = merge(
            None,
            Some(&layer(
                "schema = 1\n[orchestrator.claude]\neffort = \"low\"\n[orchestrator.codex]\neffort = \"medium\"\n",
            )),
        );
        let (targets, _) = render(&eff, &Provider::ALL, &paths);
        assert_eq!(
            find(&targets, &settings, &["effortLevel"]).unwrap().desired,
            Desired::Json(json!("low"))
        );
        assert!(find(&targets, &settings, &["model"]).is_none());
        assert!(find(&targets, &config, &["model"]).is_none());
        assert_eq!(
            find(&targets, &config, &["model_reasoning_effort"])
                .unwrap()
                .desired,
            Desired::Toml(json!("medium"))
        );
    }

    #[test]
    fn delegation_switches_plugin_and_disabled_agents() {
        let (_dir, paths) = sandbox();
        let plugins = paths.claude_dir.join("plugins/installed_plugins.json");
        std::fs::create_dir_all(plugins.parent().unwrap()).unwrap();
        std::fs::write(
            &plugins,
            r#"{"plugins": {"otro@x": {}, "codex@openai": {}}}"#,
        )
        .unwrap();
        std::fs::write(&plugins, r#"{"plugins": []}"#).unwrap();
        assert_eq!(installed_codex_plugin(&paths), None, "formato inesperado");
        std::fs::write(
            &plugins,
            r#"{"plugins": {"otro@x": {}, "codex@openai": {}}}"#,
        )
        .unwrap();
        assert_eq!(
            installed_codex_plugin(&paths).as_deref(),
            Some("codex@openai")
        );
        let eff = merge(
            None,
            Some(&layer(
                "schema = 1\n[delegation]\nenabled = false\nclaude_to_codex = true\n[[agents]]\nname = \"a\"\ndescription = \"d\"\ninstructions = \"i\"\n",
            )),
        );
        let (targets, _) = render(&eff, &Provider::ALL, &paths);
        let settings = paths.claude_dir.join("settings.json");
        assert_eq!(
            find(&targets, &settings, &["enabledPlugins", "codex@openai"])
                .unwrap()
                .desired,
            Desired::Json(json!(true))
        );
        assert_eq!(
            find(
                &targets,
                &settings,
                &["permissions", "deny", "reins-delegation"]
            )
            .unwrap()
            .desired,
            Desired::JsonItem(json!("Agent"))
        );
        assert_eq!(
            find(
                &targets,
                &paths.codex_dir.join("config.toml"),
                &["agents", "enabled"]
            )
            .unwrap()
            .desired,
            Desired::Toml(json!(false))
        );
        assert!(
            !targets.iter().any(|t| t.label.starts_with("subagente")),
            "con la delegación desactivada no se instalan subagentes"
        );
        // Delegación activada: en Claude Code no se escribe nada para ella.
        let eff = merge(
            None,
            Some(&layer("schema = 1\n[delegation]\nenabled = true\n")),
        );
        let (targets, _) = render(&eff, &[Provider::Claude], &paths);
        assert!(targets.is_empty(), "{targets:#?}");
    }

    #[test]
    fn unreadable_native_agent_file_is_an_error() {
        let (dir, paths) = sandbox();
        let eff = merge(
            None,
            Some(&layer(&format!(
                "schema = 1\n[[agents]]\nname = \"a\"\ndescription = \"d\"\ninstructions = \"i\"\nproviders = [\"claude\"]\n[agents.files]\nclaude = '{}'\n",
                dir.path().join("no.md").display()
            ))),
        );
        let (targets, findings) = render(&eff, &Provider::ALL, &paths);
        assert!(targets.is_empty(), "{targets:#?}");
        assert_eq!(findings[0].subject, "agents.a");
        assert_eq!(findings[0].provider, Some(Provider::Claude));
        assert!(findings[0].message.contains("no se puede leer"));
    }

    #[test]
    fn mcp_servers_disabled_exclusive_and_stdio() {
        let (_dir, paths) = sandbox();
        let eff = merge(
            None,
            Some(&layer(
                r#"schema = 1
[[mcp]]
name = "apagado"
type = "http"
url = "https://off.example/mcp"
enabled = false
[[mcp]]
name = "global"
type = "http"
url = "https://g.example/mcp"
exclusive = true
codex_fallback = "global"
[[mcp]]
name = "local"
type = "stdio"
command = "npx"
args = ["srv"]
env = { LOG = "debug" }
env_vars = ["HOME_DIR"]
[mcp.extra.claude]
timeout = 5
type = "no-pisa"
[mcp.extra.codex]
startup_timeout_sec = 20
[[mcp]]
name = "solo-codex"
type = "http"
url = "https://c.example/mcp"
providers = ["codex"]
[[skills]]
name = "skill-codex"
providers = ["codex"]
[[agents]]
name = "ui"
description = "d"
instructions = "i"
mcp = ["global"]
"#,
            )),
        );
        let (targets, findings) = render(&eff, &Provider::ALL, &paths);
        assert_eq!(
            findings
                .iter()
                .filter(|f| f.subject == "mcp.apagado" && f.message.contains("desactivado"))
                .count(),
            2
        );
        assert!(!targets.iter().any(|t| t.label == "MCP apagado"));
        let claude_global = find(&targets, &paths.claude_json, &["mcpServers", "global"]);
        assert!(
            claude_global.is_none(),
            "exclusivo: va en el archivo del subagente"
        );
        let codex_config = paths.codex_dir.join("config.toml");
        assert!(find(&targets, &codex_config, &["mcp_servers", "global"]).is_some());
        // Lo limitado a Codex no llega a Claude Code.
        assert!(find(&targets, &paths.claude_json, &["mcpServers", "solo-codex"]).is_none());
        assert!(find(&targets, &codex_config, &["mcp_servers", "solo-codex"]).is_some());
        assert!(
            !targets
                .iter()
                .any(|t| t.provider == Provider::Claude && t.label == "skill skill-codex")
        );
        assert!(find(&targets, &paths.agents_skills_dir.join("skill-codex"), &[]).is_some());

        let claude = find(&targets, &paths.claude_json, &["mcpServers", "local"]).unwrap();
        assert_eq!(
            claude.desired,
            Desired::Json(json!({
                "type": "stdio",
                "command": "npx",
                "args": ["srv"],
                "env": {"LOG": "debug", "HOME_DIR": "${HOME_DIR}"},
                "timeout": 5
            }))
        );
        let codex = find(&targets, &codex_config, &["mcp_servers", "local"]).unwrap();
        assert_eq!(
            codex.desired,
            Desired::Toml(json!({
                "command": "npx",
                "args": ["srv"],
                "env": {"LOG": "debug"},
                "env_vars": ["HOME_DIR"],
                "enabled": true,
                "startup_timeout_sec": 20
            }))
        );

        let preview = mcp_preview(&eff.mcp[2].value);
        assert!(preview[&Provider::Claude].contains("\"mcpServers\""));
        assert!(
            preview[&Provider::Codex].contains("[mcp_servers.local]"),
            "{}",
            preview[&Provider::Codex]
        );
    }

    #[test]
    fn hooks_unsupported_by_a_client_are_skipped_with_a_warning() {
        let (_dir, paths) = sandbox();
        let eff = merge(
            None,
            Some(&layer(
                r#"schema = 1
[[hooks]]
name = "aviso"
event = "Notification"
command = "echo"
providers = ["codex"]
[[hooks]]
name = "global"
event = "Notification"
command = "echo"
[[hooks]]
name = "parada"
event = "Stop"
command = "echo"
"#,
            )),
        );
        let (targets, findings) = render(&eff, &Provider::ALL, &paths);
        assert!(findings.iter().any(|f| f.subject == "hooks.aviso"
            && f.level == Level::Warning
            && f.message.contains("no admite el evento")));
        // Sin providers explícitos, el cliente que no lo admite lo omite en silencio.
        assert!(!findings.iter().any(|f| f.subject == "hooks.global"));
        assert!(
            find(
                &targets,
                &paths.codex_dir.join("hooks.json"),
                &["hooks", "Stop", "parada"]
            )
            .is_some()
        );
        assert!(
            find(
                &targets,
                &paths.claude_dir.join("settings.json"),
                &["hooks", "Notification", "global"]
            )
            .is_some()
        );
        assert!(
            findings
                .iter()
                .any(|f| f.subject == "hooks" && f.provider == Some(Provider::Codex))
        );
    }

    #[test]
    fn instructions_preview_lists_parts_and_destinations() {
        let (dir, paths) = sandbox();
        let file = dir.path().join("base.md");
        std::fs::write(&file, "# Base\n").unwrap();
        let missing = dir.path().join("falta.md");
        let corp = layer(&format!(
            "schema = 1\ninstructions_file = '{}'\n",
            missing.display()
        ));
        let pers = layer(&format!(
            "schema = 1\ninstructions = \"  Texto propio  \"\ninstructions_file = '{}'\n",
            file.display()
        ));
        let eff = merge(Some(&corp), Some(&pers));
        let previews = instructions_preview(&eff, &Provider::ALL, &paths);
        assert_eq!(previews.len(), 2);
        let claude = &previews[0];
        assert_eq!(claude.provider, Provider::Claude);
        assert_eq!(claude.parts.len(), 3);
        assert!(claude.parts[0].missing && claude.parts[0].chars == 0);
        assert_eq!(claude.parts[1].chars, "# Base\n".chars().count());
        assert_eq!(claude.parts[2].kind, "text");
        assert_eq!(claude.text, "# Base\n\nTexto propio");
        assert_eq!(
            claude.destinations,
            vec![
                paths.claude_dir.join("CLAUDE.md"),
                paths.claude_dir.join("rules").join("reins.md")
            ]
        );
        assert_eq!(
            previews[1].destinations,
            vec![
                paths.codex_dir.join("AGENTS.md"),
                paths.codex_dir.join("config.toml")
            ]
        );
        // Solo texto: un único destino por cliente.
        let only_text = merge(None, Some(&layer("schema = 1\ninstructions = \"Hola\"\n")));
        let previews = instructions_preview(&only_text, &[Provider::Codex], &paths);
        assert_eq!(
            previews[0].destinations,
            vec![paths.codex_dir.join("AGENTS.md")]
        );
    }

    #[test]
    fn claude_agent_file_gets_composition_without_overwriting_its_keys() {
        let eff = merge(
            None,
            Some(&layer(
                r#"schema = 1
[[skills]]
name = "pdf"
[[mcp]]
name = "docs"
type = "http"
url = "https://d.example/mcp"
[[mcp]]
name = "stitch"
type = "http"
url = "https://s.example/mcp"
exclusive = true
[[hooks]]
name = "fmt"
event = "PostToolUse"
command = "echo fmt"
[[hooks]]
name = "solo-codex"
event = "Interrupt"
command = "echo"
[[agents]]
name = "ui"
description = "Diseña."
instructions = "i"
skills = ["pdf"]
mcp = ["docs", "stitch"]
hooks = ["fmt", "solo-codex"]
delegates = ["qa"]
[[agents]]
name = "qa"
description = "Revisa."
instructions = "i"
"#,
            )),
        );
        let ui = &eff.agents[0].value;
        let native = "---\nname: ui\nskills: [\"propia\"]\ntools: Read, Bash\n---\nCuerpo\n";
        let out = compose_claude_agent(native, ui, &eff);
        assert!(out.contains("skills: [\"propia\"]"), "no se pisa: {out}");
        assert!(!out.contains("skills: [\"pdf\"]"), "{out}");
        assert!(
            out.contains(
                r#"mcpServers: ["docs",{"stitch":{"type":"http","url":"https://s.example/mcp"}}]"#
            ),
            "{out}"
        );
        assert!(out.contains("\"PostToolUse\""), "{out}");
        assert!(
            !out.contains("Interrupt"),
            "evento que Claude Code no admite: {out}"
        );
        assert!(out.contains("tools: \"Read, Bash, Agent(qa)\""), "{out}");
        assert!(out.contains("- qa: Revisa."), "{out}");

        // Sin frontmatter, o sin cerrarlo, el archivo se respeta tal cual.
        assert_eq!(compose_claude_agent("Cuerpo", ui, &eff), "Cuerpo");
        assert_eq!(
            compose_claude_agent("---\nname: ui\n", ui, &eff),
            "---\nname: ui\n"
        );
        // Nada que añadir: igual.
        let qa = &eff.agents[1].value;
        assert_eq!(compose_claude_agent(native, qa, &eff), native);
    }

    #[test]
    fn append_tool_handles_each_shape() {
        let mut front = vec!["tools: Read, Agent".to_string()];
        append_tool(&mut front, "tools", "Agent");
        assert_eq!(front, vec!["tools: Read, Agent"], "ya estaba");
        let mut front = vec![r#"tools: ["Read"]"#.to_string()];
        append_tool(&mut front, "tools", "Agent(a)");
        assert_eq!(front, vec![r#"tools: ["Read","Agent(a)"]"#]);
        let mut front = vec!["disallowedTools: \"\"".to_string()];
        append_tool(&mut front, "disallowedTools", "Agent");
        assert_eq!(front, vec!["disallowedTools: \"Agent\""]);
        let mut front = Vec::new();
        append_tool(&mut front, "disallowedTools", "Agent");
        assert_eq!(front, vec!["disallowedTools: \"Agent\""]);
    }

    #[test]
    fn codex_agent_file_with_invalid_toml_is_left_alone() {
        let eff = merge(
            None,
            Some(&layer(
                "schema = 1\n[[skills]]\nname = \"pdf\"\nexclusive = true\n[[agents]]\nname = \"a\"\ndescription = \"d\"\ninstructions = \"i\"\n",
            )),
        );
        let agent = &eff.agents[0].value;
        assert_eq!(compose_codex_agent("= roto", agent, &eff), "= roto");
        let out = compose_codex_agent("# Cabecera\nname = \"a\"\n", agent, &eff);
        assert!(out.starts_with("# Cabecera\n"), "{out}");
        assert!(out.contains("enabled = false"), "{out}");
    }

    #[test]
    fn claude_markdown_writes_effort_and_skips_reserved_extras() {
        let mut extra = toml::Table::new();
        extra.insert("model".into(), toml::Value::String("pisado".into()));
        extra.insert("color".into(), toml::Value::String("blue".into()));
        let text = claude_agent_markdown(&agent(), Some("opus"), Some(Effort::Low), Some(&extra));
        assert!(
            text.contains("model: \"opus\"\neffort: \"low\"\n"),
            "{text}"
        );
        assert!(!text.contains("pisado"), "{text}");
        assert!(text.contains("color: \"blue\""), "{text}");
        let codex = codex_agent_toml(&agent(), None, None, None);
        assert!(!codex.contains("model"), "{codex}");
    }

    #[test]
    fn desired_kinds_and_canonical_forms() {
        let all = [
            (Desired::File("a".into()), TargetKind::File, "a"),
            (
                Desired::Symlink(PathBuf::from("x")),
                TargetKind::Symlink,
                "x",
            ),
            (Desired::Json(json!(1)), TargetKind::JsonEntry, "1"),
            (Desired::Toml(json!("t")), TargetKind::TomlEntry, "\"t\""),
            (Desired::Block("b".into()), TargetKind::Block, "b"),
            (
                Desired::JsonItem(json!([2])),
                TargetKind::JsonArrayItem,
                "[2]",
            ),
        ];
        for (desired, kind, canonical) in all {
            assert_eq!(desired.kind(), kind);
            assert_eq!(desired.canonical(), canonical);
        }
    }

    #[test]
    fn imports_use_forward_slashes_on_windows() {
        assert_eq!(import_text(r"C:\Users\ana\b.md", true), "C:/Users/ana/b.md");
        assert_eq!(import_text("/home/ana/b.md", false), "/home/ana/b.md");
        let line = import_line(Path::new("b.md"));
        assert_eq!(line, "@b.md");
    }

    #[test]
    fn privacy_is_written_only_when_some_layer_asks_for_it() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let layer = |text: &str| {
            crate::layer::parse(&format!("schema = 1\n[privacy]\n{text}"), Path::new("t")).unwrap()
        };
        let corp = layer("disable_telemetry = true\ndisable_reports = false\n");
        let pers = layer(
            "disable_telemetry = false\ndisable_reports = true\ndisable_nonessential_traffic = true\n",
        );
        let keys = |effective: &Effective| {
            let (targets, _) = render(effective, &Provider::ALL, &paths);
            targets
                .iter()
                .map(|t| format!("{}={}", t.key.join("."), t.desired.canonical()))
                .collect::<Vec<_>>()
        };
        let effective = crate::merge::merge(Some(&corp), Some(&pers));
        assert_eq!(
            effective.privacy.disable_telemetry,
            Some(crate::layer::Origin::Corporate)
        );
        assert_eq!(
            keys(&effective),
            [
                "env.DISABLE_TELEMETRY=\"1\"",
                "env.DISABLE_ERROR_REPORTING=\"1\"",
                "env.CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC=\"1\"",
                "analytics.enabled=false",
                "feedback.enabled=false",
            ]
        );
        let off = layer("disable_telemetry = false\n");
        assert!(keys(&crate::merge::merge(None, Some(&off))).is_empty());
    }
}
