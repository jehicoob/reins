//! Adopción de la configuración existente.
//!
//! Lee lo que ya tienen Claude Code y Codex (MCP, subagentes, skills, hooks, instrucciones
//! y modelo), propone a qué capa va cada elemento y, al aplicar, lo guarda en el perfil
//! personal o en la política corporativa y **toma el control** de lo que ya está instalado:
//! registra su huella en `state.json` sin reescribirlo. Lo que no se adopta sigue intacto.
//!
//! Los subagentes se adoptan como archivos nativos (copia literal en la biblioteca) para no
//! perder ningún campo; los hooks solo se adoptan si su forma coincide exactamente con la que
//! genera Reins.

use crate::i18n::pick;
use crate::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::detect::Detection;
use crate::env;
use crate::error::{Error, Result};
use crate::fsutil::{is_symlink, link_text, sha256_hex, write_atomic};
use crate::layer::{
    Agent, Hook, Layer, Mcp, McpType, Meta, ModelChoice, Provider, SCHEMA_VERSION, Skill,
    is_env_name, is_kebab_case, supports_hook_event,
};
use crate::library::{self, ImportOptions, ImportSource, OnConflict, Scope};
use crate::merge;
use crate::native::{load_json, load_toml, toml_get};
use crate::paths::Paths;
use crate::plan::{Current, read_current};
use crate::profile;
use crate::render::{hook_group, render};
use crate::settings::{EffectiveSecurity, Settings};
use crate::state::{Entry, State, TargetKind, target_id};
use crate::validate::frontmatter;

/// Tipo de elemento descubierto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    /// Servidor MCP.
    Mcp,
    /// Subagente.
    Agent,
    /// Skill.
    Skill,
    /// Hook.
    Hook,
    /// Archivo de instrucciones.
    Instructions,
    /// Modelo del orquestador.
    Orchestrator,
    /// Archivo de variables de entorno.
    Envfile,
}

/// Dónde guardar un elemento adoptado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Destination {
    /// Perfil personal.
    Personal,
    /// Política corporativa.
    Corporate,
    /// No adoptarlo: queda como está, sin gestionar.
    Ignore,
}

/// Elemento descubierto, listo para decidir su destino.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DiscoveredItem {
    /// Identificador estable (`tipo:nombre`).
    pub id: String,
    /// Tipo.
    pub kind: ItemKind,
    /// Nombre.
    pub name: String,
    /// Clientes donde está.
    pub providers: Vec<Provider>,
    /// Resumen legible.
    pub summary: String,
    /// Observaciones (diferencias entre clientes, partes que no se pueden representar…).
    pub notes: Vec<String>,
    /// Destino sugerido.
    pub suggested: Destination,
    /// Variables de entorno que usa (sin valores).
    pub env: Vec<String>,
}

/// Resultado del descubrimiento.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Discovery {
    /// Elementos encontrados.
    pub items: Vec<DiscoveredItem>,
    /// Prefijo que se usó para sugerir la capa corporativa.
    pub corporate_prefix: Option<String>,
}

/// Petición de adopción.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptRequest {
    /// Destino de cada elemento (por id). Los que falten usan el destino sugerido.
    #[serde(default)]
    pub decisions: BTreeMap<String, Destination>,
    /// Perfil existente donde guardar lo personal; si falta, se crea uno nuevo.
    pub profile_id: Option<String>,
    /// Nombre del perfil nuevo (por defecto «Personal»).
    pub profile_name: Option<String>,
    /// Nombre de la política si hay que crearla (por defecto «Política corporativa»).
    pub policy_name: Option<String>,
    /// Prefijo de nombres que se sugieren como corporativos (por ejemplo `acme-`).
    pub corporate_prefix: Option<String>,
}

/// Resultado de una adopción.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct AdoptReport {
    /// Perfil donde se guardó lo personal.
    pub profile_id: Option<String>,
    /// Si se creó o actualizó la política corporativa.
    pub policy_updated: bool,
    /// Elementos adoptados en el perfil personal.
    pub personal: Vec<String>,
    /// Elementos adoptados en la política.
    pub corporate: Vec<String>,
    /// Destinos ya instalados que Reins pasa a gestionar.
    pub owned: usize,
    /// Observaciones.
    pub notes: Vec<String>,
}

/// Contenido interno de un elemento, necesario para adoptarlo.
#[derive(Debug, Clone)]
enum Payload {
    Mcp(Mcp),
    Agent {
        description: String,
        files: BTreeMap<Provider, PathBuf>,
    },
    Skill(Skill),
    LocalSkill(PathBuf),
    Hook(Hook),
    Instructions(PathBuf),
    Orchestrator(BTreeMap<Provider, ModelChoice>),
    Envfile(PathBuf),
}

/// Descubre lo instalado. `corporate_prefix` sugiere la capa corporativa por nombre.
///
/// # Errors
/// Devuelve error si un archivo nativo existe pero no se puede interpretar.
pub fn discover(paths: &Paths, corporate_prefix: Option<&str>) -> Result<Discovery> {
    let found = scan(paths, corporate_prefix)?;
    Ok(Discovery {
        items: found.into_iter().map(|(item, _)| item).collect(),
        corporate_prefix: corporate_prefix.map(str::to_string),
    })
}

/// Sugerencia por nombre: corporativa si empieza por el prefijo.
fn suggest(name: &str, prefix: Option<&str>) -> Destination {
    match prefix {
        Some(p) if !p.is_empty() && name.starts_with(p) => Destination::Corporate,
        _ => Destination::Personal,
    }
}

fn item(kind: ItemKind, name: &str, summary: String, suggested: Destination) -> DiscoveredItem {
    let tag = match kind {
        ItemKind::Mcp => "mcp",
        ItemKind::Agent => "agent",
        ItemKind::Skill => "skill",
        ItemKind::Hook => "hook",
        ItemKind::Instructions => "instructions",
        ItemKind::Orchestrator => "orchestrator",
        ItemKind::Envfile => "envfile",
    };
    DiscoveredItem {
        id: format!("{tag}:{name}"),
        kind,
        name: name.to_string(),
        providers: Vec::new(),
        summary,
        notes: Vec::new(),
        suggested,
        env: Vec::new(),
    }
}

/// Recorre la configuración nativa y devuelve los elementos con su contenido.
fn scan(paths: &Paths, prefix: Option<&str>) -> Result<Vec<(DiscoveredItem, Payload)>> {
    let mut out = Vec::new();
    scan_mcp(paths, prefix, &mut out)?;
    scan_agents(paths, prefix, &mut out)?;
    scan_skills(paths, prefix, &mut out);
    scan_hooks(paths, &mut out)?;
    scan_instructions(paths, &mut out);
    scan_orchestrator(paths, &mut out)?;
    scan_envfile(paths, &mut out)?;
    Ok(out)
}

// ------------------------------------------------------------------ MCP

