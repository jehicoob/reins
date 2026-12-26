//! Pruebas del puente WSL y de los comandos de entornos (spec 21) con un `wsl.exe` falso.
//!
//! El `wsl.exe` falso es un script `sh` que simula `--list --verbose` (en UTF-16LE, como el
//! real) y, para `-d <distro> --exec …`, ejecuta la orden con la carpeta personal de esa
//! «distribución» (un directorio temporal), un `uname` que responde su arquitectura y un
//! `wslpath` que traduce `C:\…`. El CLI que se instala y se llama es el `reins` real del
//! espacio de trabajo. Nunca se toca el WSL real ni se lanzan `claude` o `codex` reales: los
//! agentes son scripts falsos en el `PATH` de la shell de inicio falsa.

// En pruebas, un fallo debe detenerlas; los ayudantes están fuera de las funciones `#[test]`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

use super::*;

/// Binario `reins` del espacio de trabajo (lo compila `cargo test --workspace`).
fn workspace_reins() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    exe.ancestors()
        .map(|dir| dir.join("reins"))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| {
            panic!(
                "no se encuentra el binario `reins` junto a {}: compílalo antes con \
                 `cargo build -p reins-core --bin reins` (o ejecuta `cargo test --workspace`)",
                exe.display()
            )
        })
}

