//! Pruebas de adopción, hooks y variables de entorno sobre una configuración que imita una
//! instalación real (enlaces externos, archivos nativos, hooks de otras herramientas).
//!
//! Cada prueba usa un directorio personal temporal; nunca toca la configuración real.

// Los ayudantes están fuera de las funciones `#[test]`; en pruebas, un fallo debe detenerlas.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use reins_core::adopt::{self, AdoptRequest, Destination, ItemKind};
use reins_core::detect::{Detection, detect_with_path};
use reins_core::plan::OpKind;
use reins_core::{Paths, apply_with, env, plan_with, profile, status_with};

struct Sandbox {
    _dir: tempfile::TempDir,
    paths: Paths,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mut paths = Paths::for_home(dir.path());
        // PATH de búsqueda vacío: nunca se detectan ni ejecutan el `claude` o el `codex` reales.
        paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());
        Sandbox { _dir: dir, paths }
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

    /// Enlace en el directorio personal: simbólico en Unix; en Windows, junction para una
    /// carpeta y enlace simbólico de archivo para un archivo (este último exige el privilegio
    /// de crear enlaces, que tienen los ejecutores de Windows de la CI).
    fn link(&self, target: &Path, relative: &str) {
        reins_core::fsutil::create_symlink(target, &self.home().join(relative)).unwrap();
    }

    fn detections(&self) -> Vec<Detection> {
        detect_with_path(&self.paths, None)
    }

    /// Instalación de ejemplo con la misma forma que la de un equipo real.
    fn realistic(&self) {
        // Fuente externa (por ejemplo, un repositorio de configuración personal).
        let rules = self.write("dotfiles/rules/AGENTS.md", "# Contrato personal\n");
        self.write(
            "dotfiles/skills/pdf-tools/SKILL.md",
            "---\nname: pdf-tools\ndescription: PDFs\n---\nUsa os.environ[\"PDF_API_KEY\"].\n",
        );
        self.write(
            "dotfiles/skills/acme-use-ui/SKILL.md",
            "---\nname: acme-use-ui\ndescription: UI corporativa\n---\nCuerpo\n",
        );
        let skills = self.home().join("dotfiles/skills");
        self.link(&rules, ".claude/CLAUDE.md");
        self.link(&rules, ".codex/AGENTS.md");
        for name in ["pdf-tools", "acme-use-ui"] {
            self.link(&skills.join(name), &format!(".claude/skills/{name}"));
            self.link(&skills.join(name), &format!(".agents/skills/{name}"));
        }
        // Subagentes nativos con campos que Reins no modela.
        self.write(
            ".claude/agents/ui-designer.md",
            "---\nname: ui-designer\ndescription: Diseñador de\n  pantallas\nmodel: inherit\ntools: Read, Grep\nskills:\n- ui-design\n---\n\nCuerpo Claude.\n",
        );
        self.write(
            ".codex/agents/ui-designer.toml",
            "name = \"ui-designer\"\ndescription = \"Diseñador de pantallas\"\nmodel = \"gpt-5.6-luna\"\nsandbox_mode = \"workspace-write\"\ndeveloper_instructions = '''\nCuerpo Codex.\n'''\n",
        );
        // MCP en ambos clientes, con cabecera propia, tiempo de arranque y uno desactivado.
        self.write(
            ".claude.json",
            r#"{
  "numStartups": 4,
  "mcpServers": {
    "engram": {"type": "stdio", "command": "/opt/homebrew/bin/engram", "args": ["mcp"]},
    "stitch": {"type": "http", "url": "https://stitch.example.com/mcp", "headers": {"X-Goog-Api-Key": "${STITCH_KEY}"}},
    "acme-standards": {"type": "http", "url": "https://standards.example.com/mcp", "headers": {"Authorization": "Bearer ${ACME_STANDARDS_TOKEN}"}}
  }
}
"#,
        );
        self.write(
            ".codex/config.toml",
            "model = \"gpt-6\"\nmodel_reasoning_effort = \"high\"\n\n[mcp_servers.engram]\ncommand = \"/opt/homebrew/bin/engram\"\nargs = [\"mcp\"]\nenabled = true\nstartup_timeout_sec = 60.0\n\n[mcp_servers.stitch]\nurl = \"https://stitch.example.com/mcp\"\nenv_http_headers = { X-Goog-Api-Key = \"STITCH_KEY\" }\nenabled = true\n\n[mcp_servers.acme-standards]\nurl = \"https://standards.example.com/mcp\"\nbearer_token_env_var = \"ACME_STANDARDS_TOKEN\"\nenabled = true\nstartup_timeout_sec = 20.0\n\n[mcp_servers.app-tool]\ncommand = \"/Applications/App/tool\"\nenabled = false\n",
        );
        // Hooks instalados por otra herramienta y modelo del orquestador.
        self.write(
            ".claude/settings.json",
            r#"{
  "model": "opus",
  "theme": "dark",
  "hooks": {
    "SessionStart": [{"hooks": [{"type": "command", "command": "other-tool hook", "timeout": 10}]}]
  }
}
"#,
        );
        self.write(".codex/hooks.json", "{\"hooks\": {\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"other-tool stop\"}]}]}}\n");
        // Variables: un .env que la shell ya carga, con permisos privados.
        let env_file = self.write(
            ".config/_x/.env",
            "STITCH_KEY='x'\nACME_STANDARDS_TOKEN='y'\n",
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&env_file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        #[cfg(not(unix))]
        let _ = env_file;
        self.write(
            ".zprofile",
            "[[ ! -r \"$HOME/.config/_x/.env\" ]] || source \"$HOME/.config/_x/.env\"\n",
        );
    }
}

