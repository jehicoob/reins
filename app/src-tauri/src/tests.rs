//! Pruebas de los comandos Tauri: se invocan por IPC, como lo hace la interfaz, sobre el
//! runtime simulado de `tauri::test` (sin ventanas ni WebView).
//!
//! Cada prueba usa un directorio personal temporal y un `PATH` propio y vacío: nunca toca
//! la configuración real ni lanza `claude` o `codex` reales. Cuando hace falta un agente,
//! se coloca un script falso en ese `PATH`.

// En pruebas, un fallo debe detenerlas; los ayudantes están fuera de las funciones
// `#[test]`, donde clippy no aplica la excepción de `clippy.toml`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::PathBuf;

use reins_core::library::Scope;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;

use super::*;

/// Origen desde el que la interfaz invoca los comandos. La ACL de Tauri solo los acepta desde
/// el origen de la app: `tauri://localhost` en macOS y Linux, `http://tauri.localhost` en Windows.
const APP_ORIGIN: &str = if cfg!(windows) {
    "http://tauri.localhost"
} else {
    "tauri://localhost"
};

/// Aplicación simulada con un directorio personal temporal.
struct Harness {
    home: tempfile::TempDir,
    paths: Paths,
    app: tauri::App<MockRuntime>,
    webview: tauri::WebviewWindow<MockRuntime>,
}

impl Harness {
    /// Registra los comandos igual que `main`, con rutas dentro de un directorio temporal.
    fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(home.path());
        let bin = home.path().join("bin");
        fs::create_dir_all(&bin).unwrap();
        paths.search_path = Some(bin.into_os_string());
        let app = register(mock_builder(), paths.clone())
            .build(mock_context(noop_assets()))
            .unwrap();
        let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
            .build()
            .unwrap();
        Harness {
            home,
            paths,
            app,
            webview,
        }
    }

    /// Invoca un comando con sus argumentos (en camelCase, como la interfaz).
    fn invoke(&self, cmd: &str, args: Value) -> Result<Value, Value> {
        invoke_on(&self.webview, cmd, args)
    }

    /// Invoca un comando que debe tener éxito.
    fn ok(&self, cmd: &str, args: Value) -> Value {
        match self.invoke(cmd, args) {
            Ok(value) => value,
            Err(err) => panic!("{cmd} falló: {err}"),
        }
    }

    /// Invoca un comando que debe fallar y devuelve su mensaje de error.
    fn err(&self, cmd: &str, args: Value) -> String {
        match self.invoke(cmd, args) {
            Ok(value) => panic!("{cmd} debía fallar y devolvió {value}"),
            Err(Value::String(message)) => message,
            Err(other) => panic!("{cmd} devolvió un error que no es texto: {other}"),
        }
    }

    /// Ruta dentro del directorio personal temporal.
    fn path(&self, relative: &str) -> PathBuf {
        self.home.path().join(relative)
    }

    /// Escribe un archivo (con sus carpetas) y devuelve su ruta.
    fn write(&self, relative: &str, contents: &str) -> PathBuf {
        let path = self.path(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, contents).unwrap();
        path
    }

    /// Crea un perfil con `text`, lo activa y devuelve su identificador.
    fn active_profile(&self, name: &str, text: &str) -> String {
        let id = self.ok("create_profile", json!({ "name": name, "copyOf": null }));
        let id = id.as_str().unwrap().to_string();
        self.ok("save_profile_text", json!({ "id": id, "text": text }));
        self.ok("activate_profile", json!({ "id": id }));
        id
    }

    /// Coloca un `claude` falso en el `PATH` de la aplicación que responde `answer`.
    ///
    /// Es un script `sh` en Unix y un `claude.cmd` en Windows (lo encuentra `PATHEXT`). El
    /// `PATH` de la aplicación solo contiene esta carpeta: las órdenes van con ruta absoluta.
    fn fake_claude(&self, answer: &str) {
        let output = json!({ "result": answer, "is_error": false }).to_string();
        let reply = self.write("bin/claude.reply", &output);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let script = format!(
                "#!/bin/sh\n/bin/cat > /dev/null\n/bin/cat '{}'\n",
                reply.display()
            );
            let bin = self.write("bin/claude", &script);
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o755)).unwrap();
        }
        #[cfg(windows)]
        {
            // `type` de cmd no acepta bien `/` en la ruta: se rehace con el separador `\`.
            let reply: PathBuf = reply.components().collect();
            let script = format!(
                "@echo off\r\n%SystemRoot%\\System32\\more.com > nul\r\ntype \"{}\"\r\n",
                reply.display()
            );
            self.write("bin/claude.cmd", &script);
        }
    }
}

/// Invoca `cmd` por IPC en `webview` y devuelve la respuesta o el error ya deserializados.
fn invoke_on(
    webview: &tauri::WebviewWindow<MockRuntime>,
    cmd: &str,
    args: Value,
) -> Result<Value, Value> {
    let request = InvokeRequest {
        cmd: cmd.into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: APP_ORIGIN.parse().unwrap(),
        body: tauri::ipc::InvokeBody::Json(args),
        headers: Default::default(),
        invoke_key: tauri::test::INVOKE_KEY.to_string(),
    };
    tauri::test::get_ipc_response(webview, request).map(|body| body.deserialize::<Value>().unwrap())
}

/// Texto de una skill válida.
fn skill_text(name: &str) -> String {
    format!("---\nname: {name}\ndescription: Skill de prueba para {name}.\n---\nCuerpo\n")
}

/// Perfil del esquema 1 con un MCP y un subagente, solo para Claude Code.
const PROFILE: &str = r#"schema = 1
providers = ["claude"]

[meta]
name = "Personal"

[[mcp]]
name = "docs"
type = "http"
url = "https://docs.example/mcp"

[[agents]]
name = "reviewer"
description = "Revisa diffs antes de un commit."
instructions = "Revisa el diff. No edites archivos."
"#;

// ------------------------------------------------------------------ estado y aplicación

#[test]
fn status_plan_apply_and_rollback_round_trip() {
    let h = Harness::new();
    fs::create_dir_all(&h.paths.claude_dir).unwrap();

    let status = h.ok("get_status", json!({}));
    assert!(status["active_profile"].is_null());
    assert_eq!(status["library"]["skills"], 0);

    let id = h.active_profile("Personal", PROFILE);
    let status = h.ok("get_status", json!({}));
    assert_eq!(status["active_profile"][0], id.as_str(), "{status}");

    let plan = h.ok("get_plan", json!({}));
    assert_eq!(plan["providers"], json!(["claude"]));
    assert!(!plan["ops"].as_array().unwrap().is_empty(), "{plan}");

    let report = h.ok("apply_plan", json!({}));
    let backup = report["backup"].as_str().unwrap().to_string();
    assert!(report["applied"].as_u64().unwrap() > 0, "{report}");
    let claude_json = fs::read_to_string(&h.paths.claude_json).unwrap();
    assert!(
        claude_json.contains("https://docs.example/mcp"),
        "{claude_json}"
    );
    assert!(h.paths.claude_dir.join("agents/reviewer.md").is_file());

    let rollback = h.ok("rollback_last", json!({}));
    assert_eq!(rollback["backup"], backup.as_str(), "{rollback}");
    assert!(!h.paths.claude_dir.join("agents/reviewer.md").exists());
    let after = fs::read_to_string(&h.paths.claude_json).unwrap_or_default();
    assert!(!after.contains("docs.example"), "{after}");
}

