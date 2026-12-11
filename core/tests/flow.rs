//! Pruebas de integración del flujo completo: plan → aplicar → deriva → reversión.
//!
//! Cada prueba usa un directorio personal temporal; nunca toca la configuración real.

// Los ayudantes de prueba están fuera de las funciones `#[test]`, donde clippy no aplica
// la excepción de `clippy.toml`; en pruebas, un fallo debe detenerlas.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use reins_core::detect::{Detection, detect_with_path};
use reins_core::plan::{OpKind, Plan};
use reins_core::validate::Level;
use reins_core::{Paths, apply_with, plan_with, rollback};

/// Directorio personal temporal con sus rutas.
struct Sandbox {
    _dir: tempfile::TempDir,
    paths: Paths,
}

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("tempdir");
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

    fn read(&self, relative: &str) -> String {
        fs::read_to_string(self.home().join(relative)).unwrap()
    }

    fn personal(&self, text: &str) {
        self.write(".config/reins/personal.toml", text);
    }

    fn corporate(&self, text: &str) {
        self.write(".config/reins/corporate.toml", text);
    }

    fn detections(&self) -> Vec<Detection> {
        detect_with_path(&self.paths, None)
    }

    fn plan(&self) -> Plan {
        plan_with(&self.paths, self.detections()).unwrap()
    }

    fn apply(&self) -> reins_core::apply::ApplyReport {
        apply_with(&self.paths, self.detections()).unwrap()
    }

    /// Crea una skill válida y devuelve su carpeta.
    fn skill(&self, name: &str) -> PathBuf {
        let dir = self.home().join("skills-src").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Skill de prueba\n---\nCuerpo\n"),
        )
        .unwrap();
        dir
    }
}

const PERSONAL: &str = include_str!("fixtures/personal.toml");

fn ops_of(plan: &Plan, kind: OpKind) -> Vec<&str> {
    plan.ops
        .iter()
        .filter(|o| o.op == kind)
        .map(|o| o.label.as_str())
        .collect()
}

#[test]
fn applies_full_profile_to_both_providers() {
    let sb = Sandbox::new();
    let skill_dir = sb.skill("demo-skill");
    sb.personal(&format!(
        "{PERSONAL}\n[[skills]]\nname = \"demo-skill\"\npath = '{}'\n",
        skill_dir.display()
    ));

    let plan = sb.plan();
    assert!(plan.can_apply(), "{:#?}", plan.findings);
    assert!(ops_of(&plan, OpKind::Conflict).is_empty());

    let report = sb.apply();
    assert!(report.backup.is_some());

    // Claude Code
    let agent = sb.read(".claude/agents/reviewer.md");
    assert!(agent.contains("name: \"reviewer\""));
    assert!(agent.contains("model: \"sonnet\""));
    let settings: serde_json::Value =
        serde_json::from_str(&sb.read(".claude/settings.json")).unwrap();
    assert_eq!(settings["model"], "opus");
    let claude_json: serde_json::Value = serde_json::from_str(&sb.read(".claude.json")).unwrap();
    assert_eq!(claude_json["mcpServers"]["context7"]["type"], "http");
    assert_eq!(
        claude_json["mcpServers"]["engram"]["command"],
        "/opt/homebrew/bin/engram"
    );
    assert!(sb.read(".claude/CLAUDE.md").contains("Responde en español"));
    assert_eq!(
        fs::read_link(sb.home().join(".claude/skills/demo-skill")).unwrap(),
        skill_dir
    );

    // Codex
    let config: toml::Table = toml::from_str(&sb.read(".codex/config.toml")).unwrap();
    assert_eq!(config["model"].as_str(), Some("gpt-5.6"));
    assert_eq!(config["model_reasoning_effort"].as_str(), Some("high"));
    assert_eq!(config["agents"]["enabled"].as_bool(), Some(true));
    assert_eq!(
        config["mcp_servers"]["context7"]["bearer_token_env_var"].as_str(),
        Some("CONTEXT7_API_KEY")
    );
    let codex_agent: toml::Table = toml::from_str(&sb.read(".codex/agents/reviewer.toml")).unwrap();
    assert_eq!(codex_agent["model"].as_str(), Some("gpt-5.6-luna"));
    assert!(sb.read(".codex/AGENTS.md").contains("Responde en español"));
    assert!(sb.home().join(".agents/skills/demo-skill").exists());

    // Idempotencia: un segundo plan no cambia nada.
    let again = sb.plan();
    assert_eq!(again.changes(), 0, "{:#?}", again.ops);
    assert!(again.ops.iter().all(|o| o.op == OpKind::Unchanged));
}

