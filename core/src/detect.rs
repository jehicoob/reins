//! Detección de providers instalados: binario en el `PATH`, versión y carpeta.
//!
//! También calcula el `PATH` de búsqueda de la aplicación de escritorio, que desde el Dock
//! no hereda el de la terminal (ver `docs/spec/01-capacidades.md`, «Detección de clientes»).
//! Eso es propio de macOS y Linux: en Windows la app usa el entorno del proceso y la búsqueda
//! respeta `PATHEXT` (`docs/spec/21-windows-y-wsl.md`).

use std::ffi::{OsStr, OsString};
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::layer::Provider;
use crate::paths::Paths;

/// Tiempo máximo para `<binario> --version`.
const VERSION_TIMEOUT: Duration = Duration::from_secs(5);

/// Tiempo máximo para leer el `PATH` de la shell de inicio.
#[cfg(unix)]
const SHELL_TIMEOUT: Duration = Duration::from_secs(3);

/// Marca que delimita el entorno en la salida de la shell: los archivos de inicio pueden
/// imprimir otras cosas antes o después.
#[cfg(unix)]
const PATH_MARK: &str = "__REINS_PATH__";

/// Resultado de detectar un provider.
#[derive(Debug, Clone, Serialize)]
pub struct Detection {
    /// Provider.
    pub provider: Provider,
    /// Ruta del ejecutable, si está en el `PATH`.
    pub binary: Option<PathBuf>,
    /// Primera línea de `--version`, si respondió a tiempo.
    pub version: Option<String>,
    /// Carpeta de configuración esperada.
    pub config_dir: PathBuf,
    /// Si esa carpeta existe.
    pub config_dir_exists: bool,
}

impl Detection {
    /// Se considera detectado si hay binario o carpeta de configuración.
    pub fn detected(&self) -> bool {
        self.binary.is_some() || self.config_dir_exists
    }
}

/// Detecta todos los providers con el `PATH` de búsqueda de `paths`.
pub fn detect(paths: &Paths) -> Vec<Detection> {
    detect_with_path(paths, paths.search_path())
}

/// Igual que [`detect`] pero con un `PATH` explícito (útil en pruebas).
pub fn detect_with_path(paths: &Paths, path_var: Option<OsString>) -> Vec<Detection> {
    Provider::ALL
        .iter()
        .map(|&provider| {
            let (binary_name, config_dir) = match provider {
                Provider::Claude => ("claude", paths.claude_dir.clone()),
                Provider::Codex => ("codex", paths.codex_dir.clone()),
            };
            let binary = find_in_path(binary_name, path_var.as_ref());
            let version = binary
                .as_deref()
                .and_then(|b| read_version(b, path_var.as_ref()));
            Detection {
                provider,
                binary,
                version,
                config_dir_exists: config_dir.is_dir(),
                config_dir,
            }
        })
        .collect()
}

/// Busca un ejecutable por nombre en las carpetas del `PATH`.
///
/// En Windows prueba, carpeta a carpeta, el nombre con cada extensión de `PATHEXT` que se
/// puede lanzar directamente (`.com`, `.exe`, `.bat`, `.cmd`), en el orden de `PATHEXT`; el
/// nombre sin extensión no cuenta (npm deja junto a `claude.cmd` un script `claude` para
/// shells de Unix que Windows no sabe ejecutar).
///
/// Un `.cmd` o `.bat` encontrado se lanza con [`Command::new`] sin envolverlo: la biblioteca
/// estándar ya lo ejecuta en Windows con `cmd.exe /e:ON /v:OFF /d /c` y escapa cada argumento
/// para `cmd` (corrección del CVE-2024-24576). Envolverlo a mano en `cmd.exe /d /c` perdería
/// ese escapado.
pub fn find_in_path(name: &str, path_var: Option<&OsString>) -> Option<PathBuf> {
    let path_var = path_var?;
    let names = executable_names(name);
    std::env::split_paths(path_var)
        .flat_map(|dir| names.iter().map(move |n| dir.join(n)))
        .find(|candidate| is_executable(candidate))
}

/// Nombres de archivo con los que se busca un ejecutable en este sistema.
fn executable_names(name: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        windows_names(name, std::env::var_os("PATHEXT").as_deref())
    }
    #[cfg(not(windows))]
    {
        vec![name.to_string()]
    }
}

/// Extensiones que Windows lanza directamente (el resto de `PATHEXT`, como `.ps1` o `.js`,
/// necesita un intérprete).
const LAUNCHABLE: [&str; 4] = [".com", ".exe", ".bat", ".cmd"];

