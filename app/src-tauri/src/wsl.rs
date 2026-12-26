//! Puente WSL (spec 21, «Puente WSL»): la app de Windows gestiona cada distribución de WSL2
//! como un entorno propio a través del CLI `reins` de Linux que lleva dentro.
//!
//! Todo pasa por `wsl.exe` (inyectable, para probarlo con uno falso):
//!
//! 1. **Descubrir:** `wsl.exe --list --verbose` (texto UTF-16LE) da las distribuciones con su
//!    estado y su versión de WSL; solo las de WSL2 se pueden gestionar.
//! 2. **Preparar:** `wsl.exe -d <distro> --exec sh -c …` lee la arquitectura (`uname -m`), la
//!    carpeta personal y la versión del CLI instalado en `~/.local/share/reins/bin/reins`. Si
//!    falta o no es la de la app, copia `reins-<arquitectura>-linux` de los recursos de la app
//!    (carpeta `wsl/` del directorio de recursos) por la entrada estándar, con permisos 0755.
//! 3. **Llamar:** `wsl.exe -d <distro> --exec <CLI> --login-env rpc` con la petición JSON por
//!    la entrada estándar; la respuesta es una línea `{ "ok": … }` o `{ "error": "…" }`.
//! 4. **Cancelar:** cerrar la entrada estándar del proceso (el CLI vigila su cierre).
//!
//! Se usa `--exec` (sin la shell por defecto de la distribución) para que los argumentos
//! lleguen tal cual: una ruta de Windows con barras invertidas o un JSON no pasan por una
//! segunda interpretación de la shell.
//!
//! El módulo se compila en todas las plataformas para poder probarlo; la app solo lo activa
//! en Windows ([`Bridge::system`]).

use reins_core::i18n::pick;
use reins_core::tr;
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{ChildStdin, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use serde_json::{Value, json};

/// Ruta del CLI dentro de la carpeta personal de la distribución.
pub const CLI_RELATIVE: &str = ".local/share/reins/bin/reins";

/// Variable que, en desarrollo, señala la carpeta con los binarios de Linux en lugar de los
/// recursos de la app.
pub const RESOURCES_OVERRIDE: &str = "REINS_WSL_DIR";

/// Versión que debe responder `reins --version` en la distribución: la de la app.
pub fn expected_version() -> String {
    format!("reins {}", env!("CARGO_PKG_VERSION"))
}

/// Una distribución de WSL, tal como la lista `wsl.exe --list --verbose`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Distro {
    /// Nombre (el de `wsl.exe -d`).
    pub name: String,
    /// Estado que informa WSL (`Running`, `Stopped`…, traducido según el idioma de Windows).
    pub state: String,
    /// Versión de WSL (1 o 2).
    pub version: u8,
}

/// Convierte la salida de `wsl.exe` en texto.
///
/// `wsl.exe` escribe en UTF-16LE (con o sin BOM) salvo si `WSL_UTF8=1`; se detecta por los
/// bytes nulos y, si no los hay, se lee como UTF-8.
pub fn decode(bytes: &[u8]) -> String {
    let utf16 = bytes.len() >= 2 && bytes.iter().skip(1).step_by(2).any(|b| *b == 0);
    if !utf16 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    String::from_utf16_lossy(&units)
        .trim_start_matches('\u{feff}')
        .to_string()
}

/// Lee la tabla de `wsl.exe --list --verbose`.
///
/// La primera línea es la cabecera (traducida según el idioma de Windows) y se descarta. En
/// cada fila, el asterisco marca la distribución por defecto; las dos últimas columnas son el
/// estado y la versión. Se omiten las filas ilegibles y las distribuciones internas de Docker
/// Desktop (`docker-desktop`, `docker-desktop-data`), que no son entornos de usuario.
pub fn parse_list(text: &str) -> Vec<Distro> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .skip(1)
        .filter_map(|line| {
            let line = line.trim().trim_start_matches('*').trim();
            let mut columns: Vec<&str> = line.split_whitespace().collect();
            let version = columns.pop()?.parse::<u8>().ok()?;
            let state = columns.pop()?.to_string();
            let name = columns.join(" ");
            (!name.is_empty()).then_some(Distro {
                name,
                state,
                version,
            })
        })
        .filter(|d| !d.name.starts_with("docker-desktop"))
        .collect()
}