/// Escribe un script ejecutable.
fn script(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Texto codificado como lo escribe `wsl.exe`: UTF-16LE con BOM.
fn utf16(text: &str) -> Vec<u8> {
    std::iter::once(0xfeff_u16)
        .chain(text.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}

/// WSL falso con sus distribuciones, los recursos de la app y la aplicación simulada.
struct FakeWsl {
    _dir: tempfile::TempDir,
    root: PathBuf,
    app: tauri::App<MockRuntime>,
    webview: tauri::WebviewWindow<MockRuntime>,
}

impl FakeWsl {
    /// WSL con `Ubuntu` (WSL2, aarch64), `Fedora` (WSL2, x86_64), `Legacy` (WSL1) y la
    /// distribución interna de Docker Desktop; los recursos solo traen el CLI de aarch64.
    fn new() -> Self {
        Self::with(true)
    }

    /// Como [`FakeWsl::new`]; `enabled` decide si la app ofrece WSL (solo en Windows).
    fn with(enabled: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        // Ruta canónica: en macOS el temporal pasa por un enlace (/var → /private/var).
        let root = dir.path().canonicalize().unwrap();
        let r = root.display();
        script(
            &root.join("wsl.exe"),
            &format!(
                "#!/bin/sh\n\
                 ROOT='{r}'\n\
                 printf '%s\\n' \"$*\" >> \"$ROOT/calls.log\"\n\
                 if [ \"$1\" = \"--list\" ]; then cat \"$ROOT/list.txt\"; exit 0; fi\n\
                 [ \"$1\" = \"-d\" ] || exit 2\n\
                 distro=\"$2\"; shift 2\n\
                 if [ ! -d \"$ROOT/distros/$distro\" ]; then\n\
                   printf 'No hay ninguna distribución con el nombre proporcionado.\\n' >&2; exit 1\n\
                 fi\n\
                 if [ \"$1\" = \"--cd\" ]; then shift 2; exec > /dev/null 2>&1; fi\n\
                 [ \"$1\" = \"--exec\" ] || exit 2\n\
                 shift\n\
                 export HOME=\"$ROOT/distros/$distro/home\"\n\
                 export FAKE_ARCH=\"$(cat \"$ROOT/distros/$distro/arch\")\"\n\
                 export SHELL=\"$ROOT/login-shell\"\n\
                 export WSL_DISTRO_NAME=\"$distro\"\n\
                 export PATH=\"$ROOT/shims:/usr/bin:/bin\"\n\
                 export REINS_LANG=es\n\
                 unset REINS_HOME CLAUDE_CONFIG_DIR CODEX_HOME\n\
                 cd \"$HOME\"\n\
                 exec \"$@\"\n"
            ),
        );
        script(
            &root.join("shims/uname"),
            "#!/bin/sh\nprintf '%s\\n' \"$FAKE_ARCH\"\n",
        );
        script(
            &root.join("shims/wslpath"),
            &format!(
                "#!/bin/sh\n\
                 [ \"$1\" = \"-a\" ] && shift\n\
                 case \"$1\" in\n\
                   [A-Za-z]:*) rest=$(printf '%s' \"$1\" | cut -c3- | tr '\\\\' '/'); printf '%s/mnt/c%s\\n' '{r}' \"$rest\" ;;\n\
                   /*) printf '%s\\n' \"$1\" ;;\n\
                   *) echo \"wslpath: $1: Invalid argument\" >&2; exit 1 ;;\n\
                 esac\n"
            ),
        );
        // Shell de inicio falsa: su `PATH` es el que tiene los agentes.
        script(
            &root.join("login-shell"),
            &format!(
                "#!/bin/sh\nprintf '__REINS_PATH__PATH={r}/agents:/usr/bin:/bin\\0__REINS_PATH__'\n"
            ),
        );
        // `codex` responde a `--version`; `claude` además se queda esperando en una tarea.
        script(
            &root.join("agents/codex"),
            "#!/bin/sh\nif [ \"$1\" = \"--version\" ]; then echo \"1.0 (codex falso)\"; fi\nexit 0\n",
        );
        script(
            &root.join("agents/claude"),
            &format!(
                "#!/bin/sh\n\
                 if [ \"$1\" = \"--version\" ]; then echo \"9.9.9 (claude falso)\"; exit 0; fi\n\
                 if [ \"$1\" = \"mcp\" ]; then exit 1; fi\n\
                 /bin/cat > /dev/null\n\
                 : > '{r}/started'\n\
                 exec /bin/sleep 30\n"
            ),
        );
        fs::write(
            root.join("list.txt"),
            utf16(
                "  NAME              STATE           VERSION\r\n\
                 * Ubuntu            Running         2\r\n\
                 \x20 Fedora            Stopped         2\r\n\
                 \x20 Legacy            Stopped         1\r\n\
                 \x20 docker-desktop    Stopped         2\r\n",
            ),
        )
        .unwrap();
        for (name, arch) in [("Ubuntu", "aarch64"), ("Fedora", "x86_64")] {
            fs::create_dir_all(root.join("distros").join(name).join("home")).unwrap();
            fs::write(root.join("distros").join(name).join("arch"), arch).unwrap();
        }
        let resources = root.join("resources");
        fs::create_dir_all(&resources).unwrap();
        fs::copy(workspace_reins(), resources.join("reins-aarch64-linux")).unwrap();

        // Aplicación simulada: entorno local en un directorio temporal sin agentes.
        let home = root.join("windows-home");
        let bin = home.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let mut paths = Paths::for_home(&home);
        paths.search_path = Some(bin.into_os_string());
        let bridge = wsl::Bridge::new(root.join("wsl.exe"), enabled);
        bridge.set_resources(resources);
        let app = register_with(mock_builder(), paths, bridge)
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        FakeWsl {
            _dir: dir,
            root,
            app,
            webview,
        }
    }

    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, String> {
        invoke(&self.webview, cmd, args)
    }

    fn ok(&self, cmd: &str, args: Value) -> Value {
        self.invoke(cmd, args)
            .unwrap_or_else(|e| panic!("{cmd} falló: {e}"))
    }

    fn err(&self, cmd: &str, args: Value) -> String {
        match self.invoke(cmd, args) {
            Ok(value) => panic!("{cmd} debía fallar y devolvió {value}"),
            Err(message) => message,
        }
    }

    /// `env_call` en Ubuntu.
    fn ubuntu(&self, command: &str, args: Value) -> Result<Value, String> {
        ubuntu(&self.webview, command, args)
    }

    /// Carpeta personal de una distribución.
    fn home(&self, distro: &str) -> PathBuf {
        self.root.join("distros").join(distro).join("home")
    }

    /// CLI instalado en una distribución.
    fn cli(&self, distro: &str) -> PathBuf {
        self.home(distro).join(wsl::CLI_RELATIVE)
    }

    /// Órdenes que recibió el `wsl.exe` falso.
    fn calls(&self) -> String {
        fs::read_to_string(self.root.join("calls.log")).unwrap_or_default()
    }
}

/// `env_call` en Ubuntu desde una ventana (también desde otro hilo).
fn ubuntu(
    webview: &tauri::WebviewWindow<MockRuntime>,
    command: &str,
    args: Value,
) -> Result<Value, String> {
    invoke(
        webview,
        "env_call",
        json!({ "env": "wsl:Ubuntu", "command": command, "args": args }),
    )
}

/// Invoca un comando por IPC, como la interfaz.
fn invoke(
    webview: &tauri::WebviewWindow<MockRuntime>,
    cmd: &str,
    args: Value,
) -> Result<Value, String> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: "tauri://localhost".parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: tauri::test::INVOKE_KEY.to_string(),
    };
    tauri::test::get_ipc_response(webview, request)
        .map(|body| body.deserialize::<Value>().unwrap())
        .map_err(|err| match err {
            Value::String(message) => message,
            other => other.to_string(),
        })
}