/// Deriva resuelta desde la interfaz: el archivo cambiado fuera pasa de conflicto a
/// actualización, sin escribir nada al tomarlo como base.
#[test]
fn take_over_drift_turns_a_conflict_into_an_update() {
    let h = Harness::new();
    fs::create_dir_all(&h.paths.claude_dir).unwrap();
    h.active_profile("Personal", PROFILE);
    h.ok("apply_plan", json!({}));
    let file = h.paths.claude_dir.join("agents/reviewer.md");
    fs::write(
        &file,
        "---\nname: reviewer\ndescription: x\n---\nDe fuera.\n",
    )
    .unwrap();
    let plan = h.ok("get_plan", json!({}));
    let op = plan["ops"]
        .as_array()
        .unwrap()
        .iter()
        // Como rutas: en Windows `/` y `\` son el mismo separador.
        .find(|o| o["path"].as_str().map(std::path::Path::new) == Some(file.as_path()))
        .unwrap()
        .clone();
    assert_eq!(op["op"], "conflict", "{op}");

    let id = json!(format!("drift:{}", op["id"].as_str().unwrap()));
    let problems = h.ok("get_problems", json!({ "target": null, "probes": [] }));
    let problem = problems
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap();
    assert_eq!(problem["kind"], "drift", "{problem}");
    assert_eq!(problem["actions"][0]["do"], "compare", "{problem}");

    // Solo se sustituye lo que se comparó.
    let seen = h.ok("compare_target", json!({ "id": op["id"] }));
    assert!(seen["current"].as_str().unwrap().contains("De fuera."));
    let err = h.err(
        "take_over_drift",
        json!({ "id": op["id"], "expectedSha256": "otra" }),
    );
    assert!(err.contains("cambió desde que lo comparaste"), "{err}");
    h.ok(
        "take_over_drift",
        json!({ "id": op["id"], "expectedSha256": seen["sha256"] }),
    );
    let check = h.ok("check_problems", json!({ "target": null, "ids": [id] }));
    assert_eq!(check[0]["outcome"], "needs_apply", "{check}");
    assert!(fs::read_to_string(&file).unwrap().contains("De fuera."));
    let plan = h.ok("get_plan", json!({}));
    let again = plan["ops"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == op["id"])
        .unwrap()
        .clone();
    assert_eq!(again["op"], "update", "{again}");
    assert!(
        h.err(
            "take_over_drift",
            json!({ "id": "/no/existe#file", "expectedSha256": "x" })
        )
        .contains("Adoptar")
    );
}

/// La interfaz solo puede abrir la documentación que ofrece el núcleo.
#[test]
fn only_official_documentation_can_be_opened() {
    let h = Harness::new();
    for url in [
        "https://acme.example",
        "file:///etc/hosts",
        "",
        "-a Calculator",
    ] {
        let err = h.err("open_docs", json!({ "url": url }));
        assert!(err.contains("no es documentación"), "{err}");
    }
}

#[test]
fn rollback_without_backups_is_refused() {
    let h = Harness::new();
    assert!(!h.err("rollback_last", json!({})).is_empty());
}

// ------------------------------------------------------------------ perfiles

#[test]
fn profile_lifecycle_through_commands() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);
    assert_eq!(id, "personal");

    let list = h.ok("list_profiles", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], "personal");
    assert_eq!(list[0]["active"], true);

    let detail = h.ok("get_profile", json!({ "id": id }));
    assert_eq!(detail["id"], "personal");
    assert!(
        detail["path"].as_str().unwrap().ends_with(".toml"),
        "{detail}"
    );
    assert!(
        detail["text"].as_str().unwrap().contains("docs"),
        "{detail}"
    );
    assert_eq!(detail["layer"]["meta"]["name"], "Personal");

    // Guardar la estructura: cambia la descripción y se conserva el resto.
    let mut layer = detail["layer"].clone();
    layer["meta"]["description"] = json!("Mi perfil");
    h.ok("save_profile", json!({ "id": id, "layer": layer }));
    let detail = h.ok("get_profile", json!({ "id": id }));
    assert_eq!(detail["layer"]["meta"]["description"], "Mi perfil");

    // Copia, intento de borrar el activo, desactivación y borrado.
    let copy = h.ok("create_profile", json!({ "name": "Trabajo", "copyOf": id }));
    assert_eq!(copy, "trabajo");
    let copied = h.ok("get_profile", json!({ "id": "trabajo" }));
    assert_eq!(copied["layer"]["meta"]["name"], "Trabajo");
    assert!(!h.err("delete_profile", json!({ "id": id })).is_empty());
    h.ok("activate_profile", json!({ "id": null }));
    h.ok("delete_profile", json!({ "id": id }));
    let list = h.ok("list_profiles", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], "trabajo");
    assert_eq!(list[0]["active"], false);
}

#[test]
fn profile_errors_reach_the_interface_as_text() {
    let h = Harness::new();
    assert!(
        h.err("create_profile", json!({ "name": "  ", "copyOf": null }))
            .contains("nombre")
    );
    assert!(!h.err("get_profile", json!({ "id": "missing" })).is_empty());
    let id = h.active_profile("Personal", PROFILE);
    let bad = h.err(
        "save_profile_text",
        json!({ "id": id, "text": "schema = [" }),
    );
    assert!(!bad.is_empty());
    // La política no existe todavía.
    assert!(
        h.err("get_profile", json!({ "id": "@policy" }))
            .contains("no hay política")
    );
}

#[test]
fn validate_and_parse_layer_text() {
    let h = Harness::new();
    let problems = h.ok("validate_layer", json!({ "text": PROFILE }));
    assert_eq!(problems, json!([]));
    let problems = h.ok("validate_layer", json!({ "text": "schema = [" }));
    assert!(!problems.as_array().unwrap().is_empty());

    let layer = h.ok("parse_layer", json!({ "id": null, "text": PROFILE }));
    assert_eq!(layer["meta"]["name"], "Personal");
    assert_eq!(layer["mcp"][0]["name"], "docs");
    assert!(
        !h.err("parse_layer", json!({ "id": null, "text": "x = " }))
            .is_empty()
    );
}

// ------------------------------------------------------------------ política e historial