/// Sufijo de los binarios de Linux para la salida de `uname -m`.
fn linux_target(machine: &str) -> Option<&'static str> {
    match machine {
        "x86_64" | "amd64" => Some("x86_64"),
        "aarch64" | "arm64" => Some("aarch64"),
        _ => None,
    }
}

/// Comprueba un nombre de distribución antes de pasarlo a `wsl.exe -d`.
///
/// # Errors
/// Se niega si está vacío, empieza por `-` (se leería como una opción) o tiene caracteres que
/// WSL no admite en un nombre.
pub fn check_distro(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    if valid {
        Ok(())
    } else {
        Err(tr!(
            "nombre de distribución de WSL no válido: «{name}»",
            "invalid WSL distribution name: “{name}”"
        ))
    }
}

/// Ruta de la distribución vista desde el Explorador de Windows:
/// `/home/u/x` → `\\wsl.localhost\<distro>\home\u\x`.
pub fn unc_path(distro: &str, path: &str) -> String {
    let inner = path.trim_start_matches('/').replace('/', "\\");
    format!("\\\\wsl.localhost\\{distro}\\{inner}")
}

/// Script de la terminal: arranca el agente en la shell de inicio del usuario (para que lo
/// encuentre aunque se instalara con npm, fnm o nvm) y, al salir, deja esa shell abierta.
///
/// Sin `;`: Windows Terminal lo trataría como separador de pestañas.
const TERMINAL_SCRIPT: &str =
    "s=${SHELL:-/bin/sh} && exec \"$s\" -ilc \"$1 || true && exec $s -il\"";

/// Script que informa de la arquitectura, la carpeta personal y la versión del CLI instalado
/// (vacía si no está o no responde), una por línea.
const PROBE_SCRIPT: &str = "uname -m; printf '%s\\n' \"$HOME\"; \"$HOME/.local/share/reins/bin/reins\" --version 2>/dev/null || true";

/// Script que instala el CLI leído de la entrada estándar: primero en un archivo temporal y
/// después con `mv`, para que un proceso que use el anterior no vea un binario a medias.
const INSTALL_SCRIPT: &str = "set -e; d=\"$HOME/.local/share/reins/bin\"; mkdir -p \"$d\"; cat > \"$d/reins.new\"; chmod 0755 \"$d/reins.new\"; mv -f \"$d/reins.new\" \"$d/reins\"";

/// Resultado del sondeo de una distribución.
struct Probe {
    machine: String,
    home: String,
    version: String,
}

/// Puente con las distribuciones de WSL: descubre, prepara el CLI, llama y cancela.
///
/// Admite varias llamadas a la vez (cada una es un proceso). Guarda qué distribuciones tienen
/// ya el CLI de la versión correcta, para comprobarlo una sola vez por sesión.
pub struct Bridge {
    /// Ejecutable de WSL (`wsl.exe`, o uno falso en las pruebas).
    program: OsString,
    /// Si la app ofrece entornos WSL (solo en Windows).
    enabled: bool,
    /// Carpeta con `reins-x86_64-linux` y `reins-aarch64-linux`.
    resources: OnceLock<PathBuf>,
    /// Distribución → ruta absoluta del CLI ya comprobado.
    prepared: Mutex<HashMap<String, String>>,
    /// Distribución → último error al prepararla.
    failures: Mutex<HashMap<String, String>>,
    /// Una sola preparación a la vez: dos llamadas simultáneas no copian el binario dos veces.
    install: Mutex<()>,
    /// Entradas estándar abiertas de las llamadas en curso (cerrarlas las cancela).
    running: Mutex<HashMap<u64, (String, ChildStdin)>>,
    /// Identificador de la siguiente llamada.
    next: AtomicU64,
    /// Cerrojo de escrituras al catálogo por distribución.
    locks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
}

/// Bloquea un mutex aunque un pánico anterior lo envenenara: los datos protegidos (mapas de
/// estado) siguen siendo coherentes.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Prepara una orden para que no abra una consola en Windows.
fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        /// `CREATE_NO_WINDOW`: el proceso hijo no abre su propia ventana de consola.
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Últimas líneas no vacías de un texto (para los mensajes de error).
fn tail(text: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(3);
    lines[start..].join(" · ")
}