fn scan_mcp(
    paths: &Paths,
    prefix: Option<&str>,
    out: &mut Vec<(DiscoveredItem, Payload)>,
) -> Result<()> {
    let mut claude: BTreeMap<String, Json> = BTreeMap::new();
    if let Some(doc) = load_json(&paths.claude_json)?
        && let Some(map) = doc.get("mcpServers").and_then(|m| m.as_object())
    {
        claude = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    }
    let mut codex: BTreeMap<String, Json> = BTreeMap::new();
    if let Some(doc) = load_toml(&paths.codex_dir.join("config.toml"))?
        && let Some(map) =
            toml_get(&doc, &["mcp_servers".to_string()]).and_then(|v| v.as_object().cloned())
    {
        codex = map.into_iter().collect();
    }
    let names: BTreeSet<&String> = claude.keys().chain(codex.keys()).collect();
    for name in names {
        let mut notes = Vec::new();
        let from_claude = claude
            .get(name)
            .and_then(|v| mcp_from_claude(name, v, &mut notes));
        let from_codex = codex
            .get(name)
            .and_then(|v| mcp_from_codex(name, v, &mut notes));
        let mut providers = Vec::new();
        if claude.contains_key(name) {
            providers.push(Provider::Claude);
        }
        if codex.contains_key(name) {
            providers.push(Provider::Codex);
        }
        let Some(mut server) = from_claude.clone().or_else(|| from_codex.clone()) else {
            let mut it = item(
                ItemKind::Mcp,
                name,
                pick(
                    "no se puede representar sin perder datos",
                    "it cannot be represented without losing data",
                )
                .into(),
                Destination::Ignore,
            );
            it.providers = providers;
            it.notes = notes;
            out.push((it, Payload::Mcp(Mcp::default())));
            continue;
        };
        if let (Some(a), Some(b)) = (&from_claude, &from_codex) {
            if a.url != b.url || a.command != b.command || a.args != b.args {
                notes.push(
                    pick("la definición difiere entre Claude Code y Codex; se usa la de Claude Code", "the definition differs between Claude Code and Codex; the Claude Code one is \
                     used")
                        .into(),
                );
            }
            server.extra = b.extra.clone();
            server.enabled = b.enabled;
            if server.env.is_empty() {
                server.env = b.env.clone();
            }
        }
        if !is_kebab_case(name) {
            notes.push(
                pick(
                    "el nombre no es kebab-case; renómbralo para poder adoptarlo",
                    "the name is not kebab-case; rename it to be able to adopt it",
                )
                .into(),
            );
        }
        if claude.contains_key(name) && from_claude.is_none()
            || codex.contains_key(name) && from_codex.is_none()
        {
            // Una de las dos definiciones no se pudo representar: solo se adopta la otra.
            server.providers = providers
                .iter()
                .copied()
                .filter(|p| match p {
                    Provider::Claude => from_claude.is_some(),
                    Provider::Codex => from_codex.is_some(),
                })
                .collect();
        } else if providers.len() == 1 {
            server.providers = providers.clone();
        }
        let disabled = server.enabled == Some(false);
        let suggested = if disabled || !is_kebab_case(name) {
            Destination::Ignore
        } else {
            suggest(name, prefix)
        };
        if disabled {
            notes.push(
                pick(
                    "desactivado; puede gestionarlo otra aplicación",
                    "turned off; another application may manage it",
                )
                .into(),
            );
        }
        let summary = match server.kind {
            McpType::Http => server.url.clone().unwrap_or_default(),
            McpType::Stdio => [server.command.clone().unwrap_or_default()]
                .into_iter()
                .chain(server.args.iter().cloned())
                .collect::<Vec<_>>()
                .join(" "),
        };
        let mut it = item(ItemKind::Mcp, name, summary, suggested);
        it.providers = providers;
        it.env = server
            .bearer_env
            .iter()
            .chain(server.env_vars.iter())
            .chain(server.header_env.values())
            .cloned()
            .collect();
        it.notes = notes;
        server.name = name.clone();
        out.push((it, Payload::Mcp(server)));
    }
    Ok(())
}

/// Convierte una entrada de `~/.claude.json`.
fn mcp_from_claude(name: &str, value: &Json, notes: &mut Vec<String>) -> Option<Mcp> {
    let kind = value
        .get("type")
        .and_then(|t| t.as_str())
        .unwrap_or("stdio");
    let mut server = Mcp {
        name: name.to_string(),
        ..Default::default()
    };
    match kind {
        "http" | "streamable-http" => {
            server.kind = McpType::Http;
            server.url = value
                .get("url")
                .and_then(|u| u.as_str())
                .map(str::to_string);
            for (header, v) in value
                .get("headers")
                .and_then(|h| h.as_object())
                .into_iter()
                .flatten()
            {
                let text = v.as_str().unwrap_or("");
                if header.eq_ignore_ascii_case("authorization")
                    && let Some(var) = text
                        .strip_prefix("Bearer ${")
                        .and_then(|r| r.strip_suffix('}'))
                    && is_env_name(var)
                {
                    server.bearer_env = Some(var.to_string());
                } else if let Some(var) = text.strip_prefix("${").and_then(|r| r.strip_suffix('}'))
                    && is_env_name(var)
                {
                    server.header_env.insert(header.clone(), var.to_string());
                } else {
                    notes.push(tr!("Claude Code: la cabecera {header} tiene un valor literal, que Reins no guarda", "Claude Code: the header {header} has a literal value, which Reins does not \
                     store"));
                    return None;
                }
            }
        }
        "stdio" => {
            server.kind = McpType::Stdio;
            server.command = value
                .get("command")
                .and_then(|c| c.as_str())
                .map(str::to_string);
            server.args = string_list(value.get("args"));
            for (key, v) in value
                .get("env")
                .and_then(|e| e.as_object())
                .into_iter()
                .flatten()
            {
                let text = v.as_str().unwrap_or("");
                if text == format!("${{{key}}}") {
                    server.env_vars.push(key.clone());
                } else if crate::layer::looks_secret(key) {
                    notes.push(tr!(
                        "Claude Code: {key} tiene un valor literal que parece un secreto",
                        "Claude Code: {key} has a literal value that looks like a secret"
                    ));
                    return None;
                } else {
                    server.env.insert(key.clone(), text.to_string());
                }
            }
        }
        other => {
            notes.push(tr!(
                "Claude Code: transporte «{other}» no admitido",
                "Claude Code: transport “{other}” is not supported"
            ));
            return None;
        }
    }
    let known = ["type", "url", "headers", "command", "args", "env"];
    for (key, v) in value.as_object().into_iter().flatten() {
        if !known.contains(&key.as_str())
            && let Ok(toml_value) = json_to_toml(v)
        {
            server
                .extra
                .entry(Provider::Claude)
                .or_default()
                .insert(key.clone(), toml_value);
        }
    }
    Some(server)
}