#[test]
fn lists_local_and_wsl2_distributions() {
    let wsl = FakeWsl::new();
    let list = wsl.ok("list_environments", json!({}));
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["local", "wsl:Ubuntu", "wsl:Fedora", "wsl:Legacy"]);
    assert_eq!(list[0]["kind"], "local");
    assert_eq!(
        list[0]["label"],
        environments::local_label(std::env::consts::OS)
    );
    assert_eq!(list[1]["label"], "Ubuntu (WSL)");
    assert_eq!(list[1]["kind"], "wsl");
    assert_eq!(list[1]["ready"], false);
    assert!(list[1]["error"].is_null());
    assert_eq!(
        (list[1]["usable"].clone(), list[3]["usable"].clone()),
        (json!(true), json!(false))
    );
    let legacy = list[3]["error"].as_str().unwrap();
    assert!(legacy.contains("WSL 1") && legacy.contains("wsl --set-version Legacy 2"));
    assert!(wsl.calls().contains("--list --verbose"));

    // Fuera de Windows (o sin WSL) solo existe `local`.
    let off = FakeWsl::with(false);
    let list = off.ok("list_environments", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 1);
    let err = off.err("env_prepare", json!({ "env": "wsl:Ubuntu" }));
    assert!(err.contains("solo existen en la app de Windows"), "{err}");
}

#[test]
fn prepare_installs_then_reuses_and_updates_the_cli() {
    let wsl = FakeWsl::new();
    assert_eq!(
        wsl.ok("env_prepare", json!({ "env": "wsl:Ubuntu" })),
        json!({ "installed": true })
    );
    let cli = wsl.cli("Ubuntu");
    assert_eq!(
        fs::metadata(&cli).unwrap().permissions().mode() & 0o777,
        0o755
    );
    assert!(!cli.with_file_name("reins.new").exists());
    // Comprobado en esta sesión: ya no se vuelve a sondear.
    let calls = wsl.calls().lines().count();
    assert_eq!(
        wsl.ok("env_prepare", json!({ "env": "wsl:Ubuntu" })),
        json!({ "installed": false })
    );
    assert_eq!(wsl.calls().lines().count(), calls);
    let list = wsl.ok("list_environments", json!({}));
    assert_eq!(list[1]["ready"], true);

    // Otra sesión con el CLI de la misma versión: no copia nada.
    let again = FakeWsl::new();
    fs::create_dir_all(again.cli("Ubuntu").parent().unwrap()).unwrap();
    fs::copy(&cli, again.cli("Ubuntu")).unwrap();
    assert_eq!(
        again.ok("env_prepare", json!({ "env": "wsl:Ubuntu" })),
        json!({ "installed": false })
    );

    // Un CLI de otra versión se sustituye por el de la app.
    let old = FakeWsl::new();
    script(&old.cli("Ubuntu"), "#!/bin/sh\necho 'reins 0.0.1'\n");
    assert_eq!(
        old.ok("env_prepare", json!({ "env": "wsl:Ubuntu" })),
        json!({ "installed": true })
    );
    assert_eq!(
        fs::read(old.cli("Ubuntu")).unwrap(),
        fs::read(workspace_reins()).unwrap()
    );
}

