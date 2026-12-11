//! Inventario de lo instalado en cada provider, con su propietario.
//!
//! Es tolerante: si un archivo no se puede interpretar, se anota el problema y se sigue
//! con el resto, porque el inventario sirve precisamente para diagnosticar.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::layer::Provider;
use crate::native::{json_get, load_json, load_toml, toml_get};
use crate::paths::Paths;
use crate::state::{State, TargetKind, target_id};
use crate::validate::frontmatter;

/// Quién gestiona un elemento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Owner {
    /// Lo instaló Reins y figura en `state.json`.
    Reins,
    /// Existe pero no lo gestiona Reins.
    External,
}

/// Elemento instalado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    /// Nombre.
    pub name: String,
    /// Archivo donde está definido.
    pub path: PathBuf,
    /// Propietario.
    pub owner: Owner,
}

/// Inventario de un provider.
#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
    /// Provider.
    pub provider: Provider,
    /// Modelo principal configurado.
    pub model: Option<String>,
    /// Si la delegación está activada (solo Codex la expone).
    pub delegation_enabled: Option<bool>,
    /// Subagentes.
    pub agents: Vec<Item>,
    /// Skills.
    pub skills: Vec<Item>,
    /// Servidores MCP.
    pub mcp: Vec<Item>,
    /// Eventos con hooks configurados.
    pub hooks: Vec<String>,
    /// Plugins instalados (`nombre@marketplace`).
    pub plugins: Vec<String>,
    /// Archivo de configuración gestionada del sistema, si existe.
    pub managed_config: Option<PathBuf>,
    /// Problemas encontrados al leer.
    pub problems: Vec<String>,
}

impl Inventory {
    /// Inventario vacío de un provider.
    fn new(provider: Provider) -> Self {
        Inventory {
            provider,
            model: None,
            delegation_enabled: None,
            agents: Vec::new(),
            skills: Vec::new(),
            mcp: Vec::new(),
            hooks: Vec::new(),
            plugins: Vec::new(),
            managed_config: None,
            problems: Vec::new(),
        }
    }
}

/// Lee el inventario de todos los providers.
pub fn inventory(paths: &Paths, state: &State) -> Vec<Inventory> {
    vec![claude(paths, state), codex(paths, state)]
}

/// Inventario de Claude Code.
fn claude(paths: &Paths, state: &State) -> Inventory {
    let mut inv = Inventory::new(Provider::Claude);
    let settings = paths.claude_dir.join("settings.json");
    match load_json(&settings) {
        Ok(Some(doc)) => {
            inv.model = doc
                .get("model")
                .and_then(|m| m.as_str())
                .map(str::to_string);
            if let Some(hooks) = doc.get("hooks").and_then(|h| h.as_object()) {
                inv.hooks = hooks.keys().cloned().collect();
            }
        }
        Ok(None) => {}
        Err(err) => inv.problems.push(err.to_string()),
    }
    inv.agents = files_in(&paths.claude_dir.join("agents"), "md", state, |text| {
        frontmatter(text)
            .into_iter()
            .find(|(k, _)| k == "name")
            .map(|(_, v)| v)
    });
    inv.skills = skills_in(&paths.claude_dir.join("skills"), state);
    match load_json(&paths.claude_json) {
        Ok(Some(doc)) => {
            let key = vec!["mcpServers".to_string()];
            if let Some(servers) = json_get(&doc, &key).and_then(|s| s.as_object()) {
                inv.mcp = servers
                    .keys()
                    .map(|name| {
                        entry_item(
                            name,
                            &paths.claude_json,
                            "mcpServers",
                            TargetKind::JsonEntry,
                            state,
                        )
                    })
                    .collect();
            }
        }
        Ok(None) => {}
        Err(err) => inv.problems.push(err.to_string()),
    }
    match load_json(&paths.claude_dir.join("plugins/installed_plugins.json")) {
        Ok(Some(doc)) => {
            let plugins = doc
                .get("plugins")
                .and_then(|p| p.as_object())
                .or(doc.as_object());
            if let Some(plugins) = plugins {
                inv.plugins = plugins
                    .keys()
                    .filter(|k| k.as_str() != "version")
                    .cloned()
                    .collect();
            }
        }
        Ok(None) => {}
        Err(err) => inv.problems.push(err.to_string()),
    }
    inv.managed_config = existing(&claude_managed_path());
    inv
}

