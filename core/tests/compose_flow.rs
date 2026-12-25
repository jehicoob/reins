//! Pruebas de integración de la composición (esquema 2, `docs/spec/19-perfiles-modulares.md`):
//! lo que se escribe en Claude Code y Codex para piezas exclusivas, delegación y contratos,
//! la migración de una configuración con carpetas externas y el cambio de corporativo.
//!
//! Cada prueba usa un directorio personal temporal; nunca toca la configuración real.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};

use reins_core::compose::{CompositionEdit, PieceKind};
use reins_core::detect::detect_with_path;
use reins_core::{Paths, apply_with, corporate, edit_composition, migrate, plan_with, profile};

fn sandbox() -> (tempfile::TempDir, Paths) {
    let dir = tempfile::tempdir().unwrap();
    let mut paths = Paths::for_home(dir.path());
    // PATH de búsqueda vacío: nunca se detectan ni ejecutan el `claude` o el `codex` reales.
    paths.search_path = Some(dir.path().join("bin-vacio").into_os_string());
    fs::create_dir_all(&paths.claude_dir).unwrap();
    fs::create_dir_all(&paths.codex_dir).unwrap();
    (dir, paths)
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn apply(paths: &Paths) {
    let plan = plan_with(paths, detect_with_path(paths, None)).unwrap();
    assert!(
        plan.can_apply(),
        "{:#?}",
        plan.findings
            .iter()
            .filter(|f| f.level == reins_core::validate::Level::Error)
            .collect::<Vec<_>>()
    );
    apply_with(paths, detect_with_path(paths, None)).unwrap();
}

/// Perfil del esquema 1 con un MCP exclusivo de un subagente, una skill exclusiva, un hook
/// exclusivo, una cadena de delegación y un contrato.
fn composed_profile(skill_dir: &Path) -> String {
    format!(
        r#"schema = 1
providers = ["claude", "codex"]

[meta]
name = "Orquestador"

[delegation]
delegates = ["ui-designer"]

[[skills]]
name = "ui-design"
path = '{}'
exclusive = true

[[mcp]]
name = "stitch"
type = "http"
url = "https://stitch.example/mcp"
exclusive = true

[[mcp]]
name = "apagado"
type = "http"
url = "https://off.example/mcp"
enabled = false

[[hooks]]
name = "captura"
event = "PostToolUse"
command = "echo captura"
exclusive = true

[[agents]]
name = "ui-designer"
description = "Diseña pantallas."
instructions = "Diseña interfaces."
skills = ["ui-design"]
mcp = ["stitch"]
hooks = ["captura"]
delegates = ["browser-tester"]
[agents.contract]
returns = {{ format = "markdown", statuses = ["completed", "blocked"], sections = ["Resultado", "Evidencia"] }}

[[agents]]
name = "browser-tester"
description = "Prueba en el navegador."
instructions = "Prueba flujos."
delegates = []
"#,
        skill_dir.display()
    )
}

/// Archivo al que remite `CLAUDE.md`: el destino del enlace en Unix o, en Windows (sin
/// enlaces de archivo), la ruta de su primera importación `@ruta`.
fn claude_md_target(claude_md: &Path) -> PathBuf {
    if cfg!(windows) {
        let text = fs::read_to_string(claude_md).unwrap();
        PathBuf::from(text.lines().find_map(|l| l.strip_prefix('@')).unwrap())
    } else {
        fs::read_link(claude_md).unwrap()
    }
}

#[test]
fn composition_reaches_each_client_with_what_it_can_enforce() {
    let (dir, paths) = sandbox();
    let skill = dir.path().join("ext/ui-design");
    write(
        &skill.join("SKILL.md"),
        "---\nname: ui-design\ndescription: Diseño de interfaces.\n---\nCuerpo\n",
    );
    let id = profile::create(&paths, "Orquestador", None).unwrap();
    profile::save_text(&paths, &id, &composed_profile(&skill)).unwrap();
    profile::activate(&paths, Some(&id)).unwrap();

    // El perfil queda como composición y sus piezas en el catálogo.
    let text = profile::load_text(&paths, &id).unwrap();
    assert!(text.starts_with("schema = 2"), "{text}");
    assert!(!text.contains("/ext/"), "sin rutas externas: {text}");
    assert!(
        paths
            .catalog_dir()
            .join("skills/ui-design/SKILL.md")
            .is_file()
    );
    assert!(paths.catalog_dir().join("mcp/stitch.toml").is_file());

    apply(&paths);

    // Claude Code: el MCP exclusivo y el hook van solo en el archivo del subagente.
    let claude_json = fs::read_to_string(&paths.claude_json).unwrap_or_default();
    assert!(!claude_json.contains("stitch"), "{claude_json}");
    assert!(
        !claude_json.contains("apagado"),
        "desactivar es no instalar"
    );
    let settings = fs::read_to_string(paths.claude_dir.join("settings.json")).unwrap_or_default();
    assert!(!settings.contains("echo captura"), "{settings}");
    let ui = fs::read_to_string(paths.claude_dir.join("agents/ui-designer.md")).unwrap();
    assert!(ui.contains("skills: [\"ui-design\"]"), "{ui}");
    assert!(ui.contains("mcpServers: [{\"stitch\""), "{ui}");
    assert!(ui.contains("\"PostToolUse\""), "{ui}");
    assert!(ui.contains("## Contrato (generado por Reins)"), "{ui}");
    assert!(ui.contains("completed | blocked"), "{ui}");
    assert!(
        ui.contains("- browser-tester: Prueba en el navegador."),
        "{ui}"
    );
    let tester = fs::read_to_string(paths.claude_dir.join("agents/browser-tester.md")).unwrap();
    assert!(tester.contains("disallowedTools: \"Agent\""), "{tester}");

    // Orquestador: bloque «Delegación».
    let rules = fs::read_to_string(paths.claude_dir.join("CLAUDE.md")).unwrap();
    assert!(
        rules.contains("## Delegación (generado por Reins)"),
        "{rules}"
    );
    assert!(rules.contains("**ui-designer**"), "{rules}");

    // Codex: sin MCP exclusivo, el otro rol desactiva la skill exclusiva y la profundidad es 2.
    let config = fs::read_to_string(paths.codex_dir.join("config.toml")).unwrap();
    assert!(!config.contains("stitch"), "{config}");
    assert!(config.contains("max_depth = 2"), "{config}");
    let codex_tester =
        fs::read_to_string(paths.codex_dir.join("agents/browser-tester.toml")).unwrap();
    assert!(
        codex_tester.contains("name = \"ui-design\""),
        "{codex_tester}"
    );
    assert!(codex_tester.contains("enabled = false"), "{codex_tester}");
    let codex_ui = fs::read_to_string(paths.codex_dir.join("agents/ui-designer.toml")).unwrap();
    assert!(!codex_ui.contains("enabled = false"), "{codex_ui}");
    assert!(
        codex_ui.contains("Contrato (generado por Reins)"),
        "{codex_ui}"
    );

    // Las skills enlazan a la copia del catálogo, nunca a la carpeta externa.
    let link = fs::read_link(paths.claude_dir.join("skills/ui-design")).unwrap();
    assert!(link.starts_with(&paths.reins_home), "{}", link.display());
}

#[test]
fn migration_copies_external_pieces_and_keeps_client_content() {
    let (dir, paths) = sandbox();
    // Configuración «antigua»: perfil del esquema 1 con skill, instrucciones y script fuera.
    let ext = dir.path().join("ai");
    write(
        &ext.join("skills/pdf/SKILL.md"),
        "---\nname: pdf\ndescription: PDFs.\n---\nCuerpo\n",
    );
    write(&ext.join("AGENTS.md"), "# Contrato personal\n");
    write(&dir.path().join("bin/check.sh"), "#!/bin/sh\necho ok\n");
    let profile_dir = paths.profiles_dir().join("personal");
    write(
        &profile_dir.join("profile.toml"),
        &format!(
            "schema = 1\nproviders = [\"claude\", \"codex\"]\ninstructions_file = '{}'\n\n[meta]\nname = \"Personal\"\n\n[[skills]]\nname = \"pdf\"\npath = '{}'\n\n[[hooks]]\nname = \"check\"\nevent = \"Stop\"\ncommand = \"~/bin/check.sh\"\n",
            ext.join("AGENTS.md").display(),
            ext.join("skills/pdf").display()
        ),
    );
    write(&paths.settings_file(), "active_profile = \"personal\"\n");
    // Política única anterior al esquema 2.
    write(
        &paths.corporate_root().join("policy.toml"),
        "schema = 1\n\n[meta]\nname = \"Acme\"\nversion = \"1.0.0\"\n",
    );

    let report = migrate::ensure(&paths).unwrap().unwrap();
    assert!(report.failed.is_empty(), "{report:#?}");
    assert!(
        report
            .backup
            .as_ref()
            .unwrap()
            .join("profiles/personal/profile.toml")
            .is_file()
    );
    assert!(migrate::ensure(&paths).unwrap().is_none(), "solo una vez");

    let text = profile::load_text(&paths, "personal").unwrap();
    assert!(!text.contains(&ext.display().to_string()), "{text}");
    assert!(profile_dir.join("profile.v1.toml").is_file());
    assert_eq!(paths.active_corporate().as_deref(), Some("acme"));
    let hook = fs::read_to_string(paths.catalog_dir().join("hooks/check/hook.toml")).unwrap();
    assert!(hook.contains("{dir}/check.sh"), "{hook}");

    apply(&paths);
    let claude_md = paths.claude_dir.join("CLAUDE.md");
    let target = claude_md_target(&claude_md);
    assert!(
        target.starts_with(&paths.reins_home),
        "{}",
        target.display()
    );
    // En Unix `CLAUDE.md` es el enlace; en Windows importa ese archivo con `@ruta`.
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "# Contrato personal\n"
    );
    // El hook ejecuta el script del catálogo; en Windows con `\`, escapadas en el JSON.
    let settings = fs::read_to_string(paths.claude_dir.join("settings.json")).unwrap();
    let script = paths
        .catalog_dir()
        .join("hooks")
        .join("check")
        .join("check.sh");
    let escaped = serde_json::to_string(&script.display().to_string()).unwrap();
    assert!(settings.contains(escaped.trim_matches('"')), "{settings}");
    // La carpeta externa sigue intacta.
    assert!(ext.join("skills/pdf/SKILL.md").is_file());
}

