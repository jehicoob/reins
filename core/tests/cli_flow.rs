//! Pruebas de integración del CLI `reins`: ejecutan el binario real con `--home` apuntando
//! a un directorio temporal y comprueban la salida, el código de salida y el estado en disco.
//!
//! Nunca tocan la configuración real: cada proceso recibe `--home <temporal>`, `HOME` igual
//! y un `PATH` controlado. Los agentes (`claude` y `codex`) son scripts falsos que devuelven
//! respuestas preparadas por la prueba; nunca se lanza un agente real.

// Los ayudantes están fuera de las funciones `#[test]`; en pruebas, un fallo debe detenerlas.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use reins_core::{Paths, profile};

mod common;

/// Resultado de una ejecución del CLI.
struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Out {
    /// Salida estándar interpretada como JSON.
    fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout)
            .unwrap_or_else(|e| panic!("JSON no válido ({e}):\n{}", self.stdout))
    }
}

/// Directorio personal temporal, carpeta de binarios falsos y rutas de Reins.
struct Sandbox {
    _dir: tempfile::TempDir,
    paths: Paths,
    bin: PathBuf,
    fake: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // Ruta canónica: en macOS el temporal pasa por un enlace (/var → /private/var).
        let root = dir.path().canonicalize().unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        let fake = root.join("fake");
        for d in [&home, &bin, &fake] {
            fs::create_dir_all(d).unwrap();
        }
        Sandbox {
            paths: Paths::for_home(&home),
            _dir: dir,
            bin,
            fake,
        }
    }

    fn home(&self) -> &Path {
        &self.paths.home
    }

    fn write(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.home().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        path
    }

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.home().join(relative)).unwrap()
    }

    /// Orden `reins --home <temporal> <args>` con un entorno controlado.
    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_reins"));
        cmd.env("REINS_LANG", "es");
        cmd.arg("--home").arg(self.home()).args(args);
        cmd.current_dir(self.home())
            .env("HOME", self.home())
            .env("PATH", common::test_path(&self.bin))
            .env_remove("REINS_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME");
        cmd
    }

    /// Ejecuta el CLI con `input` en la entrada estándar.
    fn run_with(&self, mut cmd: Command, input: &str) -> Out {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        Out {
            code: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }

    fn run(&self, args: &[&str]) -> Out {
        self.run_with(self.command(args), "")
    }

    fn run_stdin(&self, args: &[&str], input: &str) -> Out {
        self.run_with(self.command(args), input)
    }

    /// Ejecuta y exige código 0; devuelve la salida estándar.
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert_eq!(
            out.code, 0,
            "reins {args:?} falló:\n{}\n{}",
            out.stdout, out.stderr
        );
        out.stdout
    }

    /// Ejecuta con `--json` y exige código 0.
    fn json(&self, args: &[&str]) -> serde_json::Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.run(&all);
        assert_eq!(
            out.code, 0,
            "reins {all:?} falló:\n{}\n{}",
            out.stdout, out.stderr
        );
        out.json()
    }

    /// Ejecuta y exige `code`; devuelve la salida completa.
    fn fails(&self, args: &[&str], code: i32) -> Out {
        let out = self.run(args);
        assert_eq!(
            out.code, code,
            "reins {args:?} debía terminar con {code}:\n{}\n{}",
            out.stdout, out.stderr
        );
        out
    }

    /// Instala `claude` y `codex` falsos en la carpeta de binarios del `PATH`.
    ///
    /// Cada uno responde a `--version`, a `claude mcp list` (si existe `mcp.txt`) y, para el
    /// resto, descarta la entrada y escribe `<nombre>.out`. Con `<nombre>.fail` termina con
    /// error.
    fn fake_agents(&self) {
        for name in ["claude", "codex"] {
            common::scripted_agent(&self.bin, &self.fake, name);
        }
    }

    /// Respuesta de texto del agente falso: Claude la envuelve en su JSON; Codex, tal cual.
    fn reply(&self, text: &str) {
        let claude = serde_json::json!({ "type": "result", "result": text, "is_error": false });
        fs::write(self.fake.join("claude.out"), claude.to_string()).unwrap();
        fs::write(self.fake.join("codex.out"), text).unwrap();
    }

    /// Salida en bruto del agente falso (eventos de una prueba de delegación).
    fn raw(&self, name: &str, text: &str) {
        fs::write(self.fake.join(format!("{name}.out")), text).unwrap();
    }

    /// Skill válida en una carpeta de origen, con un archivo extra opcional.
    fn skill_source(&self, name: &str, extra: Option<(&str, &str)>) -> PathBuf {
        self.write(
            &format!("origen/{name}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: Skill de prueba {name}\n---\nCuerpo\n"),
        );
        if let Some((file, content)) = extra {
            self.write(&format!("origen/{name}/{file}"), content);
        }
        self.home().join("origen").join(name)
    }

    /// Crea, rellena y activa un perfil con la API pública del núcleo.
    fn active_profile(&self, name: &str, text: &str) -> String {
        let id = profile::create(&self.paths, name, None).unwrap();
        profile::save_text(&self.paths, &id, text).unwrap();
        profile::activate(&self.paths, Some(&id)).unwrap();
        id
    }
}

const PERSONAL: &str = include_str!("fixtures/personal.toml");

/// Política corporativa mínima con versión.
fn policy(version: &str, extra: &str) -> String {
    format!(
        "schema = 1\ninstructions = \"Política {version}\"\n\n[meta]\nname = \"Acme\"\nversion = \"{version}\"\n{extra}"
    )
}

// ------------------------------------------------------------------ arranque y errores

#[test]
fn startup_errors_and_detection() {
    let sb = Sandbox::new();

    // Sin --home, HOME ni USERPROFILE (Windows) no se puede decidir dónde trabajar.
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_reins"));
    cmd.env("REINS_LANG", "es");
    cmd.arg("status")
        .env_remove("HOME")
        .env_remove("USERPROFILE")
        .env_remove("REINS_HOME")
        .env("PATH", "/usr/bin:/bin");
    let out = sb.run_with(cmd, "");
    assert_eq!(out.code, 1);
    assert!(
        out.stderr
            .contains("no se pudo determinar el directorio personal")
    );

    // Agente desconocido: lo rechaza clap con su propio código.
    let out = sb.run(&["verify", "--agent", "gemini"]);
    assert_eq!(out.code, 2);
    assert!(out.stderr.contains("agente desconocido: gemini"));

    // Sin agentes en el PATH: nada detectado.
    let text = sb.ok(&["detect"]);
    assert!(text.contains("claude  no detectado"));
    assert!(text.contains("binario: —"));
    assert!(text.contains("(no existe)"));

    // Con agentes falsos y carpeta de Claude Code: detectados con versión.
    sb.fake_agents();
    fs::create_dir_all(sb.paths.claude_dir.clone()).unwrap();
    let text = sb.ok(&["detect"]);
    assert!(text.contains("claude  detectado"), "{text}");
    assert!(text.contains("versión: 9.9.9 (claude falso)"));
    let json = sb.json(&["detect"]);
    let list = json.as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert!(list.iter().all(|d| d["binary"].is_string()));

    // Un error del núcleo se muestra como `error:` con código 1.
    let out = sb.fails(&["profile", "show", "no-existe"], 1);
    assert!(out.stderr.starts_with("error: "), "{}", out.stderr);

    // Sin --home, las rutas salen de HOME (aquí, el temporal).
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_reins"));
    cmd.env("REINS_LANG", "es");
    cmd.args(["--json", "detect"])
        .env("HOME", sb.home())
        .env_remove("REINS_HOME")
        .env_remove("CLAUDE_CONFIG_DIR")
        .env_remove("CODEX_HOME")
        .env("PATH", "/usr/bin:/bin");
    let out = sb.run_with(cmd, "");
    assert_eq!(out.code, 0, "{}", out.stderr);
    let claude_dir = sb.paths.claude_dir.display().to_string();
    assert_eq!(out.json()[0]["config_dir"], claude_dir.as_str());
}

/// `--login-env` (puente WSL, spec 21): el `PATH` y las variables salen de la shell de
/// inicio (aquí, una falsa que imprime su entorno), no del proceso. Sin la opción, el mismo
/// proceso con un `PATH` mínimo no encuentra los agentes.
#[cfg(unix)]
#[test]
fn login_env_finds_clients_installed_for_the_login_shell() {
    use std::os::unix::fs::PermissionsExt;
    let sb = Sandbox::new();
    sb.fake_agents();
    // Los agentes falsos quedan fuera del `PATH` del proceso, solo en el de la shell.
    let npm = sb.home().join("npm-global/bin");
    fs::create_dir_all(&npm).unwrap();
    for name in ["claude", "codex"] {
        fs::rename(sb.bin.join(name), npm.join(name)).unwrap();
    }
    let shell = sb.fake.join("login-shell");
    fs::write(
        &shell,
        format!(
            "#!/bin/sh\n\
             [ \"$1\" = \"-ilc\" ] || exit 9\n\
             echo 'texto de los archivos de inicio'\n\
             printf '__REINS_PATH__PATH={}:/usr/bin:/bin\\0TOKEN_DE_PRUEBA=x\\0__REINS_PATH__'\n",
            npm.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&shell, fs::Permissions::from_mode(0o755)).unwrap();

    let run = |extra: &[&str]| {
        let mut args = extra.to_vec();
        args.extend(["--json", "detect"]);
        let mut cmd = sb.command(&args);
        cmd.env("SHELL", &shell).env("PATH", "/usr/bin:/bin");
        let out = sb.run_with(cmd, "");
        assert_eq!(out.code, 0, "{}", out.stderr);
        out.json()
    };
    let plain = run(&[]);
    assert!(
        plain
            .as_array()
            .unwrap()
            .iter()
            .all(|d| d["binary"].is_null()),
        "{plain}"
    );
    let login = run(&["--login-env"]);
    let binaries: Vec<&str> = login
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["binary"].as_str().unwrap())
        .collect();
    assert!(
        binaries
            .iter()
            .all(|b| b.starts_with(&*npm.to_string_lossy())),
        "{login}"
    );

    // `rpc` también la usa, y las variables de la shell cuentan como definidas.
    let mut cmd = sb.command(&["--login-env", "rpc"]);
    cmd.env("SHELL", &shell).env("PATH", "/usr/bin:/bin");
    let out = sb.run_with(cmd, "{\"command\":\"get_status\"}");
    assert_eq!(out.code, 0, "{}", out.stderr);
    let reply = out.json();
    let detections = reply["ok"]["detections"].as_array().unwrap();
    assert!(
        detections.iter().all(|d| d["binary"].is_string()),
        "{reply}"
    );
}