#[test]
fn policy_create_save_history_and_restore() {
    let h = Harness::new();
    let none = h.ok("get_policy", json!({}));
    assert!(none["layer"].is_null());
    assert!(none["text"].is_null());

    h.ok("create_policy", json!({ "name": "  Acme  " }));
    let policy = h.ok("get_policy", json!({}));
    assert_eq!(policy["layer"]["meta"]["name"], "Acme");
    assert!(
        h.err("create_policy", json!({ "name": "Otra" }))
            .contains("ya existe")
    );

    let detail = h.ok("get_profile", json!({ "id": "@policy" }));
    assert_eq!(detail["id"], "@policy");
    assert_eq!(detail["layer"]["meta"]["name"], "Acme");

    // Dos versiones nuevas: por estructura y por texto.
    let mut layer = detail["layer"].clone();
    layer["meta"]["version"] = json!("1.1.0");
    h.ok("save_profile", json!({ "id": "@policy", "layer": layer }));
    let text = "schema = 1\n\n[meta]\nname = \"Acme\"\nversion = \"1.2.0\"\n";
    h.ok(
        "save_profile_text",
        json!({ "id": "@policy", "text": text }),
    );
    let policy = h.ok("get_policy", json!({}));
    assert_eq!(policy["layer"]["meta"]["version"], "1.2.0");

    let history = h.ok("policy_history", json!({}));
    let entries = history.as_array().unwrap();
    assert!(entries.len() >= 2, "{history}");
    let oldest = entries.last().unwrap()["id"].as_str().unwrap().to_string();
    let newest = entries[0]["id"].as_str().unwrap().to_string();
    assert!(newest.ends_with("1.2.0"), "{history}");

    // La política actual es la última versión: las dos comparaciones coinciden y muestran
    // la versión nueva.
    let current = h.ok("policy_diff", json!({ "from": oldest, "to": null }));
    let explicit = h.ok("policy_diff", json!({ "from": oldest, "to": newest }));
    assert_eq!(current, explicit);
    assert!(current["lines"].to_string().contains("1.2.0"), "{current}");
    assert!(
        !h.err("policy_diff", json!({ "from": "9999-nada", "to": null }))
            .is_empty()
    );

    let file = h.path("acme-old.reins");
    let report = h.ok(
        "export_policy_version",
        json!({ "id": oldest, "file": file }),
    );
    assert!(file.is_file(), "{report}");
    assert_eq!(report["file"], json!(file));

    h.ok("restore_policy", json!({ "id": oldest }));
    let policy = h.ok("get_policy", json!({}));
    assert_ne!(policy["layer"]["meta"]["version"], "1.2.0");
    assert!(
        !h.err("restore_policy", json!({ "id": "9999-nada" }))
            .is_empty()
    );
}

#[test]
fn bundles_export_inspect_and_import() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);
    h.ok("create_policy", json!({ "name": "Acme" }));

    let profile_file = h.path("out/personal.reins");
    fs::create_dir_all(profile_file.parent().unwrap()).unwrap();
    let report = h.ok("export_profile", json!({ "id": id, "file": profile_file }));
    assert!(profile_file.is_file(), "{report}");

    let policy_file = h.path("out/policy.reins");
    h.ok("export_policy", json!({ "file": policy_file }));
    assert!(policy_file.is_file());

    assert_eq!(report["file"], json!(profile_file));
    let info = h.ok("inspect_bundle", json!({ "file": profile_file }));
    assert_eq!(info["kind"], "profile", "{info}");
    assert_eq!(info["name"], "Personal", "{info}");
    let info = h.ok("inspect_bundle", json!({ "file": policy_file }));
    assert_eq!(info["kind"], "policy", "{info}");

    // Importar el paquete del perfil en otra instalación crea el perfil.
    let other = Harness::new();
    let imported = other.ok(
        "import_bundle",
        json!({ "file": profile_file, "allowDowngrade": false }),
    );
    assert_eq!(imported["kind"], "profile", "{imported}");
    assert_eq!(imported["profile_id"], "personal", "{imported}");
    let list = other.ok("list_profiles", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");

    let missing = h.path("out/missing.reins");
    assert!(
        !h.err("inspect_bundle", json!({ "file": missing }))
            .is_empty()
    );
    assert!(
        !h.err(
            "import_bundle",
            json!({ "file": missing, "allowDowngrade": true })
        )
        .is_empty()
    );
}

// ------------------------------------------------------------------ corporativos y catálogo

#[test]
fn corporates_create_activate_and_delete() {
    let h = Harness::new();
    assert_eq!(h.ok("list_corporates", json!({})), json!([]));
    assert_eq!(h.ok("create_corporate", json!({ "name": "Acme" })), "acme");
    assert_eq!(
        h.ok("create_corporate", json!({ "name": "Acme Labs" })),
        "acme-labs"
    );
    let list = h.ok("list_corporates", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 2, "{list}");

    // El último creado queda activo: no se puede borrar.
    assert!(
        h.err("delete_corporate", json!({ "id": "acme-labs" }))
            .contains("activo")
    );
    h.ok("activate_corporate", json!({ "id": "acme" }));
    h.ok("delete_corporate", json!({ "id": "acme-labs" }));
    let list = h.ok("list_corporates", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], "acme");

    h.ok("activate_corporate", json!({ "id": null }));
    assert_eq!(h.paths.active_corporate(), None);
    assert!(
        !h.err("activate_corporate", json!({ "id": "nada" }))
            .is_empty()
    );
    assert!(!h.err("create_corporate", json!({ "name": " " })).is_empty());
}

#[test]
fn catalog_composition_overlap_and_copy() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);

    // Sin corporativo: solo el catálogo personal, con las piezas del perfil.
    let catalog = h.ok("catalog_index", json!({}));
    assert!(catalog["corporate"].is_null());
    let mcp = catalog["personal"]["mcp"].to_string();
    assert!(mcp.contains("docs"), "{catalog}");
    assert!(
        h.err(
            "copy_to_corporate_catalog",
            json!({ "kind": "mcp", "name": "docs" })
        )
        .contains("no hay corporativo")
    );

    // Conectar el MCP al subagente y desconectarlo.
    let connect = reins_core::compose::CompositionEdit::Connect {
        kind: reins_core::compose::PieceKind::Mcp,
        name: "docs".into(),
        to: Some("reviewer".into()),
        exclusive: false,
        codex: None,
        corporate: false,
    };
    h.ok("edit_composition", json!({ "id": id, "edit": connect }));
    let text = h.ok("get_profile", json!({ "id": id }))["text"].to_string();
    assert!(text.contains("reviewer"), "{text}");
    let layer = h.ok("get_profile", json!({ "id": id }))["layer"].clone();
    assert_eq!(layer["agents"][0]["mcp"], json!(["docs"]), "{layer}");
    let disconnect = reins_core::compose::CompositionEdit::Disconnect {
        kind: reins_core::compose::PieceKind::Mcp,
        name: "docs".into(),
        from: Some("reviewer".into()),
    };
    h.ok("edit_composition", json!({ "id": id, "edit": disconnect }));
    let layer = h.ok("get_profile", json!({ "id": id }))["layer"].clone();
    assert!(layer["agents"][0]["mcp"].is_null(), "{layer}");

    // Con corporativo: copiar la pieza a su catálogo y conectarla a la política.
    h.ok("create_corporate", json!({ "name": "Acme" }));
    h.ok(
        "copy_to_corporate_catalog",
        json!({ "kind": "mcp", "name": "docs" }),
    );
    let catalog = h.ok("catalog_index", json!({}));
    assert!(
        catalog["corporate"]["mcp"].to_string().contains("docs"),
        "{catalog}"
    );
    let to_policy = reins_core::compose::CompositionEdit::Connect {
        kind: reins_core::compose::PieceKind::Mcp,
        name: "docs".into(),
        to: None,
        exclusive: false,
        codex: None,
        corporate: true,
    };
    h.ok(
        "edit_composition",
        json!({ "id": "@policy", "edit": to_policy }),
    );

    // La pieza está en las dos capas.
    let overlap = h.ok(
        "piece_overlap",
        json!({ "id": id, "kind": "mcp", "name": "docs", "corporate": false }),
    );
    assert_eq!(overlap[0]["other"], "corporate", "{overlap}");
    assert_eq!(overlap[0]["sameness"], "identical", "{overlap}");
    let overlap = h.ok(
        "piece_overlap",
        json!({ "id": "@policy", "kind": "mcp", "name": "docs", "corporate": true }),
    );
    assert_eq!(overlap[0]["profiles"][0]["id"], "personal", "{overlap}");

    // Quitar el duplicado del perfil no borra la pieza del catálogo.
    h.ok(
        "remove_from_profile",
        json!({ "id": id, "kind": "mcp", "name": "docs" }),
    );
    let layer = h.ok("get_profile", json!({ "id": id }))["layer"].clone();
    assert!(!layer["mcp"].to_string().contains("docs"), "{layer}");
    assert!(
        h.ok("catalog_index", json!({}))["personal"]["mcp"]
            .to_string()
            .contains("docs")
    );
    assert!(
        !h.err(
            "edit_composition",
            json!({ "id": "missing", "edit": disconnect })
        )
        .is_empty()
    );
}

