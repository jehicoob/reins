//! Rutas de usuario, de Reins y de cada provider.
//!
//! Todo el núcleo recibe un [`Paths`] en lugar de leer variables de entorno por su
//! cuenta. Así las pruebas pueden apuntar a un directorio temporal sin tocar la
//! configuración real.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Conjunto de rutas que usa Reins.
#[derive(Debug, Clone, Serialize)]
pub struct Paths {
    /// Directorio personal del usuario.
    pub home: PathBuf,
    /// Carpeta de Reins: capas, estado y respaldos.
    pub reins_home: PathBuf,
    /// Carpeta de configuración de Claude Code (`~/.claude`).
    pub claude_dir: PathBuf,
    /// Archivo de estado de Claude Code con los MCP de usuario (`~/.claude.json`).
    pub claude_json: PathBuf,
    /// Carpeta de configuración de Codex (`~/.codex`).
    pub codex_dir: PathBuf,
    /// Carpeta de skills compartida por Codex (`~/.agents/skills`).
    pub agents_skills_dir: PathBuf,
    /// `PATH` con el que se buscan y lanzan los agentes. `None` usa el del proceso.
    ///
    /// Lo rellena la aplicación de escritorio, que desde el Dock no hereda el `PATH` de la
    /// terminal (ver [`crate::detect::app_launch_env`]). No se serializa: no es una ruta
    /// de configuración.
    #[serde(skip)]
    pub search_path: Option<OsString>,
    /// Entorno de la shell de inicio con el que se lanzan los agentes, si se capturó.
    ///
    /// Solo lo rellena la aplicación de escritorio. Contiene secretos: no se serializa.
    #[serde(skip)]
    pub shell_env: Option<crate::detect::ShellEnv>,
}

impl Paths {
    /// Rutas por defecto dentro de `home`, sin consultar variables de entorno.
    ///
    /// Es la variante que usan las pruebas y la opción `--home` del CLI.
    pub fn for_home(home: &Path) -> Self {
        Paths {
            home: home.to_path_buf(),
            // Componente a componente: en Windows cada `join` usa `\` y la ruta queda uniforme.
            reins_home: home.join(".config").join("reins"),
            claude_dir: home.join(".claude"),
            claude_json: home.join(".claude.json"),
            codex_dir: home.join(".codex"),
            agents_skills_dir: home.join(".agents").join("skills"),
            search_path: None,
            shell_env: None,
        }
    }

    /// Rutas del sistema real: parte de `$HOME` (en Windows, de `USERPROFILE` si no hay
    /// `HOME`) y respeta `REINS_HOME`, `CLAUDE_CONFIG_DIR` y `CODEX_HOME` cuando están
    /// definidas.
    ///
    /// Devuelve `None` si no se puede determinar el directorio personal.
    pub fn from_env() -> Option<Self> {
        Self::from_vars(|name| std::env::var_os(name))
    }

    /// Núcleo de [`Paths::from_env`] con una fuente de variables explícita.
    ///
    /// Existe para poder probar las sustituciones: las pruebas no pueden cambiar las
    /// variables del proceso (`set_var` exige `unsafe`).
    fn from_vars(var: impl Fn(&str) -> Option<OsString>) -> Option<Self> {
        // `HOME` primero: en Windows puede definirlo Git Bash u otra herramienta, y entonces es
        // la carpeta que usan los clientes lanzados desde ahí. Si falta, `USERPROFILE`, que es
        // la carpeta personal de Windows (`docs/spec/21-windows-y-wsl.md`).
        let home = home_from(&var)?;
        let mut paths = Paths::for_home(&home);
        if let Some(dir) = non_empty(var("REINS_HOME")) {
            paths.reins_home = dir;
        }
        if let Some(dir) = non_empty(var("CLAUDE_CONFIG_DIR")) {
            paths.claude_dir = dir;
        }
        if let Some(dir) = non_empty(var("CODEX_HOME")) {
            paths.codex_dir = dir;
        }
        Some(paths)
    }

    /// `PATH` efectivo para buscar y lanzar ejecutables: el calculado o el del proceso.
    pub fn search_path(&self) -> Option<OsString> {
        self.search_path
            .clone()
            .or_else(|| std::env::var_os("PATH"))
    }