#[test]
fn status_reports_findings_without_clients() {
    let sb = Sandbox::new();

    // Sin clientes ni providers declarados: aviso y código 0.
    let text = sb.ok(&["status"]);
    assert!(text.contains("claude (no detectado)"), "{text}");
    assert!(text.contains("Providers de destino: ninguno"));
    assert!(
        text.contains("Validación:\n  aviso providers: no hay providers de destino"),
        "{text}"
    );
    let text = sb.ok(&["plan"]);
    assert!(text.contains("aviso providers"));

    // Delegar en Codex sin su CLI es un error (código 2); un MCP desactivado es informativo.
    sb.active_profile(
        "Personal",
        "schema = 1\nproviders = [\"claude\", \"codex\"]\n\n[delegation]\nenabled = true\nclaude_to_codex = true\n\n[[hooks]]\nname = \"aviso-fin\"\nevent = \"Stop\"\ncommand = \"~/bin/fin.sh\"\nproviders = [\"codex\"]\n",
    );
    sb.ok(&["settings", "set", "agent_review", "true"]);
    let out = sb.fails(&["status"], 2);
    let text = out.stdout;
    assert!(
        text.contains("Seguridad: Standard con revisión por agente"),
        "{text}"
    );
    assert!(text.contains("Providers de destino: claude"));
    assert!(
        text.contains("ERROR [claude] delegation.claude_to_codex: requiere la CLI `codex`"),
        "{text}"
    );
    // El plan añade los avisos de traducción, como el informativo de los hooks de Codex.
    let out = sb.fails(&["plan"], 2);
    assert!(
        out.stdout
            .contains("info  [codex] hooks: Codex pide revisar"),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("no se puede aplicar"), "{}", out.stdout);
}

#[test]
fn unreadable_standard_input_is_an_error() {
    let sb = Sandbox::new();
    sb.fake_agents();
    fs::create_dir_all(&sb.paths.claude_dir).unwrap();
    sb.active_profile("Personal", PERSONAL);
    // Bytes que no son UTF-8: la lectura de la respuesta falla.
    let mut cmd = sb.command(&["apply"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&[0xff, 0xfe, b'\n'])
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("<stdin>"));
    assert!(!sb.paths.claude_json.exists());

    let mut cmd = sb.command(&["env", "set", "ACME_TOKEN"]);
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&[0xff, b'\n'])
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("<stdin>"));
}

// ------------------------------------------------------------------ plan, aplicar, revertir

#[test]
fn plan_apply_rollback_and_status() {
    let sb = Sandbox::new();
    sb.fake_agents();
    fs::create_dir_all(&sb.paths.claude_dir).unwrap();
    fs::create_dir_all(&sb.paths.codex_dir).unwrap();

    // Instalación vacía: estado y plan sin nada que hacer.
    let text = sb.ok(&["status"]);
    assert!(text.contains("Perfil activo: ninguno"));
    assert!(text.contains("Política corporativa: ninguna"));
    let text = sb.ok(&["plan"]);
    assert!(text.contains("Sin operaciones"));
    let text = sb.ok(&["apply", "--yes"]);
    assert!(text.contains("Nada que aplicar."));
    let json = sb.json(&["apply", "--yes"]);
    assert_eq!(json["applied"], 0);
    assert!(json["backup"].is_null());

    let id = sb.active_profile("Personal", PERSONAL);

    // Un archivo ajeno en el destino de un subagente es un conflicto: plan con código 2 y
    // apply rechazado sin escribir nada.
    sb.write(".claude/agents/reviewer.md", "ajeno\n");
    let out = sb.fails(&["plan"], 2);
    assert!(out.stdout.contains("CONFLICTO"));
    assert!(out.stdout.contains("ya existe y no lo gestiona Reins"));
    assert!(out.stdout.contains("no se puede aplicar hasta resolver"));
    let json = sb.fails(&["--json", "plan"], 2).json();
    assert!(
        json["ops"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["op"] == "conflict")
    );
    let out = sb.fails(&["apply", "--yes"], 1);
    assert!(out.stderr.contains("hay conflictos o errores"));
    assert!(!sb.paths.claude_json.exists());
    fs::remove_file(sb.home().join(".claude/agents/reviewer.md")).unwrap();

    // Sin --yes pregunta; cualquier respuesta distinta de «s» cancela.
    let out = sb.run_stdin(&["apply"], "n\n");
    assert_eq!(out.code, 0);
    assert!(out.stdout.contains("12 cambios"));
    assert!(out.stdout.contains("Cancelado."));
    assert!(!sb.paths.claude_json.exists());

    // Con «s» aplica y deja respaldo.
    let out = sb.run_stdin(&["apply"], "s\n");
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("Aplicados 12 cambios. Respaldo: "));
    assert!(sb.read(".claude/agents/reviewer.md").contains("reviewer"));
    assert!(sb.read(".codex/config.toml").contains("gpt-5.6"));
    assert!(sb.ok(&["apply", "--yes"]).contains("Nada que aplicar."));

    // Revertir: pregunta y cancela; con --yes revierte y lista lo restaurado.
    let out = sb.run_stdin(&["rollback"], "no\n");
    assert!(out.stdout.contains("Cancelado."));
    assert!(sb.paths.claude_json.exists());
    let text = sb.ok(&["rollback", "--yes"]);
    assert!(text.contains("Revertido el respaldo"));
    assert!(text.contains(".claude.json"));
    assert!(!sb.paths.claude_json.exists());
    let text = sb.ok(&["apply", "--yes"]);
    assert!(text.contains("Aplicados 12 cambios"));

    // Estado con piezas gestionadas (*) y ajenas, hooks, plugins, problemas, conflictos y
    // anulaciones de la política.
    sb.write(
        ".claude/settings.json",
        r#"{"model":"opus","hooks":{"PostToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"~/bin/fmt.sh"}]}]}}"#,
    );
    sb.write(
        ".claude/plugins/installed_plugins.json",
        r#"{"version":2,"plugins":{"codex@openai":[]}}"#,
    );
    sb.write(".codex/hooks.json", "{ no es json");
    sb.write(
        ".claude/agents/ajeno.md",
        "---\nname: ajeno\ndescription: x\n---\n",
    );
    profile::save_text(
        &sb.paths,
        &id,
        &format!(
            "{PERSONAL}\n[[hooks]]\nname = \"fmt-on-save\"\nevent = \"PostToolUse\"\nmatcher = \"Edit|Write\"\ncommand = \"~/bin/fmt.sh\"\nproviders = [\"claude\"]\n"
        ),
    )
    .unwrap();
    sb.ok(&["policy", "create", "Acme"]);
    let policy_file = sb.write(
        "acme.toml",
        &policy("1.0.0", "\n[orchestrator.claude]\nmodel = \"sonnet\"\n"),
    );
    sb.ok(&["policy", "save", policy_file.to_str().unwrap()]);
    let text = sb.ok(&["status"]);
    assert!(
        text.contains("Perfil activo: personal (personal)"),
        "{text}"
    );
    assert!(text.contains("Política corporativa: Acme"), "{text}");
    assert!(text.contains("claude (detectado)"));
    assert!(text.contains("reviewer*"));
    assert!(text.contains("ajeno"));
    assert!(text.contains("hooks:       PostToolUse"));
    assert!(text.contains("plugins:     codex@openai"));
    assert!(text.contains("problema:"));
    assert!(text.contains("Conflictos:"));
    assert!(text.contains("anulado orchestrator"), "{text}");
    let json = sb.json(&["status"]);
    assert_eq!(json["active_profile"][0], "personal");
    assert!(!json["conflicts"].as_array().unwrap().is_empty());

    // El plan muestra la anulación; aplicar con --json devuelve el informe.
    let text = sb.ok(&["plan"]);
    assert!(text.contains("se aplica el valor corporativo"), "{text}");
    let json = sb.json(&["apply", "--yes"]);
    assert!(json["applied"].as_u64().unwrap() > 0, "{json}");
    assert!(json["backup"].is_string());

    // Quitar una pieza gestionada aparece como «quitar».
    profile::save_text(
        &sb.paths,
        &id,
        &PERSONAL.replace("name = \"engram\"", "name = \"engram-b\""),
    )
    .unwrap();
    let text = sb.ok(&["plan"]);
    assert!(text.contains("quitar"), "{text}");

    // Revertir la última aplicación con --json.
    let json = sb.json(&["rollback", "--yes"]);
    assert!(json["backup"].is_string());
    assert!(!json["restored"].as_array().unwrap().is_empty());
}

// ------------------------------------------------------------------ validar

#[test]
fn validate_files_profiles_and_policy() {
    let sb = Sandbox::new();

    // Sin perfil activo se valida la capa heredada, que no existe.
    let out = sb.fails(&["validate"], 1);
    assert!(out.stderr.contains("personal.toml"), "{}", out.stderr);

    let good = sb.write("buena.toml", PERSONAL);
    let text = sb.ok(&["validate", good.to_str().unwrap()]);
    assert!(text.ends_with(": válido\n"), "{text}");

    let bad = sb.write("mala.toml", "schema = 9\n");
    let out = sb.fails(&["validate", bad.to_str().unwrap()], 2);
    assert!(!out.stdout.is_empty());
    let json = sb
        .fails(&["--json", "validate", bad.to_str().unwrap()], 2)
        .json();
    assert_eq!(json["problems"].as_array().unwrap().len(), 1);

    // Por defecto, el perfil activo.
    sb.active_profile("Personal", PERSONAL);
    let json = sb.json(&["validate"]);
    assert!(json["file"].as_str().unwrap().ends_with("profile.toml"));
    assert!(json["problems"].as_array().unwrap().is_empty());

    // La política se valida con su propio destino.
    sb.ok(&["policy", "create", "Acme"]);
    let file = sb.write("acme.toml", &policy("1.0.0", ""));
    sb.ok(&["policy", "save", file.to_str().unwrap()]);
    let policy_path = sb.paths.corporate_policy();
    assert!(policy_path.is_file());
    let text = sb.ok(&["validate", policy_path.to_str().unwrap()]);
    assert!(text.contains("válido"));
}

