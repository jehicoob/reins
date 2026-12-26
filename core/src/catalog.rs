//! Catálogo de piezas: skills, subagentes, servidores MCP, hooks e instrucciones guardados
//! dentro de `$REINS_HOME` (`docs/spec/19-perfiles-modulares.md`, «Almacenamiento»).
//!
//! Hay un catálogo personal (`catalog/`) y uno por perfil corporativo
//! (`corporate/<id>/catalog/`). Un catálogo solo almacena: lo que se instala lo decide la
//! composición de cada perfil. Ninguna pieza apunta fuera de `$REINS_HOME`.

use crate::tr;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{Error, Result};
use crate::fsutil::{copy_dir, dir_hash, read_optional, write_atomic};
use crate::layer::{Agent, Hook, Mcp, Provider};

/// Marcador que sustituye a la carpeta de un hook en su comando.
pub const DIR_MARK: &str = "{dir}";

/// Sustituye [`DIR_MARK`] por la carpeta `dir` en el comando de un hook.
///
/// En Windows la ruta que sigue al marcador (`{dir}/fmt.sh`) también pasa a barras de
/// Windows, de modo que el comando nombra el script con una sola forma de ruta
/// (`C:\…\hooks\h\fmt.sh`). Al escribirlo en JSON o TOML, el serializador escapa las
/// barras invertidas.
pub fn expand_dir_mark(command: &str, dir: &Path) -> String {
    expand_mark(command, &dir.display().to_string(), cfg!(windows))
}

/// Operación inversa de [`expand_dir_mark`]: la carpeta vuelve a ser [`DIR_MARK`] y, en
/// Windows, la ruta que la sigue vuelve a barras normales (el `hook.toml` guardado es el
/// mismo en todos los sistemas).
pub fn collapse_dir_mark(command: &str, dir: &Path) -> String {
    collapse_mark(command, &dir.display().to_string(), cfg!(windows))
}

/// Núcleo de [`expand_dir_mark`] con el sistema explícito, para probar los dos.
fn expand_mark(command: &str, dir: &str, windows: bool) -> String {
    if !windows {
        return command.replace(DIR_MARK, dir);
    }
    replace_with_tail(command, DIR_MARK, dir, |tail| tail.replace('/', "\\"))
}

/// Núcleo de [`collapse_dir_mark`] con el sistema explícito.
fn collapse_mark(command: &str, dir: &str, windows: bool) -> String {
    if !windows {
        return command.replace(dir, DIR_MARK);
    }
    replace_with_tail(command, dir, DIR_MARK, |tail| tail.replace('\\', "/"))
}

/// Sustituye cada `from` por `to` y transforma con `tail` el resto de esa palabra (hasta un
/// espacio o una comilla).
fn replace_with_tail(command: &str, from: &str, to: &str, tail: impl Fn(&str) -> String) -> String {
    if from.is_empty() {
        return command.to_string();
    }
    let mut out = String::new();
    let mut rest = command;
    while let Some(pos) = rest.find(from) {
        out.push_str(&rest[..pos]);
        out.push_str(to);
        rest = &rest[pos + from.len()..];
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(rest.len());
        out.push_str(&tail(&rest[..end]));
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Un catálogo en disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Catalog {
    /// Carpeta raíz (`catalog/` o `corporate/<id>/catalog/`).
    pub root: PathBuf,
}

/// Resumen de una pieza para listarla.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PieceSummary {
    /// Nombre.
    pub name: String,
    /// Descripción breve, si la tiene.
    pub description: String,
}

/// Contenido de un catálogo, por tipo.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CatalogIndex {
    /// Skills.
    pub skills: Vec<PieceSummary>,
    /// Subagentes.
    pub agents: Vec<PieceSummary>,
    /// Servidores MCP.
    pub mcp: Vec<PieceSummary>,
    /// Hooks.
    pub hooks: Vec<PieceSummary>,
    /// Bloques de instrucciones.
    pub instructions: Vec<PieceSummary>,
}

