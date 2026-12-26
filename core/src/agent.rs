//! Ejecución de un agente instalado (Claude Code o Codex) en modo no interactivo.
//!
//! El agente recibe el prompt por la entrada estándar, se ejecuta en una carpeta temporal
//! vacía y **sin herramientas**: solo devuelve texto. Nunca escribe configuración.
//! Ver `docs/spec/09-asistente.md`.

use crate::i18n::pick;
use crate::tr;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::detect::{ShellEnv, find_in_path};
use crate::error::{Error, Result};
use crate::fsutil::{canonical, read_optional, remove_dir_if_exists, unique_dir};
use crate::layer::Provider;
use crate::paths::Paths;

/// Esfuerzo de razonamiento de Codex en las llamadas del asistente (ver `run_in`).
const ASSIST_CODEX_EFFORT: &str = "model_reasoning_effort=\"medium\"";

/// Tiempo máximo por defecto de una llamada al agente.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(180);

/// Señal compartida para cancelar una ejecución en curso.
#[derive(Debug, Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    /// Pide cancelar la ejecución.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    /// `true` si se pidió cancelar.
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// Prepara la señal para una ejecución nueva.
    pub fn reset(&self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Cómo invocar a un agente concreto.
#[derive(Debug, Clone)]
pub struct AgentCommand {
    /// Provider.
    pub provider: Provider,
    /// Ejecutable.
    pub binary: PathBuf,
    /// `PATH` que recibe el proceso del agente; `None` hereda el de Reins.
    ///
    /// Un agente instalado como script (por ejemplo, de Node) necesita encontrar su
    /// intérprete aunque Reins se haya abierto desde el Dock.
    pub path_env: Option<OsString>,
    /// Entorno de la shell de inicio que recibe el proceso del agente, si se capturó: con él
    /// los MCP encuentran sus tokens aunque Reins se haya abierto desde el Dock.
    pub shell_env: Option<ShellEnv>,
}

impl AgentCommand {
    /// Busca el ejecutable del provider en el `PATH` de búsqueda de `paths`.
    ///
    /// # Errors
    /// Se niega si el agente no está instalado.
    pub fn locate(provider: Provider, paths: &Paths) -> Result<AgentCommand> {
        let name = match provider {
            Provider::Claude => "claude",
            Provider::Codex => "codex",
        };
        let path_env = paths.search_path.clone();
        let binary = find_in_path(name, paths.search_path().as_ref()).ok_or_else(|| {
            Error::Refused(tr!(
                "{} no está instalado o no está en el PATH",
                "{} is not installed or is not in the PATH",
                provider.id()
            ))
        })?;
        Ok(AgentCommand {
            provider,
            binary,
            path_env,
            shell_env: paths.shell_env.clone(),
        })
    }
}

/// Ejecuta el agente con un prompt y devuelve su respuesta de texto.
///
/// # Errors
/// Devuelve error si el proceso falla, si se cancela o si supera el tiempo.
pub fn run(
    agent: &AgentCommand,
    prompt: &str,
    paths: &Paths,
    timeout: Duration,
    cancel: &Cancel,
) -> Result<String> {
    std::fs::create_dir_all(paths.tmp_dir()).map_err(|e| Error::io(&paths.tmp_dir(), e))?;
    let workdir = unique_dir(&paths.tmp_dir(), "agent")?;
    // Ruta absoluta: el proceso se ejecuta dentro de esta carpeta y recibe rutas hacia ella.
    let workdir = canonical(&workdir).map_err(|e| Error::io(&workdir, e))?;
    let result = run_in(agent, prompt, &workdir, timeout, cancel, Mode::TextOnly);
    let _ = remove_dir_if_exists(&workdir);
    result
}

/// Opciones del asistente: leer la web y recibir imágenes. Sigue sin poder escribir ni
/// ejecutar órdenes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssistOptions {
    /// Permite leer páginas y buscar en la web (Claude: `WebFetch`/`WebSearch`; Codex:
    /// `--search`).
    pub web: bool,
    /// Imágenes adjuntas al mensaje.
    pub images: Vec<crate::media::Image>,
}

