//! Combinación de capas: la corporativa prevalece y la personal añade.
//!
//! Las reglas están en `docs/spec/03-capas-precedencia.md`. El resultado conserva el
//! origen de cada valor y la lista de valores personales anulados, para poder
//! explicarlos en el CLI y en la aplicación.

use serde::Serialize;

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::layer::{
    Agent, AssistantRule, Delegation, EnvVar, Guarantee, Hook, Layer, Mcp, ModelChoice, Origin,
    Permission, Privacy, Provider, Skill,
};

/// Valor acompañado de la capa de la que procede.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Sourced<T> {
    /// Valor efectivo.
    pub value: T,
    /// Capa de origen.
    pub origin: Origin,
}

/// Valor personal descartado porque la capa corporativa define lo mismo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Override {
    /// Qué se anuló, por ejemplo `orchestrator.claude` o `agents.reviewer`.
    pub subject: String,
    /// Valor corporativo que se aplica.
    pub corporate: String,
    /// Valor personal descartado.
    pub personal: String,
}

/// Configuración efectiva tras combinar las capas.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Effective {
    /// Providers de destino declarados; `None` significa "los detectados".
    pub providers: Option<Sourced<Vec<Provider>>>,
    /// Bloques de instrucciones en orden de aplicación (primero el corporativo).
    pub instructions: Vec<Sourced<String>>,
    /// Orquestador por provider.
    pub orchestrator: Vec<(Provider, Sourced<ModelChoice>)>,
    /// Delegación activada o no.
    pub delegation_enabled: Option<Sourced<bool>>,
    /// Delegación de Claude Code en Codex.
    pub claude_to_codex: Option<Sourced<bool>>,
    /// En qué subagentes delega el orquestador, si alguna capa lo gestiona.
    pub delegates: Option<Sourced<Vec<String>>>,
    /// Subagentes.
    pub agents: Vec<Sourced<Agent>>,
    /// Servidores MCP.
    pub mcp: Vec<Sourced<Mcp>>,
    /// Skills.
    pub skills: Vec<Sourced<Skill>>,
    /// Hooks.
    pub hooks: Vec<Sourced<Hook>>,
    /// Variables de entorno declaradas.
    pub env: Vec<Sourced<EnvVar>>,
    /// Archivos de instrucciones base, primero el corporativo y después el personal. Se
    /// combinan (no se anulan): ver `render_instructions`.
    pub instructions_files: Vec<Sourced<PathBuf>>,
    /// Ajustes y reglas efectivos del asistente de Reins.
    pub assistant: EffectiveAssistant,
    /// Envíos de los clientes que alguna capa pide apagar.
    pub privacy: EffectivePrivacy,
    /// Valores personales anulados.
    pub overrides: Vec<Override>,
}

/// Ajustes y reglas del asistente tras combinar las capas
/// (`docs/spec/18-reglas-asistente.md`). Un ajuste con origen corporativo queda bloqueado
/// en el perfil; las reglas corporativas van primero y no se pueden anular.
#[derive(Debug, Clone, Default, Serialize)]
pub struct EffectiveAssistant {
    /// Agente por defecto, si alguna capa lo fija.
    pub agent: Option<Sourced<Provider>>,
    /// Lectura web, si alguna capa la fija.
    pub web: Option<Sourced<bool>>,
    /// Análisis de seguridad de cada propuesta, si alguna capa lo fija.
    pub check_security: Option<Sourced<bool>>,
    /// Análisis de conflictos de cada propuesta, si alguna capa lo fija.
    pub check_conflicts: Option<Sourced<bool>>,
    /// Permisos que define alguna capa (los ausentes toman su valor por defecto).
    pub permissions: BTreeMap<Permission, Sourced<bool>>,
    /// Garantías que define alguna capa (las ausentes están activas).
    pub guarantees: BTreeMap<Guarantee, Sourced<bool>>,
    /// Reglas, primero las corporativas (incluye las desactivadas, para mostrarlas).
    pub rules: Vec<Sourced<AssistantRule>>,
}

impl EffectiveAssistant {
    /// Si se analiza la seguridad de las propuestas (por defecto, sí).
    pub fn checks_security(&self) -> bool {
        self.check_security.as_ref().is_none_or(|s| s.value)
    }

    /// Si se analizan los conflictos de las propuestas (por defecto, sí).
    pub fn checks_conflicts(&self) -> bool {
        self.check_conflicts.as_ref().is_none_or(|s| s.value)
    }

