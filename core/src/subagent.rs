//! Lectura de subagentes nativos para editarlos con el formulario, y modelos sugeridos.
//!
//! Un subagente adoptado se guarda como archivo nativo que se instala tal cual. Para
//! editarlo, [`convert`] lo transforma en campos de [`Agent`] sin perder información:
//! lo que el formulario no edita pasa a `extra`. Ver
//! `docs/spec/13-explorador-y-subagentes.md`.

use crate::i18n::pick;
use crate::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Serialize;

use crate::error::{Error, Result};
use crate::frontmatter::{self, Value};
use crate::layer::{Agent, Effort, Layer, ModelChoice, Provider, is_kebab_case};
use crate::paths::Paths;
use crate::profile;

/// Alias de modelo que Claude Code acepta en los subagentes.
pub const CLAUDE_ALIASES: [&str; 4] = ["inherit", "sonnet", "opus", "haiku"];

/// Resultado de convertir un subagente nativo en campos del formulario.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Conversion {
    /// Subagente sin archivos nativos, con los campos leídos de ellos.
    pub agent: Agent,
    /// Avisos para el usuario (por ejemplo, instrucciones distintas por cliente).
    pub notes: Vec<String>,
}

/// Lo leído de un archivo nativo.
struct Native {
    description: Option<String>,
    instructions: String,
    model: Option<String>,
    effort: Option<String>,
    extra: toml::Table,
}

/// Convierte los archivos nativos de `agent` en campos editables.
///
/// # Errors
/// Devuelve error si un archivo no se puede leer o contiene una estructura que no se
/// puede representar en el formulario; en ese caso el subagente sigue en modo nativo.
pub fn convert(agent: &Agent) -> Result<Conversion> {
    let mut out = agent.clone();
    out.files.clear();
    let mut notes = Vec::new();
    let mut read = BTreeMap::new();
    for (provider, file) in &agent.files {
        let native = match provider {
            Provider::Claude => read_claude(file)?,
            Provider::Codex => read_codex(file)?,
        };
        read.insert(*provider, native);
    }

    // Claude Code define lo común; Codex conserva en `extra` lo que difiera.
    let common = read
        .get(&Provider::Claude)
        .or_else(|| read.get(&Provider::Codex));
    if let Some(common) = common {
        if let Some(description) = &common.description {
            out.description = description.clone();
        }
        out.instructions = common.instructions.clone();
    }
    for (provider, native) in read {
        let mut extra = native.extra;
        if provider == Provider::Codex {
            if native.instructions.trim() != out.instructions.trim() {
                extra.insert(
                    "developer_instructions".into(),
                    toml::Value::String(native.instructions.clone()),
                );
                notes.push(
                    pick("Codex usa instrucciones distintas a las de Claude Code: se conservan como campo propio de Codex.", "Codex uses different instructions from Claude Code's: they are kept as a \
                     Codex-only field.")
                        .into(),
                );
            }
            if let Some(description) = native.description
                && description.trim() != out.description.trim()
            {
                extra.insert("description".into(), toml::Value::String(description));
                notes.push(
                    pick("Codex usa una descripción distinta: se conserva como campo propio de Codex.", "Codex uses a different description: it is kept as a Codex-only field.")
                        .into(),
                );
            }
        }
        let effort_key = match provider {
            Provider::Claude => "effort",
            Provider::Codex => "model_reasoning_effort",
        };
        let effort = match native.effort {
            Some(text) => match parse_effort(&text) {
                Some(effort) => Some(effort),
                None => {
                    // Nivel que Reins no conoce: se conserva literal.
                    extra.insert(effort_key.into(), toml::Value::String(text));
                    None
                }
            },
            None => None,
        };
        if native.model.is_some() || effort.is_some() {
            out.models.insert(
                provider,
                ModelChoice {
                    model: native.model,
                    effort,
                },
            );
        } else {
            out.models.remove(&provider);
        }
        if extra.is_empty() {
            out.extra.remove(&provider);
        } else {
            out.extra.insert(provider, extra);
        }
    }
    Ok(Conversion { agent: out, notes })
}

