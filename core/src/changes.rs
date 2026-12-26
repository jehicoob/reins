//! Resumen legible de lo que cambia entre dos versiones de un perfil, para explicar una
//! propuesta del asistente sin obligar a leer el TOML.

use crate::i18n::pick;
use crate::tr;
use serde::Serialize;

use crate::layer::{Layer, ModelChoice, Provider};

/// Tipo de cambio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    /// Algo nuevo.
    Added,
    /// Algo que desaparece.
    Removed,
    /// Algo que se modifica.
    Changed,
}

/// Un cambio en lenguaje llano.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// Tipo.
    pub op: Op,
    /// Descripción, por ejemplo «Subagente security-reviewer · Claude Code: sonnet».
    pub text: String,
}

fn client(provider: Provider) -> &'static str {
    crate::resolve::client_name(provider)
}

fn choice_text(choice: &ModelChoice) -> String {
    match (&choice.model, choice.effort) {
        (Some(model), Some(effort)) => tr!(
            "{model}, esfuerzo {}",
            "{model}, effort {}",
            effort.as_str()
        ),
        (Some(model), None) => model.clone(),
        (None, Some(effort)) => tr!("esfuerzo {}", "effort {}", effort.as_str()),
        (None, None) => pick("hereda", "inherits").into(),
    }
}

/// Compara listas con nombre y anota altas, bajas y modificaciones.
fn named<T: PartialEq>(
    out: &mut Vec<Change>,
    what: &str,
    old: &[T],
    new: &[T],
    name: impl Fn(&T) -> &str,
    detail: impl Fn(&T) -> String,
) {
    for item in new {
        match old.iter().find(|o| name(o) == name(item)) {
            None => out.push(Change {
                op: Op::Added,
                text: format!("{what} {}{}", name(item), detail(item)),
            }),
            Some(previous) if previous != item => out.push(Change {
                op: Op::Changed,
                text: format!("{what} {}{}", name(item), detail(item)),
            }),
            Some(_) => {}
        }
    }
    for item in old {
        if !new.iter().any(|n| name(n) == name(item)) {
            out.push(Change {
                op: Op::Removed,
                text: format!("{what} {}", name(item)),
            });
        }
    }
}