    /// Si el asistente puede cambiar esa área.
    pub fn allows(&self, permission: Permission) -> bool {
        self.permissions
            .get(&permission)
            .map_or(permission.default_value(), |s| s.value)
    }

    /// Si esa garantía está activa (por defecto, sí).
    pub fn keeps(&self, guarantee: Guarantee) -> bool {
        self.guarantees.get(&guarantee).is_none_or(|s| s.value)
    }

    /// Reglas activas en el orden en que se envían al agente.
    pub fn active_rules(&self) -> impl Iterator<Item = &Sourced<AssistantRule>> {
        self.rules.iter().filter(|r| r.value.is_enabled())
    }
}

/// Combina las capas corporativa y personal (cualquiera puede faltar).
pub fn merge(corporate: Option<&Layer>, personal: Option<&Layer>) -> Effective {
    let empty = Layer::default();
    let corp = corporate.unwrap_or(&empty);
    let pers = personal.unwrap_or(&empty);
    let mut out = Effective::default();

    out.providers = pick(
        "providers",
        corp.providers.clone(),
        pers.providers.clone(),
        &mut out.overrides,
    );

    for (layer, origin) in [(corp, Origin::Corporate), (pers, Origin::Personal)] {
        if let Some(text) = layer.instructions.as_ref().filter(|t| !t.trim().is_empty()) {
            out.instructions.push(Sourced {
                value: text.clone(),
                origin,
            });
        }
    }

    for provider in Provider::ALL {
        let subject = format!("orchestrator.{}", provider.id());
        let chosen = pick(
            &subject,
            corp.orchestrator.get(&provider).cloned(),
            pers.orchestrator.get(&provider).cloned(),
            &mut out.overrides,
        );
        if let Some(choice) = chosen {
            out.orchestrator.push((provider, choice));
        }
    }

    let Delegation {
        enabled: corp_enabled,
        claude_to_codex: corp_cross,
        delegates: corp_delegates,
    } = corp.delegation.clone();
    out.delegates = pick(
        "delegation.delegates",
        corp_delegates,
        pers.delegation.delegates.clone(),
        &mut out.overrides,
    );
    out.delegation_enabled = pick(
        "delegation.enabled",
        corp_enabled,
        pers.delegation.enabled,
        &mut out.overrides,
    );
    out.claude_to_codex = pick(
        "delegation.claude_to_codex",
        corp_cross,
        pers.delegation.claude_to_codex,
        &mut out.overrides,
    );

    out.agents = merge_named_by(
        "agents",
        &corp.agents,
        &pers.agents,
        |a| &a.name,
        same_agent,
        &mut out.overrides,
    );
    out.mcp = merge_named("mcp", &corp.mcp, &pers.mcp, |m| &m.name, &mut out.overrides);
    out.skills = merge_named(
        "skills",
        &corp.skills,
        &pers.skills,
        |s| &s.name,
        &mut out.overrides,
    );
    out.hooks = merge_named(
        "hooks",
        &corp.hooks,
        &pers.hooks,
        |h| &h.name,
        &mut out.overrides,
    );
    out.env = merge_named("env", &corp.env, &pers.env, |e| &e.name, &mut out.overrides);
    out.assistant = merge_assistant(corp, pers, &mut out.overrides);
    let asked = |field: fn(&Privacy) -> Option<bool>| {
        if field(&corp.privacy) == Some(true) {
            Some(Origin::Corporate)
        } else {
            (field(&pers.privacy) == Some(true)).then_some(Origin::Personal)
        }
    };
    out.privacy = EffectivePrivacy {
        disable_telemetry: asked(|p| p.disable_telemetry),
        disable_reports: asked(|p| p.disable_reports),
        disable_nonessential_traffic: asked(|p| p.disable_nonessential_traffic),
    };
    for (layer, origin) in [(corp, Origin::Corporate), (pers, Origin::Personal)] {
        for file in layer
            .instructions_file
            .iter()
            .chain(layer.extra_instruction_files.iter())
        {
            if !out.instructions_files.iter().any(|f| &f.value == file) {
                out.instructions_files.push(Sourced {
                    value: file.clone(),
                    origin,
                });
            }
        }
    }
    out
}

