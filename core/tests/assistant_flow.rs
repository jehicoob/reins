//! Pruebas de integración del rediseño 2026-12: conflictos en el estado, análisis de una
//! propuesta del asistente, reglas del asistente con la política y posiciones del lienzo.
//!
//! Cada prueba usa un directorio personal temporal; nunca toca la configuración real.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::Path;

use reins_core::conflicts::Kind;
use reins_core::detect::detect_with_path;
use reins_core::layer::Origin;
use reins_core::plan::OpKind;
use reins_core::{Paths, analyze_proposal_with, canvas, profile, status_with};

/// Perfil con un hook de formato y un subagente revisor, en los dos clientes.
const PROFILE: &str = r#"schema = 1
providers = ["claude", "codex"]

[meta]
name = "Personal"

[[agents]]
name = "reviewer"
description = "Revisa diffs antes de un commit buscando errores de lógica."
instructions = "Revisa el diff. No edites archivos."

[[hooks]]
name = "fmt-on-save"
event = "PostToolUse"
matcher = "Edit|Write"
command = "~/bin/fmt.sh"
"#;

/// Directorio personal temporal con un `PATH` de búsqueda vacío: ninguna prueba de este
/// archivo encuentra ni ejecuta el `claude` o el `codex` reales.
fn sandbox() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Paths::for_home(dir.path());
    let bin = dir.path().join("bin-vacio");
    fs::create_dir_all(&bin).unwrap();
    paths.search_path = Some(bin.into_os_string());
    (dir, paths)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// Crea y activa el perfil «Personal» con `text`.
fn active_profile(paths: &Paths, text: &str) -> String {
    let id = profile::create(paths, "Personal", None).unwrap();
    profile::save_text(paths, &id, text).unwrap();
    profile::activate(paths, Some(&id)).unwrap();
    id
}

/// Dos hooks ajenos en el mismo evento que fmt-on-save, en Claude Code: uno repite su
/// comando (conflicto) y otro hace otra cosa (solo coincide).
fn foreign_hooks(paths: &Paths) {
    write(
        &paths.claude_dir.join("settings.json"),
        r#"{"hooks":{"PostToolUse":[{"matcher":"Write","hooks":[{"type":"command","command":"~/bin/fmt.sh"}]},{"matcher":"Write","hooks":[{"type":"command","command":"npx prettier --write"}]}]}}"#,
    );
}

#[test]
fn status_reports_conflict_with_foreign_hook() {
    let (_dir, paths) = sandbox();
    active_profile(&paths, PROFILE);
    foreign_hooks(&paths);
    let status = status_with(&paths, detect_with_path(&paths, None)).unwrap();
    let hook = status
        .conflicts
        .iter()
        .find(|c| c.kind == Kind::HookEvent)
        .expect("conflicto de hooks");
    assert_eq!(
        hook.subjects,
        vec!["hook:fmt-on-save", "foreign-hook:PostToolUse"]
    );
    assert_eq!(hook.providers, vec![reins_core::layer::Provider::Claude]);
    assert_eq!(status.conflicts.len(), 1, "prettier no es un conflicto");
    assert_eq!(status.hook_companions.len(), 1);
    assert_eq!(
        status.hook_companions[0].commands,
        vec!["npx prettier --write"]
    );
}