impl Bridge {
    /// Puente de la app: `wsl.exe`, activo solo en Windows.
    pub fn system() -> Bridge {
        Bridge::new("wsl.exe", cfg!(windows))
    }

    /// Puente con un ejecutable de WSL concreto; `enabled` decide si se ofrecen entornos WSL.
    pub fn new(program: impl Into<OsString>, enabled: bool) -> Bridge {
        Bridge {
            program: program.into(),
            enabled,
            resources: OnceLock::new(),
            prepared: Mutex::default(),
            failures: Mutex::default(),
            install: Mutex::default(),
            running: Mutex::default(),
            next: AtomicU64::new(1),
            locks: Mutex::default(),
        }
    }

    /// Si la app ofrece entornos WSL.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    /// Fija la carpeta con los binarios de Linux (la primera vez; después se ignora).
    pub fn set_resources(&self, dir: PathBuf) {
        let _ = self.resources.set(dir);
    }

    /// Orden `wsl.exe <args>` sin consola.
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        quiet(&mut command);
        command
    }

    /// Orden `wsl.exe -d <distro> --exec <args>`.
    fn exec(&self, distro: &str, args: &[&OsStr]) -> Command {
        let mut command = self.command();
        command.arg("-d").arg(distro).arg("--exec").args(args);
        command
    }

    /// Ejecuta `command` con `input` en la entrada estándar y espera a que termine.
    ///
    /// # Errors
    /// Explica que WSL no está instalado si no existe el ejecutable, y devuelve el error del
    /// sistema si no se puede lanzar o escribir la entrada.
    fn run(&self, mut command: Command, input: &[u8]) -> Result<Output, String> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| self.spawn_error(&e))?;
        if let Some(mut stdin) = child.stdin.take() {
            // Si el proceso termina sin leerla (por ejemplo, la distribución no existe), la
            // tubería se rompe: el error útil es el del proceso, que se informa abajo.
            match stdin.write_all(input) {
                Err(e) if e.kind() != ErrorKind::BrokenPipe => {
                    return Err(tr!(
                        "no se pudo escribir en wsl.exe: {e}",
                        "could not write to wsl.exe: {e}"
                    ));
                }
                _ => {}
            }
        }
        child.wait_with_output().map_err(|e| {
            tr!(
                "wsl.exe terminó de forma inesperada: {e}",
                "wsl.exe ended unexpectedly: {e}"
            )
        })
    }

    /// Mensaje para un fallo al lanzar `wsl.exe`.
    fn spawn_error(&self, err: &std::io::Error) -> String {
        if err.kind() == ErrorKind::NotFound {
            pick(
                "WSL no está instalado: no se encuentra wsl.exe. Instálalo con «wsl --install» y \
             vuelve a abrir Reins.",
                "WSL is not installed: wsl.exe was not found. Install it with “wsl --install” \
                 and open Reins again.",
            )
            .to_string()
        } else {
            tr!(
                "no se pudo lanzar {}: {err}",
                "could not start {}: {err}",
                Path::new(&self.program).display()
            )
        }
    }

    /// Mensaje para un proceso que terminó con error.
    fn failed(&self, what: &str, distro: &str, output: &Output) -> String {
        let detail = tail(&format!(
            "{}\n{}",
            decode(&output.stderr),
            decode(&output.stdout)
        ));
        let code = output.status.code().map_or_else(
            || pick("sin código", "no code").to_string(),
            |c| c.to_string(),
        );
        if detail.is_empty() {
            tr!(
                "{what} en {distro} falló (código {code})",
                "{what} in {distro} failed (code {code})"
            )
        } else {
            tr!(
                "{what} en {distro} falló (código {code}): {detail}",
                "{what} in {distro} failed (code {code}): {detail}"
            )
        }
    }

    /// Distribuciones instaladas (vacío si la app no ofrece WSL).
    ///
    /// # Errors
    /// Devuelve el error de `wsl.exe` si no está instalado o no puede listar.
    pub fn distros(&self) -> Result<Vec<Distro>, String> {
        if !self.enabled {
            return Ok(Vec::new());
        }
        let mut command = self.command();
        command.args(["--list", "--verbose"]);
        let output = self.run(command, &[])?;
        if !output.status.success() {
            return Err(self.failed("wsl.exe --list", "WSL", &output));
        }
        Ok(parse_list(&decode(&output.stdout)))
    }

    /// Estado guardado de una distribución: si su CLI ya está comprobado y el último error al
    /// prepararla.
    pub fn readiness(&self, distro: &str) -> (bool, Option<String>) {
        let ready = lock(&self.prepared).contains_key(distro);
        (ready, lock(&self.failures).get(distro).cloned())
    }

    /// Sondea la distribución: arquitectura, carpeta personal y versión del CLI instalado.
    fn probe(&self, distro: &str) -> Result<Probe, String> {
        let command = self.exec(
            distro,
            &["sh".as_ref(), "-c".as_ref(), PROBE_SCRIPT.as_ref()],
        );
        let output = self.run(command, &[])?;
        if !output.status.success() {
            return Err(self.failed(pick("Comprobar Reins", "Checking Reins"), distro, &output));
        }
        let text = decode(&output.stdout);
        let mut lines = text.lines().map(str::trim);
        let machine = lines.next().unwrap_or_default().to_string();
        let home = lines.next().unwrap_or_default().to_string();
        let version = lines.next().unwrap_or_default().to_string();
        if !home.starts_with('/') {
            return Err(tr!(
                "no se pudo leer la carpeta personal de {distro} (respuesta: «{}»)",
                "could not read the home folder of {distro} (answer: “{}”)",
                tail(&text)
            ));
        }
        Ok(Probe {
            machine,
            home,
            version,
        })
    }

    /// Asegura que la distribución tiene el CLI de la versión de la app y devuelve si hubo que
    /// instalarlo o actualizarlo.
    ///
    /// # Errors
    /// Devuelve un error claro si WSL falla, la arquitectura no es compatible, el binario no
    /// está en los recursos de la app (por ejemplo, en desarrollo) o, tras copiarlo, no
    /// responde con la versión esperada. El error queda guardado para [`Bridge::readiness`].
    pub fn prepare(&self, distro: &str) -> Result<bool, String> {
        check_distro(distro)?;
        let _install = lock(&self.install);
        if lock(&self.prepared).contains_key(distro) {
            return Ok(false);
        }
        let result = self.install_if_needed(distro);
        let mut failures = lock(&self.failures);
        match &result {
            Ok((cli, _)) => {
                failures.remove(distro);
                lock(&self.prepared).insert(distro.to_string(), cli.clone());
            }
            Err(message) => {
                failures.insert(distro.to_string(), message.clone());
            }
        }
        result.map(|(_, installed)| installed)
    }

    /// Núcleo de [`Bridge::prepare`]: devuelve la ruta del CLI y si se instaló.
    fn install_if_needed(&self, distro: &str) -> Result<(String, bool), String> {
        let expected = expected_version();
        let probe = self.probe(distro)?;
        let cli = format!("{}/{CLI_RELATIVE}", probe.home.trim_end_matches('/'));
        if probe.version == expected {
            return Ok((cli, false));
        }
        let target = linux_target(&probe.machine).ok_or_else(|| {
            tr!(
                "{distro} usa la arquitectura «{}», y Reins solo trae el CLI de Linux para x86_64 \
                 y aarch64",
                "{distro} uses the architecture “{}”, and Reins only includes the Linux CLI \
                 for x86_64 and aarch64",
                probe.machine
            )
        })?;
        let name = format!("reins-{target}-linux");
        let binary = match self.resources.get() {
            Some(dir) => dir.join(&name),
            None => PathBuf::from("wsl").join(&name),
        };
        let bytes = std::fs::read(&binary).map_err(|_| {
            tr!(
                "falta el CLI de Linux ({name}) en los recursos de la app: {}. En desarrollo, \
                 compílalo para {target}-unknown-linux-musl y cópialo ahí, o indica su carpeta \
                 con {RESOURCES_OVERRIDE}.",
                "the Linux CLI ({name}) is missing from the app's resources: {}. In development, \
                 build it for {target}-unknown-linux-musl and copy it there, or set its folder \
                 with {RESOURCES_OVERRIDE}.",
                binary.display()
            )
        })?;
        let command = self.exec(
            distro,
            &["sh".as_ref(), "-c".as_ref(), INSTALL_SCRIPT.as_ref()],
        );
        let output = self.run(command, &bytes)?;
        if !output.status.success() {
            return Err(self.failed(pick("Instalar Reins", "Installing Reins"), distro, &output));
        }
        let after = self.probe(distro)?;
        if after.version != expected {
            return Err(tr!(
                "tras copiar el CLI en {distro}, «reins --version» respondió «{}» y se esperaba \
                 «{expected}»",
                "after copying the CLI to {distro}, “reins --version” answered “{}” and \
                 “{expected}” was expected",
                after.version
            ));
        }
        Ok((cli, true))
    }

    /// Ruta del CLI comprobado de la distribución, preparándola si hace falta.
    fn cli(&self, distro: &str) -> Result<String, String> {
        self.prepare(distro)?;
        lock(&self.prepared)
            .get(distro)
            .cloned()
            .ok_or_else(|| tr!("{distro} no está preparada", "{distro} is not prepared"))
    }

    /// Ejecuta `command` del despachador en la distribución con `reins --login-env rpc`.
    ///
    /// La entrada estándar del proceso queda abierta mientras dura la llamada:
    /// [`Bridge::cancel`] la cierra para cancelar.
    ///
    /// # Errors
    /// Devuelve el error del núcleo (`{ "error": … }`) tal cual, o uno que explica por qué no
    /// hubo respuesta (WSL, CLI ausente, salida ilegible). Si no hubo respuesta, la
    /// distribución se vuelve a comprobar en la siguiente llamada.
    pub fn call(&self, distro: &str, command: &str, args: Value) -> Result<Value, String> {
        let cli = self.cli(distro)?;
        let request = json!({ "command": command, "args": args });
        let mut process = self.exec(
            distro,
            &[cli.as_ref(), "--login-env".as_ref(), "rpc".as_ref()],
        );
        let mut child = process
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| self.spawn_error(&e))?;
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        if let Some(mut stdin) = child.stdin.take() {
            // Una tubería rota significa que el proceso ya terminó: su salida lo explica.
            let _ = writeln!(stdin, "{request}").and_then(|()| stdin.flush());
            lock(&self.running).insert(id, (distro.to_string(), stdin));
        }
        let output = child.wait_with_output();
        lock(&self.running).remove(&id);
        let output = output.map_err(|e| {
            tr!(
                "wsl.exe terminó de forma inesperada: {e}",
                "wsl.exe ended unexpectedly: {e}"
            )
        })?;
        let reply = decode(&output.stdout);
        let parsed = reply
            .lines()
            .find(|l| !l.trim().is_empty())
            .and_then(|line| serde_json::from_str::<Value>(line).ok());
        match parsed {
            Some(Value::Object(mut map)) if map.contains_key("ok") => {
                Ok(map.remove("ok").unwrap_or(Value::Null))
            }
            Some(Value::Object(map)) if map.get("error").is_some_and(Value::is_string) => Err(map
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()),
            _ => {
                lock(&self.prepared).remove(distro);
                Err(self.failed(&tr!("«{command}»", "“{command}”"), distro, &output))
            }
        }
    }

    /// Cancela las llamadas en curso de la distribución cerrando su entrada estándar.
    ///
    /// Devuelve cuántas había.
    pub fn cancel(&self, distro: &str) -> usize {
        let mut running = lock(&self.running);
        let before = running.len();
        running.retain(|_, (d, _)| d != distro);
        before - running.len()
    }

    /// Cerrojo de escrituras al catálogo de la distribución (como `AppState::exclusive`).
    pub fn catalog_lock(&self, distro: &str) -> Arc<Mutex<()>> {
        lock(&self.locks)
            .entry(distro.to_string())
            .or_default()
            .clone()
    }

    /// Traduce una ruta de Windows (elegida con un diálogo) a la de la distribución con
    /// `wslpath -a`: `C:\Users\u\a.reins` → `/mnt/c/Users/u/a.reins`. Una ruta de la propia
    /// distribución (`\\wsl.localhost\<distro>\…` o `/…`) queda como su ruta de Linux.
    ///
    /// # Errors
    /// Devuelve el error de `wslpath`, por ejemplo si la unidad no está montada en `/mnt`.
    pub fn host_path(&self, distro: &str, path: &str) -> Result<String, String> {
        check_distro(distro)?;
        let command = self.exec(distro, &["wslpath".as_ref(), "-a".as_ref(), path.as_ref()]);
        let output = self.run(command, &[])?;
        let translated = decode(&output.stdout).trim().to_string();
        if !output.status.success() || translated.is_empty() {
            return Err(tr!(
                "{} (¿está montada la unidad en /mnt?)",
                "{} (is the drive mounted in /mnt?)",
                self.failed(
                    &tr!("Traducir «{path}»", "Translating “{path}”"),
                    distro,
                    &output
                )
            ));
        }
        Ok(translated)
    }

    /// Clientes instalados en la distribución (`reins --login-env --json detect`): la
    /// detección del núcleo con el entorno de la shell de inicio.
    ///
    /// # Errors
    /// Devuelve el error de la preparación o de la detección.
    pub fn detections(&self, distro: &str) -> Result<Vec<Value>, String> {
        let cli = self.cli(distro)?;
        let command = self.exec(
            distro,
            &[
                cli.as_ref(),
                "--login-env".as_ref(),
                "--json".as_ref(),
                "detect".as_ref(),
            ],
        );
        let output = self.run(command, &[])?;
        if !output.status.success() {
            return Err(self.failed(
                pick("Detectar los clientes", "Detecting the clients"),
                distro,
                &output,
            ));
        }
        match serde_json::from_slice::<Value>(&output.stdout) {
            Ok(Value::Array(list)) => Ok(list),
            _ => Err(tr!(
                "la detección en {distro} devolvió una respuesta ilegible: {}",
                "detection in {distro} returned an unreadable answer: {}",
                tail(&decode(&output.stdout))
            )),
        }
    }

    /// Orden que muestra una ruta de la distribución en el Explorador de Windows.
    pub fn reveal_command(&self, distro: &str, path: &str) -> Command {
        let mut command = Command::new("explorer.exe");
        quiet(&mut command);
        command.arg(format!("/select,{}", unc_path(distro, path)));
        command
    }

    /// Orden que abre una terminal en `dir` de la distribución con `agent` (`claude` o
    /// `codex`) en la shell de inicio; en Windows Terminal si se indica `wt`.
    pub fn terminal_command(
        &self,
        distro: &str,
        agent: &str,
        dir: &str,
        wt: Option<&Path>,
    ) -> Command {
        let wsl_args: Vec<&OsStr> = vec![
            "-d".as_ref(),
            distro.as_ref(),
            "--cd".as_ref(),
            dir.as_ref(),
            "--exec".as_ref(),
            "sh".as_ref(),
            "-c".as_ref(),
            TERMINAL_SCRIPT.as_ref(),
            "reins".as_ref(),
            agent.as_ref(),
        ];
        match wt {
            Some(wt) => {
                let mut command = Command::new(wt);
                command.arg(&self.program).args(wsl_args);
                command
            }
            None => {
                // Sin `cmd /c start`: cmd interpretaría `&&` del script. La consola propia la
                // pide la marca `CREATE_NEW_CONSOLE`.
                let mut command = Command::new(&self.program);
                command.args(wsl_args);
                #[cfg(windows)]
                {
                    use std::os::windows::process::CommandExt;
                    /// `CREATE_NEW_CONSOLE`: el proceso abre su propia ventana de consola.
                    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
                    command.creation_flags(CREATE_NEW_CONSOLE);
                }
                command
            }
        }
    }
}