/// Como [`run`], con lectura web e imágenes. El agente solo puede leer páginas: no tiene
/// terminal ni edición, y trabaja en una carpeta temporal vacía.
///
/// # Errors
/// Igual que [`run`], y se niega si las imágenes no son válidas.
pub fn run_assist(
    agent: &AgentCommand,
    prompt: &str,
    options: &AssistOptions,
    paths: &Paths,
    timeout: Duration,
    cancel: &Cancel,
) -> Result<String> {
    crate::media::validate(&options.images)?;
    std::fs::create_dir_all(paths.tmp_dir()).map_err(|e| Error::io(&paths.tmp_dir(), e))?;
    let workdir = unique_dir(&paths.tmp_dir(), "assist")?;
    let workdir = canonical(&workdir).map_err(|e| Error::io(&workdir, e))?;
    let mode = Mode::Assist(options.clone());
    let result = run_in(agent, prompt, &workdir, timeout, cancel, mode);
    let _ = remove_dir_if_exists(&workdir);
    result
}

/// Ejecuta el agente con su configuración real cargada (skills, subagentes y MCP) para
/// que pueda describir lo que ve. Sigue sin poder escribir: Claude Code en modo `plan` y
/// Codex con el sandbox de solo lectura, en una carpeta temporal vacía.
///
/// # Errors
/// Igual que [`run`].
pub fn run_introspect(
    agent: &AgentCommand,
    prompt: &str,
    paths: &Paths,
    timeout: Duration,
    cancel: &Cancel,
) -> Result<String> {
    std::fs::create_dir_all(paths.tmp_dir()).map_err(|e| Error::io(&paths.tmp_dir(), e))?;
    let workdir = unique_dir(&paths.tmp_dir(), "verify")?;
    let workdir = canonical(&workdir).map_err(|e| Error::io(&workdir, e))?;
    let result = run_in(agent, prompt, &workdir, timeout, cancel, Mode::Introspect);
    let _ = remove_dir_if_exists(&workdir);
    result
}

/// Ejecuta el agente con su configuración real y devuelve la **salida en bruto** de
/// eventos (`stream-json` en Claude Code, `--json` en Codex), para pruebas que necesitan
/// ver qué herramientas usó (por ejemplo, en qué subagente delegó). Solo lectura, en una
/// carpeta temporal; `model` permite usar uno barato para la prueba.
///
/// # Errors
/// Igual que [`run`].
pub fn run_events(
    agent: &AgentCommand,
    prompt: &str,
    model: Option<&str>,
    paths: &Paths,
    timeout: Duration,
    cancel: &Cancel,
) -> Result<String> {
    std::fs::create_dir_all(paths.tmp_dir()).map_err(|e| Error::io(&paths.tmp_dir(), e))?;
    let workdir = unique_dir(&paths.tmp_dir(), "probe")?;
    let workdir = canonical(&workdir).map_err(|e| Error::io(&workdir, e))?;
    let mode = Mode::Events(model.map(str::to_string));
    let result = run_in(agent, prompt, &workdir, timeout, cancel, mode);
    let _ = remove_dir_if_exists(&workdir);
    result
}

/// Qué carga el agente en la ejecución.
#[derive(Clone, PartialEq, Eq)]
enum Mode {
    /// Sin herramientas ni MCP: solo devuelve texto.
    TextOnly,
    /// Con su configuración habitual, para que describa lo que tiene cargado.
    Introspect,
    /// Con su configuración habitual, devolviendo los eventos en bruto.
    Events(Option<String>),
    /// Asistente: solo lectura web (si se pide) e imágenes.
    Assist(AssistOptions),
}

