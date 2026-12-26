//! Validación de la configuración efectiva contra el sistema real.
//!
//! El esquema de cada capa ya se valida al leerla (`layer`). Aquí se comprueba lo que
//! depende del equipo: providers detectados, carpetas de skills y requisitos de la
//! delegación entre providers.

use crate::i18n::pick;
use crate::tr;
use serde::Serialize;

use crate::compose::PieceKind;
use crate::detect::Detection;
use crate::inventory::Inventory;
use crate::layer::{Provider, Skill};
use crate::merge::Effective;
use crate::paths::Paths;

/// Gravedad de un hallazgo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Impide aplicar.
    Error,
    /// Informa de una limitación; no impide aplicar.
    Warning,
    /// Dato útil, sin consecuencias.
    Info,
}

/// Qué clase de problema es, para ofrecer la acción que lo resuelve
/// (`docs/spec/24-resolucion-de-problemas.md`, 4.4 a 4.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Cause {
    /// Se corrige cambiando el perfil o una pieza.
    Invalid,
    /// Un cliente no está instalado.
    ClientMissing {
        /// Cuál; ausente, ninguno de los dos.
        client: Option<Provider>,
    },
    /// Falta el plugin de Codex en Claude Code.
    PluginMissing,
    /// La skill espera una decisión en cuarentena.
    Quarantined,
    /// La skill no está en la biblioteca o falta su carpeta.
    SkillMissing,
    /// La composición nombra una pieza que no está en el catálogo.
    PieceMissing {
        /// Tipo de pieza.
        piece: PieceKind,
        /// Nombre.
        name: String,
        /// Si la nombra la política.
        corporate: bool,
    },
    /// No existe el archivo de instrucciones.
    FileMissing,
    /// Falta una variable de entorno.
    MissingEnv,
    /// Falta un programa.
    MissingCommand,
}

/// Orden con la que se añade a Claude Code el plugin que necesita `delegation.claude_to_codex`.
pub const CODEX_PLUGIN_COMMAND: &str = "/plugin marketplace add openai/codex-plugin-cc";

/// Resultado de una comprobación.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// Gravedad.
    pub level: Level,
    /// Provider afectado, si aplica a uno concreto.
    pub provider: Option<Provider>,
    /// Elemento afectado, por ejemplo `skills.pytest-skill`.
    pub subject: String,
    /// Explicación.
    pub message: String,
    /// Clase de problema.
    pub cause: Cause,
}

/// Valida la configuración efectiva contra el sistema.
pub fn validate_system(
    effective: &Effective,
    providers: &[Provider],
    paths: &Paths,
    detections: &[Detection],
    inventories: &[Inventory],
    quarantined: &[String],
) -> Vec<Finding> {
    let mut findings = Vec::new();

    if providers.is_empty() {
        findings.push(Finding {
            level: Level::Warning,
            provider: None,
            subject: "providers".into(),
            message: pick(
                "no hay providers de destino: declara `providers` o instala Claude Code o Codex",
                "there are no target providers: declare `providers` or install Claude Code or \
                 Codex",
            )
            .into(),
            cause: Cause::ClientMissing { client: None },
        });
    }
    for &provider in providers {
        let detected = detections
            .iter()
            .any(|d| d.provider == provider && d.detected());
        if !detected {
            findings.push(Finding {
                level: Level::Warning,
                provider: Some(provider),
                subject: "providers".into(),
                message: tr!(
                    "{} no está instalado (sin binario ni carpeta de configuración)",
                    "{} is not installed (no binary or configuration folder)",
                    provider.id()
                ),
                cause: Cause::ClientMissing {
                    client: Some(provider),
                },
            });
        }
    }

    for skill in &effective.skills {
        if quarantined.contains(&skill.value.name)
            && skill.value.path.as_ref().is_none_or(|p| !p.is_dir())
        {
            findings.push(Finding {
                level: Level::Error,
                provider: None,
                subject: format!("skills.{}", skill.value.name),
                message: pick(
                    "está en cuarentena; revísala y apruébala en la biblioteca",
                    "it is in quarantine; review it and approve it in the library",
                )
                .into(),
                cause: Cause::Quarantined,
            });
            continue;
        }
        if let Some((cause, message)) = check_skill(&skill.value) {
            findings.push(Finding {
                level: Level::Error,
                provider: None,
                subject: format!("skills.{}", skill.value.name),
                message,
                cause,
            });
        }
    }

    if effective.claude_to_codex.as_ref().is_some_and(|c| c.value) {
        check_cross_delegation(detections, inventories, &mut findings);
    }

    for inventory in inventories {
        if let Some(managed) = &inventory.managed_config {
            findings.push(Finding {
                level: Level::Info,
                provider: Some(inventory.provider),
                subject: "managed".into(),
                message: tr!("existe configuración gestionada del sistema en {}; prevalece sobre la de usuario", "there is system-managed configuration in {}; it takes precedence over the \
                 user's",
                    managed.display()
                ),
                cause: Cause::Invalid,
            });
        }
    }
    let _ = paths;
    findings
}

