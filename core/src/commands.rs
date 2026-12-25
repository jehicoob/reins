//! Programas que necesita la configuración: qué ejecutables usan los MCP, los hooks y las
//! skills, y si están instalados (`docs/spec/23-importacion-segura.md`, apartado 7).
//!
//! Lo de los MCP y los hooks es necesario: sin el programa no arrancan. Lo de las skills es
//! orientativo: se deduce de sus scripts y de los bloques de shell de sus documentos.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::detect::find_in_path;
use crate::fsutil::list_files;
use crate::merge::Effective;
use crate::paths::Paths;

/// Programas que se reconocen en una orden de shell. Es una lista cerrada para no tomar por
/// programa cualquier primera palabra de un ejemplo.
const KNOWN: [&str; 32] = [
    "adb",
    "aws",
    "bun",
    "bunx",
    "cargo",
    "codeql",
    "deno",
    "docker",
    "ffmpeg",
    "gcloud",
    "gh",
    "go",
    "java",
    "jq",
    "kubectl",
    "node",
    "npm",
    "npx",
    "php",
    "playwright-cli",
    "pnpm",
    "pwsh",
    "python",
    "python3",
    "ruby",
    "semgrep",
    "skills",
    "terraform",
    "uv",
    "uvx",
    "xcrun",
    "yarn",
];

/// Programa que usa la configuración.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CommandRequirement {
    /// Nombre o ruta, tal como se invoca.
    pub name: String,
    /// Si es imprescindible (lo ejecuta un MCP o un hook).
    pub required: bool,
    /// Qué lo usa: «MCP docs», «skill reanimate»…
    pub used_by: Vec<String>,
    /// Dónde está; ausente, no se encuentra.
    pub path: Option<PathBuf>,
}

/// Programas que usa la configuración efectiva, ordenados por nombre.
pub fn requirements(effective: &Effective, paths: &Paths) -> Vec<CommandRequirement> {
    let mut map: BTreeMap<String, (bool, Vec<String>)> = BTreeMap::new();
    let mut add = |name: String, required: bool, user: String| {
        let entry = map.entry(name).or_default();
        entry.0 |= required;
        if !entry.1.contains(&user) {
            entry.1.push(user);
        }
    };
    for server in &effective.mcp {
        let server = &server.value;
        if server.enabled == Some(false) {
            continue;
        }
        if let Some(name) = server.command.as_deref().and_then(program) {
            add(name, true, format!("MCP {}", server.name));
        }
    }
    for hook in &effective.hooks {
        if let Some(name) = program(&hook.value.command) {
            add(name, true, format!("hook {}", hook.value.name));
        }
    }
    for skill in &effective.skills {
        for name in skill.value.path.iter().flat_map(|dir| used_in_dir(dir)) {
            add(name, false, format!("skill {}", skill.value.name));
        }
    }
    map.into_iter()
        .map(|(name, (required, used_by))| CommandRequirement {
            path: locate(&name, paths),
            name,
            required,
            used_by,
        })
        .collect()
}

/// Programas que usa una skill y no están instalados.
pub fn missing_in_dir(dir: &Path, paths: &Paths) -> Vec<String> {
    used_in_dir(dir)
        .into_iter()
        .filter(|name| locate(name, paths).is_none())
        .collect()
}

/// Programa de una orden de un MCP o un hook, si no está instalado.
pub fn missing_command(command: &str, paths: &Paths) -> Option<String> {
    program(command).filter(|name| locate(name, paths).is_none())
}

/// Busca un programa por ruta (absoluta o con `~/`) o por nombre en el `PATH` de los clientes.
fn locate(name: &str, paths: &Paths) -> Option<PathBuf> {
    let path = match name.strip_prefix("~/") {
        Some(rest) => paths.home.join(rest),
        None => PathBuf::from(name),
    };
    if path.is_absolute() {
        return path.is_file().then_some(path);
    }
    find_in_path(name, paths.search_path().as_ref())
}

/// Programa de una orden de un MCP o un hook. `None` si no se puede saber sin una shell: rutas
/// relativas, variables, marcadores (`{dir}`) o palabras propias de la shell.
fn program(command: &str) -> Option<String> {
    let command = command.trim();
    // Una ruta entre comillas puede tener espacios.
    let word = match command.chars().next()? {
        quote @ ('"' | '\'') => command[1..].split(quote).next()?,
        _ if Path::new(command).is_absolute() && Path::new(command).is_file() => command,
        _ => first_word(command)?,
    };
    let unknown = word.contains(['$', '{', '(', '=', ';', '[', '<', '>'])
        || matches!(
            word,
            "" | "if"
                | "for"
                | "while"
                | "test"
                | "cd"
                | "exec"
                | "source"
                | "."
                | "echo"
                | "printf"
                | "true"
                | "exit"
                | "export"
                | "set"
                | "sh"
                | "bash"
                | "zsh"
        );
    let relative =
        word.contains(['/', '\\']) && !word.starts_with("~/") && !Path::new(word).is_absolute();
    (!unknown && !relative).then(|| word.to_string())
}