/// Descripción que declara el archivo nativo de un agente (primero el de Claude Code).
///
/// Cuando un agente tiene archivo nativo, ese archivo se instala tal cual y su descripción es
/// la que ve el cliente; la copia de la capa puede haberse quedado atrás. Devuelve `None` si
/// no hay archivo, no se puede leer o no declara descripción.
pub fn native_description(agent: &Agent) -> Option<String> {
    Provider::ALL.iter().find_map(|provider| {
        let file = agent.files.get(provider)?;
        let native = match provider {
            Provider::Claude => read_claude(file),
            Provider::Codex => read_codex(file),
        };
        native
            .ok()?
            .description
            .filter(|text| !text.trim().is_empty())
    })
}

/// Pone en cada agente con archivo nativo la descripción de ese archivo (ver
/// [`native_description`]).
pub fn use_native_descriptions(agents: &mut [Agent]) {
    for agent in agents {
        if let Some(description) = native_description(agent) {
            agent.description = description;
        }
    }
}

fn parse_effort(text: &str) -> Option<Effort> {
    serde_json::from_value(serde_json::Value::String(text.trim().to_string())).ok()
}

fn read_text(file: &Path) -> Result<String> {
    std::fs::read_to_string(file).map_err(|e| Error::io(file, e))
}

/// Problema del texto de un archivo nativo del subagente `name`, si lo tiene: Claude Code
/// necesita frontmatter con `name`; Codex, TOML válido. En los dos, el nombre declarado debe
/// seguir siendo `name` (las mismas reglas que las propuestas del asistente).
///
/// No exige que el formulario pueda representar el archivo: un archivo nativo se instala tal
/// cual y puede tener estructuras que el formulario no edita.
pub(crate) fn native_problem(provider: Provider, name: &str, text: &str) -> Option<String> {
    let declared = match provider {
        Provider::Claude => {
            let Some(front) = frontmatter::parse(text) else {
                return Some(
                    pick("no tiene frontmatter `---`", "it has no `---` frontmatter").into(),
                );
            };
            match front.get("name") {
                Some(value) => Some(value.display()),
                None => {
                    return Some(
                        pick(
                            "no declara `name` en el frontmatter",
                            "it does not declare `name` in the frontmatter",
                        )
                        .into(),
                    );
                }
            }
        }
        Provider::Codex => {
            let path = Path::new("codex.toml");
            if let Err(err) = parse_codex(text, path) {
                return Some(err.to_string());
            }
            toml::from_str::<toml::Table>(text)
                .ok()
                .and_then(|t| t.get("name").and_then(|v| v.as_str()).map(str::to_string))
        }
    };
    match declared {
        Some(declared) if declared != name => Some(tr!(
            "cambiaría el nombre a «{declared}»: debe seguir siendo «{name}»",
            "it would change the name to “{declared}”: it must stay “{name}”"
        )),
        _ => None,
    }
}

/// Convierte el texto de un subagente de Claude Code (de un plugin) en un [`Agent`] que
/// conserva **todos** sus campos: lo que el formulario no edita (`tools`, `maxTurns`…) va a
/// `extra`. Perder uno podría ampliar lo que el subagente puede hacer.
///
/// La excepción son los campos de `ignored`, que se descartan aunque tengan una estructura que
/// no se podría conservar. Devuelve también los que se descartaron.
///
/// # Errors
/// Devuelve un motivo legible si falta `name` o `description`, o si un campo tiene una
/// estructura que no se puede conservar.
pub fn from_claude_text(
    text: &str,
    ignored: &[&str],
) -> std::result::Result<(Agent, Vec<String>), String> {
    let mut front = frontmatter::parse(text).ok_or(pick(
        "no tiene frontmatter `---`",
        "it has no `---` frontmatter",
    ))?;
    let name = front
        .get("name")
        .map(Value::display)
        .filter(|n| is_kebab_case(n))
        .ok_or(pick(
            "falta `name` o no es kebab-case",
            "`name` is missing or is not kebab-case",
        ))?;
    let mut dropped = Vec::new();
    front.entries.retain(|(key, _)| {
        let drop = ignored.contains(&key.as_str());
        if drop {
            dropped.push(key.clone());
        }
        !drop
    });
    let native = claude_native(front).map_err(|key| {
        tr!(
            "Reins no puede conservar su campo `{key}`",
            "Reins cannot keep its field `{key}`"
        )
    })?;
    let description = native
        .description
        .filter(|d| !d.trim().is_empty())
        .ok_or(pick("falta `description`", "`description` is missing"))?;
    let mut extra = native.extra;
    let effort = native.effort.and_then(|text| {
        let effort = parse_effort(&text);
        if effort.is_none() {
            extra.insert("effort".into(), toml::Value::String(text));
        }
        effort
    });
    let mut agent = Agent {
        name,
        description,
        instructions: if native.instructions.is_empty() {
            pick(
                "Sigue la descripción del subagente.",
                "Follow the subagent's description.",
            )
            .into()
        } else {
            native.instructions
        },
        providers: vec![Provider::Claude],
        ..Default::default()
    };
    if native.model.is_some() || effort.is_some() {
        let choice = ModelChoice {
            model: native.model,
            effort,
        };
        agent.models.insert(Provider::Claude, choice);
    }
    if !extra.is_empty() {
        agent.extra.insert(Provider::Claude, extra);
    }
    Ok((agent, dropped))
}