#[test]
fn switching_corporate_installs_and_removes_only_its_pieces() {
    let (dir, paths) = sandbox();
    let skill = dir.path().join("ext/regla-acme");
    write(
        &skill.join("SKILL.md"),
        "---\nname: regla-acme\ndescription: Reglas de Acme.\n---\nCuerpo\n",
    );
    migrate::ensure(&paths).unwrap();
    let acme = corporate::create(&paths, "Acme").unwrap();
    profile::save_policy_text(
        &paths,
        &format!(
            "schema = 1\nproviders = [\"claude\"]\n\n[meta]\nname = \"Acme\"\n\n[[skills]]\nname = \"regla-acme\"\npath = '{}'\n",
            skill.display()
        ),
    )
    .unwrap();
    let other = corporate::create(&paths, "Cliente X").unwrap();
    corporate::activate(&paths, Some(&acme)).unwrap();
    apply(&paths);
    let link = paths.claude_dir.join("skills/regla-acme");
    assert!(link.exists());

    corporate::activate(&paths, Some(&other)).unwrap();
    apply(&paths);
    assert!(
        !link.exists(),
        "al cambiar de corporativo se retira lo suyo"
    );

    corporate::activate(&paths, None).unwrap();
    apply(&paths);
    assert!(!link.exists());
}

