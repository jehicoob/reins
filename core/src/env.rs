//! Variables de entorno: qué necesita la configuración y dónde se guardan sus valores.
//!
//! Los perfiles **nunca** guardan valores: solo nombres. Los valores viven en un archivo
//! privado (`$REINS_HOME/env` o un `.env` existente que ya cargue la shell), con permisos
//! `0600`. Reins lee ese archivo para saber qué está definido, pero nunca devuelve los
//! valores a la interfaz.
//!
//! Los clientes reciben las variables del entorno del proceso: Claude Code expande
//! `${VAR}` en sus MCP y Codex lee `bearer_token_env_var`, `env_http_headers` y `env_vars`.
//! Por eso la shell debe cargar el archivo; [`shell_snippet`] da la línea necesaria.

use crate::i18n::pick;
use crate::tr;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::commands::{self, CommandRequirement};
use crate::error::{Error, Result};
use crate::fsutil::{is_symlink, list_files, read_optional, write_atomic};
use crate::layer::{Origin, is_env_name};
use crate::merge::Effective;
use crate::paths::Paths;
use crate::settings::Settings;

/// Variables del sistema que no se consideran requisitos de una skill.
const IGNORED: [&str; 18] = [
    "HOME", "PATH", "USER", "SHELL", "PWD", "OLDPWD", "TMPDIR", "LANG", "TERM", "CI", "OSTYPE",
    "EDITOR", "PAGER", "LOGNAME", "HOSTNAME", "VAR", "NAME", "VALUE",
];

/// Requisito de una variable de entorno.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnvRequirement {
    /// Nombre o patrón (por ejemplo `JIRA_<PERFIL>_URL`).
    pub name: String,
    /// `true` si es un patrón con un marcador `<…>`.
    pub pattern: bool,
    /// Descripción declarada en una capa.
    pub description: Option<String>,
    /// Si es imprescindible.
    pub required: bool,
    /// Capa que la declara, si está declarada.
    pub origin: Option<Origin>,
    /// Qué la usa: «MCP context7», «skill jira»…
    pub used_by: Vec<String>,
    /// Si el almacén tiene un valor (o, para un patrón, alguna variable que encaja).
    pub in_store: bool,
    /// Si está definida en el entorno del proceso de Reins.
    pub in_environment: bool,
}

/// Estado general de las variables de entorno.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnvStatus {
    /// Archivo de valores en uso.
    pub store: PathBuf,
    /// Si el archivo existe.
    pub store_exists: bool,
    /// Problema de seguridad del archivo (permisos, enlace…), si lo hay.
    pub store_problem: Option<String>,
    /// Si algún archivo de arranque de la shell lo carga.
    pub loaded_by_shell: bool,
    /// Línea que hay que añadir a la shell si no lo carga.
    pub shell_snippet: String,
    /// Requisitos detectados.
    pub requirements: Vec<EnvRequirement>,
    /// Variables del almacén que nada declara ni usa.
    pub unused: Vec<String>,
    /// Programas que usa la configuración y si están instalados.
    pub commands: Vec<CommandRequirement>,
}

/// Archivo de valores en uso.
///
/// # Errors
/// Devuelve error si los ajustes no son válidos.
pub fn store_path(paths: &Paths) -> Result<PathBuf> {
    Ok(Settings::load(paths)?
        .env_file
        .map(|p| expand_home(&p, &paths.home))
        .unwrap_or_else(|| paths.reins_home.join("env")))
}

/// Cambia el archivo de valores (por ejemplo, para reutilizar un `.env` existente).
///
/// # Errors
/// Se niega si el archivo existe y no es seguro.
pub fn use_store(paths: &Paths, file: &Path) -> Result<()> {
    if file.exists()
        && let Some(problem) = store_problem(file)
    {
        return Err(Error::Refused(problem));
    }
    let mut settings = Settings::load(paths)?;
    settings.env_file = Some(file.to_path_buf());
    settings.save(paths)
}

/// Nombres definidos en el almacén. Nunca devuelve valores.
///
/// # Errors
/// Devuelve error si existe y no se puede leer.
pub fn stored_names(paths: &Paths) -> Result<BTreeSet<String>> {
    let path = store_path(paths)?;
    let Some(text) = read_optional(&path)? else {
        return Ok(BTreeSet::new());
    };
    Ok(text
        .lines()
        .filter_map(parse_line)
        .map(|(name, _)| name)
        .collect())
}