impl Catalog {
    /// Catálogo en `root`.
    pub fn at(root: PathBuf) -> Self {
        Catalog { root }
    }

    /// Carpeta de una skill.
    pub fn skill_dir(&self, name: &str) -> PathBuf {
        self.root.join("skills").join(name)
    }

    /// Carpeta de un subagente.
    pub fn agent_dir(&self, name: &str) -> PathBuf {
        self.root.join("agents").join(name)
    }

    /// Archivo de un servidor MCP.
    pub fn mcp_file(&self, name: &str) -> PathBuf {
        self.root.join("mcp").join(format!("{name}.toml"))
    }

    /// Carpeta de un hook (su `hook.toml` y sus scripts).
    pub fn hook_dir(&self, name: &str) -> PathBuf {
        self.root.join("hooks").join(name)
    }

    /// Archivo de un bloque de instrucciones.
    pub fn instructions_file(&self, name: &str) -> PathBuf {
        self.root.join("instructions").join(format!("{name}.md"))
    }

    /// Archivo nativo de un subagente para un cliente (exista o no).
    pub fn native_file(&self, name: &str, provider: Provider) -> PathBuf {
        self.agent_dir(name).join(match provider {
            Provider::Claude => "claude.md",
            Provider::Codex => "codex.toml",
        })
    }

    /// `true` si `path` está dentro de este catálogo.
    pub fn contains(&self, path: &Path) -> bool {
        path.starts_with(&self.root)
    }

    /// Lee un subagente: `agent.toml` y, si existen, sus archivos nativos.
    ///
    /// # Errors
    /// Devuelve error si no existe o no es válido.
    pub fn load_agent(&self, name: &str) -> Result<Agent> {
        let file = self.agent_dir(name).join("agent.toml");
        let mut table = read_table(&file)?;
        table.insert("name".into(), toml::Value::String(name.to_string()));
        let mut agent: Agent = table
            .try_into()
            .map_err(|e: toml::de::Error| Error::parse(&file, e.to_string()))?;
        for provider in Provider::ALL {
            let native = self.native_file(name, provider);
            if native.is_file() {
                agent.files.insert(provider, native);
            }
        }
        Ok(agent)
    }

    /// Lee un servidor MCP.
    ///
    /// # Errors
    /// Devuelve error si no existe o no es válido.
    pub fn load_mcp(&self, name: &str) -> Result<Mcp> {
        let file = self.mcp_file(name);
        let mut table = read_table(&file)?;
        table.insert("name".into(), toml::Value::String(name.to_string()));
        table
            .try_into()
            .map_err(|e: toml::de::Error| Error::parse(&file, e.to_string()))
    }

    /// Lee un hook y sustituye [`DIR_MARK`] por su carpeta en el comando.
    ///
    /// # Errors
    /// Devuelve error si no existe o no es válido.
    pub fn load_hook(&self, name: &str) -> Result<Hook> {
        let dir = self.hook_dir(name);
        let file = dir.join("hook.toml");
        let mut table = read_table(&file)?;
        table.insert("name".into(), toml::Value::String(name.to_string()));
        let mut hook: Hook = table
            .try_into()
            .map_err(|e: toml::de::Error| Error::parse(&file, e.to_string()))?;
        hook.command = expand_dir_mark(&hook.command, &dir);
        Ok(hook)
    }

