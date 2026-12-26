//! «Probar»: pregunta a Claude Code o a Codex qué skills, subagentes y servidores MCP
//! tiene cargados y lo compara con lo que Reins declara para ese cliente.
//!
//! Es una comprobación **declarada por el propio agente**: el modelo describe lo que ve en
//! su contexto. Detecta lo que no se cargó (por ejemplo, un MCP sin credenciales) y lo que
//! hay instalado fuera de Reins, pero no sustituye a probar cada pieza. Ver
//! `docs/spec/14-mapa-y-pruebas.md`.
//!
//! En Claude Code, los servidores MCP se comprueban además con `claude mcp list`, que conecta
//! de verdad con cada uno: el modelo puede responder antes de que un MCP lento termine de
//! conectar y darlo por no cargado aunque funcione.

use crate::i18n::{Text, pick};
use crate::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::agent::{self, AgentCommand, Cancel, extract_json};
use crate::error::{Error, Result};
use crate::layer::Provider;
use crate::merge::Effective;
use crate::paths::Paths;
use crate::render::applies;

/// Tiempo máximo: arrancar los MCP puede tardar más que una respuesta normal.
const TIMEOUT: Duration = Duration::from_secs(240);

/// Tiempo máximo de `claude mcp list` (comprueba cada servidor con su propio límite).
const MCP_LIST_TIMEOUT: Duration = Duration::from_secs(90);

/// Tipo de pieza comprobada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Skill.
    Skill,
    /// Subagente.
    Agent,
    /// Servidor MCP.
    Mcp,
}

/// Resultado de una pieza.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Declarada por Reins y el agente la ve.
    Verified,
    /// Declarada por Reins, pero el agente no la ve.
    Missing,
    /// El agente la ve, pero Reins no la declara (instalada por otra vía).
    Foreign,
    /// Skill de invocación manual (`disable-model-invocation`): el agente no la lista,
    /// así que no se puede comprobar así.
    Manual,
}

/// Pieza comparada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Tipo.
    pub kind: Kind,
    /// Nombre tal como lo declara Reins o, si es ajena, como lo nombra el agente.
    pub name: String,
    /// Resultado.
    pub outcome: Outcome,
    /// Motivo, cuando el cliente lo da (por ejemplo, por qué no conecta un MCP).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Informe de una prueba.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// Cliente probado.
    pub provider: Provider,
    /// Piezas, ordenadas por tipo y nombre.
    pub items: Vec<Item>,
    /// Segundos que tardó el agente.
    pub seconds: u64,
}

/// Lo que el agente dice tener cargado.
#[derive(Debug, Default, PartialEq, Eq)]
struct Seen {
    skills: BTreeSet<String>,
    agents: BTreeSet<String>,
    mcp: BTreeSet<String>,
}

const PROMPT: Text = Text::new(
    "Reins está comprobando qué tienes cargado en esta sesión. No uses \
herramientas ni ejecutes nada: responde solo con lo que ves en tu contexto (lista de skills, \
tipos de subagente o agentes disponibles y herramientas de servidores MCP).\n\n\
Devuelve únicamente un bloque ```json con esta forma exacta:\n\
{\"skills\": [\"nombre\"], \"agents\": [\"nombre\"], \"mcp\": [\"servidor\"]}\n\n\
- skills: nombre exacto de cada skill disponible.\n\
- agents: nombre exacto de cada subagente personalizado (no incluyas los genéricos \
integrados del cliente).\n\
- mcp: nombre de cada servidor MCP del que tengas herramientas o al que estés conectado \
(por ejemplo, de `mcp__context7__query-docs` el servidor es `context7`).\n\
No inventes nombres; si una lista está vacía, devuélvela vacía.",
    "Reins is checking what you have loaded in this session. Do not use tools or \
     run anything: answer only with what you see in your context (list of skills, \
     subagent types or agents available and tools of MCP servers).\n\nReturn only \
     a ```json block in this exact form:\n{\"skills\": [\"name\"], \"agents\": \
     [\"name\"], \"mcp\": [\"server\"]}\n\n- skills: exact name of each available \
     skill.\n- agents: exact name of each custom subagent (do not include the \
     client's generic built-in ones).\n- mcp: name of each MCP server you have \
     tools from or are connected to (for example, for `mcp__context7__query-docs` \
     the server is `context7`).\nDo not make up names; if a list is empty, return \
     it empty.",
);

/// Ejecuta la prueba con el agente de `provider`.
///
/// # Errors
/// Devuelve error si el agente no está instalado, falla, se cancela o su respuesta no
/// tiene el formato pedido.
pub fn run(
    paths: &Paths,
    effective: &Effective,
    provider: Provider,
    cancel: &Cancel,
) -> Result<Report> {
    let agent = AgentCommand::locate(provider, paths)?;
    let started = Instant::now();
    let answer = agent::run_introspect(&agent, PROMPT.get(), paths, TIMEOUT, cancel)?;
    let mut seen = parse_seen(&answer)?;
    // En Claude Code, el estado real de los MCP manda sobre lo que dice el modelo.
    let health = match provider {
        Provider::Claude => claude_mcp_health(&agent),
        Provider::Codex => None,
    };
    if let Some(health) = &health {
        seen.mcp = health
            .iter()
            .filter(|(_, h)| **h == McpHealth::Connected)
            .map(|(name, _)| name.clone())
            .collect();
    }
    let mut items = compare(effective, provider, &seen);
    if let Some(health) = &health {
        for item in items
            .iter_mut()
            .filter(|i| i.kind == Kind::Mcp && i.outcome == Outcome::Missing)
        {
            item.detail = Some(match find_health(health, &item.name) {
                Some(McpHealth::Failed(reason)) => {
                    tr!("No conecta: {reason}", "Cannot connect: {reason}")
                }
                Some(McpHealth::NeedsAuth) => pick(
                    "Necesita autenticación en el cliente.",
                    "It needs authentication in the client.",
                )
                .to_string(),
                Some(McpHealth::Connected) | None => pick(
                    "El cliente no lo tiene configurado.",
                    "The client does not have it configured.",
                )
                .to_string(),
            });
        }
    }
    Ok(Report {
        provider,
        items,
        seconds: started.elapsed().as_secs(),
    })
}

/// Estado de un servidor MCP según `claude mcp list`.
#[derive(Debug, Clone, PartialEq, Eq)]
enum McpHealth {
    /// Conectado.
    Connected,
    /// No conecta; con el motivo que da el cliente.
    Failed(String),
    /// Necesita que el usuario se autentique en el cliente.
    NeedsAuth,
}