#[test]
fn a_missing_binary_or_distribution_is_explained() {
    let wsl = FakeWsl::new();
    // Fedora es x86_64 y los recursos solo traen el de aarch64.
    let err = wsl.err("env_prepare", json!({ "env": "wsl:Fedora" }));
    assert!(
        err.contains("falta el CLI de Linux (reins-x86_64-linux)") && err.contains("REINS_WSL_DIR"),
        "{err}"
    );
    let list = wsl.ok("list_environments", json!({}));
    assert_eq!(list[2]["error"], err.as_str());
    let err = wsl.err(
        "env_call",
        json!({ "env": "wsl:Fedora", "command": "get_status", "args": {} }),
    );
    assert!(err.contains("reins-x86_64-linux"), "{err}");

    let err = wsl.err("env_prepare", json!({ "env": "wsl:Nope" }));
    assert!(err.contains("No hay ninguna distribución"), "{err}");

    // Una arquitectura sin binario de Linux.
    fs::write(wsl.root.join("distros/Ubuntu/arch"), "riscv64").unwrap();
    let err = wsl.err("env_prepare", json!({ "env": "wsl:Ubuntu" }));
    assert!(err.contains("riscv64"), "{err}");

    // Un binario que, copiado, no responde con la versión de la app.
    let broken = FakeWsl::new();
    script(
        &broken.root.join("resources/reins-aarch64-linux"),
        "#!/bin/sh\necho 'reins 0.0.1'\n",
    );
    let err = broken.err("env_prepare", json!({ "env": "wsl:Ubuntu" }));
    assert!(err.contains("se esperaba"), "{err}");

    // Identificadores no válidos.
    for (env, text) in [("windows", "entorno desconocido"), ("wsl:-d", "no válido")] {
        let err = wsl.err("env_prepare", json!({ "env": env }));
        assert!(err.contains(text), "{env}: {err}");
    }
}

#[test]
fn env_call_runs_the_dispatcher_inside_the_distribution() {
    let wsl = FakeWsl::new();
    assert_eq!(wsl.ubuntu("list_profiles", json!({})), Ok(json!([])));
    let id = wsl
        .ubuntu("create_profile", json!({ "name": "Linux", "copyOf": null }))
        .unwrap();
    assert!(wsl.home("Ubuntu").join(".config/reins").is_dir());
    // El entorno local no ve el perfil de la distribución.
    let local = wsl.ok(
        "env_call",
        json!({ "env": "local", "command": "list_profiles" }),
    );
    assert_eq!(local, json!([]));
    let list = wsl.ubuntu("list_profiles", json!({})).unwrap();
    assert_eq!(list[0]["id"], id);

    // Errores del núcleo, tal cual.
    let err = wsl.ubuntu("get_profile", json!({})).unwrap_err();
    assert!(err.contains("`id`"), "{err}");
    let err = wsl
        .ubuntu("reveal_path", json!({ "path": "/" }))
        .unwrap_err();
    assert!(err.contains("comando de la ventana"), "{err}");

    // Con `--login-env`, el CLI encuentra los agentes de la shell de inicio.
    let status = wsl.ubuntu("get_status", json!({})).unwrap();
    let found: Vec<&str> = status["detections"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["binary"].is_string())
        .map(|d| d["provider"].as_str().unwrap())
        .collect();
    assert_eq!(found, ["claude", "codex"]);
    assert!(wsl.calls().contains("--login-env rpc"));

    // Escrituras al catálogo en paralelo: se serializan y ninguna pisa a la otra.
    let action = |name: &str| {
        json!({
            "action": { "do": "create_profile", "name": name, "copy_of": null },
            "summary": format!("Crear {name}"),
            "problems": [],
        })
    };
    let view = &wsl.webview;
    std::thread::scope(|scope| {
        let calls: Vec<_> = ["Uno", "Dos"]
            .into_iter()
            .map(|name| {
                let args = json!({ "id": id, "files": [], "actions": [action(name)] });
                scope.spawn(move || ubuntu(view, "save_assistant_changes", args))
            })
            .collect();
        for call in calls {
            assert!(call.join().unwrap().is_ok());
        }
    });
    let list = wsl.ubuntu("list_profiles", json!({})).unwrap();
    assert_eq!(list.as_array().unwrap().len(), 3, "{list}");
}

#[test]
fn a_lost_cli_is_reinstalled_on_the_next_call() {
    let wsl = FakeWsl::new();
    wsl.ok("env_prepare", json!({ "env": "wsl:Ubuntu" }));
    fs::remove_file(wsl.cli("Ubuntu")).unwrap();
    let err = wsl.ubuntu("list_profiles", json!({})).unwrap_err();
    assert!(err.contains("«list_profiles» en Ubuntu falló"), "{err}");
    assert_eq!(wsl.ubuntu("list_profiles", json!({})), Ok(json!([])));
}