/// Primera palabra que es un programa: salta `$`, `sudo`, `env` y las asignaciones (`A=1`).
fn first_word(line: &str) -> Option<&str> {
    line.split_whitespace().find(|word| {
        !matches!(*word, "$" | "sudo" | "env")
            && !word.split_once('=').is_some_and(|(name, _)| {
                name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
    })
}

/// Programas que usan los archivos de una skill.
fn used_in_dir(dir: &Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for relative in list_files(dir).unwrap_or_default() {
        let Ok(text) = std::fs::read_to_string(dir.join(&relative)) else {
            continue;
        };
        let extension = relative
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let interpreter = text
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("#!"))
            .and_then(shebang);
        let by_extension = match extension.as_str() {
            "py" => Some("python3"),
            "js" | "mjs" | "cjs" => Some("node"),
            "rb" => Some("ruby"),
            "ps1" => Some("pwsh"),
            _ => None,
        };
        // Un `.js` con `#!/usr/bin/env bun` necesita `bun`, no `node`.
        if let Some(name) = interpreter.or(by_extension) {
            insert(&mut out, name);
        }
        let mut in_shell = matches!(extension.as_str(), "sh" | "bash" | "zsh");
        let is_doc = matches!(extension.as_str(), "md" | "markdown" | "txt");
        if !in_shell && !is_doc {
            continue;
        }
        for line in text.lines() {
            let line = line.trim();
            if is_doc && let Some(language) = line.strip_prefix("```") {
                in_shell =
                    !in_shell && matches!(language, "sh" | "bash" | "zsh" | "shell" | "console");
                continue;
            }
            if in_shell
                && let Some(word) = first_word(line)
                && KNOWN.contains(&word)
            {
                insert(&mut out, word);
            }
        }
    }
    out
}

/// `python` y `python3` son el mismo requisito.
fn insert(out: &mut BTreeSet<String>, name: &str) {
    out.insert(if name == "python" { "python3" } else { name }.to_string());
}

/// Intérprete de una línea `#!`, si no es una shell del sistema.
fn shebang(line: &str) -> Option<&str> {
    let mut words = line.split_whitespace();
    let first = words.next()?.rsplit('/').next()?;
    let name = if first == "env" {
        words.find(|w| !w.starts_with('-'))?
    } else {
        first
    };
    (!matches!(name, "sh" | "bash" | "zsh" | "dash")).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::merge::merge;

    #[test]
    fn programs_are_read_from_commands_without_running_a_shell() {
        for (command, expected) in [
            ("npx -y docs-mcp", Some("npx")),
            ("FOO=1 sudo node x.js", Some("node")),
            ("~/bin/lint.sh --all", Some("~/bin/lint.sh")),
            ("\"~/mis cosas/x\" a", Some("~/mis cosas/x")),
            ("{dir}/run.sh", None),
            ("$HOME/x", None),
            ("./local.sh", None),
            ("echo fin", None),
            ("", None),
        ] {
            assert_eq!(program(command).as_deref(), expected, "{command}");
        }
    }

    #[test]
    fn skills_scripts_and_shell_blocks_name_their_programs() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
        write(
            "SKILL.md",
            "docker no cuenta fuera de un bloque\n```bash\n$ uv run x\nMODE=1 jq .\nalgo raro\n```\n```json\nadb\n```\n",
        );
        write("a.py", "print(1)\n");
        write("b.js", "#!/usr/bin/env -S bun run\n");
        write("c.sh", "#!/bin/sh\npython x.py\nfi\n");
        write("d", "#!/usr/bin/perl\n");
        std::fs::write(dir.path().join("e.bin"), [0xff, 0xfe]).unwrap();
        let found: Vec<String> = used_in_dir(dir.path()).into_iter().collect();
        assert_eq!(found, ["bun", "jq", "perl", "python3", "uv"]);
    }

    #[test]
    fn requirements_join_users_and_look_in_the_search_path() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(dir.path());
        paths.search_path = Some(dir.path().join("vacio").into_os_string());
        let tool = dir.path().join("lint.sh");
        std::fs::write(&tool, "").unwrap();
        let skill = dir.path().join("s");
        std::fs::create_dir_all(&skill).unwrap();
        std::fs::write(skill.join("x.mjs"), "").unwrap();
        let layer = crate::layer::parse(
            &format!(
                "schema = 1\n[[mcp]]\nname = \"a\"\ntype = \"stdio\"\ncommand = \"node\"\n[[mcp]]\nname = \"b\"\ntype = \"stdio\"\ncommand = \"node\"\n[[mcp]]\nname = \"c\"\ntype = \"stdio\"\ncommand = \"deno\"\nenabled = false\n[[hooks]]\nname = \"h\"\nevent = \"Stop\"\ncommand = \"~/lint.sh\"\n[[skills]]\nname = \"s\"\npath = '{}'\n",
                skill.display()
            ),
            Path::new("t.toml"),
        )
        .unwrap();
        let found = requirements(&merge(None, Some(&layer)), &paths);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "node");
        assert!(found[0].required && found[0].path.is_none());
        assert_eq!(found[0].used_by, ["MCP a", "MCP b", "skill s"]);
        assert_eq!(found[1].path.as_deref(), Some(tool.as_path()));
        assert_eq!(missing_in_dir(&skill, &paths), ["node"]);
        assert_eq!(missing_command("npx x", &paths).as_deref(), Some("npx"));
    }
}