#[test]
fn preserves_foreign_content_and_restores_previous_values() {
    let sb = Sandbox::new();
    sb.write(
        ".claude.json",
        "{\n  \"numStartups\": 7,\n  \"mcpServers\": {\n    \"mine\": {\"type\": \"stdio\", \"command\": \"x\"}\n  }\n}\n",
    );
    sb.write(
        ".claude/settings.json",
        "{\"model\": \"haiku\", \"theme\": \"dark\"}\n",
    );
    sb.write(
        ".codex/config.toml",
        "# configuración del usuario\nmodel = \"gpt-old\"\n\n[mcp_servers.mine]\ncommand = \"y\"\n",
    );
    sb.personal(PERSONAL);
    sb.apply();

    let claude_json: serde_json::Value = serde_json::from_str(&sb.read(".claude.json")).unwrap();
    assert_eq!(claude_json["numStartups"], 7);
    assert_eq!(claude_json["mcpServers"]["mine"]["command"], "x");
    let settings: serde_json::Value =
        serde_json::from_str(&sb.read(".claude/settings.json")).unwrap();
    assert_eq!(settings["theme"], "dark");
    assert_eq!(settings["model"], "opus");
    let config_text = sb.read(".codex/config.toml");
    assert!(config_text.starts_with("# configuración del usuario"));
    assert!(config_text.contains("[mcp_servers.mine]"));

    // Al dejar de declarar el orquestador, se restauran los valores anteriores.
    let without_orchestrator = PERSONAL
        .replace("[orchestrator.claude]\nmodel = \"opus\"\n", "")
        .replace(
            "[orchestrator.codex]\nmodel = \"gpt-5.6\"\neffort = \"high\"\n",
            "",
        );
    sb.personal(&without_orchestrator);
    let plan = sb.plan();
    assert!(plan.can_apply());
    assert!(ops_of(&plan, OpKind::Remove).contains(&"modelo del orquestador"));
    sb.apply();
    let settings: serde_json::Value =
        serde_json::from_str(&sb.read(".claude/settings.json")).unwrap();
    assert_eq!(settings["model"], "haiku");
    let config: toml::Table = toml::from_str(&sb.read(".codex/config.toml")).unwrap();
    assert_eq!(config["model"].as_str(), Some("gpt-old"));
    assert!(config.get("model_reasoning_effort").is_none());
}

#[test]
fn refuses_to_overwrite_foreign_items() {
    let sb = Sandbox::new();
    sb.write(
        ".claude/agents/reviewer.md",
        "---\nname: reviewer\n---\nMío\n",
    );
    sb.personal(PERSONAL);
    let plan = sb.plan();
    assert!(!plan.can_apply());
    assert_eq!(ops_of(&plan, OpKind::Conflict), vec!["subagente reviewer"]);
    let err = apply_with(&sb.paths, sb.detections()).unwrap_err();
    assert!(err.to_string().contains("conflictos"));
    assert_eq!(
        sb.read(".claude/agents/reviewer.md"),
        "---\nname: reviewer\n---\nMío\n"
    );
    assert!(
        !sb.home().join(".codex/config.toml").exists(),
        "no debe escribir nada"
    );
}

#[test]
fn detects_drift_after_manual_edit() {
    let sb = Sandbox::new();
    sb.personal(PERSONAL);
    sb.apply();
    sb.write(
        ".codex/agents/reviewer.toml",
        "name = \"reviewer\"\n# editado a mano\n",
    );
    let plan = sb.plan();
    let conflict = plan.ops.iter().find(|o| o.op == OpKind::Conflict).unwrap();
    assert_eq!(conflict.label, "subagente reviewer");
    assert!(conflict.reason.as_deref().unwrap().contains("deriva"));
}