/// Valores guardados en el almacén para los nombres pedidos, sin comillas.
///
/// Solo lo usa el asistente cuando la persona desactiva la garantía `hide_secrets`
/// (`docs/spec/18-reglas-asistente.md`); el resto de Reins nunca lee valores.
///
/// # Errors
/// Devuelve error si existe y no se puede leer.
pub fn stored_values(paths: &Paths, names: &BTreeSet<String>) -> Result<BTreeMap<String, String>> {
    let path = store_path(paths)?;
    let Some(text) = read_optional(&path)? else {
        return Ok(BTreeMap::new());
    };
    Ok(text
        .lines()
        .filter_map(parse_line)
        .filter(|(name, _)| names.contains(name))
        .map(|(name, value)| {
            let value = value.trim();
            let unquoted = value
                .strip_prefix('\'')
                .and_then(|v| v.strip_suffix('\''))
                .map(|v| v.replace("'\\''", "'"))
                .or_else(|| {
                    value
                        .strip_prefix('"')
                        .and_then(|v| v.strip_suffix('"'))
                        .map(str::to_string)
                })
                .unwrap_or_else(|| value.to_string());
            (name, unquoted)
        })
        .collect())
}

/// Guarda o reemplaza el valor de una variable en el almacén, con permisos `0600`.
///
/// Conserva el resto de líneas y comentarios del archivo.
///
/// # Errors
/// Se niega si el nombre no es válido o el archivo no es seguro.
pub fn set_value(paths: &Paths, name: &str, value: &str) -> Result<()> {
    if !is_env_name(name) {
        return Err(Error::Refused(tr!(
            "nombre de variable inválido: {name}",
            "invalid variable name: {name}"
        )));
    }
    if value.contains('\n') {
        return Err(Error::Refused(
            pick(
                "el valor no puede tener saltos de línea",
                "the value cannot contain line breaks",
            )
            .into(),
        ));
    }
    let path = store_path(paths)?;
    if path.exists()
        && let Some(problem) = store_problem(&path)
    {
        return Err(Error::Refused(problem));
    }
    let text = read_optional(&path)?.unwrap_or_default();
    let line = format!("{name}={}", shell_quote(value));
    let mut replaced = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| match parse_line(l) {
            Some((n, _)) if n == name && !replaced => {
                replaced = true;
                line.clone()
            }
            _ => l.to_string(),
        })
        .collect();
    if !replaced {
        lines.push(line);
    }
    let mut out = lines.join("\n");
    out.push('\n');
    write_private(&path, &out)
}

/// Quita una variable del almacén.
///
/// # Errors
/// Devuelve error si no se puede escribir.
pub fn unset_value(paths: &Paths, name: &str) -> Result<()> {
    let path = store_path(paths)?;
    let Some(text) = read_optional(&path)? else {
        return Ok(());
    };
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| parse_line(l).is_none_or(|(n, _)| n != name))
        .collect();
    let mut out = kept.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    write_private(&path, &out)
}

/// Escribe el archivo y fija permisos `0600`.
fn write_private(path: &Path, text: &str) -> Result<()> {
    write_atomic(path, text.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| Error::io(path, e))?;
    }
    Ok(())
}

