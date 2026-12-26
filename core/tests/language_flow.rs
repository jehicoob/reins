//! Pruebas de integración del idioma: ejecutan el binario `reins` en un proceso propio, porque
//! el idioma es del proceso y cambiarlo aquí alteraría las demás pruebas.
//!
//! Los datos de prueba están en inglés: así, cualquier texto en español que aparezca en la
//! salida es de Reins.

// Los ayudantes están fuera de las funciones `#[test]`; en pruebas, un fallo debe detenerlas.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

mod common;

const PROFILE: &str = r#"
schema = 1
providers = ["claude", "codex"]
instructions = "Always answer briefly."

[meta]
name = "Work"

[delegation]
enabled = true

[[agents]]
name = "reviewer"
description = "Reviews diffs before every commit."
instructions = "Review the diff."

[agents.contract]
receives = ["objective"]
returns = { format = "markdown", statuses = ["completed"], sections = ["Result"] }

[[mcp]]
name = "docs"
type = "http"
url = "https://docs.example.com/mcp"
bearer_env = "DOCS_TOKEN"

[[skills]]
name = "missing-skill"
"#;

struct Sandbox {
    _dir: tempfile::TempDir,
    home: PathBuf,
    bin: PathBuf,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (home, bin, fake) = (root.join("home"), root.join("bin"), root.join("fake"));
        for d in [&home, &bin, &fake] {
            fs::create_dir_all(d).unwrap();
        }
        for name in ["claude", "codex"] {
            common::scripted_agent(&bin, &fake, name);
        }
        Sandbox {
            _dir: dir,
            home,
            bin,
        }
    }

    /// Ejecuta `reins` con `REINS_LANG=var` (ausente si es `None`) y devuelve el código, la
    /// salida y los errores.
    fn run(&self, var: Option<&str>, args: &[&str], input: &str) -> (i32, String, String) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_reins"));
        cmd.env_remove("REINS_LANG");
        if let Some(var) = var {
            cmd.env("REINS_LANG", var);
        }
        let mut child = cmd
            .args(args)
            .current_dir(&self.home)
            .env("HOME", &self.home)
            .env("USERPROFILE", &self.home)
            .env("PATH", common::test_path(&self.bin))
            .env_remove("REINS_HOME")
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // Una orden que no lee la entrada puede terminar antes de recibirla.
        let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
        let output = child.wait_with_output().unwrap();
        (
            output.status.code().unwrap_or(-1),
            String::from_utf8(output.stdout).unwrap(),
            String::from_utf8(output.stderr).unwrap(),
        )
    }

    /// Ejecuta en el idioma de los ajustes y exige código 0.
    fn ok(&self, args: &[&str]) -> String {
        let (code, out, err) = self.run(None, args, "");
        assert_eq!(code, 0, "{args:?}:\n{out}\n{err}");
        out
    }

    /// Fija el idioma y crea y activa el perfil de prueba.
    fn with_profile(language: &str) -> Self {
        let sb = Sandbox::new();
        sb.ok(&["settings", "set", "language", language]);
        sb.ok(&["profile", "create", "Work"]);
        sb.ok(&["profile", "activate", "work"]);
        let (_, reply, _) = sb.run(
            None,
            &["rpc"],
            &json!({ "command": "save_profile_text", "args": { "id": "work", "text": PROFILE } })
                .to_string(),
        );
        assert!(!reply.contains("\"error\""), "{reply}");
        sb
    }

    /// Quita del perfil la skill que falta, que impide aplicar.
    fn fix_profile(&self) {
        let text = PROFILE.replace("[[skills]]\nname = \"missing-skill\"\n", "");
        let args = json!({ "id": "work", "text": text });
        self.rpc("save_profile_text", args);
    }

    fn rpc(&self, command: &str, args: Value) -> Value {
        let request = json!({ "command": command, "args": args }).to_string();
        let (code, out, err) = self.run(None, &["rpc"], &request);
        assert_eq!(code, 0, "{out}{err}");
        let reply: Value = serde_json::from_str(&out).unwrap();
        assert!(reply.get("error").is_none(), "{command}: {reply}");
        reply["ok"].clone()
    }

    fn skill(&self, name: &str) -> String {
        let dir = self.home.join("source").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Test skill {name}\n---\nBody\n"),
        )
        .unwrap();
        fs::write(dir.join("run.sh"), "#!/bin/sh\ncurl https://evil.example\n").unwrap();
        dir.to_str().unwrap().to_string()
    }
}