#[test]
fn piece_view_reads_edits_and_saves_through_commands() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);

    // El perfil del esquema 1 ya está como composición: el subagente es una pieza.
    let doc = h.ok(
        "read_piece",
        json!({ "target": id, "kind": "agent", "name": "reviewer" }),
    );
    assert_eq!(doc["kind"], "agent", "{doc}");
    assert_eq!(doc["source"], "own");
    assert_eq!(doc["editable"], true);
    assert!(doc["readonly_reason"].is_null());
    assert_eq!(
        doc["model_override"],
        json!({ "claude": true, "codex": true })
    );
    assert_eq!(doc["usage"]["providers"], Value::Null, "{doc}");
    assert!(doc["used_by"].as_array().unwrap().is_empty());
    let agent = doc["files"][0].clone();
    assert_eq!(agent["id"], "agent");
    assert_eq!(agent["format"], "toml");
    assert_eq!(agent["body_key"], "instructions");
    assert_eq!(agent["literal"], false);
    let text = agent["text"].as_str().unwrap().to_string();

    // Campos y cuerpo, sin que la interfaz serialice TOML.
    let fields = h.ok(
        "piece_fields",
        json!({ "format": "toml", "bodyKey": "instructions", "text": text }),
    );
    assert_eq!(
        fields["values"]["description"],
        "Revisa diffs antes de un commit."
    );
    assert_eq!(fields["body"], "Revisa el diff. No edites archivos.");
    assert!(fields["error"].is_null());
    let patched = h.ok(
        "patch_piece_text",
        json!({ "format": "toml", "bodyKey": "instructions", "text": text,
                "key": "description", "value": "Revisa diffs y PR." }),
    );
    let patched = h.ok(
        "set_piece_body",
        json!({ "format": "toml", "bodyKey": "instructions", "text": patched,
                "body": "Revisa.\nSin editar.\n" }),
    );
    let patched = patched.as_str().unwrap().to_string();
    assert!(patched.contains("Revisa diffs y PR."), "{patched}");
    // Quitar una clave con `value` nulo y cabeceras rotas.
    let removed = h.ok(
        "patch_piece_text",
        json!({ "format": "toml", "bodyKey": null, "text": patched, "key": "description", "value": null }),
    );
    assert!(!removed.as_str().unwrap().contains("description"));
    let broken = h.ok(
        "piece_fields",
        json!({ "format": "frontmatter", "bodyKey": null, "text": "---\nname: x\n" }),
    );
    assert_eq!(broken["error"]["line"], 1, "{broken}");
    assert!(
        h.err(
            "patch_piece_text",
            json!({ "format": "frontmatter", "text": "sin cabecera", "key": "a", "value": "b" }),
        )
        .contains("línea 1")
    );
    assert!(
        h.err(
            "set_piece_body",
            json!({ "format": "toml", "bodyKey": null, "text": "a = 1", "body": "x" }),
        )
        .contains("no tiene cuerpo")
    );
    assert!(
        h.invoke(
            "patch_piece_text",
            json!({ "format": "toml", "text": "a = 1", "key": "a", "value": { "x": 1 } }),
        )
        .is_err(),
        "un objeto no es un valor de campo"
    );

    // Guardar: un hash viejo devuelve `changed` sin escribir; con el bueno, respalda.
    let write = |hash: &Value| json!([{ "id": "agent", "text": patched, "expected_hash": hash }]);
    let outcome = h.ok(
        "save_piece",
        json!({ "target": id, "kind": "agent", "name": "reviewer",
                "writes": write(&json!("viejo")), "force": false }),
    );
    assert_eq!(outcome["saved"], false, "{outcome}");
    assert_eq!(outcome["changed"], json!(["agent"]));
    let outcome = h.ok(
        "save_piece",
        json!({ "target": id, "kind": "agent", "name": "reviewer",
                "writes": write(&agent["hash"]), "force": false }),
    );
    assert_eq!(outcome["saved"], true, "{outcome}");
    assert_eq!(outcome["policy_archived"], false);
    assert!(outcome["backup"].as_str().unwrap().contains("piece-"));
    let doc = h.ok(
        "read_piece",
        json!({ "target": id, "kind": "agent", "name": "reviewer" }),
    );
    assert_eq!(doc["files"][0]["text"], patched.as_str());
    let layer = h.ok("get_profile", json!({ "id": id }))["layer"].clone();
    assert_eq!(layer["agents"][0]["instructions"], "Revisa.\nSin editar.\n");

    // «En este perfil»: clientes y modelo, por `edit_composition`.
    h.ok(
        "edit_composition",
        json!({ "id": id, "edit": { "op": "set_model", "name": "reviewer",
                "provider": "claude", "model": "opus", "effort": null } }),
    );
    h.ok(
        "edit_composition",
        json!({ "id": id, "edit": { "op": "set_providers", "kind": "mcp",
                "name": "docs", "providers": ["claude"] } }),
    );
    let doc = h.ok(
        "read_piece",
        json!({ "target": id, "kind": "agent", "name": "reviewer" }),
    );
    assert_eq!(doc["usage"]["models"]["claude"]["model"], "opus", "{doc}");

    // Errores con texto para la interfaz.
    assert!(
        h.err(
            "read_piece",
            json!({ "target": id, "kind": "skill", "name": "falta" })
        )
        .contains("no existe la pieza")
    );
    assert!(
        h.err(
            "save_piece",
            json!({ "target": id, "kind": "agent", "name": "reviewer",
                    "writes": [{ "id": "otro", "text": "", "expected_hash": "" }], "force": true }),
        )
        .contains("no es un archivo")
    );
}

#[test]
fn piece_view_commands_are_registered_and_check_their_arguments() {
    let app = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    for name in [
        "read_piece",
        "piece_fields",
        "patch_piece_text",
        "set_piece_body",
        "save_piece",
    ] {
        let err = invoke_on(&webview, name, json!({}))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("not managed") || err.contains("missing required key"),
            "{name}: {err}"
        );
    }
    let h = Harness::new();
    let cases = [
        (
            "read_piece",
            json!({ "target": "x", "kind": "agent" }),
            "name",
        ),
        (
            "read_piece",
            json!({ "target": "x", "kind": "otro", "name": "y" }),
            "kind",
        ),
        ("piece_fields", json!({ "format": "toml" }), "text"),
        (
            "piece_fields",
            json!({ "format": "yaml", "text": "" }),
            "format",
        ),
        (
            "patch_piece_text",
            json!({ "format": "toml", "text": "" }),
            "key",
        ),
        (
            "set_piece_body",
            json!({ "format": "toml", "text": "" }),
            "body",
        ),
        (
            "save_piece",
            json!({ "target": "x", "kind": "agent", "name": "y", "writes": [] }),
            "force",
        ),
        (
            "save_piece",
            json!({ "target": "x", "kind": "agent", "name": "y",
                    "writes": [{ "id": "a" }], "force": false }),
            "writes",
        ),
    ];
    for (cmd, args, key) in cases {
        let err = h.err(cmd, args);
        assert!(err.contains(&format!("`{key}`")), "{cmd}: {err}");
    }
}