/// `PATHEXT` por defecto de Windows, para cuando la variable falta o no sirve.
const DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// Nombres candidatos en Windows: `name` con cada extensión lanzable de `pathext`, o `name`
/// tal cual si ya termina en una de ellas. Es una función pura para probarla en cualquier
/// sistema.
#[cfg_attr(not(windows), allow(dead_code))]
fn windows_names(name: &str, pathext: Option<&OsStr>) -> Vec<String> {
    let usable = |list: &str| -> Vec<String> {
        list.split(';')
            .map(|ext| ext.trim().to_ascii_lowercase())
            .filter(|ext| LAUNCHABLE.contains(&ext.as_str()))
            .collect()
    };
    let mut extensions = pathext
        .and_then(OsStr::to_str)
        .map(usable)
        .unwrap_or_default();
    if extensions.is_empty() {
        extensions = usable(DEFAULT_PATHEXT);
    }
    let lower = name.to_ascii_lowercase();
    if extensions.iter().any(|ext| lower.ends_with(ext.as_str())) {
        return vec![name.to_string()];
    }
    let mut names: Vec<String> = Vec::new();
    for ext in extensions {
        let candidate = format!("{name}{ext}");
        if !names.contains(&candidate) {
            names.push(candidate);
        }
    }
    names
}

/// `true` si la ruta es un archivo ejecutable: en Unix, con algún permiso de ejecución; en
/// Windows basta con que sea un archivo (la extensión ya se eligió con `PATHEXT`).
fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        meta.is_file()
    }
}

/// Ejecuta `<binario> --version` con límite de tiempo y devuelve la primera línea.
///
/// Si el proceso no termina a tiempo se detiene y se devuelve `None`: la detección no
/// debe bloquear la aplicación por un binario que no responde.
fn read_version(binary: &Path, path_var: Option<&OsString>) -> Option<String> {
    let mut command = Command::new(binary);
    command.arg("--version");
    if let Some(path_var) = path_var {
        command.env("PATH", path_var);
    }
    String::from_utf8_lossy(&output_with_timeout(command, VERSION_TIMEOUT)?)
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_string)
}

/// Ejecuta `command` sin entrada y devuelve su salida estándar si termina en `timeout`.
///
/// Si no termina a tiempo, detiene el proceso y devuelve `None`. Solo sirve para salidas
/// cortas: la salida se lee al terminar el proceso.
pub(crate) fn output_with_timeout(mut command: Command, timeout: Duration) -> Option<Vec<u8>> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = crate::fsutil::spawn_retrying(&mut command).ok()?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(50));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut output = Vec::new();
    child.stdout.take()?.read_to_end(&mut output).ok()?;
    Some(output)
}

/// Entorno de la shell de inicio del usuario: nombres y valores de sus variables.
///
/// Contiene secretos (tokens de los MCP, claves): nunca se serializa, y su `Debug` solo
/// cuenta las variables. Reins lo usa para lanzar los agentes como si se abrieran desde la
/// terminal y para saber qué variables están definidas.
#[derive(Clone, Default)]
pub struct ShellEnv(Vec<(OsString, OsString)>);

impl std::fmt::Debug for ShellEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ShellEnv({} variables)", self.0.len())
    }
}