/// Inventario de Codex.
fn codex(paths: &Paths, state: &State) -> Inventory {
    let mut inv = Inventory::new(Provider::Codex);
    let config = paths.codex_dir.join("config.toml");
    match load_toml(&config) {
        Ok(Some(doc)) => {
            inv.model =
                toml_get(&doc, &["model".to_string()]).and_then(|v| v.as_str().map(str::to_string));
            inv.delegation_enabled = toml_get(&doc, &["agents".to_string(), "enabled".to_string()])
                .and_then(|v| v.as_bool());
            if let Some(servers) =
                toml_get(&doc, &["mcp_servers".to_string()]).and_then(|v| v.as_object().cloned())
            {
                inv.mcp = servers
                    .keys()
                    .map(|name| {
                        entry_item(name, &config, "mcp_servers", TargetKind::TomlEntry, state)
                    })
                    .collect();
            }
        }
        Ok(None) => {}
        Err(err) => inv.problems.push(err.to_string()),
    }
    inv.agents = files_in(&paths.codex_dir.join("agents"), "toml", state, |text| {
        toml::from_str::<toml::Table>(text)
            .ok()
            .and_then(|t| t.get("name").and_then(|n| n.as_str()).map(str::to_string))
    });
    inv.skills = skills_in(&paths.agents_skills_dir, state);
    match load_json(&paths.codex_dir.join("hooks.json")) {
        Ok(Some(doc)) => {
            if let Some(hooks) = doc.get("hooks").and_then(|h| h.as_object()) {
                inv.hooks = hooks.keys().cloned().collect();
            }
        }
        Ok(None) => {}
        Err(err) => inv.problems.push(err.to_string()),
    }
    inv.managed_config = existing(&codex_requirements_path());
    inv
}

/// Archivos con una extensión en una carpeta; el nombre se toma del contenido si es posible.
fn files_in(
    dir: &Path,
    extension: &str,
    state: &State,
    name_of: impl Fn(&str) -> Option<String>,
) -> Vec<Item> {
    let mut items: Vec<Item> = read_dir_sorted(dir)
        .into_iter()
        .filter(|path| path.extension().and_then(|e| e.to_str()) == Some(extension))
        .map(|path| {
            let fallback = path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let name = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| name_of(&t))
                .unwrap_or(fallback);
            let owner = owner(state.owns(&target_id(TargetKind::File, &path, &[])));
            Item { name, path, owner }
        })
        .collect();
    items.sort_by(|a, b| a.name.cmp(&b.name));
    items
}

/// Entradas de una carpeta de skills (carpetas o enlaces).
fn skills_in(dir: &Path, state: &State) -> Vec<Item> {
    read_dir_sorted(dir)
        .into_iter()
        .filter(|path| {
            !path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .map(|path| {
            let name = path
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let owner = owner(state.owns(&target_id(TargetKind::Symlink, &path, &[])));
            Item { name, path, owner }
        })
        .collect()
}

/// Elemento definido como entrada dentro de un archivo compartido.
fn entry_item(name: &str, file: &Path, table: &str, kind: TargetKind, state: &State) -> Item {
    let id = target_id(kind, file, &[table.to_string(), name.to_string()]);
    Item {
        name: name.to_string(),
        path: file.to_path_buf(),
        owner: owner(state.owns(&id)),
    }
}

fn owner(owned: bool) -> Owner {
    if owned { Owner::Reins } else { Owner::External }
}

fn read_dir_sorted(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| entries.filter_map(|e| e.ok().map(|e| e.path())).collect())
        .unwrap_or_default();
    paths.sort();
    paths
}

fn existing(path: &Path) -> Option<PathBuf> {
    path.exists().then(|| path.to_path_buf())
}

/// Ruta del `managed-settings.json` de Claude Code en este sistema operativo.
///
/// Cada sistema se compila por separado (`#[cfg]`): solo existe la rama del actual.
pub fn claude_managed_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    {
        PathBuf::from("/Library/Application Support/ClaudeCode/managed-settings.json")
    }
    #[cfg(windows)]
    {
        PathBuf::from(r"C:\Program Files\ClaudeCode\managed-settings.json")
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        PathBuf::from("/etc/claude-code/managed-settings.json")
    }
}