/// Comprueba que la carpeta de la skill exista y que su `SKILL.md` sea coherente.
fn check_skill(skill: &Skill) -> Option<(Cause, String)> {
    let Some(path) = &skill.path else {
        return Some((
            Cause::SkillMissing,
            pick(
                "no está en la biblioteca; impórtala desde «Biblioteca»",
                "it is not in the library; import it from “Library”",
            )
            .into(),
        ));
    };
    if !path.is_dir() {
        return Some((
            Cause::SkillMissing,
            tr!(
                "no se encuentra {}; impórtala de nuevo en la biblioteca",
                "{} was not found; import it into the library again",
                path.display()
            ),
        ));
    }
    let manifest = path.join("SKILL.md");
    let Ok(text) = std::fs::read_to_string(&manifest) else {
        return Some((
            Cause::SkillMissing,
            tr!("falta {}", "{} is missing", manifest.display()),
        ));
    };
    let front = frontmatter(&text);
    match front
        .iter()
        .find(|(k, _)| k == "name")
        .map(|(_, v)| v.as_str())
    {
        Some(name) if name == skill.name => {}
        Some(name) => {
            return Some((
                Cause::Invalid,
                tr!(
                    "SKILL.md declara name = {name}, distinto de {}",
                    "SKILL.md declares name = {name}, different from {}",
                    skill.name
                ),
            ));
        }
        None => {
            return Some((
                Cause::Invalid,
                pick(
                    "SKILL.md no declara `name` en su frontmatter",
                    "SKILL.md does not declare `name` in its frontmatter",
                )
                .into(),
            ));
        }
    }
    if !front
        .iter()
        .any(|(k, v)| k == "description" && !v.is_empty())
    {
        return Some((
            Cause::Invalid,
            pick(
                "SKILL.md no declara `description` (Codex la exige)",
                "SKILL.md does not declare `description` (Codex requires it)",
            )
            .into(),
        ));
    }
    None
}

/// Pares `clave: valor` de primer nivel del frontmatter, como texto.
///
/// Basta para leer `name` y `description`, incluidas las descripciones en varias
/// líneas. Las estructuras anidadas se omiten; ver [`crate::frontmatter`].
pub fn frontmatter(text: &str) -> Vec<(String, String)> {
    crate::frontmatter::parse(text)
        .map(|front| {
            front
                .entries
                .into_iter()
                .filter(|(_, v)| *v != crate::frontmatter::Value::Nested)
                .map(|(k, v)| (k, v.display()))
                .collect()
        })
        .unwrap_or_default()
}