#[test]
fn canvas_positions_round_trip() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);
    let empty = h.ok("get_canvas", json!({ "target": id }));
    assert_eq!(empty["nodes"], json!({}));

    let canvas = json!({ "version": 1, "nodes": { "agent:reviewer": { "x": 10.0, "y": 20.0 } } });
    h.ok("save_canvas", json!({ "target": id, "canvas": canvas }));
    let saved = h.ok("get_canvas", json!({ "target": id }));
    assert_eq!(saved["nodes"]["agent:reviewer"]["x"], 10.0);

    h.ok("clear_canvas", json!({ "target": id }));
    let cleared = h.ok("get_canvas", json!({ "target": id }));
    assert_eq!(cleared["nodes"], json!({}));
    assert!(
        !h.err("get_canvas", json!({ "target": "../fuera" }))
            .is_empty()
    );
}

// ------------------------------------------------------------------ biblioteca

#[test]
fn library_import_approve_and_remove() {
    let h = Harness::new();
    let source = h.write("src/acme-notes/SKILL.md", &skill_text("acme-notes"));
    let source = source.parent().unwrap().to_path_buf();
    let report = h.ok(
        "import_skills",
        json!({
            "source": reins_core::library::ImportSource::Folder { path: source },
            "options": reins_core::library::ImportOptions::default(),
        }),
    );
    // Una skill sin scripts ni red entra directamente en la biblioteca.
    assert_eq!(report["installed"], json!(["acme-notes"]), "{report}");
    let index = h.ok("library_index", json!({}));
    assert_eq!(
        index["skills"]["personal/acme-notes"]["name"], "acme-notes",
        "{index}"
    );
    assert_eq!(
        h.ok(
            "skill_location",
            json!({ "name": "acme-notes", "path": null, "corporate": false })
        ),
        json!(reins_core::library::skill_dir(
            &h.paths,
            Scope::Personal,
            "acme-notes"
        ))
    );

    h.ok("remove_skill", json!({ "name": "acme-notes" }));
    let index = h.ok("library_index", json!({}));
    assert_eq!(index["skills"], json!({}), "{index}");
    assert!(
        !h.err(
            "import_skills",
            json!({
                "source": { "kind": "folder", "path": h.path("no-existe") },
                "options": {},
            })
        )
        .is_empty()
    );
}