/// Problema de seguridad del archivo de valores, si lo hay.
fn store_problem(path: &Path) -> Option<String> {
    if is_symlink(path) {
        return Some(tr!(
            "{} es un enlace simbólico; usa el archivo real",
            "{} is a symbolic link; use the real file",
            path.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let meta = std::fs::metadata(path).ok()?;
        if meta.permissions().mode() & 0o077 != 0 {
            return Some(tr!(
                "{} lo pueden leer otros usuarios; ejecuta `chmod 600` sobre él",
                "other users can read {}; run `chmod 600` on it",
                path.display()
            ));
        }
        // La biblioteca estándar no expone `getuid`; el propietario de la carpeta personal
        // sirve como referencia del usuario actual.
        if let Some(home) = std::env::var_os("HOME")
            && let Ok(home_meta) = std::fs::metadata(home)
            && home_meta.uid() != meta.uid()
        {
            return Some(tr!(
                "{} pertenece a otro usuario",
                "{} belongs to another user",
                path.display()
            ));
        }
    }
    None
}

/// Requisitos de variables: declarados en las capas, usados por MCP y referenciados en skills.
///
/// `defined` son los nombres de las variables definidas en el entorno (del proceso y, en la
/// aplicación, de la shell de inicio: ver [`Paths::env_names`]).
pub fn requirements(
    effective: &Effective,
    stored: &BTreeSet<String>,
    defined: &BTreeSet<String>,
) -> Vec<EnvRequirement> {
    // Una función (no un cierre) para poder seguir usando `map` entre llamadas.
    fn add(map: &mut BTreeMap<String, EnvRequirement>, name: &str, used_by: Option<String>) {
        let entry = map
            .entry(name.to_string())
            .or_insert_with(|| EnvRequirement {
                name: name.to_string(),
                pattern: name.contains('<'),
                description: None,
                required: true,
                origin: None,
                used_by: Vec::new(),
                in_store: false,
                in_environment: false,
            });
        if let Some(user) = used_by
            && !entry.used_by.contains(&user)
        {
            entry.used_by.push(user);
        }
    }
    let mut map: BTreeMap<String, EnvRequirement> = BTreeMap::new();
    for server in &effective.mcp {
        let server = &server.value;
        let label = format!("MCP {}", server.name);
        let names = server
            .bearer_env
            .iter()
            .chain(server.env_vars.iter())
            .chain(server.header_env.values());
        for name in names {
            add(&mut map, name, Some(label.clone()));
        }
    }
    // Lo que piden los MCP es imprescindible: sin la variable, el servidor no conecta.
    let needed_by_mcp: BTreeSet<String> = map.keys().cloned().collect();
    for skill in &effective.skills {
        if let Some(dir) = &skill.value.path {
            for name in env_refs_in_dir(dir) {
                add(&mut map, &name, Some(format!("skill {}", skill.value.name)));
            }
        }
    }
    // Las referencias detectadas en skills son orientativas (pueden ser opcionales o de
    // documentación): solo se exigen si un MCP las usa o una capa las declara.
    for entry in map.values_mut() {
        if !needed_by_mcp.contains(&entry.name) {
            entry.required = false;
        }
    }
    for var in &effective.env {
        add(&mut map, &var.value.name, None);
        if let Some(entry) = map.get_mut(&var.value.name) {
            entry.description = var.value.description.clone();
            entry.required = var.value.required.unwrap_or(true);
            entry.origin = Some(var.origin);
        }
    }
    for entry in map.values_mut() {
        if entry.pattern {
            entry.in_store = stored.iter().any(|n| matches_pattern(n, &entry.name));
            entry.in_environment = defined.iter().any(|n| matches_pattern(n, &entry.name));
            // Un patrón es orientativo salvo que una capa lo declare.
        } else {
            entry.in_store = stored.contains(&entry.name);
            entry.in_environment = defined.contains(&entry.name);
        }
    }
    map.into_values().collect()
}

/// Estado completo para la interfaz y el CLI.
///
/// # Errors
/// Devuelve error si los ajustes o el almacén no se pueden leer.
pub fn status(paths: &Paths, effective: &Effective) -> Result<EnvStatus> {
    let store = store_path(paths)?;
    let stored = stored_names(paths)?;
    let requirements = requirements(effective, &stored, &paths.env_names());
    let used: BTreeSet<&String> = requirements.iter().map(|r| &r.name).collect();
    let unused = stored
        .iter()
        .filter(|n| {
            !used.contains(n)
                && !requirements
                    .iter()
                    .any(|r| r.pattern && matches_pattern(n, &r.name))
        })
        .cloned()
        .collect();
    Ok(EnvStatus {
        store_exists: store.is_file(),
        store_problem: if store.is_file() {
            store_problem(&store)
        } else {
            None
        },
        loaded_by_shell: loaded_by_shell(&paths.home, &store),
        shell_snippet: shell_snippet(&store, &paths.home),
        store,
        requirements,
        unused,
        commands: commands::requirements(effective, paths),
    })
}

/// Ruta relativa con `/` entre componentes, como la escribe una shell POSIX (también en
/// Windows, donde la usaría Git Bash).
fn posix_relative(rest: &Path) -> String {
    rest.iter()
        .map(|part| part.to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Línea para que zsh o bash carguen el archivo de valores al arrancar.
pub fn shell_snippet(store: &Path, home: &Path) -> String {
    let shown = match store.strip_prefix(home) {
        Ok(rest) => format!("$HOME/{}", posix_relative(rest)),
        Err(_) => store.display().to_string(),
    };
    format!("[ -r \"{shown}\" ] && set -a && . \"{shown}\" && set +a")
}

/// `true` si algún archivo de arranque de la shell menciona el archivo de valores.
pub fn loaded_by_shell(home: &Path, store: &Path) -> bool {
    let relative = store.strip_prefix(home).ok().map(posix_relative);
    [
        ".zprofile",
        ".zshrc",
        ".zshenv",
        ".bash_profile",
        ".bashrc",
        ".profile",
    ]
    .iter()
    .filter_map(|f| std::fs::read_to_string(home.join(f)).ok())
    .any(|text| {
        text.contains(&store.display().to_string())
            || relative.as_ref().is_some_and(|r| text.contains(r.as_str()))
    })
}

/// Archivos `.env` que cargan los archivos de arranque de la shell (para proponerlos).
pub fn shell_env_files(home: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for file in [
        ".zprofile",
        ".zshrc",
        ".zshenv",
        ".bash_profile",
        ".bashrc",
        ".profile",
    ] {
        let Ok(text) = std::fs::read_to_string(home.join(file)) else {
            continue;
        };
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let tokens = line
                .split(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '[' | ']'));
            for token in tokens.filter(|t| t.ends_with(".env")) {
                let path = expand_home(Path::new(token), home);
                if path.is_absolute() && path.is_file() && !found.contains(&path) {
                    found.push(path);
                }
            }
        }
    }
    found
}

/// Sustituye `$HOME`, `${HOME}` y `~` por la carpeta personal.
fn expand_home(path: &Path, home: &Path) -> PathBuf {
    let text = path.display().to_string();
    for prefix in ["$HOME/", "${HOME}/", "~/"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            return home.join(rest);
        }
    }
    path.to_path_buf()
}

/// Interpreta `NOMBRE=valor` o `export NOMBRE=valor`. Devuelve el nombre y el valor bruto.
fn parse_line(line: &str) -> Option<(String, String)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let line = line.strip_prefix("export ").unwrap_or(line);
    let (name, value) = line.split_once('=')?;
    let name = name.trim();
    is_env_name(name).then(|| (name.to_string(), value.to_string()))
}

