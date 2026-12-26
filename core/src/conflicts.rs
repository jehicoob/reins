//! Conflictos estructurales entre piezas: skills que compiten por las mismas tareas,
//! hooks que repiten el mismo comando, servidores MCP duplicados, delegación sin destino y
//! nombres repetidos entre skills y subagentes.
//!
//! Las reglas están en `docs/spec/17-conflictos.md`. Todo es determinista y de solo
//! lectura: el módulo nunca escribe y no decide nada; describe el conflicto, da la
//! evidencia y sugiere cómo resolverlo. Los conflictos semánticos (instrucciones que se
//! contradicen) los analiza el asistente.

use crate::i18n::pick;
use crate::tr;
use std::collections::BTreeSet;
use std::path::Path;

use serde::Serialize;
use serde_json::Value as Json;

use crate::layer::{Hook, Mcp, McpType, Provider, supports_hook_event};
use crate::merge::Effective;
use crate::native::load_json;
use crate::paths::Paths;
use crate::render::hook_group;
use crate::resolve::client_name;
use crate::validate::frontmatter;

/// Tipo de conflicto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Dos piezas compiten por las mismas tareas (descripciones que se solapan).
    Overlap,
    /// Dos hooks ejecutan el mismo comando en el mismo evento sobre lo mismo.
    HookEvent,
    /// Dos servidores MCP apuntan al mismo sitio.
    McpDuplicate,
    /// La delegación está activada pero no tiene a quién delegar.
    DelegationTarget,
    /// Un subagente y una skill se llaman igual.
    NameClash,
}

/// Un conflicto detectado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Conflict {
    /// Tipo.
    pub kind: Kind,
    /// Piezas implicadas, con los identificadores de nodo del lienzo (`skill:<n>`,
    /// `agent:<n>`, `hook:<n>`, `mcp:<n>`, `foreign-hook:<evento>`).
    pub subjects: Vec<String>,
    /// Clientes donde ocurre.
    pub providers: Vec<Provider>,
    /// Qué pasa, en una frase.
    pub message: String,
    /// Cómo resolverlo, en una frase.
    pub hint: String,
    /// Evidencia (palabras compartidas, filtros, comandos), sin secretos.
    pub detail: Vec<String>,
}

/// Dos hooks distintos que se ejecutan en el mismo evento de un cliente. Es información, no
/// un conflicto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookCompanion {
    /// Los dos hooks (`hook:<n>` o `foreign-hook:<evento>`); el primero es de Reins.
    pub subjects: [String; 2],
    /// Cliente donde ocurre.
    pub provider: Provider,
    /// Evento que comparten.
    pub event: String,
    /// Comandos del segundo hook.
    pub commands: Vec<String>,
}

/// Detecta los conflictos de una configuración efectiva en los clientes `providers`.
///
/// `effective` debe tener resueltas las carpetas de las skills (como en el estado), para
/// poder leer su descripción. Lee además los hooks nativos para encontrar los ajenos.
pub fn detect(effective: &Effective, providers: &[Provider], paths: &Paths) -> Vec<Conflict> {
    let mut out = Vec::new();
    overlaps(effective, providers, &mut out);
    hook_events(effective, providers, paths, &mut out);
    mcp_duplicates(effective, providers, &mut out);
    delegation_targets(effective, providers, &mut out);
    name_clashes(effective, providers, &mut out);
    out.sort_by(|a, b| (a.kind, &a.subjects).cmp(&(b.kind, &b.subjects)));
    out
}

/// `true` si una pieza con esta lista de clientes se instala en `provider`.
fn installs_on(listed: &[Provider], provider: Provider) -> bool {
    listed.is_empty() || listed.contains(&provider)
}

/// Clientes de `providers` donde se instalan las dos piezas.
fn common(a: &[Provider], b: &[Provider], providers: &[Provider]) -> Vec<Provider> {
    providers
        .iter()
        .copied()
        .filter(|p| installs_on(a, *p) && installs_on(b, *p))
        .collect()
}