#[test]
fn closing_stdin_cancels_a_task_in_the_distribution() {
    let wsl = FakeWsl::new();
    wsl.ok("env_prepare", json!({ "env": "wsl:Ubuntu" }));
    let marker = wsl.root.join("started");
    let view = &wsl.webview;
    std::thread::scope(|scope| {
        let task = scope.spawn(|| ubuntu(view, "verify_provider", json!({ "agent": "claude" })));
        let started = Instant::now();
        while !marker.exists() {
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "el agente falso no arrancó"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        let cancelled = Instant::now();
        assert_eq!(
            invoke(view, "env_cancel", json!({ "env": "wsl:Ubuntu" })),
            Ok(Value::Null)
        );
        let reply = task.join().unwrap();
        assert!(
            cancelled.elapsed() < Duration::from_secs(15),
            "la cancelación tardó {:?}",
            cancelled.elapsed()
        );
        let err = reply.unwrap_err();
        assert!(err.contains("cancelado"), "{err}");
    });
}

#[test]
fn host_paths_clients_and_window_commands() {
    let wsl = FakeWsl::new();
    let path = wsl.ok(
        "env_host_path",
        json!({ "env": "wsl:Ubuntu", "path": r"C:\Users\ana\perfil.reins" }),
    );
    assert_eq!(
        path,
        json!(format!(
            "{}/mnt/c/Users/ana/perfil.reins",
            wsl.root.display()
        ))
    );
    let same = wsl.ok(
        "env_host_path",
        json!({ "env": "wsl:Ubuntu", "path": "/home/ana/x" }),
    );
    assert_eq!(same, json!("/home/ana/x"));
    let err = wsl.err(
        "env_host_path",
        json!({ "env": "wsl:Ubuntu", "path": "relativa" }),
    );
    assert!(err.contains("¿está montada la unidad en /mnt?"), "{err}");
    assert_eq!(
        wsl.ok("env_host_path", json!({ "env": "local", "path": r"C:\x" })),
        json!(r"C:\x")
    );

    // Clientes: en la distribución, los de su shell de inicio; en local, ninguno.
    assert_eq!(
        wsl.ok("env_clients", json!({ "env": "wsl:Ubuntu" })),
        json!(["claude", "codex"])
    );
    assert_eq!(wsl.ok("env_clients", json!({ "env": "local" })), json!([]));
    let err = wsl.err("env_clients", json!({ "env": "wsl:Fedora" }));
    assert!(err.contains("reins-x86_64-linux"), "{err}");

    // Comandos de la ventana con un entorno WSL: la terminal se abre con `wsl.exe` (aquí, el
    // falso); el Explorador no existe fuera de Windows y el error lo dice.
    let opened = wsl.invoke(
        "open_terminal",
        json!({ "agent": "codex", "dir": "/home/ana", "env": "wsl:Ubuntu" }),
    );
    assert_eq!(opened, Ok(Value::Null));
    let err = wsl.err(
        "reveal_path",
        json!({ "path": "/home/ana", "env": "wsl:Ubuntu" }),
    );
    assert!(err.contains("no se pudo abrir el Explorador"), "{err}");
    let err = wsl.err("reveal_path", json!({ "path": "/x", "env": "otro" }));
    assert!(err.contains("entorno desconocido"), "{err}");
    let err = wsl.err(
        "open_terminal",
        json!({ "agent": "codex", "dir": "/x", "env": "otro" }),
    );
    assert!(err.contains("entorno desconocido"), "{err}");
    let started = Instant::now();
    while !wsl.calls().contains("--cd /home/ana --exec sh -c") {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "{}",
            wsl.calls()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn local_environment_uses_the_in_process_core() {
    let wsl = FakeWsl::new();
    assert_eq!(
        wsl.ok("env_prepare", json!({ "env": "local" })),
        json!({ "installed": false })
    );
    let status = wsl.ok(
        "env_call",
        json!({ "env": "local", "command": "get_status", "args": {} }),
    );
    assert!(status["detections"].is_array());
    let err = wsl.err(
        "env_call",
        json!({ "env": "local", "command": "no_such_command" }),
    );
    assert!(err.contains("comando desconocido"), "{err}");
    assert_eq!(wsl.ok("env_cancel", json!({ "env": "local" })), Value::Null);
    let state = wsl.app.state::<AppState>();
    assert!(state.cancel.is_cancelled());
    // Nada de lo anterior pasó por WSL.
    assert_eq!(wsl.calls(), "");
    assert_eq!(
        wsl.ok("env_cancel", json!({ "env": "wsl:Ubuntu" })),
        Value::Null
    );
    assert!(
        wsl.err("env_cancel", json!({ "env": "otro" }))
            .contains("entorno desconocido")
    );
}