/// Entrecomilla un valor para la shell con comillas simples.
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

/// `true` si `name` encaja con un patrón tipo `JIRA_<PERFIL>_URL`.
pub fn matches_pattern(name: &str, pattern: &str) -> bool {
    let Some(start) = pattern.find('<') else {
        return name == pattern;
    };
    let Some(end) = pattern[start..].find('>').map(|e| start + e) else {
        return false;
    };
    let (prefix, suffix) = (&pattern[..start], &pattern[end + 1..]);
    name.len() > prefix.len() + suffix.len() && name.starts_with(prefix) && name.ends_with(suffix)
}

/// Variables referenciadas por los archivos de una skill.
///
/// Reconoce `${VAR}`, `os.environ["VAR"]`, `os.getenv("VAR")`, `process.env.VAR`,
/// `ENV["VAR"]`, `env::var("VAR")`, `$VAR` en scripts de shell y patrones `X_<Y>_Z`.
pub fn env_refs_in_dir(dir: &Path) -> Vec<String> {
    let mut out = BTreeSet::new();
    for relative in list_files(dir).unwrap_or_default() {
        let Ok(text) = std::fs::read_to_string(dir.join(&relative)) else {
            continue;
        };
        let ext = relative
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        let shell = matches!(ext.as_str(), "sh" | "bash" | "zsh")
            || text.starts_with("#!/bin/sh")
            || text.starts_with("#!/bin/bash");
        for name in refs_in_text(&text, shell) {
            out.insert(name);
        }
    }
    out.into_iter().collect()
}