fn run_in(
    agent: &AgentCommand,
    prompt: &str,
    workdir: &Path,
    timeout: Duration,
    cancel: &Cancel,
    mode: Mode,
) -> Result<String> {
    let last_message = workdir.join("last-message.txt");
    let mut command = Command::new(&agent.binary);
    command.current_dir(workdir);
    if let Some(shell_env) = &agent.shell_env {
        command.envs(shell_env.vars());
    }
    if let Some(path_env) = &agent.path_env {
        command.env("PATH", path_env);
    }
    // Lo que se escribe por la entrada estándar: el prompt o, con imágenes en Claude Code,
    // un mensaje `stream-json` con los bloques de imagen y el texto.
    let mut input = prompt.to_string();
    let mut streamed = false;
    match (&agent.provider, &mode) {
        (Provider::Claude, Mode::Assist(options)) => {
            command.args(["-p", "--strict-mcp-config", "--no-session-persistence"]);
            if options.web {
                command.args([
                    "--tools",
                    "WebFetch,WebSearch",
                    "--allowedTools",
                    "WebFetch",
                    "WebSearch",
                ]);
            } else {
                command.args(["--tools", ""]);
            }
            if options.images.is_empty() {
                command.args(["--output-format", "json"]);
            } else {
                command.args([
                    "--input-format",
                    "stream-json",
                    "--output-format",
                    "stream-json",
                    "--verbose",
                ]);
                let mut content: Vec<serde_json::Value> = options
                    .images
                    .iter()
                    .map(crate::media::Image::claude_block)
                    .collect();
                content.push(serde_json::json!({ "type": "text", "text": prompt }));
                input = format!(
                    "{}\n",
                    serde_json::json!({ "type": "user", "message": { "role": "user", "content": content } })
                );
                streamed = true;
            }
        }
        (Provider::Codex, Mode::Assist(options)) => {
            if options.web {
                command.arg("--search");
            }
            // El asistente es una conversación: con el esfuerzo máximo que algunas personas
            // configuran para trabajar, Codex supera el límite de tiempo (medido: más de
            // 180 s por respuesta con `xhigh`). Solo estas llamadas usan un esfuerzo medio;
            // la configuración del cliente no se toca.
            command.args(["-c", ASSIST_CODEX_EFFORT]);
            command
                .args([
                    "exec",
                    "--sandbox",
                    "read-only",
                    "--skip-git-repo-check",
                    "--ephemeral",
                    "-C",
                ])
                .arg(workdir)
                .arg("-o")
                .arg(&last_message)
                .arg("-");
            let files = crate::media::write_all(&options.images, workdir)?;
            if !files.is_empty() {
                command.arg("-i");
                command.args(&files);
            }
        }
        (Provider::Claude, Mode::Events(model)) => {
            command.args([
                "-p",
                "--output-format",
                "stream-json",
                "--verbose",
                "--permission-mode",
                "plan",
                "--no-session-persistence",
            ]);
            if let Some(model) = model {
                command.args(["--model", model]);
            }
        }
        (Provider::Codex, Mode::Events(model)) => {
            command.args([
                "exec",
                "--json",
                "--sandbox",
                "read-only",
                "--skip-git-repo-check",
                "--ephemeral",
            ]);
            if let Some(model) = model {
                command.args(["-m", model]);
            }
            command.arg("-C").arg(workdir).arg("-");
        }
        (Provider::Claude, Mode::Introspect) => {
            command.args([
                "-p",
                "--output-format",
                "json",
                "--permission-mode",
                "plan",
                "--no-session-persistence",
            ]);
        }
        (Provider::Claude, _) => {
            command.args([
                "-p",
                "--output-format",
                "json",
                "--tools",
                "",
                "--strict-mcp-config",
                "--no-session-persistence",
            ]);
        }
        (Provider::Codex, _) => {
            command
                .args([
                    "exec",
                    "--sandbox",
                    "read-only",
                    "--skip-git-repo-check",
                    "--ephemeral",
                    "-C",
                ])
                .arg(workdir)
                .arg("-o")
                .arg(&last_message)
                .arg("-");
        }
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child =
        crate::fsutil::spawn_retrying(&mut command).map_err(|e| Error::io(&agent.binary, e))?;

    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(input.as_bytes())
            .map_err(|e| Error::io(&agent.binary, e))?;
    }
    // Leer en hilos evita que el proceso se bloquee al llenar el búfer de la tubería.
    let stdout = child.stdout.take().map(reader_thread);
    let stderr = child.stderr.take().map(reader_thread);

    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| Error::io(&agent.binary, e))? {
            break status;
        }
        if cancel.is_cancelled() || started.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Refused(if cancel.is_cancelled() {
                pick("cancelado por el usuario", "cancelled by the user").into()
            } else {
                tr!(
                    "el agente no respondió en {} s",
                    "the agent did not answer in {} s",
                    timeout.as_secs()
                )
            }));
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let out = stdout.and_then(|h| h.join().ok()).unwrap_or_default();
    let err = stderr.and_then(|h| h.join().ok()).unwrap_or_default();
    if !status.success() {
        let detail: String = err.trim().chars().take(400).collect();
        return Err(Error::Refused(tr!(
            "{} terminó con error: {detail}",
            "{} ended with an error: {detail}",
            agent.provider.id()
        )));
    }
    if matches!(mode, Mode::Events(_)) {
        return Ok(out);
    }
    if streamed {
        // Con entrada `stream-json`, la respuesta final está en el evento `result`.
        let result = out
            .lines()
            .rev()
            .find(|l| l.contains("\"type\":\"result\""))
            .ok_or_else(|| {
                Error::Refused(
                    pick(
                        "Claude no devolvió un resultado",
                        "Claude did not return a result",
                    )
                    .into(),
                )
            })?;
        return claude_result(result);
    }
    match agent.provider {
        Provider::Claude => claude_result(&out),
        Provider::Codex => match read_optional(&last_message)? {
            Some(text) if !text.trim().is_empty() => Ok(text),
            _ => Ok(out),
        },
    }
}