/// Soltar en la política una pieza del catálogo personal la copia al catálogo corporativo y
/// la deja visible; una pieza que no existe se rechaza en vez de guardarse rota.
#[test]
fn connecting_a_personal_piece_to_the_policy_copies_it() {
    let (_dir, paths) = sandbox();
    migrate::ensure(&paths).unwrap();
    write(
        &paths.catalog_dir().join("agents/browser-tester/agent.toml"),
        "description = \"Prueba en el navegador.\"\ninstructions = \"Prueba flujos.\"\n",
    );
    corporate::create(&paths, "Acme").unwrap();
    profile::save_policy_text(&paths, "schema = 1\n\n[meta]\nname = \"Acme\"\n").unwrap();

    let connect = |name: &str, corporate: bool| CompositionEdit::Connect {
        kind: PieceKind::Agent,
        name: name.into(),
        to: None,
        exclusive: false,
        codex: None,
        corporate,
    };
    edit_composition(
        &paths,
        profile::POLICY_TARGET,
        &connect("browser-tester", false),
    )
    .unwrap();
    assert!(
        profile::corporate_catalog(&paths)
            .agent_dir("browser-tester")
            .join("agent.toml")
            .is_file()
    );
    let policy = profile::load_policy(&paths).unwrap().unwrap();
    assert!(
        policy.agents.iter().any(|a| a.name == "browser-tester"),
        "{policy:#?}"
    );
    assert!(policy.notes.is_empty(), "{:?}", policy.notes);
    let text = profile::load_policy_text(&paths).unwrap().unwrap();
    assert!(!text.contains("corporate"), "propia de la política: {text}");

    // Ya corporativa: conectarla otra vez no la duplica ni la rompe.
    edit_composition(
        &paths,
        profile::POLICY_TARGET,
        &connect("browser-tester", true),
    )
    .unwrap();
    assert!(
        profile::load_policy(&paths)
            .unwrap()
            .unwrap()
            .notes
            .is_empty()
    );

    let err =
        edit_composition(&paths, profile::POLICY_TARGET, &connect("no-existe", false)).unwrap_err();
    assert!(err.to_string().contains("no está en tu catálogo"), "{err}");

    // En un perfil personal, una pieza que no está en ningún catálogo tampoco se guarda.
    let id = profile::create(&paths, "Pruebas", None).unwrap();
    let err = edit_composition(&paths, &id, &connect("fantasma", false)).unwrap_err();
    assert!(err.to_string().contains("Falta"), "{err}");
    assert!(
        !profile::load_text(&paths, &id)
            .unwrap()
            .contains("fantasma")
    );
}