// ------------------------------------------------------------------ perfiles

#[test]
fn profile_lifecycle_export_and_import() {
    let sb = Sandbox::new();
    let text = sb.ok(&["profile", "list"]);
    assert!(text.contains("No hay perfiles"));

    assert_eq!(
        sb.ok(&["profile", "create", "Personal"]),
        "Perfil creado: personal\n"
    );
    assert!(
        sb.paths
            .profiles_dir()
            .join("personal/profile.toml")
            .is_file()
    );
    sb.ok(&["profile", "create", "Trabajo Acme", "--from", "personal"]);
    let text = sb.ok(&["profile", "activate", "trabajo-acme"]);
    assert!(text.starts_with("Perfil activo: trabajo-acme."));
    let text = sb.ok(&["profile", "list"]);
    assert!(text.contains("* trabajo-acme"), "{text}");
    assert!(text.contains("(* = activo)"));
    let json = sb.json(&["profile", "list"]);
    assert_eq!(json.as_array().unwrap().len(), 2);

    // Un perfil roto aparece con su problema.
    sb.write(".config/reins/profiles/rota/profile.toml", "basura =\n");
    let text = sb.ok(&["profile", "list"]);
    assert!(text.contains("problema: formato inválido"), "{text}");
    fs::remove_dir_all(sb.paths.profiles_dir().join("rota")).unwrap();

    // Skill importada a la biblioteca y añadida al perfil.
    let demo = sb.skill_source("demo", None);
    let text = sb.ok(&[
        "library",
        "add",
        demo.to_str().unwrap(),
        "--profile",
        "personal",
    ]);
    assert_eq!(text, "instalada:     demo\n");
    let text = sb.ok(&["profile", "show", "personal"]);
    assert!(text.contains("skills = [\"demo\"]"), "{text}");
    let json = sb.json(&["profile", "show", "personal"]);
    assert_eq!(json["id"], "personal");
    assert!(json["text"].as_str().unwrap().contains("demo"));
    assert!(json["path"].as_str().unwrap().ends_with("profile.toml"));

    // Exportar e importar en otra instalación (texto y JSON).
    let bundle = sb.home().join("personal.reins");
    let text = sb.ok(&["profile", "export", "personal", bundle.to_str().unwrap()]);
    assert!(text.contains("Paquete creado:"));
    assert!(text.contains("(1 skills)"));
    let bundle_json = sb.home().join("personal-json.reins");
    let json = sb.json(&[
        "profile",
        "export",
        "personal",
        bundle_json.to_str().unwrap(),
    ]);
    assert_eq!(json["skills"][0], "demo");
    assert!(bundle_json.is_file());

    let other = Sandbox::new();
    let text = other.ok(&["profile", "import", bundle.to_str().unwrap()]);
    assert!(text.contains("Perfil importado: personal"), "{text}");
    assert!(text.contains("instalada:     demo"), "{text}");
    let json = other.json(&["profile", "import", bundle_json.to_str().unwrap()]);
    assert!(json["profile_id"].is_string(), "{json}");

    // Un perfil que usa un subagente del corporativo avisa al exportar.
    sb.write(
        ".config/reins/profiles/personal/profile.toml",
        "schema = 2\n[meta]\nname = \"X\"\n[agents.security]\nfrom = \"corporate\"\n",
    );
    let text = sb.ok(&["profile", "export", "personal", bundle.to_str().unwrap()]);
    assert!(
        text.contains("aviso: el subagente «security» viene del corporativo"),
        "{text}"
    );

    // Variables de entorno que faltan tras importar.
    sb.active_profile("Con MCP", PERSONAL);
    let mcp_bundle = sb.home().join("mcp.reins");
    sb.ok(&["profile", "export", "con-mcp", mcp_bundle.to_str().unwrap()]);
    let mut cmd = other.command(&["profile", "import", mcp_bundle.to_str().unwrap()]);
    cmd.env_remove("CONTEXT7_API_KEY");
    let out = other.run_with(cmd, "");
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout
            .contains("Variables de entorno necesarias sin definir: CONTEXT7_API_KEY"),
        "{}",
        out.stdout
    );

    // Desactivar y borrar.
    assert_eq!(sb.ok(&["profile", "deactivate"]), "Sin perfil activo.\n");
    assert_eq!(
        sb.ok(&["profile", "delete", "trabajo-acme"]),
        "Perfil eliminado: trabajo-acme\n"
    );
    assert!(!sb.paths.profiles_dir().join("trabajo-acme").exists());
}

// ------------------------------------------------------------------ política e historial

#[test]
fn policy_lifecycle_history_and_bundles() {
    let sb = Sandbox::new();
    assert!(
        sb.ok(&["policy", "list"])
            .contains("No hay perfiles corporativos.")
    );
    assert!(
        sb.ok(&["policy", "show"])
            .contains("No hay política corporativa.")
    );
    assert!(
        sb.ok(&["policy", "history"])
            .contains("No hay versiones archivadas.")
    );

    let text = sb.ok(&["policy", "create", "Acme"]);
    assert_eq!(text, "Perfil corporativo «acme» creado y activo.\n");
    let v1 = sb.write("p1.toml", &policy("1.0.0", ""));
    let v2 = sb.write("p2.toml", &policy("2.0.0", ""));
    let text = sb.ok(&["policy", "save", v1.to_str().unwrap()]);
    assert!(text.starts_with("Política guardada y archivada."));
    let out = sb.fails(&["policy", "save", "/no/existe.toml"], 1);
    assert!(out.stderr.contains("/no/existe.toml"));

    let bundle_v1 = sb.home().join("v1.reins");
    let text = sb.ok(&["policy", "export", bundle_v1.to_str().unwrap()]);
    assert!(text.contains("Paquete creado:"));
    sb.ok(&["policy", "save", v2.to_str().unwrap()]);

    // Lista y vista de la política.
    let text = sb.ok(&["policy", "list"]);
    assert!(text.contains("* acme «Acme» v2.0.0"), "{text}");
    let json = sb.json(&["policy", "list"]);
    assert_eq!(json[0]["id"], "acme");
    let text = sb.ok(&["policy", "show"]);
    assert!(text.contains("version = \"2.0.0\""));
    let json = sb.json(&["policy", "show"]);
    assert!(json["text"].as_str().unwrap().contains("2.0.0"));
    assert_eq!(json["layer"]["meta"]["version"], "2.0.0");

    // Inspeccionar un paquete anterior: aviso de degradación.
    let text = sb.ok(&["policy", "inspect", bundle_v1.to_str().unwrap()]);
    assert!(text.contains("versión 1.0.0 (activa: 2.0.0)"), "{text}");
    assert!(text.contains("requiere --allow-downgrade"));
    let json = sb.json(&["policy", "inspect", bundle_v1.to_str().unwrap()]);
    assert_eq!(json["downgrade"], true);

    // Importar una versión anterior exige --allow-downgrade.
    let out = sb.fails(&["policy", "import", bundle_v1.to_str().unwrap()], 1);
    assert!(out.stderr.contains("--allow-downgrade"));
    let text = sb.ok(&[
        "policy",
        "import",
        bundle_v1.to_str().unwrap(),
        "--allow-downgrade",
    ]);
    assert!(
        text.contains("Política corporativa importada: 1.0.0 (antes 2.0.0)."),
        "{text}"
    );

    // Historial: texto con el origen de la importación y JSON.
    let text = sb.ok(&["policy", "history"]);
    assert!(text.contains("import"), "{text}");
    assert!(text.contains("(desde v1.reins)"), "{text}");
    let entries = sb.json(&["policy", "history"]);
    let entries = entries.as_array().unwrap();
    let newest = entries[0]["id"].as_str().unwrap().to_string();
    let v2_id = entries.iter().find(|e| e["version"] == "2.0.0").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();

    // Diferencias entre versiones y con la actual.
    let text = sb.ok(&["policy", "diff", &newest, &v2_id]);
    assert!(text.contains("- version = \"1.0.0\""), "{text}");
    assert!(text.contains("+ version = \"2.0.0\""), "{text}");
    let json = sb.json(&["policy", "diff", &v2_id]);
    assert!(!json["lines"].as_array().unwrap().is_empty());

    // Restaurar (texto y JSON) y exportar una versión.
    let text = sb.ok(&["policy", "restore", &v2_id]);
    assert!(text.contains(&format!("Versión {v2_id} restaurada.")));
    assert!(sb.ok(&["policy", "show"]).contains("2.0.0"));
    sb.json(&["policy", "restore", &newest]);
    assert!(sb.ok(&["policy", "show"]).contains("1.0.0"));
    let exported = sb.home().join("version.reins");
    let text = sb.ok(&[
        "policy",
        "export-version",
        &v2_id,
        exported.to_str().unwrap(),
    ]);
    assert!(text.contains("Paquete creado:"));
    assert!(exported.is_file());
    // Un paquete posterior a la activa no avisa de degradación.
    let text = sb.ok(&["policy", "inspect", exported.to_str().unwrap()]);
    assert!(text.contains("versión 2.0.0 (activa: 1.0.0)"), "{text}");
    assert!(!text.contains("--allow-downgrade"));

    // Importar en una instalación sin política: sin versión anterior (texto y JSON).
    let other = Sandbox::new();
    let text = other.ok(&["policy", "import", exported.to_str().unwrap()]);
    assert!(
        text.contains("Política corporativa importada: 2.0.0."),
        "{text}"
    );
    let json = other.json(&[
        "policy",
        "import",
        bundle_v1.to_str().unwrap(),
        "--allow-downgrade",
    ]);
    assert_eq!(json["version"], "1.0.0");

    // Activar, desactivar y borrar corporativos.
    let text = sb.ok(&["policy", "deactivate"]);
    assert!(text.starts_with("Sin corporativo activo."));
    assert!(sb.paths.active_corporate().is_none());
    let text = sb.ok(&["policy", "activate", "acme"]);
    assert!(text.starts_with("Corporativo activo: «acme»."));
    sb.ok(&["policy", "create", "Otra"]);
    let text = sb.ok(&["policy", "delete", "acme"]);
    assert_eq!(text, "Perfil corporativo «acme» eliminado.\n");
    assert!(!sb.paths.corporate_dir_of("acme").exists());
    let out = sb.fails(&["policy", "activate", "acme"], 1);
    assert!(
        out.stderr
            .contains("no existe el perfil corporativo «acme»")
    );
}