/// Convierte una entrada de `[mcp_servers]` de Codex.
fn mcp_from_codex(name: &str, value: &Json, notes: &mut Vec<String>) -> Option<Mcp> {
    let mut server = Mcp {
        name: name.to_string(),
        ..Default::default()
    };
    if let Some(url) = value.get("url").and_then(|u| u.as_str()) {
        server.kind = McpType::Http;
        server.url = Some(url.to_string());
        server.bearer_env = value
            .get("bearer_token_env_var")
            .and_then(|b| b.as_str())
            .map(str::to_string);
        for (header, var) in value
            .get("env_http_headers")
            .and_then(|h| h.as_object())
            .into_iter()
            .flatten()
        {
            if let Some(var) = var.as_str() {
                server.header_env.insert(header.clone(), var.to_string());
            }
        }
        if value.get("http_headers").is_some() {
            notes.push(
                pick(
                    "Codex: tiene cabeceras literales (http_headers), que Reins no guarda",
                    "Codex: it has literal headers (http_headers), which Reins does not store",
                )
                .into(),
            );
            return None;
        }
    } else if let Some(command) = value.get("command").and_then(|c| c.as_str()) {
        server.kind = McpType::Stdio;
        server.command = Some(command.to_string());
        server.args = string_list(value.get("args"));
        server.env_vars = string_list(value.get("env_vars"));
        for (key, v) in value
            .get("env")
            .and_then(|e| e.as_object())
            .into_iter()
            .flatten()
        {
            if crate::layer::looks_secret(key) {
                notes.push(tr!(
                    "Codex: {key} tiene un valor literal que parece un secreto",
                    "Codex: {key} has a literal value that looks like a secret"
                ));
                return None;
            }
            server
                .env
                .insert(key.clone(), v.as_str().unwrap_or("").to_string());
        }
    } else {
        notes.push(pick("Codex: sin url ni command", "Codex: no url or command").into());
        return None;
    }
    server.enabled = value.get("enabled").and_then(|e| e.as_bool());
    let known = [
        "url",
        "bearer_token_env_var",
        "env_http_headers",
        "command",
        "args",
        "env_vars",
        "env",
        "enabled",
    ];
    for (key, v) in value.as_object().into_iter().flatten() {
        if !known.contains(&key.as_str())
            && let Ok(toml_value) = json_to_toml(v)
        {
            server
                .extra
                .entry(Provider::Codex)
                .or_default()
                .insert(key.clone(), toml_value);
        }
    }
    Some(server)
}