    /// Guarda un subagente: `agent.toml` con lo que define la pieza y, si sus archivos
    /// nativos están fuera de la carpeta, una copia de ellos.
    ///
    /// No guarda lo que pertenece a la composición (skills, MCP, hooks, delegación ni
    /// clientes), que vive en cada perfil.
    ///
    /// # Errors
    /// Devuelve error si no se puede escribir o un archivo nativo no se puede leer.
    pub fn save_agent(&self, agent: &Agent) -> Result<()> {
        let piece = Agent {
            name: String::new(),
            providers: Vec::new(),
            files: Default::default(),
            skills: Vec::new(),
            mcp: Vec::new(),
            hooks: Vec::new(),
            delegates: None,
            ..agent.clone()
        };
        let mut table = toml::Table::try_from(&piece)
            .map_err(|e| Error::parse(Path::new("<agent>"), e.to_string()))?;
        table.remove("name");
        if table
            .get("instructions")
            .and_then(|v| v.as_str())
            .is_some_and(str::is_empty)
        {
            table.remove("instructions");
        }
        write_table(&self.agent_dir(&agent.name).join("agent.toml"), &table)?;
        for (provider, file) in &agent.files {
            let target = self.native_file(&agent.name, *provider);
            if file != &target {
                let text = std::fs::read_to_string(file).map_err(|e| Error::io(file, e))?;
                write_atomic(&target, text.as_bytes())?;
            }
        }
        Ok(())
    }

    /// Guarda un servidor MCP sin lo que pertenece a la composición.
    ///
    /// # Errors
    /// Devuelve error si no se puede escribir.
    pub fn save_mcp(&self, mcp: &Mcp) -> Result<()> {
        let piece = Mcp {
            providers: Vec::new(),
            enabled: None,
            exclusive: false,
            codex_fallback: None,
            ..mcp.clone()
        };
        let mut table = toml::Table::try_from(&piece)
            .map_err(|e| Error::parse(Path::new("<mcp>"), e.to_string()))?;
        table.remove("name");
        write_table(&self.mcp_file(&mcp.name), &table)
    }

    /// Guarda un hook. Si su comando apunta a un script que está fuera de la carpeta del
    /// hook, lo copia dentro y reescribe el comando con [`DIR_MARK`].
    ///
    /// # Errors
    /// Devuelve error si no se puede escribir o copiar el script.
    pub fn save_hook(&self, hook: &Hook, home: &Path) -> Result<()> {
        let dir = self.hook_dir(&hook.name);
        let mut command = collapse_dir_mark(&hook.command, &dir);
        if let Some(script) = crate::browse::script_in_command(&command, home)
            && !script.starts_with(&dir)
            && let Some(file_name) = script.file_name()
        {
            let target = dir.join(file_name);
            std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
            std::fs::copy(&script, &target).map_err(|e| Error::io(&script, e))?;
            let marked = format!("{DIR_MARK}/{}", file_name.to_string_lossy());
            command = replace_path_token(&command, &script, home, &marked);
        }
        let piece = Hook {
            name: String::new(),
            providers: Vec::new(),
            exclusive: false,
            command,
            ..hook.clone()
        };
        let mut table = toml::Table::try_from(&piece)
            .map_err(|e| Error::parse(Path::new("<hook>"), e.to_string()))?;
        table.remove("name");
        write_table(&dir.join("hook.toml"), &table)
    }

    /// Guarda un bloque de instrucciones.
    ///
    /// # Errors
    /// Devuelve error si no se puede escribir.
    pub fn save_instructions(&self, name: &str, text: &str) -> Result<()> {
        write_atomic(&self.instructions_file(name), text.as_bytes())
    }

    /// Copia la carpeta de una skill al catálogo. Si ya existe con el mismo contenido no
    /// hace nada; con otro contenido se niega, para no pisar la de otro perfil.
    ///
    /// # Errors
    /// Se niega ante un contenido distinto o si la copia falla.
    pub fn import_skill(&self, name: &str, source: &Path) -> Result<PathBuf> {
        let target = self.skill_dir(name);
        if target.is_dir() {
            if dir_hash(&target)? == dir_hash(source)? {
                return Ok(target);
            }
            return Err(Error::Refused(tr!(
                "ya hay otra skill «{name}» en el catálogo con un contenido distinto ({})",
                "there is already another skill “{name}” in the catalog with different content \
                 ({})",
                source.display()
            )));
        }
        copy_dir(source, &target)?;
        Ok(target)
    }