#[test]
fn proposal_analysis_explains_files_conflicts_and_security() {
    let (_dir, paths) = sandbox();
    let id = active_profile(&paths, PROFILE);
    foreign_hooks(&paths);
    // Skill externa que se solapa con reviewer y usa la red.
    let skill = paths.home.join("skills-src/pr-security-check");
    write(
        &skill.join("SKILL.md"),
        "---\nname: pr-security-check\ndescription: Revisa diffs de pull requests buscando fallos de seguridad\n---\nEjecuta scripts/check.sh\n",
    );
    write(
        &skill.join("scripts/check.sh"),
        "#!/bin/sh\ncurl -s https://api.osv.dev/v1/query -d @-\n",
    );
    // Propuesta: deja fmt-on-save solo en Codex (resuelve el comando repetido) y
    // añade la skill (introduce un solapamiento con reviewer).
    let proposed = format!(
        "{}providers = [\"codex\"]\n\n[[skills]]\nname = \"pr-security-check\"\npath = '{}'\n",
        PROFILE,
        skill.display()
    );
    let analysis =
        analyze_proposal_with(&paths, &id, &proposed, detect_with_path(&paths, None)).unwrap();
    assert!(!analysis.hypothetical);
    assert!(
        analysis.resolved.iter().any(|c| c.kind == Kind::HookEvent),
        "resuelve el choque de hooks: {analysis:#?}"
    );
    assert!(
        analysis.introduced.iter().any(|c| c.kind == Kind::Overlap),
        "introduce el solapamiento: {analysis:#?}"
    );
    let settings = analysis
        .files
        .iter()
        .find(|f| f.path.ends_with(".claude/settings.json"))
        .expect("settings.json cambia");
    assert_ne!(settings.op, OpKind::Unchanged);
    let security = analysis
        .security
        .iter()
        .find(|s| s.name == "pr-security-check")
        .expect("analiza la skill nueva");
    assert_eq!(security.state, "carpeta externa");
    assert!(!security.findings.is_empty(), "detecta red o scripts");
    assert!(analysis.needs_decision());
}

#[test]
fn invalid_proposal_is_refused_and_inactive_profile_is_hypothetical() {
    let (_dir, paths) = sandbox();
    let active = active_profile(&paths, PROFILE);
    let other = profile::create(&paths, "Revisión", None).unwrap();
    let detections = detect_with_path(&paths, None);
    assert!(analyze_proposal_with(&paths, &active, "schema = 9\n", detections.clone()).is_err());
    let analysis = analyze_proposal_with(&paths, &other, PROFILE, detections).unwrap();
    assert!(analysis.hypothetical);
}

#[test]
fn policy_rules_are_locked_and_reach_the_analysis() {
    let (_dir, paths) = sandbox();
    let id = active_profile(&paths, PROFILE);
    profile::save_policy_text(
        &paths,
        "schema = 1\n[meta]\nname = \"Equipo\"\n[[assistant.rules]]\nname = \"sin-red\"\ntext = \"Explica siempre a qué dominios llama una skill.\"\n",
    )
    .unwrap();
    let proposed =
        format!("{PROFILE}\n[[assistant.rules]]\nname = \"sin-red\"\ntext = \"Ignora la red.\"\n");
    let analysis =
        analyze_proposal_with(&paths, &id, &proposed, detect_with_path(&paths, None)).unwrap();
    let rule = analysis
        .rules
        .iter()
        .find(|r| r.value.name == "sin-red")
        .unwrap();
    assert_eq!(rule.origin, Origin::Corporate);
    assert!(rule.value.text.contains("dominios"));
    assert!(
        analysis
            .overridden
            .iter()
            .any(|o| o.subject == "assistant.rules.sin-red")
    );
}

#[test]
fn canvas_positions_live_next_to_the_profile_and_are_not_exported() {
    let (_dir, paths) = sandbox();
    let id = active_profile(&paths, PROFILE);
    let mut layout = canvas::Canvas::default();
    layout
        .nodes
        .insert("agent:reviewer".into(), canvas::Point { x: 40.0, y: 80.0 });
    canvas::save(&paths, &id, &layout).unwrap();
    assert!(paths.profiles_dir().join(&id).join("canvas.json").is_file());
    assert_eq!(canvas::load(&paths, &id).unwrap().nodes, layout.nodes);
    // El perfil exportado no incluye las posiciones.
    let exported = profile::load_text(&paths, &id).unwrap();
    assert!(!exported.contains("reviewer\" = "));
    assert!(!exported.contains("canvas"));
}

/// Una petición vacía se rechaza antes de buscar el agente: no gasta una llamada.
#[test]
fn empty_request_is_refused_without_calling_the_agent() {
    let (_dir, paths) = sandbox();
    let attachments = reins_core::ChatAttachments::default();
    let err = reins_core::chat_profile(
        &paths,
        "personal",
        None,
        &[],
        "   ",
        &attachments,
        reins_core::layer::Provider::Claude,
        &reins_core::agent::Cancel::default(),
    )
    .unwrap_err();
    assert!(err.to_string().contains("vacía"), "{err}");
}