/// Ruta del `requirements.toml` de Codex en este sistema operativo.
///
/// Cada sistema se compila por separado (`#[cfg]`): solo existe la rama del actual.
pub fn codex_requirements_path() -> PathBuf {
    #[cfg(windows)]
    {
        let base = std::env::var_os("ProgramData")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join(r"OpenAI\Codex\requirements.toml")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/etc/codex/requirements.toml")
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;
    use crate::state::Entry;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn reads_both_providers_and_marks_what_reins_owns() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        let claude = &paths.claude_dir;
        write(
            &claude.join("settings.json"),
            r#"{"model": "opus", "hooks": {"Stop": []}}"#,
        );
        write(
            &claude.join("agents/a.md"),
            "---\nname: revisor\ndescription: x\n---\n",
        );
        write(&claude.join("agents/sin-nombre.md"), "sin frontmatter\n");
        write(&claude.join("agents/notas.txt"), "no es un subagente\n");
        write(&claude.join("skills/pdf/SKILL.md"), "---\nname: pdf\n---\n");
        write(&claude.join("skills/.oculta/SKILL.md"), "x");
        write(
            &paths.claude_json,
            r#"{"mcpServers": {"docs": {"url": "https://x.example"}}}"#,
        );
        write(
            &claude.join("plugins/installed_plugins.json"),
            r#"{"version": 2, "plugins": {"tool@market": []}}"#,
        );
        let codex = &paths.codex_dir;
        write(
            &codex.join("config.toml"),
            "model = \"gpt-6\"\n[agents]\nenabled = true\n[mcp_servers.docs]\nurl = \"https://x.example\"\n",
        );
        write(&codex.join("agents/r.toml"), "name = \"revisor\"\n");
        write(&codex.join("agents/roto.toml"), "no es toml = = =\n");
        write(&paths.agents_skills_dir.join("pdf/SKILL.md"), "x");
        write(&codex.join("hooks.json"), r#"{"hooks": {"Stop": []}}"#);

        let mut state = State::default();
        // Como la construye `render`: con el separador de la plataforma.
        let owned = claude.join("agents").join("a.md");
        state.entries.insert(
            target_id(TargetKind::File, &owned, &[]),
            Entry {
                provider: Provider::Claude,
                kind: TargetKind::File,
                path: owned.clone(),
                key: Vec::new(),
                hash: String::new(),
                previous: None,
                label: String::new(),
            },
        );
        let all = inventory(&paths, &state);
        let (c, x) = (&all[0], &all[1]);
        assert_eq!(c.provider, Provider::Claude);
        assert_eq!(c.model.as_deref(), Some("opus"));
        assert_eq!(c.hooks, vec!["Stop".to_string()]);
        let agents: Vec<(&str, Owner)> = c
            .agents
            .iter()
            .map(|a| (a.name.as_str(), a.owner))
            .collect();
        assert_eq!(
            agents,
            vec![("revisor", Owner::Reins), ("sin-nombre", Owner::External)]
        );
        assert_eq!(c.skills.len(), 1);
        assert_eq!(c.mcp[0].name, "docs");
        assert_eq!(c.plugins, vec!["tool@market".to_string()]);
        assert!(c.problems.is_empty(), "{:?}", c.problems);

        assert_eq!(x.model.as_deref(), Some("gpt-6"));
        assert_eq!(x.delegation_enabled, Some(true));
        assert_eq!(x.mcp[0].path, codex.join("config.toml"));
        let names: Vec<&str> = x.agents.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, vec!["revisor", "roto"]);
        assert_eq!(x.skills[0].name, "pdf");
        assert_eq!(x.hooks, vec!["Stop".to_string()]);
        assert!(x.problems.is_empty(), "{:?}", x.problems);
    }

    #[test]
    fn broken_files_become_problems_and_plugins_accept_flat_maps() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        write(&paths.claude_dir.join("settings.json"), "{ roto");
        write(&paths.claude_json, "{ roto");
        write(&paths.codex_dir.join("config.toml"), "= roto");
        write(&paths.codex_dir.join("hooks.json"), "{ roto");
        write(
            &paths.claude_dir.join("plugins/installed_plugins.json"),
            "{ roto",
        );
        let all = inventory(&paths, &State::default());
        assert_eq!(all[0].problems.len(), 3, "{:?}", all[0].problems);
        assert_eq!(all[1].problems.len(), 2, "{:?}", all[1].problems);

        // Formato antiguo: los plugins están en la raíz del documento.
        write(
            &paths.claude_dir.join("plugins/installed_plugins.json"),
            r#"{"version": 1, "a@m": {}, "b@m": {}}"#,
        );
        let all = inventory(&paths, &State::default());
        assert_eq!(all[0].plugins, vec!["a@m".to_string(), "b@m".to_string()]);
    }

    #[test]
    fn managed_paths_match_the_platform() {
        let claude = claude_managed_path();
        let codex = codex_requirements_path();
        assert!(claude.ends_with("managed-settings.json"));
        assert!(codex.ends_with("requirements.toml"));
        assert_eq!(existing(Path::new("/no/existe/de/verdad")), None);
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(existing(dir.path()), Some(dir.path().to_path_buf()));
    }

    #[test]
    fn documents_without_the_expected_sections_are_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        write(
            &paths.claude_dir.join("plugins/installed_plugins.json"),
            "[]",
        );
        write(&paths.codex_dir.join("config.toml"), "model = \"gpt-6\"\n");
        write(&paths.codex_dir.join("hooks.json"), "{\"otra\": 1}");
        let all = inventory(&paths, &State::default());
        assert!(all[0].plugins.is_empty());
        assert!(all[1].mcp.is_empty() && all[1].hooks.is_empty());
        assert_eq!(all[1].delegation_enabled, None);
        assert!(all.iter().all(|i| i.problems.is_empty()));
    }
}