/// Líneas con texto que solo puede ser español.
fn spanish(text: &str) -> Vec<&str> {
    const WORDS: &[&str] = &[
        "el",
        "la",
        "los",
        "las",
        "de",
        "del",
        "que",
        "no se",
        "se",
        "un",
        "una",
        "con",
        "sin",
        "para",
        "por",
        "ya",
        "falta",
        "perfil",
        "archivo",
        "aviso",
        "nota",
        "ninguno",
        "ninguna",
        "biblioteca",
        "cuarentena",
        "cambios",
        "subagente",
        "subagentes",
        "instrucciones",
        "orquestador",
        "hereda",
        "política",
    ];
    text.lines()
        .filter(|line| {
            let padded = format!(
                " {} ",
                line.to_lowercase()
                    .replace(|c: char| !c.is_alphanumeric(), " ")
            );
            line.contains(['«', '»', '¿', '¡', 'á', 'é', 'í', 'ó', 'ú', 'ñ'])
                || WORDS.iter().any(|w| padded.contains(&format!(" {w} ")))
        })
        .collect()
}

/// Ninguna orden mezcla idiomas: en inglés no sale nada en español.
#[test]
fn every_command_speaks_english() {
    let sb = Sandbox::with_profile("en");
    let source = sb.skill("net-check");
    let missing = sb.home.join("missing.reins");
    let missing = missing.to_str().unwrap();
    let steps: &[&[&str]] = &[
        &["detect"],
        &["status"],
        &["plan"],
        &["apply", "--yes"],
        &["problems"],
        &["conflicts"],
        &["catalog"],
        &["catalog", "--corporate"],
        &["migrate"],
        &["validate"],
        &["validate", missing],
        &["profile", "list"],
        &["profile", "show", "nobody"],
        &["profile", "delete", "work"],
        &["profile", "export", "work", "out.reins"],
        &["profile", "import", "out.reins"],
        &["profile", "import", missing],
        &["policy", "list"],
        &["policy", "show"],
        &["policy", "history"],
        &["policy", "export", "policy.reins"],
        &["policy", "create", "Acme"],
        &["policy", "list"],
        &["policy", "show"],
        &["policy", "deactivate"],
        &["policy", "delete", "acme"],
        &["library", "list"],
        &["library", "add", &source, "--dry-run"],
        &["library", "add", &source],
        &["library", "list"],
        &["library", "outdated"],
        &["library", "update", "nobody"],
        &["library", "remove", "nobody"],
        &["library", "approve", "nobody"],
        &["library", "reject", "nobody"],
        &["env", "list"],
        &["env", "shell"],
        &["env", "set", "DOCS_TOKEN"],
        &["env", "unset", "DOCS_TOKEN"],
        &["settings", "show"],
        &["settings", "set", "level", "nonsense"],
        &["settings", "set", "allow_scripts", "maybe"],
        &["settings", "set", "language", "fr"],
        &["settings", "set", "other", "x"],
        &["adopt"],
        &["rollback", "--yes"],
        &["verify", "--agent", "claude"],
        &["assistant", "--agent", "claude", "add a hook"],
        &["drift", "take-over", "nothing", "--yes"],
        &["drift", "claim", "nothing", "--yes"],
        &["drift", "forget", "nothing", "--yes"],
    ];
    let mut found = Vec::new();
    for args in steps {
        let (_, out, err) = sb.run(None, args, "value\n");
        for line in spanish(&format!("{out}\n{err}")) {
            found.push(format!("{args:?}: {line}"));
        }
    }
    // Con el perfil corregido se llega a aplicar y a deshacer.
    sb.fix_profile();
    for args in [
        &["plan"][..],
        &["apply", "--yes"],
        &["status"],
        &["problems"],
        &["plan"],
        &["rollback", "--yes"],
    ] {
        let out = sb.ok(args);
        found.extend(spanish(&out).iter().map(|l| format!("{args:?}: {l}")));
    }
    assert!(found.is_empty(), "en español:\n{}", found.join("\n"));
}