/// Archivo al que remite `CLAUDE.md`: el destino del enlace en Unix o, en Windows (sin
/// enlaces de archivo), la ruta de su primera importación `@ruta`.
fn claude_md_target(sb: &Sandbox) -> PathBuf {
    let claude_md = sb.home().join(".claude").join("CLAUDE.md");
    if cfg!(windows) {
        let text = fs::read_to_string(&claude_md).unwrap();
        let line = text.lines().find_map(|l| l.strip_prefix('@')).unwrap();
        PathBuf::from(line)
    } else {
        fs::read_link(claude_md).unwrap()
    }
}

fn snapshot(sb: &Sandbox) -> Vec<(String, String)> {
    let files = [
        ".claude/agents/ui-designer.md",
        ".codex/agents/ui-designer.toml",
        ".claude/settings.json",
        ".codex/hooks.json",
    ];
    files
        .iter()
        .map(|f| {
            (
                f.to_string(),
                fs::read_to_string(sb.home().join(f)).unwrap(),
            )
        })
        .collect()
}

#[test]
fn discovery_classifies_existing_configuration() {
    let sb = Sandbox::new();
    sb.realistic();
    let found = adopt::discover(&sb.paths, Some("acme-")).unwrap();
    let get = |id: &str| {
        found
            .items
            .iter()
            .find(|i| i.id == id)
            .unwrap_or_else(|| panic!("falta {id}"))
    };

    assert_eq!(get("mcp:acme-standards").suggested, Destination::Corporate);
    assert_eq!(get("mcp:engram").suggested, Destination::Personal);
    assert_eq!(
        get("mcp:app-tool").suggested,
        Destination::Ignore,
        "desactivado"
    );
    assert_eq!(get("mcp:stitch").env, vec!["STITCH_KEY".to_string()]);
    assert_eq!(get("skill:acme-use-ui").suggested, Destination::Corporate);
    assert_eq!(get("skill:pdf-tools").env, vec!["PDF_API_KEY".to_string()]);
    assert_eq!(get("agent:ui-designer").providers.len(), 2);
    assert_eq!(
        get("instructions:instrucciones").suggested,
        Destination::Personal
    );
    assert!(
        found
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::Hook)
            .all(|i| i.suggested == Destination::Ignore)
    );
    assert!(found.items.iter().any(|i| i.kind == ItemKind::Envfile));
}