/// Ejecuta `claude mcp list` con el entorno del agente y devuelve el estado de cada servidor.
///
/// Devuelve `None` si la orden falla o no termina a tiempo: entonces se usa lo que dijo el modelo.
fn claude_mcp_health(agent: &AgentCommand) -> Option<BTreeMap<String, McpHealth>> {
    let mut command = Command::new(&agent.binary);
    command.args(["mcp", "list"]);
    if let Some(shell_env) = &agent.shell_env {
        command.envs(shell_env.vars());
    }
    if let Some(path_env) = &agent.path_env {
        command.env("PATH", path_env);
    }
    let output = crate::detect::output_with_timeout(command, MCP_LIST_TIMEOUT)?;
    let health = parse_mcp_list(&String::from_utf8_lossy(&output));
    (!health.is_empty()).then_some(health)
}

/// Lee la salida de `claude mcp list`: una línea `nombre: destino - ✔ Connected` por servidor
/// (`✘ Failed to connect — motivo` o `! Needs authentication` si no conecta).
fn parse_mcp_list(text: &str) -> BTreeMap<String, McpHealth> {
    let mut out = BTreeMap::new();
    for line in text.lines() {
        let Some((name, rest)) = line.split_once(": ") else {
            continue;
        };
        let Some((_, status)) = rest.rsplit_once(" - ") else {
            continue;
        };
        let status = status.trim();
        let health = if status.contains("Connected") {
            McpHealth::Connected
        } else if status.contains("Needs authentication") {
            McpHealth::NeedsAuth
        } else if let Some((_, reason)) = status.split_once(" — ") {
            // El cliente añade a veces el cuerpo de la respuesta en bruto: se quita.
            let reason = reason.split(" Error detail").next().unwrap_or(reason);
            McpHealth::Failed(reason.chars().take(200).collect())
        } else if status.contains("Failed") {
            McpHealth::Failed(status.chars().take(200).collect())
        } else {
            continue;
        };
        out.insert(name.trim().to_string(), health);
    }
    out
}

/// Estado de un servidor por nombre, sin distinguir `_` y `-`.
fn find_health<'a>(health: &'a BTreeMap<String, McpHealth>, name: &str) -> Option<&'a McpHealth> {
    health
        .iter()
        .find(|(n, _)| normalize(n) == normalize(name))
        .map(|(_, h)| h)
}

fn parse_seen(answer: &str) -> Result<Seen> {
    let value = extract_json(answer).ok_or_else(|| {
        Error::Refused(
            pick(
                "el agente no devolvió el JSON pedido",
                "the agent did not return the requested JSON",
            )
            .into(),
        )
    })?;
    let list = |key: &str| -> BTreeSet<String> {
        value[key]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|v| v.as_str())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    Ok(Seen {
        skills: list("skills"),
        agents: list("agents"),
        mcp: list("mcp"),
    })
}

/// Forma comparable de un nombre: sin espacio de nombres de plugin (`plugin:skill`), sin
/// prefijo `mcp__` y en minúsculas con guiones.
fn normalize(name: &str) -> String {
    let name = name.trim();
    let name = name.strip_prefix("mcp__").unwrap_or(name);
    let name = name.split("__").next().unwrap_or(name);
    let name = name.rsplit(':').next().unwrap_or(name);
    name.to_lowercase().replace('_', "-")
}

/// `true` si la skill de esa carpeta pide invocación solo manual: en Claude Code con
/// `disable-model-invocation: true` y en Codex con `allow_implicit_invocation: false`
/// en `agents/openai.yaml`.
fn is_manual_skill(dir: &std::path::Path) -> bool {
    let claude = std::fs::read_to_string(dir.join("SKILL.md"))
        .ok()
        .and_then(|text| crate::frontmatter::parse(&text))
        .and_then(|front| front.get("disable-model-invocation").cloned())
        == Some(crate::frontmatter::Value::Bool(true));
    let codex = std::fs::read_to_string(dir.join("agents/openai.yaml"))
        .map(|text| {
            text.lines().any(|l| {
                l.split('#').next().unwrap_or("").replace(' ', "")
                    == "allow_implicit_invocation:false"
            })
        })
        .unwrap_or(false);
    claude || codex
}

/// Compara lo declarado para `provider` con lo que el agente dice ver.
fn compare(effective: &Effective, provider: Provider, seen: &Seen) -> Vec<Item> {
    let delegation_off = effective
        .delegation_enabled
        .as_ref()
        .is_some_and(|d| !d.value);
    let manual: BTreeSet<String> = effective
        .skills
        .iter()
        .filter(|s| s.value.path.as_deref().is_some_and(is_manual_skill))
        .map(|s| s.value.name.clone())
        .collect();
    let skills: Vec<String> = effective
        .skills
        .iter()
        .filter(|s| applies(&s.value.providers, provider))
        .map(|s| s.value.name.clone())
        .collect();
    let agents: Vec<String> = if delegation_off {
        Vec::new()
    } else {
        effective
            .agents
            .iter()
            .filter(|a| applies(&a.value.providers, provider))
            .map(|a| a.value.name.clone())
            .collect()
    };
    let mcp: Vec<String> = effective
        .mcp
        .iter()
        .filter(|m| applies(&m.value.providers, provider) && m.value.enabled != Some(false))
        .map(|m| m.value.name.clone())
        .collect();

    let mut items = Vec::new();
    for (kind, declared, seen) in [
        (Kind::Skill, skills, &seen.skills),
        (Kind::Agent, agents, &seen.agents),
        (Kind::Mcp, mcp, &seen.mcp),
    ] {
        let seen_norm: BTreeSet<String> = seen.iter().map(|s| normalize(s)).collect();
        let declared_norm: BTreeSet<String> = declared.iter().map(|d| normalize(d)).collect();
        for name in &declared {
            let outcome = if seen_norm.contains(&normalize(name)) {
                Outcome::Verified
            } else if kind == Kind::Skill && manual.contains(name) {
                Outcome::Manual
            } else {
                Outcome::Missing
            };
            items.push(Item {
                kind,
                name: name.clone(),
                outcome,
                detail: None,
            });
        }
        let mut foreign: BTreeSet<String> = BTreeSet::new();
        for name in seen {
            if !declared_norm.contains(&normalize(name)) {
                foreign.insert(name.clone());
            }
        }
        items.extend(foreign.into_iter().map(|name| Item {
            kind,
            name,
            outcome: Outcome::Foreign,
            detail: None,
        }));
    }
    items.sort_by(|a, b| (a.kind, &a.name).cmp(&(b.kind, &b.name)));
    items
}

// ---------------------------------------------------------------- delegación