/// Nombres de los clientes, separados por « y ».
fn clients(providers: &[Provider]) -> String {
    providers
        .iter()
        .map(|p| client_name(*p))
        .collect::<Vec<_>>()
        .join(pick(" y ", " and "))
}

// ---------------------------------------------------------------- solapamiento

/// Palabras que no ayudan a distinguir tareas.
const STOPWORDS: &[&str] = &[
    "para",
    "cuando",
    "antes",
    "después",
    "despues",
    "este",
    "esta",
    "esto",
    "estos",
    "estas",
    "sobre",
    "entre",
    "cada",
    "todo",
    "todos",
    "toda",
    "todas",
    "usar",
    "úsalo",
    "usalo",
    "utiliza",
    "utilízalo",
    "haya",
    "hayan",
    "puede",
    "pueden",
    "debe",
    "como",
    "donde",
    "desde",
    "hasta",
    "también",
    "tambien",
    "solo",
    "sólo",
    "otro",
    "otra",
    "otros",
    "otras",
    "with",
    "when",
    "that",
    "this",
    "from",
    "your",
    "into",
    "before",
    "after",
    "use",
    "used",
    "using",
    "should",
    "about",
    "them",
    "they",
    "will",
    "have",
    "there",
    "which",
    "while",
    "agente",
    "agent",
    "skill",
    "subagente",
    "subagent",
];

/// Palabras significativas de una descripción: minúsculas, de 4 letras o más, sin las
/// vacías, con una «s» final quitada para que «diff» y «diffs» coincidan.
fn significant_words(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 4 && !STOPWORDS.contains(&w.as_str()))
        .map(|w| match w.strip_suffix('s') {
            Some(stem) if stem.chars().count() >= 4 => stem.to_string(),
            _ => w,
        })
        .collect()
}

/// Descripción de una skill leída de su `SKILL.md`, si se puede.
fn skill_description(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("SKILL.md")).ok()?;
    frontmatter(&text)
        .into_iter()
        .find(|(key, _)| key == "description")
        .map(|(_, value)| value)
}

/// Pieza descrita que puede competir con otras.
struct Described {
    id: String,
    providers: Vec<Provider>,
    words: BTreeSet<String>,
}

fn overlaps(effective: &Effective, providers: &[Provider], out: &mut Vec<Conflict>) {
    let mut items: Vec<Described> = Vec::new();
    for skill in &effective.skills {
        let Some(description) = skill.value.path.as_deref().and_then(skill_description) else {
            continue;
        };
        items.push(Described {
            id: format!("skill:{}", skill.value.name),
            providers: skill.value.providers.clone(),
            words: significant_words(&description),
        });
    }
    for agent in &effective.agents {
        items.push(Described {
            id: format!("agent:{}", agent.value.name),
            providers: agent.value.providers.clone(),
            words: significant_words(&agent.value.description),
        });
    }
    drop_generic_words(&mut items);
    for (i, a) in items.iter().enumerate() {
        for b in &items[i + 1..] {
            // Dos subagentes que se parecen no compiten: el orquestador elige por nombre.
            if a.id.starts_with("agent:") && b.id.starts_with("agent:") {
                continue;
            }
            let shared: Vec<&String> = a.words.intersection(&b.words).collect();
            let shortest = a.words.len().min(b.words.len());
            let on = common(&a.providers, &b.providers, providers);
            if shared.len() < 2 || shortest == 0 || shared.len() * 2 < shortest || on.is_empty() {
                continue;
            }
            let (na, nb) = (short(&a.id), short(&b.id));
            let words = shared
                .iter()
                .map(|w| tr!("«{w}»", "“{w}”"))
                .collect::<Vec<_>>()
                .join(", ");
            out.push(Conflict {
                kind: Kind::Overlap,
                subjects: vec![a.id.clone(), b.id.clone()],
                providers: on,
                message: tr!(
                    "{na} y {nb} se solapan: sus descripciones comparten {words}.",
                    "{na} and {nb} overlap: their descriptions share {words}."
                ),
                hint: tr!(
                    "Acota la descripción de una de las dos para que diga qué hace y qué no \
                     (por ejemplo, que {nb} no cubre lo que hace {na}).",
                    "Narrow the description of one of them so it says what it does and what it \
                     does not (for example, that {nb} does not cover what {na} does)."
                ),
                detail: vec![tr!(
                    "palabras compartidas: {words}",
                    "shared words: {words}"
                )],
            });
        }
    }
}