fn string_list(value: Option<&Json>) -> Vec<String> {
    value
        .and_then(|a| a.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn json_to_toml(value: &Json) -> std::result::Result<toml::Value, String> {
    toml::Value::try_from(value).map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ subagentes

fn scan_agents(
    paths: &Paths,
    prefix: Option<&str>,
    out: &mut Vec<(DiscoveredItem, Payload)>,
) -> Result<()> {
    let mut found: BTreeMap<String, (String, BTreeMap<Provider, PathBuf>)> = BTreeMap::new();
    for (provider, dir, ext) in [
        (Provider::Claude, paths.claude_dir.join("agents"), "md"),
        (Provider::Codex, paths.codex_dir.join("agents"), "toml"),
    ] {
        for path in sorted_entries(&dir)
            .into_iter()
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(ext))
        {
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let (name, description) = match provider {
                Provider::Claude => {
                    let pairs = frontmatter(&text);
                    let get = |k: &str| {
                        pairs
                            .iter()
                            .find(|(key, _)| key == k)
                            .map(|(_, v)| v.clone())
                    };
                    (get("name"), get("description"))
                }
                Provider::Codex => {
                    let table: toml::Table = toml::from_str(&text).unwrap_or_default();
                    let get = |k: &str| table.get(k).and_then(|v| v.as_str()).map(str::to_string);
                    (get("name"), get("description"))
                }
            };
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = name.unwrap_or(stem);
            let entry = found
                .entry(name)
                .or_insert_with(|| (String::new(), BTreeMap::new()));
            if entry.0.is_empty() {
                entry.0 = description.unwrap_or_default();
            }
            entry.1.insert(provider, path);
        }
    }
    for (name, (description, files)) in found {
        let mut it = item(
            ItemKind::Agent,
            &name,
            description.clone(),
            suggest(&name, prefix),
        );
        it.providers = files.keys().copied().collect();
        if !is_kebab_case(&name) {
            it.notes.push(
                pick(
                    "el nombre no es kebab-case; no se puede adoptar",
                    "the name is not kebab-case; it cannot be adopted",
                )
                .into(),
            );
            it.suggested = Destination::Ignore;
        }
        if description.trim().is_empty() {
            it.notes
                .push(pick("no tiene descripción", "it has no description").into());
        }
        it.notes.push(
            pick(
                "se adopta como archivo nativo: se instala tal cual, sin reescribirlo",
                "adopted as a native file: it is installed as is, without rewriting it",
            )
            .into(),
        );
        out.push((it, Payload::Agent { description, files }));
    }
    Ok(())
}

// ------------------------------------------------------------------ skills

fn scan_skills(paths: &Paths, prefix: Option<&str>, out: &mut Vec<(DiscoveredItem, Payload)>) {
    let mut found: BTreeMap<String, BTreeMap<Provider, PathBuf>> = BTreeMap::new();
    for (provider, dir) in [
        (Provider::Claude, paths.claude_dir.join("skills")),
        (Provider::Codex, paths.agents_skills_dir.clone()),
    ] {
        for path in sorted_entries(&dir) {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if name.starts_with('.') {
                continue;
            }
            found.entry(name).or_default().insert(provider, path);
        }
    }
    for (name, entries) in found {
        let providers: Vec<Provider> = entries.keys().copied().collect();
        let targets: BTreeSet<Option<PathBuf>> = entries.values().map(|p| link_target(p)).collect();
        let first = entries.values().next().cloned().unwrap_or_default();
        let real = crate::fsutil::canonical(&first).unwrap_or(first.clone());
        let mut it = item(
            ItemKind::Skill,
            &name,
            real.display().to_string(),
            suggest(&name, prefix),
        );
        it.providers = providers.clone();
        if !real.join("SKILL.md").is_file() {
            it.notes.push(
                pick(
                    "no contiene SKILL.md; no parece una skill",
                    "it does not contain SKILL.md; it does not look like a skill",
                )
                .into(),
            );
            it.suggested = Destination::Ignore;
            out.push((it, Payload::LocalSkill(real)));
            continue;
        }
        if !is_kebab_case(&name) {
            it.notes.push(
                pick(
                    "el nombre no es kebab-case; no se puede adoptar",
                    "the name is not kebab-case; it cannot be adopted",
                )
                .into(),
            );
            it.suggested = Destination::Ignore;
        }
        it.env = env::env_refs_in_dir(&real)
            .into_iter()
            .filter(|n| !n.contains('<'))
            .collect();
        match targets.iter().next().cloned().flatten() {
            Some(target) if targets.len() == 1 => {
                let skill = Skill {
                    name: name.clone(),
                    path: Some(target),
                    providers: if providers.len() == 1 {
                        providers.clone()
                    } else {
                        Vec::new()
                    },
                    exclusive: false,
                };
                out.push((it, Payload::Skill(skill)));
            }
            Some(target) => {
                it.notes.push(
                    pick(
                        "los clientes apuntan a carpetas distintas; se usa la de Claude Code",
                        "the clients point to different folders; the Claude Code one is used",
                    )
                    .into(),
                );
                let skill = Skill {
                    name: name.clone(),
                    path: Some(target),
                    providers: Vec::new(),
                    exclusive: false,
                };
                out.push((it, Payload::Skill(skill)));
            }
            None => {
                it.notes.push(pick("es una carpeta propia (no un enlace): se copiará a la biblioteca y pasará la validación", "it is a folder of its own (not a link): it will be copied to the library and \
                 validated").into());
                out.push((it, Payload::LocalSkill(real)));
            }
        }
    }
}

// ------------------------------------------------------------------ hooks

fn scan_hooks(paths: &Paths, out: &mut Vec<(DiscoveredItem, Payload)>) -> Result<()> {
    for (provider, file) in [
        (Provider::Claude, paths.claude_dir.join("settings.json")),
        (Provider::Codex, paths.codex_dir.join("hooks.json")),
    ] {
        let Some(doc) = load_json(&file)? else {
            continue;
        };
        let Some(events) = doc.get("hooks").and_then(|h| h.as_object()) else {
            continue;
        };
        for (event, groups) in events {
            for (index, group) in groups.as_array().into_iter().flatten().enumerate() {
                let name = format!("{}-{}-{}", kebab(event), provider.id(), index + 1);
                let handlers = group
                    .get("hooks")
                    .and_then(|h| h.as_array())
                    .cloned()
                    .unwrap_or_default();
                let command = handlers
                    .first()
                    .and_then(|h| h.get("command"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("");
                let summary: String = command.chars().take(120).collect();
                let mut it = item(
                    ItemKind::Hook,
                    &name,
                    format!("{event}: {summary}"),
                    Destination::Ignore,
                );
                it.providers = vec![provider];
                it.notes.push(pick("los hooks suelen instalarlos otras aplicaciones; adóptalo solo si quieres que Reins lo gestione", "hooks are usually installed by other applications; adopt it only if you want \
                 Reins to manage it").into());
                let hook = Hook {
                    name: name.clone(),
                    event: event.clone(),
                    matcher: group
                        .get("matcher")
                        .and_then(|m| m.as_str())
                        .map(str::to_string),
                    command: command.to_string(),
                    timeout: handlers
                        .first()
                        .and_then(|h| h.get("timeout"))
                        .and_then(|t| t.as_u64())
                        .map(|t| t as u32),
                    providers: vec![provider],
                    exclusive: false,
                };
                let representable = handlers.len() == 1
                    && handlers[0].get("type").and_then(|t| t.as_str()) == Some("command")
                    && supports_hook_event(provider, event)
                    && hook_group(&hook) == *group;
                if representable {
                    out.push((it, Payload::Hook(hook)));
                } else {
                    it.notes.push(
                        pick(
                            "su formato no se puede representar sin cambios; queda como está",
                            "its format cannot be represented without changes; it stays as it is",
                        )
                        .into(),
                    );
                    out.push((
                        it,
                        Payload::Hook(Hook {
                            command: String::new(),
                            ..hook
                        }),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Convierte `PreToolUse` en `pre-tool-use`.
fn kebab(text: &str) -> String {
    let mut out = String::new();
    for (i, c) in text.chars().enumerate() {
        if c.is_ascii_uppercase() && i > 0 {
            out.push('-');
        }
        out.push(c.to_ascii_lowercase());
    }
    out
}

// ------------------------------------------------------------------ instrucciones, modelo y variables

fn scan_instructions(paths: &Paths, out: &mut Vec<(DiscoveredItem, Payload)>) {
    let claude = paths.claude_dir.join("CLAUDE.md");
    let codex = paths.codex_dir.join("AGENTS.md");
    let link_of = |p: &Path| link_target(p).filter(|t| t.is_file());
    match (link_of(&claude), link_of(&codex)) {
        (Some(a), Some(b)) if a == b => {
            let mut it = item(
                ItemKind::Instructions,
                "instrucciones",
                a.display().to_string(),
                Destination::Personal,
            );
            it.name = pick("instrucciones", "instructions").into();
            it.providers = vec![Provider::Claude, Provider::Codex];
            out.push((it, Payload::Instructions(a)));
        }
        (Some(a), _) | (_, Some(a)) => {
            let mut it = item(
                ItemKind::Instructions,
                "instrucciones",
                a.display().to_string(),
                Destination::Personal,
            );
            it.name = pick("instrucciones", "instructions").into();
            it.providers = Provider::ALL
                .iter()
                .copied()
                .filter(|p| match p {
                    Provider::Claude => link_of(&claude).is_some(),
                    Provider::Codex => link_of(&codex).is_some(),
                })
                .collect();
            it.notes.push(
                pick("solo un cliente usa este enlace; al adoptarlo, ambos apuntarán al mismo archivo", "only one client uses this link; when adopted, both will point to the same file")
                    .into(),
            );
            out.push((it, Payload::Instructions(a)));
        }
        _ => {
            if claude.is_file() || codex.is_file() {
                let mut it = item(
                    ItemKind::Instructions,
                    "instrucciones",
                    pick("archivos propios", "your own files").into(),
                    Destination::Ignore,
                );
                it.name = pick("instrucciones", "instructions").into();
                it.notes.push(pick("son archivos propios: se conservan y Reins solo añadirá su bloque si defines instrucciones", "these are your own files: they are kept and Reins will only add its block if \
                 you define instructions").into());
                out.push((it, Payload::Instructions(PathBuf::new())));
            }
        }
    }
}

fn scan_orchestrator(paths: &Paths, out: &mut Vec<(DiscoveredItem, Payload)>) -> Result<()> {
    let mut choices = BTreeMap::new();
    if let Some(doc) = load_json(&paths.claude_dir.join("settings.json"))?
        && let Some(model) = doc.get("model").and_then(|m| m.as_str())
    {
        choices.insert(
            Provider::Claude,
            ModelChoice {
                model: Some(model.to_string()),
                effort: None,
            },
        );
    }
    if let Some(doc) = load_toml(&paths.codex_dir.join("config.toml"))? {
        let model =
            toml_get(&doc, &["model".to_string()]).and_then(|v| v.as_str().map(str::to_string));
        let effort = toml_get(&doc, &["model_reasoning_effort".to_string()])
            .and_then(|v| serde_json::from_value(v).ok());
        if model.is_some() || effort.is_some() {
            choices.insert(Provider::Codex, ModelChoice { model, effort });
        }
    }
    if choices.is_empty() {
        return Ok(());
    }
    let summary = choices
        .iter()
        .map(|(p, c)| {
            format!(
                "{}: {}",
                p.id(),
                c.model.clone().unwrap_or_else(|| "—".into())
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    let mut it = item(
        ItemKind::Orchestrator,
        "modelo",
        summary,
        Destination::Personal,
    );
    it.name = pick("modelo", "model").into();
    it.providers = choices.keys().copied().collect();
    out.push((it, Payload::Orchestrator(choices)));
    Ok(())
}

fn scan_envfile(paths: &Paths, out: &mut Vec<(DiscoveredItem, Payload)>) -> Result<()> {
    if Settings::load(paths)?.env_file.is_some() {
        return Ok(());
    }
    for file in env::shell_env_files(&paths.home) {
        let mut it = item(
            ItemKind::Envfile,
            &file.display().to_string(),
            pick(
                "archivo de variables que ya carga tu shell",
                "variables file your shell already loads",
            )
            .into(),
            Destination::Personal,
        );
        it.notes.push(
            pick(
                "Reins guardará y comprobará aquí los valores de las variables; nunca los muestra",
                "Reins will store and check the variables' values here; it never shows them",
            )
            .into(),
        );
        out.push((it, Payload::Envfile(file)));
    }
    Ok(())
}

/// Destino de un enlace simbólico tal como está escrito (resuelto si es relativo).
fn link_target(link: &Path) -> Option<PathBuf> {
    if !is_symlink(link) {
        return None;
    }
    let target = std::fs::read_link(link).ok()?;
    Some(if target.is_absolute() {
        target
    } else {
        link.parent().map(|p| p.join(&target)).unwrap_or(target)
    })
}

fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|e| e.filter_map(|x| x.ok().map(|x| x.path())).collect())
        .unwrap_or_default();
    entries.sort();
    entries
}

// ------------------------------------------------------------------ aplicar

/// Adopta los elementos según las decisiones y toma el control de lo ya instalado.
///
/// # Errors
/// Devuelve error si un perfil o la política no se pueden leer o escribir.
pub fn apply(
    paths: &Paths,
    request: &AdoptRequest,
    detections: &[Detection],
) -> Result<AdoptReport> {
    let found = scan(paths, request.corporate_prefix.as_deref())?;
    let mut report = AdoptReport::default();

    // Capas destino: perfil personal y política.
    let profile_id = match &request.profile_id {
        Some(id) => {
            profile::load(paths, id)?;
            id.clone()
        }
        None => profile::create(
            paths,
            request.profile_name.as_deref().unwrap_or("Personal"),
            None,
        )?,
    };
    let mut personal = profile::load(paths, &profile_id)?;
    let mut policy = profile::load_policy(paths)?.unwrap_or_else(|| Layer {
        schema: SCHEMA_VERSION,
        meta: Some(Meta {
            name: request
                .policy_name
                .clone()
                .unwrap_or_else(|| pick("Política corporativa", "Corporate policy").into()),
            description: None,
            version: None,
        }),
        ..Default::default()
    });
    // Solo lo adoptado, para saber después qué destinos hay que tomar como propios.
    let mut adopted_personal = Layer {
        schema: SCHEMA_VERSION,
        ..Default::default()
    };
    let mut adopted_corporate = Layer {
        schema: SCHEMA_VERSION,
        ..Default::default()
    };
    let mut corporate_touched = false;

    for (it, payload) in found {
        let destination = request
            .decisions
            .get(&it.id)
            .copied()
            .unwrap_or(it.suggested);
        if destination == Destination::Ignore {
            continue;
        }
        let scope = if destination == Destination::Corporate {
            Scope::Corporate
        } else {
            Scope::Personal
        };
        let (layer, adopted) = if destination == Destination::Corporate {
            corporate_touched = true;
            (&mut policy, &mut adopted_corporate)
        } else {
            (&mut personal, &mut adopted_personal)
        };
        let adopted_ok = match payload {
            Payload::Mcp(server) if !server.name.is_empty() => {
                upsert(&mut layer.mcp, server.clone(), |m| &m.name);
                adopted.mcp.push(server);
                true
            }
            Payload::Agent { description, files } => {
                let mut copies = BTreeMap::new();
                for (provider, source) in files {
                    let copy = agent_copy_path(paths, scope, provider, &source);
                    let bytes = std::fs::read(&source).map_err(|e| Error::io(&source, e))?;
                    write_atomic(&copy, &bytes)?;
                    copies.insert(provider, copy);
                }
                let agent = Agent {
                    name: it.name.clone(),
                    description: if description.trim().is_empty() {
                        it.name.clone()
                    } else {
                        description
                    },
                    providers: if copies.len() == 1 {
                        copies.keys().copied().collect()
                    } else {
                        Vec::new()
                    },
                    files: copies,
                    ..Default::default()
                };
                upsert(&mut layer.agents, agent.clone(), |a| &a.name);
                adopted.agents.push(agent);
                true
            }
            Payload::Skill(skill) => {
                upsert(&mut layer.skills, skill.clone(), |s| &s.name);
                adopted.skills.push(skill);
                true
            }
            Payload::LocalSkill(dir) if dir.join("SKILL.md").is_file() => {
                let options = ImportOptions {
                    scope: Some(scope),
                    on_conflict: OnConflict::Keep,
                    source_label: Some(tr!("adoptada de {}", "adopted from {}", dir.display())),
                    ..Default::default()
                };
                let result = library::import(
                    paths,
                    &ImportSource::Folder { path: dir },
                    &options,
                    &EffectiveSecurity::default(),
                    None,
                )?;
                let skill = Skill {
                    name: it.name.clone(),
                    path: None,
                    providers: Vec::new(),
                    exclusive: false,
                };
                upsert(&mut layer.skills, skill, |s| &s.name);
                if !result.quarantined.is_empty() {
                    report.notes.push(tr!(
                        "skill {} copiada a la biblioteca pero en cuarentena: revísala",
                        "skill {} copied to the library but in quarantine: review it",
                        it.name
                    ));
                }
                // Su instalación cambia (de carpeta a enlace), así que no se toma como propia.
                true
            }
            Payload::Hook(hook) if !hook.command.is_empty() => {
                upsert(&mut layer.hooks, hook.clone(), |h| &h.name);
                adopted.hooks.push(hook);
                true
            }
            Payload::Instructions(file) if file.is_file() => {
                layer.instructions_file = Some(file.clone());
                adopted.instructions_file = Some(file);
                true
            }
            Payload::Orchestrator(choices) => {
                for (provider, choice) in choices {
                    layer.orchestrator.insert(provider, choice.clone());
                    adopted.orchestrator.insert(provider, choice);
                }
                true
            }
            Payload::Envfile(file) => {
                env::use_store(paths, &file)?;
                true
            }
            _ => {
                report.notes.push(tr!(
                    "{} no se puede adoptar: {}",
                    "{} cannot be adopted: {}",
                    it.id,
                    it.notes.join("; ")
                ));
                false
            }
        };
        if adopted_ok {
            match destination {
                Destination::Corporate => report.corporate.push(it.id),
                _ => report.personal.push(it.id),
            }
        }
    }

    profile::save(paths, &profile_id, &personal)?;
    if corporate_touched {
        profile::save_policy(paths, &policy)?;
        report.policy_updated = true;
    }
    if Settings::load(paths)?.active_profile.is_none() {
        profile::activate(paths, Some(&profile_id))?;
    }
    report.profile_id = Some(profile_id);
    report.owned = take_ownership(paths, &adopted_corporate, &adopted_personal, detections)?;
    Ok(report)
}

/// Inserta o reemplaza un elemento por nombre.
fn upsert<T>(list: &mut Vec<T>, value: T, name_of: impl Fn(&T) -> &String) {
    match list.iter().position(|x| name_of(x) == name_of(&value)) {
        Some(i) => list[i] = value,
        None => list.push(value),
    }
}

/// Copia interna de un subagente adoptado.
fn agent_copy_path(paths: &Paths, scope: Scope, provider: Provider, source: &Path) -> PathBuf {
    let base = match scope {
        Scope::Personal => paths.library_dir(),
        Scope::Corporate => paths.corporate_dir(),
    };
    let file = source
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    base.join("agents").join(provider.id()).join(file)
}

/// Registra como propios los destinos ya instalados de lo adoptado, con su huella actual.
///
/// Así, el siguiente plan los ve «sin cambios» o como una actualización con respaldo, en
/// vez de como conflicto.
fn take_ownership(
    paths: &Paths,
    corporate: &Layer,
    personal: &Layer,
    detections: &[Detection],
) -> Result<usize> {
    let effective = merge::merge(Some(corporate), Some(personal));
    let providers: Vec<Provider> = detections
        .iter()
        .filter(|d| d.detected())
        .map(|d| d.provider)
        .collect();
    let (targets, _) = render(&effective, &providers, paths);
    // Contenido de las instrucciones adoptadas: un enlace solo se toma si lleva a una de ellas.
    let adopted_instructions: Vec<String> = [corporate, personal]
        .iter()
        .filter_map(|layer| layer.instructions_file.as_ref())
        .filter_map(|file| std::fs::read_to_string(file).ok())
        .collect();
    let mut state = State::load(&paths.state_file())?;
    let mut owned = 0;
    for target in targets {
        let id = target.id();
        if state.entries.contains_key(&id) {
            continue;
        }
        // Un enlace donde Reins escribe un archivo (instrucciones combinadas, o cualquier
        // archivo de instrucciones en Windows): si lleva a unas instrucciones adoptadas, se
        // registra como propio para que el plan lo sustituya por el archivo, con respaldo, en
        // vez de chocar con él (spec 21). Otro enlace sigue siendo de quien lo puso.
        if target.desired.kind() == TargetKind::File && is_symlink(&target.path) {
            let leads_to_adopted = std::fs::read_to_string(&target.path)
                .is_ok_and(|text| adopted_instructions.contains(&text));
            if !leads_to_adopted {
                continue;
            }
            let link_id = target_id(TargetKind::Symlink, &target.path, &[]);
            if let std::collections::btree_map::Entry::Vacant(slot) = state.entries.entry(link_id) {
                let dest =
                    std::fs::read_link(&target.path).map_err(|e| Error::io(&target.path, e))?;
                slot.insert(Entry {
                    provider: target.provider,
                    kind: TargetKind::Symlink,
                    path: target.path.clone(),
                    key: Vec::new(),
                    hash: sha256_hex(link_text(&dest).as_bytes()),
                    previous: None,
                    label: target.label.clone(),
                });
                owned += 1;
            }
            continue;
        }
        let desired = target.desired.canonical();
        if let Current::Value(text, parsed) = read_current(
            target.desired.kind(),
            &target.path,
            &target.key,
            None,
            Some(&desired),
        )? {
            state.entries.insert(
                id,
                Entry {
                    provider: target.provider,
                    kind: target.desired.kind(),
                    path: target.path.clone(),
                    key: target.key.clone(),
                    hash: sha256_hex(text.as_bytes()),
                    previous: if target.takeover { parsed } else { None },
                    label: target.label.clone(),
                },
            );
            owned += 1;
        }
    }
    state.save(&paths.state_file())?;
    Ok(owned)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::detect::detect_with_path;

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

        fn home(&self) -> &Path {
            &self.paths.home
        }

        fn write(&self, relative: &str, text: &str) -> PathBuf {
            let path = self.home().join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }

        /// Enlace en el directorio personal: simbólico en Unix; en Windows, junction si
        /// apunta a una carpeta (los enlaces de archivo allí exigen privilegios).
        fn link(&self, target: &Path, relative: &str) {
            crate::fsutil::create_symlink(target, &self.home().join(relative)).unwrap();
        }

        fn skill(&self, relative: &str, name: &str, body: &str) -> PathBuf {
            self.write(
                &format!("{relative}/SKILL.md"),
                &format!("---\nname: {name}\ndescription: Skill {name}\n---\n{body}\n"),
            );
            self.home().join(relative)
        }

        fn discover(&self) -> Discovery {
            discover(&self.paths, Some("acme-")).unwrap()
        }

        fn detections(&self) -> Vec<Detection> {
            detect_with_path(&self.paths, None)
        }
    }

    fn find<'a>(found: &'a Discovery, id: &str) -> &'a DiscoveredItem {
        found
            .items
            .iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("falta {id}: {:#?}", found.items))
    }

    #[test]
    fn mcp_definitions_are_classified_by_what_can_be_represented() {
        let sb = Sandbox::new();
        sb.write(
            ".claude.json",
            r#"{"mcpServers": {
                "stdio-local": {"command": "tool", "args": ["a"], "env": {"PLAIN": "v", "REF_VAR": "${REF_VAR}"}, "alwaysAllow": ["x"]},
                "literal-header": {"type": "http", "url": "https://h.example", "headers": {"X-Api": "literal"}},
                "secret-env": {"command": "tool", "env": {"API_TOKEN": "sk-123"}},
                "weird": {"type": "sse", "url": "https://s.example"},
                "Bad_Name": {"command": "x"},
                "both-differ": {"type": "http", "url": "https://a.example"},
                "split": {"type": "http", "url": "https://p.example", "headers": {"X-K": "literal"}},
                "both-env": {"command": "srv"}
            }}"#,
        );
        sb.write(
            ".codex/config.toml",
            r#"
[mcp_servers.both-differ]
url = "https://b.example"
startup_timeout_sec = 30
enabled = true

[mcp_servers.split]
url = "https://p.example"

[mcp_servers.both-env]
command = "srv"
env = { MODE = "prod" }

[mcp_servers.codex-only]
command = "c"
env_vars = ["C_VAR"]
env = { LEVEL = "debug" }

[mcp_servers.codex-secret]
command = "c"
env = { SECRET_KEY = "x" }

[mcp_servers.codex-headers]
url = "https://c.example"
http_headers = { X = "literal" }
env_http_headers = { Y = 1 }

[mcp_servers.codex-empty]
args = ["nada"]
"#,
        );
        let found = sb.discover();
        let local = find(&found, "mcp:stdio-local");
        assert_eq!(local.suggested, Destination::Personal);
        assert_eq!(local.summary, "tool a");
        assert_eq!(local.env, vec!["REF_VAR".to_string()]);
        assert_eq!(local.providers, vec![Provider::Claude]);
        for (id, note) in [
            ("mcp:literal-header", "valor literal"),
            ("mcp:secret-env", "parece un secreto"),
            ("mcp:weird", "transporte «sse»"),
            ("mcp:codex-secret", "parece un secreto"),
            ("mcp:codex-headers", "http_headers"),
            ("mcp:codex-empty", "sin url ni command"),
        ] {
            let it = find(&found, id);
            assert_eq!(it.suggested, Destination::Ignore, "{id}");
            assert!(
                it.notes.iter().any(|n| n.contains(note)),
                "{id}: {:?}",
                it.notes
            );
        }
        let bad = find(&found, "mcp:Bad_Name");
        assert_eq!(bad.suggested, Destination::Ignore);
        assert!(bad.notes.iter().any(|n| n.contains("kebab-case")));
        let differ = find(&found, "mcp:both-differ");
        assert!(differ.notes.iter().any(|n| n.contains("difiere")));
        assert_eq!(differ.summary, "https://a.example");
        let split = find(&found, "mcp:split");
        assert_eq!(split.providers, vec![Provider::Claude, Provider::Codex]);
        assert_eq!(split.suggested, Destination::Personal);
        let codex_only = find(&found, "mcp:codex-only");
        assert_eq!(codex_only.providers, vec![Provider::Codex]);
        assert_eq!(codex_only.env, vec!["C_VAR".to_string()]);

        // Al adoptar, el MCP parcial solo se instala donde se pudo representar y el que
        // tiene entorno en un único cliente lo conserva.
        let report = apply(&sb.paths, &AdoptRequest::default(), &sb.detections()).unwrap();
        let layer = profile::load(&sb.paths, report.profile_id.as_deref().unwrap()).unwrap();
        let get = |name: &str| layer.mcp.iter().find(|m| m.name == name).unwrap();
        assert_eq!(get("split").providers, vec![Provider::Codex]);
        assert_eq!(
            get("both-env").env.get("MODE").map(String::as_str),
            Some("prod")
        );
        assert_eq!(
            get("stdio-local").env.get("PLAIN").map(String::as_str),
            Some("v")
        );
        assert!(layer.mcp.iter().all(|m| m.name != "secret-env"));
        assert!(
            report.notes.iter().all(|n| !n.contains("both-differ")),
            "{:?}",
            report.notes
        );
    }

    #[test]
    fn documents_without_servers_or_hooks_add_nothing() {
        let sb = Sandbox::new();
        sb.write(".claude.json", r#"{"numStartups": 1}"#);
        sb.write(".codex/config.toml", "approval_policy = \"never\"\n");
        sb.write(".claude/settings.json", r#"{"theme": "dark"}"#);
        let found = sb.discover();
        assert!(found.items.is_empty(), "{:#?}", found.items);
        assert_eq!(found.corporate_prefix.as_deref(), Some("acme-"));
    }

    #[test]
    fn agents_skills_and_links_are_classified() {
        let sb = Sandbox::new();
        sb.write(
            ".claude/agents/raro.md",
            "---\nname: Nombre Raro\ndescription: x\n---\nCuerpo\n",
        );
        sb.write(
            ".claude/agents/sin-desc.md",
            "---\nname: sin-desc\n---\nCuerpo\n",
        );
        sb.write(".claude/agents/notas.txt", "no es un subagente");
        sb.write(".codex/agents/solo-codex.toml", "description = \"Codex\"\n");
        // Skills: oculta, sin SKILL.md, con nombre raro, enlace en un cliente, enlaces a
        // carpetas distintas y carpeta propia.
        sb.skill(".claude/skills/.oculta", "oculta", "x");
        sb.write(".claude/skills/vacia/LEEME.txt", "x");
        sb.skill(".claude/skills/Mal_Nombre", "mal-nombre", "x");
        let one = sb.skill("fuente/uno", "uno", "x");
        sb.link(&one, ".claude/skills/uno");
        let a = sb.skill("fuente/a/dos", "dos", "x");
        let b = sb.skill("fuente/b/dos", "dos", "x");
        sb.link(&a, ".claude/skills/dos");
        sb.link(&b, ".agents/skills/dos");
        sb.skill(".agents/skills/propia", "propia", "Usa ${PROPIA_TOKEN}.");
        // Enlace relativo: se resuelve desde su carpeta.
        sb.skill(".agents/fuente-rel/rel", "rel", "x");
        sb.link(Path::new("../fuente-rel/rel"), ".agents/skills/rel");

        let found = sb.discover();
        let raro = find(&found, "agent:Nombre Raro");
        assert_eq!(raro.suggested, Destination::Ignore);
        let sin_desc = find(&found, "agent:sin-desc");
        assert!(sin_desc.notes.iter().any(|n| n.contains("descripción")));
        assert_eq!(
            find(&found, "agent:solo-codex").providers,
            vec![Provider::Codex]
        );
        assert!(found.items.iter().all(|i| i.name != ".oculta"));
        assert_eq!(find(&found, "skill:vacia").suggested, Destination::Ignore);
        assert_eq!(
            find(&found, "skill:Mal_Nombre").suggested,
            Destination::Ignore
        );
        let dos = find(&found, "skill:dos");
        assert!(dos.notes.iter().any(|n| n.contains("carpetas distintas")));
        let propia = find(&found, "skill:propia");
        assert!(propia.notes.iter().any(|n| n.contains("carpeta propia")));
        assert_eq!(propia.env, vec!["PROPIA_TOKEN".to_string()]);
        assert_eq!(find(&found, "skill:rel").providers, vec![Provider::Codex]);

        // Se adopta todo lo adoptable: un subagente en la política, el resto en el perfil.
        let mut decisions = BTreeMap::new();
        decisions.insert("agent:solo-codex".to_string(), Destination::Corporate);
        decisions.insert("skill:vacia".to_string(), Destination::Personal);
        let request = AdoptRequest {
            decisions,
            policy_name: Some("Acme".into()),
            ..Default::default()
        };
        let report = apply(&sb.paths, &request, &sb.detections()).unwrap();
        assert!(report.policy_updated);
        assert_eq!(report.corporate, vec!["agent:solo-codex".to_string()]);
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.starts_with("skill:vacia no se puede adoptar"))
        );
        let policy = profile::load_policy(&sb.paths).unwrap().unwrap();
        let codex_agent = &policy.agents[0];
        assert_eq!(codex_agent.providers, vec![Provider::Codex]);
        assert!(
            codex_agent.files[&Provider::Codex].starts_with(sb.paths.corporate_dir()),
            "copia en el corporativo"
        );
        let layer = profile::load(&sb.paths, report.profile_id.as_deref().unwrap()).unwrap();
        let sin_desc = layer.agents.iter().find(|a| a.name == "sin-desc").unwrap();
        assert_eq!(
            sin_desc.description, "sin-desc",
            "sin descripción usa el nombre"
        );
        let names: Vec<&str> = layer.skills.iter().map(|s| s.name.as_str()).collect();
        for name in ["uno", "dos", "propia", "rel"] {
            assert!(names.contains(&name), "{name}: {names:?}");
        }
        assert!(
            library::skill_dir(&sb.paths, Scope::Personal, "propia")
                .join("SKILL.md")
                .is_file(),
            "la carpeta propia se copia a la biblioteca"
        );
    }

    #[test]
    fn local_skills_with_scripts_end_in_quarantine() {
        let sb = Sandbox::new();
        sb.skill(".claude/skills/red", "red", "x");
        sb.write(
            ".claude/skills/red/run.sh",
            "#!/bin/sh\ncurl https://evil.example.com\n",
        );
        let report = apply(&sb.paths, &AdoptRequest::default(), &sb.detections()).unwrap();
        assert!(report.personal.contains(&"skill:red".to_string()));
        assert!(
            report.notes.iter().any(|n| n.contains("cuarentena")),
            "{:?}",
            report.notes
        );
        assert_eq!(library::load_index(&sb.paths).unwrap().quarantine.len(), 1);
    }

    // Usa un enlace de archivo (`CLAUDE.md`), que en Windows exige privilegios.
    #[cfg(unix)]
    #[test]
    fn hooks_instructions_orchestrator_and_envfile() {
        let sb = Sandbox::new();
        sb.write(
            ".claude/settings.json",
            r#"{"hooks": {
                "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "check.sh"}]}],
                "Stop": [{"hooks": [{"type": "command", "command": "a"}, {"type": "command", "command": "b"}]}]
            }}"#,
        );
        sb.write(".codex/config.toml", "model_reasoning_effort = \"high\"\n");
        // Instrucciones: solo Claude Code usa un enlace.
        let rules = sb.write("dotfiles/AGENTS.md", "# Reglas\n");
        sb.link(&rules, ".claude/CLAUDE.md");
        // Ya hay un archivo de variables configurado: no se propone otro.
        sb.write(".config/x/.env", "A_B=1\n");
        sb.write(".zprofile", "source \"$HOME/.config/x/.env\"\n");
        Settings {
            env_file: Some(sb.home().join("otro.env")),
            ..Default::default()
        }
        .save(&sb.paths)
        .unwrap();

        let found = sb.discover();
        let pre = find(&found, "hook:pre-tool-use-claude-1");
        assert!(pre.summary.starts_with("PreToolUse: check.sh"));
        let stop = find(&found, "hook:stop-claude-1");
        assert!(
            stop.notes
                .iter()
                .any(|n| n.contains("no se puede representar"))
        );
        let instructions = find(&found, "instructions:instrucciones");
        assert_eq!(instructions.providers, vec![Provider::Claude]);
        assert!(
            instructions
                .notes
                .iter()
                .any(|n| n.contains("solo un cliente"))
        );
        let model = find(&found, "orchestrator:modelo");
        assert_eq!(model.summary, "codex: —");
        assert!(found.items.iter().all(|i| i.kind != ItemKind::Envfile));

        let mut decisions = BTreeMap::new();
        decisions.insert(
            "hook:pre-tool-use-claude-1".to_string(),
            Destination::Personal,
        );
        decisions.insert("hook:stop-claude-1".to_string(), Destination::Personal);
        let request = AdoptRequest {
            decisions,
            profile_name: Some("Mío".into()),
            ..Default::default()
        };
        let report = apply(&sb.paths, &request, &sb.detections()).unwrap();
        assert_eq!(report.profile_id.as_deref(), Some("mio"));
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.starts_with("hook:stop-claude-1"))
        );
        let layer = profile::load(&sb.paths, "mio").unwrap();
        assert_eq!(layer.hooks.len(), 1);
        assert_eq!(layer.hooks[0].matcher.as_deref(), Some("Bash"));
        // El archivo se copia al catálogo (`docs/spec/19-perfiles-modulares.md`).
        let copied = layer.instructions_file.unwrap();
        assert!(copied.starts_with(sb.paths.catalog_dir()));
        assert_eq!(
            std::fs::read_to_string(copied).unwrap(),
            std::fs::read_to_string(rules).unwrap()
        );
        assert_eq!(
            layer.orchestrator[&Provider::Codex].effort,
            Some(crate::layer::Effort::High)
        );
    }

    /// Con instrucciones combinadas, `CLAUDE.md` pasa a ser un archivo de Reins: si era un
    /// enlace de otra herramienta, la adopción lo registra y el plan lo sustituye (spec 21).
    #[test]
    fn a_linked_instructions_file_is_taken_over_when_reins_writes_a_file() {
        let sb = Sandbox::new();
        let corp = sb.write("dotfiles/acme.md", "# Acme\n");
        let rules = sb.write("dotfiles/AGENTS.md", "# Personal\n");
        sb.link(&rules, ".claude/CLAUDE.md");
        let layer = |path: &Path| {
            crate::layer::parse(
                &format!("schema = 1\ninstructions_file = '{}'\n", path.display()),
                Path::new("capa"),
            )
            .unwrap()
        };
        let (corporate, personal) = (layer(&corp), layer(&rules));
        let detections = sb.detections();

        assert_eq!(
            take_ownership(&sb.paths, &corporate, &personal, &detections).unwrap(),
            1
        );
        let claude_md = sb.paths.claude_dir.join("CLAUDE.md");
        let state = State::load(&sb.paths.state_file()).unwrap();
        let link = &state.entries[&target_id(TargetKind::Symlink, &claude_md, &[])];
        assert_eq!(link.kind, TargetKind::Symlink);
        assert_eq!(
            take_ownership(&sb.paths, &corporate, &personal, &detections).unwrap(),
            0,
            "ya era propio"
        );

        let plan = crate::plan::build(
            merge::merge(Some(&corporate), Some(&personal)),
            vec![crate::layer::Provider::Claude],
            &sb.paths,
            &state,
            Vec::new(),
        )
        .unwrap();
        assert!(plan.can_apply(), "{:#?}", plan.ops);
        assert!(
            plan.ops.iter().any(|o| o.path == claude_md
                && o.op == crate::plan::OpKind::Update
                && o.reason.as_deref().is_some_and(
                    |r| r.starts_with("sustituye el enlace registrado como propio (→ ")
                )),
            "{:#?}",
            plan.ops
        );
    }

    /// Un enlace que no lleva a las instrucciones adoptadas sigue siendo de quien lo puso.
    #[test]
    fn a_link_to_other_instructions_is_not_taken_over() {
        let sb = Sandbox::new();
        let corp = sb.write("dotfiles/acme.md", "# Acme\n");
        let rules = sb.write("dotfiles/AGENTS.md", "# Personal\n");
        let other = sb.write("stow/CLAUDE.md", "# De otra herramienta\n");
        sb.link(&other, ".claude/CLAUDE.md");
        let layer = |path: &Path| {
            crate::layer::parse(
                &format!("schema = 1\ninstructions_file = '{}'\n", path.display()),
                Path::new("capa"),
            )
            .unwrap()
        };
        let owned =
            take_ownership(&sb.paths, &layer(&corp), &layer(&rules), &sb.detections()).unwrap();
        assert_eq!(owned, 0);
        let state = State::load(&sb.paths.state_file()).unwrap();
        assert!(state.entries.is_empty(), "{:#?}", state.entries);
    }

    #[test]
    fn own_instruction_files_and_empty_model_settings() {
        let sb = Sandbox::new();
        sb.write(".codex/AGENTS.md", "# Propio\n");
        sb.write(".claude/settings.json", r#"{"theme": "dark"}"#);
        sb.write(".codex/config.toml", "approval_policy = \"never\"\n");
        let found = sb.discover();
        let own = find(&found, "instructions:instrucciones");
        assert_eq!(own.summary, "archivos propios");
        assert_eq!(own.suggested, Destination::Ignore);
        assert!(found.items.iter().all(|i| i.kind != ItemKind::Orchestrator));
    }

    #[test]
    fn adopting_again_into_the_same_profile_replaces_and_keeps_ownership() {
        let sb = Sandbox::new();
        sb.write(
            ".claude.json",
            r#"{"mcpServers": {"docs": {"type": "http", "url": "https://docs.example/mcp"}}}"#,
        );
        // Claude Code queda detectado por su carpeta de configuración.
        std::fs::create_dir_all(&sb.paths.claude_dir).unwrap();
        let first = apply(&sb.paths, &AdoptRequest::default(), &sb.detections()).unwrap();
        let id = first.profile_id.clone().unwrap();
        assert_eq!(first.owned, 1);
        let request = AdoptRequest {
            profile_id: Some(id.clone()),
            ..Default::default()
        };
        let again = apply(&sb.paths, &request, &sb.detections()).unwrap();
        assert_eq!(again.profile_id, Some(id.clone()));
        assert_eq!(again.owned, 0, "ya era propio");
        let layer = profile::load(&sb.paths, &id).unwrap();
        assert_eq!(layer.mcp.len(), 1, "se reemplaza, no se duplica");
        let missing = AdoptRequest {
            profile_id: Some("no-existe".into()),
            ..Default::default()
        };
        assert!(apply(&sb.paths, &missing, &sb.detections()).is_err());
    }

    #[test]
    fn helpers_convert_names_and_values() {
        assert_eq!(kebab("PreToolUse"), "pre-tool-use");
        assert_eq!(suggest("acme-x", Some("")), Destination::Personal);
        assert!(json_to_toml(&Json::Null).is_err());
        assert!(link_target(Path::new("/no/existe")).is_none());
    }
}