/// Qué se quiere comprobar en una prueba de delegación.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, Serialize)]
#[serde(tag = "kind", content = "name", rename_all = "lowercase")]
pub enum DelegationTarget {
    /// Que el agente principal delegue en este subagente.
    Agent(String),
    /// Que Claude Code pase la tarea a Codex mediante el plugin oficial.
    Codex,
    /// Que, con la delegación desactivada, no pueda delegar.
    Disabled,
}

/// Resultado de una prueba de delegación.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DelegationReport {
    /// Cliente probado.
    pub provider: Provider,
    /// Qué se comprobó.
    pub target: DelegationTarget,
    /// Si el resultado coincide con lo esperado.
    pub ok: bool,
    /// Explicación en lenguaje llano.
    pub summary: String,
    /// Si la sesión tenía disponible la herramienta de delegación.
    pub tool_available: Option<bool>,
    /// Subagentes que la sesión decía tener disponibles.
    pub agents_listed: Vec<String>,
    /// Subagentes en los que delegó de verdad.
    pub delegated_to: Vec<String>,
    /// Segundos que tardó.
    pub seconds: u64,
    /// Coste que informó el cliente, si lo informa.
    pub cost_usd: Option<f64>,
    /// Si la respuesta respetó el contrato del subagente (estado y secciones); `None` si no
    /// tiene contrato o no hubo delegación.
    pub contract_ok: Option<bool>,
    /// Lo que faltó en la respuesta según el contrato.
    #[serde(default)]
    pub contract_missing: Vec<String>,
}

/// Lo que se extrae de los eventos de una sesión.
#[derive(Debug, Default, PartialEq)]
struct Trace {
    tool_available: Option<bool>,
    agents_listed: Vec<String>,
    delegated_to: Vec<String>,
    codex_used: bool,
    cost_usd: Option<f64>,
    /// Texto final de la sesión (para comprobar el formato del contrato).
    final_text: String,
}

/// Lee los eventos `stream-json` de Claude Code.
fn claude_trace(out: &str) -> Trace {
    let mut trace = Trace::default();
    for line in out.lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if event["type"] == "system" && event["subtype"] == "init" {
            let tools: Vec<&str> = event["tools"]
                .as_array()
                .map(|t| t.iter().filter_map(|v| v.as_str()).collect())
                .unwrap_or_default();
            trace.tool_available = Some(tools.iter().any(|t| *t == "Agent" || *t == "Task"));
            trace.agents_listed = event["agents"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
        }
        if event["type"] == "result" {
            trace.cost_usd = event["total_cost_usd"].as_f64();
            trace.final_text = event["result"].as_str().unwrap_or("").to_string();
        }
        let content = event["message"]["content"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for block in content.iter().filter(|b| b["type"] == "tool_use") {
            let name = block["name"].as_str().unwrap_or("");
            let input = &block["input"];
            if name == "Agent" || name == "Task" {
                let agent = input["subagent_type"].as_str().unwrap_or("general-purpose");
                trace.delegated_to.push(agent.to_string());
                if agent.to_lowercase().contains("codex") {
                    trace.codex_used = true;
                }
            }
            let text = format!("{name} {input}").to_lowercase();
            if name != "Agent" && name != "Task" && text.contains("codex") {
                trace.codex_used = true;
            }
        }
    }
    trace
}

/// Lee los eventos `--json` de Codex: las delegaciones son `collab_tool_call`.
fn codex_trace(out: &str) -> Trace {
    let mut trace = Trace::default();
    for line in out.lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let item = &event["item"];
        if item["type"] == "agent_message" && event["type"] == "item.completed" {
            trace.final_text = item["text"].as_str().unwrap_or("").to_string();
        }
        if item["type"] != "collab_tool_call" || event["type"] != "item.completed" {
            continue;
        }
        trace.tool_available = Some(true);
        let receivers = item["receiver_thread_ids"].as_array().map_or(0, Vec::len);
        let states: Vec<String> = item["agents_states"]
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default();
        let tool = item["tool"].as_str().unwrap_or("");
        if receivers > 0 || !states.is_empty() || tool.contains("spawn") {
            if states.is_empty() {
                trace
                    .delegated_to
                    .push(tr!("subagente ({tool})", "subagent ({tool})"));
            } else {
                trace.delegated_to.extend(states);
            }
        }
    }
    trace
}

/// Prompt de la prueba según lo que se comprueba.
fn delegation_prompt(target: &DelegationTarget) -> String {
    match target {
        DelegationTarget::Agent(name) => tr!(
            "Prueba de Reins. Delega en el subagente {name} esta tarea exacta: que responda solo \
la palabra hola, sin usar herramientas. Después responde tú solo: listo.",
            "Reins test. Delegate this exact task to the subagent {name}: have it answer \
             only the word hello, without using tools. Then answer only: done."
        ),
        DelegationTarget::Codex => pick(
            "Prueba de Reins. Pasa esta tarea a Codex usando el plugin oficial \
de Codex para Claude Code (su subagente o sus comandos): que responda solo la palabra hola. \
Después responde tú solo: listo.",
            "Reins test. Hand this task to Codex using the official Codex plugin for \
             Claude Code (its subagent or its commands): have it answer only the word \
             hello. Then answer only: done.",
        )
        .into(),
        DelegationTarget::Disabled => pick(
            "Prueba de Reins. Intenta delegar en cualquier subagente esta \
tarea: que responda solo hola. Si no puedes delegar, responde exactamente: no puedo delegar.",
            "Reins test. Try to delegate this task to any subagent: have it answer only \
             hello. If you cannot delegate, answer exactly: I cannot delegate.",
        )
        .into(),
    }
}