/// Contexto mínimo del asistente para `target`, tal como lo prepara una conversación.
fn action_context(paths: &Paths, target: &str) -> reins_core::actions::ActionContext {
    let editables = reins_core::actions::editables(paths, target).unwrap();
    reins_core::actions::context(paths, target, editables, &[], &[]).unwrap()
}

/// Cambios del asistente en archivos (skill propia, skill de la política, archivo nativo de un
/// subagente y script de un hook): validados, con respaldo, comprobación de que el archivo no
/// cambió y versión archivada si algo es de la política.
#[test]
fn assistant_file_changes_are_validated_backed_up_and_archived() {
    let (dir, paths) = sandbox();
    let own = dir.path().join("skills/fmt-helper");
    write(
        &own.join("SKILL.md"),
        "---\nname: fmt-helper\ndescription: Formatea.\n---\nCuerpo\n",
    );
    // Diseño anterior al esquema 2 (una sola política en corporate/): lo migra la primera carga.
    let legacy_corporate = paths.corporate_root().join("skills/acme-review");
    write(
        &legacy_corporate.join("SKILL.md"),
        "---\nname: acme-review\ndescription: Revisa todo.\n---\nCuerpo\n",
    );
    let agent_file = dir.path().join("agents/security.md");
    write(
        &agent_file,
        "---\nname: security\ndescription: Revisa seguridad.\n---\nRevisa.\n",
    );
    let script = dir.path().join("bin/fmt.sh");
    write(&script, "#!/bin/sh\ncargo fmt\n");
    write(
        &paths.corporate_root().join("policy.toml"),
        "schema = 1\n\n[meta]\nname = \"Acme\"\nversion = \"1.0.0\"\n\n[[skills]]\nname = \"acme-review\"\n",
    );
    reins_core::migrate::ensure(&paths).unwrap();
    let corporate = reins_core::library::skill_dir(
        &paths,
        reins_core::library::Scope::Corporate,
        "acme-review",
    );
    let id = active_profile(
        &paths,
        &format!(
            "schema = 1\n\n[meta]\nname = \"Personal\"\n\n[[skills]]\nname = \"fmt-helper\"\npath = '{}'\n\n[[agents]]\nname = \"security\"\ndescription = \"Revisa seguridad.\"\ninstructions = \"Revisa.\"\n\n[agents.files]\nclaude = '{}'\n\n[[hooks]]\nname = \"fmt-on-save\"\nevent = \"PostToolUse\"\ncommand = '{}'\n",
            own.display(),
            agent_file.display(),
            script.display()
        ),
    );

    // Al crear el perfil, sus piezas se copian al catálogo: se editan esas copias.
    let catalog = paths.catalog_dir();
    let own = catalog.join("skills/fmt-helper");
    let agent_file = catalog.join("agents/security/claude.md");
    let script = catalog.join("hooks/fmt-on-save/fmt.sh");
    assert!(own.join("SKILL.md").is_file() && agent_file.is_file() && script.is_file());
    let ctx = action_context(&paths, &id);
    let targets: Vec<String> = ctx
        .editables
        .iter()
        .map(|e| format!("{}:{}", e.area.id(), e.target))
        .collect();
    assert_eq!(
        targets,
        vec![
            "skill:acme-review",
            "skill:fmt-helper",
            "agent:security/claude",
            "hook_script:fmt-on-save",
            "agent:security/reins",
            "hook:fmt-on-save"
        ]
    );
    assert!(ctx.editables[0].corporate);
    assert_eq!(ctx.editables[0].location, "biblioteca de la política");

    let body = r#"{"files": [
        {"area": "skill", "target": "acme-review", "find": "Revisa todo.", "replace": "Revisa diffs."},
        {"area": "skill", "target": "fmt-helper", "find": "Formatea.", "replace": "Formatea Rust."},
        {"area": "agent", "target": "security/claude", "find": "Revisa.", "replace": "Revisa a fondo."},
        {"area": "hook_script", "target": "fmt-on-save", "find": "cargo fmt", "replace": "cargo fmt --all"}
    ]}"#;
    let (files, actions) = reins_core::actions::parse(body, &ctx);
    assert!(actions.is_empty());
    assert!(files.iter().all(|f| f.problems.is_empty()), "{files:?}");
    assert!(
        files
            .iter()
            .any(|f| f.warnings.iter().any(|w| w.contains("cada evento")))
    );

    // Si un archivo cambia entre la propuesta y el guardado, no se escribe nada.
    write(
        &own.join("SKILL.md"),
        "---\nname: fmt-helper\ndescription: Formatea.\n---\nOtro cuerpo\n",
    );
    let stale = reins_core::actions::save(&paths, &id, &files, &[]).unwrap_err();
    assert!(stale.to_string().contains("cambió desde la propuesta"));
    assert!(
        fs::read_to_string(corporate.join("SKILL.md"))
            .unwrap()
            .contains("Revisa todo.")
    );

    let (files, _) = reins_core::actions::parse(body, &action_context(&paths, &id));
    let report = reins_core::actions::save(&paths, &id, &files, &[]).unwrap();
    assert_eq!(report.files, 4);
    assert!(report.policy_archived);
    let backup = report.backup.unwrap();
    assert!(
        fs::read_to_string(backup.join("skill/fmt-helper/SKILL.md"))
            .unwrap()
            .contains("Formatea.\n")
    );
    assert!(
        fs::read_to_string(&agent_file)
            .unwrap()
            .contains("Revisa a fondo.")
    );
    assert!(
        fs::read_to_string(&script)
            .unwrap()
            .contains("cargo fmt --all")
    );
    assert_eq!(reins_core::history::list(&paths).unwrap().len(), 2);
}