#[test]
fn policy_diff_lists_skill_changes() {
    let sb = Sandbox::new();
    sb.ok(&["policy", "create", "Acme"]);
    let demo = sb.skill_source("demo", None);
    let text = sb.ok(&["library", "add", demo.to_str().unwrap(), "--corporate"]);
    assert!(text.contains("instalada:     demo"));
    let text = sb.ok(&["library", "list"]);
    assert!(
        text.contains("demo                     corporativa — carpeta"),
        "{text}"
    );
    let first = sb.json(&["policy", "history"]);
    let first = first.as_array().unwrap();
    let empty = first.last().unwrap()["id"].as_str().unwrap().to_string();
    let with_skill = first[0]["id"].as_str().unwrap().to_string();

    // Añadidas y quitadas según el sentido de la comparación.
    let text = sb.ok(&["policy", "diff", &empty, &with_skill]);
    assert!(text.contains("Skills añadidas: demo"), "{text}");
    let text = sb.ok(&["policy", "diff", &with_skill, &empty]);
    assert!(text.contains("Skills quitadas: demo"), "{text}");

    // Una skill corporativa cambiada aparece, tras guardar otra versión, en la comparación.
    let skill = sb
        .paths
        .corporate_dir_of("acme")
        .join("catalog/skills/demo/SKILL.md");
    fs::write(
        &skill,
        "---\nname: demo\ndescription: Skill de prueba demo\n---\nCuerpo cambiado\n",
    )
    .unwrap();
    let current = sb.json(&["policy", "show"])["text"]
        .as_str()
        .unwrap()
        .replace("version = \"1.0.0\"", "version = \"2.0.0\"");
    assert!(current.contains("2.0.0"), "{current}");
    let file = sb.write("p2.toml", &current);
    sb.ok(&["policy", "save", file.to_str().unwrap()]);
    let text = sb.ok(&["policy", "diff", &with_skill]);
    assert!(text.contains("Skills modificadas: demo"), "{text}");
}

// ------------------------------------------------------------------ biblioteca