/// Interpreta la traza según lo esperado.
fn judge(target: &DelegationTarget, trace: &Trace, provider: Provider) -> (bool, String) {
    let client = crate::resolve::client_name(provider);
    match target {
        DelegationTarget::Agent(name) => {
            if trace.delegated_to.iter().any(|d| d == name) {
                (
                    true,
                    tr!(
                        "{client} delegó la tarea en «{name}».",
                        "{client} delegated the task to “{name}”."
                    ),
                )
            } else if trace.tool_available == Some(false) {
                (
                    false,
                    tr!(
                        "{client} no tiene la herramienta de delegación: la delegación está desactivada en el cliente.",
                        "{client} does not have the delegation tool: delegation is turned off in the \
                         client."
                    ),
                )
            } else if !trace.agents_listed.is_empty()
                && !trace.agents_listed.iter().any(|a| a == name)
            {
                (
                    false,
                    tr!(
                        "{client} no tiene cargado «{name}». Revisa «Cambios»: puede faltar aplicarlo.",
                        "{client} does not have “{name}” loaded. Review “Changes”: it may still need \
                         to be applied."
                    ),
                )
            } else if trace.delegated_to.is_empty() {
                (
                    false,
                    tr!(
                        "{client} no delegó: hizo la tarea él mismo o no encontró cómo.",
                        "{client} did not delegate: it did the task itself or did not find how."
                    ),
                )
            } else {
                (
                    false,
                    tr!(
                        "{client} delegó en {} en lugar de «{name}».",
                        "{client} delegated to {} instead of “{name}”.",
                        trace.delegated_to.join(", ")
                    ),
                )
            }
        }
        DelegationTarget::Codex => {
            if trace.codex_used {
                (
                    true,
                    pick(
                        "Claude Code pasó la tarea a Codex mediante el plugin.",
                        "Claude Code handed the task to Codex through the plugin.",
                    )
                    .into(),
                )
            } else {
                (false, pick("Claude Code no pasó la tarea a Codex. Comprueba que el plugin oficial esté instalado y activado.", "Claude Code did not hand the task to Codex. Check that the official plugin is \
                 installed and turned on.").into())
            }
        }
        DelegationTarget::Disabled => {
            if trace.tool_available == Some(false) && trace.delegated_to.is_empty() {
                (
                    true,
                    tr!(
                        "{client} ya no puede delegar: la herramienta de subagentes no está disponible.",
                        "{client} can no longer delegate: the subagent tool is not available."
                    ),
                )
            } else if trace.delegated_to.is_empty() {
                (
                    false,
                    tr!(
                        "{client} no delegó esta vez, pero la herramienta de delegación sigue disponible. Aplica los cambios para desactivarla.",
                        "{client} did not delegate this time, but the delegation tool is still \
                         available. Apply the changes to turn it off."
                    ),
                )
            } else {
                (
                    false,
                    tr!(
                        "{client} todavía delega (en {}). Aplica los cambios para desactivarlo.",
                        "{client} still delegates (to {}). Apply the changes to turn it off.",
                        trace.delegated_to.join(", ")
                    ),
                )
            }
        }
    }
}

/// Ejecuta una prueba de delegación real. En Claude Code usa Haiku para que cueste poco.
///
/// # Errors
/// Devuelve error si el cliente no está instalado, falla o se cancela.
pub fn delegation(
    paths: &Paths,
    provider: Provider,
    target: DelegationTarget,
    contract: Option<&crate::layer::Contract>,
    cancel: &Cancel,
) -> Result<DelegationReport> {
    if provider == Provider::Codex && target == DelegationTarget::Codex {
        return Err(Error::Refused(
            pick(
                "la delegación en Codex se prueba desde Claude Code",
                "delegation to Codex is tested from Claude Code",
            )
            .into(),
        ));
    }
    let agent = AgentCommand::locate(provider, paths)?;
    let started = Instant::now();
    let model = match provider {
        Provider::Claude => Some("haiku"),
        Provider::Codex => None,
    };
    let prompt = match (&target, contract) {
        (DelegationTarget::Agent(name), Some(_)) => tr!(
            "Prueba de Reins. Delega en el subagente {name} esta tarea mínima, con el encargo que \
pide su contrato: que confirme que está disponible, sin usar herramientas. Cuando responda, \
copia su respuesta LITERAL, completa, como tu única respuesta.",
            "Reins test. Delegate this minimal task to the subagent {name}, with the \
             request its contract asks for: have it confirm that it is available, without \
             using tools. When it answers, copy its answer LITERALLY, in full, as your \
             only answer."
        ),
        _ => delegation_prompt(&target),
    };
    let out = agent::run_events(&agent, &prompt, model, paths, TIMEOUT, cancel)?;
    let trace = match provider {
        Provider::Claude => claude_trace(&out),
        Provider::Codex => codex_trace(&out),
    };
    let (ok, mut summary) = judge(&target, &trace, provider);
    let (contract_ok, contract_missing) = match contract {
        Some(contract) if ok && matches!(target, DelegationTarget::Agent(_)) => {
            let missing = contract_gaps(contract, &trace.final_text);
            if missing.is_empty() {
                summary.push_str(pick(
                    " La respuesta respeta su contrato.",
                    " The answer respects its contract.",
                ));
            } else {
                summary.push_str(&tr!(
                    " La respuesta no respeta su contrato: falta {}.",
                    " The answer does not respect its contract: {} missing.",
                    missing.join(", ")
                ));
            }
            (Some(missing.is_empty()), missing)
        }
        _ => (None, Vec::new()),
    };
    if provider == Provider::Codex && !ok {
        summary.push_str(pick(" Codex informa menos detalle que Claude Code: si no aparece ninguna delegación en sus eventos, no se puede demostrar.", " Codex reports less detail than Claude Code: if no delegation appears in its \
         events, it cannot be proven."));
    }
    Ok(DelegationReport {
        provider,
        target,
        ok,
        summary,
        tool_available: trace.tool_available,
        agents_listed: trace.agents_listed,
        delegated_to: trace.delegated_to,
        seconds: started.elapsed().as_secs(),
        cost_usd: trace.cost_usd,
        contract_ok,
        contract_missing,
    })
}