fn reader_thread(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        let _ = pipe.read_to_string(&mut text);
        text
    })
}

/// Extrae `result` de la salida JSON de `claude -p --output-format json`.
fn claude_result(out: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(out.trim()).map_err(|e| {
        Error::Refused(tr!(
            "respuesta de Claude no reconocida: {e}",
            "Claude's answer was not recognized: {e}"
        ))
    })?;
    if value.get("is_error").and_then(|v| v.as_bool()) == Some(true) {
        let detail = value
            .get("result")
            .and_then(|v| v.as_str())
            .unwrap_or(pick("error desconocido", "unknown error"));
        return Err(Error::Refused(tr!(
            "Claude devolvió un error: {detail}",
            "Claude returned an error: {detail}"
        )));
    }
    value
        .get("result")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| {
            Error::Refused(
                pick(
                    "la respuesta de Claude no incluye `result`",
                    "Claude's answer does not include `result`",
                )
                .into(),
            )
        })
}

/// Extrae el primer objeto JSON de un texto (el agente puede añadir texto alrededor).
pub fn extract_json(text: &str) -> Option<serde_json::Value> {
    let fenced = fenced_block(text, "json");
    let candidates = fenced.into_iter().chain(std::iter::once(text.to_string()));
    for candidate in candidates {
        let (Some(start), Some(end)) = (candidate.find('{'), candidate.rfind('}')) else {
            continue;
        };
        if end > start
            && let Ok(value) = serde_json::from_str(&candidate[start..=end])
        {
            return Some(value);
        }
    }
    None
}