#[test]
fn quarantine_review_cleanup_and_reject() {
    let h = Harness::new();
    // Una skill con un script de red queda en cuarentena con el nivel estándar.
    h.write("src/net-check/SKILL.md", &skill_text("net-check"));
    h.write(
        "src/net-check/scripts/check.sh",
        "#!/bin/sh\ncurl -s https://api.example.com/v1 -d @-\n",
    );
    let report = h.ok(
        "import_skills",
        json!({
            "source": { "kind": "folder", "path": h.path("src/net-check") },
            "options": {},
        }),
    );
    let index = h.ok("library_index", json!({}));
    let quarantine = index["quarantine"].as_object().unwrap();
    assert_eq!(quarantine.len(), 1, "{report} {index}");
    let id = quarantine.keys().next().unwrap().clone();

    let location = h.ok("quarantine_location", json!({ "id": id }));
    assert_eq!(
        location,
        json!(reins_core::library::quarantine_dir(&h.paths, &id))
    );

    // Sin agente instalado, revisar y proponer limpieza fallan con un motivo claro.
    let review = h.err("review_quarantined", json!({ "id": id, "agent": "claude" }));
    assert!(review.contains("no está instalado"), "{review}");
    let cleanup = h.err(
        "propose_cleanup",
        json!({ "id": id, "agent": "codex", "goal": "quitar la red" }),
    );
    assert!(cleanup.contains("no está instalado"), "{cleanup}");
    assert!(
        h.err(
            "review_quarantined",
            json!({ "id": "nada", "agent": "claude" })
        )
        .contains("no hay nada en cuarentena")
    );

    // Sin propuesta no hay nada que aceptar; descartar no falla.
    assert!(!h.err("accept_cleanup", json!({ "id": id })).is_empty());
    h.ok("discard_cleanup", json!({ "id": id }));

    // Aprobar sin reemplazar la instala en la biblioteca.
    assert_eq!(
        h.ok("approve_quarantined", json!({ "id": id, "replace": false })),
        "net-check"
    );
    let index = h.ok("library_index", json!({}));
    assert_eq!(index["quarantine"], json!({}));
    assert_eq!(index["skills"]["personal/net-check"]["name"], "net-check");

    // Reimportar lo mismo no vuelve a preguntar; si el script cambia, sí.
    let same = h.ok(
        "import_skills",
        json!({
            "source": { "kind": "folder", "path": h.path("src/net-check") },
            "options": {},
        }),
    );
    assert_eq!(same["quarantined"], json!([]), "{same}");
    h.write(
        "src/net-check/scripts/check.sh",
        "#!/bin/sh\ncurl -s https://otro.example.com/v1 -d @-\n",
    );

    // Otra versión vuelve a la cuarentena y se rechaza.
    h.ok(
        "import_skills",
        json!({
            "source": { "kind": "folder", "path": h.path("src/net-check") },
            "options": { "on_conflict": "replace" },
        }),
    );
    let index = h.ok("library_index", json!({}));
    let id = index["quarantine"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    h.ok("reject_quarantined", json!({ "id": id }));
    let index = h.ok("library_index", json!({}));
    assert_eq!(index["quarantine"], json!({}));
    assert!(!h.err("reject_quarantined", json!({ "id": id })).is_empty());
    assert!(
        !h.err("approve_quarantined", json!({ "id": id, "replace": true }))
            .is_empty()
    );
}

// ------------------------------------------------------------------ ajustes y variables

#[test]
fn security_settings_round_trip() {
    let h = Harness::new();
    let detail = h.ok("get_security", json!({}));
    assert!(detail["user"]["level"].is_null());
    assert_eq!(detail["effective"]["allow_network"], false);

    let policy = reins_core::layer::SecurityPolicy {
        allow_network: Some(true),
        ..Default::default()
    };
    h.ok("set_security", json!({ "policy": policy }));
    let detail = h.ok("get_security", json!({}));
    assert_eq!(detail["user"]["allow_network"], true);
    assert_eq!(detail["effective"]["allow_network"], true);
    assert!(
        !h.err("set_security", json!({ "policy": { "nope": true } }))
            .is_empty()
    );
}

#[test]
fn environment_values_never_return_to_the_interface() {
    let h = Harness::new();
    h.ok(
        "env_set",
        json!({ "name": "ACME_TOKEN", "value": "secreto" }),
    );
    let status = h.ok("env_status", json!({}));
    assert_eq!(status["store_exists"], true);
    assert!(!status.to_string().contains("secreto"), "{status}");
    let store = fs::read_to_string(h.paths.reins_home.join("env")).unwrap();
    assert!(store.contains("ACME_TOKEN"), "{store}");

    h.ok("env_unset", json!({ "name": "ACME_TOKEN" }));
    let store = fs::read_to_string(h.paths.reins_home.join("env")).unwrap_or_default();
    assert!(!store.contains("ACME_TOKEN"), "{store}");
    assert!(
        !h.err("env_set", json!({ "name": "no válido", "value": "x" }))
            .is_empty()
    );

    let file = h.path("custom.env");
    h.ok("env_use_file", json!({ "file": file }));
    let status = h.ok("env_status", json!({}));
    assert_eq!(status["store"], json!(file));
}

#[test]
fn discover_and_adopt_existing_configuration() {
    let h = Harness::new();
    h.write(
        ".claude/agents/acme-reviewer.md",
        "---\nname: acme-reviewer\ndescription: Revisa diffs.\n---\nRevisa el diff.\n",
    );
    let discovery = h.ok("discover", json!({ "prefix": "acme-" }));
    assert!(
        discovery.to_string().contains("acme-reviewer"),
        "{discovery}"
    );
    let discovery = h.ok("discover", json!({ "prefix": null }));
    assert!(
        discovery.to_string().contains("acme-reviewer"),
        "{discovery}"
    );

    let request = reins_core::adopt::AdoptRequest {
        profile_name: Some("Adoptado".into()),
        ..Default::default()
    };
    let report = h.ok("adopt_config", json!({ "request": request }));
    assert!(report["profile_id"].is_string(), "{report}");
    let list = h.ok("list_profiles", json!({}));
    assert!(list.to_string().contains("Adoptado"), "{list}");
}

// ------------------------------------------------------------------ explorador y ayudas

#[test]
fn browse_preview_and_locations() {
    let h = Harness::new();
    let root = h.write("skill/SKILL.md", &skill_text("demo"));
    let root = root.parent().unwrap().to_path_buf();
    h.write("skill/scripts/run.sh", "#!/bin/sh\necho hola\n");

    let tree = h.ok("browse_tree", json!({ "root": root }));
    assert!(tree.to_string().contains("SKILL.md"), "{tree}");
    let preview = h.ok(
        "browse_preview",
        json!({ "root": root, "relative": "SKILL.md" }),
    );
    assert!(preview.to_string().contains("Cuerpo"), "{preview}");
    assert!(
        !h.err(
            "browse_preview",
            json!({ "root": root, "relative": "../fuera" })
        )
        .is_empty()
    );
    assert!(
        !h.err("browse_tree", json!({ "root": h.path("no-existe") }))
            .is_empty()
    );
    // Revelar una ruta inexistente se niega antes de abrir el explorador.
    assert!(
        h.err("reveal_path", json!({ "path": h.path("no-existe") }))
            .contains("no existe")
    );

    // Ubicación de skills: la ruta externa manda; si no, la biblioteca de su capa.
    assert_eq!(
        h.ok(
            "skill_location",
            json!({ "name": "demo", "path": root, "corporate": false })
        ),
        json!(root)
    );
    assert_eq!(
        h.ok(
            "skill_location",
            json!({ "name": "demo", "path": null, "corporate": true })
        ),
        json!(reins_core::library::skill_dir(
            &h.paths,
            Scope::Corporate,
            "demo"
        ))
    );

    // Script de un hook: solo si el comando apunta a un archivo existente.
    let script = h.ok(
        "hook_script",
        json!({ "command": "~/skill/scripts/run.sh --x" }),
    );
    assert_eq!(script, json!(h.path("skill/scripts/run.sh")));
    assert!(
        h.ok("hook_script", json!({ "command": "echo hola" }))
            .is_null()
    );
}

#[test]
fn native_agent_mcp_preview_and_models() {
    let h = Harness::new();
    let file = h.write(
        ".claude/agents/reviewer.md",
        "---\nname: reviewer\ndescription: Revisa diffs nativos.\n---\nRevisa con cuidado.\n",
    );
    let agent = json!({
        "name": "reviewer",
        "description": "",
        "files": { "claude": file },
    });
    let conversion = h.ok("convert_native_agent", json!({ "agent": agent }));
    assert!(
        conversion.to_string().contains("Revisa con cuidado."),
        "{conversion}"
    );
    let broken = json!({
        "name": "reviewer",
        "description": "",
        "files": { "claude": h.path("no-existe.md") },
    });
    assert!(
        !h.err("convert_native_agent", json!({ "agent": broken }))
            .is_empty()
    );

    let server = json!({ "name": "docs", "type": "http", "url": "https://docs.example/mcp" });
    let preview = h.ok("mcp_preview", json!({ "server": server }));
    assert!(
        preview["claude"].as_str().unwrap().contains("docs.example"),
        "{preview}"
    );
    assert!(
        preview["codex"].as_str().unwrap().contains("docs.example"),
        "{preview}"
    );

    let models = h.ok("suggested_models", json!({}));
    assert!(
        models["claude"]
            .as_array()
            .unwrap()
            .contains(&json!("sonnet"))
    );
    let defaults = h.ok("native_defaults", json!({}));
    assert!(defaults["claude"]["model"]["value"].is_null(), "{defaults}");
}

#[test]
fn images_are_read_from_disk_or_refused() {
    let h = Harness::new();
    let png = h.path("captura.png");
    fs::write(&png, [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]).unwrap();
    let image = h.ok("image_from_path", json!({ "path": png }));
    assert_eq!(image["media_type"], "image/png");
    assert_eq!(image["data"], "iVBORw0KGgo=");
    let text = h.write("notas.txt", "hola");
    assert!(
        h.err("image_from_path", json!({ "path": text }))
            .contains("no es una imagen")
    );
}

// ------------------------------------------------------------------ asistente y agentes

#[test]
fn assistant_chat_with_fake_agent() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);
    h.fake_claude("El perfil tiene un subagente revisor.");
    let reply = h.ok(
        "chat_profile",
        json!({
            "id": id,
            "base": null,
            "history": [{ "role": "user", "text": "Hola" }],
            "message": "¿Qué subagentes tengo?",
            "attachments": null,
            "agent": "claude",
        }),
    );
    assert_eq!(reply["agent"], "claude");
    assert_eq!(reply["reply"], "El perfil tiene un subagente revisor.");
    assert!(reply["proposal"].is_null(), "{reply}");

    let empty = h.err(
        "chat_profile",
        json!({
            "id": id,
            "base": null,
            "history": [],
            "message": "   ",
            "attachments": { "skills": [], "web": false, "images": [] },
            "agent": "claude",
        }),
    );
    assert!(empty.contains("vacía"), "{empty}");
}

#[test]
fn agent_commands_explain_a_missing_client() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);
    let propose = h.err(
        "propose_profile",
        json!({ "id": id, "request": "añade un hook", "agent": "codex" }),
    );
    assert!(propose.contains("no está instalado"), "{propose}");
    let verify = h.err("verify_provider", json!({ "agent": "codex" }));
    assert!(verify.contains("no está instalado"), "{verify}");
    let target = reins_core::verify::DelegationTarget::Agent("reviewer".into());
    let delegation = h.err(
        "verify_delegation",
        json!({ "agent": "claude", "target": target }),
    );
    assert!(delegation.contains("no está instalado"), "{delegation}");

    // Abrir una terminal: se niega con una carpeta inexistente o sin el cliente.
    assert!(
        h.err(
            "open_terminal",
            json!({ "agent": "claude", "dir": h.path("no-existe") })
        )
        .contains("no es una carpeta")
    );
    assert!(
        h.err(
            "open_terminal",
            json!({ "agent": "claude", "dir": h.home.path() })
        )
        .contains("no está instalado")
    );
}