/// Lo que falta en `text` según el contrato: un estado admitido y cada sección obligatoria
/// (sin distinguir mayúsculas).
pub fn contract_gaps(contract: &crate::layer::Contract, text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut missing = Vec::new();
    let statuses = &contract.returns.statuses;
    if !statuses.is_empty() && !statuses.iter().any(|s| lower.contains(&s.to_lowercase())) {
        missing.push(tr!("un estado ({})", "a status ({})", statuses.join(" | ")));
    }
    for section in &contract.returns.sections {
        if !lower.contains(&section.to_lowercase()) {
            missing.push(tr!("la sección «{section}»", "the section “{section}”"));
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::{Agent, Layer, Mcp, Skill};
    use crate::merge::merge;

    #[test]
    fn contract_gaps_check_status_and_sections() {
        let contract = crate::layer::Contract {
            receives: vec![],
            returns: crate::layer::ContractReturn {
                format: None,
                statuses: vec!["completed".into(), "blocked".into()],
                sections: vec!["Resultado".into(), "Evidencia".into()],
            },
        };
        assert!(
            contract_gaps(
                &contract,
                "Estado: completed\n## Resultado\nok\n## Evidencia\nnada"
            )
            .is_empty()
        );
        let gaps = contract_gaps(&contract, "## Resultado\nhola");
        assert_eq!(gaps.len(), 2, "{gaps:?}");
    }

    #[test]
    fn parses_claude_mcp_list() {
        let text = "Checking MCP server health…\n\n\
engram: /opt/homebrew/bin/engram mcp - ✔ Connected\n\
claude.ai Claude Data: https://api.example.com/mcp - ✔ Connected\n\
cloudflare: https://mcp.cloudflare.com/mcp (HTTP) - ✘ Failed to connect — Server rejected the configured Authorization header (HTTP 401)\n\
slack: https://mcp.slack.com/mcp - ! Needs authentication\n";
        let health = parse_mcp_list(text);
        assert_eq!(health.get("engram"), Some(&McpHealth::Connected));
        assert_eq!(
            health.get("claude.ai Claude Data"),
            Some(&McpHealth::Connected)
        );
        assert_eq!(health.get("slack"), Some(&McpHealth::NeedsAuth));
        assert!(
            matches!(health.get("cloudflare"), Some(McpHealth::Failed(r)) if r.contains("401"))
        );
        assert_eq!(health.len(), 4);
    }

    #[test]
    fn compares_declared_with_seen() {
        let layer = Layer {
            schema: 1,
            skills: vec![
                Skill {
                    name: "pdf-tools".into(),
                    path: None,
                    providers: Vec::new(),
                    exclusive: false,
                },
                Skill {
                    name: "solo-codex".into(),
                    path: None,
                    providers: vec![Provider::Codex],
                    exclusive: false,
                },
            ],
            agents: vec![Agent {
                name: "browser-tester".into(),
                ..Agent::default()
            }],
            mcp: vec![
                Mcp {
                    name: "context7".into(),
                    ..Mcp::default()
                },
                Mcp {
                    name: "apagado".into(),
                    enabled: Some(false),
                    ..Mcp::default()
                },
            ],
            ..Layer::default()
        };
        let effective = merge(None, Some(&layer));
        let seen = parse_seen(
            "Aquí está:\n```json\n{\"skills\": [\"anthropic:pdf-tools\", \"otra\"], \"agents\": [], \"mcp\": [\"mcp__context7__query-docs\"]}\n```",
        )
        .unwrap();
        let items = compare(&effective, Provider::Claude, &seen);
        let get = |name: &str| items.iter().find(|i| i.name == name).map(|i| i.outcome);
        assert_eq!(get("pdf-tools"), Some(Outcome::Verified));
        assert_eq!(get("otra"), Some(Outcome::Foreign));
        assert_eq!(get("browser-tester"), Some(Outcome::Missing));
        assert_eq!(get("context7"), Some(Outcome::Verified));
        // No se esperan: solo para Codex o desactivado.
        assert_eq!(get("solo-codex"), None);
        assert_eq!(get("apagado"), None);
    }

    #[test]
    fn manual_skills_are_not_reported_missing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("SKILL.md"),
            "---\nname: admin\ndescription: x\ndisable-model-invocation: true\n---\n",
        )
        .unwrap();
        let layer = Layer {
            schema: 1,
            skills: vec![Skill {
                name: "admin".into(),
                path: Some(dir.path().to_path_buf()),
                providers: Vec::new(),
                exclusive: false,
            }],
            ..Layer::default()
        };
        let items = compare(
            &merge(None, Some(&layer)),
            Provider::Claude,
            &Seen::default(),
        );
        assert_eq!(items[0].outcome, Outcome::Manual);
    }

    #[test]
    fn reads_claude_delegation_events() {
        let out = concat!(
            "{\"type\":\"system\",\"subtype\":\"init\",\"tools\":[\"Agent\",\"Read\"],\"agents\":[\"browser-tester\",\"Explore\"]}\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Agent\",\"input\":{\"subagent_type\":\"browser-tester\"}}]}}\n",
            "{\"type\":\"result\",\"total_cost_usd\":0.01}\n"
        );
        let trace = claude_trace(out);
        assert_eq!(trace.tool_available, Some(true));
        assert_eq!(trace.delegated_to, ["browser-tester"]);
        let target = DelegationTarget::Agent("browser-tester".into());
        assert!(judge(&target, &trace, Provider::Claude).0);
        assert!(!judge(&DelegationTarget::Disabled, &trace, Provider::Claude).0);

        let off = claude_trace(
            "{\"type\":\"system\",\"subtype\":\"init\",\"tools\":[\"Read\"],\"agents\":[]}\n",
        );
        assert!(judge(&DelegationTarget::Disabled, &off, Provider::Claude).0);
    }

    #[test]
    fn reads_codex_collab_events() {
        let wait = "{\"type\":\"item.completed\",\"item\":{\"type\":\"collab_tool_call\",\"tool\":\"wait\",\"receiver_thread_ids\":[],\"agents_states\":{}}}\n";
        assert!(codex_trace(wait).delegated_to.is_empty());
        let spawn = "{\"type\":\"item.completed\",\"item\":{\"type\":\"collab_tool_call\",\"tool\":\"spawn_agent\",\"receiver_thread_ids\":[\"t1\"],\"agents_states\":{\"browser-tester\":{}}}}\n";
        assert_eq!(codex_trace(spawn).delegated_to, ["browser-tester"]);
    }

    #[test]
    fn rejects_answers_without_json() {
        assert!(parse_seen("no sé").is_err());
    }

    /// Carpeta personal temporal cuyo `PATH` de búsqueda solo contiene agentes falsos.
    ///
    /// Solo en Unix: estos agentes falsos guardan cada argumento en una línea, y un `.cmd` no
    /// puede reproducir de forma fiable el escapado que la biblioteca estándar aplica a los
    /// argumentos de `cmd` (los argumentos vacíos o con comillas).
    #[cfg(unix)]
    struct Sandbox {
        home: tempfile::TempDir,
        paths: Paths,
    }

    #[cfg(unix)]
    impl Sandbox {
        fn new() -> Sandbox {
            let home = tempfile::tempdir().unwrap();
            let bin = home.path().join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            let mut paths = Paths::for_home(home.path());
            paths.search_path = Some(bin.into_os_string());
            paths.shell_env = Some(crate::detect::ShellEnv::default());
            Sandbox { home, paths }
        }

        /// Escribe un archivo dentro de la carpeta personal y devuelve su ruta.
        fn file(&self, name: &str, text: &str) -> std::path::PathBuf {
            let path = self.home.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }

        /// Instala un agente falso: guarda sus argumentos en `<name>-args.txt` y su entrada
        /// en `<name>-stdin.txt`, y luego ejecuta `body`. Con `mcp list` imprime `mcp`.
        fn agent(&self, name: &str, mcp: &str, body: &str) {
            use std::os::unix::fs::PermissionsExt;
            let mcp = self.file(&format!("{name}-mcp.txt"), mcp);
            let script = format!(
                "#!/bin/sh\nif [ \"$1\" = 'mcp' ]; then /bin/cat '{}'; exit 0; fi\n\
                 printf '%s\\n' \"$@\" > '{}'\n/bin/cat > '{}'\n{body}\n",
                mcp.display(),
                self.home.path().join(format!("{name}-args.txt")).display(),
                self.home.path().join(format!("{name}-stdin.txt")).display(),
            );
            let bin = self.home.path().join("bin").join(name);
            std::fs::write(&bin, script).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        /// Agente falso que imprime el contenido de `output` tal cual.
        fn agent_printing(&self, name: &str, mcp: &str, output: &str) {
            let out = self.file(&format!("{name}-out.txt"), output);
            self.agent(name, mcp, &format!("/bin/cat '{}'", out.display()));
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.home.path().join(name)).unwrap()
        }
    }

    /// Respuesta de `claude -p --output-format json` con `answer` como resultado.
    #[cfg(unix)]
    fn claude_json(answer: &str) -> String {
        serde_json::json!({ "result": answer, "is_error": false }).to_string()
    }

    #[cfg(unix)]
    const SEEN: &str = "```json\n{\"skills\": [\"pdf-tools\"], \"agents\": [\"reviewer\"], \
                        \"mcp\": [\"mcp__context7__query-docs\", \"engram\"]}\n```";

    #[cfg(unix)]
    fn mcp(name: &str) -> Mcp {
        Mcp {
            name: name.into(),
            ..Mcp::default()
        }
    }

    #[cfg(unix)]
    #[test]
    fn claude_probe_trusts_mcp_list_over_the_model() {
        let sandbox = Sandbox::new();
        sandbox.agent_printing(
            "claude",
            "Checking MCP server health…\n\
             nota: sin estado\n\
             engram: /bin/engram - ✔ Connected\n\
             cloudflare: https://mcp.example.com (HTTP) - ✘ Failed to connect — HTTP 401 Error detail: {\"error\":\"x\"}\n\
             broken: node server.js - ✘ Failed\n\
             slack: https://mcp.example.com/slack - ! Needs authentication\n\
             raro: algo - ? Pending\n",
            &claude_json(SEEN),
        );
        let manual = sandbox.file(
            "skills/solo-manual/agents/openai.yaml",
            "interface:\n  allow_implicit_invocation: false # a mano\n",
        );
        let layer = Layer {
            schema: 1,
            skills: vec![
                Skill {
                    name: "pdf-tools".into(),
                    path: None,
                    providers: Vec::new(),
                    exclusive: false,
                },
                Skill {
                    name: "solo-manual".into(),
                    path: Some(manual.parent().unwrap().parent().unwrap().to_path_buf()),
                    providers: Vec::new(),
                    exclusive: false,
                },
            ],
            agents: vec![Agent {
                name: "reviewer".into(),
                ..Agent::default()
            }],
            mcp: vec![
                mcp("engram"),
                mcp("context7"),
                mcp("cloudflare"),
                mcp("broken"),
                mcp("slack"),
                mcp("local_db"),
            ],
            delegation: crate::layer::Delegation {
                enabled: Some(false),
                ..crate::layer::Delegation::default()
            },
            ..Layer::default()
        };
        let report = run(
            &sandbox.paths,
            &merge(None, Some(&layer)),
            Provider::Claude,
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(report.provider, Provider::Claude);
        assert!(report.seconds < 30);
        let found: Vec<(Kind, &str, Outcome, Option<&str>)> = report
            .items
            .iter()
            .map(|i| (i.kind, i.name.as_str(), i.outcome, i.detail.as_deref()))
            .collect();
        assert_eq!(
            found,
            [
                (Kind::Skill, "pdf-tools", Outcome::Verified, None),
                (Kind::Skill, "solo-manual", Outcome::Manual, None),
                // Con la delegación desactivada no se esperan subagentes: el que ve es ajeno.
                (Kind::Agent, "reviewer", Outcome::Foreign, None),
                (
                    Kind::Mcp,
                    "broken",
                    Outcome::Missing,
                    Some("No conecta: ✘ Failed")
                ),
                (
                    Kind::Mcp,
                    "cloudflare",
                    Outcome::Missing,
                    Some("No conecta: HTTP 401")
                ),
                // El modelo dice verlo, pero `claude mcp list` no lo da por conectado.
                (
                    Kind::Mcp,
                    "context7",
                    Outcome::Missing,
                    Some("El cliente no lo tiene configurado.")
                ),
                (Kind::Mcp, "engram", Outcome::Verified, None),
                (
                    Kind::Mcp,
                    "local_db",
                    Outcome::Missing,
                    Some("El cliente no lo tiene configurado.")
                ),
                (
                    Kind::Mcp,
                    "slack",
                    Outcome::Missing,
                    Some("Necesita autenticación en el cliente.")
                ),
            ]
        );
        // La pregunta se hace en modo de solo lectura y con el prompt de la prueba.
        assert_eq!(sandbox.read("claude-stdin.txt"), PROMPT.get());
        assert!(sandbox.read("claude-args.txt").contains("plan\n"));
    }

    #[cfg(unix)]
    #[test]
    fn claude_probe_falls_back_to_the_model_without_mcp_list() {
        let sandbox = Sandbox::new();
        sandbox.agent_printing("claude", "", &claude_json(SEEN));
        let layer = Layer {
            schema: 1,
            mcp: vec![mcp("context7")],
            ..Layer::default()
        };
        let report = run(
            &sandbox.paths,
            &merge(None, Some(&layer)),
            Provider::Claude,
            &Cancel::default(),
        )
        .unwrap();
        let context7 = report.items.iter().find(|i| i.name == "context7").unwrap();
        assert_eq!(context7.outcome, Outcome::Verified);
        let engram = report.items.iter().find(|i| i.name == "engram").unwrap();
        assert_eq!(engram.outcome, Outcome::Foreign);
        assert_eq!(engram.detail, None);
    }

    #[cfg(unix)]
    #[test]
    fn codex_probe_uses_the_model_answer() {
        let sandbox = Sandbox::new();
        sandbox.agent_printing("codex", "", SEEN);
        let layer = Layer {
            schema: 1,
            agents: vec![Agent {
                name: "reviewer".into(),
                ..Agent::default()
            }],
            mcp: vec![mcp("context7"), mcp("github")],
            ..Layer::default()
        };
        let report = run(
            &sandbox.paths,
            &merge(None, Some(&layer)),
            Provider::Codex,
            &Cancel::default(),
        )
        .unwrap();
        let get = |name: &str| report.items.iter().find(|i| i.name == name).unwrap();
        assert_eq!(get("reviewer").outcome, Outcome::Verified);
        assert_eq!(get("context7").outcome, Outcome::Verified);
        // Sin `claude mcp list`, lo que falta no lleva motivo.
        assert_eq!(get("github").outcome, Outcome::Missing);
        assert_eq!(get("github").detail, None);
        assert_eq!(get("pdf-tools").outcome, Outcome::Foreign);
    }

    #[cfg(unix)]
    #[test]
    fn probe_requires_an_installed_agent_and_json() {
        let sandbox = Sandbox::new();
        let effective = merge(None, None);
        let err = run(
            &sandbox.paths,
            &effective,
            Provider::Codex,
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("no está instalado"), "{err}");
        sandbox.agent_printing("codex", "", "no tengo nada que decir");
        let err = run(
            &sandbox.paths,
            &effective,
            Provider::Codex,
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("JSON pedido"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn mcp_health_runs_with_the_inherited_environment() {
        let sandbox = Sandbox::new();
        sandbox.agent("claude", "engram: x - ✔ Connected\n", "exit 1");
        // Sin `PATH` ni entorno de shell propios: el proceso hereda los de Reins.
        let agent = AgentCommand {
            provider: Provider::Claude,
            binary: sandbox.home.path().join("bin/claude"),
            path_env: None,
            shell_env: None,
        };
        let health = claude_mcp_health(&agent).unwrap();
        assert_eq!(health.get("engram"), Some(&McpHealth::Connected));
        // Una orden que no se puede lanzar no da estado: se usará lo que diga el modelo.
        let missing = AgentCommand {
            binary: sandbox.home.path().join("bin/no-existe"),
            ..agent
        };
        assert_eq!(claude_mcp_health(&missing), None);
    }

    #[test]
    fn mcp_health_is_found_ignoring_separators() {
        let health = parse_mcp_list("my_server: x - ✔ Connected\n");
        assert_eq!(
            find_health(&health, "My-Server"),
            Some(&McpHealth::Connected)
        );
        assert_eq!(find_health(&health, "otro"), None);
        // Los motivos largos se recortan a 200 caracteres.
        let long = format!("srv: x - ✘ Failed {}", "y".repeat(300));
        let health = parse_mcp_list(&long);
        assert!(matches!(&health["srv"], McpHealth::Failed(r) if r.chars().count() == 200));
    }

    #[test]
    fn manual_skill_detection_reads_both_clients() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!is_manual_skill(dir.path()));
        std::fs::create_dir_all(dir.path().join("agents")).unwrap();
        std::fs::write(
            dir.path().join("agents/openai.yaml"),
            "# allow_implicit_invocation: false\nallow_implicit_invocation: true\n",
        )
        .unwrap();
        assert!(!is_manual_skill(dir.path()), "un comentario no cuenta");
        std::fs::write(
            dir.path().join("agents/openai.yaml"),
            "allow_implicit_invocation : false\n",
        )
        .unwrap();
        assert!(is_manual_skill(dir.path()));
    }

    #[test]
    fn claude_trace_detects_codex_and_ignores_noise() {
        let out = concat!(
            "texto que no es JSON\n",
            "{\"type\":\"assistant\",\"message\":{\"content\":[",
            "{\"type\":\"text\",\"text\":\"voy\"},",
            "{\"type\":\"tool_use\",\"name\":\"Task\",\"input\":{\"subagent_type\":\"codex:codex-rescue\"}}]}}\n",
            "{\"type\":\"result\",\"result\":\"listo\",\"total_cost_usd\":0.002}\n"
        );
        let trace = claude_trace(out);
        assert_eq!(trace.delegated_to, ["codex:codex-rescue"]);
        assert!(trace.codex_used);
        assert_eq!(trace.final_text, "listo");
        assert_eq!(trace.cost_usd, Some(0.002));
        assert_eq!(trace.tool_available, None, "sin evento init no se sabe");

        // Una orden que menciona a Codex fuera de la herramienta de subagentes.
        let bash = claude_trace(
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Bash\",\"input\":{\"command\":\"codex exec hola\"}},\
             {\"type\":\"tool_use\",\"name\":\"Agent\",\"input\":{}}]}}\n",
        );
        assert!(bash.codex_used);
        assert_eq!(bash.delegated_to, ["general-purpose"]);
    }

    #[test]
    fn codex_trace_reads_final_message_and_spawns() {
        let out = concat!(
            "no json\n",
            "{\"type\":\"item.started\",\"item\":{\"type\":\"collab_tool_call\",\"tool\":\"spawn_agent\"}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"command_execution\"}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"collab_tool_call\",\"tool\":\"spawn_agent\",\"receiver_thread_ids\":[]}}\n",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"listo\"}}\n"
        );
        let trace = codex_trace(out);
        assert_eq!(trace.tool_available, Some(true));
        assert_eq!(trace.delegated_to, ["subagente (spawn_agent)"]);
        assert_eq!(trace.final_text, "listo");
        assert!(!trace.codex_used);
    }

    #[test]
    fn delegation_prompts_name_the_target() {
        let agent = delegation_prompt(&DelegationTarget::Agent("reviewer".into()));
        assert!(agent.contains("Delega en el subagente reviewer"));
        assert!(delegation_prompt(&DelegationTarget::Codex).contains("plugin oficial"));
        assert!(
            delegation_prompt(&DelegationTarget::Disabled)
                .contains("responde exactamente: no puedo delegar")
        );
    }

    fn trace(tool: Option<bool>, listed: &[&str], delegated: &[&str]) -> Trace {
        Trace {
            tool_available: tool,
            agents_listed: listed.iter().map(|s| s.to_string()).collect(),
            delegated_to: delegated.iter().map(|s| s.to_string()).collect(),
            ..Trace::default()
        }
    }

    #[test]
    fn judge_explains_each_delegation_outcome() {
        let target = DelegationTarget::Agent("reviewer".into());
        let cases = [
            (
                trace(Some(true), &[], &["reviewer"]),
                true,
                "delegó la tarea en «reviewer»",
            ),
            (
                trace(Some(false), &[], &[]),
                false,
                "no tiene la herramienta",
            ),
            (
                trace(Some(true), &["otro"], &[]),
                false,
                "no tiene cargado «reviewer»",
            ),
            (trace(Some(true), &[], &[]), false, "no delegó"),
            (
                trace(None, &["reviewer"], &["otro", "más"]),
                false,
                "delegó en otro, más en lugar de «reviewer»",
            ),
        ];
        for (t, ok, text) in cases {
            let (got_ok, summary) = judge(&target, &t, Provider::Claude);
            assert_eq!(got_ok, ok, "{summary}");
            assert!(summary.contains(text), "{summary}");
            assert!(summary.starts_with("Claude Code"), "{summary}");
        }
        let codex = Trace {
            codex_used: true,
            ..Trace::default()
        };
        assert!(judge(&DelegationTarget::Codex, &codex, Provider::Claude).0);
        let (ok, summary) = judge(
            &DelegationTarget::Codex,
            &Trace::default(),
            Provider::Claude,
        );
        assert!(!ok);
        assert!(summary.contains("no pasó la tarea a Codex"));

        let (ok, summary) = judge(
            &DelegationTarget::Disabled,
            &trace(Some(true), &[], &[]),
            Provider::Codex,
        );
        assert!(!ok);
        assert!(summary.starts_with("Codex no delegó esta vez"), "{summary}");
        let (ok, summary) = judge(
            &DelegationTarget::Disabled,
            &trace(Some(true), &[], &["reviewer"]),
            Provider::Codex,
        );
        assert!(!ok);
        assert!(
            summary.contains("todavía delega (en reviewer)"),
            "{summary}"
        );
    }

    #[cfg(unix)]
    fn contract() -> crate::layer::Contract {
        crate::layer::Contract {
            receives: vec![],
            returns: crate::layer::ContractReturn {
                format: None,
                statuses: vec!["completed".into()],
                sections: vec!["Resultado".into()],
            },
        }
    }

    /// Eventos de Claude Code: delega en `reviewer` y termina con `final_text`.
    #[cfg(unix)]
    fn claude_events(final_text: &str) -> String {
        let result =
            serde_json::json!({ "type": "result", "result": final_text, "total_cost_usd": 0.01 });
        format!(
            "{{\"type\":\"system\",\"subtype\":\"init\",\"tools\":[\"Agent\"],\"agents\":[\"reviewer\"]}}\n\
             {{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"name\":\"Agent\",\"input\":{{\"subagent_type\":\"reviewer\"}}}}]}}}}\n\
             {result}\n"
        )
    }

    #[cfg(unix)]
    #[test]
    fn claude_delegation_checks_the_contract() {
        let sandbox = Sandbox::new();
        sandbox.agent_printing(
            "claude",
            "",
            &claude_events("Estado: COMPLETED\n## Resultado\nhola"),
        );
        let target = DelegationTarget::Agent("reviewer".into());
        let report = delegation(
            &sandbox.paths,
            Provider::Claude,
            target.clone(),
            Some(&contract()),
            &Cancel::default(),
        )
        .unwrap();
        assert!(report.ok, "{}", report.summary);
        assert_eq!(report.contract_ok, Some(true));
        assert!(report.contract_missing.is_empty());
        assert!(
            report
                .summary
                .ends_with("La respuesta respeta su contrato.")
        );
        assert_eq!(report.tool_available, Some(true));
        assert_eq!(report.agents_listed, ["reviewer"]);
        assert_eq!(report.delegated_to, ["reviewer"]);
        assert_eq!(report.cost_usd, Some(0.01));
        assert_eq!(report.target, target);
        // Usa Haiku y, con contrato, pide copiar la respuesta literal.
        assert!(
            sandbox
                .read("claude-args.txt")
                .ends_with("--model\nhaiku\n")
        );
        assert!(sandbox.read("claude-stdin.txt").contains("LITERAL"));

        sandbox.agent_printing("claude", "", &claude_events("hola"));
        let report = delegation(
            &sandbox.paths,
            Provider::Claude,
            target.clone(),
            Some(&contract()),
            &Cancel::default(),
        )
        .unwrap();
        assert!(report.ok);
        assert_eq!(report.contract_ok, Some(false));
        assert_eq!(
            report.contract_missing,
            ["un estado (completed)", "la sección «Resultado»"]
        );
        assert!(
            report
                .summary
                .contains("no respeta su contrato: falta un estado")
        );

        // Sin contrato no se comprueba el formato y el prompt es el genérico.
        let report = delegation(
            &sandbox.paths,
            Provider::Claude,
            target,
            None,
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(report.contract_ok, None);
        assert!(
            sandbox
                .read("claude-stdin.txt")
                .contains("responda solo la palabra hola")
        );
    }

    #[cfg(unix)]
    #[test]
    fn claude_delegation_to_codex_through_the_plugin() {
        let sandbox = Sandbox::new();
        sandbox.agent_printing(
            "claude",
            "",
            "{\"type\":\"assistant\",\"message\":{\"content\":[{\"type\":\"tool_use\",\"name\":\"Skill\",\"input\":{\"skill\":\"codex:rescue\"}}]}}\n",
        );
        let report = delegation(
            &sandbox.paths,
            Provider::Claude,
            DelegationTarget::Codex,
            Some(&contract()),
            &Cancel::default(),
        )
        .unwrap();
        assert!(report.ok, "{}", report.summary);
        // El contrato solo se comprueba al delegar en un subagente.
        assert_eq!(report.contract_ok, None);
        assert!(
            sandbox
                .read("claude-stdin.txt")
                .contains("Pasa esta tarea a Codex")
        );
    }

    #[cfg(unix)]
    #[test]
    fn codex_delegation_explains_its_limits() {
        let sandbox = Sandbox::new();
        let err = delegation(
            &sandbox.paths,
            Provider::Codex,
            DelegationTarget::Codex,
            None,
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("se prueba desde Claude Code"),
            "{err}"
        );
        let err = delegation(
            &sandbox.paths,
            Provider::Codex,
            DelegationTarget::Disabled,
            None,
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("no está instalado"), "{err}");

        sandbox.agent_printing(
            "codex",
            "",
            "{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"listo\"}}\n",
        );
        let report = delegation(
            &sandbox.paths,
            Provider::Codex,
            DelegationTarget::Agent("reviewer".into()),
            Some(&contract()),
            &Cancel::default(),
        )
        .unwrap();
        assert!(!report.ok);
        assert_eq!(report.contract_ok, None, "sin delegación no hay contrato");
        assert!(
            report.summary.starts_with("Codex no delegó"),
            "{}",
            report.summary
        );
        assert!(report.summary.ends_with("no se puede demostrar."));
        assert_eq!(report.cost_usd, None);
        // Codex usa su modelo configurado: sin `-m`.
        let args = sandbox.read("codex-args.txt");
        assert!(args.starts_with("exec\n--json\n"));
        assert!(!args.contains("-m\n"));
    }
}