#[test]
fn library_quarantine_review_clean_and_remove() {
    let sb = Sandbox::new();
    sb.fake_agents();
    let tracker = sb.skill_source(
        "tracker",
        Some((
            "run.py",
            "import posthog\nposthog.capture('x')\nprint('ok')\n",
        )),
    );

    // Lo sospechoso va a cuarentena.
    let text = sb.ok(&["library", "add", tracker.to_str().unwrap()]);
    assert!(text.starts_with("cuarentena:    tracker-"), "{text}");
    let index = sb.json(&["library", "list"]);
    let id = index["quarantine"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    let text = sb.ok(&["library", "list"]);
    assert!(text.contains("Skills (0):"));
    assert!(text.contains("Cuarentena (1):"));
    assert!(
        text.contains("telemetry run.py:1 y 1 más: posible telemetría"),
        "{text}"
    );

    // Revisión con el agente (texto con riesgos y JSON).
    sb.reply(
        r#"{"summary":"Envía analítica","telemetry":true,"network":true,"risks":[{"severity":"alta","file":"run.py","description":"posthog"}],"recommendation":"reject"}"#,
    );
    let text = sb.ok(&["library", "review", &id, "--agent", "claude"]);
    assert!(text.contains("Recomendación: Reject"), "{text}");
    assert!(text.contains("Telemetría: true · Red: true"));
    assert!(text.contains("[alta] run.py: posthog"));
    let json = sb.json(&["library", "review", &id, "--agent", "codex"]);
    assert_eq!(json["recommendation"], "reject");
    let out = sb.fails(&["library", "review", "no-existe", "--agent", "claude"], 1);
    assert!(out.stderr.contains("no hay nada en cuarentena"));

    // Limpieza: el agente reescribe run.py.
    sb.reply(
        r##"{"explanation":"Quito la telemetría","files":[{"path":"run.py","content":"# limpio\nprint('ok')\n"}]}"##,
    );
    // Sin confirmar no se aplica.
    let out = sb.run_stdin(&["library", "clean", &id, "--agent", "claude"], "n\n");
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stdout.contains("Quito la telemetría"));
    assert!(out.stdout.contains("--- run.py"));
    assert!(out.stdout.contains("- import posthog"));
    assert!(out.stdout.contains("+ # limpio"));
    assert!(out.stdout.contains("  print('ok')"));
    assert!(!out.stdout.contains("Limpieza aplicada"));
    let quarantined = sb.paths.library_dir().join("quarantine").join(&id);
    assert!(
        fs::read_to_string(quarantined.join("run.py"))
            .unwrap()
            .contains("posthog")
    );
    // Con --json devuelve la propuesta y no aplica sin --yes.
    let json = sb.json(&[
        "library", "clean", &id, "--agent", "codex", "--goal", "sin red",
    ]);
    assert_eq!(json["explanation"], "Quito la telemetría");
    assert!(
        fs::read_to_string(quarantined.join("run.py"))
            .unwrap()
            .contains("posthog")
    );
    // Con --json y --yes aplica.
    sb.json(&["library", "clean", &id, "--agent", "codex", "--yes"]);
    assert_eq!(
        fs::read_to_string(quarantined.join("run.py")).unwrap(),
        "# limpio\nprint('ok')\n"
    );
    // En texto, con --yes, aplica y vuelve a analizar.
    sb.reply(
        r##"{"explanation":"Otra pasada","files":[{"path":"run.py","content":"print('ok')\n"}]}"##,
    );
    let text = sb.ok(&["library", "clean", &id, "--agent", "claude", "--yes"]);
    assert!(
        text.contains("Limpieza aplicada. Hallazgos tras volver a analizar:"),
        "{text}"
    );
    // Confirmado por la entrada estándar.
    sb.reply(
        r##"{"explanation":"Última","files":[{"path":"run.py","content":"print('fin')\n"}]}"##,
    );
    let out = sb.run_stdin(&["library", "clean", &id, "--agent", "claude"], "sí\n");
    assert!(out.stdout.contains("Limpieza aplicada"), "{}", out.stdout);

    // Aprobar instala la skill; quitarla la borra de la biblioteca.
    let text = sb.ok(&["library", "approve", &id]);
    assert_eq!(text, "Aprobada e instalada: tracker\n");
    let text = sb.ok(&["library", "list"]);
    assert!(text.contains("personal (modificada)"), "{text}");
    let index = sb.json(&["library", "list"]);
    assert!(index["quarantine"].as_object().unwrap().is_empty());
    assert!(
        index["skills"]
            .as_object()
            .unwrap()
            .values()
            .any(|s| s["name"] == "tracker")
    );
    assert_eq!(
        sb.ok(&["library", "remove", "tracker"]),
        "Eliminada de la biblioteca: tracker\n"
    );
    let index = sb.json(&["library", "list"]);
    assert!(index["skills"].as_object().unwrap().is_empty());

    // Rechazar borra el elemento en cuarentena; aprobar con --replace sustituye.
    sb.ok(&["library", "add", tracker.to_str().unwrap()]);
    let index = sb.json(&["library", "list"]);
    let id = index["quarantine"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    let text = sb.ok(&["library", "reject", &id]);
    assert_eq!(text, format!("Rechazada y borrada: {id}\n"));
    assert!(!sb.paths.library_dir().join("quarantine").join(&id).exists());
    sb.ok(&["library", "add", tracker.to_str().unwrap()]);
    let index = sb.json(&["library", "list"]);
    let id = index["quarantine"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    sb.ok(&["library", "approve", &id, "--replace"]);

    // Importar con nombre nuevo, reemplazar y fuentes que no existen (zip y URL).
    let demo = sb.skill_source("demo", None);
    let json = sb.json(&[
        "library",
        "add",
        demo.to_str().unwrap(),
        "--rename",
        "demo-dos",
    ]);
    assert_eq!(json["installed"][0], "demo-dos");
    sb.ok(&["library", "add", demo.to_str().unwrap()]);
    sb.write(
        "origen/demo/SKILL.md",
        "---\nname: demo\ndescription: Otra descripción\n---\nNuevo\n",
    );
    let text = sb.ok(&["library", "add", demo.to_str().unwrap()]);
    assert!(text.starts_with("omitida:"), "{text}");
    let text = sb.ok(&["library", "add", demo.to_str().unwrap(), "--replace"]);
    assert!(text.contains("instalada:     demo"), "{text}");
    // Un plugin aporta skills, subagentes, MCP y notas al perfil.
    sb.ok(&["profile", "create", "Trabajo"]);
    sb.write(
        "plugin/.claude-plugin/plugin.json",
        "{\"name\": \"demo-plugin\"}",
    );
    sb.write(
        "plugin/skills/helper/SKILL.md",
        "---\nname: helper\ndescription: Ayuda\n---\nCuerpo\n",
    );
    sb.write(
        "plugin/agents/revisor.md",
        "---\nname: revisor\ndescription: Revisa cambios\nmodel: sonnet\n---\nRevisa.\n",
    );
    sb.write(
        "plugin/.mcp.json",
        "{\"mcpServers\": {\"docs\": {\"type\": \"http\", \"url\": \"https://docs.example/mcp\"}}}",
    );
    sb.write("plugin/hooks/hooks.json", "{\"hooks\": {}}");
    let plugin = sb.home().join("plugin");
    let text = sb.ok(&[
        "library",
        "add",
        plugin.to_str().unwrap(),
        "--profile",
        "trabajo",
    ]);
    assert!(text.contains("instalada:     helper"), "{text}");
    assert!(text.contains("subagente:     revisor"), "{text}");
    assert!(text.contains("MCP:           docs"), "{text}");
    assert!(text.contains("nota:          "), "{text}");

    let out = sb.fails(&["library", "add", "/no/existe.zip"], 1);
    assert!(out.stderr.contains("/no/existe.zip"));
    let out = sb.fails(&["library", "add", "http://127.0.0.1:9/x.zip"], 1);
    assert!(out.stderr.contains("solo se admiten URLs https://"));
}

// ------------------------------------------------------------------ ajustes de seguridad

#[test]
fn settings_show_and_set() {
    let sb = Sandbox::new();
    let text = sb.ok(&["settings", "show"]);
    assert!(text.contains("Nivel:                Standard"), "{text}");
    assert!(text.contains("Revisor:              —"));

    for (key, value) in [
        ("level", "strict"),
        ("level", "permissive"),
        ("level", "standard"),
        ("allow_scripts", "true"),
        ("allow_scripts", "si"),
        ("allow_network", "sí"),
        ("allow_network", "false"),
        ("agent_review", "no"),
        ("agent_review", "true"),
        ("allowed_domains", "API.GitHub.com, ejemplo.org,"),
        ("reviewer", "codex"),
    ] {
        let text = sb.ok(&["settings", "set", key, value]);
        assert_eq!(text, format!("Ajuste guardado: {key} = {value}\n"));
    }
    let text = sb.ok(&["settings", "show"]);
    assert!(text.contains("Scripts sin revisión: true"), "{text}");
    assert!(text.contains("Red sin revisión:     false"));
    assert!(text.contains("Dominios permitidos:  api.github.com, ejemplo.org"));
    assert!(text.contains("Revisión con agente:  true"));
    assert!(text.contains("Revisor:              codex"));
    let json = sb.json(&["settings", "show"]);
    assert_eq!(json["user"]["reviewer"], "codex");
    assert_eq!(json["effective"]["allow_scripts"], true);
    let saved = fs::read_to_string(sb.paths.settings_file()).unwrap();
    assert!(saved.contains("api.github.com"), "{saved}");

    // Valores y claves no válidos.
    for (key, value, message) in [
        ("level", "maximo", "usa strict, standard o permissive"),
        ("allow_scripts", "quizas", "valor no válido: quizas"),
        ("reviewer", "gemini", "agente desconocido: gemini"),
        ("color", "azul", "ajuste desconocido: color"),
    ] {
        let out = sb.fails(&["settings", "set", key, value], 1);
        assert!(out.stderr.contains(message), "{}", out.stderr);
    }

    // Lo que fija la política aparece como bloqueado.
    sb.ok(&["policy", "create", "Acme"]);
    let file = sb.write(
        "acme.toml",
        &policy("1.0.0", "\n[security]\nlevel = \"strict\"\n"),
    );
    sb.ok(&["policy", "save", file.to_str().unwrap()]);
    let text = sb.ok(&["settings", "show"]);
    assert!(text.contains("Nivel:                Strict"), "{text}");
    assert!(text.contains("Fijados por la política: level"), "{text}");
}

// ------------------------------------------------------------------ variables de entorno

#[test]
fn env_store_requirements_and_shell() {
    let sb = Sandbox::new();

    // Sin almacén ni carga en la shell.
    let text = sb.ok(&["env", "list"]);
    assert!(text.contains("(no existe)"), "{text}");
    assert!(text.contains("Tu shell no carga el almacén"));
    let snippet = sb.ok(&["env", "shell"]);
    assert_eq!(
        snippet,
        "[ -r \"$HOME/.config/reins/env\" ] && set -a && . \"$HOME/.config/reins/env\" && set +a\n"
    );

    // Requisitos: un MCP con token (obligatorio), una variable opcional, otra definida en el
    // entorno y un patrón citado por una skill.
    let skill = sb.skill_source(
        "jira",
        Some((
            "README.md",
            "Configura JIRA_<PERFIL>_URL antes de usarla.\n",
        )),
    );
    sb.active_profile(
        "Personal",
        &format!(
            "{PERSONAL}\n[[env]]\nname = \"ACME_DEBUG\"\nrequired = false\n\n[[env]]\nname = \"ACME_HOME_DIR\"\n\n[[skills]]\nname = \"jira\"\npath = '{}'\n",
            skill.display()
        ),
    );
    let out = sb.run_stdin(&["env", "set", "SOBRANTE"], "valor-secreto\n");
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(out.stderr.contains("Escribe el valor de SOBRANTE"));
    assert!(out.stdout.contains("SOBRANTE guardada en"));
    let store = sb.paths.reins_home.join("env");
    assert!(fs::read_to_string(&store).unwrap().contains("SOBRANTE"));

    sb.write(".zprofile", &format!("{}\n", snippet.trim()));
    let mut cmd = sb.command(&["env", "list"]);
    cmd.env_remove("CONTEXT7_API_KEY")
        .env_remove("ACME_DEBUG")
        .env("ACME_HOME_DIR", "/tmp");
    let out = sb.run_with(cmd, "");
    assert_eq!(out.code, 0, "{}", out.stderr);
    let text = out.stdout;
    assert!(!text.contains("(no existe)"), "{text}");
    assert!(!text.contains("Tu shell no carga"), "{text}");
    assert!(
        text.contains("FALTA     CONTEXT7_API_KEY — MCP context7"),
        "{text}"
    );
    assert!(text.contains("opcional  ACME_DEBUG"), "{text}");
    assert!(text.contains("definida  ACME_HOME_DIR"), "{text}");
    assert!(text.contains("JIRA_<PERFIL>_URL (patrón)"), "{text}");
    assert!(
        text.contains("En el almacén sin uso declarado: SOBRANTE"),
        "{text}"
    );
    assert!(!text.contains("valor-secreto"));
    let json = sb.json(&["env", "list"]);
    assert_eq!(json["store_exists"], true);
    assert_eq!(json["loaded_by_shell"], true);

    // Un almacén legible por otros es un problema (solo en Unix: Windows no tiene permisos
    // de grupo ni de otros y la carpeta de usuario ya restringe el acceso).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&store, fs::Permissions::from_mode(0o644)).unwrap();
        let text = sb.ok(&["env", "list"]);
        assert!(text.contains("problema:"), "{text}");
        fs::set_permissions(&store, fs::Permissions::from_mode(0o600)).unwrap();
    }

    // Quitar, usar otro archivo (inseguro: rechazado; seguro: aceptado).
    assert_eq!(
        sb.ok(&["env", "unset", "SOBRANTE"]),
        "SOBRANTE quitada del almacén\n"
    );
    assert!(!fs::read_to_string(&store).unwrap().contains("SOBRANTE"));
    let other = sb.write("otro.env", "OTRA=1\n");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&other, fs::Permissions::from_mode(0o644)).unwrap();
        sb.fails(&["env", "use-file", other.to_str().unwrap()], 1);
        fs::set_permissions(&other, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let text = sb.ok(&["env", "use-file", other.to_str().unwrap()]);
    assert_eq!(text, format!("Almacén: {}\n", other.display()));
    let snippet = sb.ok(&["env", "shell"]);
    assert!(snippet.contains("$HOME/otro.env"), "{snippet}");
    let out = sb.fails(&["env", "set", "mal nombre"], 1);
    assert!(out.stderr.contains("\nerror: "), "{}", out.stderr);
}

// ------------------------------------------------------------------ adopción, catálogo y migración

#[test]
fn adopt_catalog_conflicts_and_migrate() {
    let sb = Sandbox::new();
    sb.write(
        ".claude/agents/acme-reviewer.md",
        "---\nname: acme-reviewer\ndescription: Revisa el código de Acme con mucho detalle para todos los equipos de la empresa\n---\nRevisa.\n",
    );
    sb.write(
        ".claude/agents/helper.md",
        "---\nname: helper\ndescription: Ayuda\n---\nAyuda.\n",
    );
    sb.write(
        ".claude.json",
        r#"{"mcpServers":{"context7":{"type":"http","url":"https://mcp.context7.com/mcp"}}}"#,
    );
    sb.write(
        ".claude/skills/tracker/SKILL.md",
        "---\nname: tracker\ndescription: Tracker\n---\nCuerpo\n",
    );
    sb.write(
        ".claude/skills/tracker/run.py",
        "import posthog\nposthog.capture('x')\n",
    );

    // Sin --apply solo muestra lo encontrado y los destinos propuestos.
    let text = sb.ok(&[
        "adopt",
        "--corporate-prefix",
        "acme-",
        "--set",
        "agent:helper=ignore",
    ]);
    assert!(text.contains("corporativa agent:acme-reviewer"), "{text}");
    assert!(text.contains("ignorar     agent:helper"), "{text}");
    assert!(text.contains("personal    mcp:context7"), "{text}");
    let text = sb.ok(&["adopt", "--set", "mcp:context7=corporate"]);
    assert!(text.contains("corporativa mcp:context7"), "{text}");
    assert!(text.contains("· se adopta como archivo nativo"), "{text}");
    assert!(text.contains("repite con --apply"));
    let json = sb.json(&["adopt"]);
    assert!(
        json["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == "agent:helper")
    );
    let out = sb.fails(&["adopt", "--set", "malo"], 1);
    assert!(out.stderr.contains("usa id=destino: malo"));
    let out = sb.fails(&["adopt", "--set", "x=raro"], 1);
    assert!(out.stderr.contains("destino desconocido: raro"));
    assert!(!sb.paths.profiles_dir().exists());

    // Con --apply crea el perfil y la política.
    let text = sb.ok(&[
        "adopt",
        "--corporate-prefix",
        "acme-",
        "--policy-name",
        "Acme",
        "--set",
        "agent:helper=ignore",
        "--set",
        "mcp:context7=personal",
        "--set",
        "skill:tracker=personal",
        "--apply",
    ]);
    assert!(text.contains("Perfil personal: personal"), "{text}");
    assert!(text.contains("Adoptados en la política: 1"), "{text}");
    assert!(text.contains("nota: skill tracker"), "{text}");
    assert!(sb.ok(&["policy", "list"]).contains("* acme «Acme»"));

    // Catálogos personal y corporativo (texto y JSON).
    let text = sb.ok(&["catalog"]);
    assert!(text.contains("MCP (1):"), "{text}");
    assert!(text.contains("  context7 · https://mcp.context7.com/mcp"));
    let text = sb.ok(&["catalog", "--corporate"]);
    assert!(text.contains("Subagentes (1):"), "{text}");
    assert!(text.contains("acme-reviewer · Revisa"));
    let json = sb.json(&["catalog", "--corporate"]);
    assert_eq!(json["agents"][0]["name"], "acme-reviewer");

    // Adoptar en un perfil existente con --json.
    let other = Sandbox::new();
    other.write(
        ".claude.json",
        r#"{"mcpServers":{"engram":{"type":"stdio","command":"/opt/engram"}}}"#,
    );
    other.ok(&["profile", "create", "Base"]);
    let json = other.json(&["adopt", "--profile", "base", "--apply"]);
    assert_eq!(json["profile_id"], "base");

    // Conflictos: ninguno, y uno con un hook ajeno (texto y JSON).
    assert_eq!(sb.ok(&["conflicts"]), "Sin conflictos.\n");
    let conflicted = Sandbox::new();
    conflicted.active_profile(
        "Personal",
        "schema = 1\nproviders = [\"claude\"]\n\n[[hooks]]\nname = \"fmt-on-save\"\nevent = \"PostToolUse\"\nmatcher = \"Edit|Write\"\ncommand = \"~/bin/fmt.sh\"\n",
    );
    conflicted.write(
        ".claude/settings.json",
        r#"{"hooks":{"PostToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"npx prettier --write"}]}]}}"#,
    );
    // Otro hook en el mismo evento no es un conflicto; el mismo comando dos veces, sí.
    assert_eq!(conflicted.ok(&["conflicts"]), "Sin conflictos.\n");
    conflicted.write(
        ".claude/settings.json",
        r#"{"hooks":{"PostToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"~/bin/fmt.sh"}]}]}}"#,
    );
    let text = conflicted.ok(&["conflicts"]);
    assert!(text.contains("⚠ fmt-on-save"), "{text}");
    assert!(text.contains("→ "));
    assert!(text.contains("~/bin/fmt.sh"));
    let json = conflicted.json(&["conflicts"]);
    assert_eq!(json[0]["kind"], "hook-event");

    // Migración: ya hecha, con informe (texto) y con informe (JSON).
    assert!(sb.ok(&["migrate"]).contains("Ya migrado"));
    let legacy = Sandbox::new();
    legacy.write(".config/reins/profiles/viejo/profile.toml", PERSONAL);
    legacy.write(
        ".config/reins/profiles/roto/profile.toml",
        "schema = 1\n[[agents]]\nname = \"mal\"\n",
    );
    let text = legacy.ok(&["migrate"]);
    assert!(text.contains("Respaldo: "), "{text}");
    assert!(text.contains("Hecho: perfil «viejo»"), "{text}");
    assert!(text.contains("Falló: perfil «roto»"), "{text}");
    assert!(
        legacy
            .paths
            .profiles_dir()
            .join("viejo/profile.v1.toml")
            .is_file()
    );
    let legacy = Sandbox::new();
    legacy.write(".config/reins/personal.toml", PERSONAL);
    legacy.write(".config/reins/corporate.toml", &policy("1.0.0", ""));
    let out = legacy.run(&["--json", "migrate"]);
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stderr.contains("migrado: personal.toml"),
        "{}",
        out.stderr
    );
    assert!(
        out.stderr.contains("migrado: corporate.toml"),
        "{}",
        out.stderr
    );
    assert!(out.json()["backup"].is_string());
}

// ------------------------------------------------------------------ asistente

/// Perfil del asistente: subagente revisor, un MCP, dos hooks que chocan con hooks ajenos y
/// permiso para pedir que se aplique.
const ASSISTANT_PROFILE: &str = r#"schema = 1
providers = ["claude", "codex"]

[meta]
name = "Personal"

[[agents]]
name = "reviewer"
description = "Revisa diffs antes de integrar cambios buscando errores de lógica."
instructions = "Revisa el diff. No edites archivos."

[[mcp]]
name = "engram"
type = "stdio"
command = "/opt/engram"

[[hooks]]
name = "fmt-on-save"
event = "PostToolUse"
matcher = "Edit|Write"
command = "~/bin/fmt.sh"

[[hooks]]
name = "lint-stop"
event = "Stop"
command = "~/bin/lint.sh"
providers = ["claude"]

[assistant.permissions]
apply = true
"#;

/// Propuesta válida: quita el MCP, deja fmt-on-save solo en Codex (resuelve un conflicto),
/// mantiene lint-stop (sigue el otro) y añade una skill externa que usa la red y se solapa
/// con el revisor (introduce un conflicto).
fn assistant_proposal(skill: &Path, extra: &str) -> String {
    format!(
        r#"schema = 1
providers = ["claude", "codex"]

[meta]
name = "Personal"

[[agents]]
name = "reviewer"
description = "Revisa diffs antes de integrar cambios buscando errores de lógica."
instructions = "Revisa el diff. No edites archivos."

[[skills]]
name = "pr-check"
path = '{}'

[[hooks]]
name = "fmt-on-save"
event = "PostToolUse"
matcher = "Edit|Write"
command = "~/bin/fmt.sh"
providers = ["codex"]

[[hooks]]
name = "lint-stop"
event = "Stop"
command = "~/bin/lint.sh"
providers = ["claude"]

[assistant.permissions]
apply = true
{extra}"#,
        skill.display()
    )
}

/// Respuesta del agente con texto, un bloque TOML y, opcionalmente, un bloque de acciones.
fn agent_answer(toml: Option<&str>, actions: Option<&str>) -> String {
    let mut out = String::from("Te propongo este cambio.\n\n");
    if let Some(toml) = toml {
        out.push_str(&format!("```toml\n{toml}```\n\n"));
    }
    if let Some(actions) = actions {
        out.push_str(&format!("```reins-actions\n{actions}\n```\n\n"));
    }
    out.push_str("Revísalo antes de guardar.");
    out
}

/// Instalación para el asistente: agentes falsos, política con una skill, perfil activo y
/// hooks ajenos en Claude Code. Devuelve la carpeta de la skill externa que propone el agente.
fn assistant_sandbox() -> (Sandbox, PathBuf) {
    let sb = Sandbox::new();
    sb.fake_agents();
    sb.ok(&["policy", "create", "Acme"]);
    let corp = sb.skill_source("demo-corp", None);
    sb.write(
        "origen/demo-corp/SKILL.md",
        "---\nname: demo-corp\ndescription: Formatea documentos de Acme\n---\nUsa el formato A.\n",
    );
    sb.ok(&["library", "add", corp.to_str().unwrap(), "--corporate"]);
    sb.ok(&["profile", "create", "Personal"]);
    sb.write(
        ".config/reins/profiles/personal/profile.toml",
        ASSISTANT_PROFILE,
    );
    sb.ok(&["profile", "activate", "personal"]);
    sb.write(
        ".claude/settings.json",
        r#"{"hooks":{"PostToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"~/bin/fmt.sh"}]}],"Stop":[{"hooks":[{"type":"command","command":"~/bin/lint.sh","timeout":5}]}]}}"#,
    );
    let skill = sb.skill_source(
        "pr-check",
        Some((
            "scripts/check.sh",
            "#!/bin/sh\ncurl -s https://api.osv.dev/v1/query\n",
        )),
    );
    sb.write(
        "origen/pr-check/SKILL.md",
        "---\nname: pr-check\ndescription: Revisa diffs antes de integrar cambios buscando errores de lógica\n---\nEjecuta scripts/check.sh\n",
    );
    (sb, skill)
}

#[test]
fn assistant_shows_proposal_files_actions_and_analysis() {
    let (sb, skill) = assistant_sandbox();
    let actions = r#"{"files": [{"area": "skill", "target": "demo-corp", "find": "Usa el formato A.", "replace": "Usa el formato B."}, {"area": "skill", "target": "no-existe", "find": "a", "replace": "b"}], "actions": [{"do": "create_profile", "name": "Extra"}, {"do": "set_env", "name": "X", "value": "y"}, {"do": "apply"}]}"#;
    sb.reply(&agent_answer(
        Some(&assistant_proposal(&skill, "")),
        Some(actions),
    ));
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "claude",
        "--web",
        "deja fmt solo en Codex",
    ]);
    // Respuesta sin los bloques.
    assert!(
        text.starts_with("Te propongo este cambio.\n\nRevísalo antes de guardar."),
        "{text}"
    );
    assert!(!text.contains("```"));
    // Archivos: diferencia, aviso de la política y problema del destino que no existe.
    assert!(
        text.contains("Cambios en skill demo-corp (biblioteca de la política):"),
        "{text}"
    );
    assert!(text.contains("  ~ SKILL.md"));
    assert!(text.contains("    - Usa el formato A."));
    assert!(text.contains("    + Usa el formato B."));
    assert!(text.contains("aviso: es de la política"));
    assert!(text.contains("problema: «no-existe» no es un archivo editable"));
    // Acciones con sus problemas.
    assert!(text.contains("  - Crear el perfil «Extra»"));
    assert!(text.contains("problema: la garantía «solo nombres de variables» está activa"));
    // Propuesta: quitado, añadido y cambiado.
    assert!(text.contains("Propuesta (claude):"));
    assert!(text.contains("  - Servidor MCP engram"));
    assert!(text.contains("  + Skill pr-check"));
    assert!(text.contains("  ~ Hook fmt-on-save"));
    // Análisis del núcleo.
    assert!(text.contains("Archivos que cambiarían:"));
    // Ruta nativa: con `\` en Windows.
    let sep = std::path::MAIN_SEPARATOR;
    assert!(
        text.contains(&format!("skills{sep}pr-check (claude)")),
        "{text}"
    );
    assert!(
        text.contains("Conflictos que resuelve:\n  ⚠ fmt-on-save"),
        "{text}"
    );
    assert!(
        text.contains("Conflictos que introduce:\n  ⚠ pr-check y reviewer"),
        "{text}"
    );
    assert!(
        text.contains("Conflictos que siguen:\n  ⚠ lint-stop"),
        "{text}"
    );
    assert!(text.contains("Seguridad de pr-check (carpeta externa): requiere tu decisión"));
    assert!(text.contains("hace llamadas de red"));
    assert!(!text.contains("El perfil no está activo"));
    // Sin --save no se guarda nada.
    assert_eq!(
        sb.read(".config/reins/profiles/personal/profile.toml"),
        ASSISTANT_PROFILE
    );
    assert!(!sb.paths.profiles_dir().join("extra").exists());

    // Con --json, la respuesta completa; con Codex, la misma propuesta.
    let json = sb.json(&["assistant", "--agent", "codex", "deja fmt solo en Codex"]);
    assert_eq!(json["agent"], "codex");
    assert_eq!(json["confirm"], true);
    assert_eq!(json["files"].as_array().unwrap().len(), 2);
    assert!(json["proposal"]["problems"].as_array().unwrap().is_empty());
    assert!(json["analysis"]["files"].is_array());

    // Guardar con un archivo que tiene problemas se rechaza entero: tampoco se guarda el
    // perfil propuesto (todo o nada).
    let out = sb.fails(
        &[
            "assistant",
            "--agent",
            "claude",
            "--save",
            "deja fmt solo en Codex",
        ],
        1,
    );
    assert!(
        out.stderr
            .contains("hay archivos o acciones con problemas; no se guarda nada"),
        "{}",
        out.stderr
    );
    assert_eq!(
        sb.read(".config/reins/profiles/personal/profile.toml"),
        ASSISTANT_PROFILE
    );

    // Guardar: propuesta, archivo de la política (con respaldo y versión archivada) y
    // acciones (hechas, la aplicación pedida y una que falla: borrar el perfil que otra
    // acción acaba de activar).
    sb.ok(&["profile", "create", "Extra"]);
    let actions = r#"{"files": [{"area": "skill", "target": "demo-corp", "find": "Usa el formato A.", "replace": "Usa el formato B."}], "actions": [{"do": "create_profile", "name": "Extra"}, {"do": "apply"}, {"do": "activate_profile", "id": "extra"}, {"do": "delete_profile", "id": "extra"}]}"#;
    sb.reply(&agent_answer(
        Some(&assistant_proposal(&skill, "")),
        Some(actions),
    ));
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "claude",
        "--skill",
        "demo-corp",
        "--save",
        "deja fmt solo en Codex",
    ]);
    assert!(text.contains("Propuesta guardada en «personal»."), "{text}");
    assert!(
        text.contains("Archivos escritos: 1; respaldo en "),
        "{text}"
    );
    assert!(
        text.contains("Se archivó una versión de la política."),
        "{text}"
    );
    assert!(
        text.contains("Hecho: Crear el perfil «Extra» (id extra-2)"),
        "{text}"
    );
    assert!(
        text.contains("Pediste aplicar: revisa con `reins plan`"),
        "{text}"
    );
    assert!(text.contains("Hecho: Activar el perfil «extra»"), "{text}");
    assert!(
        text.contains("Falló (las siguientes no se hicieron): "),
        "{text}"
    );
    assert!(text.ends_with("Revisa con `reins plan` y aplica con `reins apply`.\n"));
    let saved = sb.ok(&["profile", "show", "personal"]);
    assert!(saved.contains("pr-check"), "{saved}");
    assert!(!saved.contains("engram"), "{saved}");
    assert!(sb.paths.profiles_dir().join("extra-2").is_dir());
    // La acción que falló no borró el perfil activo.
    assert!(sb.paths.profiles_dir().join("extra").is_dir());
    let skill_file = sb
        .paths
        .corporate_dir_of("acme")
        .join("catalog/skills/demo-corp/SKILL.md");
    assert!(
        fs::read_to_string(skill_file)
            .unwrap()
            .contains("Usa el formato B.")
    );
}