/// Combina los ajustes y las reglas del asistente con la misma precedencia que el resto.
fn merge_assistant(
    corp: &Layer,
    pers: &Layer,
    overrides: &mut Vec<Override>,
) -> EffectiveAssistant {
    let (c, p) = (&corp.assistant, &pers.assistant);
    EffectiveAssistant {
        agent: pick("assistant.agent", c.agent, p.agent, overrides),
        web: pick("assistant.web", c.web, p.web, overrides),
        check_security: pick(
            "assistant.check_security",
            c.check_security,
            p.check_security,
            overrides,
        ),
        check_conflicts: pick(
            "assistant.check_conflicts",
            c.check_conflicts,
            p.check_conflicts,
            overrides,
        ),
        permissions: Permission::ALL
            .iter()
            .filter_map(|&perm| {
                pick(
                    &format!("assistant.permissions.{}", perm.id()),
                    c.permissions.get(&perm).copied(),
                    p.permissions.get(&perm).copied(),
                    overrides,
                )
                .map(|value| (perm, value))
            })
            .collect(),
        guarantees: Guarantee::ALL
            .iter()
            .filter_map(|&g| {
                pick(
                    &format!("assistant.guarantees.{}", g.id()),
                    c.guarantees.get(&g).copied(),
                    p.guarantees.get(&g).copied(),
                    overrides,
                )
                .map(|value| (g, value))
            })
            .collect(),
        rules: merge_named(
            "assistant.rules",
            &c.rules,
            &p.rules,
            |r| &r.name,
            overrides,
        ),
    }
}

/// Envíos que se apagan y la capa que lo pide; `None`, no se toca.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct EffectivePrivacy {
    /// Métricas de uso.
    pub disable_telemetry: Option<Origin>,
    /// Errores y comentarios.
    pub disable_reports: Option<Origin>,
    /// Todo el tráfico no esencial (solo Claude Code).
    pub disable_nonessential_traffic: Option<Origin>,
}

/// Elige el valor corporativo si existe; si ambos difieren, registra la anulación.
fn pick<T: Clone + PartialEq + Serialize>(
    subject: &str,
    corporate: Option<T>,
    personal: Option<T>,
    overrides: &mut Vec<Override>,
) -> Option<Sourced<T>> {
    match (corporate, personal) {
        (Some(corp), Some(pers)) => {
            if corp != pers {
                overrides.push(Override {
                    subject: subject.to_string(),
                    corporate: shown(&corp),
                    personal: shown(&pers),
                });
            }
            Some(Sourced {
                value: corp,
                origin: Origin::Corporate,
            })
        }
        (Some(corp), None) => Some(Sourced {
            value: corp,
            origin: Origin::Corporate,
        }),
        (None, Some(pers)) => Some(Sourced {
            value: pers,
            origin: Origin::Personal,
        }),
        (None, None) => None,
    }
}

/// Une listas con nombre: las corporativas primero y, de las personales, solo las que
/// no colisionan. Cada colisión con contenido distinto queda registrada.
fn merge_named<T: Clone + PartialEq + Serialize>(
    kind: &str,
    corporate: &[T],
    personal: &[T],
    name_of: impl Fn(&T) -> &String,
    overrides: &mut Vec<Override>,
) -> Vec<Sourced<T>> {
    merge_named_by(kind, corporate, personal, name_of, |a, b| a == b, overrides)
}

/// Dos subagentes son el mismo si solo difieren en dónde están sus archivos nativos (cada
/// catálogo guarda su copia): se comparan sus contenidos, no sus rutas.
fn same_agent(a: &Agent, b: &Agent) -> bool {
    if a == b {
        return true;
    }
    let normalized = |agent: &Agent| {
        let contents: Vec<_> = agent
            .files
            .iter()
            .map(|(provider, file)| (*provider, std::fs::read(file).ok()))
            .collect();
        let mut rest = agent.clone();
        rest.files.clear();
        (rest, contents)
    };
    normalized(a) == normalized(b)
}

/// Como [`merge_named`], con una comparación propia para decidir si una colisión cambia algo.
fn merge_named_by<T: Clone + Serialize>(
    kind: &str,
    corporate: &[T],
    personal: &[T],
    name_of: impl Fn(&T) -> &String,
    same: impl Fn(&T, &T) -> bool,
    overrides: &mut Vec<Override>,
) -> Vec<Sourced<T>> {
    let mut out: Vec<Sourced<T>> = corporate
        .iter()
        .map(|item| Sourced {
            value: item.clone(),
            origin: Origin::Corporate,
        })
        .collect();
    for item in personal {
        match corporate.iter().find(|c| name_of(c) == name_of(item)) {
            Some(corp) => {
                if !same(corp, item) {
                    overrides.push(Override {
                        subject: format!("{kind}.{}", name_of(item)),
                        corporate: shown(&corp),
                        personal: shown(item),
                    });
                }
            }
            None => out.push(Sourced {
                value: item.clone(),
                origin: Origin::Personal,
            }),
        }
    }
    out
}