/// Requisitos de `delegation.claude_to_codex`: CLI de Codex y plugin oficial en Claude.
fn check_cross_delegation(
    detections: &[Detection],
    inventories: &[Inventory],
    findings: &mut Vec<Finding>,
) {
    let codex_cli = detections
        .iter()
        .any(|d| d.provider == Provider::Codex && d.binary.is_some());
    if !codex_cli {
        findings.push(Finding {
            level: Level::Error,
            provider: Some(Provider::Claude),
            subject: "delegation.claude_to_codex".into(),
            message: pick(
                "requiere la CLI `codex` en el PATH",
                "requires the `codex` CLI in the PATH",
            )
            .into(),
            cause: Cause::ClientMissing {
                client: Some(Provider::Codex),
            },
        });
    }
    let plugin = inventories
        .iter()
        .filter(|i| i.provider == Provider::Claude)
        .flat_map(|i| i.plugins.iter())
        .any(|p| p.starts_with("codex@"));
    if !plugin {
        findings.push(Finding {
            level: Level::Error,
            provider: Some(Provider::Claude),
            subject: "delegation.claude_to_codex".into(),
            message: pick("requiere el plugin oficial `codex-plugin-cc` en Claude Code (`/plugin marketplace add openai/codex-plugin-cc`)", "requires the official `codex-plugin-cc` plugin in Claude Code (`/plugin \
             marketplace add openai/codex-plugin-cc`)").into(),
            cause: Cause::PluginMissing,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_reads_simple_pairs() {
        let pairs = frontmatter(
            "---\nname: \"demo\"\ndescription: Hace cosas\nmetadata:\n  nested: x\n---\nCuerpo",
        );
        assert!(pairs.contains(&("name".into(), "demo".into())));
        assert!(pairs.contains(&("description".into(), "Hace cosas".into())));
        assert!(!pairs.iter().any(|(k, _)| k == "nested"));
    }

    #[test]
    fn skill_checks_name_and_description() {
        let dir = tempfile::tempdir().unwrap();
        let skill_dir = dir.path().join("demo");
        std::fs::create_dir_all(&skill_dir).unwrap();
        let skill = Skill {
            name: "demo".into(),
            path: Some(skill_dir.clone()),
            providers: Vec::new(),
            exclusive: false,
        };
        assert!(check_skill(&skill).unwrap().1.contains("falta"));
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: otro\ndescription: x\n---\n",
        )
        .unwrap();
        assert!(check_skill(&skill).unwrap().1.contains("distinto"));
        std::fs::write(skill_dir.join("SKILL.md"), "---\nname: demo\n---\n").unwrap();
        assert!(check_skill(&skill).unwrap().1.contains("description"));
        std::fs::write(
            skill_dir.join("SKILL.md"),
            "---\nname: demo\ndescription: x\n---\n",
        )
        .unwrap();
        assert!(check_skill(&skill).is_none());
    }

    fn inventory(provider: Provider, plugins: &[&str], managed: Option<&str>) -> Inventory {
        Inventory {
            provider,
            model: None,
            delegation_enabled: None,
            agents: Vec::new(),
            skills: Vec::new(),
            mcp: Vec::new(),
            hooks: Vec::new(),
            plugins: plugins.iter().map(|p| p.to_string()).collect(),
            managed_config: managed.map(std::path::PathBuf::from),
            problems: Vec::new(),
        }
    }

    fn detection(provider: Provider, binary: bool) -> Detection {
        Detection {
            provider,
            binary: binary.then(|| std::path::PathBuf::from("/usr/bin/x")),
            version: None,
            config_dir: std::path::PathBuf::from("/nada"),
            config_dir_exists: false,
        }
    }

    #[test]
    fn system_checks_providers_skills_cross_delegation_and_managed_config() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let layer = crate::layer::parse(
            "schema = 1\n[delegation]\nclaude_to_codex = true\n[[skills]]\nname = \"suelta\"\n[[skills]]\nname = \"retenida\"\n",
            std::path::Path::new("p"),
        )
        .unwrap();
        let eff = crate::merge::merge(None, Some(&layer));

        // Sin providers: aviso general.
        let found = validate_system(&eff, &[], &paths, &[], &[], &[]);
        assert!(
            found
                .iter()
                .any(|f| f.subject == "providers" && f.provider.is_none())
        );

        let detections = [
            detection(Provider::Claude, true),
            detection(Provider::Codex, false),
        ];
        let inventories = [inventory(
            Provider::Claude,
            &["otro@x"],
            Some("/etc/claude/managed.json"),
        )];
        let found = validate_system(
            &eff,
            &Provider::ALL,
            &paths,
            &detections,
            &inventories,
            &["retenida".to_string()],
        );
        let has = |subject: &str, text: &str| {
            found
                .iter()
                .any(|f| f.subject == subject && f.message.contains(text))
        };
        assert!(has("providers", "codex no está instalado"));
        assert!(has("skills.suelta", "no está en la biblioteca"));
        assert!(has("skills.retenida", "cuarentena"));
        assert!(has("delegation.claude_to_codex", "CLI `codex`"));
        assert!(has("delegation.claude_to_codex", "codex-plugin-cc"));
        assert!(has("managed", "/etc/claude/managed.json"));

        // Con la CLI y el plugin, la delegación en Codex no tiene errores.
        let detections = [detection(Provider::Codex, true)];
        let inventories = [inventory(Provider::Claude, &["codex@openai"], None)];
        let found = validate_system(
            &eff,
            &[Provider::Codex],
            &paths,
            &detections,
            &inventories,
            &[],
        );
        assert!(
            !found
                .iter()
                .any(|f| f.subject == "delegation.claude_to_codex")
        );
    }

    #[test]
    fn skill_manifest_without_name_or_missing_folder() {
        let dir = tempfile::tempdir().unwrap();
        let skill = |path: std::path::PathBuf| Skill {
            name: "demo".into(),
            path: Some(path),
            providers: Vec::new(),
            exclusive: false,
        };
        let (cause, missing) = check_skill(&skill(dir.path().join("no"))).unwrap();
        assert_eq!(cause, Cause::SkillMissing);
        assert!(missing.contains("no se encuentra"), "{missing}");
        std::fs::write(dir.path().join("SKILL.md"), "---\ndescription: x\n---\n").unwrap();
        let (cause, no_name) = check_skill(&skill(dir.path().to_path_buf())).unwrap();
        assert_eq!(cause, Cause::Invalid);
        assert!(no_name.contains("no declara `name`"), "{no_name}");
        assert!(frontmatter("sin frontmatter").is_empty());
    }
}