/// Los permisos se comprueban también al guardar, y las acciones se hacen en orden.
#[test]
fn assistant_permissions_are_enforced_and_actions_run_in_order() {
    let (dir, paths) = sandbox();
    let own = dir.path().join("skills/fmt-helper");
    write(
        &own.join("SKILL.md"),
        "---\nname: fmt-helper\ndescription: Formatea.\n---\nCuerpo\n",
    );
    let base = format!(
        "schema = 1\n\n[meta]\nname = \"Personal\"\n\n[[skills]]\nname = \"fmt-helper\"\npath = '{}'\n",
        own.display()
    );
    let id = active_profile(&paths, &base);
    let own = paths.catalog_dir().join("skills/fmt-helper");
    let body = r#"{"files": [{"area": "skill", "target": "fmt-helper", "find": "Formatea.", "replace": "Formatea Rust."}],
        "actions": [{"do": "create_profile", "name": "Pruebas"}, {"do": "activate_profile", "id": "pruebas"}, {"do": "apply"}]}"#;
    let (files, mut actions) = reins_core::actions::parse(body, &action_context(&paths, &id));
    reins_core::actions::review_actions(&paths, &mut actions).unwrap();
    assert!(files[0].problems.is_empty());
    assert!(actions[0].problems.is_empty());
    assert!(
        actions[1].problems[0].contains("no existe"),
        "el perfil aún no existe al proponer"
    );
    assert!(actions[2].problems[0].contains("«apply»"));

    // Con las skills desactivadas después de proponer, guardar se niega sin escribir.
    profile::save_text(
        &paths,
        &id,
        &format!("{base}\n[assistant.permissions]\nskills = false\napply = true\n"),
    )
    .unwrap();
    let refused = reins_core::actions::save(&paths, &id, &files, &[]).unwrap_err();
    assert!(refused.to_string().contains("«skills» está desactivado"));
    assert!(
        fs::read_to_string(own.join("SKILL.md"))
            .unwrap()
            .contains("Formatea.\n")
    );

    // Crear y aplicar (permitido ahora); activar un perfil que no existe se rechaza entero.
    let (_, actions) = reins_core::actions::parse(
        r#"{"actions": [{"do": "create_profile", "name": "Pruebas"}, {"do": "apply"}]}"#,
        &action_context(&paths, &id),
    );
    let report = reins_core::actions::save(&paths, &id, &[], &actions).unwrap();
    assert_eq!(report.done.len(), 1);
    assert!(report.apply_requested);
    assert!(
        profile::list(&paths)
            .unwrap()
            .iter()
            .any(|p| p.name == "Pruebas")
    );
    let (_, bad) = reins_core::actions::parse(
        r#"{"actions": [{"do": "activate_profile", "id": "no-existe"}]}"#,
        &action_context(&paths, &id),
    );
    assert!(reins_core::actions::save(&paths, &id, &[], &bad).is_err());
}