/// Contenido del primer bloque de código con ese lenguaje (```lang ... ```).
pub fn fenced_block(text: &str, lang: &str) -> Option<String> {
    let opener = format!("```{lang}");
    let start = text.find(&opener)? + opener.len();
    let rest = &text[start..];
    let rest = rest.strip_prefix('\n').unwrap_or(rest);
    let end = rest.find("```")?;
    Some(rest[..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_json_with_surrounding_text() {
        let value = extract_json("Aquí va:\n```json\n{\"a\": 1}\n```\nListo").unwrap();
        assert_eq!(value["a"], 1);
        assert_eq!(
            extract_json("prefijo {\"b\": true} sufijo").unwrap()["b"],
            true
        );
        assert!(extract_json("sin json").is_none());
    }

    #[test]
    fn parses_claude_json_output() {
        assert_eq!(
            claude_result(r#"{"type":"result","result":"hola","is_error":false}"#).unwrap(),
            "hola"
        );
        assert!(claude_result(r#"{"result":"fallo","is_error":true}"#).is_err());
    }

    #[test]
    fn runs_fake_agent_and_honours_timeout() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let answer = home.path().join("respuesta.json");
        std::fs::write(&answer, r#"{"result":"respuesta","is_error":false}"#).unwrap();
        // En Windows es `claude.cmd`: la biblioteca estándar lo lanza con `cmd.exe /d /c` y
        // escapa los argumentos (entre ellos `--tools ""`).
        let bin = crate::testutil::answering_bin(&home.path().join("bin"), "claude", &answer);
        let agent = AgentCommand {
            provider: Provider::Claude,
            binary: bin.clone(),
            path_env: None,
            shell_env: None,
        };
        let text = run(&agent, "hola", &paths, DEFAULT_TIMEOUT, &Cancel::default()).unwrap();
        assert_eq!(text, "respuesta");

        let slow = crate::testutil::fake_bin(
            &home.path().join("bin"),
            "lento",
            "sleep 5",
            &format!("{} -n 6 127.0.0.1 > nul", crate::testutil::PING),
        );
        let agent = AgentCommand {
            binary: slow,
            ..agent
        };
        let err = run(
            &agent,
            "hola",
            &paths,
            Duration::from_millis(300),
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("no respondió"));
    }

    #[test]
    fn cancel_flag_can_be_raised_and_reset() {
        let cancel = Cancel::default();
        let shared = cancel.clone();
        assert!(!cancel.is_cancelled());
        shared.cancel();
        assert!(cancel.is_cancelled(), "la señal se comparte entre clones");
        cancel.reset();
        assert!(!shared.is_cancelled());
    }

    #[test]
    fn claude_result_rejects_unexpected_output() {
        let err = claude_result("no es json").unwrap_err();
        assert!(err.to_string().contains("no reconocida"), "{err}");
        let err = claude_result(r#"{"type":"result"}"#).unwrap_err();
        assert!(err.to_string().contains("no incluye `result`"), "{err}");
        let err = claude_result(r#"{"is_error":true}"#).unwrap_err();
        assert!(err.to_string().contains("error desconocido"), "{err}");
        let err = claude_result(r#"{"result":"sin créditos","is_error":true}"#).unwrap_err();
        assert!(err.to_string().contains("sin créditos"), "{err}");
    }

    #[test]
    fn extract_json_falls_back_to_whole_text() {
        // El bloque ```json no tiene llaves: se busca en el texto completo.
        let value = extract_json("```json\nnada\n```\ny luego {\"a\": 2}").unwrap();
        assert_eq!(value["a"], 2);
        // Llaves en orden inverso: no hay objeto.
        assert!(extract_json("} y {").is_none());
        assert!(fenced_block("```toml\nsin cierre", "toml").is_none());
        assert!(fenced_block("sin bloque", "toml").is_none());
        assert_eq!(
            fenced_block("```toml schema = 1```", "toml").unwrap(),
            " schema = 1"
        );
    }

    /// Agente falso: un script que guarda sus argumentos y su entrada estándar y luego
    /// ejecuta `body`. Solo usa rutas absolutas y órdenes internas de `sh`, para no
    /// depender del `PATH` que reciba.
    #[cfg(unix)]
    struct Fake {
        home: tempfile::TempDir,
        paths: Paths,
        bin: PathBuf,
        args: PathBuf,
        stdin: PathBuf,
    }

    #[cfg(unix)]
    impl Fake {
        fn new(name: &str, body: &str) -> Fake {
            use std::os::unix::fs::PermissionsExt;
            let home = tempfile::tempdir().unwrap();
            let bin_dir = home.path().join("bin");
            std::fs::create_dir_all(&bin_dir).unwrap();
            let bin = bin_dir.join(name);
            let args = home.path().join("args.txt");
            let stdin = home.path().join("stdin.txt");
            let script = format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\n/bin/cat > '{}'\n{body}\n",
                args.display(),
                stdin.display()
            );
            std::fs::write(&bin, script).unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            let paths = Paths::for_home(home.path());
            Fake {
                home,
                paths,
                bin,
                args,
                stdin,
            }
        }

        fn agent(&self, provider: Provider) -> AgentCommand {
            AgentCommand {
                provider,
                binary: self.bin.clone(),
                path_env: None,
                shell_env: None,
            }
        }

        fn args(&self) -> Vec<String> {
            std::fs::read_to_string(&self.args)
                .unwrap()
                .lines()
                .map(str::to_string)
                .collect()
        }

        fn stdin(&self) -> String {
            std::fs::read_to_string(&self.stdin).unwrap()
        }

        /// Carpeta de trabajo que recibió el agente (argumento siguiente a `-C`).
        fn workdir(&self) -> String {
            let args = self.args();
            let i = args.iter().position(|a| a == "-C").unwrap();
            args[i + 1].clone()
        }
    }

    /// Cuerpo de un Codex falso: escribe `last` en el archivo de `-o`, copia la imagen de
    /// `-i` a `received` e imprime `out`.
    #[cfg(unix)]
    fn codex_body(last: &str, out: &str, received: &Path) -> String {
        format!(
            "prev=''\nfor a in \"$@\"; do\n  if [ \"$prev\" = '-o' ]; then printf '%s' '{last}' > \"$a\"; fi\n  \
             if [ \"$prev\" = '-i' ]; then /bin/cp \"$a\" '{}'; fi\n  prev=\"$a\"\ndone\nprintf '%s' '{out}'",
            received.display()
        )
    }

    #[cfg(unix)]
    fn quick() -> Duration {
        Duration::from_secs(20)
    }

    #[test]
    fn locate_uses_the_search_path() {
        let home = tempfile::tempdir().unwrap();
        let bin = crate::testutil::fake_bin(&home.path().join("bin"), "claude", "", "");
        let mut paths = Paths::for_home(home.path());
        let bin_dir = bin.parent().unwrap().as_os_str().to_owned();
        paths.search_path = Some(bin_dir.clone());
        paths.shell_env = Some(ShellEnv::default());
        let agent = AgentCommand::locate(Provider::Claude, &paths).unwrap();
        assert_eq!(agent.binary, bin);
        assert_eq!(agent.path_env, Some(bin_dir));
        assert!(agent.shell_env.is_some());
        // En esa carpeta no hay `codex`.
        let err = AgentCommand::locate(Provider::Codex, &paths).unwrap_err();
        assert!(err.to_string().contains("codex no está instalado"), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn passes_search_path_and_shell_env_to_the_agent() {
        let fake = Fake::new(
            "claude",
            "printf '{\"result\":\"%s\",\"is_error\":false}' \"$PATH\"",
        );
        let mut agent = fake.agent(Provider::Claude);
        agent.path_env = Some("/reins-marca:/bin:/usr/bin".into());
        agent.shell_env = Some(ShellEnv::default());
        let text = run(&agent, "hola", &fake.paths, quick(), &Cancel::default()).unwrap();
        assert_eq!(text, "/reins-marca:/bin:/usr/bin");
        assert_eq!(fake.stdin(), "hola");
        assert_eq!(
            fake.args(),
            [
                "-p",
                "--output-format",
                "json",
                "--tools",
                "",
                "--strict-mcp-config",
                "--no-session-persistence"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn codex_text_only_prefers_last_message_file() {
        let received = Path::new("/dev/null");
        let fake = Fake::new("codex", &codex_body("final de codex", "eventos", received));
        let agent = fake.agent(Provider::Codex);
        let text = run(&agent, "pregunta", &fake.paths, quick(), &Cancel::default()).unwrap();
        assert_eq!(text, "final de codex");
        assert_eq!(fake.stdin(), "pregunta");
        let workdir = fake.workdir();
        assert_eq!(
            fake.args(),
            [
                "exec".to_string(),
                "--sandbox".into(),
                "read-only".into(),
                "--skip-git-repo-check".into(),
                "--ephemeral".into(),
                "-C".into(),
                workdir.clone(),
                "-o".into(),
                format!("{workdir}/last-message.txt"),
                "-".into(),
            ]
        );
        // La carpeta temporal se borra al terminar.
        assert!(!Path::new(&workdir).exists());

        // Sin último mensaje (o vacío), se devuelve la salida estándar.
        let blank = Fake::new("codex", &codex_body("  ", "salida directa", received));
        let text = run(
            &blank.agent(Provider::Codex),
            "x",
            &blank.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(text, "salida directa");
    }

    #[cfg(unix)]
    #[test]
    fn introspect_loads_real_config_in_read_only_mode() {
        let fake = Fake::new("claude", "echo '{\"result\":\"veo cosas\"}'");
        let text = run_introspect(
            &fake.agent(Provider::Claude),
            "qué tienes",
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(text, "veo cosas");
        assert_eq!(
            fake.args(),
            [
                "-p",
                "--output-format",
                "json",
                "--permission-mode",
                "plan",
                "--no-session-persistence"
            ]
        );

        let codex = Fake::new("codex", "echo 'texto de codex'");
        let text = run_introspect(
            &codex.agent(Provider::Codex),
            "qué tienes",
            &codex.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(text, "texto de codex\n");
        let args = codex.args();
        assert_eq!(args[..2], ["exec", "--sandbox"]);
        assert!(args.contains(&"-o".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn events_return_raw_output_and_choose_model() {
        let events = "{\"type\":\"system\"}\n{\"type\":\"result\"}";
        let fake = Fake::new("claude", &format!("printf '%s' '{events}'"));
        let out = run_events(
            &fake.agent(Provider::Claude),
            "delega",
            Some("haiku"),
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(out, events, "los eventos llegan sin interpretar");
        assert_eq!(
            fake.args(),
            [
                "-p",
                "--output-format",
                "stream-json",
                "--verbose",
                "--permission-mode",
                "plan",
                "--no-session-persistence",
                "--model",
                "haiku"
            ]
        );
        run_events(
            &fake.agent(Provider::Claude),
            "delega",
            None,
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert!(!fake.args().contains(&"--model".to_string()));

        let codex = Fake::new("codex", "printf '%s' '{\"type\":\"item.completed\"}'");
        let out = run_events(
            &codex.agent(Provider::Codex),
            "delega",
            Some("gpt-mini"),
            &codex.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(out, "{\"type\":\"item.completed\"}");
        let workdir = codex.workdir();
        assert_eq!(
            codex.args(),
            [
                "exec".to_string(),
                "--json".into(),
                "--sandbox".into(),
                "read-only".into(),
                "--skip-git-repo-check".into(),
                "--ephemeral".into(),
                "-m".into(),
                "gpt-mini".into(),
                "-C".into(),
                workdir,
                "-".into(),
            ]
        );
        run_events(
            &codex.agent(Provider::Codex),
            "delega",
            None,
            &codex.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert!(!codex.args().contains(&"-m".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn assist_claude_limits_tools_to_the_web() {
        let fake = Fake::new("claude", "echo '{\"result\":\"respuesta\"}'");
        let agent = fake.agent(Provider::Claude);
        let mut options = AssistOptions::default();
        let text = run_assist(
            &agent,
            "hola",
            &options,
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(text, "respuesta");
        assert_eq!(
            fake.args(),
            [
                "-p",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--tools",
                "",
                "--output-format",
                "json"
            ]
        );
        options.web = true;
        run_assist(
            &agent,
            "hola",
            &options,
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(
            fake.args(),
            [
                "-p",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--tools",
                "WebFetch,WebSearch",
                "--allowedTools",
                "WebFetch",
                "WebSearch",
                "--output-format",
                "json"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn assist_claude_streams_images_and_reads_result_event() {
        let fake = Fake::new(
            "claude",
            "echo '{\"type\":\"system\",\"subtype\":\"init\"}'\n\
             echo '{\"type\":\"result\",\"result\":\"veo un gráfico\",\"is_error\":false}'",
        );
        let image = crate::media::Image {
            media_type: "image/png".into(),
            data: crate::media::encode_base64(b"png"),
        };
        let options = AssistOptions {
            web: false,
            images: vec![image.clone()],
        };
        let agent = fake.agent(Provider::Claude);
        let text = run_assist(
            &agent,
            "¿qué ves?",
            &options,
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(text, "veo un gráfico");
        let args = fake.args();
        assert_eq!(
            args[5..],
            [
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--verbose"
            ]
        );
        // La entrada es un único mensaje `stream-json` con la imagen y luego el texto.
        let stdin = fake.stdin();
        assert!(stdin.ends_with('\n'));
        let message: serde_json::Value = serde_json::from_str(stdin.trim()).unwrap();
        assert_eq!(message["type"], "user");
        assert_eq!(message["message"]["content"][0], image.claude_block());
        assert_eq!(
            message["message"]["content"][1],
            serde_json::json!({ "type": "text", "text": "¿qué ves?" })
        );

        // Sin evento `result`, no hay respuesta.
        let silent = Fake::new("claude", "echo '{\"type\":\"system\"}'");
        let err = run_assist(
            &silent.agent(Provider::Claude),
            "x",
            &options,
            &silent.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("no devolvió un resultado"),
            "{err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn assist_codex_searches_and_attaches_images() {
        let fake = Fake::new("codex", "");
        let received = fake.home.path().join("recibida.png");
        std::fs::write(
            &fake.bin,
            std::fs::read_to_string(&fake.bin).unwrap()
                + &codex_body("respuesta de codex", "", &received),
        )
        .unwrap();
        let options = AssistOptions {
            web: true,
            images: vec![crate::media::Image {
                media_type: "image/png".into(),
                data: crate::media::encode_base64(b"bytes de imagen"),
            }],
        };
        let text = run_assist(
            &fake.agent(Provider::Codex),
            "mira",
            &options,
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        assert_eq!(text, "respuesta de codex");
        assert_eq!(fake.stdin(), "mira");
        let workdir = fake.workdir();
        assert_eq!(
            fake.args(),
            [
                "--search".to_string(),
                "-c".into(),
                ASSIST_CODEX_EFFORT.into(),
                "exec".into(),
                "--sandbox".into(),
                "read-only".into(),
                "--skip-git-repo-check".into(),
                "--ephemeral".into(),
                "-C".into(),
                workdir.clone(),
                "-o".into(),
                format!("{workdir}/last-message.txt"),
                "-".into(),
                "-i".into(),
                format!("{workdir}/imagen-1.png"),
            ]
        );
        assert_eq!(std::fs::read(&received).unwrap(), b"bytes de imagen");

        // Sin web ni imágenes: ni `--search` ni `-i`.
        run_assist(
            &fake.agent(Provider::Codex),
            "mira",
            &AssistOptions::default(),
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap();
        let args = fake.args();
        assert_eq!(args[0], "-c");
        assert!(!args.contains(&"-i".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn assist_refuses_invalid_images_before_launching() {
        let fake = Fake::new("claude", "");
        let options = AssistOptions {
            web: false,
            images: vec![crate::media::Image {
                media_type: "application/pdf".into(),
                data: String::new(),
            }],
        };
        let err = run_assist(
            &fake.agent(Provider::Claude),
            "x",
            &options,
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("no admitido"), "{err}");
        assert!(!fake.args.exists(), "el agente no llegó a lanzarse");
    }

    #[cfg(unix)]
    #[test]
    fn failing_agent_reports_trimmed_stderr() {
        let fake = Fake::new("claude", "echo '  sin sesión  ' >&2\nexit 3");
        let err = run(
            &fake.agent(Provider::Claude),
            "x",
            &fake.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "claude terminó con error: sin sesión");

        let long = Fake::new(
            "codex",
            "i=0\nwhile [ $i -lt 50 ]; do printf 'xxxxxxxxxxxxxxxxxxxx' >&2; i=$((i+1)); done\nexit 1",
        );
        let err = run(
            &long.agent(Provider::Codex),
            "x",
            &long.paths,
            quick(),
            &Cancel::default(),
        )
        .unwrap_err();
        let detail = err
            .to_string()
            .strip_prefix("codex terminó con error: ")
            .unwrap()
            .to_string();
        assert_eq!(detail.len(), 400, "el detalle se recorta a 400 caracteres");
    }

    #[cfg(unix)]
    #[test]
    fn missing_binary_is_an_io_error() {
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let agent = AgentCommand {
            provider: Provider::Claude,
            binary: home.path().join("no-existe"),
            path_env: None,
            shell_env: None,
        };
        let err = run(&agent, "x", &paths, quick(), &Cancel::default()).unwrap_err();
        assert!(matches!(err, Error::Io { .. }), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn agent_that_ignores_stdin_breaks_the_pipe() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let paths = Paths::for_home(home.path());
        let bin = home.path().join("claude");
        std::fs::write(&bin, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let agent = AgentCommand {
            provider: Provider::Claude,
            binary: bin,
            path_env: None,
            shell_env: None,
        };
        // Más de lo que cabe en la tubería: la escritura falla al cerrarse el proceso.
        let prompt = "x".repeat(4 * 1024 * 1024);
        let err = run(&agent, &prompt, &paths, quick(), &Cancel::default()).unwrap_err();
        assert!(matches!(err, Error::Io { .. }), "{err}");
    }

    #[cfg(unix)]
    #[test]
    fn cancelled_run_stops_the_agent() {
        let fake = Fake::new("claude", "exec /bin/sleep 5");
        let cancel = Cancel::default();
        cancel.cancel();
        let started = Instant::now();
        let err = run(
            &fake.agent(Provider::Claude),
            "x",
            &fake.paths,
            quick(),
            &cancel,
        )
        .unwrap_err();
        assert_eq!(err.to_string(), "cancelado por el usuario");
        assert!(started.elapsed() < Duration::from_secs(4));
    }
}