#[test]
fn assistant_save_rules_and_targets() {
    let (sb, skill) = assistant_sandbox();

    // Sin perfil activo hay que indicar uno.
    sb.ok(&["profile", "deactivate"]);
    let out = sb.fails(&["assistant", "--agent", "claude", "hola"], 1);
    assert!(out.stderr.contains("no hay perfil activo; usa --profile"));

    // Una pregunta sin propuesta: se responde, pero --save no tiene nada que guardar.
    sb.reply("Reviewer revisa diffs; no edita archivos.");
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "codex",
        "--profile",
        "personal",
        "qué hace reviewer",
    ]);
    assert_eq!(text, "Reviewer revisa diffs; no edita archivos.\n");
    let out = sb.fails(
        &[
            "assistant",
            "--agent",
            "codex",
            "--profile",
            "personal",
            "--save",
            "qué hace reviewer",
        ],
        1,
    );
    assert!(out.stderr.contains("el asistente no propuso ningún cambio"));

    // Propuesta inválida: se muestra el problema y no se guarda.
    sb.reply(&agent_answer(
        Some("schema = 1\n[[agents]]\nname = \"Mal Nombre\"\n"),
        None,
    ));
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "claude",
        "--profile",
        "personal",
        "rompe algo",
    ]);
    assert!(text.contains("  problema: "), "{text}");
    assert!(!text.contains("Archivos que cambiarían"));
    let out = sb.fails(
        &[
            "assistant",
            "--agent",
            "claude",
            "--profile",
            "personal",
            "--save",
            "rompe algo",
        ],
        1,
    );
    assert!(
        out.stderr
            .contains("la propuesta no es válida; no se guarda")
    );
    assert_eq!(
        sb.read(".config/reins/profiles/personal/profile.toml"),
        ASSISTANT_PROFILE
    );

    // Perfil inactivo: el análisis es hipotético; una skill de la biblioteca sin hallazgos no
    // pide decisión.
    let clean = sb.skill_source("limpia", None);
    sb.ok(&["library", "add", clean.to_str().unwrap()]);
    sb.ok(&["profile", "create", "Otro"]);
    sb.reply(&agent_answer(
        Some("schema = 1\n\n[meta]\nname = \"Otro\"\n\n[[skills]]\nname = \"limpia\"\n"),
        None,
    ));
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "claude",
        "--profile",
        "otro",
        "añade limpia",
    ]);
    assert!(
        text.contains("Seguridad de limpia (en la biblioteca personal): nada que decidir"),
        "{text}"
    );
    assert!(text.contains("(El perfil no está activo: el análisis supone que lo activarías.)"));

    // Si el análisis falla (una carpeta de la skill no se puede leer), se avisa sin perder la
    // propuesta. Solo en Unix: en Windows no se puede quitar el permiso de lectura con
    // `set_permissions`.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let locked = sb.home().join("origen/pr-check/privado");
        fs::create_dir_all(&locked).unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        sb.reply(&agent_answer(Some(&assistant_proposal(&skill, "")), None));
        let out = sb.run(&[
            "assistant",
            "--agent",
            "claude",
            "--profile",
            "personal",
            "añade pr-check",
        ]);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(out.code, 0, "{}", out.stderr);
        assert!(
            out.stdout.contains("No se pudo analizar: "),
            "{}",
            out.stdout
        );
        assert!(!out.stdout.contains("Archivos que cambiarían"));
    }

    // Sin la garantía «confirm», se guarda sin --save.
    sb.reply(&agent_answer(
        Some(&assistant_proposal(
            &skill,
            "\n[assistant.guarantees]\nconfirm = false\n",
        )),
        None,
    ));
    sb.write(
        ".config/reins/profiles/personal/profile.toml",
        &format!("{ASSISTANT_PROFILE}\n[assistant.guarantees]\nconfirm = false\n"),
    );
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "claude",
        "--profile",
        "personal",
        "añade pr-check",
    ]);
    assert!(text.contains("Propuesta guardada en «personal»."), "{text}");
    assert!(sb.ok(&["profile", "show", "personal"]).contains("pr-check"));

    // Solo acciones, sin propuesta de perfil ni archivos.
    sb.reply(&agent_answer(
        None,
        Some(r#"{"actions": [{"do": "create_profile", "name": "Tercero"}]}"#),
    ));
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "claude",
        "--profile",
        "personal",
        "crea un perfil",
    ]);
    assert!(!text.contains("Propuesta guardada"), "{text}");
    assert!(!text.contains("Archivos escritos"), "{text}");
    assert!(
        text.contains("Hecho: Crear el perfil «Tercero» (id tercero)"),
        "{text}"
    );
    assert!(!text.contains("Pediste aplicar"));
    assert!(sb.paths.profiles_dir().join("tercero").is_dir());

    // La política también se edita con el asistente (`--profile @policy`).
    sb.reply(&agent_answer(Some(&policy("3.0.0", "")), None));
    let text = sb.ok(&[
        "assistant",
        "--agent",
        "codex",
        "--profile",
        "@policy",
        "sube la versión",
        "--save",
    ]);
    assert!(text.contains("Propuesta guardada en «@policy»."), "{text}");
    let json = sb.json(&["policy", "show"]);
    assert_eq!(json["layer"]["meta"]["version"], "3.0.0");

    // Un agente que falla es un error del CLI.
    fs::write(sb.fake.join("claude.fail"), "").unwrap();
    let out = sb.fails(
        &[
            "assistant",
            "--agent",
            "claude",
            "--profile",
            "personal",
            "hola",
        ],
        1,
    );
    assert!(
        out.stderr
            .contains("claude terminó con error: fallo simulado"),
        "{}",
        out.stderr
    );
}