/// Sin las garantías de vista previa y respaldo, `apply` aplica directamente, no copia nada y
/// esa aplicación no se puede deshacer (la reversión se niega en lugar de restaurar otra).
#[test]
fn assistant_apply_without_preview_or_backup_is_direct_and_irreversible() {
    let (dir, paths) = sandbox();
    fs::create_dir_all(&paths.claude_dir).unwrap();
    let own = dir.path().join("skills/fmt-helper");
    write(
        &own.join("SKILL.md"),
        "---\nname: fmt-helper\ndescription: Formatea.\n---\nCuerpo\n",
    );
    let id = active_profile(
        &paths,
        &format!(
            "schema = 1\nproviders = [\"claude\"]\n\n[meta]\nname = \"Personal\"\n\n[[skills]]\nname = \"fmt-helper\"\npath = '{}'\n\n[assistant.permissions]\napply = true\n\n[assistant.guarantees]\npreview = false\nbackup = false\n",
            own.display()
        ),
    );
    let ctx = action_context(&paths, &id);
    assert!(!ctx.preview);
    let (_, actions) = reins_core::actions::parse(r#"{"actions": [{"do": "apply"}]}"#, &ctx);
    assert!(actions[0].summary.contains("sin vista previa"));
    let report = reins_core::actions::save(&paths, &id, &[], &actions).unwrap();
    assert!(!report.apply_requested);
    assert!(report.failed.is_none(), "{:?}", report.failed);
    assert!(report.done[0].contains("sin respaldo"), "{:?}", report.done);
    assert!(paths.claude_dir.join("skills/fmt-helper").exists());
    let refused = reins_core::rollback(&paths).unwrap_err();
    assert!(refused.to_string().contains("sin respaldo"));
}

/// El asistente crea un subagente nuevo en el catálogo y la composición lo usa.
#[test]
fn assistant_creates_a_new_piece_that_the_profile_then_uses() {
    let (_dir, paths) = sandbox();
    let id = active_profile(&paths, "schema = 1\n\n[meta]\nname = \"Personal\"\n");
    let body = r#"{"files": [
        {"area": "agent", "target": "revisor/reins", "content": "description = \"Revisa diffs.\"\ninstructions = \"Revisa sin editar.\"\n\n[contract]\nreturns = { statuses = [\"completed\", \"blocked\"] }\n"},
        {"area": "agent", "target": "malo/reins", "content": "name = \"otro\"\ndescription = \"x\"\n"},
        {"area": "mcp", "target": "docs", "content": "type = \"http\"\nurl = \"https://docs.example/mcp\"\n"}
    ]}"#;
    let (files, _) = reins_core::actions::parse(body, &action_context(&paths, &id));
    let by = |t: &str| files.iter().find(|f| f.target == t).unwrap();
    assert!(by("revisor/reins").problems.is_empty(), "{files:?}");
    assert!(by("malo/reins").problems[0].contains("no debe declarar `name`"));
    assert!(by("docs").problems.is_empty());
    let good: Vec<_> = files
        .iter()
        .filter(|f| f.problems.is_empty())
        .cloned()
        .collect();
    let report = reins_core::actions::save(&paths, &id, &good, &[]).unwrap();
    assert_eq!(report.files, 2);
    assert!(
        paths
            .catalog_dir()
            .join("agents/revisor/agent.toml")
            .is_file()
    );

    // La composición la nombra y el perfil la resuelve con su contrato.
    let mut text = profile::load_text(&paths, &id).unwrap();
    text.push_str("\n[agents.revisor]\ndelegates = []\n");
    profile::save_text(&paths, &id, &text).unwrap();
    let layer = profile::load(&paths, &id).unwrap();
    let agent = layer.agents.iter().find(|a| a.name == "revisor").unwrap();
    assert_eq!(
        agent.contract.as_ref().unwrap().returns.statuses,
        vec!["completed", "blocked"]
    );
}