/// Cambios de `old` a `new`.
pub fn between(old: &Layer, new: &Layer) -> Vec<Change> {
    let mut out = Vec::new();
    let meta = |l: &Layer| l.meta.clone().unwrap_or_default();
    if meta(old).name != meta(new).name {
        out.push(Change {
            op: Op::Changed,
            text: tr!("Nombre: «{}»", "Name: “{}”", meta(new).name),
        });
    }
    if meta(old).version != meta(new).version {
        out.push(Change {
            op: Op::Changed,
            text: tr!(
                "Versión: {}",
                "Version: {}",
                meta(new)
                    .version
                    .unwrap_or_else(|| pick("sin versión", "no version").into())
            ),
        });
    }
    if old.instructions != new.instructions {
        out.push(Change {
            op: Op::Changed,
            text: pick("Instrucciones comunes", "Common instructions").into(),
        });
    }
    if old.instructions_file != new.instructions_file {
        out.push(Change {
            op: Op::Changed,
            text: match &new.instructions_file {
                Some(file) => tr!(
                    "Archivo base de instrucciones: {}",
                    "Base instructions file: {}",
                    file.display()
                ),
                None => pick(
                    "Sin archivo base de instrucciones",
                    "No base instructions file",
                )
                .into(),
            },
        });
    }
    for provider in Provider::ALL {
        let before = old.orchestrator.get(&provider);
        let after = new.orchestrator.get(&provider);
        if before != after {
            out.push(Change {
                op: Op::Changed,
                text: tr!(
                    "Agente principal en {}: {}",
                    "Main agent in {}: {}",
                    client(provider),
                    after
                        .map(choice_text)
                        .unwrap_or_else(|| pick("hereda", "inherits").into())
                ),
            });
        }
    }
    if old.delegation.enabled != new.delegation.enabled {
        out.push(Change {
            op: Op::Changed,
            text: match new.delegation.enabled {
                Some(true) => pick(
                    "Delegación en subagentes: sí",
                    "Delegation to subagents: yes",
                )
                .into(),
                Some(false) => pick(
                    "Delegación en subagentes: no",
                    "Delegation to subagents: no",
                )
                .into(),
                None => pick(
                    "Delegación en subagentes: no se cambia",
                    "Delegation to subagents: not changed",
                )
                .into(),
            },
        });
    }
    if old.delegation.claude_to_codex != new.delegation.claude_to_codex {
        out.push(Change {
            op: Op::Changed,
            text: tr!(
                "Claude Code pasa tareas a Codex: {}",
                "Claude Code hands tasks to Codex: {}",
                match new.delegation.claude_to_codex {
                    Some(true) => pick("sí", "yes"),
                    Some(false) => "no",
                    None => pick("no se cambia", "not changed"),
                }
            ),
        });
    }
    named(
        &mut out,
        pick("Subagente", "Subagent"),
        &old.agents,
        &new.agents,
        |a| &a.name,
        |a| {
            let models: Vec<String> = a
                .models
                .iter()
                .map(|(p, c)| format!("{}: {}", client(*p), choice_text(c)))
                .collect();
            if models.is_empty() {
                String::new()
            } else {
                format!(" · {}", models.join(", "))
            }
        },
    );
    named(
        &mut out,
        pick("Servidor MCP", "MCP server"),
        &old.mcp,
        &new.mcp,
        |m| &m.name,
        |m| match (&m.url, &m.command) {
            (Some(url), _) => format!(" · {url}"),
            (_, Some(command)) => format!(" · {command}"),
            _ => String::new(),
        },
    );
    named(
        &mut out,
        "Skill",
        &old.skills,
        &new.skills,
        |s| &s.name,
        |_| String::new(),
    );
    named(
        &mut out,
        "Hook",
        &old.hooks,
        &new.hooks,
        |h| &h.name,
        |h| format!(" · {}", h.event),
    );
    named(
        &mut out,
        "Variable",
        &old.env,
        &new.env,
        |e| &e.name,
        |_| String::new(),
    );
    named(
        &mut out,
        pick("Regla del asistente", "Assistant rule"),
        &old.assistant.rules,
        &new.assistant.rules,
        |r| &r.name,
        |r| {
            if r.is_enabled() {
                String::new()
            } else {
                pick(" (desactivada)", " (turned off)").into()
            }
        },
    );
    let (a, b) = (&old.assistant, &new.assistant);
    if (a.agent, a.web, a.check_security, a.check_conflicts)
        != (b.agent, b.web, b.check_security, b.check_conflicts)
    {
        out.push(Change {
            op: Op::Changed,
            text: pick("Ajustes del asistente", "Assistant settings").into(),
        });
    }
    if old.privacy != new.privacy {
        out.push(Change {
            op: Op::Changed,
            text: pick("Privacidad de los clientes", "Client privacy").into(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn summarizes_added_changed_and_removed() {
        let old = crate::layer::parse(
            "schema = 1\n[[agents]]\nname = \"a\"\ndescription = \"x\"\ninstructions = \"y\"\n[[mcp]]\nname = \"m\"\ntype = \"http\"\nurl = \"https://e.com\"\n",
            Path::new("old"),
        )
        .unwrap();
        let new = crate::layer::parse(
            "schema = 1\n[delegation]\nenabled = false\n[[agents]]\nname = \"a\"\ndescription = \"x\"\ninstructions = \"y\"\n[agents.models.claude]\nmodel = \"sonnet\"\n[[agents]]\nname = \"b\"\ndescription = \"z\"\ninstructions = \"w\"\n",
            Path::new("new"),
        )
        .unwrap();
        let changes = between(&old, &new);
        let texts: Vec<_> = changes.iter().map(|c| (c.op, c.text.as_str())).collect();
        assert!(texts.contains(&(Op::Changed, "Delegación en subagentes: no")));
        assert!(texts.contains(&(Op::Changed, "Subagente a · Claude Code: sonnet")));
        assert!(texts.contains(&(Op::Added, "Subagente b")));
        assert!(texts.contains(&(Op::Removed, "Servidor MCP m")));
    }

    fn layer(text: &str) -> Layer {
        crate::layer::parse(text, Path::new("capa")).unwrap()
    }

    fn texts(old: &Layer, new: &Layer) -> Vec<(Op, String)> {
        between(old, new)
            .into_iter()
            .map(|c| (c.op, c.text))
            .collect()
    }

    #[test]
    fn describes_every_field_in_plain_words() {
        let old = layer(
            r#"schema = 1
instructions = "Antes"
instructions_file = "/tmp/a.md"
[meta]
name = "Viejo"
version = "1.0.0"
[orchestrator.claude]
model = "sonnet"
[delegation]
enabled = false
claude_to_codex = true
[[mcp]]
name = "igual"
type = "stdio"
command = "srv"
[[mcp]]
name = "cambia"
type = "stdio"
command = "uno"
[[skills]]
name = "vieja"
[[hooks]]
name = "fmt"
event = "PostToolUse"
command = "echo"
[[env]]
name = "TOKEN_A"
[[assistant.rules]]
name = "breve"
text = "Sé breve."
"#,
        );
        let new = layer(
            r#"schema = 1
instructions = "Después"
[meta]
name = "Nuevo"
[orchestrator.claude]
model = "opus"
effort = "high"
[orchestrator.codex]
effort = "low"
[delegation]
enabled = true
[[agents]]
name = "solo-esfuerzo"
description = "d"
instructions = "i"
[agents.models.codex]
effort = "medium"
[[agents]]
name = "hereda"
description = "d"
instructions = "i"
[agents.models.claude]
[[mcp]]
name = "igual"
type = "stdio"
command = "srv"
[[mcp]]
name = "cambia"
type = "stdio"
command = "dos"
[[mcp]]
name = "remoto"
type = "http"
url = "https://r.example/mcp"
[[skills]]
name = "nueva"
[[hooks]]
name = "fmt"
event = "Stop"
command = "echo"
[[env]]
name = "TOKEN_B"
[[assistant.rules]]
name = "breve"
text = "Sé breve."
enabled = false
[[assistant.rules]]
name = "nueva-regla"
text = "Cita fuentes."
[assistant]
web = true
"#,
        );
        let found = texts(&old, &new);
        let has = |op: Op, text: &str| found.contains(&(op, text.to_string()));
        for (op, text) in [
            (Op::Changed, "Nombre: «Nuevo»"),
            (Op::Changed, "Versión: sin versión"),
            (Op::Changed, "Instrucciones comunes"),
            (Op::Changed, "Sin archivo base de instrucciones"),
            (
                Op::Changed,
                "Agente principal en Claude Code: opus, esfuerzo high",
            ),
            (Op::Changed, "Agente principal en Codex: esfuerzo low"),
            (Op::Changed, "Delegación en subagentes: sí"),
            (Op::Changed, "Claude Code pasa tareas a Codex: no se cambia"),
            (
                Op::Added,
                "Subagente solo-esfuerzo · Codex: esfuerzo medium",
            ),
            (Op::Added, "Subagente hereda · Claude Code: hereda"),
            (Op::Changed, "Servidor MCP cambia · dos"),
            (Op::Added, "Servidor MCP remoto · https://r.example/mcp"),
            (Op::Added, "Skill nueva"),
            (Op::Removed, "Skill vieja"),
            (Op::Changed, "Hook fmt · Stop"),
            (Op::Added, "Variable TOKEN_B"),
            (Op::Removed, "Variable TOKEN_A"),
            (Op::Changed, "Regla del asistente breve (desactivada)"),
            (Op::Added, "Regla del asistente nueva-regla"),
            (Op::Changed, "Ajustes del asistente"),
        ] {
            assert!(has(op, text), "falta {op:?} «{text}» en {found:#?}");
        }
        assert!(
            !found.iter().any(|(_, t)| t.contains("igual")),
            "lo que no cambia no aparece: {found:#?}"
        );

        // Y al revés: el archivo base vuelve, la versión reaparece y los interruptores cambian.
        let back = texts(&new, &old);
        assert!(back.contains(&(
            Op::Changed,
            "Archivo base de instrucciones: /tmp/a.md".to_string()
        )));
        assert!(back.contains(&(Op::Changed, "Versión: 1.0.0".to_string())));
        assert!(back.contains(&(Op::Changed, "Delegación en subagentes: no".to_string())));
        assert!(back.contains(&(
            Op::Changed,
            "Claude Code pasa tareas a Codex: sí".to_string()
        )));
        assert!(back.contains(&(Op::Changed, "Agente principal en Codex: hereda".to_string())));
    }

    #[test]
    fn delegation_toggles_and_identical_layers() {
        let on = layer("schema = 1\n[delegation]\nenabled = true\nclaude_to_codex = false\n");
        let unset = layer("schema = 1\n");
        let found = texts(&on, &unset);
        assert!(found.contains(&(
            Op::Changed,
            "Delegación en subagentes: no se cambia".to_string()
        )));
        let found = texts(&unset, &on);
        assert!(found.contains(&(
            Op::Changed,
            "Claude Code pasa tareas a Codex: no".to_string()
        )));
        assert!(between(&on, &on).is_empty());

        // Un MCP sin url ni comando (capa sin validar) se nombra sin detalle.
        let bare = Layer {
            mcp: vec![crate::layer::Mcp {
                name: "vacio".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let found = texts(&Layer::default(), &bare);
        assert_eq!(found, vec![(Op::Added, "Servidor MCP vacio".to_string())]);
    }
}