    /// Lista las piezas del catálogo.
    pub fn index(&self) -> CatalogIndex {
        let names = |dir: &str, suffix: &str| -> Vec<String> {
            let Ok(entries) = std::fs::read_dir(self.root.join(dir)) else {
                return Vec::new();
            };
            let mut out: Vec<String> = entries
                .filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    if name.starts_with('.') {
                        return None;
                    }
                    if suffix.is_empty() {
                        e.path().is_dir().then_some(name)
                    } else {
                        name.strip_suffix(suffix).map(str::to_string)
                    }
                })
                .collect();
            out.sort();
            out
        };
        let summary = |name: String, description: String| PieceSummary { name, description };
        CatalogIndex {
            skills: names("skills", "")
                .into_iter()
                .map(|n| {
                    let description = std::fs::read_to_string(self.skill_dir(&n).join("SKILL.md"))
                        .ok()
                        .and_then(|t| crate::library::manifest_from_text(&t).ok())
                        .map(|(_, d)| d)
                        .unwrap_or_default();
                    summary(n, description)
                })
                .collect(),
            agents: names("agents", "")
                .into_iter()
                .map(|n| {
                    let description = self
                        .load_agent(&n)
                        .map(|a| crate::subagent::native_description(&a).unwrap_or(a.description))
                        .unwrap_or_default();
                    summary(n, description)
                })
                .collect(),
            mcp: names("mcp", ".toml")
                .into_iter()
                .map(|n| {
                    let description = self
                        .load_mcp(&n)
                        .map(|m| m.url.or(m.command).unwrap_or_default())
                        .unwrap_or_default();
                    summary(n, description)
                })
                .collect(),
            hooks: names("hooks", "")
                .into_iter()
                .map(|n| {
                    let description = self
                        .load_hook(&n)
                        .map(|h| format!("{} · {}", h.event, h.command))
                        .unwrap_or_default();
                    summary(n, description)
                })
                .collect(),
            instructions: names("instructions", ".md")
                .into_iter()
                .map(|n| {
                    let first = std::fs::read_to_string(self.instructions_file(&n))
                        .ok()
                        .and_then(|t| t.lines().find(|l| !l.trim().is_empty()).map(str::to_string))
                        .unwrap_or_default();
                    summary(n, first)
                })
                .collect(),
        }
    }
}

/// Lee un TOML como tabla.
fn read_table(file: &Path) -> Result<toml::Table> {
    let text = read_optional(file)?.ok_or_else(|| {
        Error::Refused(tr!(
            "falta la pieza {}",
            "the piece {} is missing",
            file.display()
        ))
    })?;
    toml::from_str(&text).map_err(|e| Error::parse(file, e.to_string()))
}

/// Escribe una tabla como TOML legible.
fn write_table(file: &Path, table: &toml::Table) -> Result<()> {
    let text = toml::to_string_pretty(table).map_err(|e| Error::parse(file, e.to_string()))?;
    write_atomic(file, text.as_bytes())
}