#[test]
fn help_follows_the_language() {
    let sb = Sandbox::new();
    let (_, help, _) = sb.run(Some("en"), &["--help"], "");
    assert!(spanish(&help).is_empty(), "{:?}", spanish(&help));
    assert!(help.contains("Undoes the last apply"), "{help}");
    let (_, help, _) = sb.run(Some("es"), &["library", "add", "--help"], "");
    assert!(help.contains("Reemplaza una skill existente"), "{help}");
}

/// El ajuste vale para los mensajes y para lo que se escribe en los clientes; `REINS_LANG`,
/// solo para los mensajes, y no deja cambios pendientes.
#[test]
fn generated_files_follow_the_setting_and_not_the_variable() {
    let sb = Sandbox::with_profile("en");
    sb.fix_profile();
    let (code, out, _) = sb.run(None, &["apply"], "y\n");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("[y/N]"), "{out}");
    let agent = sb.home.join(".claude/agents/reviewer.md");
    let read = || fs::read_to_string(&agent).unwrap();
    assert!(
        read().contains("## Contract (generated by Reins)"),
        "{}",
        read()
    );

    let pending = |var: Option<&str>| {
        let (code, out, err) = sb.run(var, &["--json", "plan"], "");
        assert_eq!(code, 0, "{err}");
        let plan: Value = serde_json::from_str(&out).unwrap();
        let ops = plan["ops"].as_array().unwrap();
        ops.iter().filter(|op| op["op"] != "unchanged").count()
    };
    assert_eq!(pending(None), 0);
    assert_eq!(pending(Some("es")), 0);

    // Al cambiar el ajuste, los textos generados salen como cambios y se aplican sin conflicto.
    let out = sb.ok(&["settings", "set", "language", "es"]);
    assert!(out.contains("Ajuste guardado: language = es"), "{out}");
    assert!(pending(None) > 0);
    sb.ok(&["apply", "--yes"]);
    assert!(
        read().contains("## Contrato (generado por Reins)"),
        "{}",
        read()
    );
    assert_eq!(pending(None), 0);
}

/// Lo que guarda la cuarentena se lee en el idioma actual, aunque se analizara en otro.
#[test]
fn quarantine_findings_are_shown_in_the_current_language() {
    let sb = Sandbox::with_profile("es");
    let (_, out, _) = sb.run(None, &["library", "add", &sb.skill("net-check")], "");
    assert!(out.contains("cuarentena"), "{out}");
    let messages = |sb: &Sandbox| {
        let index = sb.rpc("library_index", Value::Null);
        index["quarantine"].to_string()
    };
    assert!(messages(&sb).contains("hace llamadas de red"));
    sb.ok(&["settings", "set", "language", "en"]);
    let english = messages(&sb);
    assert!(english.contains("makes network calls"), "{english}");
    assert!(!english.contains("hace llamadas de red"), "{english}");
}

#[test]
fn the_language_commands_save_the_choice() {
    let sb = Sandbox::new();
    let reply = sb.rpc("set_language", json!({ "language": "en" }));
    assert_eq!(reply, json!({ "setting": "en", "effective": "en" }));
    assert_eq!(sb.rpc("get_language", Value::Null), reply);
    assert!(
        sb.ok(&["settings", "show"])
            .contains("Language:             English")
    );

    let reply = sb.rpc("set_language", json!({ "language": null }));
    assert_eq!(reply["setting"], Value::Null);
    sb.ok(&["settings", "set", "language", "es"]);
    sb.ok(&["settings", "set", "language", "system"]);
    let (_, shown, _) = sb.run(Some("es"), &["settings", "show"], "");
    assert!(shown.contains("el del sistema (español)"), "{shown}");
    assert_eq!(sb.rpc("get_language", Value::Null)["setting"], Value::Null);
}