/// Casos de «Piezas en las dos capas»: idéntica, distinta, parecida con otro nombre,
/// instrucciones (que sí se duplican) y retirar el duplicado personal conservando las
/// delegaciones hacia él.
#[test]
fn overlap_between_policy_and_personal_profiles() {
    use reins_core::layer::Origin;
    use reins_core::overlap::{self, Sameness};
    let (_dir, paths) = sandbox();
    migrate::ensure(&paths).unwrap();
    let agent = |name: &str, desc: &str| {
        write(
            &paths
                .catalog_dir()
                .join(format!("agents/{name}/agent.toml")),
            &format!("description = \"{desc}\"\ninstructions = \"Hace {name}.\"\n"),
        );
    };
    agent("browser-tester", "Prueba en el navegador.");
    agent("ui-designer", "Diseña pantallas.");
    agent("qa", "Revisa calidad.");
    write(
        &paths.catalog_dir().join("instructions/reglas.md"),
        "# Reglas\n",
    );
    let id = profile::create(&paths, "Personal", None).unwrap();
    profile::save_text(
        &paths,
        &id,
        "schema = 2\n[meta]\nname = \"Personal\"\n[orchestrator]\ninstructions = [\"reglas\"]\n[agents.browser-tester]\n[agents.qa]\n[agents.ui-designer]\ndelegates = [\"browser-tester\"]\n",
    )
    .unwrap();
    profile::activate(&paths, Some(&id)).unwrap();
    corporate::create(&paths, "Acme").unwrap();
    profile::save_policy_text(&paths, "schema = 1\n\n[meta]\nname = \"Acme\"\n").unwrap();
    let policy = profile::POLICY_TARGET;

    // Idéntico: una sola copia en los clientes, y se avisa de quién delega en él.
    let found = overlap::check(&paths, policy, PieceKind::Agent, "browser-tester", false).unwrap();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(found[0].sameness, Sameness::Identical);
    assert!(!found[0].duplicated_in_clients);
    assert_eq!(found[0].profiles[0].id, id);
    assert_eq!(
        found[0].profiles[0].dependents,
        vec!["«ui-designer» delega en él"]
    );

    // Distinto: la versión corporativa ya existe con otro contenido.
    write(
        &profile::corporate_catalog(&paths)
            .agent_dir("ui-designer")
            .join("agent.toml"),
        "description = \"Diseño corporativo.\"\ninstructions = \"Otra cosa.\"\n",
    );
    let found = overlap::check(&paths, policy, PieceKind::Agent, "ui-designer", true).unwrap();
    assert_eq!(found[0].sameness, Sameness::Different, "{found:#?}");

    // Parecido con otro nombre: misma descripción → dos copias en los clientes.
    write(
        &profile::corporate_catalog(&paths)
            .agent_dir("revisor")
            .join("agent.toml"),
        "description = \"Revisa calidad.\"\ninstructions = \"Revisa.\"\n",
    );
    let found = overlap::check(&paths, policy, PieceKind::Agent, "revisor", true).unwrap();
    assert_eq!(found[0].name, "qa");
    assert_eq!(found[0].sameness, Sameness::Similar);
    assert!(found[0].duplicated_in_clients);

    // Instrucciones: se concatenan, así que sí se duplican.
    let found = overlap::check(&paths, policy, PieceKind::Instructions, "reglas", false).unwrap();
    assert!(found[0].duplicated_in_clients, "{found:#?}");

    // Se conecta a la política y se quita del perfil: las delegaciones hacia él se conservan
    // y los clientes lo reciben una vez, desde la política.
    let connect = CompositionEdit::Connect {
        kind: PieceKind::Agent,
        name: "browser-tester".into(),
        to: None,
        exclusive: false,
        codex: None,
        corporate: false,
    };
    edit_composition(&paths, policy, &connect).unwrap();
    overlap::remove_from_profile(&paths, &id, PieceKind::Agent, "browser-tester").unwrap();
    let text = profile::load_text(&paths, &id).unwrap();
    assert!(!text.contains("[agents.browser-tester]"), "{text}");
    assert!(text.contains("delegates = [\"browser-tester\"]"), "{text}");
    let status = reins_core::status(&paths).unwrap();
    let testers: Vec<_> = status
        .effective
        .agents
        .iter()
        .filter(|a| a.value.name == "browser-tester")
        .collect();
    assert_eq!(testers.len(), 1);
    assert_eq!(testers[0].origin, Origin::Corporate);
    let plan = plan_with(&paths, detect_with_path(&paths, None)).unwrap();
    assert!(plan.can_apply(), "{:#?}", plan.findings);

    // Desde el perfil: la política activa ya lo tiene.
    let found = overlap::check(&paths, &id, PieceKind::Agent, "browser-tester", false).unwrap();
    assert_eq!(found[0].other, Origin::Corporate);
    assert_eq!(found[0].sameness, Sameness::Identical);
}