#[test]
fn removes_items_no_longer_declared() {
    let sb = Sandbox::new();
    sb.personal(PERSONAL);
    sb.apply();
    let without_agent = PERSONAL.split("[[agents]]").next().unwrap().to_string()
        + "\n[[mcp]]\nname = \"context7\"\ntype = \"http\"\nurl = \"https://mcp.context7.com/mcp\"\nbearer_env = \"CONTEXT7_API_KEY\"\n";
    sb.personal(&without_agent);
    let plan = sb.plan();
    assert!(ops_of(&plan, OpKind::Remove).contains(&"subagente reviewer"));
    assert!(ops_of(&plan, OpKind::Remove).contains(&"MCP engram"));
    sb.apply();
    assert!(!sb.home().join(".claude/agents/reviewer.md").exists());
    assert!(!sb.home().join(".codex/agents/reviewer.toml").exists());
    let claude_json: serde_json::Value = serde_json::from_str(&sb.read(".claude.json")).unwrap();
    assert!(claude_json["mcpServers"].get("engram").is_none());
    assert!(claude_json["mcpServers"].get("context7").is_some());
}

#[test]
fn rollback_restores_original_files_exactly() {
    let sb = Sandbox::new();
    let original_json = "{\n  \"numStartups\": 3\n}\n";
    sb.write(".claude.json", original_json);
    sb.write(".codex/AGENTS.md", "# Reglas propias\n");
    sb.personal(PERSONAL);
    sb.apply();
    assert_ne!(sb.read(".claude.json"), original_json);

    let report = rollback(&sb.paths).unwrap();
    assert!(!report.restored.is_empty());
    assert_eq!(sb.read(".claude.json"), original_json);
    assert_eq!(sb.read(".codex/AGENTS.md"), "# Reglas propias\n");
    assert!(!sb.home().join(".claude/agents/reviewer.md").exists());
    assert!(!sb.home().join(".codex/config.toml").exists());

    // El estado vuelve a estar vacío: un nuevo plan propone crear todo otra vez.
    let plan = sb.plan();
    assert!(
        plan.ops.iter().all(|o| o.op == OpKind::Create),
        "{:#?}",
        plan.ops
    );
    // No queda otro respaldo pendiente.
    assert!(rollback(&sb.paths).is_err());
}

#[test]
fn rollback_refuses_when_files_changed_afterwards() {
    let sb = Sandbox::new();
    sb.personal(PERSONAL);
    sb.apply();
    sb.write(".claude/agents/reviewer.md", "cambio posterior\n");
    let err = rollback(&sb.paths).unwrap_err().to_string();
    assert!(err.contains("cambiaron"), "{err}");
    assert_eq!(sb.read(".claude/agents/reviewer.md"), "cambio posterior\n");
}

#[cfg(unix)]
#[test]
fn symlinked_instruction_file_is_a_conflict() {
    let sb = Sandbox::new();
    let real = sb.write("dotfiles/CLAUDE.md", "# Contrato personal\n");
    fs::create_dir_all(sb.home().join(".claude")).unwrap();
    std::os::unix::fs::symlink(&real, sb.home().join(".claude/CLAUDE.md")).unwrap();
    sb.personal(PERSONAL);
    let plan = sb.plan();
    let conflict = plan.ops.iter().find(|o| o.op == OpKind::Conflict).unwrap();
    assert_eq!(conflict.label, "instrucciones");
    assert!(
        conflict
            .reason
            .as_deref()
            .unwrap()
            .contains("enlace simbólico")
    );
}