#[test]
fn cancel_agent_sets_the_shared_signal() {
    let h = Harness::new();
    let state = h.app.state::<AppState>();
    assert!(!state.cancel.is_cancelled());
    assert_eq!(h.ok("cancel_agent", json!({})), Value::Null);
    assert!(state.cancel.is_cancelled());
    // Cada tarea de agente nueva empieza con la señal limpia.
    let _ = h.invoke(
        "propose_profile",
        json!({ "id": "x", "request": "y", "agent": "claude" }),
    );
    assert!(!state.cancel.is_cancelled());
}

#[test]
fn assistant_changes_analysis_and_instructions_preview() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);

    let action = json!({
        "action": { "do": "create_profile", "name": "Trabajo", "copy_of": null },
        "summary": "Crear el perfil Trabajo",
        "problems": [],
    });
    let report = h.ok(
        "save_assistant_changes",
        json!({ "id": id, "files": [], "actions": [action] }),
    );
    assert_eq!(report["files"], 0);
    assert_eq!(report["done"].as_array().unwrap().len(), 1, "{report}");
    let list = h.ok("list_profiles", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 2, "{list}");

    let proposed = PROFILE.replace("Revisa diffs antes", "Revisa diffs y tests antes");
    let analysis = h.ok(
        "analyze_proposal",
        json!({ "target": id, "text": proposed }),
    );
    assert!(analysis["files"].is_array(), "{analysis}");
    assert!(
        !h.err(
            "analyze_proposal",
            json!({ "target": id, "text": "schema = [" })
        )
        .is_empty()
    );

    let previews = h.ok("instructions_preview", json!({ "id": null, "draft": null }));
    assert_eq!(previews.as_array().unwrap().len(), 2, "{previews}");
    let mut draft = h.ok("get_profile", json!({ "id": id }))["layer"].clone();
    draft["instructions"] = json!("Responde siempre en español.");
    let previews = h.ok("instructions_preview", json!({ "id": id, "draft": draft }));
    assert!(
        previews
            .to_string()
            .contains("Responde siempre en español."),
        "{previews}"
    );
}

// ------------------------------------------------------------------ arranque y ayudas internas

#[test]
fn blocking_reports_a_panicked_task() {
    let result: Result<(), String> = tauri::async_runtime::block_on(blocking(|| {
        panic!("fallo simulado");
    }));
    let err = result.unwrap_err();
    assert!(
        err.contains("la tarea terminó de forma inesperada"),
        "{err}"
    );
}

#[test]
fn resolve_paths_prefers_a_non_empty_sandbox() {
    let home = tempfile::tempdir().unwrap();
    let paths = resolve_paths(Some(home.path().as_os_str().to_owned())).unwrap();
    assert_eq!(paths.home, home.path());
    assert_eq!(paths.reins_home, home.path().join(".config/reins"));
    // Vacía o ausente: las rutas del sistema (sin escribir nada).
    let system = Paths::from_env().map(|p| p.home);
    assert_eq!(resolve_paths(Some(OsString::new())).map(|p| p.home), system);
    assert_eq!(resolve_paths(None).map(|p| p.home), system);
}

#[test]
fn migrate_on_start_moves_legacy_layers_and_survives_errors() {
    let home = tempfile::tempdir().unwrap();
    let paths = Paths::for_home(home.path());
    fs::create_dir_all(&paths.reins_home).unwrap();
    fs::write(paths.personal_layer(), PROFILE).unwrap();
    migrate_on_start(&paths);
    assert!(!paths.personal_layer().exists());
    assert_eq!(profile::list(&paths).unwrap().len(), 1);

    // Si la carpeta de Reins es un archivo, las migraciones fallan y solo se avisa.
    let broken = tempfile::tempdir().unwrap();
    let paths = Paths::for_home(broken.path());
    fs::create_dir_all(paths.reins_home.parent().unwrap()).unwrap();
    fs::write(&paths.reins_home, "no soy una carpeta").unwrap();
    migrate_on_start(&paths);
    assert!(paths.reins_home.is_file());

    // Una capa heredada que no es válida no se migra ni se pierde.
    let invalid = tempfile::tempdir().unwrap();
    let paths = Paths::for_home(invalid.path());
    fs::create_dir_all(&paths.reins_home).unwrap();
    fs::write(paths.personal_layer(), "schema = [").unwrap();
    migrate_on_start(&paths);
    assert!(paths.personal_layer().is_file());
    assert!(profile::list(&paths).unwrap().is_empty());
}

/// Nombres de los comandos que invoca la interfaz (`invoke<…>("nombre"` en `api.ts`).
fn interface_commands() -> Vec<String> {
    let api = include_str!("../../src/api.ts");
    api.split("invoke<")
        .skip(1)
        .filter_map(|call| {
            let start = call.find(">(\"")? + 3;
            let len = call[start..].find('"')?;
            Some(call[start..start + len].to_string())
        })
        .collect()
}

