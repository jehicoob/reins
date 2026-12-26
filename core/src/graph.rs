//! Comprobaciones deterministas de la composición: referencias, ciclos y profundidad de la
//! delegación, piezas sin conectar y exclusividades que un cliente no puede imponer
//! (`docs/spec/19-perfiles-modulares.md`, «Comprobaciones deterministas»).
//!
//! El asistente propone, pero cada propuesta y cada aplicación pasan por aquí. Los errores
//! impiden aplicar.

use crate::i18n::pick;
use crate::tr;
use std::collections::{BTreeMap, BTreeSet};

use crate::compose::Note;
use crate::layer::{CodexFallback, Origin, Provider};
use crate::merge::Effective;
use crate::validate::{Cause, Finding, Level};

/// Profundidad máxima de delegación bajo la conversación principal en Claude Code
/// (documentación de subagentes, 2026-12).
pub const CLAUDE_MAX_DEPTH: usize = 3;

/// Hallazgos de la composición efectiva para los clientes `providers`. `notes` son las
/// notas de la resolución de cada capa (piezas que faltan o corporativas sin corporativo).
pub fn findings(
    effective: &Effective,
    providers: &[Provider],
    notes: &[(Note, Origin)],
) -> Vec<Finding> {
    let mut out = Vec::new();
    let finding = |level, provider, subject: &str, message: String| Finding {
        level,
        provider,
        subject: subject.to_string(),
        message,
        cause: Cause::Invalid,
    };
    for (note, origin) in notes {
        let (level, cause) = match &note.missing {
            Some((piece, name)) => (
                Level::Error,
                Cause::PieceMissing {
                    piece: *piece,
                    name: name.clone(),
                    corporate: *origin == Origin::Corporate,
                },
            ),
            None => (Level::Warning, Cause::Invalid),
        };
        out.push(Finding {
            cause,
            ..finding(
                level,
                None,
                pick("composición", "composition"),
                note.text.clone(),
            )
        });
    }

    let agents: BTreeMap<&str, &crate::layer::Agent> = effective
        .agents
        .iter()
        .map(|a| (a.value.name.as_str(), &a.value))
        .collect();
    let roots: Option<&Vec<String>> = effective.delegates.as_ref().map(|d| &d.value);

    // Referencias.
    for name in roots.into_iter().flatten() {
        if !agents.contains_key(name.as_str()) {
            out.push(finding(
                Level::Error,
                None,
                "delegation.delegates",
                tr!(
                    "el orquestador delega en «{name}», que no está en la configuración",
                    "the orchestrator delegates to “{name}”, which is not in the configuration"
                ),
            ));
        }
    }
    for agent in agents.values() {
        for target in agent.delegates.iter().flatten() {
            if target == &agent.name {
                out.push(finding(
                    Level::Error,
                    None,
                    &format!("agents.{}", agent.name),
                    pick(
                        "un subagente no puede delegar en sí mismo",
                        "a subagent cannot delegate to itself",
                    )
                    .into(),
                ));
            } else if !agents.contains_key(target.as_str()) {
                out.push(finding(
                    Level::Error,
                    None,
                    &format!("agents.{}", agent.name),
                    tr!(
                        "delega en «{target}», que no está en la configuración",
                        "it delegates to “{target}”, which is not in the configuration"
                    ),
                ));
            }
        }
    }

    // Ciclos y profundidad.
    let edges = |name: &str| -> Vec<String> {
        agents
            .get(name)
            .and_then(|a| a.delegates.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|t| agents.contains_key(t.as_str()) && t != name)
            .collect()
    };
    let mut cycle_reported = false;
    let mut depth_of: BTreeMap<String, usize> = BTreeMap::new();
    let starts: Vec<String> = match roots {
        Some(list) => list.clone(),
        None => agents.keys().map(|s| s.to_string()).collect(),
    };
    for start in &starts {
        let mut path = vec![start.clone()];
        longest(
            start,
            1,
            &edges,
            &mut path,
            &mut depth_of,
            &mut cycle_reported,
            &mut out,
        );
    }
    let deepest = depth_of.values().copied().max().unwrap_or(0);
    if providers.contains(&Provider::Claude) && deepest > CLAUDE_MAX_DEPTH {
        out.push(finding(
            Level::Error,
            Some(Provider::Claude),
            "delegation",
            tr!("la cadena de delegación tiene {deepest} niveles y Claude Code admite {CLAUDE_MAX_DEPTH}", "the delegation chain has {deepest} levels and Claude Code supports \
             {CLAUDE_MAX_DEPTH}"
            ),
        ));
    }
    if let Some(list) = roots {
        let mut reachable: BTreeSet<String> = BTreeSet::new();
        let mut pending: Vec<String> = list.clone();
        while let Some(next) = pending.pop() {
            if reachable.insert(next.clone()) {
                pending.extend(edges(&next));
            }
        }
        for name in agents.keys().filter(|n| !reachable.contains(**n)) {
            out.push(finding(
                Level::Warning,
                None,
                &format!("agents.{name}"),
                pick(
                    "nadie delega en este subagente",
                    "nobody delegates to this subagent",
                )
                .into(),
            ));
        }
    }

    // Piezas exclusivas sin conectar y lo que un cliente no puede imponer.
    for mcp in effective
        .mcp
        .iter()
        .map(|m| &m.value)
        .filter(|m| m.exclusive)
    {
        let users: Vec<&str> = agents
            .values()
            .filter(|a| a.mcp.contains(&mcp.name))
            .map(|a| a.name.as_str())
            .collect();
        if users.is_empty() {
            out.push(finding(
                Level::Warning,
                None,
                &format!("mcp.{}", mcp.name),
                pick(
                    "es exclusivo, pero ningún subagente lo usa: no se instala",
                    "it is exclusive, but no subagent uses it: it is not installed",
                )
                .into(),
            ));
        } else if providers.contains(&Provider::Codex) {
            let message = match mcp.codex_fallback {
                Some(CodexFallback::Global) => tr!(
                    "Codex no admite MCP por subagente: se instala para todos y las instrucciones indican que lo usa {}",
                    "Codex does not support MCP per subagent: it is installed for everyone and the \
                     instructions say that it is used by {}",
                    users.join(", ")
                ),
                _ => pick(
                    "Codex no admite MCP por subagente: no se instala en Codex",
                    "Codex does not support MCP per subagent: it is not installed in Codex",
                )
                .to_string(),
            };
            out.push(finding(
                Level::Info,
                Some(Provider::Codex),
                &format!("mcp.{}", mcp.name),
                message,
            ));
        }
    }
    for hook in effective
        .hooks
        .iter()
        .map(|h| &h.value)
        .filter(|h| h.exclusive)
    {
        let used = agents.values().any(|a| a.hooks.contains(&hook.name));
        if !used {
            out.push(finding(
                Level::Warning,
                None,
                &format!("hooks.{}", hook.name),
                pick(
                    "es exclusivo, pero ningún subagente lo usa: no se instala",
                    "it is exclusive, but no subagent uses it: it is not installed",
                )
                .into(),
            ));
        } else if providers.contains(&Provider::Codex) {
            out.push(finding(
                Level::Info,
                Some(Provider::Codex),
                &format!("hooks.{}", hook.name),
                pick(
                    "Codex no admite hooks por subagente: no se instala en Codex",
                    "Codex does not support hooks per subagent: it is not installed in Codex",
                )
                .into(),
            ));
        }
    }
    for skill in effective
        .skills
        .iter()
        .map(|s| &s.value)
        .filter(|s| s.exclusive)
    {
        if providers.contains(&Provider::Claude) {
            out.push(finding(
                Level::Info,
                Some(Provider::Claude),
                &format!("skills.{}", skill.name),
                pick("Claude Code no permite ocultar una skill: se precarga en su subagente, pero los demás también la ven", "Claude Code cannot hide a skill: it is preloaded in its subagent, but the \
                 others see it too").into(),
            ));
        }
    }
    for agent in agents.values() {
        if agent.delegates.as_ref().is_some_and(|d| !d.is_empty())
            && providers.contains(&Provider::Codex)
        {
            out.push(finding(
                Level::Info,
                Some(Provider::Codex),
                &format!("agents.{}", agent.name),
                pick("Codex no permite limitar en quién delega cada subagente: va en sus instrucciones", "Codex cannot limit whom each subagent delegates to: it goes in its \
                 instructions")
                    .into(),
            ));
        }
    }
    out
}