/// Windows Terminal (`wt.exe`) si está en el `PATH`.
pub fn windows_terminal(path_var: Option<&OsStr>) -> Option<PathBuf> {
    std::env::split_paths(path_var?)
        .map(|dir| dir.join("wt.exe"))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texto codificado como lo escribe `wsl.exe`: UTF-16LE con BOM.
    fn utf16(text: &str) -> Vec<u8> {
        std::iter::once(0xfeff_u16)
            .chain(text.encode_utf16())
            .flat_map(u16::to_le_bytes)
            .collect()
    }

    #[test]
    fn decodes_utf16_and_utf8_output() {
        assert_eq!(decode(&utf16("Ubuntu\r\n")), "Ubuntu\r\n");
        assert_eq!(decode("Ubuntu\n".as_bytes()), "Ubuntu\n");
        assert_eq!(decode(b""), "");
    }

    #[test]
    fn parses_the_verbose_list() {
        let text = "  NAME                   STATE           VERSION\r\n\
                    * Ubuntu                 Running         2\r\n\
                    \r\n\
                      Debian                 Stopped         1\r\n\
                      docker-desktop         Stopped         2\r\n\
                      Ubuntu-24.04           Detenido        2\r\n\
                      basura\r\n";
        let list = parse_list(text);
        let names: Vec<(&str, u8)> = list.iter().map(|d| (d.name.as_str(), d.version)).collect();
        assert_eq!(
            names,
            vec![("Ubuntu", 2), ("Debian", 1), ("Ubuntu-24.04", 2)]
        );
        assert_eq!(list[0].state, "Running");
        assert!(parse_list("").is_empty());
    }

    #[test]
    fn maps_architectures_and_checks_names() {
        assert_eq!(linux_target("x86_64"), Some("x86_64"));
        assert_eq!(linux_target("arm64"), Some("aarch64"));
        assert_eq!(linux_target("riscv64"), None);
        assert!(check_distro("Ubuntu-24.04").is_ok());
        for bad in ["", "-d", "Ubuntu;rm", "a b"] {
            assert!(check_distro(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn builds_explorer_and_terminal_commands() {
        assert_eq!(
            unc_path("Ubuntu", "/home/ana/.config/reins"),
            r"\\wsl.localhost\Ubuntu\home\ana\.config\reins"
        );
        let bridge = Bridge::system();
        let reveal = bridge.reveal_command("Ubuntu", "/home/ana");
        assert_eq!(reveal.get_program(), "explorer.exe");
        let args: Vec<_> = reveal.get_args().collect();
        assert_eq!(args, [r"/select,\\wsl.localhost\Ubuntu\home\ana"]);

        let plain = bridge.terminal_command("Ubuntu", "codex", "/home/ana/web", None);
        assert_eq!(plain.get_program(), "wsl.exe");
        let args: Vec<_> = plain.get_args().map(|a| a.to_string_lossy()).collect();
        assert_eq!(&args[..4], ["-d", "Ubuntu", "--cd", "/home/ana/web"]);
        assert_eq!(args.last().map(|a| a.as_ref()), Some("codex"));
        assert!(!TERMINAL_SCRIPT.contains(';'));

        let wt =
            bridge.terminal_command("Ubuntu", "claude", "/home/ana", Some(Path::new("wt.exe")));
        assert_eq!(wt.get_program(), "wt.exe");
        assert_eq!(wt.get_args().next().unwrap(), "wsl.exe");
    }

    #[test]
    fn finds_windows_terminal_in_the_path() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(windows_terminal(None), None);
        assert_eq!(windows_terminal(Some(dir.path().as_os_str())), None);
        std::fs::write(dir.path().join("wt.exe"), "").unwrap();
        assert_eq!(
            windows_terminal(Some(dir.path().as_os_str())),
            Some(dir.path().join("wt.exe"))
        );
    }

    #[test]
    fn a_disabled_bridge_lists_nothing() {
        let bridge = Bridge::new("no-existe-wsl", false);
        assert!(!bridge.enabled());
        assert_eq!(bridge.distros(), Ok(Vec::new()));
        assert_eq!(bridge.readiness("Ubuntu"), (false, None));
        assert_eq!(bridge.cancel("Ubuntu"), 0);
    }

    #[test]
    fn a_missing_wsl_is_explained() {
        let bridge = Bridge::new("/no/existe/wsl.exe", true);
        let err = bridge.distros().unwrap_err();
        assert!(err.contains("WSL no está instalado"), "{err}");
        let err = bridge.prepare("Ubuntu").unwrap_err();
        assert!(err.contains("WSL no está instalado"), "{err}");
        assert_eq!(bridge.readiness("Ubuntu").1, Some(err));
        assert!(bridge.prepare("-x").is_err());
        assert!(bridge.host_path("Ubuntu", r"C:\x").is_err());
        assert!(bridge.call("Ubuntu", "get_status", Value::Null).is_err());
        assert!(bridge.detections("Ubuntu").is_err());
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\n\nb\nc\nd\n"), "b · c · d");
        assert_eq!(tail(""), "");
    }
}