    /// Nombres de las variables de entorno definidas: las del proceso y, si se capturó, las
    /// de la shell de inicio. Nunca incluye valores.
    pub fn env_names(&self) -> std::collections::BTreeSet<String> {
        let shell = self.shell_env.iter().flat_map(|env| env.names().cloned());
        std::env::vars_os()
            .map(|(name, _)| name)
            .chain(shell)
            .filter_map(|name| name.into_string().ok())
            .collect()
    }

    /// Capa corporativa heredada de 0.1 (`corporate.toml`).
    pub fn corporate_layer(&self) -> PathBuf {
        self.reins_home.join("corporate.toml")
    }

    /// Capa personal heredada de 0.1 (`personal.toml`).
    pub fn personal_layer(&self) -> PathBuf {
        self.reins_home.join("personal.toml")
    }

    /// Registro de lo que Reins posee (`state.json`).
    pub fn state_file(&self) -> PathBuf {
        self.reins_home.join("state.json")
    }

    /// Carpeta de respaldos.
    pub fn backups_dir(&self) -> PathBuf {
        self.reins_home.join("backups")
    }

    /// Ajustes globales (`settings.toml`).
    pub fn settings_file(&self) -> PathBuf {
        self.reins_home.join("settings.toml")
    }

    /// Carpeta de perfiles: uno por subcarpeta.
    pub fn profiles_dir(&self) -> PathBuf {
        self.reins_home.join("profiles")
    }

    /// Carpeta con todos los perfiles corporativos (`corporate/<id>/`).
    pub fn corporate_root(&self) -> PathBuf {
        self.reins_home.join("corporate")
    }

    /// Carpeta de un perfil corporativo.
    pub fn corporate_dir_of(&self, id: &str) -> PathBuf {
        self.corporate_root().join(id)
    }

    /// Carpeta del perfil corporativo **activo** (`docs/spec/19-perfiles-modulares.md`).
    ///
    /// Antes de la migración al catálogo, la política única vive en `corporate/` y esa es
    /// la carpeta. Sin corporativo activo devuelve una carpeta que no existe, de modo que no
    /// hay política.
    pub fn corporate_dir(&self) -> PathBuf {
        let root = self.corporate_root();
        match self.active_corporate() {
            Some(id) => root.join(id),
            None if root.join("policy.toml").is_file() => root,
            None => root.join(".ninguno"),
        }
    }

    /// Identificador del corporativo activo, leído de `settings.toml`.
    pub fn active_corporate(&self) -> Option<String> {
        let text = std::fs::read_to_string(self.settings_file()).ok()?;
        let table: toml::Table = toml::from_str(&text).ok()?;
        table
            .get("active_corporate")
            .and_then(|v| v.as_str())
            .filter(|id| !id.is_empty() && !id.contains('/') && !id.contains(".."))
            .map(str::to_string)
    }

    /// Catálogo personal de piezas (`catalog/`).
    pub fn catalog_dir(&self) -> PathBuf {
        self.reins_home.join("catalog")
    }

    /// Política corporativa (`corporate/policy.toml`).
    pub fn corporate_policy(&self) -> PathBuf {
        self.corporate_dir().join("policy.toml")
    }

    /// Biblioteca: skills aprobadas, cuarentena e índice.
    pub fn library_dir(&self) -> PathBuf {
        self.reins_home.join("library")
    }

    /// Carpeta temporal propia (descargas, extracción, agentes).
    pub fn tmp_dir(&self) -> PathBuf {
        self.reins_home.join("tmp")
    }
}

/// Carpeta personal del proceso: `HOME` y, si falta o está vacía, `USERPROFILE` (Windows).
///
/// Es la misma regla que [`Paths::from_env`].
pub fn process_home() -> Option<PathBuf> {
    home_from(|name| std::env::var_os(name))
}

/// Núcleo de [`process_home`] con una fuente de variables explícita.
fn home_from(var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    non_empty(var("HOME")).or_else(|| non_empty(var("USERPROFILE")))
}

/// `path` para mostrarlo: con `~` en lugar de `home` y `/` como separador detrás, también en
/// Windows. Fuera de `home`, la ruta tal cual.
pub fn with_tilde(home: &Path, path: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) => {
            let parts: Vec<_> = rest
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            format!("~/{}", parts.join("/"))
        }
        Err(_) => path.display().to_string(),
    }
}

