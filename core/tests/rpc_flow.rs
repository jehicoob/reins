//! Pruebas de integración de `reins rpc` (spec 21, «`reins rpc`»): ejecutan el binario real
//! con `--home` apuntando a un directorio temporal, le pasan una petición JSON por la entrada
//! estándar y comprueban la respuesta, el código de salida y el estado en disco.
//!
//! Nunca tocan la configuración real ni lanzan agentes reales: cada proceso recibe
//! `--home <temporal>`, `HOME` igual y un `PATH` con una carpeta de binarios falsos.

// En pruebas, un fallo debe detenerlas; los ayudantes están fuera de las funciones `#[test]`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// Directorio personal temporal y carpeta de binarios del `PATH` del proceso hijo.
struct Sandbox {
    _dir: tempfile::TempDir,
    home: PathBuf,
    bin: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // Ruta canónica: en macOS el temporal pasa por un enlace (/var → /private/var).
        let root = dir.path().canonicalize().unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        Sandbox {
            _dir: dir,
            home,
            bin,
        }
    }

    /// Lanza `reins --home <temporal> rpc` con las tres salidas conectadas a tuberías.
    fn spawn(&self) -> Child {
        Command::new(env!("CARGO_BIN_EXE_reins"))
            .env("REINS_LANG", "es")
            .arg("--home")
            .arg(&self.home)
            .arg("rpc")
            .current_dir(&self.home)
            .env("HOME", &self.home)
            .env("PATH", format!("{}:/usr/bin:/bin", self.bin.display()))
            .env_remove("REINS_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    /// Envía `input`, cierra la entrada y devuelve el código y la salida estándar.
    fn send(&self, input: &str) -> (i32, String) {
        let mut child = self.spawn();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8(output.stdout).unwrap(),
        )
    }

    /// Ejecuta `command` con `args` y devuelve la respuesta (debe terminar con 0).
    fn call(&self, command: &str, args: Value) -> Value {
        let request = json!({ "command": command, "args": args });
        let (code, stdout) = self.send(&format!("{request}\n"));
        assert_eq!(code, 0, "{command}: {stdout}");
        assert_eq!(stdout.lines().count(), 1, "una sola línea: {stdout}");
        serde_json::from_str(&stdout).unwrap()
    }

    /// Instala un `claude` falso que responde a `--version`, falla en `mcp` y, para el
    /// resto, descarta la entrada, deja la marca `started` y se queda esperando 30 s. Es un
    /// script `sh`, así que solo existe en Unix.
    #[cfg(unix)]
    fn slow_claude(&self) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let marker = self.home.join("started");
        let script = format!(
            "#!/bin/sh\n\
             if [ \"$1\" = \"--version\" ]; then echo \"9.9.9 (claude falso)\"; exit 0; fi\n\
             if [ \"$1\" = \"mcp\" ]; then exit 1; fi\n\
             /bin/cat > /dev/null\n\
             : > \"{}\"\n\
             exec /bin/sleep 30\n",
            marker.display()
        );
        let path = self.bin.join("claude");
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        marker
    }
}

/// Espera hasta que exista `path` (como mucho 20 s).
#[cfg(unix)]
fn wait_for(path: &Path) {
    let started = Instant::now();
    while !path.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "el agente falso no arrancó"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn rpc_runs_the_same_commands_as_the_app() {
    let sb = Sandbox::new();
    assert_eq!(sb.call("list_profiles", json!({})), json!({ "ok": [] }));

    // Las mismas claves que la interfaz: `copyOf` en camelCase.
    let created = sb.call(
        "create_profile",
        json!({ "name": "Trabajo", "copyOf": null }),
    );
    let id = created["ok"].as_str().unwrap().to_string();
    assert!(
        sb.call("activate_profile", json!({ "id": id }))["ok"].is_null(),
        "activar devuelve null"
    );
    let detail = sb.call("get_profile", json!({ "id": id }));
    assert_eq!(detail["ok"]["id"], id.as_str(), "{detail}");
    let status = sb.call("get_status", json!({}));
    assert_eq!(status["ok"]["active_profile"][0], id.as_str(), "{status}");
    // El estado quedó en el directorio temporal (`--home`).
    assert!(sb.home.join(".config/reins").is_dir());

    // Sin `args`, la petición equivale a argumentos vacíos.
    let (code, stdout) = sb.send("{\"command\":\"list_corporates\"}");
    assert_eq!((code, stdout.as_str()), (0, "{\"ok\":[]}\n"));
}

#[test]
fn rpc_reports_errors_as_json_and_unreadable_requests_with_code_two() {
    let sb = Sandbox::new();
    let reply = sb.call("no_such_command", json!({}));
    assert!(
        reply["error"]
            .as_str()
            .unwrap()
            .contains("comando desconocido"),
        "{reply}"
    );
    let reply = sb.call("get_profile", json!({}));
    assert!(reply["error"].as_str().unwrap().contains("`id`"), "{reply}");
    let reply = sb.call("reveal_path", json!({ "path": "/" }));
    assert!(
        reply["error"]
            .as_str()
            .unwrap()
            .contains("comando de la ventana"),
        "{reply}"
    );
    let reply = sb.call("delete_profile", json!({ "id": "no-existe" }));
    assert!(reply["error"].is_string(), "{reply}");

    for input in ["", "{\"command\":", "[1, 2]"] {
        let (code, stdout) = sb.send(input);
        assert_eq!(code, 2, "{input:?}: {stdout}");
        let reply: Value = serde_json::from_str(&stdout).unwrap();
        assert!(
            reply["error"]
                .as_str()
                .unwrap()
                .starts_with("petición ilegible"),
            "{reply}"
        );
    }
}

// El agente falso es un script `sh`: la cancelación se prueba en macOS y Linux.
#[cfg(unix)]
#[test]
fn closing_stdin_cancels_a_running_agent() {
    let sb = Sandbox::new();
    let marker = sb.slow_claude();
    let mut child = sb.spawn();
    let mut stdin = child.stdin.take().unwrap();
    let request = json!({ "command": "verify_provider", "args": { "agent": "claude" } });
    writeln!(stdin, "{request}").unwrap();
    stdin.flush().unwrap();

    // Con la entrada abierta el agente sigue en marcha; al cerrarla, se cancela.
    wait_for(&marker);
    let started = Instant::now();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "la cancelación tardó {:?}",
        started.elapsed()
    );
    assert_eq!(output.status.code(), Some(0));
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        reply["error"].as_str().unwrap().contains("cancelado"),
        "{reply}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}