fn read_claude(file: &Path) -> Result<Native> {
    let text = read_text(file)?;
    let front = frontmatter::parse(&text).ok_or_else(|| {
        Error::parse(
            file,
            pick("no tiene frontmatter `---`", "it has no `---` frontmatter"),
        )
    })?;
    claude_native(front).map_err(|key| {
        Error::parse(
            file,
            tr!(
                "el campo `{key}` tiene una estructura que el formulario no puede representar",
                "the field `{key}` has a structure the form cannot represent"
            ),
        )
    })
}

/// Reparte el frontmatter de Claude Code entre los campos del formulario y `extra`. El error
/// es el nombre del campo que no se puede representar.
fn claude_native(front: frontmatter::Frontmatter) -> std::result::Result<Native, String> {
    let mut native = Native {
        description: None,
        instructions: front.body.trim().to_string(),
        model: None,
        effort: None,
        extra: toml::Table::new(),
    };
    for (key, value) in front.entries {
        match key.as_str() {
            "name" => {}
            "description" => native.description = Some(value.display()),
            "model" => native.model = Some(value.display()).filter(|m| !m.is_empty()),
            "effort" => native.effort = Some(value.display()).filter(|e| !e.is_empty()),
            _ => {
                let value = match value {
                    Value::Text(text) => toml::Value::String(text),
                    Value::Bool(flag) => toml::Value::Boolean(flag),
                    Value::Int(number) => toml::Value::Integer(number),
                    Value::List(items) => {
                        toml::Value::Array(items.into_iter().map(toml::Value::String).collect())
                    }
                    Value::Nested => return Err(key),
                };
                native.extra.insert(key, value);
            }
        }
    }
    Ok(native)
}

fn read_codex(file: &Path) -> Result<Native> {
    parse_codex(&read_text(file)?, file)
}

fn parse_codex(text: &str, file: &Path) -> Result<Native> {
    let mut table: toml::Table =
        toml::from_str(text).map_err(|e| Error::parse(file, e.to_string()))?;
    let mut take = |key: &str| match table.remove(key) {
        Some(toml::Value::String(text)) => Some(text),
        Some(other) => Some(other.to_string()),
        None => None,
    };
    let _ = take("name");
    Ok(Native {
        description: take("description"),
        instructions: take("developer_instructions")
            .unwrap_or_default()
            .trim()
            .to_string(),
        model: take("model"),
        effort: take("model_reasoning_effort"),
        extra: table,
    })
}