/// Con un archivo de instrucciones aplicado como enlace, añadir instrucciones a la política
/// lo sustituye por el archivo combinado (antes chocaba: «pertenece a otro gestor»).
#[test]
fn policy_instructions_replace_the_applied_link() {
    let (_dir, paths) = sandbox();
    migrate::ensure(&paths).unwrap();
    write(
        &paths.catalog_dir().join("instructions/personal.md"),
        "# Personal\n",
    );
    let id = profile::create(&paths, "Personal", None).unwrap();
    profile::save_text(
        &paths,
        &id,
        "schema = 2\nproviders = [\"claude\", \"codex\"]\n[meta]\nname = \"Personal\"\n[orchestrator]\ninstructions = [\"personal\"]\n",
    )
    .unwrap();
    profile::activate(&paths, Some(&id)).unwrap();
    apply(&paths);
    let claude_md = paths.claude_dir.join("CLAUDE.md");
    // Un solo archivo base: enlace en Unix; en Windows, sin enlaces de archivo, importación.
    assert_eq!(
        fs::symlink_metadata(&claude_md).unwrap().is_symlink(),
        !cfg!(windows)
    );

    corporate::create(&paths, "Acme").unwrap();
    write(
        &profile::corporate_catalog(&paths).instructions_file("acme"),
        "# Acme\n",
    );
    profile::save_policy_text(
        &paths,
        "schema = 2\n[meta]\nname = \"Acme\"\n[orchestrator]\ninstructions = [\"acme\"]\n",
    )
    .unwrap();
    let plan = plan_with(&paths, detect_with_path(&paths, None)).unwrap();
    let ops: Vec<_> = plan
        .ops
        .iter()
        .filter(|o| o.path == claude_md)
        .map(|o| o.op)
        .collect();
    assert!(
        !ops.contains(&reins_core::plan::OpKind::Conflict),
        "{ops:?}"
    );
    apply(&paths);
    assert!(!fs::symlink_metadata(&claude_md).unwrap().is_symlink());
    let text = fs::read_to_string(&claude_md).unwrap();
    let (acme, personal) = (
        text.find("acme.md").unwrap(),
        text.find("personal.md").unwrap(),
    );
    assert!(acme < personal, "lo corporativo primero: {text}");
    let codex = fs::read_to_string(paths.codex_dir.join("AGENTS.md")).unwrap();
    assert!(
        codex.contains("# Acme") && codex.contains("# Personal"),
        "{codex}"
    );
    // Y vuelta atrás: sin corporativo, vuelve el enlace (en Windows, la importación) sin
    // conflictos.
    corporate::activate(&paths, None).unwrap();
    apply(&paths);
    assert_eq!(
        fs::symlink_metadata(&claude_md).unwrap().is_symlink(),
        !cfg!(windows)
    );
}