/// Quita las palabras que aparecen en muchas descripciones del propio catálogo
/// («project», «version», «review»…): no distinguen tareas y producen falsos positivos.
/// Se consideran genéricas las que están en al menos 3 descripciones y en al menos el 8 %
/// de ellas.
fn drop_generic_words(items: &mut [Described]) {
    let mut frequency: std::collections::BTreeMap<String, usize> = Default::default();
    for item in items.iter() {
        for word in &item.words {
            *frequency.entry(word.clone()).or_default() += 1;
        }
    }
    let threshold = 3.max(items.len().div_ceil(12));
    for item in items.iter_mut() {
        item.words
            .retain(|w| frequency.get(w).copied().unwrap_or(0) < threshold);
    }
}

/// Nombre sin el prefijo de tipo.
fn short(id: &str) -> &str {
    id.split_once(':').map(|(_, n)| n).unwrap_or(id)
}

// ---------------------------------------------------------------- hooks

/// Hook visto en un cliente: propio (gestionado por Reins) o ajeno.
#[derive(Clone)]
struct SeenHook {
    id: String,
    event: String,
    matcher: Option<String>,
    /// Comandos del grupo: uno si es propio; un grupo ajeno puede tener varios.
    commands: Vec<String>,
}

impl SeenHook {
    fn is_foreign(&self) -> bool {
        self.id.starts_with("foreign-")
    }

    /// Primer comando que también ejecuta `other`, sin contar espacios sobrantes.
    fn shared_command(&self, other: &SeenHook) -> Option<&str> {
        self.commands
            .iter()
            .map(|c| c.trim())
            .find(|c| !c.is_empty() && other.commands.iter().any(|o| o.trim() == *c))
    }
}

/// Archivo nativo con los hooks de un cliente.
fn hooks_file(provider: Provider, paths: &Paths) -> std::path::PathBuf {
    match provider {
        Provider::Claude => paths.claude_dir.join("settings.json"),
        Provider::Codex => paths.codex_dir.join("hooks.json"),
    }
}

/// Hooks ajenos de un cliente: los grupos nativos que no coinciden con ningún hook
/// gestionado. Un archivo ausente o dañado no aporta nada (la validación ya lo informa).
fn foreign_hooks(provider: Provider, managed: &[&Hook], paths: &Paths) -> Vec<SeenHook> {
    let Ok(Some(doc)) = load_json(&hooks_file(provider, paths)) else {
        return Vec::new();
    };
    let Some(events) = doc.get("hooks").and_then(Json::as_object) else {
        return Vec::new();
    };
    let ours: Vec<Json> = managed.iter().map(|h| hook_group(h)).collect();
    let mut out = Vec::new();
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            if ours.contains(group) {
                continue;
            }
            let matcher = group
                .get("matcher")
                .and_then(Json::as_str)
                .map(String::from);
            let commands: Vec<String> = group
                .get("hooks")
                .and_then(Json::as_array)
                .into_iter()
                .flatten()
                .filter_map(|h| h.get("command").and_then(Json::as_str))
                .map(String::from)
                .collect();
            out.push(SeenHook {
                id: format!("foreign-hook:{event}"),
                event: event.clone(),
                matcher,
                commands,
            });
        }
    }
    out
}