/// Sustituye en `command` la palabra que nombra a `script` (con `~`, `$HOME` o la ruta
/// absoluta) por `replacement`.
fn replace_path_token(command: &str, script: &Path, home: &Path, replacement: &str) -> String {
    command
        .split(' ')
        .map(|word| {
            let bare = word.trim_matches(|c| c == '"' || c == '\'');
            let expanded = bare
                .strip_prefix("~/")
                .or_else(|| bare.strip_prefix("$HOME/"))
                .map(|rest| home.join(rest))
                .unwrap_or_else(|| PathBuf::from(bare));
            if expanded == script {
                word.replace(bare, replacement)
            } else {
                word.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_mark_uses_one_path_style_per_system() {
        let unix = expand_mark("bash '{dir}/b.sh' -x {dir}", "/r/h", false);
        assert_eq!(unix, "bash '/r/h/b.sh' -x /r/h");
        assert_eq!(
            collapse_mark(&unix, "/r/h", false),
            "bash '{dir}/b.sh' -x {dir}"
        );
        let windows = expand_mark(
            "bash \"{dir}/sub/b.sh\" --dir=/x {dir}/c.sh",
            r"C:\r\h",
            true,
        );
        assert_eq!(windows, r#"bash "C:\r\h\sub\b.sh" --dir=/x C:\r\h\c.sh"#);
        assert_eq!(
            collapse_mark(&windows, r"C:\r\h", true),
            "bash \"{dir}/sub/b.sh\" --dir=/x {dir}/c.sh"
        );
        assert_eq!(replace_with_tail("x", "", "y", str::to_string), "x");
        let dir = Path::new("h");
        assert_eq!(
            collapse_dir_mark(&expand_dir_mark("{dir}/a", dir), dir),
            "{dir}/a"
        );
    }
    use crate::layer::{McpType, ModelChoice};

    #[test]
    fn pieces_round_trip_without_composition_fields() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(dir.path().join("catalog"));
        let mut agent = Agent {
            name: "reviewer".into(),
            description: "Revisa diffs.".into(),
            instructions: "Revisa.".into(),
            skills: vec!["pdf".into()],
            delegates: Some(vec![]),
            ..Default::default()
        };
        agent.models.insert(
            Provider::Claude,
            ModelChoice {
                model: Some("sonnet".into()),
                effort: None,
            },
        );
        catalog.save_agent(&agent).unwrap();
        let back = catalog.load_agent("reviewer").unwrap();
        assert_eq!(back.description, "Revisa diffs.");
        assert_eq!(back.models, agent.models);
        assert!(back.skills.is_empty(), "las conexiones viven en el perfil");

        let mcp = Mcp {
            name: "context7".into(),
            kind: McpType::Http,
            url: Some("https://mcp.example/mcp".into()),
            exclusive: true,
            ..Default::default()
        };
        catalog.save_mcp(&mcp).unwrap();
        let back = catalog.load_mcp("context7").unwrap();
        assert_eq!(back.url, mcp.url);
        assert!(!back.exclusive);
        assert_eq!(catalog.index().mcp[0].name, "context7");
    }

    #[test]
    fn hook_scripts_are_copied_and_commands_use_the_dir_mark() {
        let home = tempfile::tempdir().unwrap();
        let script = home.path().join("bin/fmt.sh");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "#!/bin/sh\ncargo fmt\n").unwrap();
        let catalog = Catalog::at(home.path().join(".config/reins/catalog"));
        let hook = Hook {
            name: "fmt".into(),
            event: "PostToolUse".into(),
            matcher: None,
            command: "~/bin/fmt.sh --quiet".into(),
            timeout: None,
            providers: Vec::new(),
            exclusive: false,
        };
        catalog.save_hook(&hook, home.path()).unwrap();
        let saved = std::fs::read_to_string(catalog.hook_dir("fmt").join("hook.toml")).unwrap();
        assert!(saved.contains("{dir}/fmt.sh --quiet"), "{saved}");
        assert!(catalog.hook_dir("fmt").join("fmt.sh").is_file());
        let loaded = catalog.load_hook("fmt").unwrap();
        assert_eq!(
            loaded.command,
            format!(
                "{} --quiet",
                catalog.hook_dir("fmt").join("fmt.sh").display()
            )
        );
    }

    #[test]
    fn import_skill_is_idempotent_and_refuses_different_content() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("origen/pdf");
        std::fs::create_dir_all(&source).unwrap();
        std::fs::write(
            source.join("SKILL.md"),
            "---\nname: pdf\ndescription: PDFs\n---\n",
        )
        .unwrap();
        let catalog = Catalog::at(dir.path().join("catalog"));
        let target = catalog.import_skill("pdf", &source).unwrap();
        assert!(catalog.contains(&target));
        assert_eq!(catalog.import_skill("pdf", &source).unwrap(), target);
        std::fs::write(source.join("extra.md"), "otro contenido").unwrap();
        let err = catalog
            .import_skill("pdf", &source)
            .unwrap_err()
            .to_string();
        assert!(err.contains("contenido distinto"), "{err}");
        assert!(!target.join("extra.md").exists());
    }

    #[test]
    fn index_lists_every_kind_and_tolerates_broken_pieces() {
        let home = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(home.path().join("catalog"));
        let write = |rel: &str, text: &str| {
            let path = catalog.root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        write(
            "skills/pdf/SKILL.md",
            "---\nname: pdf\ndescription: Lee PDFs\n---\n",
        );
        write("skills/sin-manifiesto/notas.txt", "x");
        write("skills/.oculta/SKILL.md", "x");
        write("agents/roto/agent.toml", "description = 1\n");
        write("mcp/roto.toml", "kind = \"desconocido\"\n");
        write("mcp/.oculto.toml", "");
        write("hooks/roto/hook.toml", "event = 3\n");
        write("instructions/base.md", "\n\n# Contrato\nCuerpo\n");
        write("instructions/vacio.md", "");
        let hook = Hook {
            name: "fmt".into(),
            event: "Stop".into(),
            matcher: None,
            command: "echo listo".into(),
            timeout: None,
            providers: Vec::new(),
            exclusive: false,
        };
        catalog.save_hook(&hook, home.path()).unwrap();
        catalog.save_instructions("extra", "Una línea").unwrap();

        let index = catalog.index();
        let pairs = |list: &[PieceSummary]| -> Vec<(String, String)> {
            list.iter()
                .map(|p| (p.name.clone(), p.description.clone()))
                .collect()
        };
        assert_eq!(
            pairs(&index.skills),
            vec![
                ("pdf".into(), "Lee PDFs".into()),
                ("sin-manifiesto".into(), String::new())
            ]
        );
        assert_eq!(pairs(&index.agents), vec![("roto".into(), String::new())]);
        assert_eq!(pairs(&index.mcp), vec![("roto".into(), String::new())]);
        assert_eq!(
            pairs(&index.hooks),
            vec![
                ("fmt".into(), "Stop · echo listo".into()),
                ("roto".into(), String::new())
            ]
        );
        assert_eq!(
            pairs(&index.instructions),
            vec![
                ("base".into(), "# Contrato".into()),
                ("extra".into(), "Una línea".into()),
                ("vacio".into(), String::new())
            ]
        );
        assert!(catalog.load_agent("roto").is_err());
        assert!(catalog.load_mcp("roto").is_err());
        assert!(catalog.load_hook("roto").is_err());
        assert!(catalog.load_agent("falta").is_err());
        assert!(Catalog::at(home.path().join("vacio")).index() == CatalogIndex::default());
    }

    #[test]
    fn saving_an_agent_with_a_missing_native_file_fails() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(dir.path().join("catalog"));
        let mut agent = Agent {
            name: "nativo".into(),
            description: "x".into(),
            ..Default::default()
        };
        agent
            .files
            .insert(Provider::Claude, dir.path().join("no-existe.md"));
        assert!(catalog.save_agent(&agent).is_err());
        // Con el archivo presente, se copia dentro de la carpeta del subagente.
        std::fs::write(dir.path().join("no-existe.md"), "---\nname: nativo\n---\n").unwrap();
        catalog.save_agent(&agent).unwrap();
        let back = catalog.load_agent("nativo").unwrap();
        assert_eq!(
            back.files.get(&Provider::Claude),
            Some(&catalog.native_file("nativo", Provider::Claude))
        );
    }

    #[test]
    fn native_files_and_unparseable_tables() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = Catalog::at(dir.path().join("catalog"));
        assert!(
            catalog
                .native_file("a", Provider::Codex)
                .ends_with("agents/a/codex.toml")
        );
        let file = catalog.mcp_file("x");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "= no es toml").unwrap();
        assert!(read_table(&file).is_err());
        assert_eq!(
            replace_path_token(
                "bash '/a/b.sh' -x",
                Path::new("/a/b.sh"),
                dir.path(),
                "{dir}/b.sh"
            ),
            "bash '{dir}/b.sh' -x"
        );
    }
}