/// Recorre la delegación en profundidad: anota el nivel de cada subagente e informa de los
/// ciclos (una sola vez).
#[allow(clippy::too_many_arguments)]
fn longest(
    name: &str,
    depth: usize,
    edges: &dyn Fn(&str) -> Vec<String>,
    path: &mut Vec<String>,
    depth_of: &mut BTreeMap<String, usize>,
    cycle_reported: &mut bool,
    out: &mut Vec<Finding>,
) {
    let entry = depth_of.entry(name.to_string()).or_insert(0);
    if *entry >= depth {
        return;
    }
    *entry = depth;
    for next in edges(name) {
        if path.contains(&next) {
            if !*cycle_reported {
                *cycle_reported = true;
                let mut cycle = path.clone();
                cycle.push(next.clone());
                out.push(Finding {
                    level: Level::Error,
                    provider: None,
                    subject: "delegation".into(),
                    message: tr!(
                        "la delegación tiene un ciclo: {}",
                        "the delegation has a cycle: {}",
                        cycle.join(" → ")
                    ),
                    cause: Cause::Invalid,
                });
            }
            continue;
        }
        path.push(next.clone());
        longest(&next, depth + 1, edges, path, depth_of, cycle_reported, out);
        path.pop();
    }
}

/// Profundidad de la delegación (1 = el orquestador delega en subagentes que no delegan).
pub fn depth(effective: &Effective) -> usize {
    let mut out = Vec::new();
    let agents: BTreeMap<&str, &crate::layer::Agent> = effective
        .agents
        .iter()
        .map(|a| (a.value.name.as_str(), &a.value))
        .collect();
    let edges = |name: &str| -> Vec<String> {
        agents
            .get(name)
            .and_then(|a| a.delegates.clone())
            .unwrap_or_default()
            .into_iter()
            .filter(|t| agents.contains_key(t.as_str()) && t != name)
            .collect()
    };
    let mut depth_of = BTreeMap::new();
    let mut reported = false;
    for start in agents.keys() {
        let mut path = vec![start.to_string()];
        longest(
            start,
            1,
            &edges,
            &mut path,
            &mut depth_of,
            &mut reported,
            &mut out,
        );
    }
    depth_of.values().copied().max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::parse;
    use crate::merge::merge;
    use std::path::Path;

    fn effective(text: &str) -> Effective {
        merge(None, Some(&parse(text, Path::new("p")).unwrap()))
    }

    fn agent(name: &str, delegates: &str) -> String {
        format!(
            "[[agents]]\nname = \"{name}\"\ndescription = \"d\"\ninstructions = \"i\"\ndelegates = [{delegates}]\n"
        )
    }

    #[test]
    fn cycles_depth_and_unreachable_agents_are_detected() {
        let cycle = effective(&format!(
            "schema = 1\n[delegation]\ndelegates = [\"a\"]\n{}{}",
            agent("a", "\"b\""),
            agent("b", "\"a\"")
        ));
        let found = findings(&cycle, &Provider::ALL, &[]);
        assert!(
            found
                .iter()
                .any(|f| f.message.contains("ciclo") && f.level == Level::Error)
        );

        let deep = effective(&format!(
            "schema = 1\n[delegation]\ndelegates = [\"a\"]\n{}{}{}{}{}",
            agent("a", "\"b\""),
            agent("b", "\"c\""),
            agent("c", "\"d\""),
            agent("d", ""),
            agent("solo", "")
        ));
        assert_eq!(depth(&deep), 4);
        let found = findings(&deep, &[Provider::Claude], &[]);
        assert!(found.iter().any(|f| f.message.contains("4 niveles")));
        assert!(
            found
                .iter()
                .any(|f| f.subject == "agents.solo" && f.message.contains("nadie delega"))
        );
        let codex_only = findings(&deep, &[Provider::Codex], &[]);
        assert!(
            !codex_only.iter().any(|f| f.level == Level::Error),
            "Codex no limita la profundidad"
        );
    }

    #[test]
    fn exclusive_pieces_explain_what_each_client_can_enforce() {
        let eff = effective(
            "schema = 1\n[[mcp]]\nname = \"stitch\"\ntype = \"http\"\nurl = \"https://s.example/mcp\"\nexclusive = true\n[[agents]]\nname = \"ui\"\ndescription = \"d\"\ninstructions = \"i\"\nmcp = [\"stitch\"]\n",
        );
        let found = findings(
            &eff,
            &Provider::ALL,
            &[(
                Note {
                    text: "Falta subagente «x»".into(),
                    missing: Some((crate::compose::PieceKind::Agent, "x".into())),
                },
                Origin::Corporate,
            )],
        );
        assert!(
            found.iter().any(|f| f.provider == Some(Provider::Codex)
                && f.message.contains("no se instala en Codex"))
        );
        assert!(
            found
                .iter()
                .any(|f| f.level == Level::Error && f.subject == "composición")
        );
    }

    #[test]
    fn broken_references_and_notes_are_reported() {
        let eff = effective(&format!(
            "schema = 1\n[delegation]\ndelegates = [\"a\", \"fantasma\"]\n{}{}{}",
            agent("a", "\"a\", \"nadie\", \"b\", \"c\""),
            agent("b", "\"a\""),
            agent("c", "\"a\"")
        ));
        let found = findings(
            &eff,
            &[Provider::Claude],
            &[(
                Note {
                    text: "El subagente «x» viene del corporativo, pero no hay ninguno activo"
                        .into(),
                    missing: None,
                },
                Origin::Personal,
            )],
        );
        let has = |level: Level, subject: &str, text: &str| {
            found
                .iter()
                .any(|f| f.level == level && f.subject == subject && f.message.contains(text))
        };
        assert!(has(Level::Warning, "composición", "no hay ninguno activo"));
        assert!(has(Level::Error, "delegation.delegates", "«fantasma»"));
        assert!(has(
            Level::Error,
            "agents.a",
            "no puede delegar en sí mismo"
        ));
        assert!(has(Level::Error, "agents.a", "«nadie»"));
        // Un ciclo se informa una sola vez aunque se recorra desde varios puntos.
        let cycles = found.iter().filter(|f| f.message.contains("ciclo")).count();
        assert_eq!(cycles, 1, "{found:#?}");
        // Sin delegación gestionada no se avisa de subagentes inalcanzables.
        let free = effective(&format!("schema = 1\n{}", agent("solo", "")));
        assert!(findings(&free, &Provider::ALL, &[]).is_empty());
    }

    #[test]
    fn exclusive_pieces_without_users_and_codex_limits() {
        let eff = effective(
            r#"schema = 1
[[mcp]]
name = "suelto"
type = "http"
url = "https://s.example/mcp"
exclusive = true
[[mcp]]
name = "global"
type = "http"
url = "https://g.example/mcp"
exclusive = true
codex_fallback = "global"
[[hooks]]
name = "huerfano"
event = "Stop"
command = "echo"
exclusive = true
[[hooks]]
name = "propio"
event = "Stop"
command = "echo"
exclusive = true
[[skills]]
name = "solo-ui"
exclusive = true
[[agents]]
name = "ui"
description = "d"
instructions = "i"
mcp = ["global"]
hooks = ["propio"]
skills = ["solo-ui"]
delegates = ["tester"]
[[agents]]
name = "tester"
description = "d"
instructions = "i"
"#,
        );
        let found = findings(&eff, &Provider::ALL, &[]);
        let has = |provider: Option<Provider>, subject: &str, text: &str| {
            found
                .iter()
                .any(|f| f.provider == provider && f.subject == subject && f.message.contains(text))
        };
        assert!(has(None, "mcp.suelto", "ningún subagente lo usa"));
        assert!(has(
            Some(Provider::Codex),
            "mcp.global",
            "se instala para todos y las instrucciones indican que lo usa ui"
        ));
        assert!(has(None, "hooks.huerfano", "ningún subagente lo usa"));
        assert!(has(
            Some(Provider::Codex),
            "hooks.propio",
            "no admite hooks por subagente"
        ));
        assert!(has(
            Some(Provider::Claude),
            "skills.solo-ui",
            "no permite ocultar una skill"
        ));
        assert!(has(
            Some(Provider::Codex),
            "agents.ui",
            "no permite limitar en quién delega"
        ));
        // Solo Claude Code: sin avisos de Codex.
        let claude = findings(&eff, &[Provider::Claude], &[]);
        assert!(
            !claude.iter().any(|f| f.provider == Some(Provider::Codex)),
            "{claude:#?}"
        );
        // Solo Codex: la skill exclusiva no genera el aviso de Claude Code.
        let codex = findings(&eff, &[Provider::Codex], &[]);
        assert!(
            !codex.iter().any(|f| f.subject == "skills.solo-ui"),
            "{codex:#?}"
        );
        assert_eq!(depth(&eff), 2);
    }
}