/// `true` si dos filtros de hook pueden coincidir con la misma herramienta.
fn matchers_cross(a: Option<&str>, b: Option<&str>) -> bool {
    let tokens = |m: Option<&str>| -> Option<BTreeSet<String>> {
        let m = m.map(str::trim).filter(|m| !m.is_empty() && *m != "*")?;
        // Un patrón con comodines se trata como «puede coincidir con todo».
        if m.contains(".*") || m.contains('[') || m.contains('(') {
            return None;
        }
        Some(m.split('|').map(|t| t.trim().to_string()).collect())
    };
    match (tokens(a), tokens(b)) {
        (Some(x), Some(y)) => !x.is_disjoint(&y),
        _ => true,
    }
}

/// Parejas de hooks que se ejecutan en el mismo evento de `provider`, con al menos uno
/// gestionado por Reins. Dos hooks ajenos entre sí no son asunto de Reins.
fn hook_pairs(
    effective: &Effective,
    provider: Provider,
    paths: &Paths,
) -> Vec<(SeenHook, SeenHook)> {
    let managed: Vec<&Hook> = effective
        .hooks
        .iter()
        .map(|h| &h.value)
        .filter(|h| installs_on(&h.providers, provider) && supports_hook_event(provider, &h.event))
        .collect();
    let mut seen: Vec<SeenHook> = managed
        .iter()
        .map(|h| SeenHook {
            id: format!("hook:{}", h.name),
            event: h.event.clone(),
            matcher: h.matcher.clone(),
            commands: vec![h.command.clone()],
        })
        .collect();
    seen.extend(foreign_hooks(provider, &managed, paths));
    let mut out = Vec::new();
    for (i, a) in seen.iter().enumerate() {
        for b in &seen[i + 1..] {
            // Los gestionados van primero: si `a` es ajeno, `b` también.
            if !a.is_foreign()
                && a.event == b.event
                && matchers_cross(a.matcher.as_deref(), b.matcher.as_deref())
            {
                out.push((a.clone(), b.clone()));
            }
        }
    }
    out
}

/// El mismo comando registrado dos veces: se ejecuta dos veces en cada evento.
fn hook_events(
    effective: &Effective,
    providers: &[Provider],
    paths: &Paths,
    out: &mut Vec<Conflict>,
) {
    for &provider in providers {
        for (a, b) in hook_pairs(effective, provider, paths) {
            let Some(command) = a.shared_command(&b) else {
                continue;
            };
            let label = |h: &SeenHook| {
                if h.is_foreign() {
                    pick("un hook ajeno a Reins", "a hook from outside Reins").to_string()
                } else {
                    short(&h.id).to_string()
                }
            };
            out.push(Conflict {
                kind: Kind::HookEvent,
                subjects: vec![a.id.clone(), b.id.clone()],
                providers: vec![provider],
                message: tr!(
                    "{} y {} ejecutan el mismo comando en {} ({}): se repite cada vez.",
                    "{} and {} run the same command in {} ({}): it runs twice every time.",
                    label(&a),
                    label(&b),
                    client_name(provider),
                    a.event
                ),
                hint: pick("Deja solo uno de los dos.", "Keep only one of them.").into(),
                detail: vec![tr!("comando: {command}", "command: {command}")],
            });
        }
    }
}

/// Hooks distintos que se ejecutan en el mismo evento. No es un conflicto: los clientes
/// admiten varios hooks por evento. Se informa para saber qué más se ejecuta.
pub fn hook_companions(
    effective: &Effective,
    providers: &[Provider],
    paths: &Paths,
) -> Vec<HookCompanion> {
    let mut out = Vec::new();
    for &provider in providers {
        for (a, b) in hook_pairs(effective, provider, paths) {
            if a.shared_command(&b).is_none() {
                out.push(HookCompanion {
                    subjects: [a.id, b.id],
                    provider,
                    event: a.event,
                    commands: b.commands,
                });
            }
        }
    }
    out
}

// ---------------------------------------------------------------- MCP