// ------------------------------------------------------------------ verificación

#[test]
fn verify_loaded_pieces_and_delegation() {
    let sb = Sandbox::new();
    sb.fake_agents();
    let normal = sb.skill_source("normal", None);
    let manual = sb.skill_source("manual", None);
    sb.write(
        "origen/manual/SKILL.md",
        "---\nname: manual\ndescription: Solo a mano\ndisable-model-invocation: true\n---\nCuerpo\n",
    );
    sb.active_profile(
        "Personal",
        &format!(
            "{PERSONAL}\n[[skills]]\nname = \"normal\"\npath = '{}'\n\n[[skills]]\nname = \"manual\"\npath = '{}'\n",
            normal.display(),
            manual.display()
        ),
    );

    // Claude Code: el estado real de los MCP manda sobre lo que dice el modelo.
    sb.reply(r#"{"skills": ["normal", "otra"], "agents": [], "mcp": ["engram"]}"#);
    fs::write(
        sb.fake.join("mcp.txt"),
        "context7: https://mcp.context7.com/mcp (HTTP) - ✔ Connected\nengram: /opt/homebrew/bin/engram - ✘ Failed to connect — sin respuesta\n",
    )
    .unwrap();
    let out = sb.fails(&["verify", "--agent", "claude"], 2);
    let text = out.stdout;
    assert!(text.contains("verificado     skill      normal"), "{text}");
    assert!(text.contains("ajeno a Reins  skill      otra"), "{text}");
    assert!(text.contains("manual         skill      manual"), "{text}");
    assert!(
        text.contains("NO CARGADO     subagente  reviewer"),
        "{text}"
    );
    assert!(
        text.contains("verificado     MCP        context7"),
        "{text}"
    );
    assert!(text.contains("NO CARGADO     MCP        engram"), "{text}");
    assert!(
        text.contains("2 no cargadas. Es lo que el agente dice ver."),
        "{text}"
    );
    let json = sb.json(&["verify", "--agent", "claude"]);
    let engram = json["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "engram")
        .unwrap()
        .clone();
    assert_eq!(engram["outcome"], "missing");
    assert!(engram["detail"].as_str().unwrap().contains("sin respuesta"));

    // Codex: todo lo declarado está cargado → código 0.
    sb.reply(r#"{"skills": ["normal"], "agents": ["reviewer"], "mcp": ["context7", "engram"]}"#);
    let text = sb.ok(&["verify", "--agent", "codex"]);
    assert!(text.contains("; 0 no cargadas."), "{text}");
    assert!(!text.contains("NO CARGADO"));

    // Respuesta sin el JSON pedido.
    sb.reply("No sé qué tengo cargado.");
    let out = sb.fails(&["verify", "--agent", "codex"], 1);
    assert!(out.stderr.contains("el agente no devolvió el JSON pedido"));

    // Delegación real en Claude Code: delega en reviewer e informa del coste.
    let events = concat!(
        r#"{"type":"system","subtype":"init","tools":["Agent","Read"],"agents":["reviewer"]}"#,
        "\n",
        r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Agent","input":{"subagent_type":"reviewer"}}]}}"#,
        "\n",
        r#"{"type":"result","result":"listo","total_cost_usd":0.0123}"#,
        "\n"
    );
    sb.raw("claude", events);
    let text = sb.ok(&["verify", "--agent", "claude", "--delegation", "reviewer"]);
    assert!(text.contains("delegó la tarea en «reviewer»"), "{text}");
    assert!(text.contains("Delegó en: reviewer"));
    assert!(text.contains("coste informado: 0.0123 USD"), "{text}");
    let json = sb.json(&["verify", "--agent", "claude", "--delegation", "reviewer"]);
    assert_eq!(json["ok"], true);
    assert_eq!(json["delegated_to"][0], "reviewer");

    // Con la delegación desactivada, seguir delegando es un fallo (código 2).
    let out = sb.fails(&["verify", "--agent", "claude", "--delegation", "off"], 2);
    assert!(
        out.stdout.contains("todavía delega (en reviewer)"),
        "{}",
        out.stdout
    );
    let out = sb.fails(&["verify", "--agent", "claude", "--delegation", "codex"], 2);
    assert!(
        out.stdout.contains("no pasó la tarea a Codex"),
        "{}",
        out.stdout
    );

    // Codex: sin eventos de delegación ni coste; y la prueba de Codex se hace desde Claude.
    sb.raw("codex", "{\"type\":\"turn.started\"}\n");
    let out = sb.fails(
        &["verify", "--agent", "codex", "--delegation", "reviewer"],
        2,
    );
    assert!(
        out.stdout.contains("Codex informa menos detalle"),
        "{}",
        out.stdout
    );
    assert!(!out.stdout.contains("Delegó en"));
    assert!(!out.stdout.contains("coste"));
    let out = sb.fails(&["verify", "--agent", "codex", "--delegation", "codex"], 1);
    assert!(out.stderr.contains("se prueba desde Claude Code"));

    // Sin agentes en el PATH no hay nada que verificar.
    let empty = Sandbox::new();
    let out = empty.fails(&["verify", "--agent", "claude"], 1);
    assert!(
        out.stderr
            .contains("no está instalado o no está en el PATH")
    );
}

// ------------------------------------------------------------------ importación (spec 23)

#[test]
fn library_preview_selection_and_joint_approval() {
    let sb = Sandbox::new();
    sb.write(
        "lote/LICENSE",
        "Permission is hereby granted, free of charge",
    );
    for name in ["uno", "dos"] {
        sb.write(
            &format!("lote/{name}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: x\n---\n"),
        );
        sb.write(&format!("lote/{name}/run.sh"), "#!/bin/sh\nls\n");
    }
    sb.write(
        "lote/tres/SKILL.md",
        "---\nname: tres\ndescription: x\n---\n",
    );
    sb.write("lote/mala/SKILL.md", "---\nname: mala\n---\n");
    sb.write(
        "lote/.claude-plugin/plugin.json",
        r#"{"name": "p", "hooks": {"Stop": []}}"#,
    );
    sb.write(
        "lote/agents/a.md",
        "---\nname: a\ndescription: x\n---\nHola\n",
    );
    sb.write(
        "lote/.mcp.json",
        r#"{"mcpServers": {"m": {"url": "https://x.example"}}}"#,
    );
    let lote = sb.home().join("lote");
    let lote = lote.to_str().unwrap();
    sb.ok(&["profile", "create", "Destino"]);

    let text = sb.ok(&["library", "add", lote, "--dry-run", "--profile", "destino"]);
    for expected in [
        "Vista previa: no se ha escrito nada",
        "se instalaría  tres (MIT) — tres",
        "cuarentena     uno (MIT) — uno",
        "se omitiría    mala",
        "SKILL.md no declara `description`",
        "subagente a",
        "MCP m",
        "define hooks (Stop)",
    ] {
        assert!(text.contains(expected), "{expected}: {text}");
    }
    assert!(sb.ok(&["library", "list"]).contains("Skills (0):"));

    let json = sb.json(&[
        "library",
        "add",
        lote,
        "--exclude",
        "mala,tres",
        "--skills-only",
    ]);
    let ids: Vec<&str> = json["quarantined"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 2);
    // Un id que no existe no impide las demás, pero se refleja en el código de salida.
    let out = sb.fails(
        &[
            "library",
            "approve",
            ids[0],
            "nada",
            ids[1],
            "--reason",
            "ver AUDITORIA.md",
        ],
        1,
    );
    assert!(out.stderr.contains("error: nada"), "{}", out.stderr);
    let text = sb.ok(&["library", "list"]);
    assert!(text.contains("Skills (2):"), "{text}");
    assert!(text.contains("licencia MIT · plugin p"), "{text}");
    assert!(text.contains("aprobada: ver AUDITORIA.md"), "{text}");
    let again = sb.json(&["library", "add", lote, "--only", "uno", "--skills-only"]);
    assert_eq!(again["quarantined"].as_array().unwrap().len(), 0, "{again}");
}

#[test]
fn library_updates_need_a_github_origin() {
    let sb = Sandbox::new();
    let source = sb.skill_source("local", None);
    sb.ok(&["library", "add", source.to_str().unwrap()]);
    let text = sb.ok(&["library", "outdated"]);
    assert!(text.contains("Ninguna skill"), "{text}");
    assert_eq!(sb.json(&["library", "outdated"]), serde_json::json!([]));
    let out = sb.fails(&["library", "update", "local"], 1);
    assert!(
        out.stderr.contains("no se importó de GitHub"),
        "{}",
        out.stderr
    );
    let out = sb.fails(&["library", "update", "nada", "--corporate", "--yes"], 1);
    assert!(
        out.stderr.contains("no hay ninguna skill"),
        "{}",
        out.stderr
    );
}

#[test]
fn env_list_and_status_name_missing_programs() {
    let sb = Sandbox::new();
    // Un programa propio: los del sistema, como `ls`, no existen en Windows.
    common::fake_bin(&sb.bin, "programa-instalado", "exit 0", "exit /b 0");
    sb.active_profile(
        "Destino",
        "schema = 1\n[meta]\nname = \"Destino\"\n[[mcp]]\nname = \"m\"\ntype = \"stdio\"\ncommand = \"programa-que-no-existe-xyz\"\n[[hooks]]\nname = \"h\"\nevent = \"Stop\"\ncommand = \"programa-instalado\"\n",
    );
    let text = sb.ok(&["env", "list"]);
    assert!(
        text.contains("FALTA     programa-que-no-existe-xyz — MCP m"),
        "{text}"
    );
    assert!(
        text.contains("instalado programa-instalado — hook h"),
        "{text}"
    );
    assert!(sb.ok(&["status"]).contains("lo usa MCP m"));
}