/// Una política única ya aplicada (enlaces a `corporate/skills`) sigue funcionando tras la
/// migración, y la carpeta antigua se retira en la primera aplicación que ya no la usa.
#[test]
fn migration_keeps_applied_legacy_links_until_the_next_apply() {
    use reins_core::fsutil::sha256_hex;
    use reins_core::layer::Provider;
    use reins_core::state::{Entry, State, TargetKind, target_id};
    let (_dir, paths) = sandbox();
    let legacy = paths.corporate_root().join("skills/regla-acme");
    write(
        &legacy.join("SKILL.md"),
        "---\nname: regla-acme\ndescription: Reglas.\n---\nCuerpo\n",
    );
    write(
        &paths.corporate_root().join("policy.toml"),
        &format!(
            "schema = 1\nproviders = [\"claude\"]\n\n[meta]\nname = \"Acme\"\n\n[[skills]]\nname = \"regla-acme\"\npath = '{}'\n",
            legacy.display()
        ),
    );
    // Lo que dejó aplicado la versión anterior: el enlace y su entrada en el estado.
    // Enlace simbólico en Unix, junction en Windows.
    let link = paths.claude_dir.join("skills").join("regla-acme");
    reins_core::fsutil::create_symlink(&legacy, &link).unwrap();
    let mut state = State::default();
    state.entries.insert(
        target_id(TargetKind::Symlink, &link, &[]),
        Entry {
            provider: Provider::Claude,
            kind: TargetKind::Symlink,
            path: link.clone(),
            key: Vec::new(),
            hash: sha256_hex(reins_core::fsutil::link_text(&legacy).as_bytes()),
            previous: None,
            label: "skill regla-acme".into(),
        },
    );
    state.save(&paths.state_file()).unwrap();

    migrate::ensure(&paths).unwrap();
    assert!(
        link.join("SKILL.md").is_file(),
        "el enlace aplicado sigue vivo"
    );

    apply(&paths);
    let target = fs::read_link(&link).unwrap();
    assert!(
        target.starts_with(paths.corporate_root().join("acme/catalog")),
        "{}",
        target.display()
    );
    assert!(link.join("SKILL.md").is_file());
    assert!(
        !paths.corporate_root().join("skills").exists(),
        "la carpeta antigua se retira"
    );
}