/// Devuelve el valor de una variable como ruta si existe y no está vacío.
fn non_empty(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|value| !value.is_empty()).map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]
    use super::*;

    /// Solo calcula rutas a partir de variables simuladas; no toca ningún archivo.
    #[test]
    fn from_vars_respects_overrides_and_ignores_empty_values() {
        let vars = |name: &str| match name {
            "HOME" => Some(OsString::from("/home/ana")),
            "REINS_HOME" => Some(OsString::from("/datos/reins")),
            "CLAUDE_CONFIG_DIR" => Some(OsString::from("/datos/claude")),
            "CODEX_HOME" => Some(OsString::new()),
            _ => None,
        };
        let paths = Paths::from_vars(vars).unwrap();
        assert_eq!(paths.home, PathBuf::from("/home/ana"));
        assert_eq!(paths.reins_home, PathBuf::from("/datos/reins"));
        assert_eq!(paths.claude_dir, PathBuf::from("/datos/claude"));
        assert_eq!(
            paths.codex_dir,
            PathBuf::from("/home/ana/.codex"),
            "vacía se ignora"
        );
        assert_eq!(paths.claude_json, PathBuf::from("/home/ana/.claude.json"));
        let only_codex = |name: &str| match name {
            "HOME" => Some(OsString::from("/h")),
            "CODEX_HOME" => Some(OsString::from("/c")),
            _ => None,
        };
        let paths = Paths::from_vars(only_codex).unwrap();
        assert_eq!(paths.codex_dir, PathBuf::from("/c"));
        assert_eq!(paths.reins_home, PathBuf::from("/h/.config/reins"));
        assert_eq!(
            paths.agents_skills_dir,
            PathBuf::from("/h").join(".agents").join("skills")
        );
        assert!(
            Paths::from_vars(|_| None).is_none(),
            "sin HOME no hay rutas"
        );
        let windows = |name: &str| match name {
            "HOME" => Some(OsString::new()),
            "USERPROFILE" => Some(OsString::from("/perfil/ana")),
            _ => None,
        };
        let paths = Paths::from_vars(windows).unwrap();
        assert_eq!(
            paths.home,
            PathBuf::from("/perfil/ana"),
            "USERPROFILE sin HOME"
        );
        assert_eq!(
            paths.reins_home,
            PathBuf::from("/perfil/ana").join(".config").join("reins")
        );
    }

    /// Lee las variables reales del proceso (sin cambiarlas) y solo calcula rutas.
    #[test]
    fn from_env_uses_the_process_home() {
        let paths = Paths::from_env().unwrap();
        let home = std::env::var_os("HOME")
            .filter(|h| !h.is_empty())
            .or_else(|| std::env::var_os("USERPROFILE"))
            .unwrap();
        assert_eq!(paths.home, PathBuf::from(home));
        assert!(paths.search_path.is_none() && paths.shell_env.is_none());
    }

    #[test]
    fn env_names_include_the_login_shell() {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(dir.path());
        paths.shell_env = Some(crate::detect::ShellEnv::default());
        // Una variable cualquiera del proceso (en Windows puede no haber `HOME`).
        let any = std::env::vars_os()
            .find_map(|(name, _)| name.into_string().ok())
            .unwrap();
        assert!(paths.env_names().contains(&any));
        paths.search_path = Some(OsString::from("/solo/esta"));
        assert_eq!(paths.search_path(), Some(OsString::from("/solo/esta")));
    }

    #[test]
    fn corporate_dir_follows_settings_and_legacy_policy() {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(dir.path());
        assert_eq!(
            paths.corporate_dir(),
            paths.corporate_root().join(".ninguno")
        );
        std::fs::create_dir_all(paths.corporate_root()).unwrap();
        std::fs::write(paths.corporate_root().join("policy.toml"), "schema = 1\n").unwrap();
        assert_eq!(paths.corporate_dir(), paths.corporate_root());
        std::fs::write(paths.settings_file(), "active_corporate = \"../fuera\"\n").unwrap();
        assert_eq!(paths.active_corporate(), None, "se ignoran ids peligrosos");
        std::fs::write(paths.settings_file(), "active_corporate = \"acme\"\n").unwrap();
        assert_eq!(paths.corporate_dir(), paths.corporate_root().join("acme"));
        assert_eq!(
            paths.corporate_policy(),
            paths.corporate_root().join("acme/policy.toml")
        );
    }
}