/// Destino de un servidor MCP para compararlo: URL o comando con argumentos.
fn mcp_target(server: &Mcp) -> Option<String> {
    match server.kind {
        McpType::Http => server
            .url
            .as_ref()
            .map(|u| u.trim_end_matches('/').to_string()),
        McpType::Stdio => server
            .command
            .as_ref()
            .map(|c| format!("{c} {}", server.args.join(" ")).trim().to_string()),
    }
}

fn mcp_duplicates(effective: &Effective, providers: &[Provider], out: &mut Vec<Conflict>) {
    let servers: Vec<&Mcp> = effective.mcp.iter().map(|m| &m.value).collect();
    for (i, a) in servers.iter().enumerate() {
        for b in &servers[i + 1..] {
            let (Some(ta), Some(tb)) = (mcp_target(a), mcp_target(b)) else {
                continue;
            };
            let on = common(&a.providers, &b.providers, providers);
            if ta != tb || on.is_empty() {
                continue;
            }
            out.push(Conflict {
                kind: Kind::McpDuplicate,
                subjects: vec![format!("mcp:{}", a.name), format!("mcp:{}", b.name)],
                providers: on.clone(),
                message: tr!(
                    "{} y {} apuntan al mismo servidor en {}: sus herramientas se duplican.",
                    "{} and {} point to the same server in {}: their tools are duplicated.",
                    a.name,
                    b.name,
                    clients(&on)
                ),
                hint: pick("Deja solo uno de los dos.", "Keep only one of them.").into(),
                detail: vec![tr!("destino: {ta}", "target: {ta}")],
            });
        }
    }
}

// ---------------------------------------------------------------- delegación y nombres

fn delegation_targets(effective: &Effective, providers: &[Provider], out: &mut Vec<Conflict>) {
    if effective.delegation_enabled.as_ref().map(|d| d.value) != Some(true) {
        return;
    }
    for &provider in providers {
        if effective
            .agents
            .iter()
            .any(|a| installs_on(&a.value.providers, provider))
        {
            continue;
        }
        out.push(Conflict {
            kind: Kind::DelegationTarget,
            subjects: vec!["main".into()],
            providers: vec![provider],
            message: tr!(
                "La delegación está activada en {}, pero no hay subagentes para ese cliente.",
                "Delegation is on in {}, but there are no subagents for that client.",
                client_name(provider)
            ),
            hint: pick(
                "Añade un subagente para ese cliente o desactiva la delegación.",
                "Add a subagent for that client or turn off delegation.",
            )
            .into(),
            detail: Vec::new(),
        });
    }
}

