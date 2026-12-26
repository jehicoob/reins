//! «Abrir en terminal»: abre la terminal del sistema en una carpeta con Claude Code o
//! Codex ya arrancado, para quien quiera usar el CLI directamente.
//!
//! Reins no controla esa sesión: solo la lanza. Ver `docs/spec/14-mapa-y-pruebas.md`.

use crate::tr;
use std::path::Path;
use std::process::Command;

use crate::agent::AgentCommand;
use crate::error::{Error, Result};
use crate::layer::Provider;
use crate::paths::Paths;

/// Comillas simples de shell POSIX: `it's` → `'it'\''s'`.
fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// Cadena de AppleScript entre comillas dobles.
fn applescript_string(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Línea de shell que entra en `dir` y arranca `binary`.
fn shell_line(dir: &Path, binary: &Path) -> String {
    format!(
        "cd {} && {}",
        shell_quote(&dir.to_string_lossy()),
        shell_quote(&binary.to_string_lossy())
    )
}

/// Abre la terminal en `dir` con el CLI de `provider`.
///
/// # Errors
/// Se niega si la carpeta no existe o el CLI no está instalado; devuelve error si no se
/// puede lanzar la terminal.
pub fn open(paths: &Paths, provider: Provider, dir: &Path) -> Result<()> {
    launch(
        command_for(paths, provider, dir, std::env::consts::OS)?,
        dir,
    )
}

/// Orden que abre la terminal del sistema `os` (un valor de `std::env::consts::OS`) en
/// `dir` con el CLI de `provider`, sin lanzarla.
///
/// Separada de [`open`] para poder comprobar en las pruebas la orden de cada sistema sin
/// abrir ninguna ventana.
///
/// # Errors
/// Se niega si la carpeta no existe o el CLI no está instalado.
fn command_for(paths: &Paths, provider: Provider, dir: &Path, os: &str) -> Result<Command> {
    if !dir.is_dir() {
        return Err(Error::Refused(tr!(
            "{} no es una carpeta",
            "{} is not a folder",
            dir.display()
        )));
    }
    let agent = AgentCommand::locate(provider, paths)?;
    let line = shell_line(dir, &agent.binary);
    let command = match os {
        "macos" => {
            let script = format!(
                "tell application \"Terminal\"\nactivate\ndo script {}\nend tell",
                applescript_string(&line)
            );
            let mut c = Command::new("osascript");
            c.arg("-e").arg(script);
            c
        }
        "windows" => {
            let mut c = Command::new("cmd");
            c.args(["/c", "start", "", "cmd", "/k"])
                .arg(&agent.binary)
                .current_dir(dir);
            c
        }
        _ => {
            let mut c = Command::new("x-terminal-emulator");
            c.args(["-e", "sh", "-c"])
                .arg(format!("{line}; exec \"${{SHELL:-sh}}\""));
            c
        }
    };
    Ok(command)
}

/// Lanza la orden sin esperar a que termine: la sesión de la terminal no es de Reins.
///
/// # Errors
/// Devuelve error si no se puede lanzar.
fn launch(mut command: Command, dir: &Path) -> Result<()> {
    command.spawn().map(|_| ()).map_err(|e| Error::io(dir, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_paths_for_shell_and_applescript() {
        let line = shell_line(Path::new("/tmp/it's here"), Path::new("/usr/bin/claude"));
        assert_eq!(line, r"cd '/tmp/it'\''s here' && '/usr/bin/claude'");
        assert_eq!(applescript_string(r#"a "b" \c"#), r#""a \"b\" \\c""#);
    }

    #[test]
    fn refuses_missing_folder() {
        let paths = Paths::for_home(Path::new("/no/existe"));
        let err = open(&paths, Provider::Claude, Path::new("/no/existe/reins")).unwrap_err();
        assert!(err.to_string().contains("no es una carpeta"), "{err}");
    }

    #[test]
    fn refuses_when_cli_is_not_installed() {
        let home = tempfile::tempdir().unwrap();
        let empty = home.path().join("bin");
        std::fs::create_dir_all(&empty).unwrap();
        let mut paths = Paths::for_home(home.path());
        paths.search_path = Some(empty.into_os_string());
        // La carpeta existe, pero no hay `codex` en el PATH de búsqueda: no se lanza nada.
        let err = open(&paths, Provider::Codex, home.path()).unwrap_err();
        assert!(err.to_string().contains("codex no está instalado"), "{err}");
    }

    /// Carpeta personal temporal con un `claude` falso en el PATH de búsqueda.
    fn sandbox_with_cli() -> (tempfile::TempDir, Paths, std::path::PathBuf) {
        let home = tempfile::tempdir().unwrap();
        let bin_dir = home.path().join("bin");
        let bin = crate::testutil::fake_bin(&bin_dir, "claude", "exit 0", "exit /b 0");
        let mut paths = Paths::for_home(home.path());
        paths.search_path = Some(bin_dir.into_os_string());
        (home, paths, bin)
    }

    fn args_of(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn builds_terminal_command_for_each_system() {
        let (home, paths, bin) = sandbox_with_cli();
        let dir = home.path();
        let line = shell_line(dir, &bin);

        let mac = command_for(&paths, Provider::Claude, dir, "macos").unwrap();
        assert_eq!(mac.get_program(), "osascript");
        let args = args_of(&mac);
        assert_eq!(args[0], "-e");
        assert_eq!(
            args[1],
            format!(
                "tell application \"Terminal\"\nactivate\ndo script {}\nend tell",
                applescript_string(&line)
            )
        );

        let windows = command_for(&paths, Provider::Claude, dir, "windows").unwrap();
        assert_eq!(windows.get_program(), "cmd");
        assert_eq!(
            args_of(&windows),
            vec![
                "/c".to_string(),
                "start".into(),
                String::new(),
                "cmd".into(),
                "/k".into(),
                bin.to_string_lossy().into_owned(),
            ]
        );
        assert_eq!(windows.get_current_dir(), Some(dir));

        let linux = command_for(&paths, Provider::Claude, dir, "linux").unwrap();
        assert_eq!(linux.get_program(), "x-terminal-emulator");
        assert_eq!(
            args_of(&linux),
            vec![
                "-e".to_string(),
                "sh".into(),
                "-c".into(),
                format!("{line}; exec \"${{SHELL:-sh}}\""),
            ]
        );
    }

    #[test]
    fn launch_reports_spawn_errors() {
        let dir = tempfile::tempdir().unwrap();
        // Una orden que termina sin abrir ninguna ventana: solo comprueba que se lanza.
        #[cfg(unix)]
        let quiet = Command::new("/usr/bin/true");
        #[cfg(windows)]
        let quiet = {
            let mut c = Command::new("cmd");
            c.args(["/d", "/c", "exit", "0"]);
            c
        };
        assert!(launch(quiet, dir.path()).is_ok());
        let missing = dir.path().join("no-existe");
        let err = launch(Command::new(&missing), dir.path()).unwrap_err();
        assert!(
            err.to_string().contains(&*dir.path().to_string_lossy()),
            "{err}"
        );
    }
}