impl ShellEnv {
    /// Variables que no tiene sentido pasar a otro proceso: dependen de la shell que las leyó.
    const SKIPPED: [&'static str; 5] = ["PWD", "OLDPWD", "SHLVL", "_", "PATH"];

    /// Variables para lanzar un proceso (sin `PATH`, que se pasa aparte ya combinado).
    pub fn vars(&self) -> impl Iterator<Item = (&OsString, &OsString)> {
        self.0
            .iter()
            .filter(|(k, _)| !Self::SKIPPED.iter().any(|s| k == s))
            .map(|(k, v)| (k, v))
    }

    /// Nombres de todas las variables definidas.
    pub fn names(&self) -> impl Iterator<Item = &OsString> {
        self.0.iter().map(|(k, _)| k)
    }

    /// Valor de una variable.
    pub fn get(&self, name: &str) -> Option<&OsString> {
        self.0.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// Lee la salida de `env -0`: entradas `NOMBRE=valor` separadas por un byte nulo.
    #[cfg(unix)]
    fn parse(bytes: &[u8]) -> ShellEnv {
        use std::os::unix::ffi::OsStringExt;
        let vars = bytes
            .split(|b| *b == 0)
            .filter_map(|entry| {
                let eq = entry.iter().position(|b| *b == b'=')?;
                (eq > 0).then(|| {
                    (
                        OsString::from_vec(entry[..eq].to_vec()),
                        OsString::from_vec(entry[eq + 1..].to_vec()),
                    )
                })
            })
            .collect();
        ShellEnv(vars)
    }
}

/// Entorno con el que la aplicación de escritorio busca y lanza los agentes.
#[derive(Debug, Clone, Default)]
pub struct LaunchEnv {
    /// `PATH` de búsqueda combinado (ver [`app_launch_env`]).
    pub search_path: Option<OsString>,
    /// Entorno de la shell de inicio, si respondió a tiempo.
    pub shell: Option<ShellEnv>,
}

/// Entorno de lanzamiento de la aplicación de escritorio.
///
/// Desde el Dock, launchd da un `PATH` mínimo y ninguna variable de la shell. Se lee el
/// entorno de la shell de inicio del usuario (`$SHELL -ilc`, límite de 3 s) y el `PATH` de
/// búsqueda une, sin repetir carpetas, el de esa shell, el del proceso y las carpetas
/// habituales (`~/.local/bin`, `/opt/homebrew/bin`, `/usr/local/bin`).
///
/// Solo existe en macOS y Linux: en Windows la app usa el entorno del proceso.
#[cfg(unix)]
pub fn app_launch_env(home: &Path) -> LaunchEnv {
    launch_env_from(home, std::env::var_os("SHELL"), std::env::var_os("PATH"))
}

/// Núcleo de [`app_launch_env`] con la shell y el `PATH` del proceso explícitos.
///
/// Existe para poder probarlo con una shell falsa: las pruebas no pueden cambiar las
/// variables del proceso (`set_var` exige `unsafe`) ni deben lanzar la shell real.
#[cfg(unix)]
fn launch_env_from(
    home: &Path,
    shell: Option<OsString>,
    process_path: Option<OsString>,
) -> LaunchEnv {
    let shell = shell
        .filter(|shell| !shell.is_empty())
        .and_then(|shell| login_shell_env(&shell, SHELL_TIMEOUT));
    let usual = [
        home.join(".local").join("bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ];
    let login_path = shell.as_ref().and_then(|env| env.get("PATH").cloned());
    LaunchEnv {
        search_path: merge_search_paths(&[login_path, process_path], &usual),
        shell,
    }
}

/// Lee el entorno que define `shell` como shell de inicio interactiva (`-ilc`).
///
/// Solo se toma lo que hay entre las marcas [`PATH_MARK`]: lo que impriman los archivos de
/// inicio se descarta. Devuelve `None` si la shell falla o no responde a tiempo.
#[cfg(unix)]
fn login_shell_env(shell: &std::ffi::OsStr, timeout: Duration) -> Option<ShellEnv> {
    let mut command = Command::new(shell);
    command.arg("-ilc").arg(format!(
        "printf '{PATH_MARK}'; env -0; printf '{PATH_MARK}'"
    ));
    let output = output_with_timeout(command, timeout)?;
    let env = ShellEnv::parse(between_marks(&output)?);
    (!env.0.is_empty()).then_some(env)
}

/// Bytes entre la primera pareja de [`PATH_MARK`], si no está vacía.
#[cfg(unix)]
fn between_marks(output: &[u8]) -> Option<&[u8]> {
    let mark = PATH_MARK.as_bytes();
    let find = |hay: &[u8]| hay.windows(mark.len()).position(|w| w == mark);
    let start = find(output)? + mark.len();
    let len = find(&output[start..])?;
    Some(&output[start..start + len]).filter(|inner| !inner.is_empty())
}

/// Une varios `PATH` y carpetas sueltas en orden, sin carpetas vacías ni repetidas.
#[cfg(unix)]
fn merge_search_paths(parts: &[Option<OsString>], extra: &[PathBuf]) -> Option<OsString> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    let candidates = parts
        .iter()
        .flatten()
        .flat_map(std::env::split_paths)
        .chain(extra.iter().cloned());
    for dir in candidates {
        if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    if dirs.is_empty() {
        return None;
    }
    std::env::join_paths(dirs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_config_dir_without_binary() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join(".codex")).unwrap();
        let paths = Paths::for_home(home.path());
        let found = detect_with_path(&paths, None);
        let codex = found
            .iter()
            .find(|d| d.provider == Provider::Codex)
            .unwrap();
        let claude = found
            .iter()
            .find(|d| d.provider == Provider::Claude)
            .unwrap();
        assert!(codex.detected());
        assert!(codex.binary.is_none());
        assert!(!claude.detected());
    }

    #[test]
    fn reads_version_from_fake_binary() {
        let bin_dir = tempfile::tempdir().unwrap();
        crate::testutil::fake_bin(
            bin_dir.path(),
            "claude",
            "echo '9.9.9 (Claude Code)'",
            "echo 9.9.9 (Claude Code)",
        );
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let found = detect_with_path(&paths, Some(bin_dir.path().as_os_str().to_owned()));
        let claude = found
            .iter()
            .find(|d| d.provider == Provider::Claude)
            .unwrap();
        assert_eq!(claude.version.as_deref(), Some("9.9.9 (Claude Code)"));
        assert!(claude.binary.as_ref().unwrap().starts_with(bin_dir.path()));
    }

    #[test]
    fn windows_names_follow_pathext_and_skip_scripts_without_extension() {
        let pathext = OsString::from(".COM;.EXE;.BAT;.CMD;.VBS;.PS1");
        assert_eq!(
            windows_names("claude", Some(&pathext)),
            vec!["claude.com", "claude.exe", "claude.bat", "claude.cmd"]
        );
        assert_eq!(
            windows_names("codex.EXE", Some(&pathext)),
            vec!["codex.EXE"],
            "con extensión lanzable se busca tal cual"
        );
        assert_eq!(
            windows_names("claude", Some(&OsString::from(".cmd;.CMD; .exe"))),
            vec!["claude.cmd", "claude.exe"],
            "sin repetir y sin espacios"
        );
        let default = vec!["claude.com", "claude.exe", "claude.bat", "claude.cmd"];
        assert_eq!(windows_names("claude", None), default);
        assert_eq!(
            windows_names("claude", Some(&OsString::from(".ps1;.js"))),
            default,
            "sin extensiones lanzables se usa la lista por defecto"
        );
    }

    #[cfg(windows)]
    #[test]
    fn finds_cmd_shims_and_ignores_unix_scripts() {
        let dir = tempfile::tempdir().unwrap();
        let path_var = dir.path().as_os_str().to_owned();
        // npm deja un script `sh` sin extensión junto al `.cmd`: no cuenta.
        std::fs::write(dir.path().join("claude"), "#!/bin/sh\necho no\n").unwrap();
        assert!(find_in_path("claude", Some(&path_var)).is_none());
        std::fs::write(dir.path().join("claude.cmd"), "@echo off\r\necho si\r\n").unwrap();
        let found = find_in_path("claude", Some(&path_var)).unwrap();
        assert!(found.to_string_lossy().ends_with("claude.cmd"), "{found:?}");
        assert_eq!(read_version(&found, None).as_deref(), Some("si"));
        std::fs::create_dir_all(dir.path().join("codex.exe")).unwrap();
        assert!(
            find_in_path("codex", Some(&path_var)).is_none(),
            "una carpeta no"
        );
    }

    #[cfg(unix)]
    #[test]
    fn merges_paths_in_order_without_duplicates() {
        let merged = merge_search_paths(
            &[
                Some(OsString::from("/a:/b")),
                None,
                Some(OsString::from("/b:/c::")),
            ],
            &[PathBuf::from("/a"), PathBuf::from("/d")],
        )
        .unwrap();
        assert_eq!(merged, OsString::from("/a:/b:/c:/d"));
        assert!(merge_search_paths(&[None], &[]).is_none());
    }

    #[cfg(unix)]
    #[test]
    fn takes_only_the_marked_part_from_noisy_output() {
        let noisy = format!("bienvenida\n{PATH_MARK}A=1{PATH_MARK}\nadiós");
        assert_eq!(between_marks(noisy.as_bytes()), Some(&b"A=1"[..]));
        assert_eq!(
            between_marks(format!("{PATH_MARK}{PATH_MARK}").as_bytes()),
            None
        );
        assert_eq!(between_marks(b"sin marcas"), None);
    }

    #[cfg(unix)]
    #[test]
    fn parses_env_and_hides_values_in_debug() {
        let env = ShellEnv::parse(b"TOKEN=secreto\0URL=a=b\0PWD=/tmp\0PATH=/x\0=raro\0");
        assert_eq!(env.get("URL"), Some(&OsString::from("a=b")));
        assert_eq!(env.get("PATH"), Some(&OsString::from("/x")));
        let passed: Vec<_> = env.vars().map(|(k, _)| k.clone()).collect();
        assert_eq!(passed, vec![OsString::from("TOKEN"), OsString::from("URL")]);
        let debug = format!("{env:?}");
        assert!(!debug.contains("secreto"), "{debug}");
    }

    #[cfg(unix)]
    #[test]
    fn reads_login_shell_env_and_gives_up_on_a_slow_shell() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // Una «shell» que ignora los argumentos, imprime ruido de inicio y el entorno marcado.
        let shell = dir.path().join("fake-shell");
        std::fs::write(
            &shell,
            format!("#!/bin/sh\necho 'Last login'\nprintf '{PATH_MARK}PATH=/opt/x/bin:/usr/bin\\000TOKEN=t\\000{PATH_MARK}'\n"),
        )
        .unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        let env = login_shell_env(shell.as_os_str(), Duration::from_secs(5)).unwrap();
        assert_eq!(
            env.get("PATH"),
            Some(&OsString::from("/opt/x/bin:/usr/bin"))
        );
        assert_eq!(env.get("TOKEN"), Some(&OsString::from("t")));
        let slow = dir.path().join("slow-shell");
        std::fs::write(&slow, "#!/bin/sh\nsleep 5\n").unwrap();
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = Instant::now();
        assert!(login_shell_env(slow.as_os_str(), Duration::from_millis(300)).is_none());
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[cfg(unix)]
    #[test]
    fn only_executable_files_count_as_binaries() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // Una carpeta con el nombre del binario y un archivo sin permiso de ejecución.
        std::fs::create_dir_all(dir.path().join("claude")).unwrap();
        let plain = dir.path().join("codex");
        std::fs::write(&plain, "#!/bin/sh\necho no\n").unwrap();
        std::fs::set_permissions(&plain, std::fs::Permissions::from_mode(0o644)).unwrap();
        let path_var = dir.path().as_os_str().to_owned();
        assert!(find_in_path("claude", Some(&path_var)).is_none());
        assert!(find_in_path("codex", Some(&path_var)).is_none());
        assert!(find_in_path("codex", None).is_none());
        assert!(!is_executable(&dir.path().join("no-existe")));
    }

    #[test]
    fn version_without_explicit_path_and_silent_binaries() {
        let dir = tempfile::tempdir().unwrap();
        let noisy = crate::testutil::fake_bin(
            dir.path(),
            "tool",
            "echo\necho '  1.2.3  '",
            "echo.\necho   1.2.3  ",
        );
        assert_eq!(read_version(&noisy, None).as_deref(), Some("1.2.3"));
        let silent = crate::testutil::fake_bin(dir.path(), "silent", "exit 0", "exit /b 0");
        assert_eq!(read_version(&silent, None), None);
        assert_eq!(read_version(&dir.path().join("no-existe"), None), None);
    }

    #[cfg(unix)]
    #[test]
    fn launch_env_merges_login_shell_process_and_usual_paths() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let shell = dir.path().join("fake-shell");
        std::fs::write(
            &shell,
            format!("#!/bin/sh\nprintf '{PATH_MARK}PATH=/login/bin\\000TOKEN=t\\000{PATH_MARK}'\n"),
        )
        .unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        let home = dir.path().join("home");
        let env = launch_env_from(
            &home,
            Some(shell.into_os_string()),
            Some(OsString::from("/proc/bin:/login/bin")),
        );
        let expected = std::env::join_paths([
            PathBuf::from("/login/bin"),
            PathBuf::from("/proc/bin"),
            home.join(".local").join("bin"),
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ])
        .unwrap();
        assert_eq!(env.search_path, Some(expected));
        let shell_env = env.shell.unwrap();
        let names: Vec<&OsString> = shell_env.names().collect();
        assert_eq!(
            names,
            vec![&OsString::from("PATH"), &OsString::from("TOKEN")]
        );

        // Sin shell (o con una vacía) solo quedan el PATH del proceso y las carpetas habituales.
        for shell in [None, Some(OsString::new())] {
            let env = launch_env_from(&home, shell, None);
            assert!(env.shell.is_none());
            let dirs: Vec<PathBuf> = std::env::split_paths(&env.search_path.unwrap()).collect();
            assert_eq!(dirs.len(), 3);
            assert_eq!(dirs[0], home.join(".local/bin"));
        }
    }
}