fn refs_in_text(text: &str, shell: bool) -> Vec<String> {
    let mut out = Vec::new();
    let markers = [
        "${",
        "environ[\"",
        "environ['",
        "environ.get(\"",
        "environ.get('",
        "getenv(\"",
        "getenv('",
        "process.env.",
        "process.env[\"",
        "process.env['",
        "ENV[\"",
        "ENV['",
        "env::var(\"",
    ];
    for marker in markers {
        let mut rest = text;
        while let Some(pos) = rest.find(marker) {
            rest = &rest[pos + marker.len()..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            push_candidate(&name, &mut out);
        }
    }
    if shell {
        let assigned = assigned_in_script(text);
        let mut rest = text;
        while let Some(pos) = rest.find('$') {
            rest = &rest[pos + 1..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !assigned.contains(&name) {
                push_candidate(&name, &mut out);
            }
        }
    }
    // Patrones documentados como JIRA_<PROFILE>_URL.
    for word in
        text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '<' || c == '>'))
    {
        if word.contains('<')
            && word.contains('>')
            && word.chars().all(|c| {
                c.is_ascii_uppercase() || c.is_ascii_digit() || matches!(c, '_' | '<' | '>')
            })
            && word.starts_with(|c: char| c.is_ascii_uppercase())
            && word.matches('<').count() == 1
            && word.len() > 6
        {
            out.push(word.to_string());
        }
    }
    out
}

/// Variables que el propio script asigna (`VAR=`, `local VAR`, `for VAR in`, `read VAR`…):
/// son locales y no un requisito del entorno.
fn assigned_in_script(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        let line = ["export ", "local ", "readonly ", "declare "]
            .iter()
            .find_map(|p| line.strip_prefix(p))
            .unwrap_or(line);
        let candidate = if let Some(rest) = line.strip_prefix("for ") {
            rest.split_whitespace().next().unwrap_or("")
        } else if let Some(rest) = line.strip_prefix("read ") {
            rest.split_whitespace().last().unwrap_or("")
        } else {
            line.split(['=', ' ']).next().unwrap_or("")
        };
        let assigns = line.contains('=') || line.starts_with("for ") || line.starts_with("read ");
        if assigns
            && !candidate.is_empty()
            && candidate
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            out.insert(candidate.to_string());
        }
    }
    out
}