/// Deriva: un subagente aplicado que cambió fuera bloquea el plan; «Sustituir por la versión
/// de Reins» lo convierte en una actualización y aplicar respalda el archivo antes de escribir.
#[test]
fn drift_can_be_taken_over_and_is_backed_up() {
    use reins_core::plan::OpKind;
    let (_dir, paths) = sandbox();
    migrate::ensure(&paths).unwrap();
    write(
        &paths.catalog_dir().join("agents/revisor/agent.toml"),
        "description = \"Revisa.\"\ninstructions = \"Versión de Reins.\"\n",
    );
    let id = profile::create(&paths, "Personal", None).unwrap();
    profile::save_text(
        &paths,
        &id,
        "schema = 2\nproviders = [\"claude\"]\n[meta]\nname = \"Personal\"\n[agents.revisor]\n",
    )
    .unwrap();
    profile::activate(&paths, Some(&id)).unwrap();
    apply(&paths);
    let file = paths.claude_dir.join("agents/revisor.md");
    // Un script externo lo reescribe.
    fs::write(
        &file,
        "---\nname: revisor\ndescription: Otro.\n---\nVersión de fuera.\n",
    )
    .unwrap();
    let plan = plan_with(&paths, detect_with_path(&paths, None)).unwrap();
    let drift = plan.ops.iter().find(|o| o.path == file).unwrap().clone();
    assert_eq!(drift.op, OpKind::Conflict, "{drift:?}");
    assert!(!plan.can_apply());

    // Lo que nunca fue de Reins no se puede sustituir así.
    let err = reins_core::take_over(&paths, "/no/existe#file", "x").unwrap_err();
    assert!(err.to_string().contains("Adoptar"), "{err}");

    // Solo se sustituye lo que se comparó: con otra huella no hace nada.
    let seen = drift.current_sha256.clone().unwrap();
    let err = reins_core::take_over(&paths, &drift.id, "otra").unwrap_err();
    assert!(
        err.to_string().contains("cambió desde que lo comparaste"),
        "{err}"
    );
    reins_core::take_over(&paths, &drift.id, &seen).unwrap();
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("Versión de fuera."),
        "tomar como base no escribe nada"
    );
    let plan = plan_with(&paths, detect_with_path(&paths, None)).unwrap();
    let op = plan.ops.iter().find(|o| o.id == drift.id).unwrap();
    assert_eq!(op.op, OpKind::Update);
    let report = reins_core::apply_with(&paths, detect_with_path(&paths, None)).unwrap();
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("Versión de Reins.")
    );
    // La versión de fuera queda en el respaldo y se puede recuperar.
    let backup = paths.backups_dir().join(report.backup.unwrap());
    let saved: String = fs::read_dir(backup.join("files"))
        .unwrap()
        .flatten()
        .map(|e| fs::read_to_string(e.path()).unwrap_or_default())
        .collect();
    assert!(saved.contains("Versión de fuera."), "{saved}");

    // Si el archivo ya no existe, no hay nada que sustituir: el plan lo vuelve a crear.
    fs::remove_file(&file).unwrap();
    let err = reins_core::take_over(&paths, &drift.id, &seen).unwrap_err();
    assert!(err.to_string().contains("ya no existe"), "{err}");

    // Si ahora es un enlace (una junction en Windows), la forma no es compatible: no se toma
    // como base.
    reins_core::fsutil::create_symlink(&paths.claude_dir.join("CLAUDE.md"), &file).unwrap();
    let err = reins_core::take_over(&paths, &drift.id, &seen).unwrap_err();
    assert!(err.to_string().contains("no se puede sustituir"), "{err}");
}