/// Modelos que ya aparecen en la configuración, por cliente, ordenados y sin repetir.
///
/// Fuentes: ajustes de Claude Code y Codex, sus subagentes instalados, los subagentes de
/// la biblioteca y de la política, y los perfiles. En Claude Code se añaden los alias
/// estables al final. Los archivos ilegibles se ignoran: son solo sugerencias.
pub fn suggested_models(paths: &Paths) -> BTreeMap<Provider, Vec<String>> {
    let mut found: BTreeMap<Provider, BTreeSet<String>> = BTreeMap::new();
    let mut add = |provider: Provider, model: Option<String>| {
        if let Some(model) = model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
        {
            found.entry(provider).or_default().insert(model);
        }
    };

    // Ajustes de cada cliente.
    if let Ok(text) = std::fs::read_to_string(paths.claude_dir.join("settings.json"))
        && let Ok(json) = serde_json::from_str::<serde_json::Value>(&text)
    {
        add(Provider::Claude, json["model"].as_str().map(str::to_string));
    }
    if let Ok(text) = std::fs::read_to_string(paths.codex_dir.join("config.toml"))
        && let Ok(table) = toml::from_str::<toml::Table>(&text)
    {
        add(Provider::Codex, string_at(&table, "model"));
        if let Some(toml::Value::Table(profiles)) = table.get("profiles") {
            for profile in profiles.values().filter_map(|p| p.as_table()) {
                add(Provider::Codex, string_at(profile, "model"));
            }
        }
    }

    // Archivos de subagentes: instalados, biblioteca y política.
    let roots = [
        paths.claude_dir.join("agents"),
        paths.codex_dir.join("agents"),
        paths.library_dir().join("agents/claude"),
        paths.library_dir().join("agents/codex"),
        paths.corporate_dir().join("agents/claude"),
        paths.corporate_dir().join("agents/codex"),
    ];
    for dir in roots {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for path in entries.filter_map(|e| e.ok()).map(|e| e.path()) {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            match path.extension().and_then(|e| e.to_str()) {
                Some("md") => add(
                    Provider::Claude,
                    frontmatter::parse(&text).and_then(|f| f.get("model").map(Value::display)),
                ),
                Some("toml") => add(
                    Provider::Codex,
                    toml::from_str::<toml::Table>(&text)
                        .ok()
                        .and_then(|t| string_at(&t, "model")),
                ),
                _ => {}
            }
        }
    }

    // Perfiles y política.
    let mut layers: Vec<Layer> = profile::list(paths)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|summary| profile::load(paths, &summary.id).ok())
        .collect();
    if let Ok(Some(policy)) = profile::load_policy(paths) {
        layers.push(policy);
    }
    for layer in &layers {
        let choices = layer
            .orchestrator
            .iter()
            .chain(layer.agents.iter().flat_map(|a| a.models.iter()));
        for (provider, choice) in choices {
            add(*provider, choice.model.clone());
        }
    }

    let mut out = BTreeMap::new();
    for provider in Provider::ALL {
        let mut list: Vec<String> = found
            .remove(&provider)
            .unwrap_or_default()
            .into_iter()
            .collect();
        if provider == Provider::Claude {
            for alias in CLAUDE_ALIASES {
                if !list.iter().any(|m| m == alias) {
                    list.push(alias.to_string());
                }
            }
        }
        out.insert(provider, list);
    }
    out
}