#[test]
fn corporate_layer_takes_precedence() {
    let sb = Sandbox::new();
    sb.corporate("schema = 1\n[orchestrator.claude]\nmodel = \"sonnet\"\n");
    sb.personal(PERSONAL);
    let plan = sb.plan();
    assert!(
        plan.effective
            .overrides
            .iter()
            .any(|o| o.subject == "orchestrator.claude")
    );
    sb.apply();
    let settings: serde_json::Value =
        serde_json::from_str(&sb.read(".claude/settings.json")).unwrap();
    assert_eq!(settings["model"], "sonnet");
}

#[test]
fn disabled_delegation_skips_agents() {
    let sb = Sandbox::new();
    sb.personal(&PERSONAL.replace(
        "[delegation]\nenabled = true",
        "[delegation]\nenabled = false",
    ));
    // Una regla ajena en la lista de denegados debe conservarse.
    sb.write(
        ".claude/settings.json",
        "{\"permissions\": {\"deny\": [\"Bash(rm:*)\"]}}",
    );
    let plan = sb.plan();
    assert!(!plan.ops.iter().any(|o| o.label.starts_with("subagente")));
    sb.apply();
    let config: toml::Table = toml::from_str(&sb.read(".codex/config.toml")).unwrap();
    assert_eq!(config["agents"]["enabled"].as_bool(), Some(false));
    let settings: serde_json::Value =
        serde_json::from_str(&sb.read(".claude/settings.json")).unwrap();
    let deny: Vec<&str> = settings["permissions"]["deny"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert_eq!(deny, ["Bash(rm:*)", "Agent"]);
}

#[test]
fn claude_effort_and_combined_instruction_files() {
    let sb = Sandbox::new();
    sb.write("docs/corp.md", "Norma corporativa");
    sb.write("docs/mio.md", "Preferencia personal");
    let home = sb.home().display().to_string();
    sb.corporate(&format!(
        "schema = 1\ninstructions_file = '{home}/docs/corp.md'\n[meta]\nname = \"Acme\"\n"
    ));
    sb.personal(&format!(
        "schema = 1\nproviders = [\"claude\", \"codex\"]\ninstructions_file = '{home}/docs/mio.md'\n[orchestrator.claude]\nmodel = \"opus\"\neffort = \"high\"\n"
    ));
    sb.apply();
    let settings: serde_json::Value =
        serde_json::from_str(&sb.read(".claude/settings.json")).unwrap();
    assert_eq!(settings["effortLevel"], "high");
    // Claude importa los dos archivos, primero el corporativo; Codex recibe ambos textos.
    // En Windows la importación va con barras normales (`@C:/…`, spec 21).
    let import = |file: &str| {
        let path = format!("{home}/docs/{file}");
        format!(
            "@{}",
            if cfg!(windows) {
                path.replace('\\', "/")
            } else {
                path
            }
        )
    };
    let claude = sb.read(".claude/CLAUDE.md");
    let corp = claude.find(&import("corp.md")).unwrap();
    let mine = claude.find(&import("mio.md")).unwrap();
    assert!(corp < mine, "{claude}");
    let codex = sb.read(".codex/AGENTS.md");
    assert!(codex.find("Norma corporativa").unwrap() < codex.find("Preferencia personal").unwrap());
}

#[test]
fn cross_provider_delegation_requires_plugin_and_cli() {
    let sb = Sandbox::new();
    sb.personal(&PERSONAL.replace(
        "[delegation]\nenabled = true",
        "[delegation]\nenabled = true\nclaude_to_codex = true",
    ));
    let plan = sb.plan();
    let errors: Vec<_> = plan
        .findings
        .iter()
        .filter(|f| f.level == Level::Error)
        .collect();
    assert_eq!(errors.len(), 2, "{errors:#?}");
    assert!(!plan.can_apply());
}

#[test]
fn invalid_skill_blocks_apply() {
    let sb = Sandbox::new();
    sb.personal(&format!(
        "{PERSONAL}\n[[skills]]\nname = \"missing\"\npath = \"/nonexistent/skill\"\n"
    ));
    let plan = sb.plan();
    assert!(
        plan.findings
            .iter()
            .any(|f| f.level == Level::Error && f.subject == "skills.missing")
    );
    assert!(apply_with(&sb.paths, sb.detections()).is_err());
}