/// Representación legible de un valor para mostrar una anulación (JSON compacto).
fn shown<T: Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "?".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layer::{McpType, parse};
    use std::path::Path;

    #[test]
    fn same_agent_from_two_catalogs_is_not_an_override() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, text: &str| {
            let path = dir.path().join(name);
            std::fs::write(&path, text).unwrap();
            path
        };
        let layer_with = |path: &Path| {
            parse(
                &format!(
                    "schema = 1\n[[agents]]\nname = \"tester\"\ndescription = \"d\"\ninstructions = \"i\"\n[agents.files]\nclaude = '{}'\n",
                    path.display()
                ),
                Path::new("x"),
            )
            .unwrap()
        };
        let corp = layer_with(&file("corp.md", "igual"));
        let same = layer_with(&file("pers.md", "igual"));
        assert!(merge(Some(&corp), Some(&same)).overrides.is_empty());
        let other = layer_with(&file("otro.md", "distinto"));
        let eff = merge(Some(&corp), Some(&other));
        assert_eq!(eff.overrides[0].subject, "agents.tester");
        assert_eq!(eff.agents.len(), 1);
    }

    #[test]
    fn assistant_permissions_and_guarantees_default_and_lock() {
        let corp = crate::layer::parse(
            "schema = 1\n[assistant.permissions]\napply = true\n[assistant.guarantees]\nhide_secrets = true\n",
            Path::new("c"),
        )
        .unwrap();
        let pers = crate::layer::parse(
            "schema = 1\n[assistant.permissions]\napply = false\nlibrary = false\n[assistant.guarantees]\nhide_secrets = false\nconfirm = false\n",
            Path::new("p"),
        )
        .unwrap();
        let eff = merge(Some(&corp), Some(&pers));
        let a = &eff.assistant;
        assert!(a.allows(Permission::Apply), "gana la política");
        assert!(!a.allows(Permission::Library));
        assert!(a.allows(Permission::Skills), "por defecto");
        assert!(!a.allows(Permission::Security), "por defecto");
        assert!(a.keeps(Guarantee::HideSecrets), "gana la política");
        assert!(!a.keeps(Guarantee::Confirm));
        assert!(a.keeps(Guarantee::ContentAsData));
        assert!(
            eff.overrides
                .iter()
                .any(|o| o.subject == "assistant.permissions.apply")
        );
        // Guardar desde la app serializa la capa: las claves deben volver a leerse igual.
        let text = toml::to_string_pretty(&pers).unwrap();
        assert!(text.contains("library = false"), "{text}");
        assert_eq!(crate::layer::parse(&text, Path::new("p")).unwrap(), pers);
        let empty = merge(None, None);
        assert!(!empty.assistant.allows(Permission::Apply));
        assert!(empty.assistant.keeps(Guarantee::Confirm));
        assert!(
            crate::layer::parse(
                "schema = 1\n[assistant.permissions]\nborrar_todo = true\n",
                Path::new("x")
            )
            .is_err()
        );
    }

    #[test]
    fn assistant_rules_from_policy_win_and_lock_settings() {
        let corp = layer(
            "schema = 1\n[assistant]\ncheck_security = true\n[[assistant.rules]]\nname = \"sin-red\"\ntext = \"Nada de red sin revisar.\"\n",
        );
        let pers = layer(
            "schema = 1\n[assistant]\ncheck_security = false\nweb = true\n[[assistant.rules]]\nname = \"sin-red\"\ntext = \"Da igual la red.\"\nenabled = false\n[[assistant.rules]]\nname = \"breve\"\ntext = \"Responde breve.\"\n",
        );
        let eff = merge(Some(&corp), Some(&pers));
        let a = &eff.assistant;
        assert!(a.checks_security(), "la política fija la seguridad");
        assert_eq!(
            a.check_security.as_ref().map(|s| s.origin),
            Some(Origin::Corporate)
        );
        assert_eq!(
            a.web.as_ref().map(|s| (s.value, s.origin)),
            Some((true, Origin::Personal))
        );
        let names: Vec<_> = a
            .active_rules()
            .map(|r| (r.value.name.as_str(), r.origin))
            .collect();
        assert_eq!(
            names,
            vec![("sin-red", Origin::Corporate), ("breve", Origin::Personal)]
        );
        assert!(
            eff.overrides
                .iter()
                .any(|o| o.subject == "assistant.rules.sin-red")
        );
        assert!(
            eff.overrides
                .iter()
                .any(|o| o.subject == "assistant.check_security")
        );
    }

    fn layer(text: &str) -> Layer {
        parse(text, Path::new("test.toml")).unwrap()
    }

    #[test]
    fn corporate_wins_and_reports_override() {
        let corp = layer("schema = 1\n[orchestrator.claude]\nmodel = \"sonnet\"\n");
        let pers = layer("schema = 1\n[orchestrator.claude]\nmodel = \"opus\"\n");
        let eff = merge(Some(&corp), Some(&pers));
        let (provider, choice) = &eff.orchestrator[0];
        assert_eq!(*provider, Provider::Claude);
        assert_eq!(choice.value.model.as_deref(), Some("sonnet"));
        assert_eq!(choice.origin, Origin::Corporate);
        assert_eq!(eff.overrides.len(), 1);
        assert_eq!(eff.overrides[0].subject, "orchestrator.claude");
    }

    #[test]
    fn personal_adds_new_items_and_loses_collisions() {
        let corp = layer(
            "schema = 1\n[[mcp]]\nname = \"docs\"\ntype = \"http\"\nurl = \"https://corp.example/mcp\"\n",
        );
        let pers = layer(
            "schema = 1\n[[mcp]]\nname = \"docs\"\ntype = \"http\"\nurl = \"https://mine.example/mcp\"\n\n[[mcp]]\nname = \"local\"\ntype = \"stdio\"\ncommand = \"tool\"\n",
        );
        let eff = merge(Some(&corp), Some(&pers));
        assert_eq!(eff.mcp.len(), 2);
        assert_eq!(
            eff.mcp[0].value.url.as_deref(),
            Some("https://corp.example/mcp")
        );
        assert_eq!(eff.mcp[1].value.kind, McpType::Stdio);
        assert_eq!(eff.mcp[1].origin, Origin::Personal);
        assert_eq!(eff.overrides[0].subject, "mcp.docs");
    }

    #[test]
    fn instructions_are_concatenated_corporate_first() {
        let corp = layer("schema = 1\ninstructions = \"Norma corporativa\"\n");
        let pers = layer("schema = 1\ninstructions = \"Preferencia personal\"\n");
        let eff = merge(Some(&corp), Some(&pers));
        assert_eq!(eff.instructions.len(), 2);
        assert_eq!(eff.instructions[0].origin, Origin::Corporate);
        assert!(eff.overrides.is_empty());
    }

    #[test]
    fn identical_values_are_not_overrides() {
        let text = "schema = 1\n[delegation]\nenabled = false\n";
        let eff = merge(Some(&layer(text)), Some(&layer(text)));
        assert!(eff.overrides.is_empty());
        assert!(!eff.delegation_enabled.unwrap().value);
    }

    #[test]
    fn hooks_files_and_identical_agents_merge_without_noise() {
        let corp = layer(
            "schema = 1\ninstructions_file = \"/tmp/comun.md\"\n[assistant]\ncheck_conflicts = false\n[[hooks]]\nname = \"fmt\"\nevent = \"Stop\"\ncommand = \"a\"\n[[agents]]\nname = \"x\"\ndescription = \"d\"\ninstructions = \"i\"\n",
        );
        let pers = layer(
            "schema = 1\ninstructions_file = \"/tmp/comun.md\"\n[[hooks]]\nname = \"fmt\"\nevent = \"Stop\"\ncommand = \"b\"\n[[agents]]\nname = \"x\"\ndescription = \"d\"\ninstructions = \"i\"\n",
        );
        let eff = merge(Some(&corp), Some(&pers));
        assert_eq!(
            eff.instructions_files.len(),
            1,
            "el mismo archivo no se repite"
        );
        assert_eq!(eff.instructions_files[0].origin, Origin::Corporate);
        let subjects: Vec<&str> = eff.overrides.iter().map(|o| o.subject.as_str()).collect();
        assert_eq!(
            subjects,
            vec!["hooks.fmt"],
            "el subagente idéntico no anula nada"
        );
        assert!(!eff.assistant.checks_conflicts());
        assert!(merge(None, None).assistant.checks_conflicts());
    }
}