fn name_clashes(effective: &Effective, providers: &[Provider], out: &mut Vec<Conflict>) {
    let normal = |name: &str| name.replace('_', "-").to_lowercase();
    for agent in &effective.agents {
        for skill in &effective.skills {
            let on = common(&agent.value.providers, &skill.value.providers, providers);
            if normal(&agent.value.name) != normal(&skill.value.name) || on.is_empty() {
                continue;
            }
            out.push(Conflict {
                kind: Kind::NameClash,
                subjects: vec![
                    format!("agent:{}", agent.value.name),
                    format!("skill:{}", skill.value.name),
                ],
                providers: on.clone(),
                message: tr!(
                    "{} es a la vez subagente y skill en {}: el agente puede confundirlos.",
                    "{} is both a subagent and a skill in {}: the agent may confuse them.",
                    agent.value.name,
                    clients(&on)
                ),
                hint: pick("Renombra uno de los dos.", "Rename one of them.").into(),
                detail: Vec::new(),
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::Origin;
    use crate::layer::{Agent, Skill};
    use crate::merge::Sourced;

    fn sourced<T>(value: T) -> Sourced<T> {
        Sourced {
            value,
            origin: Origin::Personal,
        }
    }

    fn agent(name: &str, description: &str) -> Agent {
        Agent {
            name: name.into(),
            description: description.into(),
            instructions: "x".into(),
            ..Default::default()
        }
    }

    fn hook(name: &str, event: &str, matcher: Option<&str>, providers: Vec<Provider>) -> Hook {
        Hook {
            name: name.into(),
            event: event.into(),
            matcher: matcher.map(String::from),
            command: format!("{name}.sh"),
            timeout: None,
            providers,
            exclusive: false,
        }
    }

    #[test]
    fn skill_and_agent_with_shared_words_overlap() {
        let dir = tempfile::tempdir().unwrap();
        let skill_dir = dir.path().join("pr-security-check");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: pr-security-check\ndescription: Revisa diffs de pull requests buscando fallos de seguridad\n---\n",
        )
        .unwrap();
        let effective = Effective {
            skills: vec![sourced(Skill {
                name: "pr-security-check".into(),
                path: Some(skill_dir),
                providers: vec![],
                exclusive: false,
            })],
            agents: vec![sourced(agent(
                "reviewer",
                "Revisa diffs antes de un commit buscando errores",
            ))],
            ..Default::default()
        };
        let paths = Paths::for_home(dir.path());
        let found = detect(&effective, &Provider::ALL, &paths);
        let overlap = found
            .iter()
            .find(|c| c.kind == Kind::Overlap)
            .expect("solapamiento");
        assert_eq!(
            overlap.subjects,
            vec!["skill:pr-security-check", "agent:reviewer"]
        );
        assert!(overlap.message.contains("«diff»"), "{}", overlap.message);
    }

    #[test]
    fn words_common_to_the_catalog_do_not_count() {
        let generic = "Implement project components using the installed version";
        let mut agents: Vec<_> = (0..4)
            .map(|i| sourced(agent(&format!("a{i}"), generic)))
            .collect();
        agents.push(sourced(agent("b", "Review queries")));
        let mut items: Vec<Described> = agents
            .iter()
            .map(|a| Described {
                id: format!("skill:{}", a.value.name),
                providers: vec![],
                words: significant_words(&a.value.description),
            })
            .collect();
        drop_generic_words(&mut items);
        assert!(items[0].words.is_empty(), "{:?}", items[0].words);
        assert!(items[4].words.contains("querie") || items[4].words.contains("queries"));
    }

    #[test]
    fn unrelated_descriptions_do_not_overlap() {
        let effective = Effective {
            agents: vec![
                sourced(agent("reviewer", "Revisa diffs antes de un commit")),
                sourced(agent("designer", "Propone estados de interfaz")),
            ],
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let found = detect(&effective, &Provider::ALL, &Paths::for_home(dir.path()));
        assert!(found.iter().all(|c| c.kind != Kind::Overlap), "{found:?}");
    }

    #[test]
    fn repeated_command_is_a_conflict_and_a_different_hook_is_a_companion() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let ours = hook("fmt-on-save", "PostToolUse", Some("Edit|Write"), vec![]);
        std::fs::create_dir_all(&paths.claude_dir).unwrap();
        let settings = serde_json::json!({
            "hooks": { "PostToolUse": [
                hook_group(&ours),
                { "matcher": "Write", "hooks": [{ "type": "command", "command": "npx prettier --write" }] },
                { "matcher": "Edit", "hooks": [
                    { "type": "command", "command": "echo listo" },
                    { "type": "command", "command": ours.command.clone() }
                ] }
            ]}
        });
        std::fs::write(paths.claude_dir.join("settings.json"), settings.to_string()).unwrap();
        let effective = Effective {
            hooks: vec![sourced(ours)],
            ..Default::default()
        };
        let found = detect(&effective, &[Provider::Claude], &paths);
        let hooks: Vec<_> = found.iter().filter(|c| c.kind == Kind::HookEvent).collect();
        assert_eq!(hooks.len(), 1, "{found:?}");
        assert_eq!(
            hooks[0].subjects,
            vec!["hook:fmt-on-save", "foreign-hook:PostToolUse"]
        );
        assert!(hooks[0].detail[0].contains(&effective.hooks[0].value.command));
        // El de prettier hace otra cosa: solo se informa de que se ejecuta también.
        let companions = hook_companions(&effective, &[Provider::Claude], &paths);
        assert_eq!(companions.len(), 1, "{companions:?}");
        assert_eq!(
            companions[0].subjects,
            ["hook:fmt-on-save", "foreign-hook:PostToolUse"]
        );
        assert_eq!(companions[0].commands, vec!["npx prettier --write"]);
    }

    #[test]
    fn hooks_on_different_tools_or_clients_do_not_collide() {
        let dir = tempfile::tempdir().unwrap();
        let effective = Effective {
            hooks: vec![
                sourced(hook("a", "PreToolUse", Some("Bash"), vec![])),
                sourced(hook("b", "PreToolUse", Some("Edit"), vec![])),
                sourced(hook("c", "PreToolUse", None, vec![Provider::Codex])),
            ],
            ..Default::default()
        };
        let found = detect(
            &effective,
            &[Provider::Claude],
            &Paths::for_home(dir.path()),
        );
        assert!(found.iter().all(|c| c.kind != Kind::HookEvent), "{found:?}");
        let paths = Paths::for_home(dir.path());
        assert!(hook_companions(&effective, &[Provider::Claude], &paths).is_empty());
        assert!(matchers_cross(None, Some("Bash")));
        assert!(matchers_cross(Some("Edit|Write"), Some("Write")));
        assert!(!matchers_cross(Some("Edit"), Some("Bash")));
    }

    #[test]
    fn duplicated_mcp_delegation_without_agents_and_name_clash() {
        let mcp = |name: &str| Mcp {
            name: name.into(),
            kind: McpType::Http,
            url: Some("https://mcp.context7.com/mcp".into()),
            ..Default::default()
        };
        let effective = Effective {
            mcp: vec![sourced(mcp("context7")), sourced(mcp("docs"))],
            delegation_enabled: Some(sourced(true)),
            agents: vec![sourced(Agent {
                providers: vec![Provider::Claude],
                ..agent("reviewer", "Revisa cambios")
            })],
            skills: vec![sourced(Skill {
                name: "reviewer".into(),
                path: None,
                providers: vec![],
                exclusive: false,
            })],
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let found = detect(&effective, &Provider::ALL, &Paths::for_home(dir.path()));
        let kinds: Vec<Kind> = found.iter().map(|c| c.kind).collect();
        assert!(kinds.contains(&Kind::McpDuplicate), "{kinds:?}");
        assert!(kinds.contains(&Kind::NameClash), "{kinds:?}");
        let delegation: Vec<_> = found
            .iter()
            .filter(|c| c.kind == Kind::DelegationTarget)
            .collect();
        assert_eq!(delegation.len(), 1);
        assert_eq!(delegation[0].providers, vec![Provider::Codex]);
    }

    #[test]
    fn wildcard_matchers_cross_everything_and_incomplete_mcp_is_skipped() {
        assert!(matchers_cross(Some("Edit.*"), Some("Bash")));
        assert!(matchers_cross(Some("[EB]dit"), Some("Bash")));
        assert!(matchers_cross(Some("*"), Some("Bash")));
        assert!(!matchers_cross(Some("Edit|Write"), Some("Bash")));
        assert!(matchers_cross(Some("Edit|Write"), Some("Write")));

        // Un MCP sin destino (sin url ni comando) no se compara con nadie.
        let effective = Effective {
            mcp: vec![
                sourced(Mcp {
                    name: "sin-destino".into(),
                    kind: McpType::Http,
                    ..Default::default()
                }),
                sourced(Mcp {
                    name: "otro".into(),
                    kind: McpType::Stdio,
                    ..Default::default()
                }),
            ],
            ..Default::default()
        };
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        assert!(detect(&effective, &Provider::ALL, &paths).is_empty());
    }
}