#[test]
fn adoption_takes_ownership_without_rewriting() {
    let sb = Sandbox::new();
    sb.realistic();
    let before = snapshot(&sb);
    let request = AdoptRequest {
        corporate_prefix: Some("acme-".into()),
        policy_name: Some("Acme".into()),
        ..Default::default()
    };
    let report = adopt::apply(&sb.paths, &request, &sb.detections()).unwrap();
    assert!(report.policy_updated);
    assert!(report.owned >= 8, "{report:#?}");

    let policy = profile::load_policy(&sb.paths).unwrap().unwrap();
    assert_eq!(policy.meta.unwrap().name, "Acme");
    assert!(policy.mcp.iter().any(|m| m.name == "acme-standards"));
    assert!(policy.skills.iter().any(|s| s.name == "acme-use-ui"));
    let (id, personal) = profile::active(&sb.paths).unwrap().unwrap();
    assert_eq!(id, "personal");
    assert!(personal.instructions_file.is_some());
    assert!(
        personal
            .mcp
            .iter()
            .any(|m| m.name == "stitch" && m.header_env.contains_key("X-Goog-Api-Key"))
    );
    assert!(!personal.mcp.iter().any(|m| m.name == "app-tool"));
    assert!(personal.agents[0].files.len() == 2);
    // La descripción en varias líneas se adopta completa.
    assert_eq!(personal.agents[0].description, "Diseñador de pantallas");

    // El plan no tiene conflictos. Lo adoptado no cambia de contenido; los enlaces pasan a
    // apuntar a las copias del catálogo de Reins (spec 19: todo sale de su carpeta).
    let plan = plan_with(&sb.paths, sb.detections()).unwrap();
    assert!(
        plan.can_apply(),
        "{:#?}",
        plan.ops
            .iter()
            .filter(|o| o.op == OpKind::Conflict)
            .collect::<Vec<_>>()
    );
    for op in plan.ops.iter().filter(|o| {
        o.label.starts_with("subagente")
            || o.label.starts_with("skill")
            || o.label.contains("instrucciones")
    }) {
        // En Windows (sin enlaces de archivo) el enlace adoptado de `CLAUDE.md` se sustituye
        // por el archivo de Reins: su entrada se retira y el archivo se escribe (spec 21).
        let replaced = op.op == OpKind::Remove
            && plan
                .ops
                .iter()
                .any(|o| o.path == op.path && o.op == OpKind::Update);
        assert!(
            matches!(op.op, OpKind::Unchanged | OpKind::Update) || replaced,
            "{op:#?}"
        );
    }
    apply_with(&sb.paths, sb.detections()).unwrap();
    assert_eq!(
        snapshot(&sb),
        before,
        "agentes y hooks ajenos quedan idénticos"
    );
    let reins = sb.home().join(".config/reins");
    let target = claude_md_target(&sb);
    assert!(
        target.starts_with(&reins),
        "CLAUDE.md → {}",
        target.display()
    );
    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(sb.home().join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(settings["theme"], "dark");
    let again = plan_with(&sb.paths, sb.detections()).unwrap();
    assert_eq!(
        again.changes(),
        0,
        "{:#?}",
        again
            .ops
            .iter()
            .filter(|o| o.op != OpKind::Unchanged)
            .collect::<Vec<_>>()
    );

    // El archivo de variables existente pasa a ser el almacén.
    let status = env::status(&sb.paths, &reins_core::merge::merge(None, None)).unwrap();
    assert_eq!(status.store, sb.home().join(".config/_x/.env"));
    assert!(status.loaded_by_shell);
}

#[test]
fn missing_variables_are_reported_without_values() {
    let sb = Sandbox::new();
    sb.realistic();
    let report = adopt::apply(
        &sb.paths,
        &AdoptRequest {
            corporate_prefix: Some("acme-".into()),
            ..Default::default()
        },
        &sb.detections(),
    )
    .unwrap();
    // Una variable detectada en una skill es orientativa: no genera aviso por sí sola.
    let status = status_with(&sb.paths, sb.detections()).unwrap();
    assert!(!status.env.missing.contains(&"PDF_API_KEY".to_string()));
    let optional = reins_core::env_status(&sb.paths).unwrap();
    assert!(
        optional
            .requirements
            .iter()
            .any(|r| r.name == "PDF_API_KEY" && !r.required)
    );
    // Al declararla en el perfil pasa a ser imprescindible.
    let id = report.profile_id.unwrap();
    let mut layer = profile::load(&sb.paths, &id).unwrap();
    layer.env.push(reins_core::layer::EnvVar {
        name: "PDF_API_KEY".into(),
        description: Some("Clave del servicio de PDF".into()),
        required: None,
    });
    profile::save(&sb.paths, &id, &layer).unwrap();
    let status = status_with(&sb.paths, sb.detections()).unwrap();
    assert!(
        status.env.missing.contains(&"PDF_API_KEY".to_string()),
        "{:?}",
        status.env.missing
    );
    assert!(!status.env.missing.contains(&"STITCH_KEY".to_string()));
    let finding = status
        .findings
        .iter()
        .find(|f| f.subject == "env.PDF_API_KEY")
        .unwrap();
    assert!(finding.message.contains("skill pdf-tools"));

    env::set_value(&sb.paths, "PDF_API_KEY", "secreto").unwrap();
    let status = status_with(&sb.paths, sb.detections()).unwrap();
    assert!(!status.env.missing.contains(&"PDF_API_KEY".to_string()));
    let json = serde_json::to_string(&reins_core::env_status(&sb.paths).unwrap()).unwrap();
    assert!(!json.contains("secreto"), "el estado nunca expone valores");
}

#[test]
fn profile_hooks_coexist_with_foreign_hooks() {
    let sb = Sandbox::new();
    sb.realistic();
    let id = profile::create(&sb.paths, "Hooks", None).unwrap();
    profile::activate(&sb.paths, Some(&id)).unwrap();
    profile::save_text(
        &sb.paths,
        &id,
        "schema = 1\n\n[[hooks]]\nname = \"aviso\"\nevent = \"SessionStart\"\ncommand = \"echo hola\"\ntimeout = 5\n\n[[hooks]]\nname = \"solo-claude\"\nevent = \"Notification\"\ncommand = \"say listo\"\n",
    )
    .unwrap();
    let plan = plan_with(&sb.paths, sb.detections()).unwrap();
    let hooks: Vec<_> = plan
        .ops
        .iter()
        .filter(|o| o.label.starts_with("hook"))
        .collect();
    assert_eq!(
        hooks.len(),
        3,
        "SessionStart en ambos y Notification solo en Claude: {hooks:#?}"
    );
    apply_with(&sb.paths, sb.detections()).unwrap();

    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(sb.home().join(".claude/settings.json")).unwrap())
            .unwrap();
    let start = settings["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(start.len(), 2, "el hook ajeno se conserva junto al propio");
    assert_eq!(start[0]["hooks"][0]["command"], "other-tool hook");
    let codex: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(sb.home().join(".codex/hooks.json")).unwrap())
            .unwrap();
    assert_eq!(
        codex["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "echo hola"
    );
    assert_eq!(
        codex["hooks"]["Stop"][0]["hooks"][0]["command"],
        "other-tool stop"
    );

    // Cambiar el comando reemplaza el grupo propio en su sitio, sin duplicarlo.
    profile::save_text(&sb.paths, &id, "schema = 1\n\n[[hooks]]\nname = \"aviso\"\nevent = \"SessionStart\"\ncommand = \"echo adios\"\n").unwrap();
    let plan = plan_with(&sb.paths, sb.detections()).unwrap();
    assert!(plan.can_apply(), "{:#?}", plan.ops);
    apply_with(&sb.paths, sb.detections()).unwrap();
    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(sb.home().join(".claude/settings.json")).unwrap())
            .unwrap();
    let start = settings["hooks"]["SessionStart"].as_array().unwrap();
    assert_eq!(start.len(), 2);
    assert_eq!(start[1]["hooks"][0]["command"], "echo adios");
    assert!(
        settings["hooks"].get("Notification").is_none(),
        "el hook retirado desaparece y su lista vacía también"
    );

    // Quitar todos los hooks propios deja solo los ajenos.
    profile::save_text(&sb.paths, &id, "schema = 1\n").unwrap();
    apply_with(&sb.paths, sb.detections()).unwrap();
    let settings: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(sb.home().join(".claude/settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        settings["hooks"]["SessionStart"].as_array().unwrap().len(),
        1
    );
}

#[test]
fn instructions_file_with_inline_instructions_uses_side_channels() {
    let sb = Sandbox::new();
    sb.realistic();
    let rules = sb.home().join("dotfiles/rules/AGENTS.md");
    profile::save_policy(
        &sb.paths,
        &reins_core::layer::parse(
            "schema = 1\ninstructions = \"Norma corporativa\"\n",
            Path::new("p"),
        )
        .unwrap(),
    )
    .unwrap();
    let id = profile::create(&sb.paths, "Con archivo", None).unwrap();
    profile::activate(&sb.paths, Some(&id)).unwrap();
    profile::save_text(
        &sb.paths,
        &id,
        &format!("schema = 1\ninstructions_file = '{}'\n", rules.display()),
    )
    .unwrap();
    adopt::apply(
        &sb.paths,
        &AdoptRequest {
            profile_id: Some(id.clone()),
            decisions: [(
                "instructions:instrucciones".to_string(),
                Destination::Personal,
            )]
            .into_iter()
            .collect(),
            ..Default::default()
        },
        &sb.detections(),
    )
    .unwrap();
    let plan = plan_with(&sb.paths, sb.detections()).unwrap();
    assert!(
        plan.can_apply(),
        "{:#?}",
        plan.ops
            .iter()
            .filter(|o| o.op == OpKind::Conflict)
            .collect::<Vec<_>>()
    );
    apply_with(&sb.paths, sb.detections()).unwrap();
    // El enlace apunta a la copia del catálogo, con el mismo contenido que el original.
    let link = claude_md_target(&sb);
    assert!(
        link.starts_with(sb.home().join(".config/reins/catalog")),
        "{}",
        link.display()
    );
    assert_eq!(
        fs::read_to_string(&link).unwrap(),
        fs::read_to_string(&rules).unwrap()
    );
    assert!(
        fs::read_to_string(sb.home().join(".claude/rules/reins.md"))
            .unwrap()
            .contains("Norma corporativa")
    );
    let config: toml::Table =
        toml::from_str(&fs::read_to_string(sb.home().join(".codex/config.toml")).unwrap()).unwrap();
    assert!(
        config["developer_instructions"]
            .as_str()
            .unwrap()
            .contains("Norma corporativa")
    );
}