fn push_candidate(name: &str, out: &mut Vec<String>) {
    let looks_env = name.len() >= 3
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.contains('_') | name.ends_with("KEY") | name.ends_with("TOKEN");
    if looks_env && !IGNORED.contains(&name) && !name.starts_with("XDG_") {
        out.push(name.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_concrete_names() {
        assert!(matches_pattern("JIRA_ACME_URL", "JIRA_<PROFILE>_URL"));
        assert!(!matches_pattern("JIRA__URL", "JIRA_<PROFILE>_URL"));
        assert!(!matches_pattern("CONFLUENCE_X_URL", "JIRA_<PROFILE>_URL"));
    }

    #[test]
    fn detects_references_in_code_and_docs() {
        let refs = refs_in_text(
            "token = os.environ[\"PENPOT_PERSONAL_ACCESS_TOKEN\"]\nurl = process.env.API_BASE_URL\nUsa `JIRA_<PROFILE>_URL`.\nHome: ${HOME}\n",
            false,
        );
        assert!(refs.contains(&"PENPOT_PERSONAL_ACCESS_TOKEN".to_string()));
        assert!(refs.contains(&"API_BASE_URL".to_string()));
        assert!(refs.contains(&"JIRA_<PROFILE>_URL".to_string()));
        assert!(!refs.contains(&"HOME".to_string()));
    }

    #[test]
    fn ignores_variables_assigned_in_the_script() {
        let refs = refs_in_text(
            "#!/bin/sh\nCSS_FILE=\"$1\"\nfor ITEM_NAME in a b; do echo $ITEM_NAME; done\necho $CSS_FILE $GITHUB_TOKEN\n",
            true,
        );
        assert_eq!(refs, vec!["GITHUB_TOKEN".to_string()]);
    }

    #[test]
    fn store_roundtrip_keeps_other_lines_and_permissions() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        std::fs::create_dir_all(&paths.reins_home).unwrap();
        let store = paths.reins_home.join("env");
        std::fs::write(&store, "# mis variables\nOTRA_VAR='x'\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        set_value(&paths, "MI_TOKEN", "a'b c").unwrap();
        set_value(&paths, "MI_TOKEN", "nuevo").unwrap();
        let text = std::fs::read_to_string(&store).unwrap();
        assert!(text.starts_with("# mis variables\nOTRA_VAR='x'\n"));
        assert!(text.contains("MI_TOKEN='nuevo'"));
        assert_eq!(text.matches("MI_TOKEN").count(), 1);
        let names = stored_names(&paths).unwrap();
        assert!(names.contains("MI_TOKEN") && names.contains("OTRA_VAR"));
        unset_value(&paths, "OTRA_VAR").unwrap();
        assert!(!stored_names(&paths).unwrap().contains("OTRA_VAR"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&store).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn refuses_world_readable_store() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let store = home.path().join("abierto.env");
        std::fs::write(&store, "A_B=1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o644)).unwrap();
            assert!(use_store(&paths, &store).is_err());
        }
        // En Windows no hay permisos de grupo ni de otros: el almacén se acepta.
        #[cfg(windows)]
        assert!(use_store(&paths, &store).is_ok());
    }

    #[test]
    fn finds_env_files_sourced_by_shell() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".config/_x")).unwrap();
        std::fs::write(home.path().join(".config/_x/.env"), "A_B=1\n").unwrap();
        std::fs::write(
            home.path().join(".zprofile"),
            "[[ ! -r \"$HOME/.config/_x/.env\" ]] || source \"$HOME/.config/_x/.env\"\n",
        )
        .unwrap();
        assert_eq!(
            shell_env_files(home.path()),
            vec![home.path().join(".config/_x/.env")]
        );
        assert!(loaded_by_shell(
            home.path(),
            &home.path().join(".config/_x/.env")
        ));
    }

    /// Almacén privado (`0600`) con el contenido dado.
    fn private_store(paths: &Paths, text: &str) -> PathBuf {
        let store = paths.reins_home.join("env");
        write_private(&store, text).unwrap();
        store
    }

    #[test]
    fn stored_values_unquote_and_filter_by_name() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let wanted: BTreeSet<String> = ["A_ONE", "B_TWO", "C_THREE", "D_FOUR"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(stored_values(&paths, &wanted).unwrap().is_empty());
        private_store(
            &paths,
            "A_ONE='it'\\''s'\nexport B_TWO=\"doble\"\nC_THREE= desnudo \nOTHER_VAR='no'\n# D_FOUR=comentario\n",
        );
        let values = stored_values(&paths, &wanted).unwrap();
        assert_eq!(values.len(), 3);
        assert_eq!(values["A_ONE"], "it's");
        assert_eq!(values["B_TWO"], "doble");
        assert_eq!(values["C_THREE"], "desnudo");
    }

    #[test]
    fn set_and_unset_validate_and_handle_edge_cases() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        assert!(set_value(&paths, "mal-nombre", "x").is_err());
        assert!(set_value(&paths, "BIEN_NOMBRE", "dos\nlíneas").is_err());
        // Quitar sin almacén no crea nada.
        unset_value(&paths, "BIEN_NOMBRE").unwrap();
        assert!(!store_path(&paths).unwrap().exists());
        set_value(&paths, "BIEN_NOMBRE", "x").unwrap();
        unset_value(&paths, "BIEN_NOMBRE").unwrap();
        assert_eq!(
            std::fs::read_to_string(store_path(&paths).unwrap()).unwrap(),
            "",
            "sin variables, el archivo queda vacío"
        );
    }

    #[cfg(unix)]
    #[test]
    fn unsafe_stores_are_refused() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let store = private_store(&paths, "A_B=1\n");
        std::fs::set_permissions(&store, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = set_value(&paths, "A_B", "2").unwrap_err().to_string();
        assert!(err.contains("chmod 600"), "{err}");
        assert_eq!(std::fs::read_to_string(&store).unwrap(), "A_B=1\n");

        let link = home.path().join("enlace.env");
        std::os::unix::fs::symlink(&store, &link).unwrap();
        let err = use_store(&paths, &link).unwrap_err().to_string();
        assert!(err.contains("enlace simbólico"), "{err}");
        assert_eq!(Settings::load(&paths).unwrap().env_file, None);
    }

    #[test]
    fn requirements_combine_mcp_skills_and_declarations() {
        use crate::layer::{EnvVar, Layer, Mcp, McpType, Skill};
        let home = tempfile::tempdir().unwrap();
        let skill_dir = home.path().join("skill");
        std::fs::create_dir_all(&skill_dir).unwrap();
        std::fs::write(
            skill_dir.join("run.py"),
            "os.environ[\"SKILL_ONLY_KEY\"]\nos.getenv(\"DOCS_TOKEN\")\n",
        )
        .unwrap();
        let mut server = Mcp {
            name: "docs".into(),
            kind: McpType::Http,
            url: Some("https://docs.example/mcp".into()),
            bearer_env: Some("DOCS_TOKEN".into()),
            ..Default::default()
        };
        server
            .header_env
            .insert("X-Key".into(), "DOCS_HEADER".into());
        let layer = Layer {
            schema: 1,
            mcp: vec![server],
            skills: vec![
                Skill {
                    name: "docs-skill".into(),
                    path: Some(skill_dir),
                    providers: Vec::new(),
                    exclusive: false,
                },
                // Una skill de la biblioteca (sin carpeta propia) no aporta referencias.
                Skill {
                    name: "de-biblioteca".into(),
                    path: None,
                    providers: Vec::new(),
                    exclusive: false,
                },
            ],
            env: vec![
                EnvVar {
                    name: "JIRA_<PROFILE>_URL".into(),
                    description: Some("URL de Jira".into()),
                    required: Some(false),
                },
                EnvVar {
                    name: "DOCS_HEADER".into(),
                    description: None,
                    required: None,
                },
            ],
            ..Default::default()
        };
        let effective = crate::merge::merge(None, Some(&layer));
        let stored: BTreeSet<String> = ["JIRA_ACME_URL", "DOCS_TOKEN"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let defined: BTreeSet<String> = ["JIRA_OTRO_URL"].iter().map(|s| s.to_string()).collect();
        let reqs = requirements(&effective, &stored, &defined);
        let get = |n: &str| reqs.iter().find(|r| r.name == n).unwrap();
        let token = get("DOCS_TOKEN");
        assert!(token.required && token.in_store && !token.in_environment);
        assert_eq!(
            token.used_by,
            vec!["MCP docs".to_string(), "skill docs-skill".to_string()]
        );
        let skill_only = get("SKILL_ONLY_KEY");
        assert!(
            !skill_only.required,
            "lo que solo usa una skill es orientativo"
        );
        let pattern = get("JIRA_<PROFILE>_URL");
        assert!(pattern.pattern && pattern.in_store && pattern.in_environment);
        assert!(!pattern.required);
        assert_eq!(pattern.description.as_deref(), Some("URL de Jira"));
        assert_eq!(pattern.origin, Some(Origin::Personal));
        let header = get("DOCS_HEADER");
        assert!(header.required && header.origin.is_some());
    }

    #[test]
    fn status_reports_unused_values_and_snippets_outside_home() {
        use crate::layer::{EnvVar, Layer};
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        private_store(&paths, "JIRA_ACME_URL='u'\nSOBRA_VAR='x'\n");
        let layer = Layer {
            schema: 1,
            env: vec![EnvVar {
                name: "JIRA_<PROFILE>_URL".into(),
                description: None,
                required: None,
            }],
            ..Default::default()
        };
        let effective = crate::merge::merge(None, Some(&layer));
        let status = status(&paths, &effective).unwrap();
        assert!(status.store_exists);
        assert_eq!(status.store_problem, None);
        assert!(!status.loaded_by_shell);
        assert_eq!(status.unused, vec!["SOBRA_VAR".to_string()]);
        assert!(status.shell_snippet.contains("$HOME/.config/reins/env"));
        let outside = shell_snippet(Path::new("/srv/env"), home.path());
        assert_eq!(
            outside,
            "[ -r \"/srv/env\" ] && set -a && . \"/srv/env\" && set +a"
        );
    }

    #[test]
    fn patterns_without_markers_compare_exactly() {
        assert!(matches_pattern("A_B", "A_B"));
        assert!(!matches_pattern("A_BC", "A_B"));
        assert!(!matches_pattern("JIRA_X_URL", "JIRA_<ROTO_URL"));
    }

    #[test]
    fn env_refs_skip_binary_files_and_read_shell_scripts() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("logo.png"), [0xffu8, 0xfe, 0x00, 0x24]).unwrap();
        std::fs::write(
            dir.path().join("deploy.sh"),
            "read -r USER_INPUT\necho $DEPLOY_TOKEN $USER_INPUT\n",
        )
        .unwrap();
        assert_eq!(
            env_refs_in_dir(dir.path()),
            vec!["DEPLOY_TOKEN".to_string()]
        );
    }
}