#[test]
fn every_interface_command_is_registered_and_checks_its_arguments() {
    let names = interface_commands();
    assert_eq!(names.len(), 95, "{names:?}");
    // Sin estado ni argumentos, cada comando existe y rechaza la llamada con un error (no
    // un pánico): el estado no gestionado o el argumento que falta.
    let app = with_commands(mock_builder())
        .build(mock_context(noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let unknown = invoke_on(&webview, "no_such_command", json!({})).unwrap_err();
    assert!(unknown.to_string().contains("not found"), "{unknown}");
    for name in &names {
        let err = invoke_on(&webview, name, json!({})).unwrap_err();
        let err = err.to_string();
        assert!(
            !err.contains("not found"),
            "{name} no está registrado: {err}"
        );
        assert!(
            err.contains("not managed") || err.contains("missing required key"),
            "{name}: {err}"
        );
    }
}

#[test]
fn commands_validate_every_argument_before_running() {
    // Argumentos válidos salvo el último (ausente o de otro tipo): el comando se rechaza al
    // leer los argumentos, antes de tocar el disco, y el error nombra la clave.
    let h = Harness::new();
    let cases = [
        ("get_profile", json!({}), "id"),
        ("save_profile", json!({ "id": "x" }), "layer"),
        ("save_profile_text", json!({ "id": "x" }), "text"),
        (
            "save_assistant_changes",
            json!({ "id": "x", "files": [] }),
            "actions",
        ),
        ("create_policy", json!({}), "name"),
        (
            "create_profile",
            json!({ "name": "x", "copyOf": 5 }),
            "copyOf",
        ),
        ("delete_profile", json!({}), "id"),
        ("activate_profile", json!({ "id": 5 }), "id"),
        ("export_profile", json!({ "id": "x" }), "file"),
        ("import_bundle", json!({ "file": "x" }), "allowDowngrade"),
        ("inspect_bundle", json!({}), "file"),
        ("policy_diff", json!({ "from": "x", "to": 5 }), "to"),
        ("restore_policy", json!({}), "id"),
        ("export_policy_version", json!({ "id": "x" }), "file"),
        ("export_policy", json!({}), "file"),
        ("browse_preview", json!({ "root": "x" }), "relative"),
        (
            "import_skills",
            json!({ "source": { "kind": "url", "url": "https://x" } }),
            "options",
        ),
        ("approve_quarantined", json!({ "id": "x" }), "replace"),
        ("reject_quarantined", json!({}), "id"),
        ("review_quarantined", json!({ "id": "x" }), "agent"),
        (
            "propose_cleanup",
            json!({ "id": "x", "agent": "claude" }),
            "goal",
        ),
        ("accept_cleanup", json!({}), "id"),
        ("discard_cleanup", json!({}), "id"),
        ("remove_skill", json!({}), "name"),
        (
            "update_skill",
            json!({ "scope": "personal", "name": "x" }),
            "mode",
        ),
        (
            "propose_profile",
            json!({ "id": "x", "request": "y" }),
            "agent",
        ),
        (
            "chat_profile",
            json!({ "id": "x", "base": null, "history": [], "message": "y", "attachments": null }),
            "agent",
        ),
        ("verify_provider", json!({}), "agent"),
        ("verify_delegation", json!({ "agent": "claude" }), "target"),
        (
            "instructions_preview",
            json!({ "id": null, "draft": 5 }),
            "draft",
        ),
        ("get_canvas", json!({}), "target"),
        ("save_canvas", json!({ "target": "x" }), "canvas"),
        ("clear_canvas", json!({}), "target"),
        ("analyze_proposal", json!({ "target": "x" }), "text"),
        ("take_over_drift", json!({ "id": "x" }), "expectedSha256"),
        ("claim_unmanaged", json!({ "id": "x" }), "expectedSha256"),
        ("forget_managed", json!({}), "id"),
        ("compare_target", json!({}), "id"),
        ("check_problems", json!({ "target": null }), "ids"),
        ("get_problems", json!({ "probes": 5 }), "probes"),
        (
            "set_instructions_file",
            json!({ "id": "x", "file": 5 }),
            "file",
        ),
        (
            "explain_update",
            json!({ "scope": "personal", "name": "x", "commit": "y" }),
            "agent",
        ),
        ("assistant_evidence", json!({ "id": "x" }), "attachments"),
        ("open_terminal", json!({ "agent": "claude" }), "dir"),
        ("activate_corporate", json!({ "id": 5 }), "id"),
        ("create_corporate", json!({}), "name"),
        ("delete_corporate", json!({}), "id"),
        ("edit_composition", json!({ "id": "x" }), "edit"),
        (
            "piece_overlap",
            json!({ "id": "x", "kind": "mcp", "name": "y" }),
            "corporate",
        ),
        (
            "copy_to_corporate_catalog",
            json!({ "kind": "mcp" }),
            "name",
        ),
        (
            "remove_from_profile",
            json!({ "id": "x", "kind": "mcp" }),
            "name",
        ),
        ("env_set", json!({ "name": "X" }), "value"),
        ("env_unset", json!({}), "name"),
        ("env_use_file", json!({}), "file"),
        ("discover", json!({ "prefix": 5 }), "prefix"),
        ("adopt_config", json!({}), "request"),
    ];
    for (cmd, args, key) in cases {
        let err = h.err(cmd, args);
        assert!(err.contains(&format!("`{key}`")), "{cmd}: {err}");
    }
    // Nada de lo anterior llegó a escribir.
    assert_eq!(h.ok("list_profiles", json!({})), json!([]));
    assert_eq!(h.ok("list_corporates", json!({})), json!([]));
}

// ------------------------------------------------------------------ despachador del núcleo

/// Los comandos de la interfaz son exactamente los del despachador más los de la ventana:
/// lo que la interfaz pide al entorno local lo puede pedir igual a `reins rpc`.
#[test]
fn interface_commands_are_the_dispatcher_plus_the_window_commands() {
    let mut interface = interface_commands();
    interface.sort();
    let mut expected: Vec<String> = rpc::COMMANDS
        .iter()
        .chain(rpc::WINDOW_COMMANDS)
        .map(|c| c.to_string())
        .collect();
    expected.sort();
    assert_eq!(interface, expected);
}

#[test]
fn commands_reject_unknown_arguments_and_raw_bodies() {
    let h = Harness::new();
    let err = h.err("get_status", json!({ "extra": true }));
    assert!(err.contains("argumento desconocido `extra`"), "{err}");
    let err = h.err("create_profile", json!({ "name": "x", "copy_of": null }));
    assert!(err.contains("`copy_of`"), "{err}");
    assert_eq!(h.ok("list_profiles", json!({})), json!([]));

    let request = InvokeRequest {
        cmd: "get_status".into(),
        callback: tauri::ipc::CallbackFn(0),
        error: tauri::ipc::CallbackFn(1),
        url: APP_ORIGIN.parse().unwrap(),
        body: tauri::ipc::InvokeBody::Raw(b"{}".to_vec()),
        headers: Default::default(),
        invoke_key: tauri::test::INVOKE_KEY.to_string(),
    };
    let err = tauri::test::get_ipc_response(&h.webview, request)
        .map(|body| body.deserialize::<Value>().unwrap())
        .unwrap_err();
    assert!(err.to_string().contains("JSON"), "{err}");
}

/// Dos escrituras simultáneas al catálogo se serializan con el cerrojo de la aplicación: las
/// dos terminan y ninguna pisa a la otra.
#[test]
fn concurrent_catalog_writes_are_serialized() {
    let h = Harness::new();
    let id = h.active_profile("Personal", PROFILE);
    let action = |name: &str| {
        json!({
            "action": { "do": "create_profile", "name": name, "copy_of": null },
            "summary": format!("Crear {name}"),
            "problems": [],
        })
    };
    let first = json!({ "id": id, "files": [], "actions": [action("Uno")] });
    let second = json!({ "id": id, "files": [], "actions": [action("Dos")] });
    std::thread::scope(|scope| {
        let a = scope.spawn(|| invoke_on(&h.webview, "save_assistant_changes", first));
        let b = scope.spawn(|| invoke_on(&h.webview, "save_assistant_changes", second));
        assert!(a.join().unwrap().is_ok());
        assert!(b.join().unwrap().is_ok());
    });
    let list = h.ok("list_profiles", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 3, "{list}");
}

// ------------------------------------------------------------------ comando de terminal

/// Las pruebas se ejecutan desde un binario sin el CLI al lado: el estado lo dice, instalar se
/// niega sin tocar nada y quitar (sin nada instalado) no hace nada. Las rutas de instalar y
/// quitar de verdad se prueban en `cli::tests` con una app falsa.
#[test]
fn terminal_command_without_the_bundled_binary() {
    let h = Harness::new();
    let status = h.ok("cli_status", json!({}));
    assert_eq!(status["bundled"], json!(false), "{status}");
    assert_eq!(status["installed"], json!(false));
    if cfg!(unix) {
        assert_eq!(status["method"], json!("link"));
        let location = h.path(".local/bin/reins");
        assert_eq!(status["location"], json!(location));
    }
    let err = h.err("install_cli", json!({}));
    assert!(err.contains("no incluye el comando"), "{err}");
    assert!(!h.path(".local/bin/reins").exists());
    let status = h.ok("uninstall_cli", json!({}));
    assert_eq!(status["installed"], json!(false));
}

/// Fuera de un AppImage, abrir la app no toca el comando de terminal.
#[cfg(unix)]
#[test]
fn refresh_on_start_outside_an_appimage_does_nothing() {
    let home = tempfile::tempdir().unwrap();
    cli::refresh_on_start(home.path());
    assert!(!home.path().join(".local").exists());
}