fn string_at(table: &toml::Table, key: &str) -> Option<String> {
    table.get(key).and_then(|v| v.as_str()).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_description_wins_over_a_stale_layer_copy() {
        let dir = tempfile::tempdir().unwrap();
        // Descripción en dos líneas (escalar YAML con continuación), como la del equipo.
        let file = write(
            dir.path(),
            "security.md",
            "---\nname: security\ndescription: Revisor de seguridad manual. Carga\n  skills concretas tras autorización.\n---\nCuerpo\n",
        );
        let mut agent = Agent {
            name: "security".into(),
            description: "Revisor de seguridad manual. Carga".into(),
            ..Agent::default()
        };
        assert_eq!(native_description(&agent), None);
        agent.files.insert(Provider::Claude, file);
        assert_eq!(
            native_description(&agent).as_deref(),
            Some("Revisor de seguridad manual. Carga skills concretas tras autorización.")
        );
    }

    fn write(dir: &Path, name: &str, text: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    #[test]
    fn converts_native_files_without_losing_fields() {
        let dir = tempfile::tempdir().unwrap();
        let claude = write(
            dir.path(),
            "tester.md",
            "---\nname: tester\ndescription: Prueba flujos,\n  en el navegador.\nmodel: inherit\ntools: Read, Bash\nskills:\n- playwright\n---\n\n# Instrucciones\nHaz pruebas.\n",
        );
        let codex = write(
            dir.path(),
            "tester.toml",
            "name = \"tester\"\ndescription = \"Prueba flujos, en el navegador.\"\nmodel = \"gpt-x\"\nmodel_reasoning_effort = \"high\"\nsandbox_mode = \"read-only\"\ndeveloper_instructions = \"Otras instrucciones.\"\n",
        );
        let agent = Agent {
            name: "tester".into(),
            description: "Prueba flujos,".into(),
            files: BTreeMap::from([(Provider::Claude, claude), (Provider::Codex, codex)]),
            ..Agent::default()
        };
        let result = convert(&agent).unwrap();
        let out = result.agent;
        assert!(out.files.is_empty());
        assert_eq!(out.description, "Prueba flujos, en el navegador.");
        assert_eq!(out.instructions, "# Instrucciones\nHaz pruebas.");
        assert_eq!(
            out.models[&Provider::Claude].model.as_deref(),
            Some("inherit")
        );
        assert_eq!(out.models[&Provider::Codex].model.as_deref(), Some("gpt-x"));
        assert_eq!(out.models[&Provider::Codex].effort, Some(Effort::High));
        let claude_extra = &out.extra[&Provider::Claude];
        assert_eq!(claude_extra["tools"].as_str(), Some("Read, Bash"));
        assert_eq!(claude_extra["skills"].as_array().unwrap().len(), 1);
        let codex_extra = &out.extra[&Provider::Codex];
        assert_eq!(codex_extra["sandbox_mode"].as_str(), Some("read-only"));
        assert_eq!(
            codex_extra["developer_instructions"].as_str(),
            Some("Otras instrucciones.")
        );
        // La descripción coincide una vez leída entera: no se duplica en Codex.
        assert!(!codex_extra.contains_key("description"));
        assert_eq!(result.notes.len(), 1);
    }

    #[test]
    fn rendered_files_keep_the_native_content() {
        let dir = tempfile::tempdir().unwrap();
        let codex = write(
            dir.path(),
            "a.toml",
            "name = \"a\"\ndescription = \"d\"\nmodel_reasoning_effort = \"minimal\"\ndeveloper_instructions = \"Hola\"\n",
        );
        let agent = Agent {
            name: "a".into(),
            files: BTreeMap::from([(Provider::Codex, codex)]),
            ..Agent::default()
        };
        let out = convert(&agent).unwrap().agent;
        assert_eq!(out.instructions, "Hola");
        // Un nivel desconocido se conserva literal en el archivo generado.
        let text =
            crate::render::codex_agent_toml(&out, None, None, out.extra.get(&Provider::Codex));
        assert!(
            text.contains("model_reasoning_effort = \"minimal\""),
            "{text}"
        );
    }

    #[test]
    fn nested_frontmatter_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let claude = write(
            dir.path(),
            "n.md",
            "---\nname: n\ndescription: d\nhooks:\n  PreToolUse: x\n---\ncuerpo\n",
        );
        let agent = Agent {
            name: "n".into(),
            files: BTreeMap::from([(Provider::Claude, claude)]),
            ..Agent::default()
        };
        let err = convert(&agent).unwrap_err();
        assert!(err.to_string().contains("hooks"), "{err}");
    }

    #[test]
    fn suggests_models_from_native_config_and_aliases() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        std::fs::create_dir_all(paths.codex_dir.join("agents")).unwrap();
        std::fs::write(
            paths.codex_dir.join("config.toml"),
            "model = \"gpt-main\"\n",
        )
        .unwrap();
        std::fs::write(
            paths.codex_dir.join("agents/x.toml"),
            "name = \"x\"\nmodel = \"gpt-sub\"\n",
        )
        .unwrap();
        let models = suggested_models(&paths);
        assert_eq!(models[&Provider::Codex], vec!["gpt-main", "gpt-sub"]);
        assert_eq!(models[&Provider::Claude], CLAUDE_ALIASES.to_vec());
    }

    #[test]
    fn agent_without_native_files_keeps_its_fields() {
        let agent = Agent {
            name: "a".into(),
            description: "d".into(),
            instructions: "i".into(),
            ..Agent::default()
        };
        let result = convert(&agent).unwrap();
        assert_eq!(result.agent, agent);
        assert!(result.notes.is_empty());
    }

    #[test]
    fn unknown_effort_and_scalar_fields_are_kept_literally() {
        let dir = tempfile::tempdir().unwrap();
        let claude = write(
            dir.path(),
            "x.md",
            "---\nname: x\neffort: ultra\nbackground: true\nmaxTurns: 5\n---\nHaz X.\n",
        );
        let codex = write(
            dir.path(),
            "x.toml",
            "name = \"x\"\ndescription = \"Otra\"\ndeveloper_instructions = \"Haz X.\"\nmodel = 5\nmodel_reasoning_effort = \"low\"\n",
        );
        let agent = Agent {
            name: "x".into(),
            description: "Base".into(),
            files: BTreeMap::from([(Provider::Claude, claude), (Provider::Codex, codex)]),
            ..Agent::default()
        };
        let result = convert(&agent).unwrap();
        let out = &result.agent;
        // Sin descripción en Claude Code se conserva la de la capa.
        assert_eq!(out.description, "Base");
        let claude_extra = &out.extra[&Provider::Claude];
        assert_eq!(claude_extra["effort"].as_str(), Some("ultra"));
        assert_eq!(claude_extra["background"].as_bool(), Some(true));
        assert_eq!(claude_extra["maxTurns"].as_integer(), Some(5));
        assert!(!out.models.contains_key(&Provider::Claude));
        // Un valor que no es texto se lee como su representación TOML.
        assert_eq!(out.models[&Provider::Codex].model.as_deref(), Some("5"));
        assert_eq!(out.models[&Provider::Codex].effort, Some(Effort::Low));
        assert_eq!(
            out.extra[&Provider::Codex]["description"].as_str(),
            Some("Otra")
        );
        assert_eq!(result.notes.len(), 1, "{:?}", result.notes);
        assert!(result.notes[0].contains("descripción distinta"));
    }

    #[test]
    fn stale_models_and_extras_are_dropped_when_files_say_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let claude = write(
            dir.path(),
            "y.md",
            "---\nname: y\ndescription: D\nmodel: \"\"\n---\nCuerpo\n",
        );
        let codex = write(
            dir.path(),
            "y.toml",
            "name = \"y\"\ndescription = \"D\"\ndeveloper_instructions = \"Cuerpo\"\n",
        );
        let mut extra = toml::Table::new();
        extra.insert("tools".into(), toml::Value::String("Read".into()));
        let agent = Agent {
            name: "y".into(),
            description: "D".into(),
            models: BTreeMap::from([(
                Provider::Codex,
                ModelChoice {
                    model: Some("viejo".into()),
                    effort: None,
                },
            )]),
            extra: BTreeMap::from([(Provider::Claude, extra.clone()), (Provider::Codex, extra)]),
            files: BTreeMap::from([(Provider::Claude, claude), (Provider::Codex, codex)]),
            ..Agent::default()
        };
        let out = convert(&agent).unwrap().agent;
        assert!(out.models.is_empty(), "{:?}", out.models);
        assert!(out.extra.is_empty(), "{:?}", out.extra);
        assert_eq!(out.instructions, "Cuerpo");
    }

    #[test]
    fn unreadable_or_invalid_native_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let plain = write(dir.path(), "p.md", "Sin frontmatter\n");
        let agent = |provider: Provider, file: std::path::PathBuf| Agent {
            name: "p".into(),
            files: BTreeMap::from([(provider, file)]),
            ..Agent::default()
        };
        let err = convert(&agent(Provider::Claude, plain)).unwrap_err();
        assert!(err.to_string().contains("frontmatter"), "{err}");
        let err = convert(&agent(Provider::Claude, dir.path().join("no.md"))).unwrap_err();
        assert!(err.to_string().contains("no.md"), "{err}");
        let broken = write(dir.path(), "b.toml", "= roto");
        assert!(convert(&agent(Provider::Codex, broken)).is_err());
        // Para la descripción, un archivo ilegible no aporta nada.
        assert_eq!(
            native_description(&agent(Provider::Claude, dir.path().join("no.md"))),
            None
        );
    }

    #[test]
    fn native_description_falls_back_to_codex() {
        let dir = tempfile::tempdir().unwrap();
        let codex = write(
            dir.path(),
            "c.toml",
            "name = \"c\"\ndescription = \"Desde Codex\"\n",
        );
        let mut agents = vec![Agent {
            name: "c".into(),
            description: "vieja".into(),
            files: BTreeMap::from([(Provider::Codex, codex)]),
            ..Agent::default()
        }];
        use_native_descriptions(&mut agents);
        assert_eq!(agents[0].description, "Desde Codex");
    }

    #[test]
    fn suggests_models_from_every_source() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        crate::migrate::ensure(&paths).unwrap();
        let put = |path: std::path::PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        put(
            paths.claude_dir.join("settings.json"),
            "{\"model\": \"claude-main\"}",
        );
        put(
            paths.codex_dir.join("config.toml"),
            "model = \"gpt-main\"\n[profiles.rapido]\nmodel = \"gpt-rapido\"\n[profiles.sin]\n",
        );
        put(
            paths.codex_dir.join("agents/raro.toml"),
            "model = \"gpt-sub\"\nprofiles = \"no es una tabla\"\n",
        );
        put(
            paths.claude_dir.join("agents/a.md"),
            "---\nname: a\nmodel: claude-sub\n---\n",
        );
        put(
            paths.claude_dir.join("agents/b.md"),
            "---\nname: b\nmodel: sonnet\n---\n",
        );
        put(
            paths.claude_dir.join("agents/notas.txt"),
            "model: no-cuenta",
        );
        std::fs::create_dir_all(paths.claude_dir.join("agents/carpeta")).unwrap();
        put(
            paths.library_dir().join("agents/codex/b.toml"),
            "model = \"gpt-biblioteca\"\n",
        );
        put(
            paths.catalog_dir().join("agents/qa/agent.toml"),
            "description = \"Revisa.\"\ninstructions = \"Revisa.\"\n",
        );
        let id = profile::create(&paths, "Personal", None).unwrap();
        profile::save_text(
            &paths,
            &id,
            "schema = 2\n[meta]\nname = \"Personal\"\n[orchestrator.models.claude]\nmodel = \"claude-perfil\"\n[agents.qa.models.codex]\nmodel = \"gpt-qa\"\n",
        )
        .unwrap();
        crate::corporate::create(&paths, "Acme").unwrap();
        profile::save_policy_text(
            &paths,
            "schema = 2\n[meta]\nname = \"Acme\"\n[orchestrator.models.codex]\nmodel = \"  \"\n[orchestrator.models.claude]\nmodel = \"claude-acme\"\n",
        )
        .unwrap();

        let models = suggested_models(&paths);
        assert_eq!(
            models[&Provider::Codex],
            vec![
                "gpt-biblioteca",
                "gpt-main",
                "gpt-qa",
                "gpt-rapido",
                "gpt-sub"
            ]
        );
        let claude = &models[&Provider::Claude];
        // «sonnet» ya aparece: el alias no se repite.
        assert_eq!(
            claude[..5],
            [
                "claude-acme",
                "claude-main",
                "claude-perfil",
                "claude-sub",
                "sonnet"
            ]
        );
        assert!(!claude.iter().any(|m| m == "no-cuenta"));
        assert_eq!(claude[5..], ["inherit", "opus", "haiku"]);
    }

    #[test]
    fn plugin_agents_become_agents_with_every_field() {
        let (agent, dropped) = from_claude_text(
            "---\nname: reviewer\ndescription: Revisa\nmodel: sonnet\neffort: rarisimo\ntools: Read\nhooks:\n  a: 1\n---\nInstrucciones.\n",
            &["hooks", "permissionMode"],
        )
        .unwrap();
        assert_eq!(dropped, ["hooks"]);
        assert_eq!(
            agent.extra[&Provider::Claude]["tools"].as_str(),
            Some("Read")
        );
        assert_eq!(agent.name, "reviewer");
        assert_eq!(
            agent.models[&Provider::Claude].model.as_deref(),
            Some("sonnet")
        );
        assert_eq!(agent.instructions, "Instrucciones.");
        assert_eq!(
            agent.extra[&Provider::Claude]["effort"].as_str(),
            Some("rarisimo")
        );
        for (text, reason) in [
            ("hola", "frontmatter"),
            ("---\nname: Mal\ndescription: x\n---\n", "kebab-case"),
            ("---\nname: ok\ndescription:\n---\n", "description"),
            (
                "---\nname: ok\ndescription: x\nhooks:\n  a: 1\n---\n",
                "hooks",
            ),
        ] {
            let err = from_claude_text(text, &[]).unwrap_err();
            assert!(err.contains(reason), "{err}");
        }
    }
}
